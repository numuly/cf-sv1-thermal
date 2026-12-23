# 旧行为保留 / 适配 / 丢弃决策（M0 收口）

> 依据：`design.md §1（目标/非目标）`、`§3（目标架构）`、`§7（已定决策）`；旧来源 `/root/sv1/sv`（只读 commit `4b517f6f6940b42837d98bcc883149b852dac50e`）。
> 结论四类：**保留**（能力/不变量原样保留，可换实现）、**适配**（保留意图但按新架构边界重做）、**丢弃**（design 明确非目标/旧架构包袱；旧 trace/单测向量仅作历史留档）、`pending`（枚举保留；当前 13 trace + 26 unit **无 pending**，M1-1 后无未决行为组）。
> 本决策表已收口：连续 PI 风扇环、skin trust voting、vendor 0xFF/perf staging 均按 `design.md §1/§3.1/§3.2/§7` **丢弃**；`corpus.json` 保留其 expected 作为历史参考，不要求新实现复刻。
> `docs/contract.md §8` 的旧标定阈值是旧实现值；其中自动档/电池/缺遥测等基线值已明确保留（见 §B），§C 现为已落盘决定与 M1/M2 验证清单（非阻塞）。

> **2026-12-23 决策覆盖（superseded 指注）**：用户 2026-12-23 最新决策（`docs/decisions/2026-12-23-sv-next-refactor.md`、`docs/refactor-plan.md`、`tasks/TASKS.md` P0 契约）覆盖本文件关于连续 PI 风扇/idle gate、skin trust voting、vendor 0xFF/staging 以及 EPP/platform_profile 管理的旧“丢弃”结论：上述行为除 `sv-tray` 外全部保留为功能；**其中 EPP 恢复保留（daemon 经 udev 权限直接写）；`platform_profile`/PPD 仍只读、不写 `platform_profile`、不竞争 PPD 所有权（并非 EPP/platform_profile 管理均恢复保留）**；`sv-tray` 不保留。旧表与旧 trace/corpus 作为 M0 历史参考保留不改写，不直接作为新 ABI 验收；新模块 ABI（PL 双值、受控 `panasonic_vendor_perf`）为 planned/未实现，`docs/abi.md` 已验证事实不变。

## A. 13 个旧 trace 的决策

| Trace（`crates/sv-sim/traces/`） | 结论 | 依据（design + 旧来源） | 去向 |
|---|---|---|---|
| `auto-battery.json` | 适配 | design §3.2 电池强制省电；旧 trace：电池上 effective tier=power-saver、PL 10/10 W；基线值见 §B | `corpus.json` `trace-auto-battery` |
| `auto-load.json` | 适配 | design §3.2 自动档滞回；旧 trace：全核忙 10 s 升 performance（17/20），空闲 60 s 降 balanced（17/17）；基线值见 §B | `corpus.json` `trace-auto-load` |
| `auto-manual.json` | 保留 | design §3.2 手动覆盖优先；旧 trace：manual balanced 覆盖自动升档，PL 17/17 保持 | `corpus.json` `trace-auto-manual` |
| `auto-telemetry-none.json` | 适配 | design §3.2 失败回退 + §4 安全；**保留**缺失遥测 fail-safe（keep/hold），**丢弃**旧 skin trust voting 机制；旧 trace 仅作缺失遥测行为参考 | `corpus.json` `trace-auto-telemetry-none` |
| `battery-clamp.json` | 适配 | design §3.2 电池省电；**保留**电池 10 W 上限与 power-saver 折叠，**丢弃**旧连续风扇/PI 与 `_FSL` claim 机制；旧 trace 作电池上限行为参考 | `corpus.json` `trace-battery-clamp` |
| `claim-mismatch.json` | 适配 | design §3.1 外部写者感知/恢复；旧 trace：`CEFM/EPLE` 移动后重新钉 `CEFM=0`、reconcile，skin 42 触发 red line → cool | `corpus.json` `trace-claim-mismatch` |
| `corrupt-policy.json` | 适配 | design §4 非法/异常默认回安全；旧 trace：损坏配置 fail-safe（intent→balanced、mode→system、释放风扇/PL、manual marker 告警） | `corpus.json` `trace-corrupt-policy` |
| `external-release.json` | 适配 | design §3.1 外部写者恢复意图**保留**；旧 `_FSL` claim/连续风扇机制**丢弃**；旧 trace 仅作外部释放恢复意图参考 | `corpus.json` `trace-external-release` |
| `firmware-eple.json` | 适配 | design §3.1 归属状态机/固件策略检测；旧 trace：观察到 `(CEFM,EPLE)` 变动后重新钉 CEFM=0 并重断言曲线 | `corpus.json` `trace-firmware-eple` |
| `load-step.json` | 丢弃 | 旧闭环连续风扇/PI 控制律（Kp/Ki/bleed/idle gate）是实现包袱；design §1 只要求 cool/quiet、1–100% override、[3,20] W 自定义 PL、自动档/电池/交还/手动优先，不要求复刻旧 PI 环 | `corpus.json` `trace-load-step`（`discard`，期望仅历史留档） |
| `sensor-loss.json` | 适配 | design §4 传感器/遥测异常 fail-safe；旧 trace：无温度传感器 → cool + release，恢复后 resume 重断言 | `corpus.json` `trace-sensor-loss` |
| `system-handback.json` | 适配 | design §1 交还固件模式、§3.1 默认 `FIRMWARE`/显式接管；旧 trace：mode=system 释放风扇/PL；切回 sv 恢复闭环 | `corpus.json` `trace-system-handback` |
| `vendor-refusal.json` | 丢弃 | design 未要求 vendor 0xFF 性能路径；`design.md §1/§3.1` 自定义 PL 硬边界为 [3,20] W，0xFF 为固件无限策略，与该边界冲突；staging 属旧实现包袱 | `corpus.json` `trace-vendor-refusal`（`discard`，期望仅历史留档） |

