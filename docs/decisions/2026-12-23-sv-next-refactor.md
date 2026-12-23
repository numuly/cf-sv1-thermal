# 2026-12-23 用户决策记录：sv-next 保留/补齐旧功能

> 日期：2026-12-23；性质：用户最新决策的记录，**覆盖此前相关结论**（历史文档/证据/提交不改写，仅由本文件标注 superseded）。
> 实施主体：`/root/sv-next`（基线 commit `bfe94d9505910984fb8b48f1f9cf61ed1046b9e5`；当前已验栈 `panasonic_ec` + `sv 0.1.0-2`，kernel `7.0.0-56-generic`；旧栈未恢复、`acpi-call-dkms` 未重装、7.0.0-48 已 purge、仅 56、无 48 备用）。
> 只读来源：`/root/sv1/sv`（HEAD `4b517f6f6940b42837d98bcc883149b852dac50e`），不改不运行。
> 固化契约：`tasks/TASKS.md` 顶部 P0 契约（lead 维护，含冻结 ABI 规格）。实施计划：`docs/refactor-plan.md`（本轮重写）。
> 本记录为纯文档决策，不改代码/测试/脚本/内核/打包/系统/服务/配置/证据/旧仓库，也不把 planned ABI 写成已实现。

## 1. 用户 2026-12-23 决策（逐条）

1. **实施主体改为 `/root/sv-next`**：在已验的 sv-next 安全底盘上保留/补齐旧功能；`/root/sv1/sv`（`4b517f6f6940b42837d98bcc883149b852dac50e`）只作为只读参考来源（行为/常量/测试/仿真/归档证据），不修改、不运行、不恢复旧栈；`docs/refactor-plan.md` 据此整体重写为 sv-next 主体计划。
2. **本轮不授权恢复旧栈、不重装 `acpi-call-dkms`、不卸载当前实测栈、不额外安装内核/包**；先使用旧仓库测试/仿真/归档证据 + sv-next 既有证据做**弱基线**并明确标注限制；后续 **live A/B 需单独授权**，内核升级/额外内核、恢复旧栈、重装 `acpi-call-dkms` 也均需单独授权。
3. **保留全部旧功能，仅 `sv-tray` 不要**：保留自动调度（自动档 10/60/5/60、全核忙进/任一核闲出、电池强制省电、缺遥测保持、手动优先）、PL 包络 10/17/20 与双值 17/20、连续 PI 风扇全部机制（Kp/Ki/bleed/idle gate/kick/boot grace/拒绝退避/3 次回退）、cool/quiet 曲线、skin-trust 投票、vendor 0xFF/staging、turbo guard、启动/恢复重断言、全部 CLI/交互菜单/`overview --follow`/doctor ~17 项/EPP+`no_turbo`/Deb-RPM-Arch 打包/升级回滚/`/var/lib/sv` 意图文件/配置迁移；**`sv-tray` 是唯一明确不保留项**。行数上限仅作计划目标/监控指标，**非安全/验收硬门禁**；不得为压行数删功能或降低安全阈值/保护。
4. **允许新模块受控 ABI（planned/未实现，P0 冻结）**：
   - PL1/PL2 双值：新增 `panasonic_pl1_w`/`panasonic_pl2_w`（保留旧 `power1_cap` 兼容语义）；
   - vendor 0xFF：新增 `panasonic_vendor_perf`（受控 `on`/`off`，不暴露裸 `0xFF`/`SEPL(0)`；退出/失败/心跳/临界/suspend/resume/reboot/rmmod 全部 fail-safe 离开 0xFF）；
   - EPP/`no_turbo`：**不扩模块 ABI**；daemon 经 udev 权限直接写（EPP 仅新增权限规则），保留旧 `epp_for`/AC 边沿语义；不写 `platform_profile`，PPD 只读；
   - 属性名/语义/权限/序列在 P0 冻结（见 `tasks/TASKS.md` P0 契约 §3 与本记录 §3），P1 规划 host/静态/离线测试；实现/文档改写必须另行契约/授权、通过独立 verifier，且不得修改 `docs/abi.md` 已验证事实。
