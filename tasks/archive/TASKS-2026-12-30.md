# sv-next 任务账本（TODO / 验证）

## Baseline
- `sv-next` master HEAD `cc2e4f1`（已推送 github+gitea master）+ 未提交工作树修复（本文中标记为 `working tree (post-cc2e4f1, uncommitted, this round)`）。已在 CFSV1-2 (Panasonic CF-SV1, 7.0.0-56-generic) 实机部署验证历史见下文/证据。
- 历史基线记录：`c25319a`/`43cceaa`/`8936825`/`6d91445`/`7b234cf`/`bf05214`/`3937446`/`b3cc953`/`7ee35c6` 及 0.2.0-12/doctor 25/25 仅作历史，不改写。

## 已完成（本轮）

### 本轮增量（post-cc2e4f1, uncommitted, this round）— VendorPerf control-handoff hardening
- [x] VendorPerf control-handoff hardening (code, offline)：新增 `VENDOR_OFF_PENDING_TIMEOUT_S=300s` fail-closed escalation。若 vendor off 仍 pending 超过 timeout，daemon abort 到 `Error`（把所有权交回 firmware，不再声称 managed control），而非无限静默重试。新增 additive 状态可观测字段：`vendor_mode`/`vendor_off_pending`/`vendor_staging`/`vendor_off_pending_for_s`。保留 60s retry backoff。
- [x] `shutdown()` 修复：若进入前已是 `Phase::Error`，保留 Error（不覆盖为 Stopped），仍尝试 handback 并保留原始错误原因；回归测试覆盖 timeout->abort->shutdown 仍为 Error。
- [x] 测试更新：`p6_vendor_handoff_audit` persistent-off-pending case 现断言 <300s 持续重试、300s 时 escalation（error）。既有 vendor tests 通过。
- 验证 PASS（离线）：`cargo test --offline --locked`（全 workspace，0 failed）；`cargo fmt --check` PASS；`cargo clippy --offline --locked --all-targets -- -D warnings` PASS。
- 风险/未验证：真实 EC 在 vendor off 失败/卡住时行为；若硬件仍停留在 vendor mode，firmware handback 是否足够；observed unknown token 盲区；resume rediscovery 依赖 `observed=="on"`。无 ABS/HARD 变化。不宣称 real-machine pass。

