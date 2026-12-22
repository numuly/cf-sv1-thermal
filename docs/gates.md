# sv-next 里程碑门禁与 M0 记录

> M0 状态：**已完成首轮 + M0-2 + M0-3 收尾的文档、语料、脚本与证据**（零 EC 写入；未加载模块、未触碰服务、未改旧仓库；未实现 M1+ 代码）。
> 本文件中的“命令/输出摘要”均来自本轮在 `/root/sv-next` 的实际执行；原始输出保存在 `/root/sv-next/ec/evidence/m0/`（git 忽略）。
> 后续里程碑（M1–M5）只列骨架，**全部未执行**，不得据此声称通过。

## 0. 基线与范围

- 本仓库 M0 基线 commit：`925d824b03a4e53b4150c769dee28f4b317451f1`（`chore: make sv-next a standalone opencode workspace`）
- 旧仓库基线 commit：`4b517f6f6940b42837d98bcc883149b852dac50e`（`/root/sv1/sv`，只读）
- M0 提交链（追加提交，不改写历史/不 amend）：
  - 首轮 `94d524f80bb6621751a5e36ee88eeaf139535364`
  - M0-2 修正 `cac5013abce5a7ed1cb61c93277ae671902e7700`
  - M0-3 收尾修正：最终 HEAD（见 `git log`/本轮返回）
- M0 允许路径：`docs/contract.md`、`docs/gates.md`、`tests/**`、`scripts/**`；证据写 `/root/sv-next/ec/evidence/m0/`（git 忽略）
- 禁止路径未触碰：`kernel/**`、`userspace/**`、`systemd/**`、`packaging/**`、`Cargo.*`、`design.md`、`/root/sv1/**`、`.gitignore`
- 预存未暂存改动（不属本轮，未还原/未修改/未纳入 commit）：` M .opencode/agents/sv-orchestrator.md`（已批准的模型配置修正 flash-fast → flash）。因此 `git status --porcelain` 只允许该预存路径保持 modified，其余未提交/未跟踪产物为零（证据在忽略目录除外）。

## 1. M0 验收项与结果（修正后）

