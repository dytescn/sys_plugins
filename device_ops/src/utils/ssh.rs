//! SSH 命令执行（russh，密码认证）。
//!
//! 每次调用独立连接目标设备，执行一条命令后断开；整体受 timeout 控制。

use std::sync::Arc;
use std::time::Duration;

use russh::client::{self, Handler};
use russh::keys::PublicKeyOrCertificate;
use russh::ChannelMsg;
use serde_json::{json, Value};

/// 单侧输出最多保留 1 MiB，超出部分丢弃并标记截断。
const MAX_CAPTURE: usize = 1024 * 1024;

struct AcceptAnyKey;

impl Handler for AcceptAnyKey {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // 内网设备管理场景：首次连接不依赖 known_hosts。
        Ok(true)
    }
}

pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

fn append_limited(buf: &mut Vec<u8>, chunk: &[u8], truncated: &mut bool) {
    if buf.len() >= MAX_CAPTURE {
        *truncated = true;
        return;
    }
    let remaining = MAX_CAPTURE - buf.len();
    if chunk.len() > remaining {
        buf.extend_from_slice(&chunk[..remaining]);
        *truncated = true;
    } else {
        buf.extend_from_slice(chunk);
    }
}

/// 同步入口：在独立 tokio runtime 上执行 SSH 命令，返回结果 JSON。
pub fn execute(
    target: &SshTarget,
    command: &str,
    timeout: Duration,
) -> Result<Value, (i32, String)> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .map_err(|e| (500100, format!("创建 tokio runtime 失败: {e}")))?;
    rt.block_on(async move {
        match tokio::time::timeout(timeout, run(target, command)).await {
            Ok(result) => result,
            Err(_) => Err((
                500102,
                format!("SSH 执行超时（{} ms）", timeout.as_millis()),
            )),
        }
    })
}

async fn run(target: &SshTarget, command: &str) -> Result<Value, (i32, String)> {
    let config = Arc::new(client::Config {
        inactivity_timeout: None,
        ..Default::default()
    });

    let mut session = client::connect(
        config,
        (target.host.as_str(), target.port),
        AcceptAnyKey,
    )
    .await
    .map_err(|e| {
        (
            500101,
            format!("SSH 连接 {}:{} 失败: {}", target.host, target.port, e),
        )
    })?;

    let auth = session
        .authenticate_password(target.user.as_str(), target.password.as_str())
        .await
        .map_err(|e| (500101, format!("SSH 认证失败: {e}")))?;
    if !auth.success() {
        return Err((
            500101,
            format!(
                "SSH 认证失败：用户 {} 的密码不正确或认证方式不被设备接受",
                target.user
            ),
        ));
    }

    let mut channel = session
        .channel_open_session()
        .await
        .map_err(|e| (500101, format!("打开 SSH 会话失败: {e}")))?;

    channel
        .exec(true, command)
        .await
        .map_err(|e| (500101, format!("发送远程命令失败: {e}")))?;

    let mut stdout: Vec<u8> = Vec::new();
    let mut stderr: Vec<u8> = Vec::new();
    let mut stdout_truncated = false;
    let mut stderr_truncated = false;
    let mut exit_code: Option<u32> = None;

    while let Some(msg) = channel.wait().await {
        match msg {
            ChannelMsg::Data { data } => {
                append_limited(&mut stdout, data.as_ref(), &mut stdout_truncated);
            }
            ChannelMsg::ExtendedData { data, ext } => {
                if ext == 1 {
                    append_limited(&mut stderr, data.as_ref(), &mut stderr_truncated);
                }
            }
            ChannelMsg::ExitStatus { exit_status } => {
                exit_code = Some(exit_status);
            }
            _ => {}
        }
    }

    let _ = session
        .disconnect(russh::Disconnect::ByApplication, "", "en")
        .await;

    Ok(json!({
        "exit_code": exit_code.map(i64::from).unwrap_or(-1),
        "stdout": String::from_utf8_lossy(&stdout).into_owned(),
        "stderr": String::from_utf8_lossy(&stderr).into_owned(),
        "stdout_truncated": stdout_truncated,
        "stderr_truncated": stderr_truncated,
        "host": target.host,
        "port": target.port,
    }))
}
