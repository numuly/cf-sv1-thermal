# 2027-01-02 — F-001：拒绝物理上不可能的负 Die 温度（离线安全修复）

> 状态：离线实现与门禁通过；**未真机验证、未加载模块、未写 EC/sysfs、未部署、未 push、尚无独立 L2 verifier 复核**。不宣称真机验证或 verifier PASS。仅处理 F-001；不改阈值/ABI 语义（43/52/90、42.5/51.5/89、PL/曲线/风扇策略、错误字段集合不变），不新增依赖，不改 `tasks/TASKS.md`。

## 问题与有效范围

- Die thermal zone（`x86_pkg_temp`/`TCPU`）此前接受 `-50000..=200000` m°C；用户态 sysfs 也接受 `-50000..=200000`，负 Die（如 `-50000`、`-1`、`-274000`）可能被当作有效/低温值继续控制，且 `die_degraded`/`die_source` 误报 `ok`。
- F-001 统一物理有效范围：**`0 <= temp_mc <= 200000`（0 °C 下限，拒绝全部负值；上限 200000 不变）**。物理不可能负值/越界按不可用处理；`None`、NaN/inf、负值均不是安全温度。

## 内核语义（`kernel/panasonic-ec/panasonic-ec.c`、`panasonic-ec-core.h`）

- `panasonic-ec-core.h` 新增常量 `PANASONIC_EC_DIE_TEMP_MIN_MC=0L`、`PANASONIC_EC_DIE_TEMP_MAX_MC=200000L` 和纯 helper `panasonic_ec_die_temp_valid(long mc)`（host 可测）。
- `panasonic_ec_zone_temp()` 改用该 helper；负/越界返回 `-EIO`。结果：thermal work 中 `dv=0` → `die_degraded=1` → `panasonic_errors` 的 `die_source=degraded`；die 不参与 `panasonic_ec_thermal_step`（不触发 trip、按无效处理并重置 die streak），EC skin/VR 保护不变。
- 未改变 EC50 校验、43/52/90 阈值与连续 3 次 streak、模块参数（仅 `heartbeat_timeout`）、AML 白名单与 5 次 `acpi_evaluate_integer` 调用数、`invalid_temp` 计数语义、错误字段集合与 ABI。

## 用户态语义（`userspace/src/sysfs.rs`、`daemon.rs`、`policy.rs`）

- sysfs：`read_thermal_die_cached` 缓存路径与 rescan 路径共用 `die_temp_mc_valid`（`0..=200_000`），负 Die 映射为 `None`（不可用），`0` 与 `200000` 有效、`200001` 无效；负值不得在混合 zone 中胜出。
- 统一物理有效性谓词：`temp_physically_valid(v) = Some(x) && x.is_finite() && x >= 0.0`；`temps_safe` 要求 skin/vr/die 均物理有效且 `<` 既有 `SAFETY_SKIN_MAX_C=43`/`SAFETY_VR_MAX_C=52`/`SAFETY_DIE_MAX_C=90`（上限不放宽）；`None`、NaN/inf、负值均无效。
- `sensor_loss`（state 输出/控制路径）使用同一谓词：负/非有限/缺失温度按传感器丢失/不可用处理，绝不当低温继续 PI/曲线/PL/vendor/Turbo 控制。
- 启动/接管前安全 gate（`auto_safe`/`explicit_safe`/`safety_reason`）：负 Die（以及经 sysfs 变为 `None` 的负 Die）、缺失/非有限温度或 `die_source=degraded`/errors 不满足时不得写 `ownership=managed`/`heartbeat=1`；保持 FIRMWARE/safety hold 并给出有界原因（沿用 `safety hold: ...` 格式，温度原因含 temperatures）。
- 已 Managed 的常规 tick：控制写入前重查 `temps_safe(&tel)` 及既有 errors 判定；温度不安全（含负值/缺失/非有限/触上限）立即 `safety_hold` 交还 firmware（写 `ownership=firmware`、phase Firmware、`heartbeat_ok=false`、不发 `no_turbo=0`/曲线/PL/手动/vendor 等控制写），持久化安全 hold 状态；后续仅温度安全且 errors clean 时允许重新接管（显式 reload）。
  - 说明：既有旧测试中“Managed 下缺失传感器继续 `sensor_loss_cool` 控制”的断言已按 F-001 收紧为 firmware safety hold，并保留缺失传感器不得进行不安全控制的回归意图；off_pending 覆盖改用合法温度 + observed vendor on 触发。
