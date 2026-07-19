use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{
    io::{AsyncWriteExt, BufWriter, Stdout},
    sync::Mutex,
};

use crate::host::RpcApplicationError;

pub type SharedWriter = Arc<Mutex<BufWriter<Stdout>>>;

#[derive(Debug, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Serialize)]
struct RpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Serialize)]
struct RpcError {
    code: i32,
    message: String,
}

#[derive(Serialize)]
struct RpcNotification<'a> {
    jsonrpc: &'static str,
    method: &'a str,
    params: Value,
}

pub async fn write_result(writer: &SharedWriter, id: Value, result: Value) {
    write_json(
        writer,
        &RpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        },
    )
    .await;
}

pub async fn write_error(writer: &SharedWriter, id: Value, error: RpcApplicationError) {
    write_json(
        writer,
        &RpcResponse {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(RpcError {
                code: error.code,
                message: error.message,
            }),
        },
    )
    .await;
}

pub async fn write_parse_error(writer: &SharedWriter, message: &str) {
    write_json(
        writer,
        &RpcResponse {
            jsonrpc: "2.0",
            id: Value::Null,
            result: None,
            error: Some(RpcError {
                code: -32700,
                message: message.into(),
            }),
        },
    )
    .await;
}

pub async fn write_notification(writer: &SharedWriter, method: &str, params: Value) {
    write_json(
        writer,
        &RpcNotification {
            jsonrpc: "2.0",
            method,
            params,
        },
    )
    .await;
}

async fn write_json(writer: &SharedWriter, value: &impl Serialize) {
    let Ok(mut line) = serde_json::to_vec(value) else {
        return;
    };
    line.push(b'\n');
    let mut output = writer.lock().await;
    if output.write_all(&line).await.is_ok() {
        let _ = output.flush().await;
    }
}
