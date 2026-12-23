# sv CLI 参考（M4 离线 + M4-6 真机实测；M4 最终 PASS 收口 + M5 完成 + M6 最终收口）

> **状态边界（当前，2026-12-23）**：CLI/daemon 行为已由离线测试/门禁及 M4-6A/6B 真机实测验证（M4-5 verifier PASS 接受 `7e2e076`+`a141b1f`；真机部署/权限/服务/CLI/security 3.9 OK/故障演练/soak 1994s 384 样本/回滚+purge/重装/最终 184s 36 样本短观察通过），且最终独立 verifier 已确认 M4-6 真机/代码/证据/当前活机状态 PASS；**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口**：cold boot/重启后 udev/no_turbo 时序（已由 M6D 56 cold boot 验证关闭）；真实高负载/长时热 soak（M6-3 因 VR 51.25 °C 硬停止线 185.3 s 安全停止，waiver 保留）；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP（当前位置：kernel `7.0.0-56-generic`、`sv 0.1.0-2`、MainPID 848、AC 在线 balanced/17W/no_turbo=0；实时为准）；旧栈保持卸载/备份未改/未恢复。M5 文档/报告完成（`docs/upstream.md`、`docs/test-report.md`；可选 `sv-tray` defer/not implemented；无待 verifier）。**M6 当前状态**：M6-1 PASS；M6B PASS（独立 verifier；DKMS-only `0.1.0-2`、当时 48/56 DKMS installed；当前仅 56 installed，48 内核/headers 于 2026-12-23 07:59 被用户 purge，当前仅 56、无 48 备用）；M6C/M6D PASS（独立 verifier；真实 cold boot 56、modules-load 先于服务、权限 0664 root:sv+sv 写测试 rc0、managed/doctor healthy，cold boot 时序 waiver 关闭）；M6-3 NOT MET/M6-4 PARTIAL（waiver 保留）；不宣称 M0–M6 全部完整通过，M2/M3 不标完整通过（M3 G 项 SKIPPED、M2 carry-over 保留）。

## 1. 入口与命令

`sv` 二进制（`userspace/src/main.rs`）：
- `sv daemon`：运行 daemon（M4-6A/6B 真机已实际运行/故障演练；额外参数退出 2）。启动失败、tick 失败、shutdown 失败退出码 **2**（systemd `RestartPreventExitStatus=2` 阻止失败重启振荡）；正常 SIGTERM/SIGINT shutdown 退出 0；SIGHUP reload 失败只记录并继续等待下一次 SIGHUP。
- `sv --help` / `sv help` / `sv -h`：帮助退出 0；`sv --version` / `-V`：版本退出 0；无参数打印帮助退出 2。
- 其他命令走 `cli::run_fs`：`FsBackend` + 默认路径 `/etc/sv/config.toml`、`/run/sv/state.json`；写命令 reload 调用 `Command::new("systemctl").args(["reload","sv"])`，systemd 单元 `ExecReload=/bin/kill -HUP $MAINPID` 将其转为 daemon SIGHUP。

| 命令 | 参数 | 类型 | 行为 |
|---|---|---|---|
| `status [--json]` | 无位置参数 | 读 | 读 config（缺失/读取失败→`io_error` exit3；解析失败→`invalid_config` exit2）、发现 hwmon、读 telemetry、读 state（缺失→`null`；解析/读取错误→`io_error` exit3）；无需 daemon |
| `doctor [--json]` | 无位置参数 | 检查 | 读 config/hwmon/telemetry/state 并生成 checks；healthy→exit0，unhealthy→exit1；不因 config/state/errors 读取失败提前退出（对应 check false） |
| `tier auto\|power-saver\|balanced\|performance` | 1 个 | 写 | 设置 `[governor] tier` |
| `fan auto\|quiet\|cool\|percent N` | `percent` 需整数 N 1..=100 | 写 | 设置 `[fan]`；percent 写 mode+percent，其他模式不写 percent |
| `pl auto\|N` | N 整数 3..=20 | 写 | 设置 `[pl]`；manual 写 mode+watts；拒绝 0/2/21/255/非整数 |
| `turbo auto\|on\|off` | 1 个 | 写 | 设置 `[turbo] mode` |
| `firmware on\|off` | 1 个 | 写 | **`on`=交还固件 `firmware_handback=true`；`off`=收回控制 `false`**（与直觉相反） |

