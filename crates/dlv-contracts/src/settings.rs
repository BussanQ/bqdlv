use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_destination: Option<String>,
    pub concurrent_tasks: usize,
    pub http_segments: usize,
    pub download_limit_bps: Option<u64>,
    pub upload_limit_bps: Option<u64>,
    pub auto_resume: bool,
    pub notify_on_complete: bool,
    pub minimize_to_tray: bool,
    pub seed_ratio_limit: Option<f64>,
    pub seed_time_limit_minutes: Option<u64>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_destination: None,
            concurrent_tasks: 3,
            http_segments: 8,
            download_limit_bps: None,
            upload_limit_bps: None,
            auto_resume: true,
            notify_on_complete: true,
            minimize_to_tray: true,
            seed_ratio_limit: Some(2.0),
            seed_time_limit_minutes: Some(120),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub default_destination: Option<Option<String>>,
    pub concurrent_tasks: Option<usize>,
    pub http_segments: Option<usize>,
    pub download_limit_bps: Option<Option<u64>>,
    pub upload_limit_bps: Option<Option<u64>>,
    pub auto_resume: Option<bool>,
    pub notify_on_complete: Option<bool>,
    pub minimize_to_tray: Option<bool>,
    pub seed_ratio_limit: Option<Option<f64>>,
    pub seed_time_limit_minutes: Option<Option<u64>>,
}
