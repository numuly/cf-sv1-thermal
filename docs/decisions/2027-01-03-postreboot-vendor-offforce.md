# 2027-01-03 — 非正常重启后 vendor `off` 幂等短路导致 `vendor_off_pending` 卡死：内核 `off-force` 令牌与 daemon 条件强制/EPLE 确认清除

> 状态：**纯离线** L2 实现、主机/静态/Rust 测试与离线门禁通过；**未真机复现/验证、未加载或卸载模块、未启停服务、未 suspend/RTC、未写真实 EC/ACPI/AML/sysfs/`/proc`/`/etc`/`/var`/`/run`/`/dev`、未部署/安装/回滚/重启、未 push、尚无独立 L2 verifier 复核**。本记录不宣称真机 PASS 或 verifier PASS；保留全部历史记录原文、waivers 与未验证项。基线 commit `3184ee6c8a4902390908847b82cea9702d728da8`（分支 `master`）。不改 `tasks/TASKS.md`、`design.md`、`docs/authorization.md`、`CF-SV1 Thermal old/**`、`/root/sv1/**`、旧证据、`systemd/**`、`packaging` 其他文件、`userspace/Cargo.toml`/`Cargo.lock`、`.gitignore`；版本保持 `2.1.4`；无新依赖（std-only）、无新 sysfs 属性/模块参数/AML 方法/裸 EC 路径/第二 EC 写者。

## 1. 背景与原始证据事实（只读证据未修改）

依据既有只读证据（原文保留未改）：

- `ec/evidence/onsite-2027-01-03-postreboot/00-SUMMARY.txt`、`03-current-health-pkg-module-service.txt`、`04-state-hwmon-cli.txt`、`07-suspend-r2-evidence-review.txt`、`09-recovery-timeline-obs.txt`
- `ec/evidence/onsite-2027-01-02-r2/r3-round3-incident.txt`、`r4-post-reboot-health-1.txt`、`r9-vendor-pending-obs.txt`、`r9-recovery-1-stop.txt`、`r9-recovery-2-rmmod-modprobe-start.txt`

已证实的现场事实：

- 前一次 boot 在 R3/120 s suspend 尝试中非正常结束（无 PM entry/exit、journald 报 corrupted/uncleanly shut down、fsck dirty、`/sys/fs/pstore` 空）；重启原因本身未知，证据明确不作根因断言。
- 非正常重启后首次启动（新 boot `2880d3e4-...`，daemon MainPID 851）：`phase=managed`、`ownership=managed`、`heartbeat_ok=true`；EC 读回 `EPLE=0x0`（`eple_raw=0x0`、`vendor_truth=inside`）；内核 `panasonic_vendor_perf` 镜像为 `off`（`vendor_mirror=false`）；daemon `vendor_off_pending=true`、`fan_control_mode=vendor_exit_pending`、`last_error="vendor perf: off write ok but EPLE still inside (eple=Some(0)); awaiting confirmation"`；`vendor_off_pending_for_s` 由 80→155→245（上限 300 s）持续增长；`panasonic_errors` 计数全 0、`doctor 25/25` 健康。
- 最小恢复（由并发会话执行、原始证据记录，非本执行者操作）：`systemctl stop sv` 交还后 `panasonic_eple` 读回 `0x1` → `rmmod panasonic_ec` → `modprobe panasonic_ec` → `systemctl start sv` 后 `managed/EPLE=0x1/vendor_off_pending=false/last_error=None` 稳定。
- 恢复前基线（重启前）`EPLE=0x1`（left），说明异常点为“EC 实际 inside 而内核镜像 off”。

## 2. 根因机制（代码确认）与未完全证实的启动时序边界

代码机制（基于基线 `3184ee6` 与当前实现）：

- `kernel/panasonic-ec/panasonic-ec-core.h` 的 `panasonic_ec_write_vendor_perf` 原在 `st->vendor_perf == target` 时直接 `return 0`（`off`/`on` 同状态幂等零 AML 写）。模块加载默认镜像 `vendor_perf=off`。
- daemon `userspace/src/vendor.rs::attempt_off` 原先只写普通 `panasonic_vendor_perf=off`。当 EC 实际 `EPLE=0x0`（inside）而内核镜像已是 `off` 时，该写入被内核幂等零写短路，不会执行 `panasonic_ec_plan_vendor_off`（`SEFM(0)→SEPL(1)→curve→PL pair`、无 `Fsl(0)`），因此 `SEPL(1)` 未发出，`EPLE` 仍为 `0x0`；daemon 每 tick 收到 `off write ok but EPLE still inside`，保持 `vendor_off_pending`、每 60 s 写退避重试，直到 300 s 超时返回 Err/abort。