## B. 行为组 / 疑似历史包袱决策

| 行为组 | 结论 | 依据（design + 旧来源） | 去向 |
|---|---|---|---|
| 2-curve skin gate/hysteresis（cool/quiet + skin 42/hyst 3） | 适配 | design §1 目标保留 cool/quiet 档 + §3.2 移植行为语料；旧来源 `model.rs`、`governor.rs` tests、`traces`；旧 42/43/39 阈值见 contract §8 | 语料 `unit-governor-skin-red-line` 等；新 ABI 在 M1 冻结 |
| manual `_FSL` override（0=释放，1–100%） | 适配 | design §1 目标 + §3.1 hwmon `pwm1` 映射 `TFN1._FSL`；旧 `sv-spec.md §4/§10`、`platform.rs` `fan_speed_actions`；`design.md §3.1` 规定命名操作/不暴露裸写 | 语料 `unit-model-curve-bytes`、`unit-engine-handback` 等；新 ABI 在 M1 冻结 |
| custom PL bounded fallback（[3,20]、步进/下限/回退） | 适配 | design §1 自定义 PL 能力 + §3.1 内核钳位/校验 + §4 非法写拒绝；旧 `model.rs`、`governor.rs pl_envelope_step`/`pl_skin_backstop`、`pl.rs`；旧 10/17/20、-3/-1/+1、floor 3、battery 10 见 contract §8 | 语料 `unit-governor-pl-envelope-step`、`unit-governor-battery-and-tier` |
| firmware handback（交还固件/`mode=system`/`release_to_firmware`） | 适配 | design §1 目标、§3.1 默认 `FIRMWARE`/显式接管、§4 安全模型；旧 `platform.rs release_to_firmware_actions`（用 `SEPL(1)` 非 0）、`engine.rs` handback tests、trace `system-handback`/`corrupt-policy` | 语料 `unit-engine-handback`、`trace-system-handback`；内核命名操作 |
| auto tier | 保留 | design §3.2 自动档滞回；M0 提取基线：入口 all cores busy 10 s、出口 60 s、min_up 5 s、min_down 60 s、busy core >50%（`busy_cores == ncpu`）、mode=system/sensor_loss hold（`policy_state.rs:11-29`；旧 tests） | 语料 `unit-policy-state-auto`、3 个 auto trace；基线值见 §B.1 |
| battery forced power-saver / 10 W cap | 保留 | design §3.2 电池强制省电；M0 提取基线：电池强制 power-saver、`BATTERY_PL_CAP_W=10`、AC unknown=fail-safe battery（`governor.rs effective_tier`/`battery_failsafe`；旧 tests/traces） | 语料 `unit-governor-battery-and-tier`、`unit-policy-state-auto`、trace `auto-battery`；基线值见 §B.1 |
| manual override priority（manual fan/tier） | 保留 | design §3.2 手动覆盖优先；旧 `engine.rs` tests、`policy.rs` manual marker 6 cases、trace `auto-manual`/`external-release` | 语料 `unit-policy-classifiers`、`trace-auto-manual`；旧 vendor 0xFF 手动交互部分随 vendor 丢弃 |
| invalid config fail-safe（missing/invalid 三态） | 适配 | design §4 非法/异常回安全；旧 `policy.rs` classifiers + `sv.conf.example` retired 告警、trace `corrupt-policy` | 语料 `unit-policy-classifiers`、`unit-config`、`trace-corrupt-policy`；新配置为 TOML |
| missing sensor/telemetry fail-safe | 保留 | design §3.1/§4 临界保护/失败回固件、§3.2 失败回退；M0 提取基线：缺失 skin/遥测时保持当前安全姿态、缺失遥测不升级/不释放已有安全状态；传感器丢失→cool+release（旧 probe/`sensor-loss` 保留）；不依赖已丢弃的旧 fan 7/10 W、30/5 s gate | 语料 `unit-governor-skin-red-line`、`trace-sensor-loss`/`trace-auto-telemetry-none`；旧 skin trust voting 与旧 fan gate 丢弃 |
| external writer drift re-pin | 适配 | design §3.1 外部事件感知并恢复、§3.2 不写 platform_profile；旧 `OWNERSHIP.md`、`curve.rs FirmwareState`、trace `claim-mismatch`/`firmware-eple`/`external-release` | 语料 `trace-claim-mismatch`/`trace-firmware-eple`/`trace-external-release`；保留恢复意图，丢弃旧 claim 机制 |
| continuous PI fan loop & release bleed（Kp=6/Ki=20/bleed=500/idle gate 7-10 W/30-5 s） | 丢弃 | design §1/§3.1/§3.2/§7 目标只要求 cool/quiet、1–100% override、[3,20] W、自动档/电池/交还/手动优先；旧 PI/bleed/idle-gate 控制律是实现包袱；旧 `fan.rs`/`governor.rs fan_duty`/`sv.conf.example`、trace `load-step`/`battery-clamp` | 历史向量留档（`unit-fan-gate`、`trace-load-step` = `discard`）；不进入新实现 |
| skin trust voting（margin/settle/debounce/freeze/domain 等） | 丢弃 | design 未要求旧投票器；旧 46 tests/复杂域投票是实现包袱；旧 `skin_trust.rs`、`sensor_runtime.rs`、`GATES.md §3`、trace `auto-telemetry-none` | 历史向量留档（`unit-skin-trust-votes`、`unit-sensor-runtime` = `discard`）；缺遥测 fail-safe 仍保留 |
| vendor 0xFF perf + staging（busy≥50%×2, duty≥90%×5 & VR≤48, timeout 90 s, retry block 300 s） | 丢弃 | design 未把 vendor 0xFF 列入目标；与自定义 PL 硬边界 [3,20] W 冲突；旧 `pl.rs`、`engine.rs`、`sv.conf.example`、trace `vendor-refusal` | 历史向量留档（`unit-pl-staging-gate`、`unit-pl-vendor-fallback`、`unit-vendor-decision`、`unit-vendor-truth-reset`、`unit-engine-vendor-order`、`trace-vendor-refusal` = `discard`） |
| turbo thermal guard（allow/deny 线、30 s 恢复） | 适配 | design §1 turbo 开关、§3.1 临界保护、§3.2 写 `intel_pstate/no_turbo`；旧 `turbo_guard.rs` 8 tests、`policy.rs` lever tests；旧线 78/85/40/43/48/52 见 contract §8 | 语料 `unit-turbo-guard`；旧 `unit-policy-lever`（EPP/platform_profile 杠杆矩阵）随 EPP 丢弃，仅历史留档；旧 allow/deny 线属非 B.1 旧阈值，采用前按 §C M1/M2 清单实测确认 |
| sentinel shell / grace / cooldown（90 °C×3、grace 90 < stale 150、cooldown 300） | 丢弃 | design §0/§2/§7：无 root shell 哨兵、无运行时 Bash；安全改由内核临界保护 + 看门狗（`design.md §3.1/§4`）；旧 `sentinel/sv-sentinel.sh`、`GATES.md §2` 仅作旧标定/风险参考 | 历史留档；旧 shell 不移植；新内核临界保护阈值已决定为 skin≥43/VR≥52/die≥90 连续 3 次（1 s 采样），见 contract §8.4 |
| custom JSON socket / root executor / acpi_call | 丢弃 | design §0/§2/§3.2/§7：无自定义 IPC、无 root 执行器、无 `acpi_call`；改为内核模块走内核 ACPI 解释器 + sysfs/hwmon + 配置/SIGHUP；旧 7-crate、`sv-ipc`、`sv-hw` JSON socket、`/proc/acpi/call` | 历史留档；不创建对应结构 |
| EPP / platform_profile management | 丢弃 | design §1 非目标（不替代 PPD/thermald，EPP 留给内核/PPD，不竞争写 platform_profile）、§3.2 只报告 PPD；旧 `sv-epp`/`policy.rs epp_for`/`platform_profile` | `unit-policy-lever` = `discard`（旧 EPP/turbo 杠杆矩阵仅历史留档；新架构 turbo 开关按 design §3.2 重新设计，不作为旧 EPP 矩阵验收） |
| boot bootstrap / reassert timers（45/180 s、300/1800 s、60 s backoff） | 适配 | design §3.2 心跳语义；旧 `governor.rs`、`engine.rs` boot tests、`sv.conf.example`；新内核心跳看门狗 15 s（5–30 可配）见 design §3.1，用户态定时策略在 M4 按此行为适配 | 语料 `unit-engine-bootstrap`、`unit-governor-params-heartbeat`、trace `auto-*`/`firmware-eple` |
| retired config keys（high/reset_band/quiet_hold/skin_band_c/ambient_* 等） | 丢弃 | design §3.2 唯一配置 `/etc/sv/config.toml`，无旧 INI 兼容负担；旧 `config.rs RETIRED_KEYS`、`sv.conf.example` 注释、`ini.rs` tests | 历史向量留档（`unit-ini` = `discard`）；新配置不沿用 |
| RPM/tach | 丢弃 | design §1 目标无 RPM、§3.1 明确无 `fan1_input`、§7 不伪造 RPM；旧 `sv-spec.md §4/§9` 无 RPM（负结论） | 历史留档；语料无 RPM 期望 |
| S4 / hibernate | 丢弃（非待办） | design §1 明确不实现 S4；旧 `sv-spec.md §5/§9` 本机不可用（swap 512 MiB、无 resume、唯一睡眠态 s2idle） | 历史留档；不列为待办 |
| 旧 7-crate / 6.3 万行代码结构 | 丢弃 | design §2 反例（不复用）；§5 新仓库结构（单 crate + 内核模块 + systemd） | 历史留档；不移植 |

