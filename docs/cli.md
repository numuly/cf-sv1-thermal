# sv CLI 参考（M4 离线实现；真机未运行）

> **状态边界**：CLI 行为由离线测试/离线门禁验证；真机安装、root/组权限、systemctl reload 与真实 sysfs 读取未执行。M4 完整门禁未关，M2/M3 不标完整通过。

## 1. 入口与命令

`sv` 二进制（`userspace/src/main.rs`）：
- `sv daemon`：运行 daemon（真实运行留待真机轮；本轮不执行；额外参数返回 2）。
- `sv --help` / `sv help` / `sv -h`：打印帮助，退出 0；`sv --version` / `-V`：打印版本，退出 0；无参数打印帮助并退出 2。
- 其他命令走 `cli::run_fs`：`FsBackend` + 默认路径 `/etc/sv/config.toml`、`/run/sv/state.json`；写命令 reload 调用 `Command::new("systemctl").args(["reload","sv"])`。

| 命令 | 参数 | 类型 | 行为 |
|---|---|---|---|
| `status [--json]` | 无位置参数 | 读 | 读 config（缺失/读取失败→`io_error` exit3；解析失败→`invalid_config` exit2）、发现 hwmon、读 telemetry、读 state（缺失→`null`；解析/读取错误→`io_error` exit3）；无需 daemon |
| `doctor [--json]` | 无位置参数 | 检查 | 读 config/hwmon/telemetry/state 并生成 checks；healthy→exit0，unhealthy→exit1；不因 config/state 读取失败提前退出（作为 check false） |
| `tier auto\|power-saver\|balanced\|performance` | 1 个 | 写 | 设置 `[governor] tier` |
| `fan auto\|quiet\|cool\|percent N` | `percent` 需整数 N 1..=100 | 写 | 设置 `[fan]`；`percent` 模式写 `mode="percent"` + `percent=N`，其他模式移除/不写 percent |
| `pl auto\|N` | N 整数 3..=20 | 写 | 设置 `[pl]`；`manual` 模式写 `mode="manual"` + `watts=N`；拒绝 0/2/21/255/ascii/非整数 |
| `turbo auto\|on\|off` | 1 个 | 写 | 设置 `[turbo] mode` |
| `firmware on\|off` | 1 个 | 写 | **`on` = 交还固件 `firmware_handback=true`；`off` = 收回控制 `firmware_handback=false`**（注意语义与直觉相反） |

- flags：`--json`、`--dry-run` 可位于命令前或命令后；其他 `-` 开头 token 视为未知 flag → `invalid_argument` exit2。
- `--dry-run` 仅对写命令有意义：校验参数/配置并返回计划配置，**不写文件、不调用 reload**，data 中 `dry_run:true`；对 `status`/`doctor` 无害地接受但无额外效果。
- 错误：未知命令、未知 flag、缺少/多余位置参数、非法数值（含 pl 0/2/21/255/非法字符、fan percent 0/101）、`status`/`doctor` 多余参数均 `invalid_argument` exit2（`status`/`doctor` 的配置读取/解析问题按上表处理；doctor 的检查失败为 exit1）。

## 2. 退出码与错误码

| 退出码 | 含义 |
|---|---|
| 0 | 成功；或 doctor healthy |
| 1 | doctor unhealthy（检查未全通过） |
| 2 | 参数/未知命令/flag 错误；写命令现有 config 解析失败（`invalid_config`）；status 现有 config 解析失败（`invalid_config`） |
| 3 | I/O 失败（配置/状态读取或写入、backend 错误 `io_error`）；reload 失败（`reload_failed`） |

稳定 `error.code`（实际代码仅产生以下四种；`not_found` 未实现/未使用，不列出）：`invalid_argument`、`invalid_config`、`io_error`、`reload_failed`。`error.message` 为可读文本。

- `--json` 模式下错误 JSON 写到 **stdout**（stderr 为空）；文本模式下错误写到 **stderr**（`error: ...`），stdout 为空。
- doctor 的 `invalid_config`/缺失 config/损坏 state 不返回错误退出码，而是对应 check=false、`healthy:false`、退出 1（JSON 仍为成功 wrapper，`ok:true`、`data.healthy:false`）。

## 3. JSON 形状（`schema_version=1`）

成功（包括 doctor unhealthy，仅退出码不同）：
```json
{"schema_version":1,"ok":true,"command":"status","data":{}}
```
失败：
```json
{"schema_version":1,"ok":false,"command":"pl","error":{"code":"invalid_argument","message":"pl watts 21 out of range 3..=20"}}
```

