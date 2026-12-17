//! device_ops：通过 SSH 在真实设备上执行命令的 MCP 能力库。
//!
//! 导出 C ABI `post_ssh_exec`，由 cyctron 通过 `POST /device_ops` +
//! `FFI-Symbol: ssh_exec` 调用。

pub mod ffi;
pub mod utils;

pub use ffi::*;
