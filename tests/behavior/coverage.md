# 旧 `sv-core` 模块覆盖与 trace 映射（M0）

> 旧仓库 `/root/sv1/sv` commit `4b517f6f6940b42837d98bcc883149b852dac50e`，目录 `crates/sv-core/src/`。
> 统计：20 个 `.rs` 模块，共 288 个 `#[test]`（源码静态计数）；M0 抽取 `tests/behavior/corpus.json` 共 39 个 case（13 trace + 26 unit；decision 计数：retain 2 / adapt 25 / discard 12 / pending 0）。
> decision 收口：连续 PI fan、skin trust voting、vendor 0xFF/perf staging 等已按 `design.md §1/§3.1/§3.2/§7` 标 `discard`（仅历史向量留档，不要求复刻）。
> 抽取是**代表性行为向量**，不是逐条移植全部 288 个旧测试；旧代码结构不照搬（`design.md §2`）。

## 1. 模块覆盖表

| 旧模块 | `#[test]` 数 | 提取到的 case | 无 case / 丢弃理由 |
|---|---:|---|---|
| `config.rs` | 7 | `unit-config` | 旧 INI 字段/默认值较完整；新配置为 TOML，旧值作为旧行为留档 |
| `curve.rs` | 0 | （无独立 unit case；行为由 trace `claim-mismatch`、`firmware-eple`、`external-release`、`battery-clamp` 等覆盖） | 旧文件本身无 `#[test]`；其固件策略观察/重钉行为由 trace 与 `unit-engine-*` 覆盖 |
| `engine.rs` | 104 | `unit-engine-handback`（adapt）、`unit-engine-vendor-order`（`discard`，旧 vendor 0xFF 顺序留档）、`unit-engine-bootstrap`（adapt）+ 13 trace | 大量旧循环编排/温控参数细节不逐条复制；保留代表性/关键顺序与 handback 安全不变量 |
| `error.rs` | 0 | （无独立 case；`DaemonError` 导出由 `unit-engine-handback` 的同源 test 引用） | 旧错误类型结构属实现细节；新 Rust 单 crate 重新定义 |
| `fan.rs` | 13 | `unit-fan-gate`（`discard`，旧连续风扇 idle/load 门控历史留档）+ trace `battery-clamp`/`load-step`/`external-release` | 连续 PI fan/release bleed 按 design 丢弃；手动 `_FSL` 覆盖能力由 adapt 项/新 ABI 另行实现 |
| `governor.rs` | 28 | `unit-governor-skin-red-line`、`unit-governor-skin-backstop`、`unit-governor-pl-envelope-step`、`unit-governor-battery-and-tier`、`unit-governor-params-heartbeat` | 旧阈值作为旧策略值留档；新临界保护阈值已决定（skin≥43/VR≥52/die≥90 连续3次，contract §8.4）；非 B.1 旧阈值按 M1/M2 清单实测确认 |
| `ini.rs` | 5 | `unit-ini`（`discard`） | 新配置 TOML（design §3.2），旧 INI 解析器不移植；保留输入/期望作历史参考 |
| `lib.rs` | 0 | （无独立 case；`RETRY_BACKOFF_S=60` 等导出由 `unit-engine-*`/`unit-governor-params-heartbeat` 记录） | 仅重导出/常量；无独立行为 |
| `model.rs` | 12 | `unit-model-power-limits-envelope`、`unit-model-curve-bytes` | 旧类型结构不照搬；值域/曲线字节保留为契约向量 |
| `observe.rs` | 6 | `unit-observe` | 新架构无执行器 JSON status 协议；保留 claim 语义/配置覆盖检查作行为参考 |
| `platform.rs`（`sv-core`）+ `sv-hw/src/platform.rs` | 2 + detect_tests | `unit-platform-dmi`（来源 `crates/sv-hw/src/platform.rs detect_tests` + `sv-core/src/platform.rs` allowlist tests） | DMI 白名单只按 `CFSV1*` fail-closed 已决定；跨 SKU/BIOS 兼容性 M2+ 验证（不放宽，见 contract §9） |
| `pl.rs` | 4 | `unit-pl-staging-gate`、`unit-pl-vendor-fallback`（均 `discard`，旧 vendor 0xFF/staging 历史留档） | vendor 0xFF 路径按 design 丢弃；PL 包络核心在 governor adapt case |
| `policy.rs` | 23 | `unit-policy-classifiers`（`adapt`）、`unit-policy-lever`（`discard`，旧 EPP/platform_profile/turbo 杠杆矩阵历史留档） | EPP/platform_profile 管理为丢弃项；分类器行为保留作 fail-safe 参考；新架构 turbo 开关按 design §3.2 另行设计 |
| `policy_state.rs` | 13 | `unit-policy-state-auto` | 自动档阈值/保持条件已覆盖 |
| `port.rs` | 0 | （无 case） | 旧端口 trait（socket/trait 抽象）属架构包袱，丢弃；无 `#[test]` |
| `publish_state.rs` | 6 | `unit-publish-state` | 状态发布去重/刷新/失败重试；新架构用 `/run/sv/state.json`，机制按 design §3.2 重做 |
| `sensor_runtime.rs` | 6 | `unit-sensor-runtime`（`discard`，旧 skin-trust/load-edge 机制历史留档） | 随 skin trust voting 丢弃；缺遥测 fail-safe 由 adapt/retain case 覆盖 |
| `skin_trust.rs` | 46 | `unit-skin-trust-votes`（`discard`，旧 skin trust voting 历史留档） | 复杂 voting 器按 design 丢弃；缺遥测 fail-safe 保留 |
| `turbo_guard.rs` | 8 | `unit-turbo-guard`（`adapt`） | 保留安全能力（写 `intel_pstate/no_turbo`）；旧 allow/deny 线属非 B.1 旧阈值，采用前按 M1/M2 清单实测确认 |
| `vendor.rs` | 5 | `unit-vendor-decision`、`unit-vendor-truth-reset`（均 `discard`，旧 vendor 0xFF 机制历史留档） | vendor 0xFF 与 [3,20] W 边界冲突按 design 丢弃；外部写者恢复意图由 trace adapt 表达 |