5. **过渡回退与包版本**：保留当前 `sv 0.1.0-2` + `panasonic-ec/0.1.0` + `ec/evidence/m6` 作为过渡回退；新包名保持 `sv`，新版本计划 `0.2.0-1`，DKMS 源计划 `panasonic-ec/0.2.0`（均为 planned）；实现阶段必须覆盖 `0.1.0-2 → 0.2.0-1` 升级/回退并避免重复/歧义模块；旧栈不恢复。

## 2. Superseded 清单（覆盖旧结论；历史记录不改写）

| 旧决策位置 | 旧结论 | 新结论（2026-12-23） | 生效范围 |
|---|---|---|---|
| `design.md §1` 目标第 6 条、`§5` 预算行、`§7`（行数硬上限/超预算必须回设计评审） | 内核 C ≤1500 / Rust 生产 ≤2500 / 含测试 ≤6000 为“预算硬约束”，超预算回设计评审 | **仅计划目标/监控指标，非安全/验收硬门禁**；不得为压行数删功能或降低安全阈值/保护；超目标只报告并评估 | `design.md` 相关行已加最小 superseded 注；`docs/refactor-plan.md` 以计划目标表述 |
| `design.md §1` 非目标 EPP 条目、`§7` #6（“EPP 留给内核/PPD，本项目管理器不重复实现/不做 EPP 管理”） | EPP 非目标，不实现 EPP 管理 | **EPP 恢复为保留功能**：daemon 经 udev 权限直接写 `cpufreq/energy_performance_preference`（仅权限规则，无值写/脚本/服务/root helper），保留旧 `epp_for`/AC 边沿语义；仍**不写 `platform_profile`**、不替代 PPD、不竞争 PPD 所有权；仍不做多机型、不伪造 RPM | `design.md` 相关行已加最小 superseded 注；`docs/decisions` + `docs/refactor-plan.md` |
| `tests/behavior/decisions.md` 顶部说明与 §A/§B（连续 PI 风扇/idle gate、skin trust voting、vendor 0xFF/staging、EPP/platform_profile 管理的“丢弃”；`load-step`/`vendor-refusal` trace 丢弃；`unit-policy-lever` 等丢弃；trace 适配中的丢弃表述） | 上述行为按旧 `design.md` 丢弃；旧 trace/corpus expected 仅历史留档 | **上述行为全部保留为功能（除 `sv-tray` 外不裁剪）**；其中 **EPP 恢复保留（daemon 经 udev 权限直接写）；`platform_profile`/PPD 仍只读、不写 `platform_profile`、不竞争 PPD 所有权**；旧表保留为 M0 历史记录不改写；旧 trace/corpus expected **仅作参考**，不直接作为新 ABI 验收（含旧内部动作/文案） | 文件顶部已加 superseded 指注；后续实现阶段按新功能矩阵/分拣方法产出对应测试 |
| `docs/contract.md §9.1` “旧行为去留”行、`tests/behavior/decisions.md` 旧丢弃行 | 连续 PI fan、skin trust voting、vendor 0xFF/perf staging、旧 shell 哨兵等丢弃 | 同上：除 `sv-tray` 外旧功能保留（旧 shell 哨兵属架构内部件不迁移）；`docs/abi.md` 已验证事实不变，新 ABI（PL 双值、受控 `vendor_perf`）为 **planned/未实现**，见 P0 契约 §3 | `docs/contract.md §9.1` 后已加最小 superseded 指注；`docs/abi.md` 未改 |
| 旧 `docs/refactor-plan.md` 草案及先前假设（“改造旧仓库为主体”“必须 live A/B 才能推进”“旧栈可作为 live 基线”） | 以旧仓库为主体改造；依赖旧栈 live 基线/live A/B；可能裁剪功能或删除旧栈 | **实施主体 `/root/sv-next`**；旧仓库只读来源；**无 live A/B（弱基线 + 限制，后续 live A/B 单独授权）**；旧栈保持卸载不恢复（恢复/重装 `acpi-call-dkms` 需单独授权）；保留除 `sv-tray` 外全部旧功能 | 旧草案已整体重写；本记录为覆盖依据 |

