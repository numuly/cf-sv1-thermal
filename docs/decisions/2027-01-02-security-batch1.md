# 2027-01-02 — security-2027-01-02 批次 1：F-005 有界 handback 重试、心跳余量、空指针、EPLE 文案、sensor_loss 释放与 reboot 边界（离线）

> 状态：离线实现、测试与门禁通过；**未真机验证、未加载/卸载模块、未写真实 EC/sysfs/`/etc`/`/var`、未启停服务、未部署、未 push、尚无独立 L2 verifier 复核**。不宣称真机通过或 verifier PASS；保留全部历史 waivers/未验证项。不改 `design.md`、`tasks/TASKS.md`、`systemd/**`、`packaging/**`（仅 `packaging/dkms/source.sha256` 的 C/header 两行）、`CF-SV1 Thermal old/`、历史证据、`/root/sv1/**`。

## 范围与不变量

- 6 项：F-005 内核 fail-safe 失败后有界重试；daemon 1 s 心跳余量；防御性空指针；VendorPerf EPLE 文案区分；sensor_loss release 重复写；reboot notifier `paused=1` 设计边界。
- 安全阈值不变：内核 `skin ≥ 43000 / VR ≥ 52000 / die ≥ 90000 m°C` 连续 3 次；用户态 `42.5/51.5/89.0 °C` 与 ABS/HARD 阈值不放宽。
- 内核唯一参数与 ABI 范围不变：`heartbeat_timeout` 5–30 秒/默认 15 秒；AML 白名单/调用数（5 次 `acpi_evaluate_integer`）、PL/曲线/风扇策略、DMI `CFSV1*`、单 EC 写者不变；无新依赖（std-only，`Cargo.lock` 仅 `sv`）、无新 socket/IPC/运行时脚本/放宽参数。
- 模式 L2 纯离线：未部署、未写真实 EC/sysfs/模块/服务。

## Item 1（F-005，中高）：内核 fail-safe 失败后保持 pending，由 watchdog 周期有界重试

- **问题**：`panasonic_ec_fail_safe()` 失败只逐项计错并置软件 `FIRMWARE`，不保留“硬件 handback 未确认/失败待重试”状态；watchdog 只在心跳超时时再次触发，失败后无周期有界重试，也没有可观测 pending 字段。
- **方案/实现位置**：
  - `kernel/panasonic-ec/panasonic-ec-core.h`：`struct panasonic_ec_state` 新增 `int handback_pending; unsigned int handback_retries; unsigned int handback_retry_wait;`，常量 `PANASONIC_EC_HANDBACK_RETRY_MAX=5`、`PANASONIC_EC_HANDBACK_RETRY_WAIT=5`；`panasonic_ec_state_init()` 清零三者；新增 `panasonic_ec_handback_confirm()`（清 pending/retries/wait）与 `panasonic_ec_handback_retry_step()`。
  - `panasonic_ec_fail_safe()`：仍先 `panasonic_ec_mark_firmware(st)` 并执行一次完整 4-op handback（`Fsl(0)→SEFM(0)→SEPL(1)→EC88(B5,0x79,0,0)`）；失败项逐项 `(*errors)++`；任一 op/plan/exec 失败（含 `!exec`）置 `pending=1, retries=0, wait=RETRY_WAIT`；全部成功确认清除。不改 `last_reason`、不递归 suspend plan。
  - `panasonic_ec_handback_retry_step()`：`!st`/`!pending`/`retries >= RETRY_MAX` 直接返回且零 exec/零计错/零状态变化；`wait > 0` 仅 `wait--`；`wait == 0` 执行一次完整 4-op handback（仅软件 `FIRMWARE`，绝不恢复 `MANAGED`/manual/override，不改 `last_reason`）；失败逐项计错、`retries++`、`wait=RETRY_WAIT`、保持 pending；成功清 pending/retries/wait。确定性语义：失败后 5 次 tick 倒计时 `5→0`，第 6 次调用执行首次重试；总 AML 尝试上界 = 初始 4 + 5×4 = 24，达到上限后停止 AML 写且 pending 仍可观测。
  - 成功确认路径：成功 full handback（`fail_safe`、retry）、`write_ownership` plan 成功（managed takeover/firmware）、`write_pwm_enable=3` 成功、`exit_handback` 成功。`panasonic_ec_mark_firmware()`/suspend 两段式成功/`panasonic_ec_resume_state()` **不清除**既有 pending（保持待重试方向；suspend 失败后 resume 由 watchdog 继续重试；非 pending 时 FIRMWARE suspend 仍零写）。
  - `kernel/panasonic-ec/panasonic-ec.c`：watchdog workfn（每 1 s tick，持同一 mutex）先调用 `panasonic_ec_handback_retry_step(&panasonic_ec_state, panasonic_ec_exec_op, NULL, &errors)`，再执行既有 `heartbeat_expired` 检查；errors 累计 `atomic64_add(&panasonic_ec_acpi_errors)`；保留 exiting/paused 与 reschedule 语义。`panasonic_ec_exit`/reboot/suspend 取消 work 的既有语义不被破坏；exit/reboot 为终端路径，取消 work 后不再进行 watchdog 重试（见 Item 6 边界）。
