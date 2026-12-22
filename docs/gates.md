# sv-next 里程碑门禁与 M0 记录

> M0 状态：**已完成本轮代码/文档/证据**（零 EC 写入；未加载模块、未触碰服务、未改旧仓库）。
> 本文件中的“命令/输出摘要”均来自本轮在 `/root/sv-next` 的实际执行；原始输出保存在 `/root/sv-next/ec/evidence/m0/`（git 忽略）。
> 后续里程碑（M1–M5）只列骨架，**全部未执行**，不得据此声称通过。

## 0. 基线与范围

- 本仓库 M0 基线 commit：`925d824b03a4e53b4150c769dee28f4b317451f1`（`chore: make sv-next a standalone opencode workspace`）
- 旧仓库基线 commit：`4b517f6f6940b42837d98bcc883149b852dac50e`（`/root/sv1/sv`，只读）
- M0 允许路径：`docs/contract.md`、`docs/gates.md`、`tests/**`、`scripts/**`；证据写 `/root/sv-next/ec/evidence/m0/`（git 忽略）
- 禁止路径未触碰：`kernel/**`、`userspace/**`、`systemd/**`、`packaging/**`、`Cargo.*`、`design.md`、`/root/sv1/**`、`.gitignore`
- 预存未暂存改动（不属本轮，未还原/未修改/未纳入 commit）：` M .opencode/agents/sv-orchestrator.md`（已批准的模型配置修正 flash-fast → flash）。因此最终 `git status --porcelain` 只允许该预存路径保持 modified，其余未提交/未跟踪产物必须为零（证据在忽略目录除外）。

## 1. M0 验收项与结果

| 验收项 | 命令 / 检查 | 实际结果 | 证据 |
|---|---|---|---|
| 契约可追溯 | `docs/contract.md` 116 个关键 token 检查 + 14 张含“来源/证据等级”表逐行非空检查 | 缺失 0，空来源/空证据 0；含 7 传感器表、EC50 钳位、风扇、PL 固件表/实测、顺序约束、安全模型、旧阈值、未决项、来源索引 | `ec/evidence/m0/contract-check.txt` |
| 13 trace + 关键旧单测行为语料 | `python3` 校验 `tests/behavior/corpus.json` | `schema_version=1`；39 cases = 13 trace + 26 unit；所有 case 有 `decision/behavior/source/expected`；13 trace 齐全；unit 26 ≥ 15；unit 覆盖 16 个模块 | `ec/evidence/m0/corpus-validation.txt` |
| 决策与覆盖 | `decisions.md` / `coverage.md` 检查 | 13/13 trace 覆盖；21/21 行为组覆盖；旧 `sv-core` 20/20 模块列出；13/13 trace → case 映射 | `ec/evidence/m0/decisions-coverage-check.txt` |
| 只读预检脚本 | `bash scripts/preflight-readonly.sh` | 退出 0；输出含只读声明、`product_name: CFSV1-2`、`kernel: 7.0.0-48-generic`、9 个接口 present/absent 行（`/sys/firmware/acpi/platform_profile` absent、`/sys/module/ec_sys` absent 等） | `ec/evidence/m0/preflight.txt` |
| 旧仓库未改 | `git -C /root/sv1/sv status --porcelain`；`git -C /root/sv1/sv rev-parse HEAD` | `status --porcelain` 为空；HEAD = `4b517f6f6940b42837d98bcc883149b852dac50e` | `ec/evidence/m0/old-repo-check.txt` |
| 预检脚本静态审查 | `bash -n` + grep 无模块加载/服务/写重定向/读 `/proc/acpi/call`/Python | `bash -n` exit 0；modprobe/insmod/rmmod/systemctl/sudo/python/tee/touch/mkdir/rm/mv/cp/chmod/sed -i 无匹配；`>` 无匹配；cat/head/tail/od/dd/less/more 命令无匹配；`/proc/acpi/call` 仅出现在注释与 `paths` 数组的 `[ -e ]` 存在性测试 | `ec/evidence/m0/preflight-script-scan.txt` |
| 空白/补丁检查 | `git -C /root/sv-next diff --check` | exit 0（无输出） | `ec/evidence/m0/git-diff-check.txt` |
| 允许路径 / 工作树 | commit 后 `git diff --name-only 925d824..HEAD`；`git status --porcelain` | 仅 7 个允许路径（`docs/contract.md`、`docs/gates.md`、`scripts/preflight-readonly.sh`、`tests/behavior/{README.md,decisions.md,corpus.json,coverage.md}`）；无 `design.md`/禁止路径；工作树仅有预存 `.opencode/agents/sv-orchestrator.md` modified | `ec/evidence/m0/allowed-paths-check.txt` |
| 零硬件写入 | 全程只读（`git`/文本编辑/`python3` 校验/bash 只读预检） | 未写 EC/ACPI、未加载模块、未调用 `acpi_call`/`ec_sys`、未 cat `/proc/acpi/call`、未启停服务、未安装依赖、未 push | 本文件 + 各证据 |

### 1.1 预检实际输出摘要（`ec/evidence/m0/preflight.txt`）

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