- [x] suspend/resume EPERM 竞态崩溃修复：resume_like EPERM 保活+下 tick 恢复；通用 chk/tick resume-race 兜底；恢复后 last_error 清理（`heartbeat failed:`/`resume race:`）。
- [x] unknown RAPL power (`power_w=None`) 按 Load gate fail-safe（避免 idle 误判）；修复+回归测试已落地（gate/daemon mock/RaplSampler，离线通过；实机未验证）。
- [x] RAPL sampler 硬化（`working tree (post-b3cc953, uncommitted)`，历史）：读失败清空 `last_sample`/`obs_anchor`/`peak`（恢复后首个成功样本只建新基线，第二个样本才计算恢复后的窗口，避免停读期间大跳变误算）；`>200W`/非有限/负值、`max==0`、`energy>max` fail-closed（unknown power + error）；wrap 无 max 时保留 baseline 但报错。`userspace/tests/p6_rapl_sampler.rs`（12 项通过）。
- [x] `fan_control_mode`/`fan_gate_active` phase-aware（`working tree (post-b3cc953, uncommitted)`，历史）：`Phase::Firmware => "firmware"`、`Phase::Error => "error"`；managed 优先级不变（`vendor_exit_pending`/`vendor`/`sensor_loss_cool`/`manual`/`pi`/`auto_curve`）；非 vendor_on/off_pending 时 sensor_loss 优先于 manual/PI/auto_curve（与实际分支一致）。`fan_gate_active` 仅当 `phase==Managed && ownership=="managed" && !off_pending && !vendor_on && !sensor_loss && !manual_active && fan config 为 Pi` 时 true；不变量：`fan_gate_active => fan_control_mode=="pi"`。修复非 PI sensor-loss 与 off_pending 的 mode 歧义。
- [x] `Phase::Stopped` 映射为 `fan_control_mode="stopped"`（`working tree (post-3937446, uncommitted)`，历史）：phase 优先级 `stopped/firmware/error`（非 managed 先按 phase 报告）；`p6_control_mode_phase` 新增 stopped 用例（该文件共 5 PASS）。
- [x] sensor-loss fail-safe 语义（代码现状）：非 vendor 路径下 sensor-loss 释放 fan override 并强制 Cool curve；vendor off pending 时提前返回（在 vendor off 成功前无法强制 cool curve），并报告 `vendor_exit_pending`。
- [x] VendorPerf off_pending 完整状态机 mock 覆盖（`working tree (post-b3cc953, uncommitted)`，历史）：外部观测 vendor="on" + sensor loss + off write fail => `vendor_exit_pending`（不误报 `sensor_loss_cool`）；`RETRY_BACKOFF_S=60` 前不重试、到/过 60s 重试；backoff 后 off 成功且 sensor loss 仍在 => 同 tick fallthrough 到 `sensor_loss_cool`；VR 恢复 => `pi`。vendor 单测也覆盖 backoff/retry 与 want=false（off fail 后再成功 -> `TierEnvelope`）。
- [x] Phase 1 VendorPerf handoff audit (code-only, offline)：**Findings (risk)** P1 off_pending 原为无限持续（60s 重试、无 timeout/escalation）；**本轮 post-cc2e4f1 部分缓解**：新增 `VENDOR_OFF_PENDING_TIMEOUT_S=300s` fail-closed escalation（abort to `Error`，交回 firmware，不再声称 managed control）；timeout 前窗口/控制约束仍在。daemon 在 off_pending/vendor-on 期间 early return（不写 curve/PL/fan PI/turbo）但保持 heartbeat/managed（timeout 前）。VendorPerf 仍 active 时真实安全性依赖 EC 行为——未证实。P1 sensor-loss + vendor-on + off-write-fail => 无 sensor_loss_cool takeover（状态 `vendor_exit_pending`，observed）。P2 resume reset 清 vendor 状态，但若 `observed=="on"` 可重发现；若 observed 为 None/unknown 存在盲区（不尝试 leave）。P2 off write failures 仅 warning+retry（60s backoff），300s timeout 后 escalation（本轮）。**Evidence (offline)** `userspace/tests/p6_vendor_handoff_audit.rs` 3 PASS（原）+ 本轮更新该 case：<300s 持续重试、300s escalation/error；既有 `p6_vendor_off_pending.rs` 覆盖 backoff + off 成功后同 tick sensor_loss_cool。**Not verified** 真实 EC 在 off_pending/VendorPerf 期间行为、真实 off-write 失败模式、真实 resume+vendor-on 硬件路径、observed=None 真实案例、firmware handback 在硬件仍 vendor mode 时是否足够。不宣称 real-machine pass。
- [x] 6i 负载脚本进一步硬化（`working tree (post-b3cc953, uncommitted)`，历史）：启动失败也将 partial pids/pgids/cleanup_errors 写入 SUMMARY/ANALYSIS/JSONL（异常携带结构化属性；main 记录 `start_load_failed`）；hwmon 发现仅选择 `name==panasonic_ec`（无 last-glob fallback），歧义/缺失 => 结构化 `hwmon_error`；samples/summary 记录 `fan_control_mode` 与 `fan_gate_active`（值/计数）；计时用 monotonic 计算 elapsed/deadline，wall-clock 保留给时间戳；`sv status` timeout/结构化错误、JSON/shape 错误记为 stop reason；`pgid_alive` 对 PermissionError/OSError 保守视为存活；参数校验（workers 1..32，seconds 1..86400）；max_samples 保护；异常退出时原子写 result；记录 `settle_error`/`pids`。ABS/HARD 不变。
- [x] 6i 负载脚本控制状态/硬件发现 fail-closed（`working tree (post-3937446, uncommitted)`，历史）：hwmon 缺失/歧义时 **不启动负载**，写 SUMMARY/ANALYSIS/JSONL，`stop_reason=hwmon_not_found|hwmon_ambiguous`，记录 `hwmon_error`/`hwmon_path`，exit 2；**hwmon 发现 ok 后、`start_load` 前**做只读 preflight（一次 `read_state()` + 校验）：不可读/坏 shape state、`phase!="managed"`（`control_state:phase=...`）、`ownership!="managed"`（`control_state:ownership=...`）、`fan_control_mode` 缺失/null/unknown 或不在 allowlist `{pi,auto_curve,manual,vendor}`（`control_state:fan_control_mode=...`）、缺温度（`missing_temps:...`）=> **不启动负载**，写 0-sample 结果（SUMMARY/ANALYSIS/JSONL）带 `stop_reason`，exit 2。既有 per-tick 检查保留；`fan_gate_active=false` 单独出现时，若 mode 为合法 managed 模式（`auto_curve`/`vendor`/`manual`/`pi`）则**不**因此停止。ABS/HARD 不变。
- [x] 6i control-state 校验统一为共享 allowlist（历史，post-bf05214）：`phase==managed`、`ownership==managed`、`fan_control_mode in {pi,auto_curve,manual,vendor}` 由同一检查函数同时用于 preflight 与 runtime loop。runtime 现也会在 ownership 漂移/非 managed、以及任意非 allowlist mode 字符串（不再仅旧 blocklist）时停止并清理 worker。ABS/HARD 不变。
- [x] 6i temp safety 统一/fail-closed（`working tree (post-7b234cf, uncommitted, this round)`）：preflight 与 runtime 共用同一顺序 `control_state -> temp validity/limits`。非有限/非数字/越界温度（`-20..150C` sanity）按 `invalid_temps` 拒绝（preflight 不启动负载；runtime stop+cleanup）。preflight 也拒绝已超过 HARD/ABS 的起始温度（不启动负载）。排序一致：control-state 原因优先于 missing/invalid/limit temp 原因；行内仍记录 temp 错误证据。ABS/HARD 不变。
- [x] repo 自测：`scripts/test-onsite-step6i-load-script.py`（15/15 PASS，本轮）覆盖既有 case + startup-failure 结果写入保留 + hwmon `panasonic_ec` 名称选择/歧义/缺失 + hwmon 缺失/歧义不启动负载 + preflight no-start（ownership/missing_temps/非法 mode/bad state 等）+ 不安全控制状态停止（含 auto_curve+gate false 合法不停止）+ runtime ownership-firmware 漂移停止 + runtime 未知 mode `"banana"` 停止（均 stop 并清理 workers）+ NaN/Inf/-Inf/non-number/out-of-range/over-hard/over-abs preflight no-start + runtime NaN stop+cleanup + runtime control-state precedence over missing temp + preflight-delay-does-not-consume-load-duration + status-timeout-stops-and-cleans + sample-interval-exceeded-stops-and-cleans + SIGTERM/SIGINT（os.kill self，main handler）=> stop_reason=="signal"+cleanup_ok+result 写入。**测试隔离修复**：sample-interval-exceeded 用例保存/恢复真实 `time.monotonic`（并断言已恢复），防止 fake clock 泄漏到后续测试（含 signal 测试）。
- [x] 6i 计时/监控硬化（`working tree (post-7b234cf, uncommitted, this round)`）：load timer 仅在 `start_load()` 成功后开始（preflight 不消耗 load duration）；脚本记录 `requested_duration_s`/`preflight_elapsed_s`/`load_elapsed_s`/`total_elapsed_s`/`load_started_at`/`max_sample_interval_s`/`sv_json_timeout_s` 与 per-sample `read_elapsed_s`。`sv status --json` timeout 默认 2s（env `SV_JSON_TIMEOUT_S`）。sample interval guard（默认 5s，env `SV_MAX_SAMPLE_INTERVAL_S`）在监控窗口卡住/过慢时 stop+clean。ABS/HARD 不变。
- [x] 6i cleanup 计时语义修复（`working tree (post-43cceaa, uncommitted, this round)`）：`worker_cleanup_elapsed_s` 现在度量负载窗口结束后的真实 worker cleanup（kill/wait/residual）；`settle_elapsed_s` 度量 cleanup 后的 settle sleep+state read；`cleanup_elapsed_s` 保留为 `worker_cleanup_elapsed_s` 的兼容别名。此前 `cleanup_elapsed_s` 实际在 cleanup 之后测量，捕获的是 settle 时间（语义错位）。ABS/HARD 不变。
- [x] 配置计时器上限（防无穷等待）；Debian sv-ctl 改为 opt-in（与契约/RPM/Arch 一致）。
- [x] packaging migration/mode publish/systemd RuntimeDirectory 修复；sysfs die 温度范围过滤；json surrogate 处理等（见 git log）。`config.rs`/`migrate.rs` 本轮 post-b3cc953 变更为 rustfmt-only（无行为变化）。