- **ABI additive 字段（`panasonic_errors`）**：前六行顺序/格式完全兼容（`acpi_errors`/`invalid_temp`/`watchdog_timeouts`/`thermal_trips`/`die_source`/`last_reason`），其后追加 `handback_pending=%d\n`（0/1）与 `handback_retries=%u\n`（当前重试计数）；读不重置；旧消费者按 key 解析兼容。`docs/abi.md` 新当前节明确 additive；历史“六字段/不新增 errors 字段”保留为历史时点表述。
- **测试覆盖**：`tests/m3/test_panasonic_ec_m3.c`（原有断言兼容并补充 pending 断言；新增 `test_handback_pending_retry_success`、`test_handback_retry_bounded`、`test_handback_never_failed_and_confirmation_paths`）覆盖：失败→pending 保持且原状态/错误计数正确；5 tick 倒计时与第 6 次重试成功清 pending 后零写；连续失败至 `RETRY_MAX=5` 后即使再调用也零写/零错误/状态不变；从未失败零 exec；各成功确认路径；suspend/resume 不清 pending 且 suspend 失败后 resume 可继续重试；非 pending FIRMWARE suspend 零写；既有 thermal/watchdog/suspend/reboot/exit/AML-fail 路径兼容。`tests/m3/check_static.py`、`tests/p1/check_static.py` 精确更新 errors 首六字段 + 追加两字段（不弱化其他检查）；`tests/m2/check_static.py` 为已失效的历史 M2 脚本未改，不在当前 M3/M4 门禁路径。
- **文件**：`kernel/panasonic-ec/panasonic-ec-core.h`、`panasonic-ec.c`、`kernel/panasonic-ec/README.md`、`tests/m3/test_panasonic_ec_m3.c`、`tests/m3/check_static.py`、`tests/p1/check_static.py`、`docs/abi.md`、`packaging/dkms/source.sha256`、`scripts/m4-offline-check.sh`。
- **commit**：`27acb75`（F-005 实现） + `5508ba3`（Item 3 空指针，后续再次精确更新哈希台账）。

## Item 2（中）：`heartbeat_timeout=5` 与 daemon 心跳余量

- **问题**：daemon 仅在 5 s 控制 tick 内写心跳，合法最小 `heartbeat_timeout=5` 下心跳间隔 5 s 无余量（抖动/延迟可能误触 watchdog）。
- **方案/实现位置**：保持内核参数 ABI（5–30/默认 15）不变。`userspace/src/daemon.rs` 新增 `HEARTBEAT_INTERVAL_S=1` 与 `heartbeat_at(now)`：仅 `Phase::Managed` 写 `panasonic_heartbeat=1\n`（非 Managed/Stopped/Firmware/Error 零写）；失败不 panic、不立即写 EC 控制，置 `heartbeat_ok=false` 并有界记录 `last_error`（`bounded_reason("heartbeat failed: ...")`，≤`MAX_ERROR_CHARS=160`），交下一 5 s 控制 tick 既有 resume-race/abort 逻辑恢复或安全处理；成功置 `heartbeat_ok=true` 并清理 `heartbeat failed:`/`resume race:` 错误（与 tick 一致）。`userspace/src/main.rs` 1 s timerfd 循环在 `Managed` 且未到 5 s 控制 tick 的轮次调用 `heartbeat_at(mono)`（失败仅 eprintln 不退出），`tick_due` 时仍调用 `tick_clock_at` 且 tick 内既有 heartbeat/错误恢复/resume-race 逻辑保持不变。心跳间隔约 1 s，最小合法 `heartbeat_timeout=5 s` 下 ≥4 s 余量（默认 15 s 余量更大）。新增 getter `heartbeat_ok()`/`last_error()` 供测试。
- **测试覆盖**：`userspace/tests/security_b1.rs`：`heartbeat_interval_margin_against_min_kernel_timeout`（1 s 间隔 < 5 s 最小 timeout，≥4 s 余量，`DAEMON_TICK_S==5`）、`heartbeat_at_managed_writes_only_heartbeat`、`heartbeat_at_non_managed_phases_do_not_write`（Firmware/Stopped/Error）、`heartbeat_at_failure_is_bounded_and_next_tick_recovers`（失败有界/不控制写/不 panic，成功清错，下一 `tick_at` 恢复）；既有 tick/heartbeat/resume 测试全部通过。
- **文档**：`docs/daemon.md` §3.2/§3.4/§7 更新为 1 s 心跳 + 5 s 控制 tick（不再写“未到 tick 不写 heartbeat/每 5 s”）；`docs/abi.md`/`docs/contract.md` 当前节注明 ABI 范围未变与测试。
- **commit**：`a7ecef9`。

