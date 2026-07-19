mod host;
mod rpc;

use std::{path::PathBuf, sync::Arc, time::Duration};

use host::{EngineHost, RpcApplicationError};
use rpc::{
    RpcRequest, SharedWriter, write_error, write_notification, write_parse_error, write_result,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader, BufWriter};

const MAX_RPC_LINE_BYTES: usize = 8 * 1024 * 1024;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "dlv_sidecar=info,dlv_core=info".into()),
        )
        .init();

    let data_dir = match data_directory() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    let host = match EngineHost::open(&data_dir).await {
        Ok(host) => host,
        Err(error) => {
            eprintln!("下载引擎初始化失败：{error}");
            std::process::exit(3);
        }
    };
    let writer: SharedWriter =
        Arc::new(tokio::sync::Mutex::new(BufWriter::new(tokio::io::stdout())));
    let http_events = spawn_http_events(host.clone(), writer.clone());
    let torrent_events = spawn_torrent_events(host.clone(), writer.clone());

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if line.len() > MAX_RPC_LINE_BYTES {
            write_parse_error(&writer, "RPC 消息超过大小限制").await;
            continue;
        }
        let request = match serde_json::from_str::<RpcRequest>(&line) {
            Ok(request) if request.jsonrpc == "2.0" => request,
            Ok(_) => {
                write_parse_error(&writer, "只支持 JSON-RPC 2.0").await;
                continue;
            }
            Err(_) => {
                write_parse_error(&writer, "无法解析 RPC 消息").await;
                continue;
            }
        };
        if request.method == "system.shutdown" {
            write_result(&writer, request.id, serde_json::json!({ "accepted": true })).await;
            break;
        }
        let host = host.clone();
        let writer = writer.clone();
        tokio::spawn(async move {
            match host.dispatch(&request.method, request.params).await {
                Ok(result) => write_result(&writer, request.id, result).await,
                Err(error) => write_error(&writer, request.id, error).await,
            }
        });
    }

    http_events.abort();
    torrent_events.abort();
    host.shutdown().await;
}

fn data_directory() -> Result<PathBuf, String> {
    let mut args = std::env::args_os().skip(1);
    while let Some(argument) = args.next() {
        if argument == "--data-dir" {
            return args
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| "--data-dir 缺少目录参数".into());
        }
        if argument == "--version" {
            println!("{}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
    }
    Err("必须指定 --data-dir".into())
}

fn spawn_http_events(host: Arc<EngineHost>, writer: SharedWriter) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut events = host.subscribe_http();
        loop {
            match events.recv().await {
                Ok(task) => {
                    write_notification(&writer, "task.upsert", serde_json::json!({ "task": task }))
                        .await;
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

fn spawn_torrent_events(
    host: Arc<EngineHost>,
    writer: SharedWriter,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(500));
        loop {
            interval.tick().await;
            for task in host.torrent_tasks() {
                write_notification(&writer, "task.upsert", serde_json::json!({ "task": task }))
                    .await;
            }
        }
    })
}

#[allow(dead_code)]
fn invalid_request(message: &str) -> RpcApplicationError {
    RpcApplicationError {
        code: -32600,
        message: message.into(),
    }
}

#[allow(dead_code)]
fn _value(_: Value) {}