### B.1 M0 提取的基线保持值（已收口，不是新发明）

以下取值从旧契约/旧测试/旧 trace/旧 config 提取，按设计目标作为新策略基线保留，无需再争论文档层面“是否保留”：

- 自动档：入口 all cores busy 10 s、出口 60 s、min_up 5 s、min_down 60 s、busy_core 阈值 >50%、全核 busy 才升级、`mode=system`/sensor_loss hold。
- 电池/AC：电池强制 power-saver、`BATTERY_PL_CAP_W=10`（10 W cap）、AC unknown=fail-safe battery。
- 手动优先：manual fan/tier 覆盖自动档与自动策略。
- 缺遥测：缺 skin 读数 → cool fail-safe；缺失遥测不升级/不释放已有安全状态、保持当前安全姿态；传感器丢失 → cool + release（旧 probe/`sensor-loss` 保留）；不保留旧 fan 7/10 W、30/5 s gate。

其余旧标定阈值仍记录于 `docs/contract.md §8` 作为旧实现值；采用前按 §C 的 M1/M2 验证清单结合对应里程碑实测确认。

## C. 已落盘决定与 M1/M2 验证清单（非阻塞）

### C.1 已落盘的用户决定（具约束力，不再逐项询问）

1. **临界保护（M3 实现，M1 只读不实现主动保护）**：`skin ≥ 43 °C`、`VR ≥ 52 °C`、`die ≥ 90 °C`，连续 3 次（1 s 采样）触发；die 源缺失时降级只用 EC 传感器（skin+VR）并报告；任何模块参数不得放宽安全上限。写入 `docs/contract.md §8.4/§9.1`。
2. **EPLT 沿用 10**：自定义 PL 写入高字节固定 `0x0A`；旧语义说明保留；列入 M2 验证清单（受控观测不改变取值）。
3. **PL `0x00` 永久拒绝**：不得写入，不得在 M0/M1 做硬件测试；验证方式仅代码校验/单测拒绝路径（M2 起），不列硬件实测待办。
4. **EC88 轮询冲突**：已按只读 DSDT 原始 AML 核对收口——`sv-spec.md §1` “直到 0 或 0xFF”正确，`FINDINGS.md §1` “直到非 0 且非 0xFF”不准确；EC88 偏移 `0x4f993`、EC87 偏移 `0x4f9bb`，循环条件 `Local1 != 0 && ER04 != 0 && ER04 != 0xFF`，超时计数 `0x0FA0`；证据 `ec/evidence/m1/ec88-aml-check.txt`。
5. **DMI 白名单只按 `CFSV1*`，fail-closed**：旧 `SUPPORTED_PREFIX="CFSV1"` 行为与 M1 模块绑定规则；跨 SKU/BIOS 兼容性保留为 M2+ 验证清单（不是放行依据，白名单不放宽）。
6. **§B.1 基线**：auto 10/60/5/60、全核 >50%、电池强制 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持不再讨论；保持为 M0 提取基线。

