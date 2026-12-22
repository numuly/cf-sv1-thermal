# 旧行为保留 / 适配 / 丢弃决策（M0）

> 依据：`design.md §1（目标/非目标）`、`§3（目标架构）`、`§7（已定决策）`；旧来源 `/root/sv1/sv`（只读 commit `4b517f6f6940b42837d98bcc883149b852dac50e`）。
> 结论四类：**保留**（能力/不变量原样保留，可换实现）、**适配**（保留意图但按新架构边界重做；旧阈值是否成为新常量另行待定）、**丢弃**（design 明确非目标/旧架构包袱）、**待决定**（旧证据不足以定去留，等人类决定）。
> `docs/contract.md §8` 的旧标定阈值仅是旧实现值，**是否成为新内核/新用户态常量属待决定**；M0 不选定新内核单一临界温度。

## A. 13 个旧 trace 的决策

| Trace（`crates/sv-sim/traces/`） | 结论 | 依据（design + 旧来源） | 去向 |
|---|---|---|---|
| `auto-battery.json` | 适配 | design §3.2 移植电池强制省电/失败回退；旧 trace：电池上 effective tier=power-saver、PL 10/10 W、自动档切档 | `corpus.json` `trace-auto-battery` |
| `auto-load.json` | 适配 | design §3.2 移植自动档滞回；旧 trace：8 核忙 10 s 升 performance（17/20），空闲 60 s 降 balanced（17/17） | `corpus.json` `trace-auto-load` |
| `auto-manual.json` | 保留 | design §3.2 手动覆盖优先；旧 trace：manual balanced 覆盖自动升档，PL 17/17 保持 | `corpus.json` `trace-auto-manual` |
| `auto-telemetry-none.json` | 适配 | design §3.2 失败回退 + §3.1 安全；旧 trace：skin trust 丢失时曲线 quiet→cool fail-safe | `corpus.json` `trace-auto-telemetry-none` |
| `battery-clamp.json` | 适配 | design §3.2 电池省电；旧 trace：manual performance 在电池上仍 power-saver + PL 10 W；连续风扇 idle 释放 `_FSL`、load 重取 | `corpus.json` `trace-battery-clamp` |
| `claim-mismatch.json` | 适配 | design §3.1 外部写者感知/恢复；旧 trace：`CEFM/EPLE` 移动后重新钉 `CEFM=0`、reconcile，skin 42 触发 red line → cool | `corpus.json` `trace-claim-mismatch` |
| `corrupt-policy.json` | 适配 | design §4 非法/异常默认回固件；旧 trace：损坏配置 fail-safe（intent→balanced、mode→system、释放风扇/PL、manual marker 告警） | `corpus.json` `trace-corrupt-policy` |
| `external-release.json` | 适配 | design §3.1 外部释放恢复；旧 trace：claim 从 override 变 auto:quiet 后重取 `_FSL` 并继续连续风扇 | `corpus.json` `trace-external-release` |
| `firmware-eple.json` | 适配 | design §3.1 归属状态机/固件策略检测；旧 trace：观察到 `(CEFM,EPLE)` 变动后重新钉 CEFM=0 并重断言曲线 | `corpus.json` `trace-firmware-eple` |
| `load-step.json` | 适配 | design §1/§3.2 连续风扇/门控作为旧行为语料；旧 trace：load kick 30%、PI 到 100%、180 s bootstrap 推迟/释放 | `corpus.json` `trace-load-step` |
| `sensor-loss.json` | 适配 | design §4 传感器/遥测异常 fail-safe；旧 trace：无温度传感器 → cool + release，恢复后 resume 重断言 | `corpus.json` `trace-sensor-loss` |
| `system-handback.json` | 适配 | design §1 交还固件模式、§3.1 状态机；旧 trace：mode=system 释放风扇/PL、EPP handback 请求；切回 sv 恢复闭环 | `corpus.json` `trace-system-handback` |
| `vendor-refusal.json` | 待决定 | design 没有要求 vendor 0xFF 性能路径；`design.md §1/§3.1` 的自定义 PL 硬边界是 [3,20] W，0xFF 属于固件无限策略，与安全边界存在张力；旧 trace 记录 staging/拒绝/90 s 超时/300 s 冷却 | `corpus.json` `trace-vendor-refusal`（`pending`，不默认进入 M1/M2 验收） |

## B. 行为组 / 疑似历史包袱决策