## 本轮验证记录（post-cc2e4f1, uncommitted working tree, this round, offline）
- 已通过（本轮，离线）：`cargo test --offline --locked` PASS（全 workspace，0 failed；含更新后的 `p6_vendor_handoff_audit` persistent-off-pending case：<300s 持续重试、300s escalation/error）；`cargo fmt --check` PASS；`cargo clippy --offline --locked --all-targets -- -D warnings` PASS。
- 未验证（实机）：真实 EC 在 vendor off 失败/卡住时行为；硬件仍 vendor mode 时 firmware handback 是否足够；observed unknown token 真实案例；resume + vendor-on 硬件路径。No ABS/HARD change. No real-machine pass claimed.

## Stage 2 offline audit+fix (2026-12-30, this session, HEAD c25319a pushed + working tree uncommitted)
- [x] RAPL (code fix + tests, P1/P2 safety): gap-detected / resume-like ownership-drift recovery paths 现 reset `RaplSampler` 与 `last_power_w`（`userspace/src/daemon.rs`），防止 stale RAPL window 产生 bogus-low power 并允许 suspend/gap 后 gate 误初始化为 Idle。backward/non-monotonic RAPL timestamps 现 fail-closed 为 `rapl_time_non_monotonic` 并 rebaseline（`userspace/src/sysfs.rs`）。新测试 `userspace/tests/p6_rapl_audit.rs`（6 PASS）：recovery/error clearing、max-missing edge、cached-max behavior、backward-energy glitch（large real max）、huge forward jump、backward timestamp。既有 RAPL suites 仍通过。
- [x] Sensor/vendor (audit + tests, no behavior change): 确认安全：sensor_loss + vendor/off_pending 保持 `vendor_exit_pending`（不 unsafe normal control）；同 tick off-success 且 sensor 仍 missing 时 fallthrough 到 `sensor_loss_cool`；非数字/无效 temp 字符串按 missing 处理 => `sensor_loss_cool`。剩余风险/盲区不变：TierEnvelope observed_vendor_perf unknown token（no leave attempt）、off_pending 无限重试/无升级、resume rediscovery 依赖 `observed=="on"`。新测试 `userspace/tests/p6_sensor_vendor_audit.rs`（4 PASS）。
- 验证 PASS（离线）：`cargo fmt --check`；`cargo clippy --offline --locked --all-targets -- -D warnings`；`cargo test --offline --locked`（全 workspace，0 failed）。
- 未验证：真实 EC/RAPL permission-fault/resume 硬件行为、真实 vendor observed unknown cases、battery/AC paths。No ABS/HARD changes.