### C.2 M1/M2 验证清单（非阻塞；后续轮次按授权执行）

**M1（离线/待授权真机）**
- 内核头文件/编译（`/lib/modules/7.0.0-48-generic/build` 本轮只读确认存在；后续只读模块编译）。
- 静态无写路径审计（审阅/静态检查无任何 EC/AML 写路径）。
- ABI / udev 冻结（`docs/abi.md` + udev 规则）。
- 真机加载/卸载（后续轮/授权后加载只读模块并 `rmmod` 干净）。
- hwmon/vendor 只读属性（各有效温度/AML 状态只读暴露）。
- 与现有只读工具温度对照。
- 零 EC 写入审计。
- DMI fail-closed 行为验证（非 `CFSV1*`/空/缺失拒绝绑定，白名单不放宽）。

**M2（受控写入/验证；真机前按契约停旧栈与回滚）**
- `EPLT` 语义受控观测（值固定 10，自定义 PL 高字节保持 `0x0A`；只观察不改值）。
- `0x79` 不可读回只能顺序审查 + 受控负载外部效果，不得声称读回。
- 曲线 `0x02` S0i3 / `0x0D+` 全扫（专门热基准会话，无 RPM）。
- 冷启动 `[0,~3s]` 窗口（受控 cold boot/boottime 精确采样）。
- 电池 80% 充电阈值（Windows 侧佐证或受控充电实验）。
- `TFN2` 映射。
- 跨 SKU/BIOS 兼容性（多台/多 BIOS DMI 与 AML 表值对比；非放行依据，白名单不放宽）。
- 自动档/电池基线真机复核（auto 10/60/5/60、全核 >50%、电池 power-saver+10 W cap、AC unknown=battery、手动优先、缺遥测保持）。
- 其余旧阈值（`docs/contract.md §8.1–§8.3` 非 B.1 值：温度线、PL 包络/门控/其余时间阈值等）在采用前结合对应里程碑实测确认。
- PL `0x00` 仅拒绝路径验证（代码校验/单测拒绝，不硬件测试）。
- 旧文档 `S0i1/S0i3` 分支受控电源态核对。

> 以上均为后续里程碑/授权后的验证项，不是 M1 阻塞的人类决定项；M1-1 本轮仅落盘决定、完成 EC88 离线核对与文档/证据更新，未做内核实现/硬件写入。