| 行为组 | 结论 | 依据（design + 旧来源） | 去向 |
|---|---|---|---|
| 2-curve fan gate/hysteresis（cool/quiet + skin 42/hyst 3 等） | 适配 | design §1 目标保留 cool/quiet 档 + §3.2 移植行为语料；旧来源 `model.rs`、`governor.rs` tests `the_skin_red_line...`/`the_skin_gate_hysteresis...`、`traces`；旧 42/43/39 阈值来源见 contract §8 | 语料 `unit-governor-skin-red-line` 等；阈值是否成为新常量待人类决定 |
| manual `_FSL` override（0=释放，1–100%） | 适配 | design §1 目标 + §3.1 hwmon `pwm1` 映射 `TFN1._FSL`；旧 `sv-spec.md §4/§10`、`platform.rs` `fan_speed_actions`；`design.md §3.1` 规定命名操作/不暴露裸写 | 语料 `unit-model-curve-bytes`、`unit-fan-gate`、trace `battery-clamp`/`external-release`；新 ABI 在 M1 冻结 |
| custom PL bounded fallback（[3,20]、步进/下限/回退） | 适配 | design §1 自定义 PL 能力 + §3.1 内核钳位/校验 + §4 非法写拒绝；旧 `model.rs`、`governor.rs pl_envelope_step`/`pl_skin_backstop`、`pl.rs`；旧 10/17/20、-3/-1/+1、floor 3、battery 10 等见 contract §8 | 语料 `unit-governor-pl-envelope-step`、`unit-governor-battery-and-tier`、`unit-pl-vendor-fallback` |
| firmware handback（交还固件/`mode=system`/`release_to_firmware`） | 适配 | design §1 目标、§3.1 默认 `FIRMWARE`/显式接管、§4 安全模型；旧 `platform.rs release_to_firmware_actions`（用 `SEPL(1)` 非 0）、`engine.rs` handback tests、trace `system-handback`/`corrupt-policy` | 语料 `unit-engine-handback`、`trace-system-handback`；内核命名操作 |
| auto tier（10 s 入口 / 60 s 出口 / 5/60 驻留） | 适配 | design §3.2 自动档滞回；旧 `policy_state.rs`（busy core >50%，10/60/5/60）、trace `auto-load`/`auto-battery`/`auto-manual` | 语料 `unit-policy-state-auto`、3 个 auto trace |
| battery forced power-saver / 10 W cap | 适配 | design §3.2 电池强制省电；旧 `governor.rs effective_tier`/`BATTERY_PL_CAP_W=10`、`policy_state.rs`、trace `auto-battery`/`battery-clamp`；10 W 为旧值待人类决定是否沿用 | 语料 `unit-governor-battery-and-tier`、`unit-policy-state-auto`、trace |
| manual override priority（manual fan/tier） | 保留 | design §3.2 手动覆盖优先；旧 `engine.rs` tests `a_manual_fan_leaves_vendor_perf_and_keeps_its_duty`/`a_manual_fan_never_stages...`、`policy.rs` 6 manual marker cases、trace `auto-manual`/`external-release` | 语料 `unit-policy-classifiers`、`unit-engine-vendor-order`、trace `auto-manual` |
| invalid config fail-safe（missing/invalid 三态） | 适配 | design §4 非法/异常回安全；旧 `policy.rs` classifiers + `sv.conf.example` retired 告警、trace `corrupt-policy` | 语料 `unit-policy-classifiers`、`unit-config`、`trace-corrupt-policy`；新配置为 TOML |
| missing sensor/telemetry fail-safe | 适配 | design §3.1/§4 临界保护/失败回固件；旧 `governor.rs skin_desired`（skin None→cool）、`skin_trust.rs`、trace `sensor-loss`/`auto-telemetry-none` | 语料 `unit-governor-skin-red-line`、`unit-skin-trust-votes`、`unit-sensor-runtime`、trace |
| external writer drift re-pin | 适配 | design §3.1 PPD/外部事件感知并恢复、§3.2 不写 platform_profile；旧 `OWNERSHIP.md`、`curve.rs FirmwareState`、`vendor.rs`、trace `claim-mismatch`/`firmware-eple`/`external-release` | 语料 `unit-vendor-truth-reset`、`trace-claim-mismatch`/`trace-firmware-eple`/`trace-external-release` |
| continuous PI fan loop & release bleed（Kp=6/Ki=20/bleed=500/idle gate 7-10 W/30-5 s） | 待决定 | design §1 保留 1–100% 覆盖、§3.2 移植行为语料，但未决定是否把旧 PI/bleed 控制律原样放进新用户态；旧 `fan.rs`/`governor.rs fan_duty`/`sv.conf.example`、trace `load-step`/`battery-clamp`/`external-release` | 语料 `unit-fan-gate`、`trace-load-step` 等；控制律取舍待人类决定 |
| skin trust voting（margin/settle/debounce/freeze/domain 等） | 待决定 | design 未逐条规定该投票器；旧 `skin_trust.rs`（46 tests）、`sensor_runtime.rs`、`GATES.md §3`、trace `auto-telemetry-none` | 语料 `unit-skin-trust-votes`、`unit-sensor-runtime`；是否保留/简化待人类决定 |
| vendor 0xFF perf + staging（busy≥50%×2, duty≥90%×5 & VR≤48, timeout 90 s, retry block 300 s） | 待决定 | design 未把 vendor 0xFF 路径列入目标，且自定义 PL 硬边界为 [3,20] W；旧 `pl.rs`、`engine.rs`、`sv.conf.example`、trace `vendor-refusal` | 语料 `unit-pl-staging-gate`、`unit-pl-vendor-fallback`、`unit-engine-vendor-order`、`trace-vendor-refusal`（`pending`） |
| turbo thermal guard（allow/deny 线、30 s 恢复） | 适配 | design §1 turbo 开关、§3.1 临界保护、§3.2 写 `intel_pstate/no_turbo`；旧 `turbo_guard.rs` 8 tests、`policy.rs` lever tests；旧线 78/85/40/43/48/52 见 contract §8 | 语料 `unit-turbo-guard`、`unit-policy-lever`；最终临界/保护线待人类决定 |
| sentinel shell / grace / cooldown（90 °C×3、grace 90 < stale 150、cooldown 300） | 丢弃 | design §0/§2/§7：无 root shell 哨兵、无运行时 Bash；安全改由内核临界保护 + 看门狗（`design.md §3.1/§4`）；旧 `sentinel/sv-sentinel.sh`、`GATES.md §2` 仅作旧标定/风险参考 | decisions 留档；旧 shell 不移植；90 °C×3 仅作为临界候选线（未选定） |
| custom JSON socket / root executor / acpi_call | 丢弃 | design §0/§2/§3.2/§7：无自定义 IPC、无 root 执行器、无 `acpi_call`；改为内核模块走内核 ACPI 解释器 + sysfs/hwmon + 配置/SIGHUP；旧 7-crate、`sv-ipc`、`sv-hw` JSON socket、`/proc/acpi/call` | decisions 留档；不创建对应结构 |
| EPP / platform_profile management | 丢弃 | design §1 非目标（不替代 PPD/thermald，EPP 留给内核/PPD，不竞争写 platform_profile）、§3.2 只报告 PPD；旧 `sv-epp`/`policy.rs epp_for`/`platform_profile` | 语料 `unit-policy-lever` 仅作旧行为留档；新栈不实现 EPP/平台档位写入 |
| boot bootstrap / reassert timers（45/180 s、300/1800 s、60 s backoff） | 适配 | design §3.2 心跳语义；旧 `governor.rs`、`engine.rs` boot tests、`sv.conf.example`；新内核心跳看门狗 15 s（5–30 可配）见 design §3.1，用户态定时策略待定 | 语料 `unit-engine-bootstrap`、`unit-governor-params-heartbeat`、trace `auto-*`/`firmware-eple` |
| retired config keys（high/reset_band/quiet_hold/skin_band_c/ambient_* 等） | 丢弃 | design §3.2 唯一配置 `/etc/sv/config.toml`，无旧 INI 兼容负担；旧 `config.rs RETIRED_KEYS`、`sv.conf.example` 注释、`ini.rs` tests | 语料 `unit-ini`（`discard`）、`unit-config` 仅留档；新配置不沿用 |
| RPM/tach | 丢弃 | design §1 目标无 RPM、§3.1 明确无 `fan1_input`、§7 不伪造 RPM；旧 `sv-spec.md §4/§9` 无 RPM（负结论） | decisions 留档；语料无 RPM 期望 |
| S4 / hibernate | 丢弃（非待办） | design §1 明确不实现 S4；旧 `sv-spec.md §5/§9` 本机不可用（swap 512 MiB、无 resume、唯一睡眠态 s2idle） | decisions 留档；不列为待办 |
| 旧 7-crate / 6.3 万行代码结构 | 丢弃 | design §2 反例（不复用）；§5 新仓库结构（单 crate + 内核模块 + systemd） | decisions 留档；不移植 |