## Item 3（低）：防御性 `fail_safe(NULL)` / `exec_plan(NULL, ...)` 空指针

- **方案/实现位置**：`kernel/panasonic-ec/panasonic-ec-core.h`：`panasonic_ec_fail_safe(NULL, ...)` 立即返回（零 exec/零错误计数/不 deref）；`panasonic_ec_exec_plan(st, NULL, ...)` 返回 `PANASONIC_EC_RET_EIO` 且不 deref（零调用/零计错/状态不变）；`plan->count <= 0` 保持返回 0；`st==NULL` 失败路径经 `fail_safe(NULL)` 安全处理；同类保护 `panasonic_ec_suspend_handback(NULL, ...)` 与 `panasonic_ec_mark_firmware(NULL)`。
- **测试覆盖**：`tests/m3/test_panasonic_ec_m3.c::test_defensive_null_pointers` 覆盖 `fail_safe(NULL)`、`fail_safe(&st, NULL, ...)`、`exec_plan(st, NULL)`、`exec_plan(NULL, NULL)`、空 plan、`exec_plan(NULL, plan)` 成功/失败路径、`suspend_handback(NULL)`，断言无调用/无错误计数/状态不变（按契约定义）；`tests/m3/check_static.py` 增加静态守卫断言。
- **commit**：`5508ba3`（含哈希台账/m4 精确更新）。

## Item 4（P3，可观测性）：VendorPerf EPLE 不可读文案区分

- **方案/实现位置**：`userspace/src/vendor.rs` `attempt_off` 成功接受 off 时按 `VendorTruth::from_eple(eple)` 区分事件：
  - `eple=Some(v)` 且 `v!=0`（`Left`）→ 保持 `vendor perf: left 0xFF (panasonic_vendor_perf=off, EPLE confirmed left)`；
  - `eple=None`（不可读/Unknown，legacy accept）→ `vendor perf: left 0xFF (panasonic_vendor_perf=off, EPLE unavailable, legacy accept)`，**不含** `EPLE confirmed left`；
  - `eple=Some(0)`（Inside）保持 pending/warning（`EPLE still inside`），不报告 left。
  - off 接受语义、manual retake、staging/mode 转换不变。
- **测试覆盖**：`userspace/tests/p2_vendor.rs::vendor_off_event_distinguishes_eple_confirmed_left_and_unavailable`：`None`（`left_vendor=true`、`off_pending=false`、`TierEnvelope`、事件含 unavailable/legacy 且不含 confirmed left、off 只写一次）、`Some(1)`（confirmed left）、`Some(0)`（pending/warning、不 left）。既有 vendor 测试全部通过。
- **文档**：`vendor.rs` 注释、`docs/abi.md` 当前节、本决策。
- **commit**：`f8b174c`。

## Item 5（P3/P4）：sensor_loss manual/resume release 只在状态转换时写一次

