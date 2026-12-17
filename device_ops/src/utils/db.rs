//! 通过 database.dll 读取 `database/device.db` 的设备表。
//!
//! 与 device_lib 使用同一套 database FFI（`db_query`），不直接依赖 SQLite crate。

use libloading::Library;
use serde_json::Value;
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::OnceLock;

/// database 库名（`database/device.db`），只能使用 `[A-Za-z0-9_-]`。
pub const DEVICE_DB: &str = "device";

/// database 1.0.5+ 约定 `json_out` 至少 1 MiB。
const OUT_BUF_SIZE: usize = 1024 * 1024;

#[cfg(windows)]
const DATABASE_LIB: &str = "./libary/database.dll";
#[cfg(target_os = "linux")]
const DATABASE_LIB: &str = "./libary/database.so";
#[cfg(target_os = "macos")]
const DATABASE_LIB: &str = "./libary/database.dylib";

type FfiFn = unsafe extern "C" fn(*const c_char, *mut c_char) -> c_int;

static LIB: OnceLock<Library> = OnceLock::new();

fn library() -> Result<&'static Library, (i32, String)> {
    if let Some(lib) = LIB.get() {
        return Ok(lib);
    }
    let lib = unsafe { Library::new(DATABASE_LIB) }
        .map_err(|e| (500100, format!("load {} failed: {}", DATABASE_LIB, e)))?;
    let _ = LIB.set(lib);
    Ok(LIB.get().unwrap())
}

fn map_error(msg: &str) -> (i32, String) {
    if msg.contains("UNIQUE constraint failed") {
        return (409100, msg.to_string());
    }
    if msg.contains("no such table") {
        return (500201, format!("NEED_SETUP: {msg}"));
    }
    (500101, msg.to_string())
}

pub fn query(db: &str, sql: &str) -> Result<Vec<Value>, (i32, String)> {
    let lib = library()?;
    let func: libloading::Symbol<'_, FfiFn> = unsafe {
        lib.get(b"db_query")
            .map_err(|e| (500101, format!("dlsym db_query failed: {}", e)))?
    };

    let body = serde_json::json!({ "path": db, "sql": sql });
    let req = CString::new(body.to_string())
        .map_err(|_| (400102, "request json contains \\0".to_string()))?;
    let mut out = vec![0u8; OUT_BUF_SIZE];
    let ret = unsafe { func(req.as_ptr(), out.as_mut_ptr() as *mut c_char) };

    let text = unsafe { CStr::from_ptr(out.as_ptr() as *const c_char) }
        .to_str()
        .map_err(|e| (500101, format!("invalid utf-8 response: {}", e)))?;
    if text.is_empty() {
        return Err((500101, format!("database returned empty (ret={})", ret)));
    }

    let value: Value = serde_json::from_str(text)
        .map_err(|e| (500101, format!("invalid response: {} ({})", e, text)))?;
    let code = value.get("code").and_then(Value::as_i64).unwrap_or(-1);
    if code != 200 && code != 0 {
        let msg = value
            .get("msg")
            .and_then(Value::as_str)
            .unwrap_or("unknown database error");
        return Err(map_error(msg));
    }
    Ok(value
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}