## 本轮验证记录（HEAD 43cceaa pushed + working tree post-43cceaa uncommitted, this round，2026-12-30 本 session 全量离线 + CFSV1-2 受控短 smoke）
- 已通过（本轮新增/复核，离线）：`python3 -m py_compile ec/evidence/p6/onsite-step6i-load-script.py` PASS；`scripts/test-onsite-step6i-load-script.py` 15/15 PASS（含 SIGTERM/SIGINT 回归：os.kill self/main handler，断言 stop_reason=="signal"+cleanup_ok+result 写入；sample-interval-exceeded 用例已修复 fake-clock 泄漏；既有 case 仍通过）；`/tmp/opencode/test_6i_cleanup.py` 4/4 PASS；`bash scripts/m4-offline-check.sh` PASS；`bash scripts/p6-fresh-install-tests.sh` PASS；`bash scripts/p6-version-cleanup-tests.sh` PASS。
- 已通过（本 session 新增，离线，code-only）：`userspace/tests/p6_vendor_handoff_audit.rs` 3 PASS（uncommitted 新测试；vendor handoff audit：resume-like 后 observed=on 重发现、off_pending 60s 持续重试无升级、observed None/garbage/"1" 不触发 leave）。无代码变更。
- 已通过（本轮实机 smoke，CFSV1-2，2026-12-30，本 session，受控，非热/长跑/VendorPerf/RAPL 故障验收）：`python3 ec/evidence/p6/onsite-step6i-load-script.py --workers 1 --seconds 10 --out /tmp/opencode/step6i-smoke3-10s.jsonl --tag smoke3-10s` 完成 10 samples，`stop_reason=null`，`cleanup_ok=true`，无 thermal trip；temps 低位（max_skin 28.15C/max_vr 33.95C/max_die 62C）；`preflight_elapsed_s=0.039s`、`load_elapsed_s=10.0`、`worker_cleanup_elapsed_s=1.001`（真实 worker cleanup）、`settle_elapsed_s=2.029`（cleanup 后 settle sleep+state read）、`cleanup_elapsed_s=1.001`（=`worker_cleanup_elapsed_s` 兼容别名）、`total_elapsed_s=13.07`，`read_elapsed_s` ms 量级。**仅短 smoke，不宣称 real-machine pass（超出该 smoke 的实机项仍未验证）。**
- 历史 smoke（同日早先，本 round）：`step6i-smoke2-10s.jsonl`（10 samples, stop_reason=null, cleanup_ok=true, load_elapsed_s=10.0, cleanup_elapsed_s=2.033, total_elapsed_s=13.072，旧 cleanup 语义）；`step6i-smoke-10s.jsonl`（`load_elapsed_s=13.498s` overshoot，已由绝对 deadline+sleep 截断修正）。smoke2/smoke3 仅短 smoke。
- 已通过（同基线前序离线记录，保留）：`cargo fmt --check` PASS；`cargo test --offline --locked` PASS（全 workspace，0 failed；含 `p6_control_mode_phase` 5 PASS、`p6_vendor_off_pending` 1 PASS、`p6_sensor_loss_control_mode` 4 PASS、`p6_sensor_loss_combo` 5 PASS、`p6_resume_eperm` 2 PASS、`p6_resume_eperm_generic` 2 PASS、`p6_rapl_sampler` 12 PASS、`p6_rapl_daemon_gate` 2 PASS、`p6_rapl_unknown_gate` 3 PASS、vendor lib 7 PASS 等）；`cargo clippy --offline --locked --all-targets -- -D warnings` PASS。
- 未验证（实机）：AC/电池边沿、电池冷启动、RTC poweroff wake、热/ACPI 注入、真实 RAPL 权限丢失、真实 EC cool 保护、真实 vendor 0xFF/sensor-loss 行为；长跑/热负载/VendorPerf/RAPL 故障注入验收未做。新修复不宣称 real-machine pass。