- **根因**：`had_manual = manual_speed.is_some() || matches!(last_fan, Manual)` 每 tick 重算，marker 持续存在时恒 true → 每 tick 写 `pwm1=0`；且 `release_pending && duty==0` 成功 release 后未清 `release_pending`。
- **方案/实现位置**：`userspace/src/daemon.rs` 新增 `sensor_loss_released` 状态与纯决策 helper `sensor_loss_release_needed(manual_marker, last_fan_manual, duty, release_pending, sensor_loss_released)`；sensor_loss 分支仍强制 Cool curve + 释放 override + 不应用 manual/PI；仅当需要时（首次进入/Manual 状态/duty>0/release_pending）执行一次 `release_fan`；成功 `chk` 后**无条件**调用 `fan.on_system_release(true)` 清 `release_pending` 并置 `sensor_loss_released=true`；`chk` 失败（chk Err）时 pending 保持、下次可重试；后续同状态 tick 不重复 `release_fan`；resume/gap 经 `reset_for_resume()` 重置 `release_pending`（`reset_applied()`/非传感器丢失时清 `sensor_loss_released`）后可再写一次再清零；传感器恢复后 manual 仲裁（marker 保留、恢复后重回 manual）与 Pi/自动重写行为不变。
- **可达性如实说明（F-001 后）**：F-001 之后常规 `Managed` tick 在进入 apply_clock_at 控制路径前已因 `temps_safe(&tel)` 失败（缺失/负/非有限温度）而进入 firmware safety hold；`Daemon::start`/`reload_at` 亦要求 `auto_safe`/`explicit_safe`（温度安全）。因此 `sensor_loss` 控制分支在当前 F-001 语义下是**防御性/常规 tick 不可达路径**。**本轮未为制造测试而放宽 F-001 safety hold**；测试通过模块内决策 helper + `FanController` 状态转换单测（`daemon.rs::tests::b1_sensor_loss_release_transition_is_once_and_failed_keeps_pending`、`b1_resume_release_pending_duty_zero_clears_after_one_release`）以及端到端可达的 manual 仲裁回归（`userspace/tests/security_b1.rs::manual_marker_arbitration_survives_sensor_loss_hold_and_restores`，验证传感器丢失→F-001 firmware hold、marker 保留、无 pwm1 写、恢复+reload 后 manual:55 重写）覆盖。**不宣称 sensor_loss 分支端到端直写覆盖，不放宽 F-001。**
- **文档**：`docs/daemon.md` 新增 `security-2027-01-02 批次 1` 当前节如实记录可达性与测试；本决策。
- **commit**：`8222c42`。

## Item 6（低）：reboot_notify `paused=1` 设计边界（不伪修）

- **评估结论**：`panasonic_ec_reboot_notify` 仅响应 `SYS_POWER_OFF`/`SYS_HALT`/`SYS_RESTART` 终端路径；触发后置 `paused=1`、取消 watchdog/thermal work，并在锁内执行 `reboot_event`（MANAGED 交还固件/原因 `reboot`，非 MANAGED 仅软件置 firmware）。内核 reboot notifier 无“重启取消/失败恢复”回调；置 `paused=1` 后停止 watchdog/thermal（以及 F-005 的 pending handback 重试）是关机阶段的正确 fail-safe 方向（避免关机期间继续 AML 写 EC）。强行自动恢复/定时重排可能引入关机阶段非预期 EC 写或竞态，**不实现自动恢复**。
- **明确边界**：触发 reboot notifier 后模块保持 `paused`（watchdog/thermal 与 pending handback 重试均停止）直到卸载/重载或关机完成。若关机被中止且模块仍在内存，操作者/服务恢复步骤为在安全状态下 `rmmod`/`modprobe`（或重新加载）以重新启用保护。记录为明确设计边界/未验证项（真机 reboot notifier 未测），不改现有 notifier 行为/`paused` 语义/顺序，不宣称已修复为自动恢复。
- **文档**：`docs/abi.md` 当前节、`docs/daemon.md` 当前节、`docs/contract.md` 当前节、`kernel/panasonic-ec/README.md`、本决策。
- **commit**：本轮 docs-only 收尾 commit（docs/README；无代码行为改动）。

## 行为常量与固定值（本轮未放宽）

- 内核：`PANASONIC_EC_SKIN_CRIT_MC=43000L`、`PANASONIC_EC_VR_CRIT_MC=52000L`、`PANASONIC_EC_DIE_CRIT_MC=90000L`、`PANASONIC_EC_THERMAL_STREAK=3`、`PANASONIC_EC_HEARTBEAT_MIN_S=5`、`PANASONIC_EC_HEARTBEAT_MAX_S=30`、`PANASONIC_EC_HEARTBEAT_DEFAULT_S=15`、`PANASONIC_EC_DIE_TEMP_MIN_MC=0L`、`PANASONIC_EC_DIE_TEMP_MAX_MC=200000L`、`PANASONIC_EC_HANDBACK_RETRY_MAX=5`、`PANASONIC_EC_HANDBACK_RETRY_WAIT=5`。
- 用户态：`DAEMON_TICK_S=5`、`HEARTBEAT_INTERVAL_S=1`、`MAX_ERROR_CHARS=160`、安全阈值 42.5/51.5/89.0（及 ABS/HARD）未改；`VENDOR_OFF_PENDING_TIMEOUT_S=300`、`RETRY_BACKOFF_S=60` 等 vendor 常量未改。

