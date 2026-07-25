#[cfg(feature = "bittorrent")]
mod enabled {
    use std::{
        collections::HashMap,
        path::{Path, PathBuf},
        sync::Arc,
        time::Duration,
    };

    use chrono::Utc;
    use dlv_contracts::{TaskKind, TaskState, TaskSummary, TorrentDraft, TorrentFileEntry};
    use librqbit::{
        AddTorrent, AddTorrentOptions, AddTorrentResponse, Session, SessionOptions,
        SessionPersistenceConfig, TorrentStatsState, api::TorrentIdOrHash,
    };
    use parking_lot::RwLock;
    use thiserror::Error;
    use uuid::Uuid;

    const MAX_TORRENT_BYTES: usize = 4 * 1024 * 1024;
    const METADATA_TIMEOUT: Duration = Duration::from_secs(10 * 60);

    struct DraftData {
        public: TorrentDraft,
        torrent_bytes: Vec<u8>,
    }

    #[derive(Clone)]
    struct TaskIdentity {
        id: Uuid,
        destination: String,
        created_at: chrono::DateTime<Utc>,
    }

    pub struct TorrentEngine {
        session: Arc<Session>,
        drafts: RwLock<HashMap<Uuid, DraftData>>,
        identities: RwLock<HashMap<usize, TaskIdentity>>,
    }

    impl TorrentEngine {
        pub async fn open(
            default_output: impl AsRef<Path>,
            state_directory: impl AsRef<Path>,
        ) -> Result<Arc<Self>, TorrentEngineError> {
            tokio::fs::create_dir_all(default_output.as_ref()).await?;
            tokio::fs::create_dir_all(state_directory.as_ref()).await?;
            let session = Session::new_with_opts(
                default_output.as_ref().to_owned(),
                SessionOptions {
                    persistence: Some(SessionPersistenceConfig::Json {
                        folder: Some(state_directory.as_ref().to_owned()),
                    }),
                    fastresume: true,
                    listen_port_range: Some(49152..65535),
                    enable_upnp_port_forwarding: false,
                    concurrent_init_limit: Some(3),
                    defer_writes_up_to: Some(32),
                    ..Default::default()
                },
            )
            .await
            .map_err(TorrentEngineError::Engine)?;

            let identities = session.with_torrents(|torrents| {
                torrents
                    .map(|(id, _)| {
                        (
                            id,
                            TaskIdentity {
                                id: Uuid::new_v4(),
                                destination: String::new(),
                                created_at: Utc::now(),
                            },
                        )
                    })
                    .collect()
            });
            Ok(Arc::new(Self {
                session,
                drafts: RwLock::new(HashMap::new()),
                identities: RwLock::new(identities),
            }))
        }

        pub async fn inspect_magnet(
            &self,
            magnet: String,
        ) -> Result<TorrentDraft, TorrentEngineError> {
            let response = tokio::time::timeout(
                METADATA_TIMEOUT,
                self.session.add_torrent(
                    AddTorrent::from_url(magnet),
                    Some(AddTorrentOptions {
                        list_only: true,
                        ..Default::default()
                    }),
                ),
            )
            .await
            .map_err(|_| TorrentEngineError::MetadataTimeout)?
            .map_err(TorrentEngineError::Engine)?;
            self.store_listing(response)
        }

        pub async fn inspect_bytes(
            &self,
            bytes: Vec<u8>,
        ) -> Result<TorrentDraft, TorrentEngineError> {
            if bytes.len() > MAX_TORRENT_BYTES {
                return Err(TorrentEngineError::MetainfoTooLarge);
            }
            let response = self
                .session
                .add_torrent(
                    AddTorrent::from_bytes(bytes),
                    Some(AddTorrentOptions {
                        list_only: true,
                        ..Default::default()
                    }),
                )
                .await
                .map_err(TorrentEngineError::Engine)?;
            self.store_listing(response)
        }

        pub async fn start_draft(
            &self,
            draft_id: Uuid,
            destination: PathBuf,
            selected_files: Vec<usize>,
        ) -> Result<TaskSummary, TorrentEngineError> {
            tokio::fs::create_dir_all(&destination).await?;
            let draft = self
                .drafts
                .write()
                .remove(&draft_id)
                .ok_or(TorrentEngineError::DraftNotFound)?;
            let response = self
                .session
                .add_torrent(
                    AddTorrent::from_bytes(draft.torrent_bytes),
                    Some(AddTorrentOptions {
                        only_files: Some(selected_files),
                        output_folder: Some(destination.to_string_lossy().into_owned()),
                        overwrite: true,
                        ..Default::default()
                    }),
                )
                .await
                .map_err(TorrentEngineError::Engine)?;
            let (engine_id, handle) = match response {
                AddTorrentResponse::Added(id, handle)
                | AddTorrentResponse::AlreadyManaged(id, handle) => (id, handle),
                AddTorrentResponse::ListOnly(_) => {
                    return Err(TorrentEngineError::UnexpectedListing);
                }
            };
            let identity = TaskIdentity {
                id: Uuid::new_v4(),
                destination: destination.to_string_lossy().into_owned(),
                created_at: Utc::now(),
            };
            self.identities.write().insert(engine_id, identity.clone());
            Ok(to_summary(&handle, &identity))
        }

        pub fn list_tasks(&self) -> Vec<TaskSummary> {
            let identities = self.identities.read();
            self.session.with_torrents(|torrents| {
                torrents
                    .filter_map(|(id, handle)| {
                        identities
                            .get(&id)
                            .map(|identity| to_summary(handle, identity))
                    })
                    .collect()
            })
        }

