# device_ops

通过 SSH 在真实设备上执行命令的设计插件（`sys_plugins`）。

| 项 | 内容 |
| --- | --- |
| 包名 | `device_ops` |
| 版本 | `0.1.0` |
| 类型 | `design_plugins`（`plugins_type: sys_plugins`） |
| 产物 | `target/release/device_ops.dll` / `libdevice_ops.so` / `libdevice_ops.dylib` |
| HTTP 端点 | `POST http://127.0.0.1:44944/device_ops` |
| FFI 符号 | `ssh_exec`（导出函数 `post_ssh_exec`） |
| 工具数 | 1（`ssh_exec`） |

## 1. 功能

`ssh_exec` 根据 `device_uuid` 从 `database/device.db` 的 `device` 表读取
`ip` / `port` / `account` / `password`，通过 SSH（russh，密码认证）连接设备并
执行 `commands`，返回：

```json
{
  "code": 200,
  "data": {
    "exit_code": 0,
    "stdout": "...",
    "stderr": "",
    "stdout_truncated": false,
    "stderr_truncated": false,
    "host": "192.168.1.229",
    "port": 22
  },
  "msg": "success"
}
```

- 凭据来自设备库，不会通过接口返回，也不写入日志；
- 每次调用独立连接并断开，整体受 `timeout_ms`（默认 30000，最大 120000）控制；
- 单侧输出最多保留 1 MiB，超出截断并置位 `*_truncated`；
- 首次连接接受任意 SSH 主机密钥（内网设备管理场景，不依赖 `known_hosts`）。

## 2. 调用

```http
POST http://127.0.0.1:44944/device_ops
Content-Type: application/libary
FFI-Symbol: ssh_exec

{"device_uuid": "a72709ed-...", "commands": "uname -a", "timeout_ms": 30000}
```

## 3. 错误码

| code | 含义 |
| --- | --- |
| `200` | SSH 命令已执行；远端退出码非零看 `data.exit_code` |
| `400100` / `400101` / `400102` | 请求为空 / 非 UTF-8 / JSON 非法 |
| `400103` | 缺少 `device_uuid` / `commands` 或为空 |
| `404100` | 设备不存在 |
| `400201` | 设备未配置 IP / 账号 / 密码，或 IP 非法 |
| `500100` / `500101` | runtime / database / SSH 连接或认证失败 |
| `500102` | SSH 连接或执行超时 |
| `500201` | device 表不存在（需先执行 device_lib setup） |

## 4. 构建

```bash
cargo build --release
# Windows: target/release/device_ops.dll
# Linux/macOS: 构建后复制 libdevice_ops.{so,dylib} 为 device_ops.{so,dylib}
cargo test
```

本地安装：把本目录复制到 `<应用根>/plugins/device_ops/`，并把产物复制到
`<应用根>/libary/device_ops.dll`。cyctron 按 `./libary/device_ops.dll` +
`post_<FFI-Symbol>` 加载。

## 5. 约束与安全

- 命令在目标设备上**真实执行**（不是沙盒），关机 / 重启 / 删除等破坏性操作
  必须由调用方（chat_ui 设备对话）先向用户二次确认；
- 目标设备默认 shell 解析命令：Windows 为 cmd / PowerShell，Linux/Unix 为 sh；
- 密码以明文保存在 `device.db`（由 device_lib 管理，API 返回时掩码为 `****`），
  本插件只在服务进程内读取；
- 不校验主机密钥，仅适用于可信内网。
