# sv-next 里程碑门禁与 M0 记录

> M0 状态：**已完成首轮 + M0-2 + M0-3 收尾的文档、语料、脚本与证据**（零 EC 写入；未加载模块、未触碰服务、未改旧仓库；未实现 M1+ 代码）。
> M1 当前状态：**M1 已完成（离线部分 + M1-7 可见性修复 + M1-8 真机只读验收全部通过）**（M1-5 首次加载 `EINVAL` 未加载；M1-7 补齐 `is_visible` 离线通过；M1-8 真机 `insmod` exit 0、只读属性/温度对照/零写审计/`rmmod` 无残留均通过；M1 结论不返工；M2/M3 状态见下；历史时点 M4–M5 未执行，当前状态见下）。
> 本文件中的“命令/输出摘要”均来自实际执行；原始输出保存在 `/root/sv-next/ec/evidence/m0/`（M0 历史）与 `/root/sv-next/ec/evidence/m1/`、`/root/sv-next/ec/evidence/m2/`（M1-1 至 M1-8、M2-0、M2-1 离线、M2-2、M2-3、M2-4A/4B/4C、M2-5、M3 离线/真机证据，均 git 忽略）。
> M1 离线实现/构建/静态检查/host 自检/可见性修复与真机只读验收已完成并通过；**M2-1/M2-2/M2-3 完成并获独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过（`real-write-*.txt`）；M2-4B 文档收口（`35c737c`）、M2-4C 状态一致性补齐（`4bcd49e`）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2-5 纯文档与临时清理；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；曲线短窗热差有限、20W 实测偏低但容差内为观察项），不标 M2 全量通过/完成；M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`）、M3-3 文档澄清（`046c15b`）、M3-4A 真机低风险子集 A/B/C/E/F 已通过且 G 项 SKIPPED；M3 真机演练未执行完整全量、不标 M3 完整通过/完成；M4–M5 未执行（M1/M2/M3 历史时点记录，当前 M4/M5 见下）**。
> M2 当前状态：**M2-1/M2-2/M2-3 完成并获独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过（模块 sha256=`12702a9c...`；锁定只读/解锁 ABI、curve/pwm/_FSL、PL 10/5/20W、auto+handback、rmmod 交还；RAPL 9.962/4.963/14.670/9.964/9.962 W；PEN1 0x1/0x32/0x64 与 0x32 保留、PEN2=0x0/CEFM=0x0/EPLE=0x1；errors 全程 0/0；最高 skin 21150/VR 26750/die 39000 m°C；无 fail-safe）；M2-4B 文档收口（`35c737c`）、M2-4C 状态一致性补齐（`4bcd49e`）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2-5 纯文档与临时清理；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；曲线短窗热差有限/20W 实测偏低但容差内观察项），不标 M2 全量通过/完成；最终无模块/无 sysfs、旧 `sv` 无残留；M3 离线实现/自检已获 verifier PASS、M3-3 文档澄清、M3-4A 真机低风险子集 A/B/C/E/F 通过/G SKIPPED（见下）**。
> M3 当前状态：**M3 离线实现/host 自检/静态/脚本已获独立 verifier PASS（接受 `81ec1d7`；C 780 + header 675 = 1455 ≤ 1500；模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df` 不变；唯一参数 `heartbeat_timeout` 默认 15、5–30；证据 `ec/evidence/m3/m3-offline-*.txt`）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过（gates/contract/abi/README/任务已记录实际值；证据 `ec/evidence/m3/real-*.txt`）；G 项（真实超温、AML 真机注入、reboot/shutdown、suspend/resume）`SKIPPED` 并保留未验证；M3 真机演练未执行完整全量、不标 M3 完整通过/完成；M3-5 文档残留修正已获独立 verifier 快速复核 PASS（接受 `044cc85`）；M2 carry-over 保留、不标 M2 全量通过；M4–M5 未执行（M3 历史时点记录，当前 M4/M5 见下）**。
> M4 当前状态：**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口；提交链至 M4-6E `916ff70`；M4-5 verifier PASS（接受 `7e2e076`+`a141b1f`）；M4-6A/6B 真机部署/权限/服务/CLI/`systemd-analyze security` 3.9 OK/故障演练/soak 1994s 384 样本/回滚/重装/184s 36 样本短观察通过。保留 waiver/carry-over：cold boot/重启后 udev/no_turbo 时序（**已由 M6D 真机 56 cold boot 验证关闭，见 M6**）；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（`ProtectKernelTunables` 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP，旧 `sv` 栈保持卸载/备份未改/未恢复；M2/M3 仍未关（M3 G 项 SKIPPED、M2 carry-over 保留，不宣称通过）；M5 文档/报告收尾完成（`docs/upstream.md`、`docs/test-report.md`、`sv-tray` defer/not implemented；无待 verifier）。**
> M5 当前状态：**M5 纯文档/报告交付完成（上游通道 `docs/upstream.md`、真机测试报告 `docs/test-report.md`、M4 收口文档同步；可选 `sv-tray` 决定 defer/not implemented，不声称交付；未实际提交 upstream/无账号或邮件流程）；证据 `ec/evidence/m5/m5-completion.txt`；M5 无待 verifier（后续 M6 收口见下）；M4 保留 waivers/carry-over 与 M2/M3 历史保留，不宣称通过。**
> M6 当前状态（2026-12-23 最终收口）：**M6-1 PASS；M6B PASS（独立 verifier PASS）；M6C/M6D PASS（独立 verifier PASS，真实 cold boot 进入 `7.0.0-56-generic`）；M6-3 NOT MET（满载 soak 因 VR 51.25 °C 硬停止线安全提前停止，30–60 min soak waiver 保留）；M6-4 PARTIAL（真实 suspend/resume 与 FIRMWARE 保持/显式 `systemctl reload sv` 恢复 managed 已验证；RTC 可控自唤醒未验证，waiver 保留）**。当前 live：`sv 0.1.0-2`（`Depends: systemd, dkms`）、kernel `7.0.0-56-generic`、boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`、DKMS 仅 56 installed（48 内核/headers 于 2026-12-23 07:59 被用户 purge；当前仅 56、无 48 内核/headers/模块与 48 备用启动项，未重装任何内核）、MainPID 848 `sv:sv` 无 CAP、hwmon6 权限 `0664 root:sv` 且 `sv` 组写测试通过、managed/heartbeat1/errors clean/doctor healthy、AC 在线策略 `balanced/17W/no_turbo=0/on_battery=false`（AC online=1/BAT1 Full/100、hwmon6）；旧 `sv` 栈保持卸载/备份未改/未恢复；`acpi_call` 不在 `/etc/modules-load.d` 且未加载、`/proc/acpi/call` 不存在。**cold boot/重启后 udev/no_turbo 时序 waiver 由 M6D 关闭**；其余保留 waiver：M6-3 长时满载 soak、M6-4 RTC 自唤醒与部分项、M2 carry-over/旧栈恢复、M3 G 跳过项、真实高负载/长时热 soak、RPM/Arch 静态、security 暴露项、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项。**不宣称 M0–M6 全部完整通过**。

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
| 契约可追溯 | `docs/contract.md` 129 个关键 token 检查 + 15 张含“证据等级”表逐行检查 | 缺失 0；含 7 传感器表、EC50 钳位、风扇、PL 固件表/实测、模式映射、DMI 路径、顺序约束、安全模型、旧阈值、未决项、来源索引；`EC88` 轮询文档冲突在 M0 曾标明不裁定（**M1-1 已离线核对解决**，见 §2 与 `contract §9.1`） | `ec/evidence/m0/contract-check.txt` |
| 证据等级列机检 | 逐表检查 `证据等级` 列正则 `^(实测\|上游已验\|推断\|未验证)(（[^（）]*）)?$` | 15 张表、132 个证据单元，不符合 0；无并列等级/非等级说明；`allow_sepl` 笔误为 0；正文等级写法已收口 | `ec/evidence/m0/contract-check.txt` |
| 13 trace + 关键旧单测行为语料 | `python3` 校验 `tests/behavior/corpus.json` | `schema_version=1`；39 cases = 13 trace + 26 unit；所有 case 有 `decision/behavior/source/expected`；13 trace 齐全；unit 26；decision 计数：`retain 2 / adapt 25 / discard 12 / pending 0`（trace 13 = retain 1 / adapt 10 / discard 2；unit 26 = retain 1 / adapt 15 / discard 10）；`unit-platform-dmi` 来源已改为 `crates/sv-hw/src/platform.rs detect_tests` + `crates/sv-core/src/platform.rs` | `ec/evidence/m0/corpus-validation.txt` |
| 决策与覆盖 | `decisions.md` / `coverage.md` / `README.md` 检查 | 13/13 trace 覆盖；21/21 必需行为组覆盖；旧 `sv-core` 20/20 模块列出；13/13 trace → case 映射；所有 discard case 有 decisions/coverage 依据；连续 PI fan、skin trust voting、vendor 0xFF/staging、policy lever/EPP 等已标 discard；无 pending；已明确自动档/电池/AC unknown/手动优先/缺遥测基线保留（不依赖旧 fan gate）；`decisions.md` 行为组标题为“2-curve skin gate/hysteresis” | `ec/evidence/m0/decisions-coverage-check.txt` |
| 只读预检脚本 | `bash scripts/preflight-readonly.sh` | 退出 0；输出含只读声明、`product_name: CFSV1-2`、`kernel: 7.0.0-48-generic`、9 个接口 present/absent 行（`/sys/firmware/acpi/platform_profile` absent、`/sys/module/ec_sys` absent 等） | `ec/evidence/m0/preflight.txt` |
| 旧仓库未改 | `git -C /root/sv1/sv status --porcelain`；`git -C /root/sv1/sv rev-parse HEAD` | `status --porcelain` 为空；HEAD = `4b517f6f6940b42837d98bcc883149b852dac50e` | `ec/evidence/m0/old-repo-check.txt` |
| 预检脚本静态审查 | `bash -n` + grep 无模块加载/服务/写重定向/读 `/proc/acpi/call`/Python | `bash -n` exit 0；modprobe/insmod/rmmod/systemctl/sudo/python/tee/touch/mkdir/rm/mv/cp/chmod/sed -i 无匹配；`>` 无匹配；cat/head/tail/od/dd/less/more 命令无匹配；`/proc/acpi/call` 仅出现在注释与 `paths` 数组的 `[ -e ]` 存在性测试 | `ec/evidence/m0/preflight-script-scan.txt` |
| 空白/补丁检查 | `git -C /root/sv-next diff --check` | exit 0（无输出） | `ec/evidence/m0/git-diff-check.txt` |
| 允许路径 / 工作树 | 修正 commit 后 `git diff --name-only 925d824..HEAD`；`git status --porcelain` | 仅 7 个允许路径（`docs/contract.md`、`docs/gates.md`、`scripts/preflight-readonly.sh`、`tests/behavior/{README.md,decisions.md,corpus.json,coverage.md}`）；`design.md` 未改；无禁止路径；工作树仅有预存 `.opencode/agents/sv-orchestrator.md` modified | `ec/evidence/m0/allowed-paths-check.txt` |
| 零硬件写入 | 全程只读（`git`/文本编辑/`python3` 校验/bash 只读预检） | 未写 EC/ACPI、未加载模块、未调用 `acpi_call`/`ec_sys`、未 cat `/proc/acpi/call`、未启停服务、未安装依赖、M0 历史快照（当时未 push；后续已提交推送） | 本文件 + 各证据 |

### 1.1 M0-2 / M0-3 修正摘要

1. `docs/contract.md`：`EC88` 轮询终止条件明确为两旧文档冲突（`sv-spec.md §1` “直到 0 或 0xFF” vs `FINDINGS.md §1` “直到非 0 且非 0xFF”），M0 不裁定，并在 §9 加冲突行与离线核对验证方法；补全 `platform.rs` 模式映射（`MODE_PERF/MODE_ECO/mode_for`）；补全 DMI 路径/`SUPPORTED_PREFIX` 白名单条目（仅 CFSV1-2 只读预检，跨 SKU/BIOS 未验证）；修正 `allow_sepl(1)` 为 `SEPL(1)`；全部表格将证据等级收口为四档之一（可带单一括号限定），并列双等级/非等级说明移入备注/来源列；§9 改为独立来源/证据等级列并更新未决项。
2. `tests/behavior/`：`continuous PI fan loop & release bleed`、`skin trust voting`、`vendor 0xFF perf + staging` 改为**丢弃**；`trace-vendor-refusal`、`trace-load-step` 及对应 `unit-pl-staging-gate`、`unit-pl-vendor-fallback`、`unit-vendor-decision`、`unit-vendor-truth-reset`、`unit-engine-vendor-order`、`unit-skin-trust-votes`、`unit-sensor-runtime`、`unit-fan-gate` 标 `discard`（`unit-ini` 原已 discard）；`trace-battery-clamp`/`trace-external-release`/`trace-auto-telemetry-none` 保持 `adapt` 并注明保留/丢弃边界；自动档 10/60/5/60、全核 >50%、电池强制 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持作为 M0 提取基线保留（`decisions.md §B.1`）；`decisions.md §C` 仅保留真正未决项；`corpus.json` `unit-platform-dmi` 来源路径修正；`README.md`/`coverage.md` 同步计数与理由。
3. 证据重跑并覆盖 `ec/evidence/m0/*.txt`（含修正后的契约/语料/决策检查输出）。
4. M0-3 收尾：`docs/contract.md §8` 开头与 `decisions.md §B.1` 对齐（已收口基线 vs 其余旧阈值；新临界保护阈值随后由 M1-1 用户决定，见 §2）；删除 `missing sensor/telemetry fail-safe` 与 §B.1 对已丢弃旧 fan gate 7/10 W、30/5 s 的依赖；行为组标题改为“2-curve skin gate/hysteresis（cool/quiet + skin 42/hyst 3）”；`unit-policy-lever`（旧 EPP/platform_profile 杠杆矩阵）改为 `discard` 并同步 corpus/coverage/README/计数；最终提交后重采 `preflight-script-scan.txt` 的 `git status`（仅预存 `.opencode` modified）。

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

## 2. M1-1 已落盘决定（原 M0 未决项已解决）与 M1/M2 验证清单

> M1-1 本轮只落盘用户具约束力决定、完成 `EC88` 离线 DSDT 字节核对与文档/证据更新；**未写内核代码、未加载模块、未调用 AML/EC、未完成 M1 真机验收**。以下验证清单均为非阻塞的后续轮次/授权后事项，详见 `docs/contract.md §9`、`tests/behavior/decisions.md §C` 与 `ec/evidence/m1/decision-checks.txt`。

1. **临界保护（已决定，M3 实现；M1 只读不实现主动保护）**：`skin ≥ 43 °C`、`VR ≥ 52 °C`、`die ≥ 90 °C`，连续 3 次（1 s 采样）触发；die 源缺失时降级只用 EC 传感器（skin+VR）并报告；任何模块参数不得放宽安全上限。EC50 有效表无 die，旧 die 来自 `coretemp`/`TCPU`（§8.4）。
2. **EPLT 沿用 10**：自定义 PL 高字节固定 `0x0A`；旧语义说明保留；列入 M2 验证清单（受控观测不改变取值）。
3. **PL `0x00` 永久拒绝**：不得写入/不得在 M0/M1 做硬件测试；验证方式仅代码校验/单测拒绝路径（M2 起），不列硬件实测待办。
4. **EC88 轮询冲突已离线核对**：只读本机 `/sys/firmware/acpi/tables/DSDT` 静态字节（未执行 AML），EC88 方法偏移 `0x4f993`、EC87 偏移 `0x4f9bb`；EC87 循环条件 `Local1 != 0 && ER04 != 0 && ER04 != 0xFF`（超时计数 `0x0FA0`），退出后 `ER04==0xFF` 返回 `0xFFFFFFFF`，否则 `(ER07<<24)|(ER06<<16)|(ER05<<8)|ER04`；结论：`sv-spec.md §1` “直到 0 或 0xFF”正确，`FINDINGS.md §1` “直到非 0 且非 0xFF”不准确。证据 `ec/evidence/m1/ec88-aml-check.txt`（含偏移/字节/解码/未执行 ACPI 声明）。
5. **DMI 白名单 `CFSV1*` fail-closed 已决定**：旧 `SUPPORTED_PREFIX="CFSV1"` 行为与 M1 模块绑定规则一致；白名单不放宽；跨 SKU/BIOS 兼容性保留为 M2+ 验证清单（不是放行依据）。
6. **`decisions.md §B.1` 基线不再讨论**：auto 10/60/5/60、全核 >50%、电池强制 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持；保持为 M0 提取基线。
7. **M1/M2 验证清单（非阻塞）**：
   - **M1（离线/待授权真机）**：内核头文件/编译（`/lib/modules/7.0.0-48-generic/build` 本轮只读确认存在）；静态无写路径审计；ABI/udev 冻结；真机加载/卸载；hwmon/vendor 只读属性；与现有只读工具温度对照；零 EC 写入审计；DMI fail-closed 行为验证。
   - **M2**：`EPLT` 语义受控观测（值固定 10）；`0x79` 不可读回只能顺序审查+外部效果；曲线 `0x02` S0i3/`0x0D+`；冷启动 `[0,~3s]` 窗口；电池 80% 充电阈值；`TFN2`；跨 SKU/BIOS 兼容性；自动档/电池基线真机复核；其余旧阈值（`contract §8.1–§8.3` 非 B.1 值）采用前结合对应里程碑实测确认；PL `0x00` 仅拒绝路径验证（不硬件测试）；旧文档 `S0i1/S0i3` 分支受控核对。
8. **已收口**：连续 PI 风扇环、skin trust voting、vendor 0xFF/staging、旧 shell 哨兵、JSON socket/root 执行器/acpi_call、EPP/platform_profile 管理、retired config keys、RPM/tach、S4 均为**丢弃**；旧 7-crate 结构丢弃；turbo thermal guard **适配保留**（旧 allow/deny 线属非 B.1 旧阈值，采用前按验证清单实测确认）。
9. **M1-1 检查结果（本轮实际执行）**：`docs/contract.md` 关键 token 检查缺失 0、16 张含证据等级表 142 个证据单元非四档 0；`corpus.json` 39 cases（13 trace + 26 unit）decision 计数不变（retain 2 / adapt 25 / discard 12 / pending 0）；`EC88` 离线核对证据已写；`git diff --check` exit 0；旧仓库 status 空、HEAD 未变；最终 commit 后 `git status --porcelain` 为空（工作树干净；`.opencode` 已在 HEAD）。详见 `ec/evidence/m1/decision-checks.txt`。

## 3. M1–M5 门禁骨架（M1 已完成；M2-1/M2-2/M2-3 verifier PASS、M2-4A 步骤 0–6 通过、M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（`4bcd49e`），但完整门禁保留未验证项/未全关；M2-5 文档/清理；M3 离线实现/自检已获独立 verifier PASS（`81ec1d7`）、M3-3 文档澄清（`046c15b`）、M3-4A 真机低风险子集 A/B/C/E/F 通过/G SKIPPED、M3-5 文档残留修正 verifier PASS（`044cc85`）、不标 M3 完整通过/完成；M4 最终独立 verifier PASS 接受 `916ff70`/M4-6E 文档收口，M4 按通过 + 保留 waivers/carry-over 收口（cold boot 时序 waiver 由 M6D 关闭）；M5 文档/报告收尾完成，无待 verifier；M6 真机收尾验证与最终文档收口见 M6 小节）

### M1 — 只读内核模块（已完成）

- **状态**：**M1 已完成**（2026-12-22）：离线构建/静态检查/host 自检/udev verify、M1-7 可见性修复、M1-8 真机加载/只读属性/温度对照/零写审计/`rmmod` 卸载全部通过并有证据。M1-5 首次真机加载失败记录保留在下方；M1-7 修复后 M1-8 真机重试成功。未写 EC、未调用 `acpi_call`、未读写 `/proc/acpi/call`、未启停/修改旧 `sv` 服务、未安装 udev 规则/修改系统配置；M2–M5 未执行（M1 历史时点记录；当前 M4/M5 见顶部与 M4/M5 小节）。
- **M1-5 真机加载结果（实际执行）**：
  - 预检（`real-load-precheck.txt`）：`uname -r`=`7.0.0-48-generic`；`modinfo` name=`panasonic_ec`、license=`GPL`、vermagic 含 `7.0.0-48-generic`；`/sys/class/dmi/id/product_name`=`CFSV1-2`；`grep -w panasonic_ec /proc/modules` 无输出、`/sys/devices/panasonic_ec` 不存在；既有 hwmon 8 个（`AC`,`acpi_fan`×2,`acpitz`,`BAT1`,`nvme`,`iwlwifi_1`,`coretemp`）；`dmesg` 基线已录；旧服务只读记录（`sv.service`/`sv-hw.service` running，但未改动）；模块 sha256=`a8a733dc0f9dcb33d04abda55a53381293f182c426cfd587f7d1ab88df2ffd73`；源码 HEAD=`0d39405fe8c2cad9c9ddd232cd20294cfeb7cb06`。
  - 加载（`real-load-insmod.txt`）：`insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko` → exit 1，`insmod: ERROR: could not insert module ...: Invalid parameters`；其后 `grep -w panasonic_ec /proc/modules`/`lsmod` 无输出，`/sys/devices/panasonic_ec` 不存在；`dmesg -T | tail -n 40` 无新增错误/WARN/Oops；既有 hwmon 列表未变。失败原因未进一步重试/绕过；只读诊断见 `real-load-rmmod.txt`（`CONFIG_MODULE_SIG_FORCE` unset、`CONFIG_MODULE_SIG=y`、`CONFIG_MODVERSIONS=y`、`modules_disabled=0`、lockdown `[none]`、SecureBoot disabled、AppArmor unconfined、模块 ELF 未解析符号清单）。
  - 属性/温度验收（`real-load-attrs.txt`、`real-load-temp-compare.txt`）：因加载失败**未执行（SKIPPED）**；`panasonic_ownership`/`panasonic_cefm`/`panasonic_eple`/`panasonic_pen1`/`panasonic_pen2`/`panasonic_errors`、5 路 `tempN_input/label` 与 thermal zone 对照、0444 权限及无写属性检查均无真机数据。
  - 回滚（`real-load-rmmod.txt`、`real-load-git-check.txt`）：模块从未加载，无需 `rmmod`；确认 `/proc/modules` 无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在、hwmon 列表恢复/保持基线；旧栈仅只读记录快照，未执行任何启停/修改旧服务命令：两次只读 `systemctl list-units --all 'sv*'` 快照间旧栈自身状态存在自然变化（`sv-sentinel.service` activating→inactive dead、`sv-sentinel.timer` active running→active waiting，非本轮操作；`sv.service`/`sv-hw.service` 等一直运行）；未安装规则/未改系统配置；`git -C /root/sv-next status --porcelain` 空；旧仓库 HEAD 仍为 `4b517f6f6940b42837d98bcc883149b852dac50e` 且 status 空。
  - 零写审计：本轮仅预检只读命令与尝试加载；未写 EC、未调用/读写 `/proc/acpi/call`、未执行非授权 AML 方法；无可用 EC 写 tracepoint 记录（依赖离线静态审计与操作记录）。
- **M1-7 离线修复（无真机操作）**：
  - 根因（静态分析/verifier 确认，M1-8 真机重试确认修复有效）：M1-5 加载返回 `EINVAL` 指向 `panasonic_ec_hwmon_ops` 仅设 `.read`/`.read_string`、未设 `.visible`/`.is_visible`；当前内核 `include/linux/hwmon.h` 注明 `is_visible` 为 Mandatory unless `visible` non-zero。
  - 修复：在 `kernel/panasonic-ec/panasonic-ec.c` 增加 `panasonic_ec_hwmon_is_visible()` 并注册 `.is_visible`；仅对 `type == hwmon_temp`、`channel` 在 `[0, PANASONIC_EC_TEMP_COUNT)`、`attr == hwmon_temp_input` 或 `hwmon_temp_label` 返回 `0444`，其他返回 `0`；保持 5 路 `HWMON_CHANNEL_INFO(temp, INPUT|LABEL ×5)`，无写路径/无 module_param/无后台任务/仅原只读 ACPI integer 调用；init/exit 不调用 ACPI 评估。
  - 静态检查增强（`tests/m1/check_static.py`）：新增强制检查 ops 可见性（非零 `.visible` 或已注册 `.is_visible`）、`is_visible` 函数签名/参数/分支/仅返回 `0444` 或 `0`、channel 越界拒绝、`HWMON_CHANNEL_INFO` 仅一次且 temp 类型恰好 5 个 `HWMON_T_INPUT | HWMON_T_LABEL`、chip_info 引用 ops/info、无 `.write`。
  - 离线结果：`bash scripts/m1-offline-check.sh` → exit 0、末行 `M1 OFFLINE CHECK: OK`；模块重建成功，`modinfo` name=`panasonic_ec`/license=`GPL`/vermagic 含 `7.0.0-48-generic`；host 自检 `panasonic-ec core selftest: OK`；`python3 tests/m1/check_static.py` → `STATIC CHECKS: OK`（C 318 + header 38 = 356 ≤ 1500，`hwmon visibility: is_visible; 5 temp channels, INPUT|LABEL only (0444)`）；`udevadm verify` exit 0（Success 1 / Fail 0）。
  - 模块 sha256：修复前 `a8a733dc0f9dcb33d04abda55a53381293f182c426cfd587f7d1ab88df2ffd73` → 修复后 `40f2a7a1bac78c62848d63e3bd25eaff403a19a101b78b8b0819513ba6244563`（不同）。全程未加载模块：`/proc/modules` 无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在；未调用 ACPI/EC、未改旧服务/系统配置。
  - 证据：`m1-7-fix-diff.txt`、`m1-7-fix-offline-check.txt`、`m1-7-fix-sha256sum.txt`、`m1-7-fix-modinfo.txt`、`m1-7-fix-git-check.txt`。
- **M1-8 真机只读重试（实际执行，全部通过；2026-12-22）**：
  - 预检（`real-retry-precheck.txt`）：kernel `7.0.0-48-generic`；模块 sha256=`40f2a7a1bac78c62848d63e3bd25eaff403a19a101b78b8b0819513ba6244563`；`modinfo` name=`panasonic_ec`/license=`GPL`/vermagic 含 `7.0.0-48-generic`；DMI `product_name=CFSV1-2`；`/proc/modules` 无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在；既有 hwmon 8 项（`AC`,`acpi_fan`×2,`acpitz`,`BAT1`,`nvme`,`iwlwifi_1`,`coretemp`）；dmesg 基线、旧 `sv*` 只读快照、git HEAD=`45189496feaa50a337bd8029ab31a754a02cc674`/status 空、旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e`/status 空。
  - 加载（`real-retry-insmod.txt`）：`insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko` → **exit 0**；`/proc/modules`/`lsmod` 显示 `panasonic_ec` 已加载；`/sys/devices/panasonic_ec/hwmon/hwmon8` 出现，`/sys/class/hwmon/hwmon8/name=panasonic_ec`；dmesg 无新增 ACPI 错误/WARN/Oops。
  - 只读属性（`real-retry-attrs.txt`）：`temp1..5_input` = `26750, 25750, 24750, 29150, 25750` m°C（`26.750, 25.750, 24.750, 29.150, 25.750 °C`），`temp1..5_label` 严格为 `memory, skin1, skin2, vr, charger1`；`panasonic_ownership=firmware`；`panasonic_cefm=0x0`、`panasonic_eple=0x1`、`panasonic_pen1=0x0`、`panasonic_pen2=0x0`（均匹配 `^0x[0-9a-f]+$`）；连续两次 `panasonic_errors` 均 `acpi_errors=0`、`invalid_temp=0`（读不重置）；目标只读属性均 `444`；`pwm1`/`pwm1_enable`/`power1_cap`/`power1_cap_min`/`power1_cap_max`/`fan1_input`/`panasonic_curve`/`panasonic_heartbeat` 全部不存在；真实 hwmon 目录仅含 `name`、5×`tempN_input` + 5×`tempN_label`、6 个 `panasonic_*` 及标准 `device`/`power`/`subsystem`/`uevent`。
  - 温度对照（`real-retry-temp-compare.txt`）：同轮读取与 `SEN1=zone3`、`SEN2=zone4`、`SEN3=zone5`、`SEN4=zone6`、`SEN6=zone7` 对照，5 路差值均为 `0 m°C`（`memory↔SEN1 26750`、`skin1↔SEN2 25750`、`skin2↔SEN3 24750`、`vr↔SEN4 29150`、`charger1↔SEN6 25750`，标签一一对应）。
  - 零写审计（`real-retry-zero-write-audit.txt`）：全程仅预检只读命令、加载只读模块、读取只读 sysfs 属性/thermal zone/stat/ls 与卸载；未写 EC/sysfs、未调用 `acpi_call`、未读写 `/proc/acpi/call`、未执行非授权 AML、未启停/修改旧 `sv` 服务、未安装 udev 规则/改系统配置；采样后 `panasonic_errors` 仍 `0/0`，dmesg 无错误；tracepoint 可用但未使用（以静态审计+只读接口/权限检查+操作记录为证）。
  - 卸载（`real-retry-rmmod.txt`）：`rmmod panasonic_ec` → **exit 0**；`/proc/modules`/`lsmod` 无 `panasonic_ec`；`/sys/devices/panasonic_ec` 不存在；dmesg 无 WARN/Oops/错误；hwmon 列表恢复基线 8 项；旧 `sv*` 只读快照记录（未执行任何旧服务操作）。
- **离线产物**：`docs/abi.md`（M1 只读接口冻结 + M2+ 预留说明）；`systemd/70-panasonic-ec.rules`；`kernel/panasonic-ec/{Makefile,panasonic-ec.c,panasonic-ec-core.h,.gitignore,README.md}`；`tests/m1/{test_panasonic_ec_core.c,check_static.py}`；`scripts/m1-offline-check.sh`。
- **实际检查命令/结果（M1-2）**：
  - `bash scripts/m1-offline-check.sh` → exit 0，末尾 `M1 OFFLINE CHECK: OK`。
  - 模块构建：`make -C /lib/modules/7.0.0-48-generic/build M=/root/sv-next/kernel/panasonic-ec modules` → exit 0，产物 `kernel/panasonic-ec/panasonic-ec.ko`（仅内核构建环境提示 compiler/pahole 版本与构建内核时不同，无编译错误）。
  - `modinfo -F name` = `panasonic_ec`；`modinfo -F license` = `GPL`；`modinfo -F vermagic` = `7.0.0-48-generic SMP preempt mod_unload modversions`（包含 `7.0.0-48-generic`）。
  - host 自检：`gcc -std=c11 -Wall -Wextra -Werror -I kernel/panasonic-ec tests/m1/test_panasonic_ec_core.c -o /tmp/... && ...` → `panasonic-ec core selftest: OK`（exit 0）。
  - 静态检查：`python3 tests/m1/check_static.py` → `STATIC CHECKS: OK`（exit 0；C 行数 303 + header 38 = 341 ≤ 1500；无写属性/写路径/module_param；仅只读 ACPI integer 调用；ABI/udev/Makefile 检查通过）。
  - udev：`udevadm verify systemd/70-panasonic-ec.rules` → exit 0（1 file Success 1 / Fail 0）。
  - 环境（只读）：kernel `7.0.0-48-generic`，headers `/lib/modules/7.0.0-48-generic/build -> /usr/src/linux-headers-7.0.0-48-generic` 存在；`CONFIG_ACPI=y`/`CONFIG_DMI=y`/`CONFIG_HWMON=y`；`CONFIG_KUNIT` unset；`CONFIG_MODULE_SIG_FORCE` unset；`gcc 15.2.0`、`make 4.4.1`、`modinfo` kmod 34.2、`udevadm 259`、`python3 3.14.4`；`sv` 用户存在、组 `sv` 当前不存在（M1 验收当时；M2-0 已按授权移除旧 `sv`/`sv-hw` 账号，M4 将创建新 `sv` 组；M1 验收按 root 读）。
- **未验证/非阻塞（不影响 M1 完成；后续 M2+/M4）**：跨 SKU/BIOS 兼容性（M2+，白名单仅按 `CFSV1*` fail-closed，本机仅 `CFSV1-2` 正路径）；udev 规则实际安装/组权限与 `sv` 组创建（M4；`sv` 组仍未创建，本轮未安装规则）；M2+ 写属性/控制路径（M1 当时未实现；M2/M3 后续见下）；M1 写路径不存在（未创建任何写 EC 代码路径）。
- **输入已落盘**：临界保护阈值（skin≥43/VR≥52/die≥90 连续 3 次 1 s；die 缺失降级 EC skin+VR 并报告）；DMI 白名单 `CFSV1*` fail-closed；`docs/abi.md` 与 udev 规则已冻结。
- **证据**：`ec/evidence/m1/{env.txt,build.log,modinfo.txt,selftest.txt,static-checks.txt,udev-verify.txt,offline-check.log,sha256sum.txt,git-check.txt,ec88-aml-check.txt,decision-checks.txt,m1-3-check.txt,m1-4-check.txt,m1-6-check.txt,real-load-precheck.txt,real-load-insmod.txt,real-load-attrs.txt,real-load-temp-compare.txt,real-load-rmmod.txt,real-load-git-check.txt,real-load-offline-check.txt,real-load-commit-check.txt,real-load-sha256sum.txt,m1-7-fix-diff.txt,m1-7-fix-offline-check.txt,m1-7-fix-sha256sum.txt,m1-7-fix-modinfo.txt,m1-7-fix-git-check.txt,real-retry-precheck.txt,real-retry-insmod.txt,real-retry-attrs.txt,real-retry-temp-compare.txt,real-retry-zero-write-audit.txt,real-retry-rmmod.txt,real-retry-git-check.txt,real-retry-offline-check.txt,real-retry-commit-check.txt,real-retry-sha256sum.txt,external-sv-off-note.txt}`。
- **M1 后记：用户本人 `sv off` 事件（2026-12-22T19:39:37，非 M1 命令）**：
  - 事实（用户确认 + 只读复核）：2026-12-22T19:39:37 **用户本人**（`PWD=/root/sv1`）执行了 `sudo /usr/bin/sv off`（`auth.log`：`PWD=/root/sv1 ; USER=root ; COMMAND=/usr/bin/sv off`），systemd 于同一秒停止 `sv-sentinel.timer`、`sv.service`、`sv-epp.path`、`sv-epp.timer`、`sv-soak.timer`、`sv-hw.service`。该事件发生在 M1-8 `rmmod panasonic_ec`（19:39:04）之后、M1 完成提交 `a9f9fd0`（19:40:58）之前；**非 M1 执行者/本模块命令**（非 M1）；此前记录的“外部独立会话”措辞已按用户确认纠正为“用户本人执行”，M1 验收结论不返工。
  - 上文“未启停/修改旧 `sv` 服务”等表述仅指 **M1 执行者与 M1 模块自身动作**，不涵盖该用户本人操作。
  - M1 完成当时只读状态（历史记录；该状态已由本轮 M2-0 清理改变）：旧栈 `sv.service`/`sv-hw.service`/`sv-sentinel.service`/`sv-sentinel.timer` 均 `inactive`；无 `sv/sv-hw` 进程；`/run/sv` 不存在；旧 unit 文件 mtime 为 2026-12-13 12:43:19、旧 `sv.service`/`sv-hw.service` 曾为 `enabled`；`/var/lib/sv/mode=sv`。当前（M2-0 后）旧栈已 disabled/purged/清理，见 M2 小节。
  - 对 M2 的影响：M2 真机写入前已由 M2-0 完成旧栈关闭自启、完整备份与卸载；M2 真机写入授权见 `docs/authorization.md`，仍按单一写者/回滚步骤与独立 verifier 复核执行；**M1 零 EC 写入结论仅覆盖 M1 模块行为**，不对外部/用户操作的旧栈行为背书。
  - M1 后记时点（2026-12-22T22:55:56+08:00 记录）之前的 M2 状态见上；长期授权及证据见 `docs/authorization.md`、`ec/evidence/m2/standing-authorization.txt`。
  - 证据：`ec/evidence/m1/external-sv-off-note.txt`（含 `auth.log`/`syslog` 原始摘录、`systemctl` 状态、`ps`、`/var/lib/sv/mode`、unit 文件 mtime 与时间线锚点）；`ec/evidence/m2/step1-autostart-off.txt`。

### M2 — 受控写入模块（M2-1/M2-2/M2-3 verifier PASS；M2-4A 真机写 EC 步骤 0–6 通过；M2-4B/4C 文档状态收口已由独立 verifier 最终复核 PASS（`4bcd49e`）；完整门禁未全关）

- **M2-0 旧栈清理前置（2026-12-22，按用户明确授权；不实现 M2 代码、不写 EC/不加载新模块）**：
  - **步骤 A `sv autostart off` 核验**（`ec/evidence/m2/step1-autostart-off.txt`）：执行前只读预检确认六单元 `sv.service`/`sv-hw.service`/`sv-sentinel.timer`/`sv-epp.timer`/`sv-epp.path`/`sv-soak.timer` 均 `enabled`、`sv.service`/`sv-hw.service` 等均 `inactive`，无 `sv/sv-hw` 进程，`/run/sv` 不存在，`panasonic_ec` 未加载/无 sysfs；`sudo sv autostart off` → **exit 0**；之后 `sv autostart status`/`systemctl is-enabled` 六单元均 `disabled`（`is-enabled` exit 1 为预期），`is-active` 均 `inactive`（exit 3），无进程/无 `/run/sv`、无重启旧栈，unit 文件 mtime 与 preset 未改，`/etc/systemd/system/*wants/sv*` symlink 已移除。回滚文字（**未执行**，且卸载后需先按 `BACKUP-README.txt` 恢复包文件再执行）：`sudo sv autostart on && sudo sv on`。
  - **步骤 B 只读盘点/备份**（`old-sv-inventory.txt`、`old-sv-backup-log.txt`、`ec/evidence/m2/old-sv-backup/`）：旧包 `sv 2.1.3-1 install ok installed`；盘点包文件、units/preset、udev/sysusers/tmpfiles、配置、`/var/lib/sv`、`/run/sv-platform`、`/run/sv-sentinel`、账号（`sv` uid973 gid974 `sv-ctl`、`sv-hw` uid972 gid972 `sv-hw`、`sv-ctl` gid974 成员 `mint`；无 `sv` 组）；维护脚本检查无 EC/ACPI 写。完整备份 `old-sv-backup/`（`root/` `cp -a --parents`、`old-sv-files.tar` xattrs/acls/numeric-owner、`accounts/{passwd,group,shadow,gshadow}.sv`、`dpkg_status.txt`、包元数据、`BACKUP-README.txt`）：共 82 文件入 `manifest.sha256`，`sha256sum -c manifest.sha256` 全部 OK（exit 0）。
  - **卸载/残留清理与时间线**（`old-sv-uninstall.txt`、`old-sv-uninstall-verify.txt`、`old-sv-udev-ac-check.txt`）：`sudo DEBIAN_FRONTEND=noninteractive dpkg --purge sv` → **exit 0**（20:42:36 执行，20:42:38 完成；提示 `/var/lib/sv/evidence` 非空保留，随后清理）；确认无旧进程后清理旧专属残留：`/var/lib/sv`、`/run/sv-platform`、`/run/sv-sentinel`、`/run/sv`（原本不存在）；`userdel sv`、`userdel sv-hw`；`groupdel sv-ctl` 成功，`groupdel sv-hw`（`userdel sv-hw` 已随主组删除，exit 6 如实记录）、`groupdel sv`（组原本不存在，exit 6）；`systemctl daemon-reload`、`udevadm control --reload-rules`。**20:43:11 初检**时旧 udev 规则残留使 AC 设备的 `SYSTEMD_WANTS=sv-epp.service` 仍存在，已删 `sv-epp.service` 以 `not-found inactive dead` 形式留内存（`list-unit-files` 0 项，`list-units --all 'sv*'` 1 项；不视为运行）；20:43:41 `systemctl reset-failed sv-epp.service` 未清除；20:47:26 执行 `sudo udevadm trigger --action=change --settle /sys/class/power_supply/AC`（不写 EC、不启停服务）清除旧 `sv-epp` 属性并再次 `daemon-reload`，旧单元消失。**22:32:47 只读复核**（`old-sv-udev-ac-check.txt`）：`udevadm info --query=property --path=/sys/class/power_supply/AC` 输出无 `SYSTEMD_WANTS=sv-epp.service`（也无 `SYSTEMD_WANTS` 行；exit 0）结论无旧 `sv-epp` 残留。
  - **卸载后干净核验**（`old-sv-uninstall-verify.txt` 20:43:11 初检 + 20:47:39 最终核验）：最终核验 `dpkg-query -W sv` 无匹配（exit 1）；`/var/lib/dpkg/info/sv.*` 不存在；`/var/lib/dpkg/status` 无 `Package: sv`；`systemctl list-unit-files 'sv*'` 0 项、`list-units --all 'sv*'` 0 项；`systemctl status sv.service` could not be found（exit 4）、`is-active` inactive（exit 4）；全部旧路径（units/ binaries/libexec/share/man/config/var/run/udev/sysusers/tmpfiles）ABSENT；无 sv/sv-hw 进程；无 `sv`/`sv-hw` 用户、无 `sv`/`sv-ctl`/`sv-hw` 组，`mint` 不再含 `sv-ctl`；`panasonic_ec` 仍未加载、无 sysfs；旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e` 且 status 空；保留项 `/usr/local/bin/sv-open`（OpenCode helper）、`acpi-call-dkms`、`/usr/bin/svndiff*` 未动。
  - 结论：旧栈已关闭自启、完整备份并干净卸载，无旧写者；**M2-0 当时 M2 代码/离线实现/真机写入仍未做；M2-1 已完成离线实现，真机写入状态见 `docs/authorization.md`/M2 当前状态；M1 结论不变**。恢复步骤见 `old-sv-backup/BACKUP-README.txt` 与 `docs/authorization.md`（按长期授权与单一写者/独立 verifier 安全门禁执行，当前离线/文档轮不执行）。
  - 证据：`ec/evidence/m2/{step1-autostart-off.txt,old-sv-inventory.txt,old-sv-backup-log.txt,old-sv-backup/(BACKUP-README.txt,manifest.sha256,old-sv-files.tar,root/,accounts/,dpkg_status.txt),old-sv-uninstall.txt,old-sv-uninstall-verify.txt,old-sv-udev-ac-check.txt,old-sv-git-check.txt}`。
- **M2-1 离线实现（2026-12-22，纯离线；未加载模块/未写 EC/未调用 ACPI/AML）**：
  - **交付物**：`kernel/panasonic-ec/panasonic-ec.c`（M2 写 ABI/状态机/单一 mutex 全段持锁/失败回退/exit best-effort 交还；`allow_writes` 仅 `module_param_named` 默认 0，仅 0/1 合法；init 仅 DMI+`acpi_get_handle`+注册；默认锁定无写属性）、`kernel/panasonic-ec/panasonic-ec-core.h`（纯逻辑：DMI/EC50/解析/PL/计划/状态/失败回退，host 共用）；`tests/m2/{test_panasonic_ec_m2.c,check_static.py}`；`scripts/m2-offline-check.sh`（纯离线；`scripts/m1-offline-check.sh` 委托 M2 统一检查并保留 M1 兼容输出）；`systemd/70-panasonic-ec.rules`（仅更新注释：0444/0664 权限说明，仍只 `chgrp -R sv /sys%p`）；`docs/abi.md`（M2 ABI 冻结：锁定/解锁、0–100 pwm、[3,20]整数W、EPLT 0x0A、序列/回退、M3 延迟）、`docs/contract.md §9.2`、本文件。
  - **锁定兼容**：`allow_writes=0` 默认保持 M1 只读属性集（5 路 temp input/label、ownership 0444 恒 `firmware`、CEFM/EPLE/PEN1/PEN2/errors 0444）；不注册 `pwm1`/`pwm1_enable`/`power1_cap*`/`panasonic_curve`/`panasonic_heartbeat`；写入口拒绝 `-EPERM` 零写；exit 不调用 ACPI 写/评估。
  - **解锁 ABI（`allow_writes=1`）**：`panasonic_ownership`(0664, firmware/managed 交还/接管序列)、`pwm1_enable`(0664, 1/2/3)、`pwm1`(0664, 0 释放/1–100 manual `TFN1._FSL(n)`；取代 M1 预留 0–255)、`power1_cap`(0664, 整数 W 3–20 精确 µW，SEPL 后重发 PL 且不 `Fsl(0)` 保留 override，EPLT=0x0A，绝不写 0x00/0xFF)、`power1_cap_min/max`(0444 仅解锁可见 3000000/20000000)、`panasonic_curve`(0664, cool/quiet)；`panasonic_heartbeat` 不实现（M3）。校验失败 `-EINVAL`/`-EPERM` 零写；任一 AML/`0xFFFFFFFF` 失败即标记 FIRMWARE 并尝试一次 best-effort 交还（错误计数），不重试原操作。无 workqueue/timer/watchdog/heartbeat/suspend-resume 等 M3 功能。
  - **实际检查结果**：`bash scripts/m2-offline-check.sh` → **exit 0**，末行 `M2 OFFLINE CHECK: OK`；模块重建成功，`modinfo` name=`panasonic_ec`/license=`GPL`/vermagic=`7.0.0-48-generic SMP preempt mod_unload modversions`；模块 sha256=`12702a9ce2c4292646b9c9fdfc434aa02a1bf1784470b47c662e6bd6943173da`；host 自检 `panasonic-ec core selftest: OK` 与 `panasonic-ec M2 selftest: OK`；静态检查 `STATIC CHECKS: OK`（C 607 + header 526 = 1133 ≤ 1500；锁定默认只读/无写属性、白名单 ACPI、PL/EPLT/曲线/pwm/_FSL、回退/锁/无 M3/ABI/udev/Makefile/script 均通过）；`udevadm verify` Success 1 / Fail 0。`bash scripts/m1-offline-check.sh` → exit 0（委托 M2 统一检查并输出 `M1 OFFLINE CHECK: OK (delegated to M2 unified offline checks)`）。
  - **只读未执行确认**：未加载/卸载模块（`/proc/modules` 无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在）、未写 EC、未调用 ACPI/AML、未读写 `/proc/acpi/call`、未启停/恢复旧栈、未改系统配置；旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e` 且 status 空。
  - **真机写 EC 授权状态**：已预先授权（见 `docs/authorization.md`）；M2-1/M2-2/M2-3 已完成并获独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关，不标 M2 全量通过/完成。证据：`ec/evidence/m2/standing-authorization.txt`、`real-write-summary.txt`。
  - **仍未验证/风险**：M2 真机写 EC 步骤 0–6 已通过，但 M2 完整门禁保留未验证项：`design.md §6 M2` 旧栈恢复演练未执行（按契约默认不恢复旧栈）、suspend/resume 归 M3 未执行；曲线 quiet/cool 短窗热惯性下热差有限、20W 实测 14.670 W 低于旧参考 17.01 W 但仍在 [12.76,21.26] W 容差内（观察项）；其余 M2 硬件验证清单（EPLT 受控观测、0x79 不可读回、曲线 0x02 S0i3/0x0D+、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值、PL 0x00 拒绝路径仅代码校验、S0i1/S0i3）保持未验证；udev 规则未安装/`sv` 组未建（M4）；`panasonic_heartbeat`/watchdog/临界保护/suspend-resume 在 M2-1 当时未实现（M3 现已离线实现，见 M3 小节）；`old-sv-backup` 恢复未执行。
  - 证据：`ec/evidence/m2/{m2-offline-env.txt,m2-offline-build.log,m2-offline-modinfo.txt,m2-offline-selftest.txt,m2-offline-static.txt,m2-offline-udev-verify.txt,m2-offline-check.log,m2-offline-sha256sum.txt,m2-offline-git-check.txt,m2-real-write-authorization.txt,standing-authorization.txt,m2-3-doc-fix-check.txt,real-write-precheck.txt,real-write-step0-locked.txt,real-write-step1-managed.txt,real-write-step2-curve.txt,real-write-step3-pwm.txt,real-write-step4-pl.txt,real-write-step4-rapl.txt,real-write-step5-handback.txt,real-write-step6-rmmod.txt,real-write-summary.txt,real-write-git-check.txt,m2-4c-doc-fix.txt,m2-5-cleanup.txt}`。
- **M2-2 规则顺滑与长期授权记录（2026-12-22，L0 文档/规则；无代码/无真机/无 EC/ACPI）**：新增 `docs/authorization.md` 作为长期授权唯一来源；更新 `.opencode/agents/{sv-orchestrator,sv-lead,sv-executor}.md` 规则正文（长期授权直达、不再逐项/逐轮请示；保留 L2 独立 verifier/安全复核/证据纪律），并移除 `sv-executor.md` frontmatter 中 `design.md` allow 块使其走默认 deny（其他 frontmatter 未动，`sv-verifier.md` 未改）；`docs/gates.md`/`docs/abi.md`/`docs/contract.md` 仅同步授权状态并引用 `docs/authorization.md`；`tasks/TASKS.md` 由 lead 更新后原样纳入。M2-1 离线 commit `86cf40fb...` 不变；M2-2 当时真机写入尚未执行（后续结果见 M2-4A）；证据 `standing-authorization.txt`。
- 实现归属状态机、曲线切换（cool/quiet）、`_FSL` 覆盖（1–100%）、`[3,20]` W 自定义 PL 写入与钳位、全部顺序规则与重派生重发；保留旧栈可回滚。
- **M2-3 文档/规则小修（2026-12-22，L0 文档；无代码/无真机/无 EC/ACPI；历史记录：其中 README 的“尚未执行/未验证”为 M2-3 当时措辞，后由 M2-4A 实测与 M2-4C 文档更新）**：`kernel/panasonic-ec/README.md` 授权措辞改为“M2 真机写 EC 已由用户长期预先授权（见 `docs/authorization.md`），尚未执行/未验证；真机按契约/安全门禁、不再逐项请示”；压缩 `.opencode/agents/{sv-orchestrator,sv-lead,sv-executor}.md` 规则正文为长期授权+例外指针 `docs/authorization.md`，保留 L2 独立 verifier/安全复核/证据纪律，`sv-executor` 权限边界移除 `design.md`（三个 frontmatter/权限/模型/step 与 M2-2 后一致；`sv-verifier.md` 未改）；`docs/gates.md` 同步状态并确认历史 M2-0 证据 `ec/evidence/m2/old-sv-backup/BACKUP-README.txt` 中 “explicit/fresh user authorization” 措辞为 M2-0 历史快照、不修改该历史证据、已由 `docs/authorization.md` 长期授权及安全门禁取代；`tasks/TASKS.md` 由 lead 更新后原样纳入。M2-1 代码/离线门禁 verifier 已通过（无阻塞代码缺陷）；**M2-3 已获独立 verifier 快速只读复核 PASS（用户确认接受 `86cf40f`+`d3dd9ac`+`40a85b0`）**；M2-4A 真机写步骤 0–6 结果见下；M2 完整门禁未全关，不标 M2 全量通过。证据：`ec/evidence/m2/m2-3-doc-fix-check.txt`。
- **M2-4A 真机写 EC 验收（2026-12-22，按长期授权执行；步骤 0–6 全部通过，无 fail-safe；证据 `ec/evidence/m2/real-write-*.txt`）**：
  - **前置/步骤 0**：旧 `sv` 无包/unit/账号/路径/进程/udev 残留，备份 manifest 校验 OK；DMI `CFSV1-2`、kernel `7.0.0-48-generic`；模块 sha256=`12702a9ce2c4292646b9c9fdfc434aa02a1bf1784470b47c662e6bd6943173da`、name=`panasonic_ec`/license=`GPL`/vermagic 匹配；RAPL 可用。默认 `allow_writes=0` 加载只读属性正常（5 temp/labels、ownership=firmware、CEFM=0x0/EPLE=0x1/PEN1=0x0/PEN2=0x0、errors 0/0、0444），`pwm1`/`pwm1_enable`/`power1_cap*`/`panasonic_curve`/`panasonic_heartbeat` 全 ABSENT；`rmmod` exit 0 无残留。`allow_writes=1` 解锁加载 exit 0，初始 firmware/mode3/pwm1=0/cap=0/min=3000000/max=20000000/curve=cool、写属性 0664、只读 0444、errors 0/0；dmesg 无错。
  - **步骤 1–3**：`managed` exit 0 → ownership=managed、pwm1_enable=2、curve=cool、pwm1=0、cap=0、CEFM=0x0/EPLE=0x1/PEN1=0x0/PEN2=0x0、errors 0/0；非法 `bogus` exit 1 零写状态不变。quiet/cool 均 exit 0，状态/AML/errors 正常；RAPL quiet=9.96199 W、cool=9.96411 W；短窗温度 quiet max skin 20550/VR 25250/die 32000 m°C、cool max skin 20550/VR 26250/die 33000 m°C（短窗/热惯性下两者无可观差异；无 RPM/`0x79` 读回）；非法 `hot` exit 1 状态不变。manual=1 后 pwm1=1/50/100 分别 PEN1=0x1/0x32/0x64、pwm1 读回一致、errors 0/0；101/`abc` exit 1 状态保持 PEN1=0x64；pwm1=0 释放为 pwm1=0/pwm1_enable=2/PEN1=0x0/curve=cool/CEFM=0/EPLE=1、errors 0/0。
  - **步骤 4**：manual 50% override 下 PL 10/5/20W 写入均 exit 0，均保持 pwm1=50/mode=1/PEN1=0x32/PEN2=0x0/CEFM=0x0/EPLE=0x1/errors 0/0；10W cap=10000000、RAPL=9.96219 W（参考 9.96，PASS）、max die=32000；5W cap=5000000、RAPL=4.96277 W（参考旧 5W 实测约 4.96/4.97 W，PASS；见 `docs/contract.md §4.2`/旧 `sv-spec.md §3`）、max die=30000；20W cap=20000000、RAPL=14.66970 W（低于旧参考 17.01 约 2.34 W，但仍在约定容差 [12.76,21.26] W 内，PASS 观察项）、max die=39000；非法 PL 2999999/20000001/3500000 均 exit 1（EINVAL），cap 仍 20000000/PEN1=0x32/errors 0/0/无 dmesg 错（未测试 0/0xFF，未写）。
  - **步骤 5–6**：`pwm1_enable=2` exit 0 → auto/pwm1=0/PEN1=0/curve=cool/CEFM=0/EPLE=1；`power1_cap=10000000` exit 0；`pwm1_enable=3` handback exit 0 → ownership=firmware/mode3/pwm1=0/curve=cool/PEN1=0x0/PEN2=0x0/CEFM=0x0/EPLE=0x1/errors 0/0，firmware baseline RAPL=9.96368 W（PASS）；额外 managed→manual50%+20W→ownership=firmware：20W 负载=15.34506 W（PASS）、handback 后 baseline=9.96382 W（PASS，显示自定义 PL 无残留）。managed+manual50%+20W 后 `rmmod panasonic_ec` exit 0；模块/sysfs 无残留、hwmon 恢复 8 项基线、dmesg 无 WARN/Oops/错误；卸载后 RAPL=9.96249 W（PASS）；临时脚本 `/tmp/m2_measure.py` 已清理、无 worker 遗留。
  - **安全/门禁判断**：全程最高温度 skin=21150、VR=26750、die=39000 m°C（低于停止线 42000/51000/88000）；`panasonic_errors` 所有步 0/0；未触发 fail-safe；未调用 `acpi_call`/裸端口/任意 AML/未写 0x00/0xFF；未改系统配置/旧栈/旧仓库；最终无模块/无 sysfs、旧 `sv` 无残留。M2-3 快速 verifier PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；**M2 真机写 EC 步骤 0–6 全部通过**；但 `design.md §6 M2` 的旧栈恢复演练未执行（按 M2 契约默认不恢复；恢复需按 `docs/authorization.md`+`old-sv-backup/BACKUP-README.txt`+安全门禁，本轮不做），suspend/resume 后行为归 M3 未执行；曲线短窗热差有限/20W 实测偏低但容差内为观察项 → **M2 完整门禁仍未全关，不标 M2 全量通过/全部完成；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）**；当时 M3–M5 未执行（后续 M3 离线实现见下，当时 M4–M5 未执行；历史时点记录，当前见 M4/M5 小节）。
  - **证据**：`ec/evidence/m2/{real-write-precheck.txt,real-write-step0-locked.txt,real-write-step1-managed.txt,real-write-step2-curve.txt,real-write-step3-pwm.txt,real-write-step4-pl.txt,real-write-step4-rapl.txt,real-write-step5-handback.txt,real-write-step6-rmmod.txt,real-write-summary.txt,real-write-git-check.txt}`。
- **M2-4B 文档收口（commit `35c737c`）**：按 M2-4A 实际结果更新 `docs/gates.md`/`docs/abi.md`/`docs/contract.md §9.2`，补列 `real-write-*.txt` 证据并记录 verifier/M2-4A–C 状态、观察项与完整门禁未全关；不改代码/模块/测试/脚本/历史证据。
- **M2-4C 文档状态一致性补齐（2026-12-22，L0 文档；无代码/无真机/无模块/无 EC/ACPI；不改历史证据）**：修正 M2-4B 后残留的旧状态措辞——`kernel/panasonic-ec/README.md` 顶部/模式段与 `docs/authorization.md §5` 区分历史快照与当前状态，`docs/gates.md` 补齐 M2-4B commit、遗留未来时验收措辞及证据索引；统一为“M2-4A 真机写 EC 步骤 0–6 已通过；M2 完整门禁未全关（旧栈恢复演练未执行、suspend/resume 归 M3）；不标 M2 全量通过”；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）。证据：`ec/evidence/m2/m2-4c-doc-fix.txt`。
- **M2-5 文档状态同步与已知临时残留清理（2026-12-22，L0 纯文档/清理；无代码/无真机/无模块/无 EC/ACPI；不改历史证据）**：删除已知临时文件 `/tmp/__pycache__/m2_measure.cpython-314.pyc`（仅该文件，目录与其他 `/tmp` 内容未动）；修正 5W 参考值笔误（旧 5W 实测约 4.96/4.97 W；原值系旧 6W 设定值误置为 5W 参考）及无效段落指针为 `M2-4A–C`；同步 M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；记录含 RAPL 验收的 M3+ 契约须在测试前预先写明数值容差/窗口，不得事后解释（M2-4A 20W 偏低与约定容差仅作观察项保留，不改写已通过实测值）。证据：`ec/evidence/m2/m2-5-cleanup.txt`。
- 旧 `sv` 整套服务已由 M2-0 关闭自启、完整备份并干净卸载（当前无旧写者）；若需回滚旧栈，按 `docs/authorization.md` 长期授权、`ec/evidence/m2/old-sv-backup/BACKUP-README.txt` 与单一写者/独立 verifier 安全门禁恢复并重新停用/核对（当前未执行；旧栈恢复演练属 M2 完整门禁保留未验证项，本轮不做）。M2-4A 真机写步骤 0–6 已通过；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关；M2-4A 每项写入均有明确回滚步骤且未触发 fail-safe/回滚；原执行前方案/验收清单中旧栈恢复演练与 suspend/resume 后行为未执行。
- 执行前验收清单（历史方案；旧栈恢复演练与 suspend/resume 后行为未执行）：真机逐项对照旧项目已实测现象（RAPL 定窗功率对 PL、温度/曲线可观测效果、`CEFM/EPLE/PEN1` 一致、suspend/resume 后行为）；错误路径测试覆盖非法参数；旧栈恢复演练通过。
- 验证清单输入：`EPLT` 固定 10/`0x0A` 受控观测（不改值）；PL `0x00` 仅拒绝路径验证（不硬件测试）；其余见 `docs/contract.md §9.2`；旧栈已卸载（恢复步骤见备份 README 与 `docs/authorization.md` 长期授权，当前离线/文档轮不执行）；不得重新引入已丢弃的 PI 风扇/skin trust/vendor 0xFF/旧 shell 哨兵。

### M3 — 安全硬化（离线实现/自检 verifier PASS `81ec1d7`；M3-3 文档澄清 `046c15b`；M3-4A 真机低风险子集 A/B/C/E/F 通过、G SKIPPED；不标 M3 完整通过/完成）

- **RAPL 验收契约约定（M2-5）**：含 RAPL 验收的 M3+ 契约必须在测试前预先写明数值容差/窗口，不得事后解释；M2-4A 20W 偏低与约定容差仅作观察项保留，不改写已通过实测值。
- **M2 carry-over（不改写历史；当前保留风险）**：旧栈恢复演练 carry-over 到 M4 回滚/soak；suspend/resume 验证归 M3（M3-4A 低风险子集 A/B/C/E/F 已执行；本轮 suspend/resume 真机循环跳过保留未验证）；其余 M2 硬件验证项（EPLT、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）继续未验证；不标 M2 全量通过，不宣称未验证项已通过。
- **M3-1 离线实现与自检（2026-12-23，纯离线；无模块加载/卸载、无 EC/ACPI/AML 写入、无 suspend/resume 真机操作；证据 `ec/evidence/m3/m3-offline-*.txt`）**：
  - **实现摘要**：移除 M2 `allow_writes` 参数与锁定/解锁属性组拆分；默认加载即暴露 M2 写属性（0664）与只读属性（0444），归属仍默认 `FIRMWARE`。唯一参数 `heartbeat_timeout`（int 0444，默认 15，允许 5–30；init 拒绝越界/0/负值 `-EINVAL`）。`panasonic_heartbeat`（0664）读 1/0，写仅 `1`（可带单个换行）且需 `MANAGED`；非法 `-EINVAL`、未 `MANAGED` `-EPERM`、零 EC 写；接管/刷新更新截止。独立 watchdog delayed work 周期 1 s；超时 best-effort 交还 `Fsl(0)→SEFM(0)→SEPL(1)→EC88(B5,0x79,0,0)`、FIRMWARE、原因 `watchdog`、`watchdog_timeouts++`。独立 thermal delayed work 周期 1 s：skin = skin1/skin2 有效最大值、VR = vr、die = thermal zone `x86_pkg_temp`/`TCPU` 有效最大值；阈值 skin≥43000/VR≥52000/die≥90000 m°C，连续 3 次触发（精确 `>=`，单次/两次不触发，中间不满足重置 streak，无效样本不触发；die 缺失降级仅 EC skin+VR 并 `die_source=degraded`/`pr_warn` 一次）；触发即使 FIRMWARE 也强制 cool+firmware 交还，reason `thermal`、`thermal_trips++`。`PM_SUSPEND_PREPARE` 取消 work 并在 MANAGED 时交还/FIRMWARE/清心跳 streak/原因 suspend；`PM_POST_SUSPEND` 保持 FIRMWARE、不自动 MANAGED、清 streak/心跳、原因 resume、重排 work；reboot notifier 关机/重启交还原因 reboot；exit 反注册 notifier→cancel work→反注册 hwmon/root→MANAGED 交还/原因 exit。`panasonic_errors` 保留前两行 `acpi_errors=`/`invalid_temp=`，追加 `watchdog_timeouts=`/`thermal_trips=`/`die_source=ok|degraded`/`last_reason=none|watchdog|thermal|suspend|resume|acpi_fail|reboot|exit`；写序列失败置 `last_reason=acpi_fail`、不重试原操作、一次 best-effort 交还。保留单 mutex/白名单/PL/曲线/pwm/_FSL 约束与 M1/M2 pure helper 兼容；无裸端口/任意 AML/`acpi_call`/M4 功能。
  - **离线检查结果（实际执行）**：`bash scripts/m3-offline-check.sh` → **exit 0**，末行 `M3 OFFLINE CHECK: OK`；`make` 模块构建成功；M1/M2/M3 host selftest 全部 `OK`；静态检查 `STATIC CHECKS: OK`，C 780 + header 675 = **1455 ≤ 1500**（预算内）；`udevadm verify` Success 1/Fail 0；`modinfo` name=`panasonic_ec`/license=`GPL`/vermagic 含 `7.0.0-48-generic`；唯一参数 `heartbeat_timeout`（5–30，默认 15）；模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`。`scripts/m1-offline-check.sh`/`m2-offline-check.sh` 委托 M3 统一检查并输出历史委托说明。**独立 verifier PASS（接受 `81ec1d7`）**。
  - **未加载/未执行确认**：未加载/卸载模块（`/proc/modules` 无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在）；未写 EC/ACPI/AML；未调用 `acpi_call`/`/proc/acpi/call`；未执行 suspend/resume 真机；未启停/恢复旧栈；未改系统配置/旧仓库；旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e` status 空。
  - **证据**：`ec/evidence/m3/{m3-offline-env.txt,m3-offline-build.log,m3-offline-modinfo.txt,m3-offline-selftest.txt,m3-offline-static.txt,m3-offline-udev-verify.txt,m3-offline-check.log,m3-offline-sha256sum.txt,m3-offline-git-check.txt}`。
- **M3-2 init 只读修正与已知非阻塞（2026-12-23，M3 小修；不改安全功能/ABI）**：`panasonic_ec_init()` 仅通过 `thermal_zone_get_zone_by_name("x86_pkg_temp"/"TCPU")` 检查 die zone 存在性，不读取温度/不调用 `thermal_zone_get_temp`、不评估 ACPI（仅 DMI、`acpi_get_handle` 命名空间解析、注册、notifier/work 初始化）；C 780 + header 675 = 1455，模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`；历史证据与代码不变。已知非阻塞：verifier 指出的 `tests/m3/check_static.py` 空检查/弱检查本轮不修改（保持已验证模块/测试哈希），留后续清理轮。
- **M3-3 真机前文档/方案澄清（2026-12-23，L0 文档；无代码/测试/脚本/历史证据变更；不加载模块/不写真机 EC；verifier PASS `81ec1d7` 后）**：
  - **零 EC 写/交还语义**：默认加载本身零 EC 写；`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC，执行 handback 序列）；`panasonic_ownership=managed` takeover 也会写 EC；临界温度触发时即使当前 `FIRMWARE` 也可强制 best-effort handback 写 EC；thermal work 每秒执行 `EC50` **读**（非写）。因此“未 MANAGED 拒绝写”只指普通控制写（`panasonic_heartbeat`、`pwm1_enable=1/2`、`pwm1`、`power1_cap`、`panasonic_curve` 等），不包含有效 `firmware`/`pwm1_enable=3` 交还命令或 `managed` takeover；零写验证必须采用只读加载/读取属性/校验 `panasonic_errors` 等不执行交还写入的方式，不能以向 ownership/pwm1_enable 写交还命令声称“未 MANAGED 零写”。
  - **状态与跳过项**：M3 离线实现/自检 verifier PASS（接受 `81ec1d7`）；M3-3 文档/方案澄清完成（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已按本方案/长期授权执行并通过（实际结果见下），G 项 SKIPPED；M3 不标完整通过/完成；当时 M4–M5 未执行（历史时点记录，当前见 M4/M5 小节）。跳过/残余风险：真实超温不人为加热（host/static 覆盖阈值/连续 3 次/边界/降级逻辑；真机仅验证 `die_source` 与 `thermal_trips=0`/无 false trip）；真机 AML 失败注入无安全非后门注入器 → 本轮 `SKIPPED` 并记录（host mock 覆盖；不得新增放宽/调试参数）；reboot/shutdown notifier 真机不触发 → 记录未验证；suspend/resume 本轮 `SKIPPED`（当前 `/sys/power/mem_sleep=[s2idle]`，只走 s2idle，不用 S4/deep；无本地控制台且未验证可靠 RTC 唤醒保障，禁止经 SSH/无恢复保障强行 `echo mem`，保留未验证）；M2 carry-over 未验证项保留。
- **M3-4A 真机低风险子集执行结果（2026-12-23，按长期授权执行；基线 `046c15b`；证据 `ec/evidence/m3/real-*.txt`）**：
  - **前置**：kernel `7.0.0-48-generic`、DMI `CFSV1-2`、模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`、唯一参数 `heartbeat_timeout`（5–30，默认 15）；旧 `sv` 无包/unit/账号/进程/显式旧路径残留（`/usr/bin/svlc`、`svndiff`、`svndiffview` 为无关保留二进制），旧备份 manifest 校验 OK；旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e` status 空；本仓库基线 HEAD=`046c15b` status 空；无模块/无 sysfs；`/sys/power/mem_sleep=[s2idle]`；dmesg 错误过滤 0。
  - **Step A（默认加载/零写/基本状态）PASS**：`insmod` exit 0；HWMON=`/sys/devices/panasonic_ec/hwmon/hwmon8`；默认 `heartbeat_timeout=15`；`ownership=firmware`、`pwm1_enable=3`、`curve=cool`、`heartbeat=0`、`pwm1=0`、`power1_cap=0`、min/max=`3000000/20000000`、`CEFM=0x0`/`EPLE=0x1`/`PEN1=0x0`/`PEN2=0x0`；temps `21150/20050/19550/23750/22650` m°C；errors 两次 `acpi_errors=0 invalid_temp=0 watchdog_timeouts=0 thermal_trips=0 die_source=ok last_reason=none`；未执行任何 sysfs 写（默认加载零 EC 写，仅 thermal work `EC50` 读）；dmesg 错误过滤空；`rmmod` exit 0 无残留。
  - **Step B（参数/心跳边界）PASS**：合法 `heartbeat_timeout=5`/`=30` 均 `insmod` exit 0、参数回读 5/30、`rmmod` exit 0 无残留；非法 `=4`/`=31`/`=0`/`=-1` 均 `insmod` exit 1（`Invalid parameters`）、无模块/无 sysfs/无 `/sys/module/panasonic_ec`、dmesg 无错（无 EC 读写）；默认加载后非 MANAGED 写 heartbeat `1\n`/`2\n`/`\n`/`1\n\n` 均 exit 1，状态保持 firmware/heartbeat0/errors 0/0/wd0/thermal0/die ok/last none（真机仅捕获 `write_exit=1` 与状态/errors 不变，未捕获 stderr errno 文本；精确 `-EPERM`/`-EINVAL` 由 host selftest/code 断言，不夸称真机捕获 errno）；`managed` takeover exit 0 读回 managed/mode2/cool/heartbeat1/pwm1=0/power1_cap=0/CEFM=0x0/EPLE=0x1/PEN1=0x0/PEN2=0x0/errors 0/0/wd0/thermal0/die ok/last none；MANAGED 写 `1\n` exit 0 读回 heartbeat=1/errors 0/0；有效交还写 `ownership=firmware\n` exit 0（会写 EC，非零写测试）读回 firmware/mode3/cool/heartbeat0/errors 0/0；`rmmod` exit 0 无残留、dmesg 无错。
  - **Step C（心跳保持+超时交还）PASS**：`heartbeat_timeout=5` 加载 exit 0；`managed` exit 0；8 次每秒写 heartbeat `1\n` 全部 exit 0，期间及循环后 managed/mode2/cool/heartbeat1/errors acpi=0 invalid=0 wd=0 thermal=0 die ok/last none；停止心跳 sleep 8 后 ownership=firmware/mode3/cool/heartbeat0/acpi_errors=0/invalid_temp=0/watchdog_timeouts=1/thermal_trips=0/die_source=ok/last_reason=watchdog；+1s 再读 watchdogs 稳定 1/last_reason=watchdog；dmesg 错误过滤空；`rmmod` exit 0 无残留。
  - **Step E（临界保护低风险观察）PASS**：默认加载 sleep 5 后 `acpi_errors=0 invalid_temp=0 watchdog_timeouts=0 thermal_trips=0 die_source=ok last_reason=none`；temps `21150/20050/19550/23750/22150` m°C；ownership=firmware/mode3/cool/heartbeat0；未加热/未改阈值/无 false trip；dmesg 错误过滤空；`rmmod` exit 0 无残留。
  - **Step F（卸载/重载循环）PASS**：5 次默认 insmod/rmmod 均 exit 0，每次 firmware/mode3/cool/heartbeat0/errors acpi=0 invalid=0 wd=0 thermal=0 die ok/last none、无模块/sysfs/sysmodule 残留、dmesg 错误过滤空；1 次 MANAGED（timeout15）managed/heartbeat=1 写均 exit 0，读回 managed/mode2/cool/heartbeat1/errors 0/0/wd0/thermal0/die ok/last none，`rmmod` exit 0 无残留、dmesg 无错；如实记录卸载后无法读回 handback 结果/errors，以 rmmod exit 0/无残留/无 dmesg 异常为证（exit handback 为 best-effort 写 EC）。
  - **Step G 跳过项**：`real-suspend-resume.txt` `SKIPPED`（`/sys/power/mem_sleep=[s2idle]`，无本地控制台/未验证可靠 RTC 唤醒保障，禁止经 SSH/无恢复保障 `echo mem`，保留未验证）；`real-aml-fail.txt` `SKIPPED`（无安全非后门真机注入器，host mock 覆盖，不新增放宽/调试参数）；`real-over-temp.txt` `SKIPPED`（不人为加热/不改阈值/不越安全线，host/static 覆盖，真机仅低风险 `die_source`/`thermal_trips=0`/无 false trip）；`real-reboot-notify.txt` `SKIPPED`（不执行 reboot/shutdown/poweroff，notifier 未触发未验证）。
  - **最终状态/门禁判断**：无模块；无 `/sys/devices/panasonic_ec`/`/sys/module/panasonic_ec`；hwmon 恢复基线 8 项（AC/acpi_fan×2/acpitz/BAT1/nvme/iwlwifi_1/coretemp）；最终状态读数（`real-drill-summary.txt` 00:49:12 时点）：TCPU=25000/SEN1=21150/SEN2=20050/SEN4=23750/x86_pkg_temp=27000 m°C；RAPL energy_uj=93587374612；`real-stepF-reload.txt` FINAL READ-ONLY STATE 为更晚独立时点读数 TCPU=28000/x86_pkg_temp=28000、SEN1=21150/SEN2=20050/SEN4=23750 m°C、RAPL energy_uj=93552372565（不同时间点自然漂移，不混为同时刻）；旧 `sv` 无包/无 unit；旧仓库 HEAD=`4b517f6f...` status 空；dmesg 错误过滤空；无 rollback 触发；历史证据/m3-offline-* 未改；无 suspend/resume/reboot/真实超温/AML 真机注入。**M3 离线 verifier PASS（81ec1d7）+ M3-3（046c15b）+ M3-4A 低风险子集 A/B/C/E/F 通过，G SKIPPED；仍不标 M3 完整通过/完成**（suspend/resume、AML 真机注入、真实超温、reboot/shutdown 未验证；M2 carry-over 未验证项保留；当时 M4–M5 未执行（历史时点记录，当前见 M4/M5 小节））；`tests/m3/check_static.py` 空/弱检查按契约未改留后续；模块 sha256/代码/测试/脚本哈希未变。
  - **证据**：`ec/evidence/m3/{real-precheck.txt,real-stepA-default.txt,real-stepB-params-heartbeat.txt,real-stepC-watchdog.txt,real-stepE-thermal.txt,real-stepF-reload.txt,real-suspend-resume.txt,real-aml-fail.txt,real-over-temp.txt,real-reboot-notify.txt,real-drill-summary.txt,real-drill-git-check.txt}`。
- **M3 真机演练方案与 M3-4A 结果（方案保留；低风险子集 A/B/C/E/F 已执行，G SKIPPED；证据 `ec/evidence/m3/real-*.txt`）**：
  - **共同前置/环境/零写/停止/回滚**：确认旧 `sv` 无包/unit/账号/进程/udev 残留（备份 manifest 校验通过）、DMI `CFSV1-2`、内核匹配、模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`、`/proc/modules` 无 `panasonic_ec`、无 sysfs、RAPL/thermal zone 可用、旧仓库 HEAD/status 不变；执行前记录 `/sys/power/state`、`mem_sleep`、唤醒能力、dmesg 基线。`$HWMON` 按 hwmon `name=panasonic_ec` 查找实际 `/sys/devices/panasonic_ec/hwmon/hwmonN`：`HWMON=$(for d in /sys/devices/panasonic_ec/hwmon/hwmon*; do [ "$(cat "$d/name" 2>/dev/null)" = panasonic_ec ] && echo "$d" && break; done)`；所有 sysfs 写入使用 `sudo sh -c` 或 `sudo tee`（root），读取可用 `cat`/`sudo cat`。零写验证只用只读加载/读属性/校验 errors，不执行交还写入（见 M3-3 零写/交还语义）。停止条件：温度接近/达到停止线（skin≥42000/VR≥51000/die≥88000 m°C，或按当前安全策略提前）、任何 ACPI/EC 错误或 `panasonic_errors` 异常、dmesg WARN/Oops、意外状态、模块残留；触发即停止、best-effort 交还/卸载并记录，不重试裸写。回滚：写 `panasonic_ownership=firmware` 或 `pwm1_enable=3`（若可写）或 `rmmod` 交还；确认无模块/无 sysfs；不恢复旧栈（旧栈恢复演练 carry-over 到 M4），不改系统配置。不执行 `acpi_call`/裸端口/任意 AML/PL 0x00/0xFF。每条命令/输出/exit 记录到 `ec/evidence/m3/real-*.txt`。
  - 1) **watchdog 超时/不写心跳（无用户态依赖）**：加载默认（FIRMWARE）→ 显式 `managed` 启动截止（示例：`sudo insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko heartbeat_timeout=5`；`sudo sh -c 'printf "managed\n" > "$HWMON/panasonic_ownership"'`；读 `$HWMON/panasonic_errors` 与 `$HWMON/panasonic_ownership`）→ 不写心跳等待超过 timeout + 调度余量（如 5+2–3 s）→ 预期 `ownership=firmware`、`pwm1_enable=3`、`panasonic_curve=cool`、`panasonic_heartbeat` 读 0、`watchdog_timeouts` 精确增 1、`last_reason=watchdog`、`acpi_errors=0`/`invalid_temp=0`；不杀系统进程；除显式 `managed` takeover 与超时 handback（按 ABI 会写 EC）外不写 EC；停止/回滚同上；证据 `real-stepC-watchdog.txt`。风险：超时期可能短暂保留旧覆盖，超时后必须交还。
  - 2) **心跳正常刷新 + 参数范围**：`$HWMON` 按共同前置定位，所有写入经 `sudo sh -c`/`sudo tee`。非法参数真机安全测试：`sudo insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko heartbeat_timeout=4`、`=31`、`=0`、`=-1` 均预期加载失败（exit 非 0）、模块未加载/无 sysfs/无 EC 写、记录 dmesg（无 ACPI 错误/WARN/Oops；init 参数校验先于 DMI/ACPI 解析）。合法 `heartbeat_timeout=5` 与 `=30` 可加载、默认 `15`（`cat /sys/module/panasonic_ec/parameters/heartbeat_timeout` 校验）。心跳：`managed` 后每秒写 `1\n` 持续 > 超时窗口，预期保持 `managed`、`watchdog_timeouts` 不增、`panasonic_heartbeat` 读 1；空写测试用 `printf '\n'`（零长度写不保证触发 store），另测 `2\n`/`1\n\n`；非 MANAGED 普通控制写预期 `-EPERM`/非法 `-EINVAL`、零 EC 写、状态/errors 不变；`managed` 后写 `1\n` 成功并读回 1；停止心跳等待 > timeout + 调度余量（如 timeout+2–3 s）后读回 `panasonic_heartbeat=0`、`ownership=firmware`、`pwm1_enable=3`、`curve=cool`、`watchdog_timeouts` 精确增 1、`last_reason=watchdog`、`acpi_errors=0`/`invalid_temp=0`。不写 EC（除交还路径按预期）；停止/回滚同上；证据 `real-stepB-params-heartbeat.txt`/`real-stepC-watchdog.txt`。风险：用户态定时抖动可能触发超时，按 15/30 s 参数窗口执行。
  - 3) **临界保护（低风险观察）**：不得为触发而故意越过安全停止线或人为加热；真机仅验证 `panasonic_errors` 的 `die_source=ok`（或缺失时 `degraded` 且仅 EC skin/VR 报告）、`thermal_trips=0`、无 false trip、`last_reason` 合理（示例：`cat "$HWMON/panasonic_errors"`）；阈值/连续 3 次/边界/降级/失效注入由 host/static 覆盖（`tests/m3/test_panasonic_ec_m3.c` 覆盖 42999/43000、51999/52000、89999/90000、单次/两次不触发、中间不满足重置、die 缺失仍触发、无有效传感器不触发、触发 handback/失败计数）；不改阈值；停止/回滚同上；证据 `real-stepE-thermal.txt`。风险：真实超温未演练，仅离线逻辑验证。
  - 4) **AML 失败注入**：host mock 已覆盖每个 op 首失败即停、一次 fail-safe、错误计数、FIRMWARE、`last_reason=acpi_fail`、不重试（`tests/m3/test_panasonic_ec_m3.c`）；真机无安全非后门注入器 → 本轮 **`SKIPPED`** 并记录原因/保留未验证，不得新增放宽/调试参数或裸写；若后续提供受控注入器，按契约单独评审再执行；证据 `real-aml-fail.txt`（记录 skipped + 原因）。风险：真机 AML 失败路径仅离线模拟。
  - 5) **suspend/resume（本轮 `SKIPPED`）**：当前 `/sys/power/mem_sleep=[s2idle]`，只允许 s2idle，不用 S4/deep；本轮无本地控制台且未验证可靠 RTC 唤醒保障，**决定跳过 suspend/resume 真机循环**（记录 `SKIPPED` + 原因 + 保留未验证；禁止经 SSH/无恢复保障强行 `echo mem`）。若后续获得可靠本地/RTC 唤醒保障再按以下执行：检查 `/sys/power/state` 与 `/sys/power/mem_sleep` 确认仅 s2idle；`managed` → 写心跳/观察 → `sudo sh -c 'echo mem > /sys/power/state'` → 本地/RTC 唤醒 → 预期 `ownership=firmware`（不自动 MANAGED）、`pwm1_enable=3`、`panasonic_curve=cool`、`panasonic_heartbeat=0`、`panasonic_errors` 原因 `resume`；resume 后普通控制写预期 `-EPERM` 直到重新 `managed`；重复 3 次；停止/回滚同上；证据 `real-suspend-resume.txt`。风险：远程断连/唤醒失败/平台 suspend 未验证。
  - 6) **卸载/重载循环**：默认加载 5 次（不写 managed；只读预检/读属性/校验 `panasonic_errors`，以只读方式验证默认加载本身零 EC 写；不得写交还命令冒充零写验证）与 MANAGED 状态下 `sudo rmmod panasonic_ec` 交还一次（可加载 `heartbeat_timeout=5`；预期 exit 0、交还 FIRMWARE/清 override/PL、无模块/无 sysfs、hwmon 恢复基线、dmesg 无 WARN/Oops/错误）；默认加载预期 `ownership=firmware`、`pwm1_enable=3`、`panasonic_heartbeat=0`、普通控制写拒绝且零写、`panasonic_errors` 前两行 0/0、`last_reason` 合理；每次记录模块 sha256/状态/证据；最后卸载、恢复 hwmon 基线、清理临时脚本、确认无模块/无 sysfs、旧仓库未变；停止/回滚同上；证据 `real-stepF-reload.txt`。风险：反复加载/卸载只影响本驱动，不改变旧栈/系统配置。
  - **M3 门禁判断**：M3 离线实现/构建/host 自检/静态/udev 已通过并获独立 verifier PASS（接受 `81ec1d7`）；M3-3 文档/方案澄清完成（`046c15b`）；**M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过，G 项 SKIPPED；M3 真机演练未执行完整全量，不标 M3 完整通过/完成**；真实超温、AML 注入、reboot/shutdown、suspend/resume 等跳过项保留未验证；M2 carry-over 未验证项继续保留；当时 M4–M5 未执行（历史时点记录，当前见 M4/M5 小节）。

### M4 — 用户态守护进程、CLI 与打包替换（最终独立 verifier PASS 接受 916ff70/M4-6E 文档收口；M4 按通过 + 保留 waiver/carry-over 收口；M2/M3 未关）

- **状态**：M4 离线实现/打包/文档/门禁/证据完成（M4-0 `a02aac0`、M4-1 `75ff9e2`、M4-2 `cc829b0`、M4-2b `1a46508`、M4-3 `54d006b`、M4-4 `519bf23`、M4-4b `980585e`、M4-5 `7e2e076`、M4-6C `26067bc`、M4-6D `fb6c934`、M4-6E `916ff70`）；M4-5 修复已获 verifier PASS（接受 `7e2e076`+`a141b1f`）。**M4-6A/6B 真机部署、权限、服务、CLI、安全（3.9 OK）、故障演练、soak 1994s/384 样本、回滚/purge、重装和最终 184s/36 样本短观察已按长期授权执行并通过**（证据 `ec/evidence/m4/m4-6-*`）。**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS）；M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口**：cold boot/重启后 udev/no_turbo 时序；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（`ProtectKernelTunables` 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP（PID/运行时长以实时为准）；旧 `sv` 栈保持卸载且备份未改/未恢复；M2/M3 未关（M3 G 跳过、M2 carry-over 保留）；M5 文档/报告收尾见下。
- **M4-5 修复摘要（离线 verifier 初核 FAIL 后）**：`sv.service` 增加 `ExecReload=/bin/kill -HUP $MAINPID` 与 `RestartPreventExitStatus=2`、main 失败退出码 2；daemon 启动/漂移/显式 SIGHUP 安全交还 gate 与 `safety_ack`；动态 auto-PL 包络+skin backstop（manual 固定）；doctor 扩展 watchdog_timeouts/thermal_trips/die_source/last_reason 检查；udev `no_turbo` `cpu*` 权限-only 规则；包装 postinst/postrm/RPM/Arch 严格失败与 purge 清理；路径无关/干净副本门禁。生产 2489 / 测试 1688 / 合计 4177 行（≤2500/≤6000）；模块 sha 未变。旧离线 `.deb` `8dacfd5c...`/`cfbf5fdd...` 与旧证据未改。
- **M4-6A 真机部署与演练（实际；证据 `m4-6-*`）**：
  - **Precheck**：DMI `CFSV1-2`、内核 `7.0.0-48-generic`、sv-next HEAD=`a141b1f4...`、旧仓库 HEAD=`4b517f6f...`；`systemd is-system-running=degraded`（基线实际记录）；旧包/进程/unit/udev/账号/sysfs/模块均干净无残留；`old-sv-backup` manifest 全部 OK；RAPL/thermal（TCPU/x86_pkg_temp）可读；所需工具齐全。
  - **新 deb**：构建 `/root/sv-next/ec/evidence/m4/m4-6-sv_0.1.0-1_amd64.deb`，SHA256=`dfb77afa72bedef41eb5c8765672e83275431a684561ad5fbe42e55159557ea3`；`Depends: systemd`；13 payload 文件/模式/模块 sha=`6bcea743...` 正常，无 scripts/tests/evidence；postinst/postrm `sh -n` 通过且无静默忽略；旧 deb 哈希未变。
  - **安装**：`dpkg -i` exit 0；`sv` 用户/组 UID/GID 974、home `/run/sv`、shell nologin；`/run/sv` 0755 sv:sv、`/etc/sv` 0755 root:root、`config.toml` 0644 root:root、unit/sysusers/tmpfiles/modules-load/udev/module 路径正确；postinst 未自动启动服务/加载模块（active=inactive、无 sysfs/module）。
  - **权限/模块**：udev reload + targeted cpu trigger + `modprobe panasonic-ec` exit0；hwmon=`/sys/devices/panasonic_ec/hwmon/hwmon8`；默认 `ownership=firmware`/heartbeat 0/curve cool/pwm1=0/pwm1_enable=3/power1_cap=0/min-max 3000000/20000000/errors 0/0/0/0/die ok/last none；hwmon 写属性 0664 root:sv、读属性 0444，`no_turbo`=0664 root:sv，`sv` 组读/写 access 测试通过（未写 no_turbo 值）。
  - **服务/健康**：`systemd-analyze verify` exit0；`enable --now` exit0 → enabled+active；MainPID `sv:sv`（uid/gid 974，CapEff/CapPrm/CapBnd=0）；稳定后 `/run/sv/state.json` 0644、schema_version=1、phase managed、ownership managed、heartbeat_ok true、tier auto/effective balanced/fan auto:quiet/curve quiet/pl_w 17/no_turbo 0/errors 0/0/0/0/die ok/last none；hwmon ownership managed/heartbeat1/curve quiet/power1_cap=17000000/pwm1_enable=2/pwm1=0/no_turbo=0；`sv status/doctor --json` 正常、doctor exit0 healthy；journal/dmesg 无新增错误/WARN/Oops。
  - **systemd-analyze security**：exit0，整体 exposure **3.9 OK**；User=sv/CapabilityBoundingSet 空/NoNewPrivileges/ProtectSystem=strict 等通过；`ProtectKernelTunables` 按设计未启用以允许 sysfs 写（列为暴露项），另有 PrivateDevices/SystemCallFilter/RestrictAddressFamilies 等暴露项记录，未强行改分/未修改加固配置。
  - **CLI smoke**：help/version/status/doctor、dry-run（不改配置）、非法 pl 0/21、fan 101、unknown（exit2 JSON shape、不改配置）均符合；`tier balanced` 原子写 config 0644 + ExecReload SIGHUP → managed/heartbeat1/effective balanced/errors clean；`tier auto` 恢复后 config 与初始 hash `c2b9c0b1...` 完全一致、MainPID 未重启/NRestarts 0、doctor exit0。
  - **故障演练**：非法配置 SIGHUP → daemon 不崩溃，证据直接打印 state `phase=error`、`ownership=firmware`、`heartbeat_ok=false`、`last_error` 含 `invalid config: pl watts 0...`（未直接打印 hwmon heartbeat 读数；heartbeat 0 由 state/ownership/代码语义推断，不虚构直接读数）；恢复配置+reload 后 managed/errors clean/doctor exit0。正常 stop/start → stopped/firmware/heartbeat0/pwm1_enable3/curve cool，再 start 后 managed/doctor exit0。SIGKILL → journal 记录 03:05:41 KILL → 03:05:47 Scheduled restart（约 6s），脚本前后实测 wall 约 **8s**（19:05:41→19:05:49），NRestarts=1；因内核 watchdog 15s 未到，重启为 clean 接管 managed（未触发 watchdog 分支，实际已记录）。Watchdog 演练：SIGSTOP 后约 15–16s 内核 watchdog 交还 `{ownership=firmware, heartbeat=0, curve=cool, pwm1_enable=3, watchdog_timeouts 1, last_reason=watchdog}`；CONT 后 daemon 不自动抢回，state phase firmware/last_error 安全保持原因、doctor exit1（watchdog_timeouts/last_reason false）；显式 SIGHUP 后确认接管 managed/heartbeat1，历史 watchdog_timeouts=1/last_reason=watchdog 保留、doctor exit1（语义正确）。模块重载：stop→`rmmod panasonic_ec` exit0 无模块/sysfs→`modprobe panasonic-ec` exit0 后 hwmon8 重新出现、默认 firmware/errors 全 0/reason none、权限/`no_turbo` root:sv 0664 且 sv 写 access 通过→start 后 managed/errors clean/doctor exit0。
  - **执行异常**：故障 reload 与 CLI smoke 的辅助 shell 脚本各有一次输出行嵌套引号语法错误（均在前序产品操作成功后发生），已立即通过备份恢复/续跑完成验证并在对应证据中如实记录；无产品故障。
- **M4-6B Soak（实际）**：4 个 480s 段共 **elapsed 1994 s（33.2 min ≥1800 s）**，**384 样本**，0 alert；启动基线 epoch/UTC 为 1797966561/2026-12-22T19:09:21Z，结束 1797968555/2026-12-22T19:42:35Z；MainPID **436592 恒定**、NRestarts 前后 0→0、service 全程 active、phase managed/ownership managed/heartbeat_ok true、hwmon ownership managed/heartbeat1/errors 连续 0/0/0/0/die ok/last none、curve quiet/pl 17W/no_turbo 0；温度范围（m°C）：temp1 25250–26750、temp2 24250–25750、temp3 23150–25250、temp4 27750–29150、temp5 24250–25750；skin 24250–25750、vr 27750–29150、die 32000–37000；RAPL energy 首 106026948418 → 末 109410701658 µJ（Δ=3,383,753,240 µJ，约 1920s 采样跨度）；PID RSS 2908 kB 恒定、CPU 0.5% 恒定；config sha 全程 `c2b9c0b1...` 未变；journal/kernel 无新增 error/WARN/Oops/daemon reload failed；无临时脚本残留。**采样脚注**：段 3 个别样本 ISO 时间戳与 epoch 跨秒差约 1s（例 `seg=3 sample=5` ts=19:26:38 vs epoch=1797967597，对应 ISO 差 1s），采样间隔约 5s±1s；总 elapsed 以首末 epoch=1994s 计。
- **M4-6B Rollback/重装/最终短观察（实际）**：
  - **Rollback/purge**（`m4-6-rollback.txt`）：`disable --now sv.service` exit0 → inactive/disabled，state phase stopped、ownership firmware、heartbeat_ok=false、pwm1_enable3、curve cool、errors 0/0/die ok/none、无 sv 进程；`rmmod panasonic_ec` exit0、无 `/proc/modules`/sysfs（**rmmod 后无 sysfs/模块无法读回 handover/errors 状态；记录以 stop 后 state phase=stopped/ownership=firmware/heartbeat_ok=false + rmmod exit0/无残留/无 dmesg 异常为证，不声称读回**）；`dpkg --purge sv` exit0（postrm 曾提示 `/etc/sv` 保留随后 dpkg 清除 conffile，最终 `/etc/sv` absent）；`dpkg-query` 无包，`/usr/bin/sv`/unit/sysusers/tmpfiles/modules-load/udev/module/DKMS 源/`/run/sv`/sv 用户组全部 absent；旧 backup manifest OK、旧仓库/旧 deb 哈希未变、dmesg 无新 error/WARN/Oops。
  - **Reinstall**（`m4-6-reinstall.txt`）：同一 `m4-6-sv...deb` `dpkg -i` exit0；`sv` uid/gid 974、config sha 恢复官方默认 `c2b9c0b1...` 0644 root:root、payload 全装；postinst 未启动/加载；udev reload + cpu trigger + `modprobe` exit0 → hwmon8 默认 firmware/errors clean、写属性 0664 root:sv、`no_turbo` 0664 root:sv 且 sv 写 access exit0；`enable --now` exit0 → active/enabled，新 MainPID=`440540`（sv:sv，CapEff=0）、state managed/heartbeat1/errors clean/pl17/no_turbo0、doctor exit0、`systemd-analyze verify` exit0；journal/dmesg 无新增错误。
  - **最终短观察**（`m4-6-post-reinstall.txt`）：**184 s（≥180 s）、36 样本**、0 alert；MainPID 440540 恒定、NRestarts 0、active 全程、managed/ownership managed/heartbeat1/errors 全 0、config sha 默认未变、temps 合理、RAPL 首 109631829815→末 110004945864 µJ、RSS 2876–2884 kB、CPU 0.5–0.7%；`no_turbo` 0664 root:sv 且 sv 写 access 持续通过；无 `/tmp/m4-6-*` 残留；M4-6B 证据时点最终状态：**sv.service enabled+active、MainPID 440540 以 sv:sv 无 CAP 运行、phase managed、ownership managed、heartbeat1、errors 0/0/0/0/die ok/last none、doctor exit0 healthy、config 0644 root:root sha `c2b9c0b1...`、旧栈未恢复、git 工作树干净**（PID/运行时长历史证据值，当前以实时为准）。
- **M4-6 证据索引（ignored `ec/evidence/m4/`；旧证据未改；核对 22 个 `m4-6*` 现存且已列）**：`m4-6-precheck.txt`、`m4-6-deb.txt`、`m4-6-install.txt`、`m4-6-permissions.txt`、`m4-6-service.txt`、`m4-6-security.txt`、`m4-6-cli.txt`、`m4-6-fault-reload.txt`、`m4-6-fault-stop-start.txt`、`m4-6-fault-crash.txt`、`m4-6-fault-watchdog.txt`、`m4-6-module-reload.txt`、`m4-6-a-summary.txt`、`m4-6-soak.txt`、`m4-6-rollback.txt`、`m4-6-reinstall.txt`、`m4-6-post-reinstall.txt`、`m4-6-sv_0.1.0-1_amd64.deb`（sha=`dfb77afa...`）、`m4-6c-doc-commit.txt`、`m4-6-push.txt`（**M4-6C push 证据**，`26067bc`）、`m4-6d-doc-fix.txt`（含 M4-6D push 记录）、`m4-6e-doc-fix.txt`（M4-6E push 记录由 lead 推送后补记）；此前 M4-5 证据（`m4-5-*`）与 M4-4/M4-3 旧文件、旧 deb 均未改。
- **包内文档快照说明**：`packaging/README.md` 同时安装为 `/usr/share/doc/sv/README.md`，其内容是 **M4-5 构建时快照**；其中 “unverified/not executed/构建时点状态” 不代表 M4-6 当前状态，当前状态以本文件、`docs/daemon.md`、`docs/cli.md` 为准。M4-6D/E 均不重建 deb，以保持 `m4-6-sv_0.1.0-1_amd64.deb` sha=`dfb77afa...` 不变。
- **旧 README 能力对齐引用**：`/root/sv1/sv/README.md` 仅作只读参考（旧仓库未改）；能力保留/适配/刻意丢弃（连续 PI 环、skin trust、vendor 0xFF、旧 shell sentinel、EPP/platform_profile 杠杆等）见 `tests/behavior/decisions.md` 与 `docs/contract.md`，不照搬旧架构/命令/字段；M4 新栈以 systemd/daemon/CLI/权限-only udev/严格打包对齐必要能力（当前旧栈保持卸载不恢复）。
- **M4-6D 文档/残留收口（历史时点；提交 `fb6c934` 已推送）**：更新 `docs/daemon.md`、`docs/cli.md`、`docs/gates.md`、`docs/contract.md`、`docs/abi.md`、`docs/authorization.md`、`README.md` 当前状态与索引（`tasks/TASKS.md` 原样纳入）；低危表述修正见上（post-reinstall CPU 0.5–0.7%、SIGKILL journal 约 6s/脚本 wall 约 8s、fault-reload heartbeat 推断说明、soak 段 3 时间戳脚注、rmmod 不可读回说明）；清理 `/tmp/__pycache__/m4-6-soak*` 1 个与 `/tmp/sv-io-test-*` 19 个；证据 `m4-6d-doc-fix.txt`（commit `fb6c934` 已推送至 `origin/master`，远端以 `git ls-remote` 为准；push 记录已补记于该证据）。其快速复核指出 2 处文档残留（`docs/daemon.md` H1 过期、`docs/authorization.md` 历史快照“待 verifier”与当前 PASS 矛盾）与次要时点/推送措辞，无代码/功能/证据/活机缺陷，由 M4-6E 收口。
- **M4-6E 文档收口（历史已执行；提交 `916ff70` 已推送；最终 verifier PASS 接受 `916ff70`/M4-6E 文档收口）**：纯文档修订 M4-6D 快速复核指出的 2 处残留与次要时点/推送措辞（`docs/daemon.md` H1 与状态、`docs/authorization.md` 历史/当前分界、`README.md`/`docs/cli.md`/`docs/contract.md`/`docs/abi.md`/`docs/gates.md` 当前状态同步与推送措辞清理；`tasks/TASKS.md` 原样纳入）；证据 `m4-6e-doc-fix.txt`（已推送至 `origin/master`，远端以 `git ls-remote` 为准；push 记录已补记）；最终独立 verifier PASS 接受 `916ff70`/M4-6E 文档收口；保留全部未验证/carry-over，不改代码/系统/服务/历史证据。
- **未验证/残余风险（M4 保留 waiver/carry-over，逐项不宣称通过）**：M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS）；保留 waiver/carry-over：cold boot/重启后 udev/no_turbo 时序（**已由 M6D 56 cold boot 验证关闭，见 M6**）；真实高负载/长时热 soak（M6-3 尝试因 VR 51.25 °C 硬停止线提前停止，waiver 保留）；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（`ProtectKernelTunables` 按设计未启用等，不宣称完全强化）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。
- **M4 完整门禁判断**：M4-5 verifier PASS + M4-6A/6B 真机部署/权限/服务/CLI/security/故障/soak/rollback/reinstall/3min 观察均实际执行通过；**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS）；M4 里程碑按“通过 + 明确保留上述 waiver/carry-over（逐项不宣称通过）”收口**；M2/M3 维持未关（M3 G 跳过、M2 carry-over 保留）；M5 文档/报告收尾完成（无待 verifier），见下。

### M5 — 上游与可选托盘（文档/报告收尾完成；无待 verifier；M6 收口见下）

- **状态**：M5 文档/报告收尾完成：新增 `docs/upstream.md`（内核补丁提交通道整理/路径选项/提交清单/已知缺口；**未实际提交 upstream、未执行 upstream 账号或邮件流程**）、`docs/test-report.md`（2026-12-23 真机测试报告，初版为 M1–M4 摘要，M6E 已补 M6 收尾/冷启动报告并保留 M4 历史 48/0.1.0-1 快照标注）、M4 收口文档同步；可选 `sv-tray` 决定 **defer/not implemented**（理由：可选、不进入核心验收、避免新增 GUI/系统依赖与维护/安全面；保留为后续可选，不声称交付）；证据 `ec/evidence/m5/m5-completion.txt`；M5 无待 verifier（随 M6 最终收口一并复核）。
- **未执行/未验证（逐项不宣称通过）**：未实际发送 upstream patch/邮件、无 upstream 账号流程执行；未实现 `sv-tray`；M4 保留 waiver/carry-over 全部沿用（其中 cold boot/重启后 udev/no_turbo 时序已由 M6D 56 cold boot 验证关闭；其余保留：真实高负载/长时热 soak、M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）、M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）、RPM/Arch 仅静态检查未实际构建、security 暴露项（`ProtectKernelTunables` 按设计未启用等）、PPD/真实电源状态未验证、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M6-3/M6-4 新 waiver 保留，见 M6）；M2/M3 历史保留，不标完整通过。
- **证据**：`ec/evidence/m5/m5-completion.txt`（时间戳、改动/检查、旧仓库/旧证据哈希、只读活机状态；历史 push 记录按该证据保留）。

### M6 — 真机收尾验证、DKMS 重打包与最终收口（M6-1 PASS；M6B PASS；M6C/M6D PASS；M6-3 NOT MET；M6-4 PARTIAL；不宣称 M0–M6 全部完整通过）

- **状态/授权**：按 `docs/authorization.md §1–4` 长期授权与 §5 M6/M6B/M6C/M6D/M6E 记录（用户 2026-12-23 明确指令）执行；旧栈保持卸载/备份未改/未恢复；L2 独立 verifier 复核：M6B PASS、M6D PASS（M6-3/M6-4 保留 waivers）。
- **M6-1 PASS（acpi_call 启动残留清理）**：仅删除 `/etc/modules-load.d/acpi_call.conf`（备份 `ec/evidence/m6/acpi_call.conf.backup`，sha256 `8ac9c63a...`）；`acpi-call-dkms` 随后由用户 autoremove（未重装，未 rmmod）；旧栈保持卸载；恢复旧栈需另行重装 `acpi-call-dkms` 等（属后续授权项）。56 cold boot 确认 `acpi_call` 不加载、`/sys/module/acpi_call` 与 `/proc/acpi/call` 不存在、`/etc/modules-load.d/acpi_call.conf` 不存在。
- **M6-3 NOT MET（waiver 保留：30–60 min 满载 soak）**：8 逻辑核满载于 elapsed 185.3 s（2026-12-23T06:30:47+08:00）时 `temp4_input=51250 m°C`（VR 51.25 °C ≥ 51 °C 硬停止线），监控当拍立即 `systemctl stop sv-m6-soak.service` 并安全停载；未达 30–60 min / ≥340 样本目标；未改阈值/未硬撑。观察到的实际转移：`balanced→performance` @10 s、PL `17→20 W` @10 s、PL `20→19 W` @180 s；停载冷却后 `performance→balanced` @250 s、PL `19→17 W`，最终 managed/balanced/quiet/17 W/no_turbo=0/errors clean/doctor healthy；curve/no_turbo 未切换（未达切换线：skin max 39.05/VR max 51.25/die max 74.0 °C）；errors 全程 0/0/0/0/die_source=ok/last_reason=none，无新增 journal/kernel error/WARN/Oops/trip；样本 51 条（0–250 s），无负载/unit 残留。非代码缺陷。
- **M6-4 PARTIAL（waiver 保留：RTC 可控自唤醒等）**：真实 s2idle suspend/resume 已发生（kernel `PM: suspend entry` 06:32:42 → `PM: suspend exit` 06:38:35）；唤醒后停在 `FIRMWARE`：hwmon `ownership=firmware/heartbeat=0/pwm1_enable=3/curve=cool/pwm1=0/power1_cap=17000000/no_turbo=0`、`panasonic_errors` 0/0/0/0/die_source=ok/`last_reason=resume`，daemon 不自动抢回（state 冻结快照 `phase=firmware`/`last_error` 含 `last_reason=suspend`，与 sysfs `resume` 语义差异如实记录）；显式 `systemctl reload sv`（SIGHUP，非 restart）后恢复 managed/heartbeat=1/state managed/errors clean/doctor healthy 并稳定（MainPID 440540/NRestarts=0 不变）。**RTC 可控自唤醒未验证**：alarm +45 s 读回有效，但 `systemctl suspend` 立即返回，脚本同秒清 wakealarm，实际睡眠约 353 s、唤醒源未明确，`/proc/driver/rtc` 显示 alarm_IRQ=no；另观察 AC/online 1→0 变化（非执行者修改），恢复后按电池策略 `power-saver/10W/no_turbo=1`（后用户插回 AC，策略回到 `balanced/17W/no_turbo=0`）。记录偏差，不标完整通过。
- **M6B PASS（独立 verifier PASS；M6B 历史时点，当时 48/56 均存在）**：`sv 0.1.0-2`（`Depends: systemd, dkms`）；postinst 幂等注册 DKMS `panasonic-ec/0.1.0` 并对当前内核 build/install、缺工具/头/源码失败即报错；新增 `prerm`/`postrm` 清理；移除静态模块，仅 DKMS 源（`/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}`）；当时（M6B）48 模块 `/lib/modules/7.0.0-48-generic/updates/dkms/panasonic-ec.ko.zst` sha256 `5f5ba5d1...5310`（解压 `cb8c0124...`），56 模块 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst` sha256 `64cbf0d6...c17c`（解压 `21fc3a62...8c67`），vermagic 分别为对应内核（48 后于 2026-12-23 07:59 被用户 purge；当前仅 56 installed、无 48 备用）；新 deb `ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` sha256 `d4cb6b980af7763a7363fd19dac5a3deab803502e2ea262018f4a66b53f170b9`，安装/升级/幂等验证通过；`bash scripts/m4-offline-check.sh`（M6B 时点，内核 48）→ exit 0 `M4 OFFLINE CHECK: OK`；RPM/Arch 仅静态检查（未实际构建）。**已知限制**：Arch `sv.install` `post_remove` / RPM `%postun` 在包文件删除后执行 DKMS 清理，卸载顺序未实际演练（M6E 未修改，静态骨架非实际构建）。
- **M6C/M6D PASS（独立 verifier PASS；M6C/M6D 历史时点，当时 48 仍备用；cold boot 时序 waiver 关闭）**：M6C 于 2026-12-23 07:19:22 CST 预检 PASS 后执行 `shutdown -r +3` 延迟调度重启（计划 07:22:22 CST；`shutdown -c` 可取消；调度至核验 boot_id `db1ccf48-...` 未变、尚未重启；证据 `m6c-*`）。M6D 真实 cold boot 进入 `7.0.0-56-generic`（`BOOT_IMAGE=/boot/vmlinuz-7.0.0-56-generic`），新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`（旧 `db1ccf48-4114-4119-a293-1ceee1311d9e`）；`journal`: `systemd-modules-load` 07:22:50 `Inserted module 'panasonic_ec'` 早于 `sv.service` 07:22:52 启动；PID 848 `sv:sv`（UID/GID 974）无 CAP、`NRestarts=0`、cgroup `/system.slice/sv.service`；`managed`/`heartbeat=1`/errors 0/0/0/0/`die_source=ok`/`last_reason=none`、doctor exit0 healthy；hwmon6 写属性（含 `no_turbo`）`0664 root:sv`、读属性 `0444 root:sv`、`sv` 组写测试 rc0；初始 AC=0 电池策略 `power-saver/10W/no_turbo=1/quiet`，插回 AC 后实时 `balanced/17W/no_turbo=0/on_battery=false`（只读观察）；`acpi_call` 未加载/`/proc/acpi/call` 不存在；**当时（M6C/M6D 历史时点）** 48 内核/headers 保留为 Advanced 备用并均 installed、DKMS 48/56 installed 未卸载（后于 2026-12-23 07:59 被用户 purge 48 内核/headers；当前仅 56 installed、无 48 备用，未重装任何内核）。**关闭 cold boot/重启后 udev/no_turbo 时序 waiver**。保留观察/风险：本地 MOK key 未 enrolled、Secure Boot disabled/Setup Mode → 加载日志 `panasonic_ec: loading out-of-tree module taints kernel`/`module verification failed...`（另有 `die thermal source unavailable; using EC skin/VR` 启动早期 warning 后 `die_source=ok`）；`systemd-modules-load` 早期日志缺 `_SYSTEMD_UNIT` 字段（`-t`/`_PID=354` 可见）；无关 `ucsi_acpi PPM init failed` 等日志；`/usr/bin/svlc` 为 vlc-plugin-skins2 系统文件、非旧栈残留。
- **M6E 最终文档收口与提交推送**：按本轮契约同步 `docs/gates.md`/`docs/test-report.md`/`docs/upstream.md`/`packaging/README.md`/`README.md`/`docs/contract.md`/`docs/abi.md`/`docs/daemon.md`/`docs/cli.md`/`docs/authorization.md §5`/`design.md`（最小澄清）并原样纳入 `tasks/TASKS.md`；不改变代码/模块/用户态/服务/systemd/udev/打包 deb 逻辑/系统状态/旧证据/旧仓库；提交与推送结果见 `ec/evidence/m6/m6e-final-commit.txt`。**M6 不写为 M0–M6 全部完整通过**；M6-3/M6-4 waivers 与 M2/M3/M4 历史 waiver/carry-over（除已关闭的 cold boot 时序）保留；M5 文档完成/`sv-tray` defer/未提交 upstream；M6E 不重建 deb，已安装 `/usr/share/doc/sv/README.md` 为 M6B 构建时快照，以 repo 文档为准。
- **M6F 纯文档收口（2026-12-23；不改证据/系统/代码/打包）**：用户于 2026-12-23 07:59（M6D cold boot 之后）purge `linux-image-7.0.0-48-generic`/`linux-headers-7.0.0-48-generic`；只读核实当前：仅 `7.0.0-56-generic`（`/lib/modules` 仅 56 目录）、`dkms status` 仅 `panasonic-ec/0.1.0, 7.0.0-56-generic, x86_64: installed`、GRUB `GRUB_DEFAULT=0`/`grub.cfg` 仅 56 菜单（无 48 备用）、`sv 0.1.0-2` enabled+active PID 848 `sv:sv` 无 CAP/NRestarts=0、managed/balanced/17 W/no_turbo=0/quiet/errors clean/doctor healthy、AC online=1/BAT1 Full/100、hwmon6、`acpi_call` 不加载/`/proc/acpi/call` 不存在；同步 `README.md`/`docs/*`/`packaging/README.md` 当前 56-only 状态与 M4/M6B/M6D 历史 48 时点标注，修复 verifier 残留（M5 无待 verifier、M6B/M4-5 历史指针、`docs/daemon.md` cold boot waiver 列表、`docs/test-report.md` M4/M5 历史快照标注）；`tasks/TASKS.md` 由 lead 更新后原样纳入；不创建/修改证据（`ec/evidence/m6/` 保持递归 49 文件）；M6-3/M6-4 与其余 waivers 保留，不宣称 M0–M6 全部完整通过。
- **证据**：`ec/evidence/m6/`：`m6-baseline.txt`、`m6-1-acpi-call-cleanup.txt`、`m6-2-cold-boot-plan.txt`、`acpi_call.conf.backup`、`m6-3-soak-samples.tsv`、`m6-3-soak-samples.jsonl`、`m6-3-soak-summary.txt`、`m6-3-soak-summary.json`、`m6-3-soak-trigger.txt`、`m6-3-soak-journal.txt`、`m6-4-suspend-resume.txt`、`m6-4-journal-k.txt`、`m6-4-journal-sv.txt`、`m6-4-journal-systemd.txt`、`m6-summary.txt`、`m6-git-check.txt`、`m6b-baseline.txt`、`m6b-cold-boot-plan-56.txt`、`m6b-deb-inspect.txt`、`m6b-dkms-status.txt`、`m6b-git-check.txt`、`m6b-grub-backup/`（`manifest.sha256`、`manifest.list`、`originals/`、`temp48-boot-grub.cfg`、`temp48-etc-default-grub`）、`m6b-grub-boot.txt`、`m6b-idempotent-reinstall.txt`、`m6b-install.txt`、`m6b-modinfo-48.txt`、`m6b-modinfo-56.txt`、`m6b-module-files.txt`、`m6b-offline-check.log`、`m6b-packages.txt`、`m6b-packaging-diff.txt`、`m6b-service-final.txt`、`m6b-sv_0.1.0-2_amd64.deb`、`m6c-pre-reboot.txt`、`m6c-reboot-scheduled.txt`、`m6d-coldboot-56.txt`、`m6d-journal-k.txt`、`m6d-journal-modules-load.txt`、`m6d-journal-sv.txt`、`m6e-final-commit.txt`（M6E 新增；M6F 未改证据；目录当前递归 49 文件，含 `m6b-grub-backup/originals/` 下 6 个原始备份文件）。

## 4. 证据目录

- `/root/sv-next/ec/evidence/m0/git-diff-check.txt`
- `/root/sv-next/ec/evidence/m0/corpus-validation.txt`
- `/root/sv-next/ec/evidence/m0/contract-check.txt`
- `/root/sv-next/ec/evidence/m0/decisions-coverage-check.txt`
- `/root/sv-next/ec/evidence/m0/preflight.txt`
- `/root/sv-next/ec/evidence/m0/old-repo-check.txt`
- `/root/sv-next/ec/evidence/m0/preflight-script-scan.txt`
- `/root/sv-next/ec/evidence/m0/allowed-paths-check.txt`
- `/root/sv-next/ec/evidence/m1/ec88-aml-check.txt`
- `/root/sv-next/ec/evidence/m1/decision-checks.txt`
- `/root/sv-next/ec/evidence/m1/env.txt`
- `/root/sv-next/ec/evidence/m1/build.log`
- `/root/sv-next/ec/evidence/m1/modinfo.txt`
- `/root/sv-next/ec/evidence/m1/selftest.txt`
- `/root/sv-next/ec/evidence/m1/static-checks.txt`
- `/root/sv-next/ec/evidence/m1/udev-verify.txt`
- `/root/sv-next/ec/evidence/m1/offline-check.log`
- `/root/sv-next/ec/evidence/m1/sha256sum.txt`
- `/root/sv-next/ec/evidence/m1/git-check.txt`
- `/root/sv-next/ec/evidence/m1/m1-3-check.txt`
- `/root/sv-next/ec/evidence/m1/m1-4-check.txt`
- `/root/sv-next/ec/evidence/m1/m1-6-check.txt`
- `/root/sv-next/ec/evidence/m1/real-load-precheck.txt`
- `/root/sv-next/ec/evidence/m1/real-load-insmod.txt`
- `/root/sv-next/ec/evidence/m1/real-load-attrs.txt`
- `/root/sv-next/ec/evidence/m1/real-load-temp-compare.txt`
- `/root/sv-next/ec/evidence/m1/real-load-rmmod.txt`
- `/root/sv-next/ec/evidence/m1/real-load-git-check.txt`
- `/root/sv-next/ec/evidence/m1/real-load-offline-check.txt`
- `/root/sv-next/ec/evidence/m1/real-load-commit-check.txt`
- `/root/sv-next/ec/evidence/m1/real-load-sha256sum.txt`
- `/root/sv-next/ec/evidence/m1/m1-7-fix-diff.txt`
- `/root/sv-next/ec/evidence/m1/m1-7-fix-offline-check.txt`
- `/root/sv-next/ec/evidence/m1/m1-7-fix-sha256sum.txt`
- `/root/sv-next/ec/evidence/m1/m1-7-fix-modinfo.txt`
- `/root/sv-next/ec/evidence/m1/m1-7-fix-git-check.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-precheck.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-insmod.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-attrs.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-temp-compare.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-zero-write-audit.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-rmmod.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-git-check.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-offline-check.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-commit-check.txt`
- `/root/sv-next/ec/evidence/m1/real-retry-sha256sum.txt`
- `/root/sv-next/ec/evidence/m1/external-sv-off-note.txt`
- `/root/sv-next/ec/evidence/m2/step1-autostart-off.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-inventory.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-backup-log.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/BACKUP-README.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/manifest.sha256`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/old-sv-files.tar`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/root/`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/accounts/`
- `/root/sv-next/ec/evidence/m2/old-sv-backup/dpkg_status.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-uninstall.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-uninstall-verify.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-udev-ac-check.txt`
- `/root/sv-next/ec/evidence/m2/old-sv-git-check.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-env.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-build.log`
- `/root/sv-next/ec/evidence/m2/m2-offline-modinfo.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-selftest.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-static.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-udev-verify.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-check.log`
- `/root/sv-next/ec/evidence/m2/m2-offline-sha256sum.txt`
- `/root/sv-next/ec/evidence/m2/m2-offline-git-check.txt`
- `/root/sv-next/ec/evidence/m2/m2-real-write-authorization.txt`
- `/root/sv-next/ec/evidence/m2/standing-authorization.txt`
- `/root/sv-next/ec/evidence/m2/m2-3-doc-fix-check.txt`
- `/root/sv-next/ec/evidence/m2/real-write-precheck.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step0-locked.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step1-managed.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step2-curve.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step3-pwm.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step4-pl.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step4-rapl.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step5-handback.txt`
- `/root/sv-next/ec/evidence/m2/real-write-step6-rmmod.txt`
- `/root/sv-next/ec/evidence/m2/real-write-summary.txt`
- `/root/sv-next/ec/evidence/m2/real-write-git-check.txt`
- `/root/sv-next/ec/evidence/m2/m2-4c-doc-fix.txt`
- `/root/sv-next/ec/evidence/m2/m2-5-cleanup.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-env.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-build.log`
- `/root/sv-next/ec/evidence/m3/m3-offline-modinfo.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-selftest.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-static.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-udev-verify.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-check.log`
- `/root/sv-next/ec/evidence/m3/m3-offline-sha256sum.txt`
- `/root/sv-next/ec/evidence/m3/m3-offline-git-check.txt`
- `/root/sv-next/ec/evidence/m3/real-precheck.txt`
- `/root/sv-next/ec/evidence/m3/real-stepA-default.txt`
- `/root/sv-next/ec/evidence/m3/real-stepB-params-heartbeat.txt`
- `/root/sv-next/ec/evidence/m3/real-stepC-watchdog.txt`
- `/root/sv-next/ec/evidence/m3/real-stepE-thermal.txt`
- `/root/sv-next/ec/evidence/m3/real-stepF-reload.txt`
- `/root/sv-next/ec/evidence/m3/real-suspend-resume.txt`
- `/root/sv-next/ec/evidence/m3/real-aml-fail.txt`
- `/root/sv-next/ec/evidence/m3/real-over-temp.txt`
- `/root/sv-next/ec/evidence/m3/real-reboot-notify.txt`
- `/root/sv-next/ec/evidence/m3/real-drill-summary.txt`
- `/root/sv-next/ec/evidence/m3/real-drill-git-check.txt`
- `/root/sv-next/ec/evidence/m5/m5-completion.txt`
- `/root/sv-next/ec/evidence/m6/acpi_call.conf.backup`
- `/root/sv-next/ec/evidence/m6/m6-1-acpi-call-cleanup.txt`
- `/root/sv-next/ec/evidence/m6/m6-2-cold-boot-plan.txt`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-journal.txt`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-samples.jsonl`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-samples.tsv`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-summary.json`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-summary.txt`
- `/root/sv-next/ec/evidence/m6/m6-3-soak-trigger.txt`
- `/root/sv-next/ec/evidence/m6/m6-4-journal-k.txt`
- `/root/sv-next/ec/evidence/m6/m6-4-journal-sv.txt`
- `/root/sv-next/ec/evidence/m6/m6-4-journal-systemd.txt`
- `/root/sv-next/ec/evidence/m6/m6-4-suspend-resume.txt`
- `/root/sv-next/ec/evidence/m6/m6-baseline.txt`
- `/root/sv-next/ec/evidence/m6/m6-git-check.txt`
- `/root/sv-next/ec/evidence/m6/m6-summary.txt`
- `/root/sv-next/ec/evidence/m6/m6b-baseline.txt`
- `/root/sv-next/ec/evidence/m6/m6b-cold-boot-plan-56.txt`
- `/root/sv-next/ec/evidence/m6/m6b-deb-inspect.txt`
- `/root/sv-next/ec/evidence/m6/m6b-dkms-status.txt`
- `/root/sv-next/ec/evidence/m6/m6b-git-check.txt`
- `/root/sv-next/ec/evidence/m6/m6b-grub-backup/manifest.list`
- `/root/sv-next/ec/evidence/m6/m6b-grub-backup/manifest.sha256`
- `/root/sv-next/ec/evidence/m6/m6b-grub-backup/originals/`（目录：原始 GRUB 配置备份）
- `/root/sv-next/ec/evidence/m6/m6b-grub-backup/temp48-boot-grub.cfg`
- `/root/sv-next/ec/evidence/m6/m6b-grub-backup/temp48-etc-default-grub`
- `/root/sv-next/ec/evidence/m6/m6b-grub-boot.txt`
- `/root/sv-next/ec/evidence/m6/m6b-idempotent-reinstall.txt`
- `/root/sv-next/ec/evidence/m6/m6b-install.txt`
- `/root/sv-next/ec/evidence/m6/m6b-modinfo-48.txt`
- `/root/sv-next/ec/evidence/m6/m6b-modinfo-56.txt`
- `/root/sv-next/ec/evidence/m6/m6b-module-files.txt`
- `/root/sv-next/ec/evidence/m6/m6b-offline-check.log`
- `/root/sv-next/ec/evidence/m6/m6b-packages.txt`
- `/root/sv-next/ec/evidence/m6/m6b-packaging-diff.txt`
- `/root/sv-next/ec/evidence/m6/m6b-service-final.txt`
- `/root/sv-next/ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb`
- `/root/sv-next/ec/evidence/m6/m6c-pre-reboot.txt`
- `/root/sv-next/ec/evidence/m6/m6c-reboot-scheduled.txt`
- `/root/sv-next/ec/evidence/m6/m6d-coldboot-56.txt`
- `/root/sv-next/ec/evidence/m6/m6d-journal-k.txt`
- `/root/sv-next/ec/evidence/m6/m6d-journal-modules-load.txt`
- `/root/sv-next/ec/evidence/m6/m6d-journal-sv.txt`
- `/root/sv-next/ec/evidence/m6/m6e-final-commit.txt`

（证据目录被 `.gitignore` 的 `ec/evidence/` 忽略，不进入 commit。）
