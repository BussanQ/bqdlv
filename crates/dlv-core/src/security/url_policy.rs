use std::net::{IpAddr, ToSocketAddrs};

use thiserror::Error;
use url::Url;

#[derive(Debug, Clone)]
pub struct UrlPolicy {
    allow_private_networks: bool,
}

impl Default for UrlPolicy {
    fn default() -> Self {
        Self {
            allow_private_networks: false,
        }
    }
}

impl UrlPolicy {
    pub const fn allow_private_networks() -> Self {
        Self {
            allow_private_networks: true,
        }
    }

    pub async fn validate(&self, input: &str) -> Result<Url, UrlPolicyError> {
        let url =
            Url::parse(input).map_err(|error| UrlPolicyError::InvalidUrl(error.to_string()))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(UrlPolicyError::UnsupportedScheme);
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(UrlPolicyError::CredentialsNotAllowed);
        }
        let host = url
            .host_str()
            .ok_or(UrlPolicyError::MissingHost)?
            .to_owned();
        let port = url
            .port_or_known_default()
            .ok_or(UrlPolicyError::MissingPort)?;
        let addresses = tokio::task::spawn_blocking(move || {
            (host.as_str(), port)
                .to_socket_addrs()
                .map(|items| items.map(|item| item.ip()).collect::<Vec<_>>())
        })
        .await
        .map_err(|error| UrlPolicyError::Dns(error.to_string()))?
        .map_err(|error| UrlPolicyError::Dns(error.to_string()))?;

        if addresses.is_empty() {
            return Err(UrlPolicyError::Dns("域名没有可用地址".into()));
        }
        if !self.allow_private_networks && addresses.iter().any(|address| !is_public(*address)) {
            return Err(UrlPolicyError::BlockedAddress);
        }
        Ok(url)
    }
}

fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => {
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_broadcast()
                || ip.is_unspecified()
                || ip.octets()[0] == 0
                || ip.octets()[0] >= 224)
        }
        IpAddr::V6(ip) => {
            !(ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_unique_local()
                || ip.is_unicast_link_local())
        }
    }
}

#[derive(Debug, Error)]
pub enum UrlPolicyError {
    #[error("URL 无效：{0}")]
    InvalidUrl(String),
    #[error("仅支持 HTTP 和 HTTPS")]
    UnsupportedScheme,
    #[error("URL 中不能包含用户名或密码")]
    CredentialsNotAllowed,
    #[error("URL 缺少主机名")]
    MissingHost,
    #[error("无法确定目标端口")]
    MissingPort,
    #[error("域名解析失败：{0}")]
    Dns(String),
    #[error("目标地址属于本机、局域网或保留网络，已被安全策略阻止")]
    BlockedAddress,
}

#[cfg(test)]
mod tests {
    use super::UrlPolicy;

    #[tokio::test]
    async fn rejects_non_http_schemes() {
        let error = UrlPolicy::default()
            .validate("file:///etc/passwd")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("HTTP"));
    }

    #[tokio::test]
    async fn test_policy_can_allow_local_fixture() {
        let url = UrlPolicy::allow_private_networks()
            .validate("http://127.0.0.1:8080/file")
            .await
            .unwrap();
        assert_eq!(url.host_str(), Some("127.0.0.1"));
    }
}
