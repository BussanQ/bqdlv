use std::{path::Path, str::FromStr};

use chrono::{DateTime, Utc};
use dlv_contracts::{AppSettings, TaskState, TaskSummary};
use sqlx::{
    Row, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use thiserror::Error;
use uuid::Uuid;

use crate::{
    domain::{HttpTask, PersistedTask},
    http::{ByteRange, SegmentCheckpoint},
};

#[derive(Debug, Error)]
pub enum RepositoryError {
    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("数据库错误：{0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("数据库迁移失败：{0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("数据库中的任务数据无效：{0}")]
    InvalidData(String),
    #[error("数值超出 SQLite 可保存范围")]
    NumberOutOfRange,
}

#[derive(Clone)]
pub struct Repository {
    pool: SqlitePool,
}

impl Repository {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, RepositoryError> {
        if let Some(parent) = path.as_ref().parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    pub async fn insert_http_task(&self, task: &HttpTask) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"INSERT INTO tasks (
                id, kind, state, name, source, destination, temp_path,
                bytes_done, bytes_total, etag, last_modified, supports_ranges,
                segment_count, error, revision, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(task.summary.id.to_string())
        .bind(encode(&task.summary.kind)?)
        .bind(encode(&task.summary.state)?)
        .bind(&task.summary.name)
        .bind(task.source.as_str())
        .bind(task.final_path.to_string_lossy().as_ref())
        .bind(task.temp_path.to_string_lossy().as_ref())
        .bind(to_i64(task.summary.bytes_done)?)
        .bind(task.summary.bytes_total.map(to_i64).transpose()?)
        .bind(&task.etag)
        .bind(&task.last_modified)
        .bind(task.supports_ranges)
        .bind(to_i64(task.segment_count as u64)?)
        .bind(&task.summary.error)
        .bind(to_i64(task.summary.revision)?)
        .bind(task.summary.created_at.to_rfc3339())
        .bind(task.summary.updated_at.to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn save_http_task(&self, task: &HttpTask) -> Result<(), RepositoryError> {
        sqlx::query(
            r#"UPDATE tasks SET
                state = ?, name = ?, destination = ?, temp_path = ?,
                bytes_done = ?, bytes_total = ?, etag = ?, last_modified = ?,
                supports_ranges = ?, segment_count = ?, error = ?, revision = ?, updated_at = ?
            WHERE id = ?"#,
        )
        .bind(encode(&task.summary.state)?)
        .bind(&task.summary.name)
        .bind(task.final_path.to_string_lossy().as_ref())
        .bind(task.temp_path.to_string_lossy().as_ref())
        .bind(to_i64(task.summary.bytes_done)?)
        .bind(task.summary.bytes_total.map(to_i64).transpose()?)
        .bind(&task.etag)
        .bind(&task.last_modified)
        .bind(task.supports_ranges)
        .bind(to_i64(task.segment_count as u64)?)
        .bind(&task.summary.error)
        .bind(to_i64(task.summary.revision)?)
        .bind(task.summary.updated_at.to_rfc3339())
        .bind(task.summary.id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete_task(&self, id: Uuid) -> Result<(), RepositoryError> {
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn load_tasks(&self) -> Result<Vec<PersistedTask>, RepositoryError> {
        let rows = sqlx::query("SELECT * FROM tasks WHERE state != ? ORDER BY created_at DESC")
            .bind(encode(&TaskState::Removed)?)
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(parse_task).collect()
    }

    pub async fn list_summaries(&self) -> Result<Vec<TaskSummary>, RepositoryError> {
        Ok(self
            .load_tasks()
            .await?
            .into_iter()
            .map(|task| TaskSummary {
                id: task.id,
                revision: task.revision,
                kind: task.kind,
                state: task.state,
                name: task.name,
                bytes_done: task.bytes_done,
                bytes_total: task.bytes_total,
                download_speed: 0,
                upload_speed: 0,
                eta_seconds: None,
                destination: task.destination.to_string_lossy().into_owned(),
                error: task.error,
                created_at: task.created_at,
                updated_at: task.updated_at,
            })
            .collect())
    }

    pub async fn mark_active_tasks_interrupted(&self) -> Result<(), RepositoryError> {
        let active = [
            TaskState::Probing,
            TaskState::ResolvingMetadata,
            TaskState::Downloading,
            TaskState::Verifying,
            TaskState::Pausing,
            TaskState::Seeding,
        ];
        for state in active {
            sqlx::query("UPDATE tasks SET state = ?, updated_at = ? WHERE state = ?")
                .bind(encode(&TaskState::Interrupted)?)
                .bind(Utc::now().to_rfc3339())
                .bind(encode(&state)?)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    pub async fn replace_segments(
        &self,
        task_id: Uuid,
        ranges: &[ByteRange],
    ) -> Result<(), RepositoryError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query("DELETE FROM http_segments WHERE task_id = ?")
            .bind(task_id.to_string())
            .execute(&mut *transaction)
            .await?;
        for (index, range) in ranges.iter().enumerate() {
            sqlx::query(
                r#"INSERT INTO http_segments (
                    task_id, segment_index, range_start, range_end, confirmed_offset, retry_count
                ) VALUES (?, ?, ?, ?, ?, 0)"#,
            )
            .bind(task_id.to_string())
            .bind(to_i64(index as u64)?)
            .bind(to_i64(range.start)?)
            .bind(to_i64(range.end)?)
            .bind(to_i64(range.start)?)
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn update_segment(
        &self,
        task_id: Uuid,
        segment_index: usize,
        confirmed_offset: u64,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE http_segments SET confirmed_offset = ? WHERE task_id = ? AND segment_index = ?",
        )
        .bind(to_i64(confirmed_offset)?)
        .bind(task_id.to_string())
        .bind(to_i64(segment_index as u64)?)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn load_segments(
        &self,
        task_id: Uuid,
    ) -> Result<Vec<SegmentCheckpoint>, RepositoryError> {
        let rows = sqlx::query(
            "SELECT segment_index, range_start, range_end, confirmed_offset FROM http_segments WHERE task_id = ? ORDER BY segment_index",
        )
        .bind(task_id.to_string())
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(SegmentCheckpoint {
                    index: to_u64(row.try_get("segment_index")?)? as usize,
                    range: ByteRange {
                        start: to_u64(row.try_get("range_start")?)?,
                        end: to_u64(row.try_get("range_end")?)?,
                    },
                    confirmed_offset: to_u64(row.try_get("confirmed_offset")?)?,
                })
            })
            .collect()
    }

    pub async fn load_settings(&self) -> Result<AppSettings, RepositoryError> {
        let value = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'app'")
            .fetch_optional(&self.pool)
            .await?;
        value
            .map(|json| serde_json::from_str(&json).map_err(invalid))
            .transpose()
            .map(|settings| settings.unwrap_or_default())
    }

    pub async fn save_settings(&self, settings: &AppSettings) -> Result<(), RepositoryError> {
        let value = serde_json::to_string(settings).map_err(invalid)?;
        sqlx::query(
            "INSERT INTO settings(key, value) VALUES ('app', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

fn parse_task(row: sqlx::sqlite::SqliteRow) -> Result<PersistedTask, RepositoryError> {
    let id = Uuid::parse_str(row.try_get("id")?).map_err(invalid)?;
    let created_at = DateTime::<Utc>::from_str(row.try_get("created_at")?).map_err(invalid)?;
    let updated_at = DateTime::<Utc>::from_str(row.try_get("updated_at")?).map_err(invalid)?;
    Ok(PersistedTask {
        id,
        kind: decode(row.try_get("kind")?)?,
        state: decode(row.try_get("state")?)?,
        name: row.try_get("name")?,
        source: row.try_get("source")?,
        destination: row.try_get::<String, _>("destination")?.into(),
        temp_path: row.try_get::<String, _>("temp_path")?.into(),
        bytes_done: to_u64(row.try_get("bytes_done")?)?,
        bytes_total: row
            .try_get::<Option<i64>, _>("bytes_total")?
            .map(to_u64)
            .transpose()?,
        etag: row.try_get("etag")?,
        last_modified: row.try_get("last_modified")?,
        supports_ranges: row.try_get("supports_ranges")?,
        segment_count: to_u64(row.try_get("segment_count")?)? as usize,
        error: row.try_get("error")?,
        revision: to_u64(row.try_get("revision")?)?,
        created_at,
        updated_at,
    })
}

fn encode<T: serde::Serialize>(value: &T) -> Result<String, RepositoryError> {
    serde_json::to_string(value).map_err(invalid)
}

fn decode<T: serde::de::DeserializeOwned>(value: &str) -> Result<T, RepositoryError> {
    serde_json::from_str(value).map_err(invalid)
}

fn invalid(error: impl std::fmt::Display) -> RepositoryError {
    RepositoryError::InvalidData(error.to_string())
}

fn to_i64(value: u64) -> Result<i64, RepositoryError> {
    i64::try_from(value).map_err(|_| RepositoryError::NumberOutOfRange)
}

fn to_u64(value: i64) -> Result<u64, RepositoryError> {
    u64::try_from(value).map_err(|_| RepositoryError::NumberOutOfRange)
}