> **EPP 与 `platform_profile` 区分（2026-12-23 指注澄清）**：**EPP 恢复保留**（daemon 经 udev 仅权限规则直接写 `cpufreq/energy_performance_preference`）；**`platform_profile`/PPD 仍只读、不写 `platform_profile`、不竞争 PPD 所有权**；不是“EPP/platform_profile 管理均恢复保留”。旧表与旧 trace/corpus 作为 M0 历史记录参考保留不改写。

## 3. 保留项 / 不保留项 / 不变事实

**保留（全部旧功能，除 `sv-tray`）**：
- 自动调度：自动档 10/60/5/60、全核忙进/任一核闲出、电池强制省电、缺遥测保持、手动优先；
- PL：包络 10/17/20、双值 17/20（PL1=min(w,17)、PL2=w）、步进/回差/皮肤背板/电池 10 W/地板 3 W；
- 风扇：连续 PI 全部机制（Kp=6/Ki=20/bleed=500/deadband=1/rate=5/die term/idle gate 7-10 W/30-5 s/kick 30%/boot grace 60 s/拒绝退避 60 s/连续 3 次回退 cool/duty 0 释放）与 cool/quiet 曲线、手动 1–100% `_FSL`；
- 判定/安全：skin-trust 投票、vendor 0xFF/staging、turbo guard、启动/恢复重断言（bootstrap 45/180、reassert 300/1800、gap reset 30、BOOTTIME/MONOTONIC resume 检测、漂移重断言）；
- 用户可见：全部 CLI 命令与交互菜单、`overview --follow`、doctor 适用检查（~17 项语义）、EPP + `no_turbo` 输出与控制、Deb/RPM/Arch 打包、升级/回滚、`/var/lib/sv` 意图文件、旧配置迁移。

**不保留/不迁移**：
- **`sv-tray`（唯一明确不保留的旧功能）**；
- 旧架构内部件不迁移、不重新引入：`acpi_call`/`/proc/acpi/call`、root `sv-hw` 执行器、自定义 `/run/sv/control.sock`/JSON IPC（`sv-ipc`/`sv-client::rpc`）、root shell 哨兵/`sv-epp.sh` 运行时 Bash/Python、`--python` 旧回滚实现、旧多文件内部状态协议（`/run/sv-sentinel/*`）；
- 旧栈不恢复。

**不改变的已确认硬件/安全事实**：
- 新内核临界保护仍为 skin ≥43 °C / VR ≥52 °C / die ≥90 °C，连续 3 次（1 s 采样），不放宽；
- PL 仅整数 3..20 W，EPLT=`0x0A`，永久拒绝 `0x00`/`0xFF`；
- 曲线仅 cool/quiet；`_FSL` 仅 0 或 1..100；
- DMI 白名单仅 `CFSV1*` fail-closed；
- 单一 EC 写者、先读后写、fail-safe 方向（失败回固件/更凉）。

## 4. 引用文件与不改动声明

- 实施计划：`docs/refactor-plan.md`（本轮整体重写）
- 冻结契约与 ABI 规格：`tasks/TASKS.md` 顶部 P0 契约（lead 维护；executor 未改其内容）
- 已验证 ABI：`docs/abi.md`（**不变**，只记录已验证实装事实；新 ABI 标 planned）
- 硬件契约/旧阈值：`docs/contract.md`（§9.1 仅加 superseded 指注）
- 里程碑门禁/测试报告：`docs/gates.md`、`docs/test-report.md`
- 历史行为决策：`tests/behavior/decisions.md`（顶部加 superseded 指注，M0 历史保留）
- 本记录**不修改**任何历史证据（`ec/evidence/**`）、代码、测试、脚本、内核、打包、systemd/udev、系统服务/配置/GRUB/包/内核与 `/root/sv1/**`。
- 后续实现/真机验证/打包/回滚分别需要独立契约与授权；`docs/authorization.md` 长期授权不自动覆盖本轮明确禁止的操作，也不自动授权 live A/B、内核升级/额外内核、恢复旧栈或重装 `acpi-call-dkms`。
