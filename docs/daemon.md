# sv daemon, configuration, state and safety boundary

> **状态边界（当前，2026-12-23）**：M4 最终独立 verifier **PASS**（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS）；M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口；保留 waiver/carry-over：真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项（cold boot/重启后 udev/no_turbo 时序 waiver 已由 M6D 真机 56 cold boot 验证关闭，不在此保留列表中）。M5 文档/报告完成（`docs/upstream.md`、`docs/test-report.md`、M4 收口同步；可选 `sv-tray` 决定 defer/not implemented；无待 verifier）；未实际提交 upstream/无账号流程执行。**M6 当前状态（2026-12-23）**：M6-1 PASS；M6B PASS（独立 verifier；`sv 0.1.0-2`、`Depends: systemd, dkms`、DKMS-only 唯一模块路径、无静态 `.ko`、当时 48/56 DKMS installed；当前仅 56 installed，48 内核/headers 于 2026-12-23 07:59 被用户 purge，当前仅 `7.0.0-56-generic`、无 48 内核/headers/模块与 48 备用）；M6C/M6D PASS（独立 verifier；真实 cold boot 进入 `7.0.0-56-generic`、新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`、MainPID 848 `sv:sv` 无 CAP/NRestarts=0、managed/heartbeat1/errors clean/doctor healthy、hwmon6 权限 `0664 root:sv` 且 sv 写测试 rc0、AC 在线 `balanced/17W/no_turbo=0/on_battery=false`）；M6-3 NOT MET（满载 soak 因 VR 51.25 °C 硬停止线 185.3 s 安全停止，waiver 保留）；M6-4 PARTIAL（真实 suspend/resume 与 FIRMWARE hold/显式 `systemctl reload sv` 恢复 managed 已验证；RTC 可控自唤醒未验证，waiver 保留）；**cold boot/重启后 udev/no_turbo 时序 waiver 由 M6D 关闭**。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP（PID 848，实时为准）；旧 `sv` 栈保持卸载/备份未改/未恢复；`acpi_call` 未加载/`/proc/acpi/call` 不存在。保留 waivers：M6-3/M6-4、真实高负载/长时热 soak、M2 carry-over/旧栈恢复、M3 G 跳过项、RPM/Arch 静态、security 暴露项、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M2/M3 仍未标完整通过，不宣称 M0–M6 全部完整通过。

> **P2 状态（2026-12-23，纯离线）**：用户态策略层（PI 风扇、skin-trust、vendor/staging、PL 双值、EPP/no_turbo、启动/恢复重断言、意图文件与配置迁移纯逻辑）已按 P2 契约完成**离线实现与离线测试**；并完成**P2 独立 verifier FAIL 修复轮（8 项：AC/resume 60 s 退避、配置定时接入、PL duty 稳定门控、外部 vendor on + manual marker、生产 5 s tick、reload 重开 skin settle、`policy_errors`、mode 文件覆盖 handback/中性 EPP）**（仍纯离线、未真机加载/写入/验证/部署，未改系统/旧仓库/旧证据）；`systemd/config.toml` 与 `Config::default().to_toml()` 仍逐字一致，默认行为不变；细节见 §7 与 `docs/gates.md` P2 记录。M0–M6 历史结论/waiver 不改写，不宣称 P2 真机通过。

## 1. 架构与路径

- 单 crate `userspace/`（lib `sv` + bin `sv`）；std-only，无外部 crate，无 Python/Bash 运行时；运行依赖仅 `systemd`。
- 非特权服务 `sv.service`：`User=sv`/`Group=sv`，无 root helper，无自定义 socket/Unix socket/网络 IPC。
- 配置唯一来源 `/etc/sv/config.toml`（root 所有 0644）。状态 `/run/sv/state.json`（tmpfiles 创建 `/run/sv 0755 sv sv`，原子写 0644）。
- sysfs：发现 `/sys/devices/panasonic_ec/hwmon/hwmonN`（`name=panasonic_ec`）；`temp1..5_input`（memory/skin1/skin2/vr/charger1），skin=skin1/skin2 有效最大，VR=temp4；thermal `TCPU`/`x86_pkg_temp` 最大值为 die；RAPL `energy_uj/max_energy_range_uj`；power_supply `Mains.online`（1→AC offline=false，0→on_battery=true，缺失/失败→None）与 Battery 存在性；PPD 只读检查 `/run/power-profiles-daemon.pid` 或 `/sys/firmware/acpi/platform_profile` 存在性并报告 `ppd_maybe`（不抢所有权、不写 `platform_profile`）；写 `/sys/devices/system/cpu/intel_pstate/no_turbo` 0/1；P2 起受控写发现的 `/sys/devices/system/cpu/cpu[0-9]+/cpufreq/energy_performance_preference`（仅 `epp.rs` 数字 cpuN 匹配、仅写与当前值不同节点；`platform_profile` 仍只读）。
- daemon 不直接访问 EC/ACPI/AML、不读 `/proc/acpi/call`、不调用 `acpi_call`；仅通过模块 hwmon sysfs ABI 交互。

## 2. 配置 `/etc/sv/config.toml`

严格解析，fail-closed：未知 section、未知 key、重复 section/key、retired key、非法值、`version != 1` 等一律拒绝；缺失 section/key（包括整个 `[sv]` 缺失）使用默认值；空文件/仅注释返回默认值。默认值如下，`systemd/config.toml` 与 `Config::default().to_toml()` 完全一致：

| section | key | 允许值与默认 | 说明 |
|---|---|---|---|
| `[sv]` | `version` | 只接受 `1`（默认 1） | 其他版本拒绝 |
| `[sv]` | `firmware_handback` | bool，默认 `false` | true=交还固件/不接管 |
| `[governor]` | `tier` | `auto`/`power-saver`/`balanced`/`performance`（默认 auto） | 手动固定优先 |
| `[governor]` | `skin_trust` | bool，默认 `true` | P2：false 时关闭 skin-trust 投票，使用实测 skin |
| `[governor]` | `low`/`gap_reset`/`reassert_cool`/`reassert_quiet`/`bootstrap_at`/`pl_reassert`/`pl_step_interval`/`skin_gate_c`/`skin_gate_hyst_c`/`die_reflex_c` | 可选调参，默认旧值（40/30/300/1800/`"45,180"`/60/20/42/3/92） | P2：仅非默认时输出；`skin_gate_c` 可 `"off"`；`bootstrap_at` 为逗号秒字符串（`""`=禁用） |
| `[fan]` | `mode` | `auto`/`quiet`/`cool`/`percent`/`pi`（默认 auto） | `percent` 模式另需 `percent=1..=100` 整数；其他模式出现 `percent` 拒绝；`pi` 为 P2 opt-in 连续 PI |
| `[fan]` | 可选 PI/门控调参（`duty_min`/`duty_max`/`target_c*`/`target_idle_c`/`idle_power_w`/`load_power_w`/`idle_dwell_s`/`load_dwell_s`/`load_kick_pct`/`deadband_c`/`kp_pct_c`/`ki_centi_pct_c`/`release_bleed_centi_pct`/`rate_pct`/`die_target_c`/`die_scale`） | 默认采用 shipped 旧值，仅非默认时输出 | P2：不输出到默认 TOML；旧 `fan_*` 键迁移映射 |
| `[pl]` | `mode` | `auto`/`manual`（默认 auto） | `manual` 模式另需 `watts=3..=20` 整数；拒绝 0/2/21/255/0xFF/非整数；其他模式出现 `watts` 拒绝 |
| `[pl]` | `vendor_perf` / `vendor_min_busy_pct` / `vendor_vr_fallback_c` | bool 默认 `false` / 默认 50 / 默认 55；仅 `mode="auto"` 允许 `vendor_perf=true`（否则 parse fail-closed） | P2：受控 vendor 0xFF/staging；非默认才输出 |
| `[turbo]` | `mode` | `auto`/`on`/`off`（默认 auto） | 映射 `no_turbo` |

- 解析器拒绝 retired keys（`high`/`reset_band`/`quiet_hold`/`skin_band_c`/`ambient_*`）及未知 key/section、重复项、未加引号值、越界/非整数。
- CLI 写命令读现有配置；解析失败 `invalid_config`（exit2）且不覆盖；缺失用默认配置；写入同目录临时文件+sync+rename 并显式 0644，再调用 reload hook（`systemctl reload sv` → 单元 `ExecReload=/bin/kill -HUP $MAINPID` → SIGHUP）。

## 3. daemon 生命周期、安全状态机与策略

### 3.1 启动安全 gate（`Daemon::start`）

1. 严格解析配置；缺失/非法写最小 error state，不写任何 sysfs/EC 控制，返回 Err。
2. 发现 hwmon；缺失写 error state、不写控制、返回 Err。启动失败 `main` 退出码 **2**。
3. 读 telemetry 与意图 `/var/lib/sv/mode`（`read_policy` + `classify_mode(read, config.firmware_handback)`）：合法 `sv` 覆盖 config 接管（即使 `firmware_handback=true`）；合法 `system` 交还（即使 `firmware_handback=false`）；missing 用 config；invalid 保守 System 交还。按“有效 mode”分派：
   - **有效 handback（System）**：先在有 `cpu[0-9]+/cpufreq/energy_performance_preference` 节点时写一次 neutral `balance_performance`（无节点为跳过；写失败走 abort fail-safe：交还 `ownership=firmware`、phase=error、返回 Err，不留在 managed 继续控制）；若 telemetry `ownership` 已是 `firmware` 则**不写 ownership**（幂等），否则写 `ownership=firmware\n`（若失败 phase=error、返回 Err）。写 `phase=firmware` state，不写 heartbeat。
   - **有效 Sv（接管）**：仅当 telemetry 满足 **auto-safe** 才接管：`panasonic_errors` 六字段全部可读、`acpi_errors==0`、`invalid_temp==0`、`watchdog_timeouts==0`、`thermal_trips==0`、`die_source=="ok"`、`last_reason∈{none,exit}`，且 `skin_c/vr_c/die_c` 均存在且严格 `< 43/52/90 °C`。满足 → 写 `ownership=managed` + `heartbeat=1`，进入 managed 并应用初始控制。不满足 → **安全保持 FIRMWARE**（返回 `Ok`，phase=firmware、heartbeat_ok=false、last_error 记录原因、持久化 state；若 kernel ownership 已是 firmware 不写，否则 best-effort 写 `ownership=firmware`）；不写 managed/heartbeat/控制，不进错误重启循环。
4. `last_reason` 策略表（自动行为 vs 显式 SIGHUP）：

| `last_reason` | 自动启动/漂移重声明/自动 tick | 显式 SIGHUP（当前温度安全、errors 完整、die_source=ok） |
|---|---|---|
| `none`、`exit` | clean 且计数全 0 时允许 | 允许（不需历史 ack） |
| `thermal`、`watchdog`、`acpi_fail` | 一律保持 FIRMWARE（不写 managed/控制） | 允许确认历史错误并接管（记录 `safety_ack` 快照） |
| `suspend`、`resume`、`reboot` | 一律保持 FIRMWARE（不自动恢复） | 允许确认并接管（记录 `safety_ack` 快照） |
| 未知/缺失 reason | 保持 FIRMWARE | 仍拒绝（需模块重载/修复） |
| 任一计数非零/缺失、errors 不可读、die_source!=ok | 保持 FIRMWARE | 计数非零可确认接管（需 errors 完整且 die_source=ok）；缺失/不可读/degraded 拒绝 |

   `safety_ack` 仅在显式 SIGHUP 接管非 clean 历史错误时记录 `Some(ErrorInfo)`（clean 接管不设置）；不持久化，daemon 重启后自动重新要求安全检查/显式确认。接管后自动 tick 只要 errors 快照与 ack 完全一致且 managed 即保持运行；errors 快照变化（计数增/reason 变/新告警）或 ownership 被外部改回 firmware 时自动 tick 必须重新拦截/进入 FIRMWARE，不自动覆盖，需再次显式 SIGHUP。无 ack 的 clean 运行中 ownership 外部漂移且 errors clean、温度安全时仍允许自动重声明（保持既有 drift 行为）。

### 3.2 生产 5 秒控制 tick（`DAEMON_TICK_S=5`；`main` 1 s 轮询信号，仅 `tick_due(last_tick, now)` 时调 `tick_at(now)`；`now` 为 daemon 启动后单调秒数）

> 历史 M4 为每秒 tick；P2 起控制节拍对齐 PI/PL 5 s 标定（首次 tick 在 5 s，之后每 5 s；1 s 轮询保留 SIGHUP/SIGTERM/SIGINT ≤1 s 响应，未到 tick 的轮次不写 heartbeat）。heartbeat 每 5 s 一次，远小于默认 `heartbeat_timeout=15 s`（模块参数若改为 5 s 等更短值需相应缩短周期，默认安全）。`tick_clock_at(now,boottime,mono)` 保持可注入时钟供测试。

- 仅 `phase==managed` 时运行；否则 Err。
- 先写 `heartbeat=1`。写失败：读 telemetry；若 ownership != managed，则受同一安全 gate 约束（有 `safety_ack` 或非 auto-safe → 安全保持 FIRMWARE 返回 `Ok`；否则 clean+safe 才可写回 managed+heartbeat，drift_count+1、重置已应用缓存）。若 ownership 仍 managed → abort（best-effort firmware、phase=error、返回 Err）。
- 读 telemetry/CPU（`/proc/stat` 相邻拍 delta；每核 busy% >50 的核数；首拍/缺失 hold）。
- 安全检查（apply_at）：
  - ownership != managed（漂移）：若存在 `safety_ack` → 安全保持 FIRMWARE（需显式 SIGHUP）；否则要求 auto-safe（clean errors + 三温度 present 且 <43/<52/90），不满足 → 安全保持 FIRMWARE（已 firmware 不写 ownership；否则 best-effort 写 firmware），不写 managed/心跳/控制；满足 → 写 managed+heartbeat、drift_count+1、重置已应用与 PL 包络状态，再重施控制。
  - ownership == managed：有 `safety_ack` 时要求 errors 完整且与 ack 完全一致；无 ack 时要求 auto-clean；并且若上一拍已有完整 errors 快照而本拍 errors 快照发生变化 → 安全保持 FIRMWARE（best-effort firmware 写，因为当前 managed），清除 ack，返回 `Ok(state)`；不写控制。`tick_at` 安全保持返回 **Ok**（不让 main 退出/重启），main 循环在 phase=firmware 时空闲等待显式 SIGHUP。
  - 已在 managed 的 sensor loss（skin/vr/die 任一缺失）：不自动 handback；保持 managed 并按既有 fail-safe 写 `curve=cool`、释放 manual fan（`pwm1=0`）、`no_turbo=1`、AutoTier hold；恢复温度后下一 tick 重施配置。managed 内温度 ≥临界线时策略 fail-safe（cool/turbo deny/PL backstop）并由内核独立临界保护兜底；但任何重新接管/漂移重声明前必须三温度 present 且低于临界线。
- 策略（P2 当前实现）：
  - 意图合并（每次 managed tick 经 backend 只读 `/var/lib/sv/{tier,mode,turbo}`；有效文件覆盖 config，missing 用 config，invalid 用保守有效值并带 error）：`tier` invalid→Manual(Balanced)，`mode` invalid→System，`turbo` invalid→Off。`merge_policy.errors` 记录到 additive state `policy_errors`（字符串数组，仅非空时输出；不覆盖 `last_error`、不改变安全 gate/有效 fail-safe 值；有效/缺失意图后字段消失；reload/start 重置）。manual marker 由 `read_marker_clock` 经 backend 只读 `/proc/uptime`（首字段浮点向下取整，失败回退传入 boot）与 `/proc/sys/kernel/random/boot_id` 分类 `Paths.manual_fan_file`（默认 `/run/sv-sentinel/manual-fan`；Invalid 仅告警不控制）。
  - AutoTier：全核忙（busy==ncpu，每核>50%）持续 10 s 且距上次变化/升级 ≥5 s → Performance；非全忙持续 60 s 且距上次变化 ≥60 s → Balanced；7/8 核忙不升级；battery/AC unknown/mode=system/手动档/sensor loss/缺 CPU/缺 busy 均 hold；电池强制 power-saver + PL cap 10 W。
  - 曲线/skin-trust：默认 `skin_trust=true`（可关）。Trusted 用实测 skin 按 `curve_desired_cfg`：die≥`die_reflex_c`(92) 或 VR≥52 → Cool；skin 缺失 → Cool；gate 缺失保持；skin≥gate(默认42) → Cool；skin≤gate-hyst(默认39) → Quiet；区间保持（支持 `skin_gate_c`/`skin_gate_hyst_c`/`die_reflex_c` 配置）。Untrusted 时曲线 fail-safe Cool，PI/fan 用 die 包络 `skin_hi_c` 且 latch ≤60 s；resume/reload 经 `note_gap` 重开 120 s settle（settle 内不投票），debounce 3 ticks、recover 300 s、freeze/latch 与 46 旧 unit 向量语义在 `skin_trust.rs`。
  - fan：manual marker Active 优先于 auto/PI/percent/自动曲线（非 vendor on 时写 `pwm1_enable=1` 后 `pwm1=N`，state `fan=manual:N`，阻止 staging；marker 清除/失效恢复正常策略并释放/回退）；`auto/quiet/cool` 走 AutoCurve，`percent N` 固定写 `pwm1_enable=1`+`pwm1=N`（从 manual 切 AutoCurve 写 `pwm1=0`）；sensor loss 强制 AutoCurve(Cool)。`[fan] mode="pi"` 为 opt-in 连续 PI（Kp=6/Ki=20/bleed=500/deadband=1/rate=5/die 88×5、目标 34/28/28、idle gate 7/10 W 30/5 s、kick 30%、boot grace 60 s；`die≥92` 硬线 100%、`skin≥43` 100%、缺 skin→duty_max、hard-until 60 s；写拒绝不提交新 duty/integral、退避 60 s、3 次拒绝回退 cool 并武装 fallback、duty 0 释放一次并清 integral、fallback 失败保留 release_pending、reconcile 仅丢 stale own duty）。PI/连续 fan 失败/拒绝按既有 abort/fail-safe 与退避语义。
  - vendor 0xFF/staging（`[pl] vendor_perf=true`，仅 auto 允许）：仅 `on_battery==Some(false)` 且有效档 Performance 可 want；busy gate ≥`vendor_min_busy_pct`×2 ticks（未知不计数、0 关闭）；ready 需**实际已应用 duty**≥90%×5 ticks 且 VR≤48（未知/低于 90/VR 超线重置）；timeout 90 s 回包络、block 300 s（跨 mode 保留）；VR soft 48/shift max 6；trip VR≥`vendor_vr_fallback_c`(55)/die≥92/skin≥43；仅 staging ready 后写 `panasonic_vendor_perf=on`；vendor on 期间不写 PL pair、不直接写 `pwm1_enable=1`/`pwm1=1..100`；退出/trip/手动优先/启动或外部观测到 on 均写 `off`，失败保持 pending 60 s 重试且不叠写其他控制（非致命，不 abort）；`LeaveManual` 严格先 `off` 成功再 `pwm1_enable=1`+`pwm1=N`；启动/外部 on + 有效 manual marker 时记录 `manual_after_leave`，成功 `off` 后写手动 PWM 才由 daemon 设 last_fan=Manual/note_manual_retake（off 失败保持 on/pending、不写手动、state 不伪装 manual；手动写失败返回 Err/abort fail-safe）；staging floor 100 仅在 staged 且负载（power≥load_power_w）时应用，空闲不预旋。
  - PL（`PlMode::Auto`）：`ceiling=effective_pl_w(Auto,effective_tier,on_battery)`（tier envelope 10/17/20、battery/AC unknown 上限 10）。首次 apply 初始化 cur=ceiling 并写；ceiling 变化：下降立即 clamp，上升立即 jump 并清 hysteresis/记上升时间；否则当距上次 step ≥ `config.pl_step_interval`（默认 20 s）时 `pl_envelope_step(ceiling,cur,vr,die,floor=3,up_allowed,hyst)` + `pl_skin_backstop(...,skin,floor=3)`：VR≥52/die≥92→-3，VR≥50/die≥88→-1，room 且 up_allowed 且 die≤85 且 VR≤(45 if hyst else 47)→+1；skin≥43→额外-3；下压后 hysteresis=true 直到上升/重置；`up_allowed = rate_ok && (duty_stable || far)`：`far = VR≤PL_FAR_VR_C=PL_ROOM_C(47)-2*PL_ROOM_HYST_C(2)=43`，far 上升间隔 20 s（`PL_UP_FAST_S`）否则 60 s（`PL_UP_INTERVAL_S`）；`duty_stable = pl_duty_stable(last_pl_duty, current_duty)`：连续/PI duty 双侧已知 `abs_diff<PL_DUTY_STABLE_PCT(2)` 为稳定，曲线/auto 无 fan 控制 `(None,None)` 保持 true，连续/PI 单侧未知视为不稳定；每 step 更新 `last_pl_duty`；reload/漂移/重置清状态。输出 `applied_pl_limits(w,on_battery)`：PL1=min(w,17)、PL2=w、battery/unknown 双方 min(10)、floor 3；daemon 主路径读/比较 `panasonic_pl1_w`/`panasonic_pl2_w`，先写 `pl1` 后 `pl2`，拒绝 0/0xFF/越界零写；无双属性时显式 fallback 写 `power1_cap` 对称安全上限（17/20→17 W）。写失败 abort。`PlMode::Manual(w)` 保持对称 `(w,w)`（battery clamp 10、3..=20），不随温度步进；按 `config.pl_reassert`（默认 60 s）周期重发同一 PL 对（`pl_last_send` 记录发送；reload/drift 重置；写失败 abort）；state 保留 `pl_w` 并 additive `pl1_w`/`pl2_w`（未应用 0）。
  - turbo：`TurboGuard` allow 78/40/48、deny 85/43/52（skin 取 skin1/skin2 最大），硬拒绝后需连续 30 s 全部低于 allow 才恢复；非热拒绝（mode invalid/sensor missing/battery/AC unknown）立即清除并拒绝；`desired_no_turbo` Off→1，On→guard?0:1，Auto→仅 AC 已知且有效档非 PowerSaver 且 guard allow 时 0，否则 1；写 `no_turbo` 失败 abort 交还 firmware。
  - EPP/AC 边沿：EPP 经 backend 仅写发现的 `/sys/devices/system/cpu/cpu[0-9]+/cpufreq/energy_performance_preference`（纯数字 cpuN，排除 cpufreq/cpuidle；无节点跳过；仅写与当前不同值，含换行；写失败 abort）；`desired_lever`：Sv AC 按 tier performance/balance_performance/power，battery/unknown EPP power、no_turbo 仅手动 tier+turbo On→0 否则 1；System 仅查/按 no_turbo，EPP neutral `balance_performance`。运行时 `mode=sv` 每 tick 纠偏；`mode=system` 仅首次进入 managed-System（或 Sv→System transition，reload 重置 transition）写一次 neutral，之后不覆盖 PPD。AC 边沿：仅 Sv+手动 tier 且 AC 前后已知变化时 pending 默认写（unplug→power-saver/off；plug→balanced/on），首读/None/auto/system 不触发；新边沿覆盖 pending 并重置退避/告警；用户换 tier/离开手动丢弃；失败保留 pending、60 s 退避（期间不重写 tier/turbo）并限频告警，到点重试，成功消费一次；写 `/var/lib/sv/{tier,turbo}` 非致命。
  - 启动/恢复重断言：`Bootstrap` 使用 `config.bootstrap_at`（默认 45/180 s，空=禁用，自定义点；origin=takeover/EC lifecycle，成功才 mark done，失败 60 s backoff；`reload` 按新配置重建并 origin=now）；`reassert` 周期 cool 300 s/quiet 1800 s（desired cool 且 skin 缺失或≥low=40）；gap reset 30 s（严格 >）、BOOTTIME−MONOTONIC >3 s 短挂起触发 resume；resume 清既有退避并强制重断言，失败 60 s 退避（`force_resume` 只清既有退避不绕过失败 backoff；失败消费 pending_resume）；drift（ownership/curve/PL pair/lever 不一致）立即重施并计 drift；daemon 顺序先安全 gate/心跳/ownership 再控制，控制写失败仍 fail-safe abort。
  - 控制写入仅计划变化或 observed curve/PL/no_turbo 不一致时进行；observed mismatch 仅在已有期望缓存时计 drift；写失败 abort（best-effort `ownership=firmware`、phase=error、last_error，返回 Err）；state 写失败同样 abort（不递归）。

### 3.3 SIGHUP 重载（`reload_at(now)`；`systemctl reload sv`）

- 重读配置；非法/读取失败 → abort（best-effort firmware、phase=error、last_error、停止 heartbeat），返回 Err；main 循环继续等待下一次合法 SIGHUP。
- 合法：更新配置、清 last_error、清 `policy_errors`、按新配置重建 bootstrap（origin=now）并重置已应用/PL 包络/模式 transition，读 telemetry 与 `/var/lib/sv/mode` 按**有效 mode**（同 §3.1：合法 sv 覆盖、system 交还、missing 用 config、invalid 保守 System）分派：
  - **有效 handback（System）**：先写一次 neutral `balance_performance`（有 cpuN 节点时；写失败 abort/交还 firmware、phase=error、返回 Err）；若 ownership 已是 firmware 不写 ownership，否则写 firmware（失败 abort），phase=firmware、heartbeat_ok=false、清 ack、持久化 state。
  - **有效 Sv（接管）**：显式接管检查 = errors 六字段完整、die_source=="ok"、last_reason 为已知值（none/exit/thermal/watchdog/acpi_fail/suspend/resume/reboot）、三温度 present 且 <43/<52/90。不满足 → 安全保持 FIRMWARE（已 firmware 不写；否则 best-effort firmware）、state last_error、phase firmware、不写 managed/heartbeat/控制，返回 Err。满足 → 写 managed+heartbeat，写成功后设置 `safety_ack`（clean 错误为 None，历史非 clean 错误为 Some(tel.errors)）、清空 telemetry 快照避免误判旧变化、重置缓存（reassert/bootstrap/gap/ac_edge）并调用 `skin.note_gap(BootTime(now))` **重开 120 s skin settle**（settle 内不投票，坏读数不触发 untrusted；之后仍按 debounce 规则失信任），再 apply（显式确认历史 errors/reason 后即便计数非零/reason 为 thermal/watchdog/acpi_fail/suspend/resume/reboot 也可运行，后续自动 tick 只在 errors 与 ack 完全一致时保持）。

### 3.4 关闭（`shutdown(now)`）与 main 退出码

- 若 phase 不是 firmware/stopped：best-effort 写 `ownership=firmware`；若原 `last_error` 已存在（如 tick 原始错误）则 handback 失败时**追加** `; shutdown handback failed: ...`，不覆盖首个原因；成功时保留原 last_error。phase=stopped、heartbeat_ok=false，写 state 并返回 Err（若 handback 失败）或 Ok。
- `main`：SIGHUP/SIGINT/SIGTERM 用 `main.rs` 中唯一 allowed unsafe `signal` 设置 atomic flag；1 s sleep 循环（信号/退出/重载响应 ≤1 s），仅 `Phase::Managed` 且 `tick_due(last_tick, now)` 时调 `tick_at(now)`（`DAEMON_TICK_S=5`，首次在 5 s，之后每 5 s；heartbeat 每 5 s 写，默认看门狗 15 s）；启动失败/正常信号 shutdown 失败/tick 失败均退出码 **2**（配合 `RestartPreventExitStatus=2` 防止失败重启振荡）；正常信号 shutdown 退出 0；reload 失败只记录继续等待。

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
| `pl1_w` / `pl2_w` | 整数瓦（P2 additive） | 双值 PL1/PL2 desired/已应用；未应用时 0 |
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
| `policy_errors` | 字符串数组（P2 additive，仅非空时） | `/var/lib/sv/{tier,mode,turbo}` 意图文件非法/读取错误告警；不覆盖 `last_error`、不改变有效 fail-safe 值；有效/缺失意图后字段省略 |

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

## 7. P2 用户态策略层（离线实现，未真机验证）

> 状态：P2 纯离线实现/测试（mock backend + 临时目录/可注入时钟）；未真机加载/写入/部署，未运行真实 daemon 写路径。内核临界保护阈值/行为不变；所有写入失败仍走既有 fail-safe abort/交还固件语义。

- **配置/默认兼容**：`[fan] mode="pi"` 为 opt-in（默认仍 `auto`）；`[pl] vendor_perf=false`、`skin_trust=true`、timers/调参默认旧值；新字段均可省略且仅在非默认时输出，`Config::default().to_toml()` 与 `systemd/config.toml` 逐字一致；旧 CLI/JSON/state `schema_version=1`/errors/last_reason/safety gate 保持，新 state 字段仅 additive（`pl1_w`/`pl2_w` 等）。`Config::parse` 仍 fail-closed。
- **PI 风扇（`fan.rs` + daemon）**：移植旧 `fan_duty` 纯公式/状态机（`kp=6`、`ki=20`、`release_bleed=500`、`deadband=1`、`rate=5`、`die_target=88`/`scale=5`、`duty 0..=100`、`integral_clamp=8`；目标 `34/28/28`、idle target 34；门控 `7/10 W`、`30/5 s`、kick 30%、boot grace 60 s 内 dwell 5 s；`die>=92` 硬线 100%、`skin>=43` 100%、缺 skin→`duty_max`、hard-until 60 s）。daemon 按计划先 `pwm1_enable=1` 再 `pwm1=N`（1..=100），duty 0 释放一次（`pwm1=0` 或曲线/auto 释放）并清 integral；写拒绝不提交新 duty/integral、退避 60 s、首次警告、3 次拒绝回退 cool 并武装 `fallback_until=now+reassert_cool`、fallback 失败保留 `release_pending`；`reconcile_claim` 仅丢 stale own duty；dry-run 不写/不声称。`[fan] mode` 旧 `auto/quiet/cool/percent` 行为不变。
- **skin-trust（`skin_trust.rs` + daemon）**：移植 range `5..=80`、settle 120 s、debounce 3、recover 300 s、freeze 300 s、latch max 60 s、`SKIN_LAG_TAU_S=137`、die 包络 `SKIN_ENVELOPE_MAX_W=21`/`SKIN_HI_MARGIN_C=2`、VR `TOL=6`/`MARGIN=3`/`STILL=15`/`VALID_MAX=42`、die `MARGIN=2`/`STEADY_SPREAD=12`、freeze 判据（die delta 10 / duty delta 5 / duty none 3）、`DELTA_LO`/`DELTA_HI` 表与插值、`FanSource` 分类；轻量有效性校验（range/缺读/VR/die 域）与内核临界保护分离。daemon 默认 `skin_trust=true`（可关）；`Trusted` 用实测 skin，`Untrusted` 时曲线 fail-safe cool、PI/fan 用 die 包络 `skin_hi_c` 且 latch ≤60 s；resume `note_gap` 重开 settle；域外跳过/缺 sensor 与既有 safety gate 组合按契约测试。
- **vendor 0xFF/staging（`vendor.rs` + daemon，适配 P1 ABI）**：`wants_vendor_perf = vendor_perf && on_battery==Some(false) && effective_tier==Performance`（电池/unknown/system 永不）；busy gate 2 ticks（阈值 `vendor_min_busy_pct` 默认 50、0 关闭、未知不计数）、ready 必须基于**实际已确认/已应用 fan duty** ≥90% 持续 5 ticks 且 VR≤48（未知/低于 90/VR 超线即重置计数，不得用计划 floor 100 充数）、timeout 90 s 回包络并 block 重试 300 s（跨 mode 保留 block）、VR soft 48 / shift max 6、写入拒绝退避 60 s、trip 阈值 VR≥`vendor_vr_fallback_c`(默认 55)/die≥92/skin≥43（实测最大 skin）。daemon 向 `VendorInput.duty` 传实际 duty：PI 模式 `self.fan.duty()`，非 PI 模式仅 `last_fan` 的 `Manual(n)`（未知/auto 曲线为 `None`，不透传 0）；staging 预旋 floor 100 仅在 staged 且负载（`power_w >= config.fan_tuning.load_power_w`，未知不算）时应用（PI `duty_floor` / 写 `pwm1=100`），空闲不强制 100 且不会 ready（90 s timeout→block）。仅 staging ready 后写 `panasonic_vendor_perf=on`；vendor on 期间不写 PL pair、不直接写 `pwm1_enable=1`/`pwm1=1..100`；退出/trip/手动优先/启动或外部观测到非期望 on 均写 `off`（失败保持 pending、60 s 退避重试，不叠写其他控制）。`LeaveManual` 严格顺序：先 `panasonic_vendor_perf=off` 成功，再 `pwm1_enable=1`+`pwm1=N`；off 失败不得写手动 PWM（60 s 重试成功后再补写）。启动/接管/漂移/外部 on 不继承未知 0xFF（先 off）。
- **PL 双值（`model.rs`/`sysfs.rs`/daemon）**：`Limits1P2{pl1_w,pl2_w}` 与 `applied_pl_limits`：`pl1=min(w,17)`、`pl2=w`；battery/AC unknown 两者 `min(...,10)`；floor 3；示例 10/10、17/17、17/20、battery 20→10/10。自动包络/步进/hysteresis/skin backstop/floor 保持既有；`PlMode::Manual(w)` 保留对称 `(w,w)`（battery clamp 10，3..=20）。daemon 主路径读/比较 `panasonic_pl1_w`/`panasonic_pl2_w`，写入顺序先 `pl1` 后 `pl2`，校验 3..=20（拒绝 0/0xFF/越界零写）；旧模块无双属性时显式 fallback 用 `power1_cap` 写对称上限（17/20→17 W，安全方向；17/20 仅 P1 ABI 完整可用）；保留 `write_pl_watts` 旧 helper/`power1_cap` 兼容测试；state 保留 `pl_w` 并可加 `pl1_w`/`pl2_w`；drift 比较含双值。
- **EPP/no_turbo（`epp.rs` + daemon）**：移植 `epp_for`/`desired_lever`（System 仅 `no_turbo` 按 turbo，EPP `balance_performance`；Sv 电池/unknown EPP `power`、`no_turbo` 仅手动 tier+turbo On→0 否则 1；Sv AC EPP 按 tier performance/balance_performance/power，turbo On→0/Off→1/Auto→tier==PowerSaver?1:0）与 `lever_check`（system 仅查 no_turbo）。AC 边沿纯状态机：仅 Sv+手动 tier 且 AC 已知变化时 pending 默认写（unplug→`power-saver`/`off`；plug→`balanced`/`on`）；首读/None/auto/system 不触发；新边沿覆盖 pending；用户换 tier/离开手动丢弃；失败保留 pending、60 s 限频告警重试；成功消费一次；daemon managed+AC 下把边沿默认值写 `/var/lib/sv/{tier,turbo}`（mock/临时路径）。EPP 仅经 backend 写发现的 `/sys/devices/system/cpu/cpu[0-9]+/cpufreq/energy_performance_preference`（纯数字 cpuN，排除 `cpufreq`/`cpuidle`；无路径跳过；仅写不同值，值含换行）；写失败按既有控制写 fail-safe abort/交还；`no_turbo` 仍走现有 `TurboGuard` 路径；`platform_profile`/PPD 仍只读存在性检查，绝不写/不竞争。**EPP 模式交接**：仅 `mode=sv` 时每 tick 按 `desired_lever` 强制/纠偏（漂移写回）；`mode=system` 仅在首次进入 managed-System（或 Sv→System transition）写一次 neutral `balance_performance`，之后该模式期间绝不再写 EPP（PPD 后续改动保留）；System→Sv 恢复 Sv 写回与纠偏；reload 重置 transition 状态。
- **启动/恢复重断言（`reassert.rs` + daemon）**：`Bootstrap` 45/180 s（origin=takeover/EC lifecycle；成功才 mark done，失败 60 s backoff 重试）；`reassert` 周期：desired cool 且（skin 缺失或 skin≥low=40）→300 s，否则 1800 s；gap reset 30 s（严格 `>`）；短挂起 `BOOTTIME−MONOTONIC >3 s` 触发 resume（首拍/无 mono 按旧语义）；resume 清 reassert/失败退避并强制重断言；drift（ownership/curve/PL pair/lever 不一致）立即重施并保持既有 drift 计数语义；失败 backoff 60 s 仅失败武装、成功不武装、resume 清。daemon 顺序保持先安全 gate/心跳/ownership 再控制，控制写失败仍 fail-safe abort（不因退避降级安全）。
- **意图文件与配置迁移纯逻辑（`intent.rs`/`migrate.rs`）**：`/var/lib/sv/{tier,mode,turbo}` 三态读取（NotFound→Missing；Empty/空白/其他错误→Invalid）；tier 合法 `auto|power-saver|balanced|performance`（missing→Auto，invalid→有效 Manual(Balanced)+error）；mode 合法 `system|sv`（missing→按 `firmware_handback` 推导；invalid→有效 System+error）；turbo 合法 `auto|on|off`（missing→Config；invalid→有效 Off+error）；合并：有效意图覆盖 config（manual 优先），缺失用 config 默认，invalid 用保守有效值并带 error。manual marker `/run/sv-sentinel/manual-fan`（`boottime=`/`boot_id=`/`speed=`）：空/缺字段/0/越界/缺 boot_id→Invalid，boottime>now+2 或 boot_id 其他→Inactive，NotFound/不读→Inactive；valid current-boot speed 1..100→Active(speed) 优先于自动/PI 且阻止 staging；invalid 不拥有 fan 仅告警。daemon 接入：`Paths.manual_fan_file` 默认 `/run/sv-sentinel/manual-fan`（`Paths::new`/`default` 兼容），每次 managed tick 经 backend 只读 `/proc/uptime`（第一字段浮点秒向下取整，读不到/解析失败回退传入 boot）与 `/proc/sys/kernel/random/boot_id`（trim 非空才 Some，否则 None），以 `(marker_now, current_boot_id)` classify（不存在/Missing→Inactive；缺读时回退 boot/None，仍检 boottime>marker_now+2；Invalid 仅告警不控制）；Active 时优先于 auto/PI/percent/自动曲线、向 `VendorInput.manual` 传 speed、非 vendor on 驱动手动 fan（`pwm1_enable=1` 后 `pwm1=N`，state `fan=manual:N`）且不写 PI/curve、阻止 staging；vendor on 时由 vendor `LeaveManual` 严格先 off 成功再写手动 PWM（off 失败 pending/60 s 重试、绝不写手动 PWM）；Active→Inactive/Invalid 恢复正常策略并释放/回退 pending（PI `on_manual_cleared` / auto curve 写 `pwm1=0`）。迁移：纯 INI 子集（小写 section/key、`#`/`;` 注释、仅前置空白行内注释、`[governor]`）→计划（TOML+warnings+errors+backup path）；有效键映射 `fan_continuous=true`→`[fan] mode="pi"`、`pl_per_tier=true`→`[pl] mode="auto"`、`pl_watts=3..=20`→manual，冲突/非法 fail-closed 不写；`vendor_perf`/`vendor_min_busy_pct`/`vendor_vr_fallback_c`、`skin_trust`、timers、`fan_*` 调参映射；retired（`high`/`reset_band`/`quiet_hold`/`skin_band_c`/`ambient_*`）告警且不进 TOML；unknown/无等价键逐项 warning（不静默丢弃）；输出可 `Config::parse` 并往返等价。`migrate(old,new,dry_run)`（仅库/测试用临时目录；CLI 暴露留 P3/P4）：旧文件缺失 no-op；目标已存在拒绝覆盖；backup `<old>.bak`（默认 `/etc/sv.conf.bak`）已存在且内容不同拒绝覆盖；先备份旧字节 0644、保留旧文件、再原子写新 0644；`dry_run` 不创建/覆盖任何文件；不执行 systemctl/不写系统路径。

