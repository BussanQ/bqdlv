use std::{
    collections::HashMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use dlv_contracts::{
    AppSettings, BootstrapSnapshot, CreateHttpTask, SettingsPatch, TaskState, TaskSummary,
};
use parking_lot::RwLock;
use reqwest::Client;
use thiserror::Error;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use crate::{
    domain::{HttpTask, can_transition},
    http::{DownloadProgress, HttpDownloader, HttpProbe, SegmentCheckpoint, plan_segments, probe},
    persistence::{Repository, RepositoryError},
    security::{UrlPolicy, UrlPolicyError},
    storage::{Destination, StorageError, finalize_download, safe_file_name},
};

struct RuntimeTask {
    task: HttpTask,
    cancellation: Option<CancellationToken>,
}

pub struct DownloadService {
    repository: Repository,
    client: Client,
    policy: UrlPolicy,
    tasks: RwLock<HashMap<Uuid, RuntimeTask>>,
    settings: RwLock<AppSettings>,
    events: broadcast::Sender<TaskSummary>,
}

impl DownloadService {
    pub async fn open(database_path: impl AsRef<Path>) -> Result<Arc<Self>, ServiceError> {
        let repository = Repository::open(database_path).await?;
        repository.mark_active_tasks_interrupted().await?;
        let settings = repository.load_settings().await?;
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .user_agent("DLV/0.1")
            .build()?;
        let (events, _) = broadcast::channel(256);
        let mut tasks = HashMap::new();
        for persisted in repository.load_tasks().await? {
            if persisted.kind != dlv_contracts::TaskKind::Http {
                continue;
            }
            let Ok(source) = Url::parse(&persisted.source) else {
                continue;
            };
            let mut task = HttpTask {
                summary: TaskSummary {
                    id: persisted.id,
                    revision: persisted.revision,
                    kind: persisted.kind,
                    state: persisted.state,
                    name: persisted.name,
                    bytes_done: persisted.bytes_done,
                    bytes_total: persisted.bytes_total,
                    download_speed: 0,
                    upload_speed: 0,
                    eta_seconds: None,
                    destination: persisted.destination.to_string_lossy().into_owned(),
                    error: persisted.error,
                    created_at: persisted.created_at,
                    updated_at: persisted.updated_at,
                },
                source,
                temp_path: persisted.temp_path,
                final_path: persisted.destination,
                etag: persisted.etag,
                last_modified: persisted.last_modified,
                supports_ranges: persisted.supports_ranges,
                segment_count: persisted.segment_count,
            };
            let checkpoints = repository.load_segments(task.summary.id).await?;
            if checkpoints.is_empty() {
                if task.summary.state == TaskState::Interrupted {
                    task.summary.bytes_done = 0;
                }
            } else {
                task.summary.bytes_done = durable_bytes(&checkpoints);
            }
            tasks.insert(
                task.summary.id,
                RuntimeTask {
                    task,
                    cancellation: None,
                },
            );
        }
        Ok(Arc::new(Self {
            repository,
            client,
            policy: UrlPolicy::default(),
            tasks: RwLock::new(tasks),
            settings: RwLock::new(settings),
            events,
        }))
    }

    #[cfg(test)]
    pub async fn open_for_tests(
        database_path: impl AsRef<Path>,
    ) -> Result<Arc<Self>, ServiceError> {
        let service = Self::open(database_path).await?;
        let Self {
            repository,
            client,
            tasks,
            settings,
            events,
            ..
        } = Arc::try_unwrap(service).map_err(|_| ServiceError::Internal("服务仍被引用".into()))?;
        Ok(Arc::new(Self {
            repository,
            client,
            policy: UrlPolicy::allow_private_networks(),
            tasks,
            settings,
            events,
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<TaskSummary> {
        self.events.subscribe()
    }

    pub fn bootstrap(&self) -> BootstrapSnapshot {
        BootstrapSnapshot {
            tasks: self.list_tasks(),
            settings: self.settings.read().clone(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    pub fn list_tasks(&self) -> Vec<TaskSummary> {
        let mut tasks = self
            .tasks
            .read()
            .values()
            .map(|runtime| runtime.task.summary.clone())
            .collect::<Vec<_>>();
        tasks.sort_by_key(|task| std::cmp::Reverse(task.created_at));
        tasks
    }

    pub async fn create_http_task(
        self: &Arc<Self>,
        input: CreateHttpTask,
    ) -> Result<TaskSummary, ServiceError> {
        let source = self.policy.validate(&input.url).await?;
        let id = Uuid::new_v4();
        let proposed_name = input
            .file_name
            .as_deref()
            .map(safe_file_name)
            .transpose()?
            .unwrap_or_else(|| suggested_name(&source));
        let destination = Destination::prepare(&input.destination, &proposed_name, id).await?;
        let mut task = HttpTask::new(id, source, destination.temporary, destination.final_path);
        task.summary.state = TaskState::Probing;
        task.touch();
        self.repository.insert_http_task(&task).await?;
        self.tasks.write().insert(
            id,
            RuntimeTask {
                task: task.clone(),
                cancellation: None,
            },
        );
        self.publish(&task.summary);

        match probe(&self.client, &self.policy, task.source.as_str()).await {
            Ok(result) => {
                task.source = result.final_url;
                task.summary.bytes_total = result.total_size;
                task.etag = result.etag;
                task.last_modified = result.last_modified;
                task.supports_ranges = result.supports_ranges;
                let settings = self.settings.read().clone();
                let ranges = if result.supports_ranges {
                    result
                        .total_size
                        .filter(|size| *size >= 16 * 1024 * 1024)
                        .map(|size| plan_segments(size, settings.http_segments, 8 * 1024 * 1024))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                task.segment_count = ranges.len().max(1);
                transition(&mut task, TaskState::Queued)?;
                self.repository.save_http_task(&task).await?;
                self.repository.replace_segments(id, &ranges).await?;
                self.tasks.write().insert(
                    id,
                    RuntimeTask {
                        task: task.clone(),
                        cancellation: None,
                    },
                );
                self.publish(&task.summary);
                self.start_task(id).await?;
                Ok(self.task_summary(id)?)
            }
            Err(error) => {
                task.summary.error = Some(error.to_string());
                transition(&mut task, TaskState::Failed)?;
                self.repository.save_http_task(&task).await?;
                self.tasks.write().insert(
                    id,
                    RuntimeTask {
                        task: task.clone(),
                        cancellation: None,
                    },
                );
                self.publish(&task.summary);
                Err(error.into())
            }
        }
    }

    pub async fn start_task(self: &Arc<Self>, id: Uuid) -> Result<(), ServiceError> {
        let checkpoints = self.repository.load_segments(id).await?;
        let resumed_bytes = durable_bytes(&checkpoints);
        let (task, cancellation) = {
            let mut tasks = self.tasks.write();
            let runtime = tasks.get_mut(&id).ok_or(ServiceError::TaskNotFound)?;
            if runtime.cancellation.is_some() {
                return Ok(());
            }
            transition(&mut runtime.task, TaskState::Downloading)?;
            runtime.task.summary.error = None;
            runtime.task.summary.bytes_done = resumed_bytes;
            runtime.task.summary.download_speed = 0;
            runtime.task.summary.eta_seconds = None;
            let cancellation = CancellationToken::new();
            runtime.cancellation = Some(cancellation.clone());
            (runtime.task.clone(), cancellation)
        };
        self.repository.save_http_task(&task).await?;
        self.publish(&task.summary);
        let service = Arc::clone(self);
        tokio::spawn(async move {
            service.run_http_task(task, checkpoints, cancellation).await;
        });
        Ok(())
    }

    pub async fn pause_task(&self, id: Uuid) -> Result<(), ServiceError> {
        let task = {
            let mut tasks = self.tasks.write();
            let runtime = tasks.get_mut(&id).ok_or(ServiceError::TaskNotFound)?;
            if let Some(cancellation) = runtime.cancellation.as_ref() {
                transition(&mut runtime.task, TaskState::Pausing)?;
                cancellation.cancel();
            } else if runtime.task.summary.state == TaskState::Queued {
                transition(&mut runtime.task, TaskState::Paused)?;
            }
            runtime.task.clone()
        };
        self.repository.save_http_task(&task).await?;
        self.publish(&task.summary);
        Ok(())
    }

    pub async fn resume_task(self: &Arc<Self>, id: Uuid) -> Result<(), ServiceError> {
        {
            let mut tasks = self.tasks.write();
            let runtime = tasks.get_mut(&id).ok_or(ServiceError::TaskNotFound)?;
            if !matches!(
                runtime.task.summary.state,
                TaskState::Paused | TaskState::Interrupted | TaskState::Failed
            ) {
                return Err(ServiceError::InvalidState);
            }
            transition(&mut runtime.task, TaskState::Queued)?;
            runtime.task.summary.error = None;
        }
        self.start_task(id).await
    }

    pub async fn remove_task(&self, id: Uuid, delete_data: bool) -> Result<(), ServiceError> {
        let task = {
            let mut tasks = self.tasks.write();
            let runtime = tasks.get_mut(&id).ok_or(ServiceError::TaskNotFound)?;
            if let Some(cancellation) = runtime.cancellation.take() {
                cancellation.cancel();
            }
            runtime.task.clone()
        };
        if delete_data {
            remove_if_exists(&task.temp_path).await?;
            remove_if_exists(&task.final_path).await?;
        } else {
            remove_if_exists(&task.temp_path).await?;
        }
        self.repository.delete_task(id).await?;
        self.tasks.write().remove(&id);
        Ok(())
    }

    pub async fn shutdown(&self) {
        let snapshots = {
            let mut tasks = self.tasks.write();
            tasks
                .values_mut()
                .filter_map(|runtime| {
                    let cancellation = runtime.cancellation.as_ref()?;
                    let _ = transition(&mut runtime.task, TaskState::Pausing);
                    cancellation.cancel();
                    Some(runtime.task.clone())
                })
                .collect::<Vec<_>>()
        };
        for snapshot in snapshots {
            let _ = self.repository.save_http_task(&snapshot).await;
            self.publish(&snapshot.summary);
        }
        tokio::time::sleep(Duration::from_millis(750)).await;
    }

    pub async fn update_settings(&self, patch: SettingsPatch) -> Result<AppSettings, ServiceError> {
        let settings = {
            let mut settings = self.settings.write();
            if let Some(value) = patch.default_destination {
                settings.default_destination = value;
            }
            if let Some(value) = patch.concurrent_tasks {
                settings.concurrent_tasks = value.clamp(1, 16);
            }
            if let Some(value) = patch.http_segments {
                settings.http_segments = value.clamp(1, 32);
            }
            if let Some(value) = patch.download_limit_bps {
                settings.download_limit_bps = value;
            }
            if let Some(value) = patch.upload_limit_bps {
                settings.upload_limit_bps = value;
            }
            if let Some(value) = patch.auto_resume {
                settings.auto_resume = value;
            }
            if let Some(value) = patch.notify_on_complete {
                settings.notify_on_complete = value;
            }
            if let Some(value) = patch.minimize_to_tray {
                settings.minimize_to_tray = value;
            }
            if let Some(value) = patch.seed_ratio_limit {
                settings.seed_ratio_limit = value;
            }
            if let Some(value) = patch.seed_time_limit_minutes {
                settings.seed_time_limit_minutes = value;
            }
            settings.clone()
        };
        self.repository.save_settings(&settings).await?;
        Ok(settings)
    }

    async fn run_http_task(
        self: Arc<Self>,
        task: HttpTask,
        checkpoints: Vec<SegmentCheckpoint>,
        cancellation: CancellationToken,
    ) {
        let probe = HttpProbe {
            final_url: task.source.clone(),
            total_size: task.summary.bytes_total,
            supports_ranges: task.supports_ranges,
            etag: task.etag.clone(),
            last_modified: task.last_modified.clone(),
            suggested_name: task.summary.name.clone(),
        };
        let (progress_tx, mut progress_rx) = mpsc::unbounded_channel();
        let downloader = HttpDownloader::new(self.client.clone());
        let mut download = Box::pin(downloader.download(
            &probe,
            &task.temp_path,
            checkpoints.clone(),
            cancellation,
            progress_tx,
        ));
        let mut last_sample = Instant::now();
        let mut last_bytes = task.summary.bytes_done;
        let result = loop {
            tokio::select! {
                result = &mut download => break result,
                Some(progress) = progress_rx.recv() => {
                    self.record_download_progress(
                        task.summary.id,
                        progress,
                        &mut last_sample,
                        &mut last_bytes,
                    ).await;
                }
            }
        };
        while let Ok(progress) = progress_rx.try_recv() {
            self.record_download_progress(
                task.summary.id,
                progress,
                &mut last_sample,
                &mut last_bytes,
            )
            .await;
        }

        let durable_bytes = match self.repository.load_segments(task.summary.id).await {
            Ok(segments) if !segments.is_empty() => durable_bytes(&segments),
            _ => 0,
        };
        let finalization = if result.is_ok() {
            Some(
                finalize_download(&task.temp_path, &task.final_path, task.summary.bytes_total)
                    .await,
            )
        } else {
            None
        };

        let snapshot = {
            let mut tasks = self.tasks.write();
            tasks.get_mut(&task.summary.id).map(|runtime| {
                runtime.cancellation = None;
                match result {
                    Ok(()) => match finalization.expect("成功下载必须执行完成化") {
                        Ok(final_path) => {
                            runtime.task.final_path = final_path.clone();
                            runtime.task.summary.destination =
                                final_path.to_string_lossy().into_owned();
                            runtime.task.summary.bytes_done = runtime
                                .task
                                .summary
                                .bytes_total
                                .unwrap_or(runtime.task.summary.bytes_done);
                            runtime.task.summary.download_speed = 0;
                            runtime.task.summary.eta_seconds = Some(0);
                            let _ = transition(&mut runtime.task, TaskState::Verifying);
                            let _ = transition(&mut runtime.task, TaskState::Completed);
                        }
                        Err(error) => {
                            runtime.task.summary.error = Some(error.to_string());
                            runtime.task.summary.bytes_done = durable_bytes;
                            runtime.task.summary.download_speed = 0;
                            runtime.task.summary.eta_seconds = None;
                            let _ = transition(&mut runtime.task, TaskState::Failed);
                        }
                    },
                    Err(crate::http::HttpDownloadError::Cancelled) => {
                        runtime.task.summary.bytes_done = durable_bytes;
                        runtime.task.summary.download_speed = 0;
                        runtime.task.summary.eta_seconds = None;
                        let _ = transition(&mut runtime.task, TaskState::Paused);
                    }
                    Err(error) => {
                        runtime.task.summary.error = Some(error.to_string());
                        runtime.task.summary.bytes_done = durable_bytes;
                        runtime.task.summary.download_speed = 0;
                        runtime.task.summary.eta_seconds = None;
                        let _ = transition(&mut runtime.task, TaskState::Failed);
                    }
                }
                runtime.task.touch();
                runtime.task.clone()
            })
        };
        if let Some(snapshot) = snapshot {
            let _ = self.repository.save_http_task(&snapshot).await;
            self.publish(&snapshot.summary);
        }
    }

    async fn record_download_progress(
        &self,
        task_id: Uuid,
        progress: DownloadProgress,
        last_sample: &mut Instant,
        last_bytes: &mut u64,
    ) {
        if let Some(confirmed_offset) = progress.confirmed_offset {
            let _ = self
                .repository
                .update_segment(task_id, progress.segment_index, confirmed_offset)
                .await;
        }
        let elapsed = last_sample.elapsed();
        let snapshot = {
            let mut tasks = self.tasks.write();
            tasks.get_mut(&task_id).and_then(|runtime| {
                runtime.task.summary.bytes_done = progress.bytes_done;
                if elapsed < Duration::from_millis(500) {
                    return None;
                }
                let delta = progress.bytes_done.saturating_sub(*last_bytes);
                runtime.task.summary.download_speed = (delta as f64 / elapsed.as_secs_f64()) as u64;
                runtime.task.summary.eta_seconds =
                    runtime.task.summary.bytes_total.and_then(|total| {
                        let remaining = total.saturating_sub(progress.bytes_done);
                        (runtime.task.summary.download_speed > 0)
                            .then_some(remaining / runtime.task.summary.download_speed)
                    });
                runtime.task.touch();
                *last_sample = Instant::now();
                *last_bytes = progress.bytes_done;
                Some(runtime.task.clone())
            })
        };
        if let Some(snapshot) = snapshot {
            let _ = self.repository.save_http_task(&snapshot).await;
            self.publish(&snapshot.summary);
        }
    }

    fn task_summary(&self, id: Uuid) -> Result<TaskSummary, ServiceError> {
        self.tasks
            .read()
            .get(&id)
            .map(|runtime| runtime.task.summary.clone())
            .ok_or(ServiceError::TaskNotFound)
    }

    fn publish(&self, summary: &TaskSummary) {
        let _ = self.events.send(summary.clone());
    }
}

fn durable_bytes(checkpoints: &[SegmentCheckpoint]) -> u64 {
    checkpoints
        .iter()
        .map(|checkpoint| {
            checkpoint
                .confirmed_offset
                .min(checkpoint.range.end.saturating_add(1))
                .saturating_sub(checkpoint.range.start)
        })
        .sum()
}

fn transition(task: &mut HttpTask, state: TaskState) -> Result<(), ServiceError> {
    if !can_transition(task.summary.state, state) {
        return Err(ServiceError::InvalidState);
    }
    task.summary.state = state;
    task.touch();
    Ok(())
}

fn suggested_name(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut parts| parts.next_back())
        .filter(|name| !name.is_empty())
        .and_then(|name| safe_file_name(name).ok())
        .unwrap_or_else(|| "download".to_owned())
}

async fn remove_if_exists(path: &Path) -> Result<(), std::io::Error> {
    if tokio::fs::try_exists(path).await? {
        tokio::fs::remove_file(path).await?;
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Policy(#[from] UrlPolicyError),
    #[error(transparent)]
    Probe(#[from] crate::http::ProbeError),
    #[error("HTTP 客户端初始化失败：{0}")]
    HttpClient(#[from] reqwest::Error),
    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("找不到下载任务")]
    TaskNotFound,
    #[error("任务当前状态不允许此操作")]
    InvalidState,
    #[error("内部错误：{0}")]
    Internal(String),
}
