use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskKind {
    Http,
    Bittorrent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Draft,
    Probing,
    ResolvingMetadata,
    AwaitingFileSelection,
    Queued,
    Downloading,
    Verifying,
    Pausing,
    Paused,
    Interrupted,
    Completed,
    Seeding,
    Failed,
    Removing,
    Removed,
}

impl TaskState {
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Probing
                | Self::ResolvingMetadata
                | Self::Downloading
                | Self::Verifying
                | Self::Pausing
                | Self::Seeding
        )
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Removed)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub id: Uuid,
    pub revision: u64,
    pub kind: TaskKind,
    pub state: TaskState,
    pub name: String,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub download_speed: u64,
    pub upload_speed: u64,
    pub eta_seconds: Option<u64>,
    pub destination: String,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpTaskDetail {
    pub source_host: String,
    pub segment_count: usize,
    pub supports_ranges: bool,
    pub etag: Option<String>,
    pub retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentTaskDetail {
    pub info_hash: Option<String>,
    pub peers: usize,
    pub trackers: usize,
    pub selected_files: usize,
    pub total_files: usize,
    pub ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "camelCase")]
pub enum ProtocolDetail {
    Http(HttpTaskDetail),
    Bittorrent(TorrentTaskDetail),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetail {
    #[serde(flatten)]
    pub summary: TaskSummary,
    pub protocol: ProtocolDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFileEntry {
    pub index: usize,
    pub path: String,
    pub size: u64,
    pub selected: bool,
    pub priority: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentDraft {
    pub id: Uuid,
    pub display_name: String,
    pub info_hash: Option<String>,
    pub total_size: u64,
    pub files: Vec<TorrentFileEntry>,
}
