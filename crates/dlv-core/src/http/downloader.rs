use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header};
use thiserror::Error;
use tokio::{
    fs::OpenOptions,
    io::{AsyncSeekExt, AsyncWriteExt},
    sync::mpsc,
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;

use super::{ByteRange, HttpProbe};

const CHECKPOINT_INTERVAL: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct SegmentCheckpoint {
    pub index: usize,
    pub range: ByteRange,
    pub confirmed_offset: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadProgress {
    pub segment_index: usize,
    pub confirmed_offset: Option<u64>,
    pub bytes_done: u64,
}

pub struct HttpDownloader {
    client: Client,
}

impl HttpDownloader {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    pub async fn download(
        &self,
        probe: &HttpProbe,
        temporary_path: &Path,
        checkpoints: Vec<SegmentCheckpoint>,
        cancellation: CancellationToken,
        progress: mpsc::UnboundedSender<DownloadProgress>,
    ) -> Result<(), HttpDownloadError> {
        if checkpoints.is_empty() {
            return self
                .download_sequential(probe, temporary_path, cancellation, progress)
                .await;
        }
        let total_size = probe.total_size.ok_or(HttpDownloadError::UnknownSize)?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(temporary_path)
            .await?;
        file.set_len(total_size).await?;
        drop(file);

        let already_done = checkpoints
            .iter()
            .map(|segment| {
                segment
                    .confirmed_offset
                    .min(segment.range.end.saturating_add(1))
                    .saturating_sub(segment.range.start)
            })
            .sum();
        let aggregate = Arc::new(AtomicU64::new(already_done));
        let worker_cancellation = cancellation.child_token();
        let mut workers = JoinSet::new();
        for checkpoint in checkpoints {
            if checkpoint.confirmed_offset > checkpoint.range.end {
                continue;
            }
            workers.spawn(
                Worker {
                    client: self.client.clone(),
                    probe: probe.clone(),
                    path: temporary_path.to_owned(),
                    checkpoint,
                    cancellation: worker_cancellation.clone(),
                    progress: progress.clone(),
                    aggregate: aggregate.clone(),
                }
                .run(),
            );
        }

        let mut first_error = None;
        while let Some(result) = workers.join_next().await {
            let result = result.map_err(|error| HttpDownloadError::WorkerPanic(error.to_string()));
            if let Err(error) = result.and_then(|result| result) {
                worker_cancellation.cancel();
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(temporary_path)
            .await?;
        file.sync_all().await?;
        Ok(())
    }

    async fn download_sequential(
        &self,
        probe: &HttpProbe,
        temporary_path: &Path,
        cancellation: CancellationToken,
        progress: mpsc::UnboundedSender<DownloadProgress>,
    ) -> Result<(), HttpDownloadError> {
        let mut request = self
            .client
            .get(probe.final_url.clone())
            .header(header::ACCEPT_ENCODING, "identity");
        if let Some(etag) = probe.etag.as_deref().filter(|etag| !etag.starts_with("W/")) {
            request = request.header(header::IF_MATCH, etag);
        } else if let Some(last_modified) = probe.last_modified.as_deref() {
            request = request.header(header::IF_UNMODIFIED_SINCE, last_modified);
        }
        let response = request.send().await?.error_for_status()?;
        if let (Some(expected), Some(actual)) = (probe.total_size, response.content_length())
            && expected != actual
        {
            return Err(HttpDownloadError::BodyLengthMismatch { expected, actual });
        }

        let mut stream = response.bytes_stream();
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(temporary_path)
            .await?;
        let mut written = 0_u64;
        while let Some(chunk) = tokio::select! {
            _ = cancellation.cancelled() => {
                file.sync_data().await?;
                return Err(HttpDownloadError::Cancelled);
            }
            chunk = stream.next() => chunk,
        } {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            written += chunk.len() as u64;
            let _ = progress.send(DownloadProgress {
                segment_index: 0,
                confirmed_offset: None,
                bytes_done: written,
            });
        }
        if let Some(expected) = probe.total_size
            && expected != written
        {
            return Err(HttpDownloadError::BodyLengthMismatch {
                expected,
                actual: written,
            });
        }
        file.sync_all().await?;
        Ok(())
    }
}

struct Worker {
    client: Client,
    probe: HttpProbe,
    path: std::path::PathBuf,
    checkpoint: SegmentCheckpoint,
    cancellation: CancellationToken,
    progress: mpsc::UnboundedSender<DownloadProgress>,
    aggregate: Arc<AtomicU64>,
}

impl Worker {
    async fn run(self) -> Result<(), HttpDownloadError> {
        let start = self.checkpoint.confirmed_offset;
        let end = self.checkpoint.range.end;
        let mut request = self
            .client
            .get(self.probe.final_url.clone())
            .header(header::RANGE, format!("bytes={start}-{end}"))
            .header(header::ACCEPT_ENCODING, "identity");
        if let Some(validator) = self
            .probe
            .etag
            .as_ref()
            .or(self.probe.last_modified.as_ref())
        {
            request = request.header(header::IF_RANGE, validator);
        }
        let response = request.send().await?;
        if response.status() == StatusCode::OK {
            return Err(HttpDownloadError::ResourceChanged);
        }
        if response.status() != StatusCode::PARTIAL_CONTENT {
            return Err(HttpDownloadError::RangeRejected(response.status()));
        }
        validate_content_range(
            response.headers(),
            start,
            end,
            self.probe
                .total_size
                .ok_or(HttpDownloadError::UnknownSize)?,
        )?;

        let mut file = OpenOptions::new().write(true).open(&self.path).await?;
        file.seek(std::io::SeekFrom::Start(start)).await?;
        let mut offset = start;
        let mut durable_offset = start;
        let mut stream = response.bytes_stream();
        loop {
            let next = tokio::select! {
                _ = self.cancellation.cancelled() => {
                    self.checkpoint(&file, offset).await?;
                    return Err(HttpDownloadError::Cancelled);
                }
                chunk = stream.next() => chunk,
            };
            let Some(chunk) = next else { break };
            let chunk = chunk?;
            if offset + chunk.len() as u64 > end + 1 {
                return Err(HttpDownloadError::BodyTooLarge);
            }
            file.write_all(&chunk).await?;
            offset += chunk.len() as u64;
            let bytes_done = self
                .aggregate
                .fetch_add(chunk.len() as u64, Ordering::Relaxed)
                + chunk.len() as u64;
            let _ = self.progress.send(DownloadProgress {
                segment_index: self.checkpoint.index,
                confirmed_offset: None,
                bytes_done,
            });
            if offset.saturating_sub(durable_offset) >= CHECKPOINT_INTERVAL {
                self.checkpoint(&file, offset).await?;
                durable_offset = offset;
            }
        }
        if offset != end + 1 {
            self.checkpoint(&file, offset).await?;
            return Err(HttpDownloadError::BodyTooShort {
                expected: end + 1,
                actual: offset,
            });
        }
        if durable_offset != offset {
            self.checkpoint(&file, offset).await?;
        }
        Ok(())
    }

    async fn checkpoint(
        &self,
        file: &tokio::fs::File,
        confirmed_offset: u64,
    ) -> Result<(), HttpDownloadError> {
        file.sync_data().await?;
        let _ = self.progress.send(DownloadProgress {
            segment_index: self.checkpoint.index,
            confirmed_offset: Some(confirmed_offset),
            bytes_done: self.aggregate.load(Ordering::Relaxed),
        });
        Ok(())
    }
}

fn validate_content_range(
    headers: &header::HeaderMap,
    expected_start: u64,
    expected_end: u64,
    expected_total: u64,
) -> Result<(), HttpDownloadError> {
    let value = headers
        .get(header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes "))
        .ok_or(HttpDownloadError::InvalidContentRange)?;
    let (range, total) = value
        .split_once('/')
        .ok_or(HttpDownloadError::InvalidContentRange)?;
    let (start, end) = range
        .split_once('-')
        .ok_or(HttpDownloadError::InvalidContentRange)?;
    let start = start
        .parse::<u64>()
        .map_err(|_| HttpDownloadError::InvalidContentRange)?;
    let end = end
        .parse::<u64>()
        .map_err(|_| HttpDownloadError::InvalidContentRange)?;
    let total = total
        .parse::<u64>()
        .map_err(|_| HttpDownloadError::InvalidContentRange)?;
    if (start, end, total) != (expected_start, expected_end, expected_total) {
        return Err(HttpDownloadError::InvalidContentRange);
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum HttpDownloadError {
    #[error("网络请求失败：{0}")]
    Request(#[from] reqwest::Error),
    #[error("文件写入失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("任务已暂停")]
    Cancelled,
    #[error("服务器返回完整响应，资源校验器可能已经变化")]
    ResourceChanged,
    #[error("服务器拒绝范围请求：HTTP {0}")]
    RangeRejected(StatusCode),
    #[error("服务器返回了无效的 Content-Range")]
    InvalidContentRange,
    #[error("服务器没有提供文件大小")]
    UnknownSize,
    #[error("响应数据超出请求范围")]
    BodyTooLarge,
    #[error("响应提前结束，期望偏移 {expected}，实际偏移 {actual}")]
    BodyTooShort { expected: u64, actual: u64 },
    #[error("响应长度不一致，期望 {expected} 字节，实际 {actual} 字节")]
    BodyLengthMismatch { expected: u64, actual: u64 },
    #[error("下载 worker 异常退出：{0}")]
    WorkerPanic(String),
}