**未完全证实、不作过度宣称的边界**：启动时 `panasonic_ownership=managed` 本应执行 `plan_handback`（`Fsl(0)→SEFM(0)→SEPL(1)→curve(cool)`，含 `SEPL(1)`），但既有现场证据未记录启动后 `EPLE` 何时/为何又读回 `0x0`（可能与模块镜像默认 `off` 与 EC 真实状态不一致、启动/接管时序或异常重启后的 EC 状态有关，无法从现有证据确定）。本修复不依赖解释该时序：只要处于“EC 实际 inside（`EPLE=0x0`）且内核镜像非 `on`”的状态，即确定性强制发出 vendor-off 计划。

## 3. 备选方案与拒绝理由

- **直接去掉内核 `off` 同状态幂等零写守卫**：会破坏既有 `off`/`on` 幂等零写语义与测试/安全边界（并导致所有普通 off 重复写 EC）；拒绝。
- **daemon 启动时改写 `ownership`（先 firmware 再 managed）或要求 rmmod/modprobe**：恢复流程不能要求操作者手工卸载模块；改写 ownership 会走完整 handback 但同样不解决镜像 `off` 后续普通 off 的短路，且引入不必要的 ownership 抖动；拒绝。
- **新增裸 `0xFF`/`SEPL(0)` 属性、模块参数、第二 EC 写者或任意值写入**：违反安全边界与既有 ABI 约束；拒绝。
- **仅放宽/延长 300 s 超时或超时后自动清除 pending**：放宽安全阈值、掩盖未确认离开 0xFF 的风险；拒绝。
- **所有 off 都用强制令牌**：会改变正常 vendor_on 退出路径的普通 `off` 行为/零写特性；拒绝（仅在 `EPLE=Some(0)` 且镜像非明确 `on` 时使用）。

## 4. 选定策略与安全不变量

### 4.1 内核（仅 `kernel/panasonic-ec/panasonic-ec-core.h`；`.c` 未改）

- `panasonic_ec_parse_vendor_perf` **不变**：仍只接受字面 `on`/`off`（含单个尾随 `\n`）。
- `panasonic_ec_write_vendor_perf` 增加写专用显式令牌 `off-force`（`panasonic_ec_match(buf, len, "off-force")`，允许单个尾随 `\n`；大写/多余换行/空格/其他值仍 `-EINVAL` 零写）：仅映射 `PANASONIC_EC_VENDOR_OFF` 并置局部 `force_off=1`。
- 幂等守卫保留且位于计划之前：`if (st->vendor_perf == target && !force_off) return 0;`——普通 `off` 在镜像 `off` 时仍返回 0 且零 AML 写；`on` 在镜像 `on` 时仍零写；仅 `off-force` 在镜像已 `off` 时绕过守卫并执行既有 `panasonic_ec_plan_vendor_off`（`SEFM(0)→SEPL(1)→curve→已声明 PL pair`，无 `Fsl(0)`），成功更新 `vendor_perf=off`、`pl_active`。
- 校验顺序/错误码不变：`allow_writes=0`/非 `MANAGED` `-EPERM` 零写；非法令牌 `-EINVAL` 零写；AML 失败仍既有 fail-safe/`last_reason=acpi_fail`/`-EIO`；不新增 AML 方法/操作/op 类型/模块参数/`Fsl(0)`。
- 读属性仍只返回 `on\n`/`off\n`（不返回 `off-force`）。

### 4.2 用户态 daemon（`userspace/src/sysfs.rs`、`userspace/src/vendor.rs`）

- `sysfs.rs` 新增 `write_vendor_off_force` 写 `off-force\n`；`write_vendor_perf` 原 API/语义不变。
- `VendorController::attempt_off` 策略：
  1. **EPLE-left 零写确认**：处于 `off_pending` 且本 tick 采样 `EPLE=Some(非 0)` 且镜像读值不是明确 `on`（`observed != Some(true)`）时，不写 EC，直接清除 `off_pending`/`off_pending_since`、mode 回 `TierEnvelope`、清 staging 计数/timestamp、`left_vendor=true`，保持既有 “EPLE confirmed left” 事件与 `manual_after_leave` 重取（手动写失败仍返回 Err）。该确认位于 60 s 退避/300 s 超时判断之前，因此恢复后下一 tick 立即清除，不等待 60 s/300 s。
  2. **条件强制写**：确实需要写 off 时，仅当 `EPLE==Some(0)` 且镜像不是明确 `on` 时写 `off-force`；否则保持普通 `off`（正常 vendor_on/镜像明确 `on`、EPLE unknown/不可读 legacy 路径）。
  3. 保留 60 s 写退避、300 s 超时 Err/abort 语义；EPLE 持续 inside 时每 60 s 重试仍用 `off-force` 下发 `SEPL(1)`，仍到 300 s 才失败；`off_pending` 期间不写其他控制。
  4. 同 tick 采样说明：`input.eple` 为该 tick 写前采样；强制写后同 tick 仍看到 inside 时保持 pending/warning（`awaiting confirmation`），下一 tick 重新读 EPLE 后由 (1) 清除。
