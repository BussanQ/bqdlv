use std::path::PathBuf;

use chrono::{DateTime, Utc};
use dlv_contracts::{TaskKind, TaskState, TaskSummary};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct HttpTask {
    pub summary: TaskSummary,
    pub source: Url,
    pub temp_path: PathBuf,
    pub final_path: PathBuf,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub supports_ranges: bool,
    pub segment_count: usize,
}

impl HttpTask {
    pub fn new(id: Uuid, source: Url, temp_path: PathBuf, final_path: PathBuf) -> Self {
        let now = Utc::now();
        let name = final_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
            .to_owned();
        Self {
            summary: TaskSummary {
                id,
                revision: 0,
                kind: TaskKind::Http,
                state: TaskState::Draft,
                name,
                bytes_done: 0,
                bytes_total: None,
                download_speed: 0,
                upload_speed: 0,
                eta_seconds: None,
                destination: final_path.to_string_lossy().into_owned(),
                error: None,
                created_at: now,
                updated_at: now,
            },
            source,
            temp_path,
            final_path,
            etag: None,
            last_modified: None,
            supports_ranges: false,
            segment_count: 1,
        }
    }

    pub fn touch(&mut self) {
        self.summary.revision += 1;
        self.summary.updated_at = Utc::now();
    }
}

#[derive(Debug, Clone)]
pub struct PersistedTask {
    pub id: Uuid,
    pub kind: TaskKind,
    pub state: TaskState,
    pub name: String,
    pub source: String,
    pub destination: PathBuf,
    pub temp_path: PathBuf,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub supports_ranges: bool,
    pub segment_count: usize,
    pub error: Option<String>,
    pub revision: u64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
