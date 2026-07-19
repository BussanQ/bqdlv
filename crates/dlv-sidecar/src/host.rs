use std::{path::Path, sync::Arc};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use dlv_contracts::{BootstrapSnapshot, CreateHttpTask, SettingsPatch, TaskSummary, TorrentDraft};
use dlv_core::{DownloadService, bittorrent::TorrentEngine};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

pub struct EngineHost {
    service: Arc<DownloadService>,
    torrent: Arc<TorrentEngine>,
}

impl EngineHost {
    pub async fn open(data_dir: &Path) -> Result<Arc<Self>, String> {
        tokio::fs::create_dir_all(data_dir)
            .await
            .map_err(|error| error.to_string())?;
        let service = DownloadService::open(data_dir.join("dlv.sqlite3"))
            .await
            .map_err(|error| error.to_string())?;
        let torrent = TorrentEngine::open(
            data_dir.join("torrent-data"),
            data_dir.join("torrent-state"),
        )
        .await
        .map_err(|error| error.to_string())?;
        Ok(Arc::new(Self { service, torrent }))
    }

    pub fn bootstrap(&self) -> BootstrapSnapshot {
        let mut snapshot = self.service.bootstrap();
        snapshot.tasks.extend(self.torrent.list_tasks());
        snapshot
            .tasks
            .sort_by_key(|task| std::cmp::Reverse(task.created_at));
        snapshot
    }

    pub fn subscribe_http(&self) -> tokio::sync::broadcast::Receiver<TaskSummary> {
        self.service.subscribe()
    }

    pub fn torrent_tasks(&self) -> Vec<TaskSummary> {
        self.torrent.list_tasks()
    }

    pub async fn dispatch(
        &self,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcApplicationError> {
        match method {
            "system.hello" => Ok(serde_json::json!({
                "protocolVersion": 1,
                "engineVersion": env!("CARGO_PKG_VERSION"),
                "capabilities": ["http", "bittorrent", "settings", "taskEvents"]
            })),
            "bootstrap.get" => serialize(self.bootstrap()),
            "http.create" => {
                let input = decode::<CreateHttpTask>(params)?;
                let task = self
                    .service
                    .create_http_task(input)
                    .await
                    .map_err(application_error)?;
                serialize(task)
            }
            "http.pause" => {
                let input = decode::<TaskIdParams>(params)?;
                self.service
                    .pause_task(input.task_id)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            "http.resume" => {
                let input = decode::<TaskIdParams>(params)?;
                self.service
                    .resume_task(input.task_id)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            "http.remove" => {
                let input = decode::<RemoveParams>(params)?;
                self.service
                    .remove_task(input.task_id, input.delete_data)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            "settings.update" => {
                let patch = decode::<SettingsPatch>(params)?;
                let settings = self
                    .service
                    .update_settings(patch)
                    .await
                    .map_err(application_error)?;
                serialize(settings)
            }
            "torrent.inspectMagnet" => {
                let input = decode::<InspectMagnetParams>(params)?;
                let draft = self
                    .torrent
                    .inspect_magnet(input.magnet_uri)
                    .await
                    .map_err(application_error)?;
                serialize(draft)
            }
            "torrent.inspectBytes" => {
                let input = decode::<InspectBytesParams>(params)?;
                let bytes = STANDARD.decode(input.bytes_base64).map_err(|_| {
                    RpcApplicationError::invalid_params("Torrent 数据不是有效 Base64")
                })?;
                let draft = self
                    .torrent
                    .inspect_bytes(bytes)
                    .await
                    .map_err(application_error)?;
                serialize(draft)
            }
            "torrent.startDraft" => {
                let input = decode::<StartDraftParams>(params)?;
                let task = self
                    .torrent
                    .start_draft(
                        input.draft_id,
                        input.destination.into(),
                        input.selected_files,
                    )
                    .await
                    .map_err(application_error)?;
                serialize(task)
            }
            "torrent.pause" => {
                let input = decode::<TaskIdParams>(params)?;
                self.torrent
                    .pause(input.task_id)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            "torrent.resume" => {
                let input = decode::<TaskIdParams>(params)?;
                self.torrent
                    .resume(input.task_id)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            "torrent.remove" => {
                let input = decode::<RemoveTorrentParams>(params)?;
                self.torrent
                    .remove(input.task_id, input.delete_files)
                    .await
                    .map_err(application_error)?;
                Ok(Value::Null)
            }
            _ => Err(RpcApplicationError {
                code: -32601,
                message: "找不到 RPC 方法".into(),
            }),
        }
    }

    pub async fn shutdown(&self) {
        self.service.shutdown().await;
        self.torrent.stop().await;
    }
}

fn serialize(value: impl serde::Serialize) -> Result<Value, RpcApplicationError> {
    serde_json::to_value(value).map_err(|_| RpcApplicationError {
        code: -32603,
        message: "序列化引擎响应失败".into(),
    })
}

fn decode<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, RpcApplicationError> {
    serde_json::from_value(value).map_err(|_| RpcApplicationError::invalid_params("RPC 参数无效"))
}

fn application_error(error: impl std::fmt::Display) -> RpcApplicationError {
    RpcApplicationError {
        code: 1000,
        message: error.to_string(),
    }
}

#[derive(Debug)]
pub struct RpcApplicationError {
    pub code: i32,
    pub message: String,
}

impl RpcApplicationError {
    fn invalid_params(message: &str) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskIdParams {
    task_id: Uuid,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveParams {
    task_id: Uuid,
    delete_data: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveTorrentParams {
    task_id: Uuid,
    delete_files: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InspectMagnetParams {
    magnet_uri: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InspectBytesParams {
    bytes_base64: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartDraftParams {
    draft_id: Uuid,
    destination: String,
    selected_files: Vec<usize>,
}

#[allow(dead_code)]
fn _assert_contracts(_: TorrentDraft) {}