- 未改 daemon 正常策略路径/阈值/时钟/延迟；无新依赖、无新 sysfs 属性/文件；成功/失败事件文案与 legacy accept（EPLE unavailable）语义保持。

### 4.3 安全不变量（不变）

- 单一 EC 写者、单 mutex、白名单 AML/命令 `0xB5`/寄存器 `0x79`/`0xCA`/`0xCB`/5 次 `acpi_evaluate_integer` 不变。
- 内核临界阈值 skin≥43000/VR≥52000/die≥90000 连续 3 次、用户态阈值/ABS/HARD、PL/曲线/风扇策略/心跳 5–30 默认 15、DMI `CFSV1*` fail-closed 均不变。
- vendor 60 s 重试退避、300 s pending 超时 abort、`off`/`on` 幂等零写语义、EPLE 不可读 legacy accept 语义均不变。

## 5. 测试、门禁与证据（均为离线实际执行结果）

- **内核 host selftest**（`tests/p1/test_panasonic_ec_p1.c`，由 `scripts/m3-offline-check.sh` 运行）：新增 `test_vendor_off_force` 覆盖镜像 `off` 且无/有已声明 PL pair 时 `off-force`（含换行/不含换行）精确 3/5 op 计划（含 `SEPL(1)`、无 `Fsl(0)`、无坏 PL）；失败注入遵循既有 fail-safe；`off` 幂等零写回归保持；非法令牌（`OFF-FORCE`/`off-force \n`/`off-force\n\n`/`force-on`/`off-forcex`/`on-force` 等）`-EINVAL` 零写；非 `MANAGED`/`allow_writes=0` `-EPERM` 零写。
- **静态检查**（`tests/p1/check_static.py`）：精确扩展 vendor 断言——parse 仍仅 `on`/`off` 且不含 `off-force`；`off-force` 仅在 write 显式分支且只映射 OFF；`if (st->vendor_perf == target && !force_off)` 幂等守卫仍在计划之前；`force_off=1`/`!force_off` 各仅一处；未删除/放宽既有断言。
- **Rust 单测 + 集成测试**：`userspace/src/vendor.rs` 新增 3 项单测（条件选择 off-force/普通 off/legacy accept；EPLE-left 确认绕过 60 s 退避零写；确认后 manual 重取及手动写失败返回 Err）与 `userspace/tests/security_b3.rs` 新增 5 项集成测试（启动 `EPLE=0x0`/firmware/镜像 off → managed/`vendor_exit_pending`/写 `off-force\n`；EPLE 变 `0x1` 下一 tick 零写清 pending/回 PI/清 last_error 且跨 300 s 不误报；持续 inside 时 <60 s 零写、60 s/120 s 重试 off-force、300 s 仍超时 error；正常 vendor_on/镜像 on/EPLE 0 或不可读仍普通 `off\n` 与 legacy 文案；镜像 on + EPLE left 仍普通 `off` 清镜像）。既有 `p2_vendor` 的 EPLE-zero 场景精确补为镜像明确 `on`（普通 off 断言保持），原 `p6_vendor_off_pending`/`p6_vendor_handoff_audit`/`p6_sensor_vendor_audit` 等不回归。
- **离线门禁实跑结果**：
  - `cargo fmt --check` → exit0
  - `cargo test --offline --locked` → exit0，**383 passed / 0 failed**（原 375 + 新增 5 集成 + 3 单测）
  - `cargo clippy --offline --locked --all-targets -- -D warnings` → exit0
  - `cargo build --offline --locked --release` → exit0
  - `bash scripts/m3-offline-check.sh` → exit0，末行精确 `M3 OFFLINE CHECK: OK`（P1 host selftest OK、P1/M3 static OK）
  - `bash scripts/m4-offline-check.sh` → exit0，末行精确 `M4 OFFLINE CHECK: OK`（离线 deb 构建/检查通过、C/H/ko 哈希匹配）
  - `git diff --check`（工作树与 `3184ee6c..HEAD` 提交范围）→ exit0