## C. 仍待人类决定的事项（M0 出口）

1. **新内核临界温度保护的最终阈值与传感器来源**：EC50 有效表无 die（仅 memory/skin1/skin2/vr/charger1），旧 die 来自 `coretemp`/`TCPU`；候选线见 `docs/contract.md §8.2/§8.4`。不选单一值。
2. **连续 PI 风扇环 / release bleed**：是否原样进入新用户态（Kp=6/Ki=20/bleed=500/idle gate 7-10 W/30-5 s 等旧常量），或改为更简单的 hwmon 控制。
3. **skin trust voting**：是否保留完整 votes（range/die-envelope/VR-envelope/freeze/steady-state spread），或在内核临界保护 + 简单 fail-safe 下简化。
4. **vendor 0xFF perf + staging**：新架构是否完全不暴露固件无限策略（与 PL 硬边界 [3,20] 一致），或作为独立受控模式保留。
5. **旧标定阈值是否原样成为新常量**：auto 10/60/5/60、PL 包络 10/17/20、温度线 92/88/85、skin 43/42/3、VR 52/50/47/48/55、心跳/重试 60 s 等（`docs/contract.md §8` 全部列出）。
6. **M0 待实测项**：`EPLT` 语义、PL `0x00` 永不测试、`0x79` 不可读回验证只能靠外部效果、曲线 `0x02`/`0x0D+`、冷启动窗口、充电阈值、`TFN2`、跨 SKU/BIOS/DMI 白名单（见 `docs/contract.md §9`）。
7. **turbo thermal guard 最终 allow/deny 线**：保留安全能力已定，具体阈值并入第 1 项临界温度决策。
