use reqwest::{Client, StatusCode, header};
use thiserror::Error;
use url::Url;

use crate::security::{UrlPolicy, UrlPolicyError};

#[derive(Debug, Clone)]
pub struct HttpProbe {
    pub final_url: Url,
    pub total_size: Option<u64>,
    pub supports_ranges: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub suggested_name: String,
}

pub async fn probe(
    client: &Client,
    policy: &UrlPolicy,
    input: &str,
) -> Result<HttpProbe, ProbeError> {
    let mut url = policy.validate(input).await?;
    for _ in 0..=5 {
        let response = client
            .get(url.clone())
            .header(header::RANGE, "bytes=0-0")
            .header(header::ACCEPT_ENCODING, "identity")
            .send()
            .await?;

        if response.status().is_redirection() {
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or(ProbeError::InvalidRedirect)?;
            let next = url
                .join(location)
                .map_err(|_| ProbeError::InvalidRedirect)?;
            url = policy.validate(next.as_str()).await?;
            continue;
        }

        if !response.status().is_success() {
            return Err(ProbeError::HttpStatus(response.status()));
        }

        let headers = response.headers();
        let etag = header_text(headers, header::ETAG);
        let last_modified = header_text(headers, header::LAST_MODIFIED);
        let (supports_ranges, total_size) = if response.status() == StatusCode::PARTIAL_CONTENT {
            let content_range = header_text(headers, header::CONTENT_RANGE)
                .ok_or(ProbeError::InvalidContentRange)?;
            (true, Some(parse_total_size(&content_range)?))
        } else {
            (false, response.content_length())
        };
        return Ok(HttpProbe {
            suggested_name: suggested_name(&url),
            final_url: url,
            total_size,
            supports_ranges,
            etag,
            last_modified,
        });
    }
    Err(ProbeError::TooManyRedirects)
}

fn parse_total_size(value: &str) -> Result<u64, ProbeError> {
    let (range, total) = value
        .strip_prefix("bytes ")
        .and_then(|value| value.split_once('/'))
        .ok_or(ProbeError::InvalidContentRange)?;
    if range != "0-0" {
        return Err(ProbeError::InvalidContentRange);
    }
    total.parse().map_err(|_| ProbeError::InvalidContentRange)
}

fn header_text(headers: &header::HeaderMap, name: header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn suggested_name(url: &Url) -> String {
    url.path_segments()
        .and_then(|mut parts| parts.next_back())
        .filter(|name| !name.is_empty())
        .unwrap_or("download")
        .to_owned()
}

#[derive(Debug, Error)]
pub enum ProbeError {
    #[error(transparent)]
    Policy(#[from] UrlPolicyError),
    #[error("网络请求失败：{0}")]
    Request(#[from] reqwest::Error),
    #[error("服务器返回 HTTP {0}")]
    HttpStatus(StatusCode),
    #[error("服务器返回了无效的 Content-Range")]
    InvalidContentRange,
    #[error("服务器返回了无效的重定向")]
    InvalidRedirect,
    #[error("重定向次数超过限制")]
    TooManyRedirects,
}
