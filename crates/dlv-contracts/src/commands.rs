use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::TorrentFileEntry;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateHttpTask {
    pub url: String,
    pub destination: String,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMagnetDraft {
    pub magnet_uri: String,
    pub destination: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptTorrentDraft {
    pub draft_id: Uuid,
    pub destination: String,
    pub files: Vec<TorrentFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveTask {
    pub task_id: Uuid,
    pub delete_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapSnapshot {
    pub tasks: Vec<crate::TaskSummary>,
    pub settings: crate::AppSettings,
    pub version: String,
}
