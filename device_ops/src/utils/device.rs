//! 读取设备记录中的 SSH 连接信息（IP / 端口 / 账号 / 密码）。

use serde_json::Value;

use crate::utils::db;

/// 连接目标（密码只在插件内部使用，不写入响应或日志）。
#[derive(Clone)]
pub struct DeviceCredential {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

fn text(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

fn sql_escape(value: &str) -> String {
    value.replace('\'', "''")
}

/// 按设备 uuid 读取连接凭据；缺少必要字段时返回明确错误码。
pub fn load(device_uuid: &str) -> Result<DeviceCredential, (i32, String)> {
    let uuid = device_uuid.trim();
    if uuid.is_empty() {
        return Err((400103, "device_uuid 不能为空".to_string()));
    }

    let sql = format!(
        "SELECT name, ip, port, account, password FROM device WHERE uuid = '{}' LIMIT 1",
        sql_escape(uuid)
    );
    let rows = db::query(db::DEVICE_DB, &sql)?;
    let Some(row) = rows.first() else {
        return Err((404100, format!("设备不存在: {}", uuid)));
    };

    let host = text(row, "ip");
    if host.is_empty() {
        return Err((400201, "设备未配置 IP / 主机名".to_string()));
    }
    let user = text(row, "account");
    if user.is_empty() {
        return Err((400201, "设备未配置登录账号（请在设备编辑中填写后重试）".to_string()));
    }
    let password = text(row, "password");
    if password.is_empty() {
        return Err((400201, "设备未配置登录密码（请在设备编辑中填写后重试）".to_string()));
    }
    if host.chars().any(char::is_whitespace) {
        return Err((400201, "设备 IP / 主机名包含空白字符".to_string()));
    }

    let raw_port = row.get("port").and_then(Value::as_i64).unwrap_or(0);
    let port = if (1..=65535).contains(&raw_port) {
        raw_port as u16
    } else {
        22
    };

    Ok(DeviceCredential {
        name: text(row, "name"),
        host,
        port,
        user,
        password,
    })
}
