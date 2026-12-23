# sv daemon, configuration, state and safety boundary

> **状态边界（当前，2026-12-23）**：M4 最终独立 verifier **PASS**（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS）；M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口；保留 waiver/carry-over：真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项（cold boot/重启后 udev/no_turbo 时序 waiver 已由 M6D 真机 56 cold boot 验证关闭，不在此保留列表中）。M5 文档/报告完成（`docs/upstream.md`、`docs/test-report.md`、M4 收口同步；可选 `sv-tray` 决定 defer/not implemented；无待 verifier）；未实际提交 upstream/无账号流程执行。**M6 当前状态（2026-12-23）**：M6-1 PASS；M6B PASS（独立 verifier；`sv 0.1.0-2`、`Depends: systemd, dkms`、DKMS-only 唯一模块路径、无静态 `.ko`、当时 48/56 DKMS installed；当前仅 56 installed，48 内核/headers 于 2026-12-23 07:59 被用户 purge，当前仅 `7.0.0-56-generic`、无 48 内核/headers/模块与 48 备用）；M6C/M6D PASS（独立 verifier；真实 cold boot 进入 `7.0.0-56-generic`、新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`、MainPID 848 `sv:sv` 无 CAP/NRestarts=0、managed/heartbeat1/errors clean/doctor healthy、hwmon6 权限 `0664 root:sv` 且 sv 写测试 rc0、AC 在线 `balanced/17W/no_turbo=0/on_battery=false`）；M6-3 NOT MET（满载 soak 因 VR 51.25 °C 硬停止线 185.3 s 安全停止，waiver 保留）；M6-4 PARTIAL（真实 suspend/resume 与 FIRMWARE hold/显式 `systemctl reload sv` 恢复 managed 已验证；RTC 可控自唤醒未验证，waiver 保留）；**cold boot/重启后 udev/no_turbo 时序 waiver 由 M6D 关闭**。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP（PID 848，实时为准）；旧 `sv` 栈保持卸载/备份未改/未恢复；`acpi_call` 未加载/`/proc/acpi/call` 不存在。保留 waivers：M6-3/M6-4、真实高负载/长时热 soak、M2 carry-over/旧栈恢复、M3 G 跳过项、RPM/Arch 静态、security 暴露项、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M2/M3 仍未标完整通过，不宣称 M0–M6 全部完整通过。

## 1. 架构与路径

- 单 crate `userspace/`（lib `sv` + bin `sv`）；std-only，无外部 crate，无 Python/Bash 运行时；运行依赖仅 `systemd`。
- 非特权服务 `sv.service`：`User=sv`/`Group=sv`，无 root helper，无自定义 socket/Unix socket/网络 IPC。
- 配置唯一来源 `/etc/sv/config.toml`（root 所有 0644）。状态 `/run/sv/state.json`（tmpfiles 创建 `/run/sv 0755 sv sv`，原子写 0644）。
- sysfs：发现 `/sys/devices/panasonic_ec/hwmon/hwmonN`（`name=panasonic_ec`）；`temp1..5_input`（memory/skin1/skin2/vr/charger1），skin=skin1/skin2 有效最大，VR=temp4；thermal `TCPU`/`x86_pkg_temp` 最大值为 die；RAPL `energy_uj/max_energy_range_uj`；power_supply `Mains.online`（1→AC offline=false，0→on_battery=true，缺失/失败→None）与 Battery 存在性；PPD 只读检查 `/run/power-profiles-daemon.pid` 或 `/sys/firmware/acpi/platform_profile` 存在性并报告 `ppd_maybe`（不抢所有权、不写 EPP/platform_profile）；写 `/sys/devices/system/cpu/intel_pstate/no_turbo` 0/1。
- daemon 不直接访问 EC/ACPI/AML、不读 `/proc/acpi/call`、不调用 `acpi_call`；仅通过模块 hwmon sysfs ABI 交互。

## 2. 配置 `/etc/sv/config.toml`

严格解析，fail-closed：未知 section、未知 key、重复 section/key、retired key、非法值、`version != 1` 等一律拒绝；缺失 section/key（包括整个 `[sv]` 缺失）使用默认值；空文件/仅注释返回默认值。默认值如下，`systemd/config.toml` 与 `Config::default().to_toml()` 完全一致：

| section | key | 允许值与默认 | 说明 |
|---|---|---|---|
| `[sv]` | `version` | 只接受 `1`（默认 1） | 其他版本拒绝 |
| `[sv]` | `firmware_handback` | bool，默认 `false` | true=交还固件/不接管 |
| `[governor]` | `tier` | `auto`/`power-saver`/`balanced`/`performance`（默认 auto） | 手动固定优先 |
| `[fan]` | `mode` | `auto`/`quiet`/`cool`/`percent`（默认 auto） | `percent` 模式另需 `percent=1..=100` 整数；其他模式出现 `percent` 拒绝 |
| `[pl]` | `mode` | `auto`/`manual`（默认 auto） | `manual` 模式另需 `watts=3..=20` 整数；拒绝 0/2/21/255/0xFF/非整数；其他模式出现 `watts` 拒绝 |
| `[turbo]` | `mode` | `auto`/`on`/`off`（默认 auto） | 映射 `no_turbo` |

- 解析器拒绝 retired keys（`high`/`reset_band`/`quiet_hold`/`skin_band_c`/`ambient_*`）及未知 key/section、重复项、未加引号值、越界/非整数。
- CLI 写命令读现有配置；解析失败 `invalid_config`（exit2）且不覆盖；缺失用默认配置；写入同目录临时文件+sync+rename 并显式 0644，再调用 reload hook（`systemctl reload sv` → 单元 `ExecReload=/bin/kill -HUP $MAINPID` → SIGHUP）。

## 3. daemon 生命周期、安全状态机与策略

### 3.1 启动安全 gate（`Daemon::start`）

1. 严格解析配置；缺失/非法写最小 error state，不写任何 sysfs/EC 控制，返回 Err。
2. 发现 hwmon；缺失写 error state、不写控制、返回 Err。启动失败 `main` 退出码 **2**。
3. 读 telemetry 后：
   - `firmware_handback=true`：若 telemetry `ownership` 已是 `firmware` 则**不写 ownership**（幂等），仅写 `phase=firmware` state；否则写 `ownership=firmware\n`（若失败 phase=error、返回 Err）。不写 heartbeat。
   - `firmware_handback=false`：仅当 telemetry 满足 **auto-safe** 才接管：`panasonic_errors` 六字段全部可读、`acpi_errors==0`、`invalid_temp==0`、`watchdog_timeouts==0`、`thermal_trips==0`、`die_source=="ok"`、`last_reason∈{none,exit}`，且 `skin_c/vr_c/die_c` 均存在且严格 `< 43/52/90 °C`。满足 → 写 `ownership=managed` + `heartbeat=1`，进入 managed 并应用初始控制。不满足 → **安全保持 FIRMWARE**（返回 `Ok`，phase=firmware、heartbeat_ok=false、last_error 记录原因、持久化 state；若 kernel ownership 已是 firmware 不写，否则 best-effort 写 `ownership=firmware`）；不写 managed/heartbeat/控制，不进错误重启循环。
4. `last_reason` 策略表（自动行为 vs 显式 SIGHUP）：

| `last_reason` | 自动启动/漂移重声明/自动 tick | 显式 SIGHUP（当前温度安全、errors 完整、die_source=ok） |
|---|---|---|
| `none`、`exit` | clean 且计数全 0 时允许 | 允许（不需历史 ack） |
| `thermal`、`watchdog`、`acpi_fail` | 一律保持 FIRMWARE（不写 managed/控制） | 允许确认历史错误并接管（记录 `safety_ack` 快照） |
| `suspend`、`resume`、`reboot` | 一律保持 FIRMWARE（不自动恢复） | 允许确认并接管（记录 `safety_ack` 快照） |
| 未知/缺失 reason | 保持 FIRMWARE | 仍拒绝（需模块重载/修复） |
| 任一计数非零/缺失、errors 不可读、die_source!=ok | 保持 FIRMWARE | 计数非零可确认接管（需 errors 完整且 die_source=ok）；缺失/不可读/degraded 拒绝 |

   `safety_ack` 仅在显式 SIGHUP 接管非 clean 历史错误时记录 `Some(ErrorInfo)`（clean 接管不设置）；不持久化，daemon 重启后自动重新要求安全检查/显式确认。接管后自动 tick 只要 errors 快照与 ack 完全一致且 managed 即保持运行；errors 快照变化（计数增/reason 变/新告警）或 ownership 被外部改回 firmware 时自动 tick 必须重新拦截/进入 FIRMWARE，不自动覆盖，需再次显式 SIGHUP。无 ack 的 clean 运行中 ownership 外部漂移且 errors clean、温度安全时仍允许自动重声明（保持既有 drift 行为）。

### 3.2 每秒 tick（`tick_at(now)`，`now` 为 daemon 启动后单调秒数）

- 仅 `phase==managed` 时运行；否则 Err。
- 先写 `heartbeat=1`。写失败：读 telemetry；若 ownership != managed，则受同一安全 gate 约束（有 `safety_ack` 或非 auto-safe → 安全保持 FIRMWARE 返回 `Ok`；否则 clean+safe 才可写回 managed+heartbeat，drift_count+1、重置已应用缓存）。若 ownership 仍 managed → abort（best-effort firmware、phase=error、返回 Err）。
- 读 telemetry/CPU（`/proc/stat` 相邻拍 delta；每核 busy% >50 的核数；首拍/缺失 hold）。
- 安全检查（apply_at）：
  - ownership != managed（漂移）：若存在 `safety_ack` → 安全保持 FIRMWARE（需显式 SIGHUP）；否则要求 auto-safe（clean errors + 三温度 present 且 <43/<52/90），不满足 → 安全保持 FIRMWARE（已 firmware 不写 ownership；否则 best-effort 写 firmware），不写 managed/心跳/控制；满足 → 写 managed+heartbeat、drift_count+1、重置已应用与 PL 包络状态，再重施控制。
  - ownership == managed：有 `safety_ack` 时要求 errors 完整且与 ack 完全一致；无 ack 时要求 auto-clean；并且若上一拍已有完整 errors 快照而本拍 errors 快照发生变化 → 安全保持 FIRMWARE（best-effort firmware 写，因为当前 managed），清除 ack，返回 `Ok(state)`；不写控制。`tick_at` 安全保持返回 **Ok**（不让 main 退出/重启），main 循环在 phase=firmware 时空闲等待显式 SIGHUP。
  - 已在 managed 的 sensor loss（skin/vr/die 任一缺失）：不自动 handback；保持 managed 并按既有 fail-safe 写 `curve=cool`、释放 manual fan（`pwm1=0`）、`no_turbo=1`、AutoTier hold；恢复温度后下一 tick 重施配置。managed 内温度 ≥临界线时策略 fail-safe（cool/turbo deny/PL backstop）并由内核独立临界保护兜底；但任何重新接管/漂移重声明前必须三温度 present 且低于临界线。
- 策略：
  - AutoTier：全核忙（busy==ncpu，每核>50%）持续 10 s 且距上次变化/升级 ≥5 s → Performance；非全忙持续 60 s 且距上次变化 ≥60 s → Balanced；7/8 核忙不升级；battery/AC unknown/mode=system/手动档/sensor loss/缺 CPU/缺 busy 均 hold；电池强制 power-saver + PL cap 10 W。
  - 曲线：die≥92 或 VR≥52 → Cool；skin 缺失 → Cool；gate 缺失保持；skin≥42 → Cool；skin≤39 → Quiet；区间保持。
  - fan：`auto/quiet/cool` AutoCurve，`percent N` 写 `pwm1_enable=1` 后 `pwm1=N`；从 manual 切 AutoCurve 写 `pwm1=0`；sensor loss 强制 AutoCurve(Cool)。
  - PL（`PlMode::Auto`）：`ceiling = effective_pl_w(Auto, effective_tier, on_battery)`（tier envelope 10/17/20、battery/AC unknown 上限 10、clamp 3..=20）。首个 apply 初始化当前值为 ceiling 并写；ceiling 变化时：下降立即 clamp 到新 ceiling，上升立即 jump 到新 ceiling（并清 hysteresis/记录上升时间；保持 busy 测试 17→20 行为）；否则仅当距上次 step ≥ `PL_STEP_INTERVAL_S=20 s` 时调用 `pl_envelope_step(ceiling, current, vr, die, floor=3, up_allowed, hysteresis)` 再 `pl_skin_backstop(..., skin, floor=3)`：VR≥52/die≥92 → -3，VR≥50/die≥88 → -1，room 且 up_allowed 且 die≤85 且 VR≤(45 if hysteresis else 47) → +1；skin≥43 → 额外 -3；下压后 hysteresis=true 直到上升或重置；`up_allowed` 间隔：far VR≤43 → 20 s（`PL_UP_FAST_S`），否则 60 s（`PL_UP_INTERVAL_S`）；floor=3。写 `power1_cap=W*1_000_000` 仅在变化/observed mismatch；失败 abort 交还 firmware。`PlMode::Manual(w)` 保持固定人工值（仅 battery fail-safe min(...,10)/3..=20 clamp），不自动响应温度步进。`reload`/漂移重置重置 PL 包络状态。`pl_w` state 为实际 desired。
  - turbo：`TurboGuard` allow 78/40/48、deny 85/43/52（skin 取 skin1/skin2 最大），硬拒绝后需连续 30 s 全部低于 allow 才恢复；非热拒绝（mode invalid/sensor missing/battery/AC unknown）立即清除并拒绝；`desired_no_turbo` Off→1，On→guard?0:1，Auto→仅 AC 已知且有效档非 PowerSaver 且 guard allow 时 0，否则 1；写 `no_turbo` 失败 abort 交还 firmware。
  - 控制写入仅计划变化或 observed curve/PL/no_turbo 不一致时进行；observed mismatch 仅在已有期望缓存时计 drift；每次写失败 abort（best-effort `ownership=firmware`、phase=error、last_error，返回 Err）；state 写失败同样 abort（不递归）。

### 3.3 SIGHUP 重载（`reload_at(now)`；`systemctl reload sv`）

- 重读配置；非法/读取失败 → abort（best-effort firmware、phase=error、last_error、停止 heartbeat），返回 Err；main 循环继续等待下一次合法 SIGHUP。
- 合法：更新配置、清 last_error、重置已应用与 PL 包络状态，读 telemetry：
  - `firmware_handback=true`：若 ownership 已是 firmware 不写 ownership；否则写 firmware（失败 abort），phase=firmware、heartbeat_ok=false、清 ack、持久化 state。
  - `firmware_handback=false`：显式接管检查 = errors 六字段完整、die_source=="ok"、last_reason 为已知值（none/exit/thermal/watchdog/acpi_fail/suspend/resume/reboot）、三温度 present 且 <43/<52/90。不满足 → 安全保持 FIRMWARE（已 firmware 不写；否则 best-effort firmware）、state last_error、phase firmware、不写 managed/heartbeat/控制，返回 Err。满足 → 写 managed+heartbeat，写成功后设置 `safety_ack`（clean 错误为 None，历史非 clean 错误为 Some(tel.errors)）、清空 telemetry 快照避免误判旧变化、重置缓存并 apply（显式确认历史 errors/reason 后即便计数非零/reason 为 thermal/watchdog/acpi_fail/suspend/resume/reboot 也可运行，后续自动 tick 只在 errors 与 ack 完全一致时保持）。

### 3.4 关闭（`shutdown(now)`）与 main 退出码

- 若 phase 不是 firmware/stopped：best-effort 写 `ownership=firmware`；若原 `last_error` 已存在（如 tick 原始错误）则 handback 失败时**追加** `; shutdown handback failed: ...`，不覆盖首个原因；成功时保留原 last_error。phase=stopped、heartbeat_ok=false，写 state 并返回 Err（若 handback 失败）或 Ok。
- `main`：SIGHUP/SIGINT/SIGTERM 用 `main.rs` 中唯一 allowed unsafe `signal` 设置 atomic flag；1 s sleep 循环，仅 `Phase::Managed` 时 tick；启动失败/正常信号 shutdown 失败/tick 失败均退出码 **2**（配合 `RestartPreventExitStatus=2` 防止失败重启振荡）；正常信号 shutdown 退出 0；reload 失败只记录继续等待。

## 4. state JSON（`schema_version=1`）

原子写 `paths.state`（temp+sync+rename，显式 0644，不创建父目录）。全量字段：

| 字段 | 类型/示例 | 说明 |
|---|---|---|
| `schema_version` | 1 | |
| `timestamp` | 整数秒 | daemon 启动后单调 elapsed 秒（非 Unix wall time） |
| `phase` | managed/firmware/error/stopped | |
| `tier` | 配置 intent 字符串 | auto/power-saver/balanced/performance |
| `effective_tier` | 档位字符串 | 当前有效档 |
| `fan` | `auto:cool`/`auto:quiet`/`manual:N` | |
| `curve` | cool/quiet | |
| `pl_w` | 整数瓦 | 当前 desired/已应用 PL；未应用时 0 |
| `no_turbo` | 0/1 | |
| `heartbeat_ok` | bool | |
| `ownership` | managed/firmware/null | 已声明/观察 |
| `temps_c` | 5 元素数组（浮点或 null） | 缺失 null（非恒 null 遗留） |
| `skin_c`/`vr_c`/`die_c` | 浮点或 null | |
| `errors` | object | `{acpi_errors,invalid_temp,watchdog_timeouts,thermal_trips,die_source,last_reason}`；缺失 null |
| `on_battery` | bool/null | null=未知按 battery fail-safe |
| `ppd_maybe` | bool | 仅报告 |
| `drift_count` | 整数 | ownership/控制漂移重施计数；ownership 漂移本次只 +1 |
| `last_error` | string（仅存在时） | 省略而非恒 null；安全保持原因/错误原因可见 |

启动配置/ hwmon 缺失写最小 error 快照仅含 `schema_version/timestamp/phase/last_error`；运行期 abort/error/安全保持/stopped 写完整快照。`read_state` 缺失→Ok(None)、解析错→Err。

## 5. systemd/udev 与打包安全边界

- `systemd/sv.service`：`User=sv`、`Group=sv`、`ExecStart=/usr/bin/sv daemon`、`ExecReload=/bin/kill -HUP $MAINPID`、`Restart=on-failure`、`RestartPreventExitStatus=2`、`RestartSec=5`、`TimeoutStopSec=10`、`KillSignal=SIGTERM`、`UMask=0022`；非特权加固 `NoNewPrivileges=yes`、`CapabilityBoundingSet=`、`AmbientCapabilities=`、`PrivateTmp=yes`、`ProtectSystem=strict`、`ReadWritePaths=/run/sv`（依赖 tmpfiles 先建目录）、`ProtectHome/Modules/ControlGroups/KernelLogs/Clock/Hostname=yes`、`RestrictNamespaces/LockPersonality/MemoryDenyWriteExecute/RestrictSUIDSGID/RestrictRealtime/SystemCallArchitectures=native`。**不启用 `ProtectKernelTunables`**（hwmon/no_turbo 需要写）。
- sysusers `g sv -` + `u sv - ... /run/sv /usr/sbin/nologin`；tmpfiles 仅 `/run/sv 0755 sv sv -` 与 `/etc/sv 0755 root root -`；modules-load `panasonic-ec`（注释说明 modinfo name=`panasonic_ec`、文件 `panasonic-ec.ko`）。
- udev `70-panasonic-ec.rules`：hwmon 仅 `chgrp -R sv /sys%p`；`intel_pstate/no_turbo` 权限-only 规则匹配 `SUBSYSTEM=="cpu", ACTION=="add|change", KERNEL=="cpu*"`（无 `TEST` 以允许后续 cpu 事件重试），仅 `chgrp sv`+`chmod 0664`；无值写/脚本/服务/EC。**M4-6A/6B 真机实测**：reload 规则 + targeted cpu trigger + modprobe/模块重载路径下，hwmon 写属性 0664 root:sv、读属性 0444，`intel_pstate/no_turbo` 0664 root:sv 且 `sv` 组写 access 测试通过；**M6D 真实 56 cold boot 进一步验证** 自动加载时序、hwmon6 写属性/`no_turbo` 0664 root:sv、读属性 0444 root:sv、`sv` 组写测试 rc0，**cold boot/重启后 udev 时序 waiver 关闭**。M4 真机 precheck 仍须用 `stat`/`getfacl` 与 `sv` 组写测试验证；若权限缺失，经批准执行 `udevadm control --reload-rules` 与 `udevadm trigger --action=change --subsystem-match=cpu` 后重查（不写值/不绕过 root helper）。
- 打包（M6B 更新，`0.1.0-2`）：deb `Depends: systemd, dkms`（运行时仅 systemd；dkms 为安装/内核更新构建依赖）；仅 DKMS 源、无静态 `.ko`；`postinst` 幂等注册 `panasonic-ec/0.1.0` 并对当前内核 `dkms add/build/install`、校验模块路径/vermagic；`prerm`/`postrm` 清理 DKMS 注册；所有 scriptlet 严格检查必需工具/步骤失败即报错退出（无静默 `|| true`/`|| :`）：postinst 运行 sysusers/tmpfiles/depmod/daemon-reload/udev reload，不启停服务/不加载模块；postrm 清理 `/run/sv`、depmod/daemon-reload/udev reload，purge（RPM `$1=0`）清 `sv` 用户/组，仅对空 `/etc/sv` 尝试 `rmdir`（尊重 conffile，不 `rm -rf` 配置）。RPM/Arch 骨架因 `rpmbuild`/`makepkg` 缺失仅静态检查，不伪造构建（Arch `post_remove`/RPM `%postun` DKMS 卸载顺序为已知静态限制，见 `packaging/README.md`）。
- `systemd-analyze verify` 临时 root 离线 pass，真机 `systemd-analyze verify /usr/lib/systemd/system/sv.service` exit0。`systemd-analyze security sv.service` 真机实测 **3.9 OK**（exit0）；`ProtectKernelTunables` 按设计未启用（需写 sysfs）并作为暴露项记录，另有 PrivateDevices/SystemCallFilter/RestrictAddressFamilies 等暴露项，不宣称完全加固。

## 6. 已验证事实、未验证 / 风险

- **已真机实测**（M4-6A/6B 历史 48/`sv 0.1.0-1`；M6B 时点 48/`sv 0.1.0-2`；当前 M6D 56/`sv 0.1.0-2`）：安装/`sv` 账号组（UID/GID 974）/sysusers/tmpfiles/`/run/sv`、模块加载与默认 firmware 零普通控制写、hwmon/no_turbo 权限、服务 active+enabled、MainPID `sv:sv` 无 CAP、daemon 信号循环（SIGTERM/SIGKILL/watchdog）、SIGHUP reload（合法/非法/显式确认历史 errors）、CLI status/doctor/写命令/非法参数、`systemd-analyze verify`/`security`（3.9 OK）、故障演练、M4 1994 s/384 样本 soak、disable/stop→rmmod→purge 回滚清理、重装与 184 s/36 样本短观察；**M6B（当时）** DKMS-only `0.1.0-2` 安装/升级/幂等、当时 48/56 模块安装（48 后于 2026-12-23 07:59 被用户 purge，当前仅 56、无 48 备用）；**M6D** 真实 56 cold boot：modules-load 先于 `sv.service`、PID 848 `sv:sv` 无 CAP、managed/heartbeat1/errors clean/doctor healthy、权限 0664 root:sv+sv 写测试 rc0、电池→插回 AC 策略平衡；**M6-4** 真实 suspend/resume 停在 FIRMWARE 且显式 `systemctl reload sv` 恢复 managed（RTC 自唤醒未验证）；当前新栈运行健康、旧栈未恢复。
- **仍未验证 / 风险**：cold boot/重启后的 udev `no_turbo`/hwmon 权限时序已由 M6D 56 cold boot 验证关闭（其他硬件/BIOS/内核组合未覆盖；当前仅 56、无 48 备用，48 内核/headers 于 2026-12-23 07:59 被用户 purge，未重装任何内核）；真实高负载/长时热变化 soak（M6-3 因 VR 51.25 °C 硬停止线 185.3 s 安全停止，未达 30–60 min，waiver 保留）；M6-4 RTC 可控自唤醒/部分项 waiver（真实 suspend/resume 与 FIRMWARE hold/显式 reload 已验证）；PPD 实际状态、真实电源状态切换/suspend-resume/reboot-shutdown notifier（M6C/M6D 正常 `shutdown -r`/cold boot 路径已走，notifier fail-safe 注入未验证）；M3 G 跳过项与 M2 carry-over（旧栈恢复演练 waiver，旧栈保持卸载不恢复）；RPM/Arch 仅静态检查未实际构建（卸载顺序限制见 `packaging/README.md`）；security 暴露项（设计未启用的 `ProtectKernelTunables` 等）已记录；MOK/Secure Boot 签名未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。
- M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口）；M4 按“通过 + 保留 waivers/carry-over”收口（cold boot 时序 waiver 已由 M6D 关闭，其余逐项不宣称通过）；M5 文档/报告完成（无待 verifier）；M6-1 PASS/M6B PASS/M6C/M6D PASS（独立 verifier）、M6-3 NOT MET/M6-4 PARTIAL（waiver 保留）；目前不宣称 M0–M6 全部完整通过、M2/M3 完整通过或 waivers 已通过。历史离线阶段状态/“未执行”表述仅适用于对应历史轮次，不代表当前状态。