        pub async fn pause(&self, task_id: Uuid) -> Result<(), TorrentEngineError> {
            let (engine_id, handle) = self.find(task_id)?;
            let _ = engine_id;
            if !handle.is_paused() {
                self.session
                    .pause(&handle)
                    .await
                    .map_err(TorrentEngineError::Engine)?;
            }
            Ok(())
        }

        pub async fn resume(&self, task_id: Uuid) -> Result<(), TorrentEngineError> {
            let (_, handle) = self.find(task_id)?;
            if handle.is_paused() {
                self.session
                    .unpause(&handle)
                    .await
                    .map_err(TorrentEngineError::Engine)?;
            }
            Ok(())
        }

        pub async fn remove(
            &self,
            task_id: Uuid,
            delete_files: bool,
        ) -> Result<(), TorrentEngineError> {
            let (engine_id, _) = self.find(task_id)?;
            self.session
                .delete(TorrentIdOrHash::Id(engine_id), delete_files)
                .await
                .map_err(TorrentEngineError::Engine)?;
            self.identities.write().remove(&engine_id);
            Ok(())
        }

        pub async fn stop(&self) {
            self.session.stop().await;
        }

        fn store_listing(
            &self,
            response: AddTorrentResponse,
        ) -> Result<TorrentDraft, TorrentEngineError> {
            let AddTorrentResponse::ListOnly(listing) = response else {
                return Err(TorrentEngineError::UnexpectedListing);
            };
            let mut total_size = 0_u64;
            let files = listing
                .info
                .iter_file_details()
                .map_err(TorrentEngineError::Engine)?
                .enumerate()
                .filter_map(|(index, details)| {
                    let attrs = details.attrs();
                    if attrs.padding {
                        return None;
                    }
                    total_size = total_size.saturating_add(details.len);
                    Some(TorrentFileEntry {
                        index,
                        path: details
                            .filename
                            .to_string()
                            .unwrap_or_else(|_| format!("无效文件名-{index}")),
                        size: details.len,
                        selected: true,
                        priority: 0,
                    })
                })
                .collect::<Vec<_>>();
            if files.len() > 20_000 {
                return Err(TorrentEngineError::TooManyFiles);
            }
            let display_name = files
                .first()
                .and_then(|file| Path::new(&file.path).components().next())
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_else(|| "未命名种子".to_owned());
            let public = TorrentDraft {
                id: Uuid::new_v4(),
                display_name,
                info_hash: Some(listing.info_hash.as_string()),
                total_size,
                files,
            };
            self.drafts.write().insert(
                public.id,
                DraftData {
                    public: public.clone(),
                    torrent_bytes: listing.torrent_bytes.to_vec(),
                },
            );
            Ok(public)
        }

        fn find(
            &self,
            task_id: Uuid,
        ) -> Result<(usize, Arc<librqbit::ManagedTorrent>), TorrentEngineError> {
            let engine_id = self
                .identities
                .read()
                .iter()
                .find_map(|(engine_id, identity)| (identity.id == task_id).then_some(*engine_id))
                .ok_or(TorrentEngineError::TaskNotFound)?;
            let handle = self
                .session
                .get(TorrentIdOrHash::Id(engine_id))
                .ok_or(TorrentEngineError::TaskNotFound)?;
            Ok((engine_id, handle))
        }
    }

    fn to_summary(handle: &Arc<librqbit::ManagedTorrent>, identity: &TaskIdentity) -> TaskSummary {
        let stats = handle.stats();
        let state = match stats.state {
            TorrentStatsState::Initializing => TaskState::Verifying,
            TorrentStatsState::Paused => TaskState::Paused,
            TorrentStatsState::Error => TaskState::Failed,
            TorrentStatsState::Live if stats.finished => TaskState::Seeding,
            TorrentStatsState::Live => TaskState::Downloading,
        };
        let (download_speed, upload_speed, eta_seconds) = stats
            .live
            .as_ref()
            .map(|live| {
                (
                    (live.download_speed.mbps * 1024.0 * 1024.0) as u64,
                    (live.upload_speed.mbps * 1024.0 * 1024.0) as u64,
                    None,
                )
            })
            .unwrap_or((0, 0, None));
        TaskSummary {
            id: identity.id,
            revision: 0,
            kind: TaskKind::Bittorrent,
            state,
            name: handle
                .name()
                .unwrap_or_else(|| handle.info_hash().as_string()),
            bytes_done: stats.progress_bytes,
            bytes_total: Some(stats.total_bytes),
            download_speed,
            upload_speed,
            eta_seconds,
            destination: identity.destination.clone(),
            error: stats.error,
            created_at: identity.created_at,
            updated_at: Utc::now(),
        }
    }

    #[derive(Debug, Error)]
    pub enum TorrentEngineError {
        #[error("BitTorrent 引擎错误：{0}")]
        Engine(#[source] anyhow::Error),
        #[error("文件系统错误：{0}")]
        Io(#[from] std::io::Error),
        #[error("Torrent 元数据超过 4 MiB 限制")]
        MetainfoTooLarge,
        #[error("Magnet 元数据解析超过 10 分钟")]
        MetadataTimeout,
        #[error("Torrent 文件数量超过安全上限")]
        TooManyFiles,
        #[error("Torrent 草稿已失效")]
        DraftNotFound,
        #[error("找不到 BitTorrent 任务")]
        TaskNotFound,
        #[error("BitTorrent 引擎返回了意外响应")]
        UnexpectedListing,
    }
}

#[cfg(feature = "bittorrent")]
pub use enabled::*;

#[cfg(not(feature = "bittorrent"))]
mod disabled {
    #[derive(Debug, thiserror::Error)]
    #[error("当前构建未启用 BitTorrent 功能")]
    pub struct TorrentEngineError;
}

#[cfg(not(feature = "bittorrent"))]
pub use disabled::*;