- `status` data：`{"config":{...},"telemetry":{...},"state":{...或null}}`。`config` 含 `version`、`firmware_handback`、`tier`、`fan{mode[,percent]}`、`pl{mode[,watts]}`、`turbo`；`telemetry` 含 `hwmon`、`temps_c`[5, 缺失 null]、`skin_c`/`vr_c`/`die_c`、`errors{acpi_errors,invalid_temp,watchdog_timeouts,thermal_trips,die_source,last_reason}`、`ownership`、`heartbeat`、`observed_curve`、`observed_pl_uw`、`rapl_energy_uj`、`rapl_max_uj`、`on_battery`、`battery_present`、`ppd_maybe`、`no_turbo`；缺失 state 输出 `null`（非恒 null 遗留字段；state 文件存在时原样嵌入其 JSON）。
- `doctor` data：`{"healthy":bool,"checks":{"config":bool,"hwmon":bool,"ownership":bool,"errors":bool,"state":bool,"rapl":bool,"no_turbo":bool},"ppd_maybe":bool,"config":{...或null},"state":{...或null}}`。
  - `config`：文件存在且严格解析成功（缺失/非法/读取失败 → false；doctor 不因缺失 config 直接写错误）。`status` 对缺失 config 返回 `io_error` exit3。
  - `hwmon`：发现 `name=panasonic_ec` 的 hwmon 目录。
  - `ownership`：telemetry 中 ownership 可读（Some）。
  - `errors`：`acpi_errors == 0` 且 `invalid_temp == 0`（两者缺失也 false）。
  - `state`：`read_state` 返回 Ok（文件缺失视为 Ok(None)，daemon 未运行时可通过；解析/读取错误 false）。
  - `rapl`：`energy_uj` 与 `max_energy_range_uj` 都可读。
  - `no_turbo`：`intel_pstate/no_turbo` 可读。
  - `ppd_maybe`：仅报告，不影响 healthy。
- 写命令 data：`{"action":"tier|fan|pl|turbo|firmware","dry_run":bool,"config":{...计划/新配置}}`。成功文本包含 `updated <action>`/`dry-run: would update <action>` 与 TOML；dry-run 不写文件/不 reload。

## 4. 写命令配置流程

1. 读取现有 `/etc/sv/config.toml`：若文件不存在（`backend.exists` 为 false）→ 使用默认 `Config`；若存在但解析失败 → `invalid_config` exit2，**不覆盖**文件、不 reload；读取 I/O 失败 → `io_error` exit3。
2. 参数校验 + `set_*` 校验（范围/枚举）；失败 `invalid_argument` exit2（`set_tier` 等自身错误映射为 `invalid_argument`；解析/读取现有配置非法为 `invalid_config`）。
3. `--dry-run`：返回计划配置，结束。
4. 非 dry-run：`Config::write_atomic` 原子写 `/etc/sv/config.toml`（同目录临时文件 + sync + rename；权限显式 0644；生产需 root 写权限）。写失败 → `io_error` exit3。
5. 调用 reload hook（默认 `systemctl reload sv`）；失败 → `reload_failed` exit3。**注意：此时配置文件已经更新**，只是 daemon 未成功 reload；修复 reload 问题后需重新触发或再次执行写命令。测试通过注入 closure 验证，不调用真实 systemctl。
6. 读命令（status/doctor）不依赖 daemon；写命令只修改配置并请求 reload，不直接写 sysfs/EC。CLI 无自定义 socket/IPC/网络；不写 EPP/platform_profile；不直接调用 EC/ACPI。读 sysfs 需要 root 或 `sv` 组权限（离线测试为 mock）。

## 5. 示例

```sh
sv status --json
sv doctor --json             # healthy=0；unhealthy=1
sv tier performance --json   # 原子写配置 + reload
sv fan percent 55 --dry-run --json
sv pl 12 --json              # 2/21/255/abc 拒绝 exit2 且不覆盖
sv firmware on --json        # 交还固件 handback=true
sv firmware off --json       # 收回控制 handback=false
```

## 6. 未验证边界

- 未在真机运行 CLI/daemon、未执行真实 `systemctl reload sv`、未修改真实 `/etc/sv/config.toml`；未验证真实 sysfs 权限与 PPD 状态。
- 离线测试覆盖 mock backend/tempdir；真机路径/权限/服务集成留待 verifier 前置后的 M4 真机轮。
