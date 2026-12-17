//! `ssh_exec`：按设备编号读取凭据，通过 SSH 在真实设备上执行命令。

use std::ffi::c_char;
use std::time::Duration;

use serde_json::Value;

use crate::utils::cjson::{parse_json_input, write_error, write_success};
use crate::utils::{device, ssh};

const DEFAULT_TIMEOUT_MS: u64 = 30_000;
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 120_000;

#[unsafe(no_mangle)]
pub extern "C" fn post_ssh_exec(json_in: *const c_char, json_out: *mut c_char) -> i32 {
    let input: Value = match parse_json_input(json_in) {
        Ok(value) => value,
        Err((code, msg)) => return write_error(json_out, code, &msg),
    };

    let Some(device_uuid) = input.get("device_uuid").and_then(Value::as_str) else {
        return write_error(json_out, 400103, "device_uuid 字段缺失或不是字符串");
    };
    let Some(commands) = input.get("commands").and_then(Value::as_str) else {
        return write_error(json_out, 400103, "commands 字段缺失或不是字符串");
    };
    if commands.trim().is_empty() {
        return write_error(json_out, 400103, "commands 不能为空");
    }

    let timeout_ms = input
        .get("timeout_ms")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);

    let credential = match device::load(device_uuid) {
        Ok(value) => value,
        Err((code, msg)) => return write_error(json_out, code, &msg),
    };

    println!(
        "[device_ops] ssh_exec: device={} ({} {}:{}), timeout_ms={}",
        credential.name,
        device_uuid,
        credential.host,
        credential.port,
        timeout_ms
    );

    let target = ssh::SshTarget {
        host: credential.host,
        port: credential.port,
        user: credential.user,
        password: credential.password,
    };

    match ssh::execute(&target, commands, Duration::from_millis(timeout_ms)) {
        Ok(data) => write_success(json_out, data),
        Err((code, msg)) => write_error(json_out, code, &msg),
    }
}