| 验收项 | 命令 / 检查 | 实际结果 | 证据 |
|---|---|---|---|
| 契约可追溯 | `docs/contract.md` 129 个关键 token 检查 + 15 张含“证据等级”表逐行检查 | 缺失 0；含 7 传感器表、EC50 钳位、风扇、PL 固件表/实测、模式映射、DMI 路径、顺序约束、安全模型、旧阈值、未决项、来源索引；`EC88` 轮询文档冲突已标明“M0 不裁定” | `ec/evidence/m0/contract-check.txt` |
| 证据等级列机检 | 逐表检查 `证据等级` 列正则 `^(实测\|上游已验\|推断\|未验证)(（[^（）]*）)?$` | 15 张表、132 个证据单元，不符合 0；无并列等级/非等级说明；`allow_sepl` 笔误为 0；正文等级写法已收口 | `ec/evidence/m0/contract-check.txt` |
| 13 trace + 关键旧单测行为语料 | `python3` 校验 `tests/behavior/corpus.json` | `schema_version=1`；39 cases = 13 trace + 26 unit；所有 case 有 `decision/behavior/source/expected`；13 trace 齐全；unit 26；decision 计数：`retain 2 / adapt 25 / discard 12 / pending 0`（trace 13 = retain 1 / adapt 10 / discard 2；unit 26 = retain 1 / adapt 15 / discard 10）；`unit-platform-dmi` 来源已改为 `crates/sv-hw/src/platform.rs detect_tests` + `crates/sv-core/src/platform.rs` | `ec/evidence/m0/corpus-validation.txt` |
| 决策与覆盖 | `decisions.md` / `coverage.md` / `README.md` 检查 | 13/13 trace 覆盖；21/21 必需行为组覆盖；旧 `sv-core` 20/20 模块列出；13/13 trace → case 映射；所有 discard case 有 decisions/coverage 依据；连续 PI fan、skin trust voting、vendor 0xFF/staging、policy lever/EPP 等已标 discard；无 pending；已明确自动档/电池/AC unknown/手动优先/缺遥测基线保留（不依赖旧 fan gate）；`decisions.md` 行为组标题为“2-curve skin gate/hysteresis” | `ec/evidence/m0/decisions-coverage-check.txt` |
| 只读预检脚本 | `bash scripts/preflight-readonly.sh` | 退出 0；输出含只读声明、`product_name: CFSV1-2`、`kernel: 7.0.0-48-generic`、9 个接口 present/absent 行（`/sys/firmware/acpi/platform_profile` absent、`/sys/module/ec_sys` absent 等） | `ec/evidence/m0/preflight.txt` |
| 旧仓库未改 | `git -C /root/sv1/sv status --porcelain`；`git -C /root/sv1/sv rev-parse HEAD` | `status --porcelain` 为空；HEAD = `4b517f6f6940b42837d98bcc883149b852dac50e` | `ec/evidence/m0/old-repo-check.txt` |
| 预检脚本静态审查 | `bash -n` + grep 无模块加载/服务/写重定向/读 `/proc/acpi/call`/Python | `bash -n` exit 0；modprobe/insmod/rmmod/systemctl/sudo/python/tee/touch/mkdir/rm/mv/cp/chmod/sed -i 无匹配；`>` 无匹配；cat/head/tail/od/dd/less/more 命令无匹配；`/proc/acpi/call` 仅出现在注释与 `paths` 数组的 `[ -e ]` 存在性测试 | `ec/evidence/m0/preflight-script-scan.txt` |
| 空白/补丁检查 | `git -C /root/sv-next diff --check` | exit 0（无输出） | `ec/evidence/m0/git-diff-check.txt` |
| 允许路径 / 工作树 | 修正 commit 后 `git diff --name-only 925d824..HEAD`；`git status --porcelain` | 仅 7 个允许路径（`docs/contract.md`、`docs/gates.md`、`scripts/preflight-readonly.sh`、`tests/behavior/{README.md,decisions.md,corpus.json,coverage.md}`）；`design.md` 未改；无禁止路径；工作树仅有预存 `.opencode/agents/sv-orchestrator.md` modified | `ec/evidence/m0/allowed-paths-check.txt` |
| 零硬件写入 | 全程只读（`git`/文本编辑/`python3` 校验/bash 只读预检） | 未写 EC/ACPI、未加载模块、未调用 `acpi_call`/`ec_sys`、未 cat `/proc/acpi/call`、未启停服务、未安装依赖、未 push | 本文件 + 各证据 |

### 1.1 M0-2 / M0-3 修正摘要

1. `docs/contract.md`：`EC88` 轮询终止条件明确为两旧文档冲突（`sv-spec.md §1` “直到 0 或 0xFF” vs `FINDINGS.md §1` “直到非 0 且非 0xFF”），M0 不裁定，并在 §9 加冲突行与离线核对验证方法；补全 `platform.rs` 模式映射（`MODE_PERF/MODE_ECO/mode_for`）；补全 DMI 路径/`SUPPORTED_PREFIX` 白名单条目（仅 CFSV1-2 只读预检，跨 SKU/BIOS 未验证）；修正 `allow_sepl(1)` 为 `SEPL(1)`；全部表格将证据等级收口为四档之一（可带单一括号限定），并列双等级/非等级说明移入备注/来源列；§9 改为独立来源/证据等级列并更新未决项。
2. `tests/behavior/`：`continuous PI fan loop & release bleed`、`skin trust voting`、`vendor 0xFF perf + staging` 改为**丢弃**；`trace-vendor-refusal`、`trace-load-step` 及对应 `unit-pl-staging-gate`、`unit-pl-vendor-fallback`、`unit-vendor-decision`、`unit-vendor-truth-reset`、`unit-engine-vendor-order`、`unit-skin-trust-votes`、`unit-sensor-runtime`、`unit-fan-gate` 标 `discard`（`unit-ini` 原已 discard）；`trace-battery-clamp`/`trace-external-release`/`trace-auto-telemetry-none` 保持 `adapt` 并注明保留/丢弃边界；自动档 10/60/5/60、全核 >50%、电池强制 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持作为 M0 提取基线保留（`decisions.md §B.1`）；`decisions.md §C` 仅保留真正未决项；`corpus.json` `unit-platform-dmi` 来源路径修正；`README.md`/`coverage.md` 同步计数与理由。
3. 证据重跑并覆盖 `ec/evidence/m0/*.txt`（含修正后的契约/语料/决策检查输出）。
4. M0-3 收尾：`docs/contract.md §8` 开头与 `decisions.md §B.1` 对齐（已收口基线 vs 其余旧阈值/新临界温度待决定）；删除 `missing sensor/telemetry fail-safe` 与 §B.1 对已丢弃旧 fan gate 7/10 W、30/5 s 的依赖；行为组标题改为“2-curve skin gate/hysteresis（cool/quiet + skin 42/hyst 3）”；`unit-policy-lever`（旧 EPP/platform_profile 杠杆矩阵）改为 `discard` 并同步 corpus/coverage/README/计数；最终提交后重采 `preflight-script-scan.txt` 的 `git status`（仅预存 `.opencode` modified）。