### 未提取的旧文件/结构

- 旧仓库的 7 个 crate 布局（`sv-core`/`sv-hw`/`sv-sim`/`sv-ipc` 等）、JSON-over-socket 协议、root 执行器、`sentinel/sv-sentinel.sh`、`scripts/*.sh`/Python 工具：按 `design.md §2/§7` 丢弃，不作为新架构规范；只保留其中标定/风险知识到 `docs/contract.md §8/§9`。
- 旧 `sv-core` 288 个测试未逐条移植：覆盖优先级为「硬边界/安全 fail-safe/关键顺序/缺省阈值」，其余实现细节在 M1/M4 以新架构单测补齐。

## 2. 13 个旧 trace 映射

| Trace 文件（`crates/sv-sim/traces/`） | `corpus.json` case id | 结论 |
|---|---|---|
| `auto-battery.json` | `trace-auto-battery` | adapt |
| `auto-load.json` | `trace-auto-load` | adapt |
| `auto-manual.json` | `trace-auto-manual` | retain |
| `auto-telemetry-none.json` | `trace-auto-telemetry-none` | adapt（缺遥测 fail-safe 保留；skin trust 丢弃） |
| `battery-clamp.json` | `trace-battery-clamp` | adapt（电池 10 W 保留；旧连续风扇部分丢弃） |
| `claim-mismatch.json` | `trace-claim-mismatch` | adapt |
| `corrupt-policy.json` | `trace-corrupt-policy` | adapt |
| `external-release.json` | `trace-external-release` | adapt（外部写者恢复意图保留；旧 `_FSL` claim 机制丢弃） |
| `firmware-eple.json` | `trace-firmware-eple` | adapt |
| `load-step.json` | `trace-load-step` | discard（旧闭环 PI/连续风扇历史留档） |
| `sensor-loss.json` | `trace-sensor-loss` | adapt |
| `system-handback.json` | `trace-system-handback` | adapt |
| `vendor-refusal.json` | `trace-vendor-refusal` | discard（旧 vendor 0xFF/staging 历史留档） |

## 3. 关键单元测试 → case 索引（按需求清单）

| 需求点 | 旧测试来源 | case id |
|---|---|---|
| model: PowerLimits 3/20 边界、接受/拒绝、clamped、curve 0x05/0x00 | `model.rs` tests 见 case source | `unit-model-power-limits-envelope`, `unit-model-curve-bytes` |
| governor: skin 42/3、raw 43、die 92、missing skin | `governor.rs` skin tests | `unit-governor-skin-red-line` |
| pl: VR/die 52/50/47、92/88/85、-3/-1/+1、floor 3、battery 10、tier 10/17/20 | `governor.rs`/`pl.rs` tests | `unit-governor-pl-envelope-step`, `unit-governor-battery-and-tier`, `unit-pl-staging-gate`, `unit-pl-vendor-fallback` |
| fan: 7/10 W、30/5 s、boot grace | `fan.rs` tests | `unit-fan-gate`（discard，旧连续风扇门控历史留档） |
| policy_state: auto 10/60/5/60、battery/system/sensor unknown | `policy_state.rs` tests | `unit-policy-state-auto`（基线保留） |
| policy: corrupt/missing/auto/battery/turbo/manual marker | `policy.rs` tests | `unit-policy-classifiers`（adapt 分类器）；`unit-policy-lever`（discard，旧 EPP/platform_profile/turbo 杠杆矩阵历史留档） |
| turbo_guard: deny/allow/recover 30 s、battery/system/missing | `turbo_guard.rs` tests | `unit-turbo-guard` |
| vendor: decision table 顺序 | `vendor.rs` test | `unit-vendor-decision`, `unit-vendor-truth-reset`（discard，历史留档） |
| skin_trust: 受控票行为 | `skin_trust.rs` tests | `unit-skin-trust-votes`（discard，历史留档） |
| engine / observe / config / ini / publish_state / sensor_runtime 各至少一条 | 各模块 tests | `unit-engine-*`, `unit-observe`, `unit-config`, `unit-ini`, `unit-publish-state`, `unit-sensor-runtime` |