## 生命周期/实机验证（连续执行）
- [x] 短 suspend/resume 多轮（含 Batch D 5/5 PASS：30/60/30/90/30s；本轮累计 10+ 轮，含 15/20/30/45/60/90/120/180/300s；rtcwake -m mem RTC 自唤醒）。结果：无崩溃、服务全程 active、自愈恢复（drift 递增、hb=true、managed）；过程可见短暂 EPERM 竞态窗口（已自愈，last_error 可短暂残留后清除）。证据：`/tmp/opencode/lifecycle-soak.jsonl`（用户环境）。
- [x] 带负载挂起（4 worker CPU load 前 suspend，3 轮 30s）。结果：恢复正常，无崩溃。证据：`/tmp/opencode/lifecycle-soak.jsonl` (batch C)。
- [x] 满载/持续负载 soak 实测（M6-3，已实测，非待做）：当前配置下 30–60min 连续满载不可持续（保护正确）。1w 100% =~375s 触 ABS 51.5C（hard:false,no trip）；2w=~101s/64s；4w=~101s。2w 无裕量试验冲到 52.25C 并触发真实 thermal trip（已恢复）→ ABS 51.5 + HARD 52 分层正确，不可缩裕量。
- [x] 可持续负载基线（重复实机验证 PASS×3）：`1-worker / 50% duty-cycle (10s on/10s off) / 30min`。
- [x] L1 长稳态 PASS：50% duty-cycle 60min，start 27.25C / peak 47.05C / final 46.55C / 3601.9s / 3335 samples / duration_done / managed+managed / thermal_trips=0 / 174 轮 reaped（`/tmp/opencode/soak-duty-1w50-L1-60m.jsonl`）。
- [x] L2 长稳态 PASS：50% duty-cycle 120min，start 28.65C / peak 48.95C / final 47.05C / 7215.3s / 6668 samples / duration_done / managed+managed / thermal_trips=0 / 360 轮 worker 全部 reaped（`/tmp/opencode/soak-duty-1w50-L2-120m.jsonl`）。
- [ ] H1 高环温 30min（等待自然较高室温；不人为加热/堵风道）。
- [x] L3 多周期 PASS：3×(50% 30min + 冷却到 VR<=35C) 自动编排，全部 duration_done/managed/thermal_trips=0。
  - c1: start 29.15C / peak 47.05C / final 47.05C / cooldown 320.5s->34.85C
  - c2: start 34.85C / peak 47.45C / final 46.55C / cooldown 321.1s->34.85C
  - c3: start 34.85C / peak 47.45C / final 47.05C
  证据：`/tmp/opencode/l3-multicycle-summary.jsonl`（各轮 jsonl 在 `/tmp/opencode/soak-duty-1w50-L3c{1,2,3}.jsonl`）。