### 1.2 预检实际输出摘要（`ec/evidence/m0/preflight.txt`）

```
READ-ONLY PREFLIGHT: no writes, no EC/ACPI calls, no module load, no service changes
product_name: CFSV1-2
kernel: 7.0.0-48-generic
present  /sys/class/hwmon
present  /sys/class/powercap
present  /sys/firmware/acpi/tables/DSDT
present  /sys/devices/system/cpu/intel_pstate/no_turbo
absent   /sys/firmware/acpi/platform_profile
present  /sys/module/acpi_call
absent   /sys/module/ec_sys
present  /proc/acpi/call
exit=0
```

## 2. M0 仍需人类决定/验证的事项

1. **新内核临界温度保护的最终阈值与传感器来源**：EC50 有效表无 die（只读 memory/skin1/skin2/vr/charger1）；旧 die 来自 `coretemp`/`TCPU`。候选线（die 92/88/85、skin 43/42、VR 52/50/48/55、旧 shell 哨兵 90 °C×3）见 `docs/contract.md §8.2/§8.4`；M0 不选单一值。
2. **未验证项与文档冲突**（M0 不执行）：`EPLT` 真实语义与自定义 PL 取值；PL `0x00` 语义未知且永久拒绝（不得在 M0 测）；`0x79` 不可读回（`0xC0` 恒 `0xFFFFFFFF`），验证只能写入顺序审查 + 受控负载外部效果，不能声称读回；曲线 `0x02` S0i3、`0x0D+` 全扫、冷启动 `[0,~3s]` 窗口、电池 80% 充电阈值、`TFN2`、跨 SKU/BIOS/DMI 白名单依据；`EC88` 轮询终止条件 `sv-spec §1` vs `FINDINGS §1` 文档冲突（未来/离线核对 AML 或旧日志）。
3. **基线阈值真机复核/调整**：`decisions.md §B.1` 的旧证据基线值（auto 10/60/5/60、全核 >50%、电池 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持）已保留，不再重新争论其是否保留；新内核/用户态实现后是否需要真机复核或微调（例如滞回/下限）待 M2/M4 验证。

已收口（非待决定）：连续 PI 风扇环、skin trust voting、vendor 0xFF/staging、旧 shell 哨兵、JSON socket/root 执行器/acpi_call、EPP/platform_profile 管理、retired config keys、RPM/tach、S4 均为**丢弃**；旧 7-crate 结构丢弃；turbo thermal guard **适配保留**（最终 allow/deny 线并入第 1 项）。

## 3. M1–M5 门禁骨架（全部未执行）