- flags：`--json`、`--dry-run` 可在命令前/后；其他 `-` 开头为未知 flag → `invalid_argument` exit2。
- `--dry-run` 仅写命令有意义：校验并返回计划配置，不写文件、不调用 reload；data 中 `dry_run:true`。
- 错误：未知命令/flag、缺少/多余参数、非法数值（pl 0/2/21/255/非整数、fan percent 0/101）、status/doctor 多余参数均 `invalid_argument` exit2；status/doctor 的配置读取/解析见下。

## 2. 退出码与错误码

| 退出码 | 含义 |
|---|---|
| 0 | 成功；或 doctor healthy；正常 daemon signal shutdown |
| 1 | doctor unhealthy（检查未全通过） |
| 2 | 参数/未知命令/flag；写命令或 status 现有 config 解析失败（`invalid_config`）；`sv daemon` 启动/tick/shutdown 失败；`sv daemon` 多余参数 |
| 3 | `io_error`（配置/状态读写、backend 错误）或 `reload_failed`（CLI 写配置后 reload 失败） |

- 稳定 `error.code` 实际仅四种：`invalid_argument`、`invalid_config`、`io_error`、`reload_failed`（`not_found` 未实现/未使用，不输出）。
- `--json` 错误 JSON 输出到 **stdout**（stderr 空）；文本模式错误到 **stderr**（`error: ...`）。doctor unhealthy 仍是 JSON 成功 wrapper（`ok:true`、`data.healthy:false`、退出 1）。
- doctor 的非法/缺失 config、损坏 state、缺失 errors 字段不返回错误退出码，而是对应 check=false → `healthy:false`、退出 1。

## 3. JSON 形状（`schema_version=1`）

成功：
```json
{"schema_version":1,"ok":true,"command":"status","data":{}}
```
失败：
```json
{"schema_version":1,"ok":false,"command":"pl","error":{"code":"invalid_argument","message":"pl watts 21 out of range 3..=20"}}
```

- `status` data：`{"config":{...},"telemetry":{...},"state":{...或null}}`。config 含 version/firmware_handback/tier/fan/pl/turbo；telemetry 含 hwmon、temps_c[5, 缺失 null]、skin_c/vr_c/die_c、errors{acpi_errors,invalid_temp,watchdog_timeouts,thermal_trips,die_source,last_reason}、ownership、heartbeat、observed_curve、observed_pl_uw、rapl_energy_uj、rapl_max_uj、on_battery、battery_present、ppd_maybe、no_turbo；state 缺失为 `null`（非恒 null 遗留字段）。
- `doctor` data：`{"healthy":bool,"checks":{...},"ppd_maybe":bool,"config":{...或null},"state":{...或null}}`。`checks` 键与判定：
  - `config`：存在且严格解析成功（缺失/非法/读取失败 false；doctor 不因缺失 config 直接报错退出）。
  - `hwmon`：发现 `name=panasonic_ec` 的 hwmon。
  - `ownership`：telemetry ownership 可读（Some）。
  - `errors`：`acpi_errors==0 && invalid_temp==0`。
  - `watchdog_timeouts`：`watchdog_timeouts == Some(0)`。
  - `thermal_trips`：`thermal_trips == Some(0)`。
  - `die_source`：`die_source == Some("ok")`（degraded/missing false）。
  - `last_reason`：允许 `none | exit | resume | suspend | reboot`（正常/正常生命周期值）；`thermal | watchdog | acpi_fail`、未知或缺失 false。
  - `state`：`read_state` 返回 Ok（文件缺失→Ok(None) 视为可解析/通过，daemon 未运行也可 doctor；读取/解析错误 false）。
  - `rapl`：`energy_uj` 与 `max_energy_range_uj` 都可读。
  - `no_turbo`：`intel_pstate/no_turbo` 可读。
  - 任一项缺失/非零/不安全 reason → `healthy:false`、退出 1；`ppd_maybe` 仍只报告、不影响健康。
- 写命令 data：`{"action":"tier|fan|pl|turbo|firmware","dry_run":bool,"config":{...计划/新配置}}`；成功 text 含 `updated`/`dry-run: would update` 与 TOML。

## 4. 写命令配置流程