- [ ] 33% duty-cycle（非优先）。
  - r1: start 46.05C / peak 50.35C / final 47.05C / 1802.3s / 1669 samples / trips=0 / 84 reaped（`/tmp/opencode/soak-duty-1w50.jsonl`）
  - r2: start 32.55C / peak 46.55C / final 46.05C / 1820.6s / 1684 samples / trips=0 / 85 reaped（`/tmp/opencode/soak-duty-1w50-r2.jsonl`，起始更冷）
  - r3: start 34.45C / peak 47.05C / final 46.05C / 1813.9s / 1678 samples / trips=0 / 85 reaped（`/tmp/opencode/soak-duty-1w50-r3.jsonl`）
  结论：三次均 duration_done、<51.5C、managed/managed、无 thermal trip、worker 全部回收。限定：非长期/非高环温保证；r1 峰值最接近线（裕量 1.15C）；status_ts 重复是数据质量限制。
- [ ] RTC 关机后唤醒（poweroff wake）——未执行（会真实关机；需用户在场确认后执行）：`rtcwake -m off -s 120`（或用户指定时长），唤醒后检查 `sv.service`/`sv doctor`/state。
- [ ] 超长睡眠/多天多周期 soak——未完成（当前仅分钟级最长 300s）。可继续脚本化循环（见下方命令）；多天需 unattended 计划与用户确认。
- [ ] AC↔电池实时边沿——**阻塞（物理）**：BAT1=Panasonic CF-VZSU1C 存在(97%, Not charging)，AC online=1；需用户物理拔/插电并观察状态切换。检查命令：`cat /sys/class/power_supply/AC/online /sys/class/power_supply/BAT1/status; sv status --json`。
- [ ] 真正电池冷启动策略——**阻塞（物理）**：需电池供电冷启动/重启验证默认策略与服务行为。
- [ ] 真实 thermal trip/ACPI 失败注入——**阻塞（风险/手段）**：不可盲注入；需受控方法（不破坏 EC）。当前仅有自动恢复逻辑与历史证据。
- [ ] 真机 vendor 0xFF/staging 8 核触发——**未触发**：需满足温度/负载条件；soak 中观察 vendor_seen。不能强行伪造。