### 7.1 P2 独立 verifier FAIL 修复轮（2026-12-23，纯离线；未真机/未 verifier 复核）

- **退避**：AC 边沿失败保留 pending 并设 60 s 退避（期间不重写 `/var/lib/sv/{tier,turbo}`，60 s 到点重试；新边沿/用户更改重置退避与首次告警）；resume 强制重断言失败消费 `pending_resume` 并 60 s 退避（`force_resume` 仅清既有退避，不绕过失败 backoff；成功清 pending_resume/更新 last_ok）。
- **配置定时**：`Bootstrap` 来自 `config.bootstrap_at`（空禁用、自定义点、start/reload 重建 origin=now）；PL 步进用 `config.pl_step_interval`（默认 20）；`PlMode::Manual` 按 `config.pl_reassert`（默认 60）周期重发（`pl_last_send`，reload/drift 重置，写失败仍 abort）。
- **PL duty 稳定门控**：`PL_DUTY_STABLE_PCT=2`、`PL_ROOM_C=47`、`PL_ROOM_HYST_C=2`、`PL_FAR_VR_C=43=47−2×2`；`allow_up = rate_ok && (duty_stable || far)`；连续/PI 单侧未知不稳定、`(None,None)` 不阻塞。
- **外部 vendor on + manual marker**：外部/启动观测 on 且有效 marker 时记录 `manual_after_leave`；off 成功后严格 off→`pwm1_enable=1`→`pwm1=N`；off 失败保持 on/pending 60 s 重试、不写手动、不伪装 manual；手动写失败 abort fail-safe 不标 manual。
- **生产 tick**：`DAEMON_TICK_S=5`（`<15` 默认 heartbeat_timeout 余量）、`tick_due` 首次 5 s 后每 5 s；main 保留 1 s 信号轮询。
- **reload settle**：SIGHUP 合法 managed 接管调用 `skin.note_gap(BootTime(now))` 重开 120 s settle；settle 内坏读数不投票，之后仍按 debounce/规则失信任并 fail-safe cool。
- **意图错误/mode 覆盖**：`merge_policy.errors` 仅非空时写入 additive state `policy_errors`（不覆盖 last_error）；start/reload 以 `/var/lib/sv/mode` 有效 Mode 决定 handback（sv 覆盖接管、system 交还、missing 用 config、invalid 保守 system），进入 handback 前有 cpuN 节点时写一次 neutral `balance_performance`（失败 abort/交还 firmware），运行时 managed-System 仍仅 transition 写一次中性 EPP、PPD 只读。
