# device_ops FFI

`device_ops` 通过 SSH 在真实设备上执行命令，编译为 `cdylib`
（`device_ops.dll` / `libdevice_ops.so` / `libdevice_ops.dylib`），
由 cyctron 通过 `POST /device_ops` + `FFI-Symbol: ssh_exec` 调用。

只导出一个符号：`post_ssh_exec`。

## 1. 调用约定

```c
int (*)(const char *json_in, char *json_out);
```

| 约定 | 说明 |
| --- | --- |
| 输入 | NUL 结尾的 UTF-8 JSON |
| 输出 | 调用方提供 1,048,576 字节缓冲区（含结尾 NUL） |
| 返回值 | `0` 已写入；`-1` 输出指针为空；`-2` 缓冲区不足 |
| 响应 | `{"code":200,"data":{...},"msg":"success"}`；失败时 `code != 200`，读取 `msg` |

HTTP 形态：

```http
POST http://127.0.0.1:44944/device_ops
Content-Type: application/libary
FFI-Symbol: ssh_exec

{"device_uuid": "a72709ed-efec-4580-ac4e-acf19bb31703", "commands": "uname -a"}
```

## 2. 接口

### 2.1 `ssh_exec`

请求：

| 字段 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `device_uuid` | string | 是 | `device` 表的 `uuid`，用于读取 `ip` / `port` / `account` / `password` |
| `commands` | string | 是 | 在目标设备执行的命令，由远端 shell 解析 |
| `timeout_ms` | integer | 否 | 总超时毫秒，默认 `30000`，限制 `1000..=120000` |

响应 `data`：

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `exit_code` | integer | 远端退出码；未收到 ExitStatus 时为 `-1` |
| `stdout` | string | 标准输出（最多 1 MiB） |
| `stderr` | string | 标准错误（最多 1 MiB） |
| `stdout_truncated` / `stderr_truncated` | bool | 是否被 1 MiB 限制截断 |
| `host` / `port` | string / integer | 实际连接目标 |

## 3. 错误码

| 码 | 含义 |
| --- | --- |
| `200` | 成功；远端命令失败看 `data.exit_code` |
| `400100` | `json_in` 为空指针 |
| `400101` | 请求不是 UTF-8 |
| `400102` | 请求 JSON 非法 |
| `400103` | `device_uuid` / `commands` 缺失、类型错误或为空 |
| `404100` | 设备不存在 |
| `400201` | 设备未配置 IP / 账号 / 密码，或 IP 含空白 |
| `500100` | tokio runtime 创建失败 |
| `500101` | database / SSH 连接 / 认证 / 执行失败 |
| `500102` | SSH 连接或执行超时 |
| `500201` | device 表不存在（`NEED_SETUP:`） |

## 4. 实现

| 文件 | 内容 |
| --- | --- |
| `src/ffi/ssh_exec.rs` | `post_ssh_exec` 参数校验、凭据读取与调用 |
| `src/utils/device.rs` | 通过 `database.dll` 的 `db_query` 读取设备凭据 |
| `src/utils/ssh.rs` | russh 密码认证、exec 通道与输出收集（含超时、截断） |
| `src/utils/cjson.rs` | JSON 协议与 1 MiB 输出缓冲 |
| `src/utils/db.rs` | `database.dll` FFI 封装 |

依赖：`russh = "0.66"`（`ring` 加密后端）、`tokio`、`serde_json`、`libloading`。
