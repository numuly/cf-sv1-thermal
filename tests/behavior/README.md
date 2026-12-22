# CF-SV1 行为验收语料（M0）

本目录保存 M0 从旧实现 `/root/sv1/sv`（只读，commit `4b517f6f6940b42837d98bcc883149b852dac50e`）抽取的**行为期望**，供后续 M1/M4 的新内核与 Rust 守护进程做验收对照。

## 边界

- **不照搬旧代码结构**：旧项目 7 crate / 6.3 万行结构、`sv-ini`/JSON-over-socket/root 执行器都不移植；旧 `sv-core` 仅作为纯状态机行为证据来源（`design.md §2`）。
- 旧 `sv-sim/traces/*.json` 只作为**行为期望来源**，不是新项目的架构契约；新实现必须按 `design.md` 的内核/用户态边界重新实现。
- 本目录的 `decision` 值为：

| 值 | 含义 |
|---|---|
| `retain` | 用户目标能力/安全不变量原样保留（可换实现） |
| `adapt` | 保留行为意图，但按 design.md 的新边界/接口适配（阈值采用前见 M1/M2 验证清单，非阻塞） |
| `discard` | design.md 明确非目标或旧架构包袱，不移植；`corpus.json` 保留 expected 作为历史留档，不要求新实现复刻 |
| `pending` | 旧行为存在但证据/design 不足以定去留；当前 M0 收口后**无 pending case**（枚举保留供未来使用）；若未来出现，`pending` 不进入必须通过的验收 |

当前计数（39 cases）：trace 13 = `retain` 1 / `adapt` 10 / `discard` 2 / `pending` 0；unit 26 = `retain` 1 / `adapt` 15 / `discard` 10 / `pending` 0（合计 retain 2 / adapt 25 / discard 12 / pending 0）。
已按 `design.md §1/§3.1/§3.2/§7` 丢弃的旧包袱：连续 PI 风扇环、skin trust voting、vendor 0xFF/perf staging（以及旧 policy lever/EPP 矩阵、旧 shell 哨兵/JSON socket/root 执行器/acpi_call/EPP/platform_profile 管理/retired keys/RPM/S4 等，见 `decisions.md`）。

## `corpus.json` schema（`schema_version: 1`）

顶层字段：
- `schema_version`: `1`
- `source_commit`: 旧仓库 commit `4b517f6f6940b42837d98bcc883149b852dac50e`
- `old_repo`: `/root/sv1/sv`
- `legacy_traces_dir`: `/root/sv1/sv/crates/sv-sim/traces`
- `decision_values`: `["retain","adapt","discard","pending"]`
- `cases`: 用例数组

每个 case 的公共字段：
- `id`: 唯一标识（trace 为 `trace-<文件名去掉 .json>`，单元为 `unit-<模块>-<主题>`）
- `kind`: `"trace"` 或 `"unit"`
- `decision`: 上述枚举
- `behavior`: 一句话行为期望
- `source`: 旧文件 + test 名 / trace 名，附旧仓库 commit
- `expected`: 可机读期望值（不是 prose / TODO）

`kind:"trace"` 额外字段：
- `trace`: 旧 trace 文件名（在 `legacy_traces_dir` 下只读）
- `expected`:
  - `applies`: 曲线应用序列（`"quiet"`/`"cool"`）
  - `clear_curves`: 清曲线序列（字符串或 `null`，按旧 trace 原样）
  - `fan_source`: `"ec"` / `"released"` / `"continuous"` 等
  - `fan_calls`: 风扇 duty/调用序列（原样数组）
  - `pl_writes`: PL 写入序列（原样数组）
  - `heartbeat_writes`: 心跳写入次数
  - `journal_contains`: 关键 journal 事件子串（原样取自 trace）

`kind:"unit"` 额外字段：
- `module`: 旧 `sv-core/src` 模块名
- `input`: 具体输入（数组/对象）
- `expected`: 具体输出（数组/对象）

## 后续如何消费

- **M1（只读内核模块）**：用 `kind:"unit"` 中与只读/常量相关的 `adapt/retain` 项（`model` 边界、`platform` DMI 白名单等）核对内核只读路径的常量与值域；`decision:"discard"` 项仅作历史参考，不要求复刻（例如旧 PI 风扇、skin trust、vendor 0xFF、policy lever/EPP、旧 INI）。
- **M4（Rust 守护进程）**：把 `corpus.json` 的 `kind:"unit"` 作为纯状态机单测向量，把 `kind:"trace"` 的 `expected` 作为旧行为回归对照（重建确定性输入或直接比对 reducer 输出）；`decision:"discard"` 的条目只做决策留档，不要求新实现复刻（例如旧 INI、连续 PI 风扇、skin trust、vendor 0xFF、policy lever/EPP、JSON socket、shell 哨兵）。
- **`pending` 处理**：当前无 `pending` case；如未来新增，门禁必须标记 `NOT EXERCISED/PENDING`，不得用“通过旧语料”冒充新架构已实现。已落盘决定（临界保护阈值 skin≥43/VR≥52/die≥90 连续 3 次 1 s 采样、EPLT 固定 10/`0x0A`、PL `0x00` 永久拒绝、EC88 离线核对、DMI `CFSV1*` fail-closed）与 M1/M2 验证清单（含 `0x79` 不可读回/曲线/冷启动等）见 `docs/contract.md §9` 与 `decisions.md §C`。
- 旧 trace 文件只读；不要在测试中修改 `/root/sv1/**`，如需注入旧 trace 输入，复制到测试临时目录或只读加载。
- 所有旧阈值来自旧实现/旧测试/旧配置（证据等级见 `docs/contract.md §8`），不是新内核临界温度结论；新临界保护阈值已由用户决定（`docs/contract.md §8.4`）；其余旧阈值采用前按 M1/M2 验证清单实测确认。

## 相关文件

- `decisions.md`：逐条决策表（13 traces + 行为组，收口无 pending）。
- `coverage.md`：旧 `sv-core` 模块覆盖与 trace→case 映射。
- `corpus.json`：机器可读语料。
- `docs/contract.md`：硬件契约与证据等级。