1. 读现有 `/etc/sv/config.toml`：不存在→默认 `Config`；存在但解析失败→`invalid_config` exit2，不覆盖、不 reload；读取 I/O 失败→`io_error` exit3。
2. 参数校验 + set_* 校验；失败 `invalid_argument` exit2。
3. `--dry-run`：返回计划配置结束。
4. 非 dry-run：`Config::write_atomic` 原子写（临时文件+sync+rename，显式 0644；真实环境需 root 写 `/etc/sv/config.toml`）；写失败 `io_error` exit3。
5. 调用 reload hook（默认 `systemctl reload sv` → 单元 ExecReload SIGHUP）；失败 `reload_failed` exit3，**此时配置已更新**但 daemon 未成功 reload；修复后需重新触发 reload/再次写命令。测试注入 closure，不调用真实 systemctl。
6. 读命令不依赖 daemon；写命令只修改配置并触发 reload，不直接写 sysfs/EC；CLI 无 socket/IPC/网络；不写 EPP/platform_profile；不直接访问 EC/ACPI。读 sysfs 需 root 或 `sv` 组权限；`no_turbo` 写由 daemon 执行，失败按 daemon fail-safe（交还 firmware、phase error、exit 2）。

## 5. 示例

```sh
sv status --json
sv doctor --json             # healthy=0；unhealthy=1；检查含 errors/watchdog_timeouts/thermal_trips/die_source/last_reason
sv tier performance --json   # 原子写配置 + systemctl reload sv（ExecReload SIGHUP）
sv fan percent 55 --dry-run --json
sv pl 12 --json              # 2/21/255/非整数拒绝 exit2 且不覆盖
sv firmware on --json        # 交还固件 handback=true
sv firmware off --json       # 收回控制 handback=false
```

## 6. 未验证边界

- **已验证（M4-6A/6B 历史 48/`0.1.0-1`；M6B/M6D 当时 48/56 模块与 M6D/当前 56/`0.1.0-2`；48 后于 2026-12-23 07:59 被用户 purge，当前仅 56、无 48 备用）**：真实 CLI `status/doctor --json`、help/version、dry-run、非法参数 exit2/不写配置、合法 `tier balanced` 原子写 config 0644 + `systemctl reload sv`（ExecReload SIGHUP）并恢复 `tier auto` 配置哈希；真实 sysfs 读取、hwmon写/no_turbo 0664 root:sv 与 `sv` 组写 access、真实 `/etc/sv/config.toml` 读写均实测通过；M6D 56 cold boot 后 `sv status --json`/`doctor --json` exit0 healthy、hwmon6 权限 0664 root:sv/读写、`no_turbo` 0664 root:sv 且 sv 写测试 rc0、managed/heartbeat1/errors clean、AC 插回后 balanced/17W/no_turbo=0；M6B 安装/升级/幂等 `sv 0.1.0-2`（DKMS-only）；当前新栈活跃健康、旧栈未恢复。
- **仍未验证 / 风险（M4/M6 保留 waiver/carry-over，逐项不宣称通过）**：cold boot/重启后 udev `no_turbo`/hwmon 时序已由 M6D 56 cold boot 验证关闭（其他硬件/BIOS/内核实测未覆盖）；真实高负载/长时热 soak（M6-3 于 VR 51.25 °C 硬停止线 185.3 s 安全停止，waiver 保留）、M6-4 RTC 可控自唤醒/部分项（真实 suspend/resume 与 FIRMWARE hold/显式 reload 恢复已验证）、PPD 实际状态、真实电源状态切换、M3 G 跳过项（AML 注入、真实超温、reboot/shutdown notifier；真机 suspend/resume 已由 M6-4 部分验证）、M2 carry-over/旧栈恢复（旧栈不恢复）、RPM/Arch 仅静态检查（卸载顺序限制见 `packaging/README.md`）、security 暴露项（`ProtectKernelTunables` 按设计未启用等）、MOK/Secure Boot 签名、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M4 最终 PASS 按通过+waivers 收口（cold boot 时序 waiver 已关闭）；M5 文档/报告完成（无待 verifier）；M6-3 NOT MET/M6-4 PARTIAL；当前不宣称 M0–M6 全部完整通过、M2/M3 完整通过或 waivers 已通过。