## 2. M0 仍需人类决定的事项

1. **新内核临界温度保护的最终阈值与传感器来源**：EC50 有效表无 die（只读 memory/skin1/skin2/vr/charger1）；旧 die 来自 `coretemp`/`TCPU`。候选线（die 92/88/85、skin 43/42、VR 52/50/48/55、旧 shell 哨兵 90 °C×3）见 `docs/contract.md §8.2/§8.4`；M0 不选单一值。
2. **待实测项**（M0 不执行，未来按契约验证）：`EPLT` 真实语义与自定义 PL 取值；PL `0x00` 语义未知且永久拒绝（不得在 M0 测）；`0x79` 不可读回（`0xC0` 恒 `0xFFFFFFFF`），验证只能写入顺序审查 + 受控负载外部效果，不能声称读回；曲线 `0x02` S0i3、`0x0D+` 全扫、冷启动 `[0,~3s]` 窗口、电池 80% 充电阈值、`TFN2`、跨 SKU/BIOS/DMI 白名单依据。
3. **旧行为去留待决定**（`tests/behavior/decisions.md`）：连续 PI 风扇 + release bleed；skin trust voting；vendor 0xFF perf + staging（与 [3,20] W 边界张力）；turbo guard 保留为安全能力但其最终 allow/deny 线并入第 1 项。
4. **旧标定阈值是否成为新常量**：auto 10/60/5/60、PL 包络 10/17/20、battery 10、-3/-1/+1、floor 3、温度线 92/88/85、skin 43/42/3、VR 52/50/47/48/55、心跳/重试 60 s、fan gate 7/10 W/30/5 s/boot grace 60/5 s、skin trust 常量等（逐条来源/等级见 `docs/contract.md §8`）。M0 只记录，不选定。
5. **已记录差异/非待办**：旧 1 W 实测被接受（~3.7 W 平台地板） vs 新契约只接受 [3,20] W（1 W 会被拒，安全方向）；`sv-spec.md §6` 把曲线 quiet/cool 标上游已验而 `§9` 列为本机实测（等级标注差异）；`S4` 本机不可用且 design 明确不实现（非待办）。

## 3. M1–M5 门禁骨架（全部未执行）

### M1 — 只读内核模块（未执行）
- 模块在目标内核（当前部署机 Debian 13 内核）编译并加载，仅只读路径：读温度/AML 状态，经 hwmon/vendor 属性暴露；`rmmod` 干净。
- 写路径不存在，或构建期/模块参数双重锁定且文档写明；缺 DMI 白名单支持时拒绝绑定。
- 冻结 `docs/abi.md` 与 udev 规则。
- 验收：真机加载/卸载日志、温度与现有只读工具对照、`docs/gates.md` 记录；零 EC 写入（审计/代码审阅确认）。
- 未决输入：临界温度与传感器来源；DMI 白名单依据；ABI 细节（`pwm1_enable`/`pwm1`/vendor 属性名）。

### M2 — 受控写入模块（未执行）
- 实现归属状态机、曲线切换、`_FSL` 覆盖、PL 写入与钳位、全部顺序规则与重派生重发；保留旧栈可回滚。
- 真机测试前必须停用并禁用旧 `sv` 整套服务（单一写者）；每项写入有明确回滚步骤，先影子/只读核对再执行。
- 验收：真机逐项对照旧项目已实测现象（RAPL 定窗功率对 PL、温度/曲线可观测效果、`CEFM/EPLE/PEN1` 一致、suspend/resume 后行为）；错误路径测试覆盖非法参数；旧栈恢复演练通过。
- 未决输入：`EPLT`/PL 0x00 验证计划与授权；vendor 0xFF 去留；旧栈停用/恢复步骤。

### M3 — 安全硬化（未执行）
- 心跳看门狗（默认 15 s，5–30 可配）、临界温度独立保护、suspend/resume、模块卸载恢复、事务超时/错误路径全部实现并测试。
- 故障演练：强杀（未来）用户态占用者/不写心跳、模块参数非法、模拟 AML 失败（可注入后端）、suspend/resume 循环、卸载重载循环。
- 验收：`design.md §4` 每一行都有可复现证据；临界保护不依赖用户态。

### M4 — 用户态守护进程、CLI 与打包替换（未执行）
- 单 crate Rust：纯状态机 + sysfs 适配 + CLI + systemd 单元，非特权运行；心跳/归属/重载语义打通。
- 打包 deb/rpm/arch：安装物仅内核模块（DKMS 过渡）、`sv` 二进制、systemd/udev 配置、文档；运行时依赖仅 systemd；无 Python/Bash 运行时依赖。
- 用新栈替换旧栈的部署、回滚、长时 soak 方案；旧栈保持可回退直到 soak 通过。
- 验收：完整门禁（测试、clippy、模块构建、包安装、真机 soak、故障演练）；`systemd-analyze security`；声明能力与旧 README 对齐。
- 未决输入：连续 PI/skin trust 策略取舍；配置 TOML schema；状态文件 `/run/sv/state.json` 形状。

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