- **哈希台账**（`.c` 未改，`.h` 与仓库就地 `.ko` 更新）：`panasonic-ec.c` `0d34ebce2545098fbc1655c3ff4ed2979e6870acf33a8c218c35125a5f3f442e`；`panasonic-ec-core.h` `9dfc782c62251890dc7a05d155f281466b4e1f13848fac4fa50274433a03ea20`；`panasonic-ec.ko` `6db25e53c8390acef61a33078fb102c20c1f81e9e17d2f22be2ecb952d5b86a4`。`packaging/dkms/source.sha256` 仅 header 行更新（Makefile/dkms.conf 未动），`scripts/m4-offline-check.sh` 仅 `EXPECTED_H_SHA`/`EXPECTED_INPLACE_KO_SHA` 更新（`EXPECTED_C_SHA` 保持且三项与实测一致），未放宽/删除任何检查。
- **文档**：`docs/abi.md` §11 更新读/写令牌语义（读仍 on/off、写 on/off/off-force、需 MANAGED、非法/失败不变、幂等保留、无新 AML/op/参数）；`docs/daemon.md` 两处 vendor 描述补充条件强制与 EPLE-left 确认清除、60 s/300 s 不变、正常路径普通 off、legacy 不变；`docs/gates.md`、`docs/test-report.md` 追加本轮记录；保留历史记录原文/waivers。
- **证据**：`ec/evidence/security-2027-01-03/`（新目录，不覆盖任何旧证据）含 `00-SUMMARY.txt`、`00-SHA256SUMS.txt`、`01-precheck-git-baseline.txt`、`02-cargo-fmt.txt`、`03-cargo-test.txt`、`04-cargo-clippy.txt`、`05-cargo-build-release.txt`、`06-m3-offline.txt`、`07-m4-offline.txt`、`08-git-diff-check.txt`、`09-kernel-hash-sync.txt`、`10-git-log-diff-scope.txt`、`11-final-state.txt`。

## 6. 未验证、风险与边界

- 纯离线：**未真机复现**非正常重启场景，未验证新模块/新 daemon 在真实 EC/hwmon 上的 `off-force` 写入、`EPLE` 读回变化、启动时序或恢复路径；所有结论仅基于主机 selftest、静态检查、Mock/Rust 测试与离线构建。
- 未解释也未由本修复消除“非正常重启后为何/何时 EPLE 读回 0x0”的上游原因；本修复只保证在“EC actual inside 且镜像非 on”状态下确定性发出 vendor-off 计划，并在 EPLE 确认 left 后立即清除 pending。
- `off-force` 写令牌扩展了已文档化写 ABI（读不变）；旧用户态不会写该令牌，新 daemon 依赖新内核模块（旧模块会对 `off-force` 返回 `-EINVAL`，daemon 按 off 写失败保持 pending/60 s 重试/300 s 超时既有 fail-safe 路径处理，不会引入新写者或放宽阈值；升级/混用场景未真机验证）。
- 未真机验证真实 ACPI/AML 失败注入、真实 EC 重启后 EPLE 状态、真实 `0x79`/`PL` 读回、真机部署/升级/回滚；RTC/suspend、电池/边沿、长时 soak、M6-3/M6-4 等全部历史 waivers/未验证项保留。
- **尚无独立 L2 verifier 复核**；不宣称真机 PASS、verifier PASS、里程碑重开/完成或旧 waivers 关闭。

## 7. 基线与提交链（不 amend/rebase/push；本文件不引用自身提交 hash）

- 基线：`3184ee6c8a4902390908847b82cea9702d728da8`（父链与 `master`；起始工作区干净）。
- 提交 1：`918e988cb1ec05f10e82ae86c264a5ee7a05aeb7`（父 `3184ee6c8a4902390908847b82cea9702d728da8`）`fix(kernel): add explicit off-force vendor_perf token to bypass idempotent off no-op` — `kernel/panasonic-ec/panasonic-ec-core.h`、`tests/p1/test_panasonic_ec_p1.c`、`tests/p1/check_static.py`、`packaging/dkms/source.sha256`、`scripts/m4-offline-check.sh`。
- 提交 2：`5b965b6321bf0ecf09d9ee55be5366ac1f31ef7c`（父 `918e988cb1ec05f10e82ae86c264a5ee7a05aeb7`）`fix(daemon): force off when EPLE inside/mirror off and confirm EPLE-left pending` — `userspace/src/sysfs.rs`、`userspace/src/vendor.rs`、`userspace/tests/p2_vendor.rs`、`userspace/tests/security_b3.rs`。
- 提交 3（本轮 docs 收尾，独立 commit，自身 hash 见 `git log --oneline 3184ee6c..HEAD` 与 `ec/evidence/security-2027-01-03/10-git-log-diff-scope.txt`，不在本文件内自引用）：`docs(security): record post-reboot vendor off-force decision, ABI and gates` — 本决策文档、`docs/abi.md`、`docs/daemon.md`、`docs/gates.md`、`docs/test-report.md`。
- 回退仅通过后续 `git revert`/新提交；本轮不执行任何回退/部署/真机操作。