## 提交链（本轮；不 amend/rebase/push）

- 基线：`c5f5f4190badfb91f524b591c1a7ea71965abb07`
- `27acb75` F-005 内核有界 handback 重试（Item 1）
- `a7ecef9` daemon 1 s 心跳余量（Item 2）
- `5508ba3` 防御性空指针（Item 3；含哈希台账精确更新）
- `f8b174c` VendorPerf EPLE 文案区分（Item 4）
- `8222c42` sensor_loss release 状态转换（Item 5）
- `03b3896` 测试 clippy 常量断言修复（`userspace/tests/security_b1.rs`，不改变实现语义；使 `clippy -D warnings` 通过）
- `48b2259` 收尾 docs-only commit（Item 6 文档/边界 + `docs/gates.md` + 本决策）
- 本文件提交链补记（docs-only 修正；提交自身哈希见 `git log --oneline` 与 `ec/evidence/security-2027-01-02/security-b1-git-check.txt`）。

## 最终哈希台账（收尾时）

- `kernel/panasonic-ec/panasonic-ec.c` sha256 `0d34ebce2545098fbc1655c3ff4ed2979e6870acf33a8c218c35125a5f3f442e`
- `kernel/panasonic-ec/panasonic-ec-core.h` sha256 `c721d0bdebe5815cedb63fdb7ba507209a799ad32c035d3e494d0d7a2239f228`
- 仓库就地构建 `kernel/panasonic-ec/panasonic-ec.ko` sha256 `5992b34bf71463a66bcef3c5dae94cad77a58b7544a6f2615cbc318e265d5807`
- `packaging/dkms/source.sha256` 仅更新 `panasonic-ec.c`/`panasonic-ec-core.h` 两行（Makefile/dkms.conf 行未改）。
- `scripts/m4-offline-check.sh` 仅精确更新 `EXPECTED_C_SHA`/`EXPECTED_H_SHA`/`EXPECTED_INPLACE_KO_SHA`，clean-copy 检查与其他规则未放宽。

## 门禁与证据

- 最终离线门禁（详见 `ec/evidence/security-2027-01-02/security-b1-gates.txt`、`security-b1-cargo-test.txt` 与 `docs/gates.md` 当前节）：
  - `cd userspace && cargo fmt --check`
  - `cd userspace && cargo test --offline --locked`
  - `cd userspace && cargo clippy --offline --locked --all-targets -- -D warnings`
  - `cd userspace && cargo build --offline --locked --release`
  - `bash scripts/m3-offline-check.sh`（末行 `M3 OFFLINE CHECK: OK`）
  - `bash scripts/m4-offline-check.sh`（末行 `M4 OFFLINE CHECK: OK`）
  - `git -C /root/sv-next diff --check`
- 证据目录（git ignored，不提交）：`ec/evidence/security-2027-01-02/security-b1-{precheck,item1-core,item2-heartbeat,item3-null,item4-vendor,item5-sensor-loss,item6-docs,gates,cargo-test,git-check,notes}.txt`；未覆盖既有 `f001-*`/`f002-*`。

## 未验证项与边界

- 纯离线：未真机验证、未加载/卸载模块、未读/写真实 EC/ACPI/AML/sysfs/`/etc`/`/var`、未启停服务、未部署、未 push；无真实 ACPI 失败注入/真实 reboot notifier/真实 watchdog 重试硬件行为验证。
- F-005 重试在 mock 主机自检与静态检查覆盖；真实 EC/AML 连续失败/恢复、真机下 watchdog 1 s 调度与重试上限未真机验证。
- Item 5 `sensor_loss` 分支常规 tick 不可达（见上），不宣称端到端直写覆盖；仅模块内决策 helper/FanController 单测与 manual 仲裁端到端回归。
- Item 6 真机 reboot notifier 未测，不宣称自动恢复；模块在关机中止后保持 paused 的现场行为未验证。
- 尚无独立 L2 verifier 复核；不宣称 verifier PASS、真机 PASS 或关闭任何历史 waivers。