## 真机发行版/安全/迁移（仍待）
- [ ] RPM/Arch 在 CFSV1 真机上的 EC/风扇/温控运行路径验证（VM 已验证安装/DKMS/卸载）。
- [ ] Secure Boot 开启下实际 MOK 签名/enrollment（当前 host SecureBoot disabled / SetupMode 1）。
- [ ] 真实 `/etc/sv.conf` 在线迁移（当前系统无 `/etc/sv.conf`）。
- [ ] 失败回滚/恢复演练（包/配置/模块）。

## 内核兼容性（deferred）
- [ ] P1-2：`panasonic_ec_zone_temp()` 用 `thermal_zone_get_zone_by_name()+thermal_zone_get_temp()`（`kernel/panasonic-ec/panasonic-ec.c`），目标内核 7.0.0-56-generic 无 refcounted lookup/put API；第三方 thermal zone 注销与读并发存在理论 UAF。`cancel_delayed_work_sync()` 仅保证本模块 work 退出。降级：die 不可用时 `die_degraded`，保留 EC skin/VR 保护（非完整替代）。待 thermal core 安全引用 API 后迁移。

## Future 项目（未排期）
- [ ] Linux 上游化与 EC 所有权设计基线：`docs/future/upstream/architecture-v3.md`、`docs/future/upstream/ec-ownership-matrix.md`（2026-12-29 定稿；仅设计基线，Phase 0 未启动，不改控制代码）。
  - 路线：上游优先只读遥测 + 粗粒度 `platform_profile`；`sv` 的 PI 风扇闭环、精细 PL/曲线/`_FSL` 保留在 DKMS 可选后端；上游接受厂商控制 ABI 不作为 `sv` 可用前提。
  - 第一个上游系列：单一硬件所有者 + 安全只读接口；不携带完整六状态仲裁机。
  - 后续（需单独排期/授权）：Phase 0 方法—调用点—执行上下文清单、DKMS 自动加载防护实现与测试、真机双写者冲突复现、上游 maintainer 沟通。

## 明确暂缓/不做
- [ ] `sv-tray`（defer）
- [ ] 上游 patch 提交（见 Future 项目）
- [ ] `cli.rs`/`daemon.rs` 拆分
- [ ] 旧栈恢复演练（`/root/sv1` 只读保留）

## 可直接执行的续测命令（需用户在场确认风险项）
```bash
# 继续多周期 suspend/resume（示例：再 10 轮）
for s in 60 120 300 60 180 300 60 120 300 600; do rtcwake -m mem -s "$s"; sleep 6; systemctl is-active sv.service; python3 -c "import json; d=json.load(open('/run/sv/state.json')); print(d.get('phase'),d.get('ownership'),d.get('heartbeat_ok'),d.get('last_error'))"; done

# RTC 关机后唤醒（会关机）
# sudo rtcwake -m off -s 120

# AC/电池边沿（物理拔插电时观察）
watch -n2 'cat /sys/class/power_supply/AC/online /sys/class/power_supply/BAT1/status; echo ---; python3 -c "import json; d=json.load(open(\"/run/sv/state.json\")); print(d.get(\"on_battery\"),d.get(\"effective_tier\"),d.get(\"fan_gate\"))"'

# soak 结果（完成后）
tail -n 5 /tmp/opencode/soak-30m.stdout.txt
python3 -c "import json; lines=open('/tmp/opencode/soak-30m.jsonl').read().strip().split('\n'); print(lines[-1])"
```