- `TurboGuard::step`：传入 skin/skin2/vr/die 任一为负值或非有限值时按 sensor invalid 处理（`allow=false`，清 latch），不得因负 Die 允许 Turbo；阈值/滞回/电池/手动规则不变；daemon 传入的 `sensor_ok` 与各温度使用同一谓词，负 Die 场景 `desired_no_turbo` 收敛为 1（禁止 Turbo）。

## 测试清单（离线、确定性、不碰系统路径）

- `tests/m3/test_panasonic_ec_m3.c`（host selftest，`test_die_temp_validity`）：`-274000/-50000/-1` 无效、`0/25000/200000` 有效、`200001` 无效；无效 die（`die_valid=0`）不触发 trip/不按负值处理；既有热保护/心跳/suspend/AML 测试继续通过。
- `tests/m3/check_static.py`：新增 F-001 范围常量/helper/`zone_temp` 使用断言（保留既有全部静态规则与 5 次 AML 调用检查）。
- `userspace/src/sysfs.rs`：更新原 `-50000` 断言为 `None`；新增 `thermal_die_negative_unavailable_zero_and_upper_bound_valid`（负数 cached/rescan、0/200000/200001 边界、混合负值不胜出）。
- `userspace/src/daemon.rs` 单元测试：`f001_temps_safe_rejects_negative_nan_and_non_finite`、`f001_auto_and_explicit_safe_reject_negative_and_non_finite`、`f001_sensor_loss_predicate_matches_physical_validity`。
- `userspace/tests/f001_negative_temp.rs`（新增 6 项）：
  - `f001_negative_die_at_start_holds_firmware_not_managed`（`-50000`/`-1`/`-274000`：不写 managed/heartbeat=1/no_turbo=0，phase Firmware，unsafe reload 保持 hold，安全后 reload 才接管）
  - `f001_degraded_die_source_holds_firmware_not_managed`
  - `f001_managed_tick_negative_die_hands_back_firmware`（写 ownership=firmware、phase Firmware、heartbeat_ok=false、无控制写、持久化 hold、恢复需安全+reload）
  - `f001_managed_tick_negative_skin_or_vr_hands_back_firmware`
  - `f001_turbo_guard_rejects_negative_and_non_finite_temps`（含清 latch 与 `desired_no_turbo=1`）
  - `f001_sysfs_negative_die_maps_to_none_and_daemon_safety_hold`
- 既有受 F-001 语义收紧影响的测试已同步更新：`io_cli_daemon.rs`、`p2_daemon.rs`、`p2_pl.rs`、`p6_control_mode_phase.rs`、`p6_resume_eperm_generic.rs`、`p6_resume_takeover_race.rs`、`p6_sensor_loss_combo.rs`、`p6_sensor_loss_control_mode.rs`、`p6_sensor_vendor_audit.rs`、`p6_vendor_handoff_audit.rs`、`p6_vendor_off_pending.rs`（安全阈值、门禁与错误语义未放宽）。

## 证据与验证

- 离线门禁：`cargo fmt --check`、`cargo test --offline --locked`（0 failed；总数与新增测试名见证据 `f001-cargo-test.txt`）、`cargo clippy --offline --locked --all-targets -- -D warnings`、`cargo build --offline --locked --release`、`scripts/m3-offline-check.sh`（末行 `M3 OFFLINE CHECK: OK`）、`scripts/m4-offline-check.sh`（末行 `M4 OFFLINE CHECK: OK`）、`git diff --check`。
- 哈希账本：`packaging/dkms/source.sha256` 仅更新 `panasonic-ec.c`/`panasonic-ec-core.h` 两行；`scripts/m4-offline-check.sh` 仅更新 `EXPECTED_C_SHA`/`EXPECTED_H_SHA`/`EXPECTED_INPLACE_KO_SHA`，新实际哈希记录于 `ec/evidence/security-2027-01-02/f001-notes.txt` 与 `f001-gates.txt`。
- 证据：`ec/evidence/security-2027-01-02/f001-{precheck,gates,cargo-test,git-check,notes}.txt`（git ignored，不提交）。

## 未验证项与边界

- 未真机验证：未加载/重载模块、未读取真实 thermal zone/hwmon、未写 EC/sysfs、未启停服务、未部署、未 push；无真实负 Die 传感器/故障注入实测。
- 尚无独立 L2 verifier 复核；不宣称真机通过、verifier PASS 或关闭任何历史 waivers。
- 并发工作区说明：本轮期间仓库出现 F-003 变更（当前 HEAD `dcfcc132bc599135adb978f72629ae51c222ff6f` 及未提交 `scripts/wak-observe.sh` 等）；本 commit 仅包含 F-001 文件，不修改/回退/提交任何 F-003 文件。