### M1 — 只读内核模块（未执行）
- 模块在目标内核（当前部署机 Debian 13 内核）编译并加载，仅只读路径：读温度/AML 状态，经 hwmon/vendor 属性暴露；`rmmod` 干净。
- 写路径不存在，或构建期/模块参数双重锁定且文档写明；缺 DMI 白名单支持时拒绝绑定。
- 冻结 `docs/abi.md` 与 udev 规则。
- 验收：真机加载/卸载日志、温度与现有只读工具对照、`docs/gates.md` 记录；零 EC 写入（审计/代码审阅确认）。
- 未决输入：临界温度与传感器来源；DMI 白名单依据；ABI 细节（`pwm1_enable`/`pwm1`/vendor 属性名）。

### M2 — 受控写入模块（未执行）
- 实现归属状态机、曲线切换（cool/quiet）、`_FSL` 覆盖（1–100%）、`[3,20]` W 自定义 PL 写入与钳位、全部顺序规则与重派生重发；保留旧栈可回滚。
- 真机测试前必须停用并禁用旧 `sv` 整套服务（单一写者）；每项写入有明确回滚步骤，先影子/只读核对再执行。
- 验收：真机逐项对照旧项目已实测现象（RAPL 定窗功率对 PL、温度/曲线可观测效果、`CEFM/EPLE/PEN1` 一致、suspend/resume 后行为）；错误路径测试覆盖非法参数；旧栈恢复演练通过。
- 未决输入：`EPLT`/PL `0x00` 验证计划与授权；旧栈停用/恢复步骤；不得重新引入已丢弃的 PI 风扇/skin trust/vendor 0xFF/旧 shell 哨兵。

### M3 — 安全硬化（未执行）
- 心跳看门狗（默认 15 s，5–30 可配）、临界温度独立保护、suspend/resume、模块卸载恢复、事务超时/错误路径全部实现并测试。
- 故障演练：强杀（未来）用户态占用者/不写心跳、模块参数非法、模拟 AML 失败（可注入后端）、suspend/resume 循环、卸载重载循环。
- 验收：`design.md §4` 每一行都有可复现证据；临界保护不依赖用户态。

### M4 — 用户态守护进程、CLI 与打包替换（未执行）
- 单 crate Rust：纯状态机 + sysfs 适配 + CLI + systemd 单元，非特权运行；心跳/归属/重载语义打通。
- 打包 deb/rpm/arch：安装物仅内核模块（DKMS 过渡）、`sv` 二进制、systemd/udev 配置、文档；运行时依赖仅 systemd；无 Python/Bash 运行时依赖。
- 用新栈替换旧栈的部署、回滚、长时 soak 方案；旧栈保持可回退直到 soak 通过。
- 验收：完整门禁（测试、clippy、模块构建、包安装、真机 soak、故障演练）；`systemd-analyze security`；声明能力与旧 README 对齐。
- 未决输入：配置 TOML schema；`/run/sv/state.json` 形状；旧证据基线阈值（auto/电池/PL 包络等）的真机复核调整。

### M5 — 上游与可选托盘（未执行）
- 整理内核补丁提交通道与真机测试报告；不阻塞 M0–M4。
- 托盘（可选，独立小二进制，仅读 sysfs/触发同样配置 reload）不进入核心验收。
- 未决输入：扩展现有 `panasonic-laptop` 或新驱动；内核版本矩阵与签名流程。

## 4. 证据目录

- `/root/sv-next/ec/evidence/m0/git-diff-check.txt`
- `/root/sv-next/ec/evidence/m0/corpus-validation.txt`
- `/root/sv-next/ec/evidence/m0/contract-check.txt`
- `/root/sv-next/ec/evidence/m0/decisions-coverage-check.txt`
- `/root/sv-next/ec/evidence/m0/preflight.txt`
- `/root/sv-next/ec/evidence/m0/old-repo-check.txt`
- `/root/sv-next/ec/evidence/m0/preflight-script-scan.txt`
- `/root/sv-next/ec/evidence/m0/allowed-paths-check.txt`

（证据目录被 `.gitignore` 的 `ec/evidence/` 忽略，不进入 commit。）
