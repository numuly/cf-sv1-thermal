# sv-next 长期授权记录

> 记录日期：2026-12-22（用户授权原话按时间保留；本文件由 lead 维护，只记录授权，不改变技术安全基线）。
> 适用项目：`/root/sv-next`（CF-SV1 散热/功耗治理重做，sv-next）。

## 1. 用户授权原话（2026-12-22）

用户已在不同轮次明确给出以下原话（保留引号原文）：

- “以后不要问我，默认都是给你全权执行”
- “我先允许了真机写 ec”
- “把能改的规则都改改顺，以后不要来一直问我了。”

## 2. 授权覆盖范围

- 按 `design.md` 第 6 节里程碑顺序自主推进 sv-next 项目 M0–M5（契约、实现、验证、文档、证据、部署与回滚）。
- 授权覆盖真机写 EC、加载写路径内核模块、旧 `sv` 栈停用或改动、真机部署与回滚，以及完成相应验证、证据与提交所需的项目内操作。
- 授权持续有效，直至用户明确撤销或收窄授权范围。
- 里程碑通过独立验收并向用户汇报后，直接进入下一里程碑，不等额外许可。

## 3. 技术安全边界（不变）

本长期授权不绕过 `design.md` 的安全模型与技术硬约束：

- 单一 EC 写者；写入前确认旧栈已按契约停用/无并发写者；先读后写。
- DMI 白名单、阈值/钳位/校验、PL/EPLT/曲线/`_FSL` 范围、M1/M2 `allow_writes` 历史锁定与 M3 默认写路径（默认 `FIRMWARE`、显式 `MANAGED` 才能普通控制写、心跳/临界/失败交还；交还命令见 ABI）、失败即交还固件（fail-safe）、错误计数与证据纪律均按 `design.md`、`docs/contract.md`、`docs/abi.md` 与 `docs/gates.md` 执行。
- 旧栈停用、真机部署/回滚仍须契约写明授权来源（引用本文件）、旧栈停用步骤、回滚步骤、逐项测试与证据路径；保留 L2 独立 verifier 验收、安全复核与证据纪律，不得以 lead/executor 结论替代独立 verifier。
- 禁止绕过安全门禁、禁止裸 EC 端口/任意 AML/`acpi_call`/`/proc/acpi/call`、禁止 PL `0x00`/`0xFF`、禁止修改 `/root/sv1/**` 等既有红线；不得删除或掩盖失败证据。

## 4. 与 `design.md §9` 的关系

- `design.md §9` 要求的“操作者授权”由本长期授权记录满足；`design.md` 中“首个任务只做 M0”属于项目历史起始描述，不限制按里程碑顺序继续推进；`design.md` 的技术基线不因本文件改变。
- 仅当出现以下情形时才停止并向用户发问：用户明确要求裁决；出现超出长期授权范围的不可逆/破坏性风险；或用户明确撤销/收窄授权。
- 其余里程碑推进、真机写 EC/加载写路径模块/旧栈停用或改动/部署回滚，在契约写明授权来源（引用本文件）、旧栈停用步骤、回滚步骤、逐项测试与证据路径后直接执行，不再逐项/逐轮向用户请示；L2 独立 verifier 复核仍为前置门禁（见下）。

## 5. 当前状态（M2/M3 历史快照 + M4 最终收口 + M5 收尾 + M6 收口）

- **历史快照（2026-12-22 早期，离线/文档阶段；后由 M2-4A 实测与 M2-4C 文档更新）**：
  - M2 真机写 EC **已由用户预先授权**（原话“我先允许了真机写 ec”；另见“以后不要问我，默认都是给你全权执行”“把能改的规则都改改顺，以后不要来一直问我了。”）。
  - M2-1 离线实现与离线门禁已完成，commit `86cf40fb2165b4ca1f8df1a5760a2132e1b068db`；当时**仍须经独立 verifier 复核通过后**才进入 M2 真机写入阶段。
  - 截至当时记录：M2 真机写 EC **尚未执行/未验证**，不得标记 M2 真机通过；当时处于离线/文档阶段，加载模块、写 EC、ACPI/AML 调用等真机操作仍未执行。
- **M2 当前状态（M2-5 更新，历史保留）**：
  - M2-1/M2-2/M2-3 已获独立 verifier 快速复核 PASS（用户确认接受 `86cf40f`+`d3dd9ac`+`40a85b0`）。
  - M2-4A 真机写 EC 步骤 0–6 已于 2026-12-22 按本授权执行并全部通过（模块 sha256=`12702a9ce2c4292646b9c9fdfc434aa02a1bf1784470b47c662e6bd6943173da`；证据 `ec/evidence/m2/real-write-summary.txt` 与 `real-write-*.txt`；全程 errors 0/0、无 fail-safe、最终无模块/无 sysfs、旧 `sv` 无残留）。
  - M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）。
  - 观察项：20W 实测 14.66970 W（额外 20W 15.34506 W）低于旧参考 17.01 W，但仍在约定 `[12.76,21.26] W` 容差内；quiet/cool 短窗热惯性下热差有限，无 RPM/`0x79` 读回，不声称读回/RPM。
  - M2 完整门禁仍未全关：`design.md §6 M2` 旧栈恢复演练未执行（按 M2 契约默认不恢复旧栈）；suspend/resume 归 M3/未执行；其余 M2 硬件验证项保持未验证；不标 M2 全量通过/全部完成；当时 M3–M5 未执行（M2 历史时点快照；当前 M3 见下；M4 最终 PASS/M5 收尾见下）。
  - 上述执行不改变 §1–4 的授权范围、原话与技术安全边界。
- **M3 当前状态（M3-3 更新）**：
  - M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`；证据 `ec/evidence/m3/m3-offline-*.txt`）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已按本授权执行并通过（G 项 SKIPPED；证据 `ec/evidence/m3/real-*.txt`）；M3 真机演练未执行完整全量，不标 M3 完整通过/完成；M4–M5 未执行（M3 历史时点快照，后续 M4 最终 PASS/M5 收尾见下）。
  - M3-4A 低风险子集结果（2026-12-23，详见 `docs/gates.md` M3）：A 默认加载/零写通过（HWMON=hwmon8、firmware/mode3/cool/hb0/errors 两次 0/0，未执行 sysfs 写；rmmod exit0 无残留）；B 参数/心跳边界通过（合法 5/30 加载/回读、非法 4/31/0/-1 加载 exit1 无模块/sysfs/EC 读写；非 MANAGED 普通 heartbeat 写 exit1 状态不变；managed takeover/heartbeat/有效 handback firmware 均 exit0 且读回一致）；C 心跳保持 8 次成功、停止 sleep 8 后 watchdog 交还通过（firmware/mode3/cool/hb0/watchdog_timeouts=1/thermal_trips=0/acpi_errors=0/invalid_temp=0/die_source=ok/last_reason=watchdog，+1s 稳定）；E 临界低风险观察通过（die_source=ok/thermal_trips=0/acpi=0/invalid=0/last_reason=none，未加热/未改阈值/无 false trip）；F 默认 5 次加载卸载通过 + 1 次 MANAGED rmmod 交还 exit0 无残留（卸载后无法读回 handback 结果，以 rmmod exit0/无残留/无 dmesg 异常为证，exit handback 为 best-effort 写 EC）。G 跳过项在 M3-4A 中 `SKIPPED`：suspend/resume（mem_sleep=[s2idle]、无本地控制台/未验证可靠 RTC 唤醒，禁止经 SSH 强行 echo mem）、真机 AML 失败注入（无安全非后门注入器，host mock 覆盖）、真实超温（不人为加热/改阈值/越安全线，host/static 覆盖）、reboot/shutdown notifier（未触发未验证）；最终无模块/无 sysfs、hwmon 恢复 8 项、旧 `sv` 无包/无 unit、旧仓库未变、无 rollback、模块 sha256 不变；历史证据未改。
  - M3-3 澄清摘要已写入 `docs/contract.md §9.2`（详见 `docs/abi.md §4` 与 `docs/gates.md` M3-3）：默认加载本身零 EC 写；`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC）；`managed` takeover 也写 EC；thermal 触发即使当前 `FIRMWARE` 也可 best-effort handback 写 EC；thermal work 每秒执行 `EC50` 读（非写）；未 `MANAGED` 拒绝写仅指普通控制写，零写验证不得执行交还写入。M3-2 init 仅通过 `thermal_zone_get_zone_by_name("x86_pkg_temp"/"TCPU")` 检查 die zone 存在性，不读温度/不调用 `thermal_zone_get_temp`/不评估 ACPI；已知 `tests/m3/check_static.py` 空检查/弱检查本轮不修改（保持已验证模块/测试哈希），留后续清理轮。
  - M3 真机跳过项/残余风险：真实超温不人为加热（host/static 覆盖阈值/连续 3 次/边界/降级；真机仅低风险验证 `die_source` 与 `thermal_trips=0`/无 false trip）；真机 AML 失败注入无安全非后门注入器 → 本轮 `SKIPPED` 并记录（host mock 覆盖，不得新增放宽/调试参数）；reboot/shutdown notifier 真机不触发 → 记录未验证；suspend/resume 本轮 `SKIPPED`（当前 `/sys/power/mem_sleep=[s2idle]`，只走 s2idle、不用 S4/deep；本轮无本地控制台且未验证可靠 RTC 唤醒保障，禁止经 SSH/无恢复保障强行 `echo mem`，保留未验证）；M2 carry-over 未验证项保留；M4–M5 未执行（M3 历史时点快照，后续 M4 最终 PASS/M5 收尾见下）。
- **M4 历史阶段快照（M4-4 更新；后续结果见 M4-6A/6B、M4-6D、M4-6E）**：
  - M4 离线实现（配置/策略/daemon/CLI/sysfs/state）、systemd/udev/sysusers/tmpfiles/modules-load、deb/rpm/arch/DKMS 打包骨架、离线 `.deb` 构建与检查、文档及全套离线门禁/证据已完成（提交链 M4-0 `a02aac0`、M4-1 `75ff9e2`、M4-2 `cc829b0`、M4-2b `1a46508`、M4-3 `54d006b`、M4-4 `519bf23`、M4-4b `980585e`、M4-5 `7e2e076`），**当时待独立 verifier 复核（历史阶段；后续 M4-5/M4-6/M4-6D 结果见下）**。
  - 本轮及 M4 离线门禁**未执行**真实包安装/卸载、服务启用/启动/停止、udev 规则安装/重载/触发、真实根 sysusers/tmpfiles 写入、模块加载/卸载、daemon 运行/发信号、EC/ACPI/AML 写入、soak 或回滚；仅离线构建/临时目录/mock 验证。
  - 长期授权（§1–4）不变，技术安全边界不变；M4 真机部署/回滚需按 `docs/gates.md` M4 方案执行，前提是 M4 离线独立 verifier PASS，并保留 L2 独立 verifier、单一 EC 写者、旧栈保持卸载不恢复（旧栈恢复演练 carry-over 需单独授权/回滚步骤）、安全门禁与证据纪律。
  - 该阶段 M4 完整门禁未关（真机安装/daemon/soak/故障演练/`systemd-analyze security`/udev 权限验证/回滚未执行），不标 M4 完整通过/完成；M3 G 跳过项与 M2 carry-over 保留；当时 M5 未执行（历史阶段快照）。

- **M4-5 历史阶段快照（M4-5 更新；后续结果见 M4-6A/6B、M4-6D、M4-6E）**：
  - M4 离线独立 verifier 初核 FAIL 后，M4-5 `7e2e076` 已纯离线修复 ExecReload/RestartPreventExitStatus=2/退出码2、启动/漂移/显式 SIGHUP 安全交还 gate 与 `safety_ack`、动态 auto-PL 包络/skin backstop/manual 固定、doctor 新检查、udev `no_turbo` `cpu*` 权限规则、严格 packaging postinst/postrm/RPM/Arch 清理与路径无关/clean-copy 门禁，并补离线测试与证据（`ec/evidence/m4/m4-5-*`）；该阶段后续获 verifier PASS（接受 `7e2e076`+`a141b1f`）；不标 M4 完整通过/完成（历史阶段快照）。
  - 该阶段未执行真实安装/启用/udev 触发/模块加载/daemon/EC/ACPI/soak/rollback；M4 真机部署/回滚当时须 verifier PASS 后按 `docs/gates.md` M4 方案与本授权执行，保留 L2 verifier、单一写者、旧栈不恢复、安全门禁与证据纪律；M3 G 跳过项与 M2 carry-over 保留；当时 M5 未执行（历史阶段快照）。

- **M4-6A/6B 真机执行摘要（历史时点快照，M4-6B 更新）**：
  - 按本长期授权与 M4-6 指令完成：真机 precheck（DMI `CFSV1-2`、内核 `7.0.0-48-generic`、systemd degraded 基线、旧栈/备份检查 OK）；构建并安装新 deb `m4-6-sv_0.1.0-1_amd64.deb`（sha `dfb77afa...`），创建 `sv` 用户/组（UID/GID 974）、`/run/sv`、config 0644；udev 权限实测 hwmon 写 0664 root:sv/读 0444、`no_turbo` 0664 root:sv 且 sv 组写 access 通过；启用服务 active/enabled、MainPID `sv:sv` 无 CAP、state managed/heartbeat1/errors clean、doctor exit0、`systemd-analyze security` 3.9 OK（ProtectKernelTunables 按设计未启等记录）；CLI smoke 通过；故障演练通过（非法配置 SIGHUP fail-safe/恢复、stop/start、SIGKILL 约 6s clean restart、SIGSTOP 15–16s watchdog 交还+安全 gate FIRMWARE+显式 SIGHUP+doctor 历史保留、模块重载清零）；**soak 实际 elapsed 1994 s（≥1800 s）/384 样本 0 alert、MainPID 436592 恒定、NRestarts 0、errors 全程 clean、RAPL Δ=3,383,753,240 µJ、RSS 2908 kB/CPU 0.5% 恒定**；完成 disable/stop→rmmod→`dpkg --purge sv` 回滚清理（无包/无用户组/无路径残留、旧 backup/旧仓库/旧 deb 未变）；用同一新 deb 重装并重新启用 active/managed（MainPID 440540）后完成 184 s/36 样本短观察，最终新栈 enabled+active managed/errors clean、config 默认 sha `c2b9c0b1...`、旧栈未恢复。
  - 证据：`ec/evidence/m4/m4-6-*`（precheck/deb/install/permissions/service/security/cli/fault-*/module-reload/a-summary/soak/rollback/reinstall/post-reinstall 及 m4-6 deb）；未改历史证据/旧 deb/代码/内核；该时点后最终独立 verifier 已确认 M4-6 真机/代码/证据/当前活机状态 PASS；随后 M4-6D 文档/索引/缓存清理修订已提交 `fb6c934` 并推送，快速复核指出 2 处文档残留与次要时点/措辞；M4-6E 修订随后完成并获最终 verifier PASS（接受 `916ff70`/M4-6E 文档收口），M4 按“通过 + 保留 waivers/carry-over”收口；cold boot/重启后 udev 时序、真实高负载热变化、M3 G 跳过项、M2 carry-over/旧栈恢复 waiver 保留；M5 收尾见下。

- **M4-6D 文档/缓存收口（历史已执行；提交 `fb6c934` 已推送）**：
  - 最终独立 verifier 已确认 M4-6 真机/代码/证据/当前活机状态 PASS；M4-6D 修订了文档状态/索引残留与指定 `/tmp` 缓存（修改 `docs/daemon.md`、`docs/cli.md`、`docs/gates.md`、`docs/contract.md`、`docs/abi.md`、`docs/authorization.md`、`README.md`，`tasks/TASKS.md` 原样提交；清理 `/tmp/__pycache__/m4-6-soak*` 1 个与 `/tmp/sv-io-test-*` 19 个；证据 `ec/evidence/m4/m4-6d-doc-fix.txt`）；提交 `fb6c934` 已推送（`origin/master`，远端以 `git ls-remote` 为准；push 记录已补记于 `m4-6d-doc-fix.txt`）；其快速复核指出 2 处文档残留（`docs/daemon.md` H1 过期、本文件 M4-6A/6B 历史快照“待 verifier”与当前 PASS 矛盾）与次要时点/措辞；M4-6E 随后提交 `916ff70` 并获最终 verifier PASS（接受 `916ff70`/M4-6E 文档收口）。
  - 后续 M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS），M4 按“通过 + 明确保留 waivers/carry-over（逐项不宣称通过）”收口（见下）；M2/M3 carry-over 与 M3 G 跳过项、旧栈恢复 waiver 保留；M5 收尾见下。长期授权（§1–4）与安全边界不变。

- **M4-6E 文档收口（历史已执行；提交 `916ff70` 已推送；最终 verifier PASS 接受 `916ff70`/M4-6E 文档收口）**：
  - 纯文档修订 M4-6D 快速复核指出的 2 处残留（`docs/daemon.md` H1 稳定标题与当前状态；M4-6A/6B 历史快照与本文件历史/当前分界）及次要时点/推送措辞；提交到 `origin/master` 并已推送（远端以 `git ls-remote` 为准；push 记录补记于 `ec/evidence/m4/m4-6e-doc-fix.txt`）；最终独立 verifier PASS 接受 `916ff70`/M4-6E 文档收口。
  - 保留全部未验证/carry-over（逐项不宣称通过）：cold boot/重启后 udev 权限时序、真实高负载/长时热变化 soak、M3 G 跳过项、M2 carry-over/旧栈恢复 waiver（旧栈未恢复）、RPM/Arch 静态、security 暴露项、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；长期授权（§1–4）与安全边界不变。

- **M4 最终收口（最终独立 verifier PASS）**：
  - **M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS）；M4 里程碑按“通过 + 明确保留以下 waiver/carry-over（逐项列出，不宣称已通过）”收口**：cold boot/重启后 udev/no_turbo 时序；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（`ProtectKernelTunables` 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，运行用户 `sv:sv` 无 CAP；旧 `sv` 栈保持卸载/备份未改/未恢复；M2/M3 仍未完整通过（历史/waivers 保留，不宣称通过）。

- **M5 文档/报告完成（无待 verifier；以下为 M5 收尾历史记录）**：
  - 交付物：`docs/upstream.md`（内核补丁提交通道/patch series/提交清单/已知缺口；**未实际提交 upstream/未执行账号或邮件流程**）、`docs/test-report.md`（2026-12-23 真机测试报告，CFSV1-2/7.0.0-48-generic/`sv 0.1.0-1`/模块与 deb sha，M1–M4 实测摘要与既有证据引用）、M4 收口文档同步；可选 `sv-tray` 决定 **defer/not implemented**（理由：可选、不进入核心验收、避免新增 GUI/系统依赖与维护/安全面；不声称交付）。
  - 证据 `ec/evidence/m5/m5-completion.txt`（历史 push 结果由 lead 追加）；M5 文档/报告完成（无待 verifier；后续 M6C/M6D/M6E 记录见下）；未改代码/系统/服务/历史证据；M4 保留 waivers/carry-over 全部沿用，不宣称通过；长期授权（§1–4）与安全边界不变。

- **M6 真机收尾验证授权（2026-12-23 历史记录，按用户本轮明确指令 + §1–4 长期授权；当时未 commit/push，后续 M6E/M6F 已提交推送）**：用户 2026-12-23 明确要求推进 M6 真机收尾验证——清除 acpi_call 启动残留（仅删除 /etc/modules-load.d/acpi_call.conf，保留 acpi-call-dkms/旧栈备份，不 rmmod）、受控 CPU 满载 soak（30–60 min，硬停止线 skin≥42 °C/VR≥51 °C/die≥88 °C、errors 增长/trips/watchdog/phase 非 managed 即停）、一次次真实 suspend/resume（先确认 RTC 自唤醒定时生效再挂起，唤醒后停在 FIRMWARE 并按实现显式恢复 managed）、为真实 cold boot 验证做准备（本轮不实际 reboot）；本轮先不 commit/push，文档改动待含 cold boot 的全部 M6 完成后统一收口（历史时点；后续 M6E 已完成统一收口提交推送）。该指令与 §1–4 长期授权共同构成本轮授权来源；安全边界、L2 独立 verifier、单一 EC 写者、证据纪律与不回滚旧栈仍适用。边界见 tasks/TASKS.md M6 契约（基线 ff8ad8b...；不改代码/测试/脚本/内核/打包/服务配置，不装/卸包，除删除 acpi_call.conf 与临时 wakealarm/transient 负载单元外不改 /etc，不用 acpi_call//proc/acpi/call/裸 EC/任意 AML，不恢复/改旧栈与 /root/sv1/**，不 reboot，不 commit/push；证据 ec/evidence/m6/）；执行结果待本轮返回与 verifier 复核。
- **M6B 续轮授权（2026-12-23 历史记录，按用户新增明确指令 + §1–4 长期授权；当时未 commit/push，后续 M6E/M6F 已提交推送）**：用户明确要求“不要只把 GRUB 固定回 48 就结束；内核更新是允许的；先把 48 设为临时默认可以，但必须同时修 DKMS 打包：postinst 注册 dkms 并 build/install 当前内核，缺 dkms 依赖就补；然后为 7.0.0-56-generic 构建安装 panasonic-ec 模块，确认模块文件和 vermagic 后再切 56 做 cold boot 验证；48 保留为备用启动项；禁止把 56 内核包卸掉”。本轮边界见 tasks/TASKS.md M6B 契约（基线 ff8ad8b...；仅允许必要 packaging/scripts/测试/README 与本 §5 更新；不实际 reboot/suspend；不改 kernel C/userspace/服务/udev 行为；不卸载 48/56 内核/headers；不恢复旧栈/改 /root/sv1/**；不用 acpi_call、/proc/acpi/call、裸 EC、任意 AML；不重装 acpi-call-dkms；不 commit/push（当时；后续已提交推送）；证据 ec/evidence/m6/m6b-*）；执行结果待本轮返回与独立 verifier 复核，56 cold boot 留待下一轮。

- **M5 完成注记（历史保留，不改写前述 M5 历史快照）**：M5 文档/报告已完成（无后续代码/系统变更；未提交 upstream；无待 verifier）；后续 M6C/M6D/M6E/M6F 为真机收尾、最终文档/提交与 48 purge 现状收口记录。
- **M6C/M6D/M6E 历史记录（2026-12-23，按 §1–4 长期授权与用户本轮明确指令；最终文档收口 + 统一提交推送）**：
  - **M6C 延迟调度重启**：重启前只读预检 PASS（`ec/evidence/m6/m6c-pre-reboot.txt`）后于 2026-12-23 07:19:22 CST 执行 `shutdown -r +3` 延迟调度重启（计划 2026-12-23 07:22:22 CST；`shutdown -c` 可取消；调度登记 `/run/systemd/shutdown/scheduled` `MODE=reboot`/`USEC=1797981742867642`；调度后至核验 `boot_id=db1ccf48-4114-4119-a293-1ceee1311d9e` 未变、服务仍健康、无新 commit/push；证据 `m6c-reboot-scheduled.txt`）。
  - **M6D 真实 56 cold boot（独立 verifier PASS；M6D 历史时点，当时 48 仍备用）**：成功进入 `7.0.0-56-generic`（`BOOT_IMAGE=/boot/vmlinuz-7.0.0-56-generic`），新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`（旧 `db1ccf48-4114-4119-a293-1ceee1311d9e`）；`systemd-modules-load` 07:22:50 `Inserted module 'panasonic_ec'` 早于 `sv.service` 07:22:52；`sv 0.1.0-2`（`Depends: systemd, dkms`）、**当时（M6D 历史时点）** DKMS `panasonic-ec/0.1.0` 48/56 installed（当时 48 模块 `/lib/modules/7.0.0-48-generic/updates/dkms/panasonic-ec.ko.zst` sha `5f5ba5d1...5310`/解压 `cb8c0124...`；56 模块 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst` sha `64cbf0d6...c17c`/解压 `21fc3a62...8c67`；vermagic 对应）；`sv.service` MainPID 848 `sv:sv`（UID/GID 974）无 CAP、NRestarts=0、cgroup `/system.slice/sv.service`；state managed/ownership managed/heartbeat1/errors 0/0/0/0/die_source=ok/last_reason=none、doctor exit0 healthy；hwmon6 写属性（含 `no_turbo`）`0664 root:sv`、读属性 `0444 root:sv`、`sv` 组写测试 rc0；初始 AC=0 电池策略 `power-saver/10W/no_turbo=1/quiet`，插回 AC 后实时 `balanced/17W/no_turbo=0/on_battery=false`（只读观察）；`acpi_call` 不加载、`/sys/module/acpi_call` 与 `/proc/acpi/call` 不存在、`/etc/modules-load.d/acpi_call.conf` 不存在；**当时** 48 内核/headers 保留为 Advanced 备用、均 installed 未卸载（后于 2026-12-23 07:59 被用户 purge 48 内核/headers；当前仅 56 installed、无 48 备用，未重装任何内核）；旧栈保持卸载/备份未改/未恢复。**cold boot/重启后 udev/no_turbo 时序 waiver 关闭**。保留说明/观察：MOK key 未 enrolled/Secure Boot disabled/Setup Mode → 内核日志 taint/module verification failed；启动早期 `die thermal source unavailable; using EC skin/VR` warning 后恢复 `die_source=ok`；`systemd-modules-load` 早期日志缺 `_SYSTEMD_UNIT`；无关 `ucsi_acpi PPM init failed` 等；`/usr/bin/svlc` 为 vlc-plugin-skins2 文件（非旧栈残留）。**M6-3 NOT MET**（8 核满载 185.3 s VR 51.25 °C 触发硬停止线安全停载，未达 30–60 min/≥340 样本；curve/no_turbo 未切换；errors 全程 clean/无新增 journal/kernel error/WARN/Oops/trip；非代码缺陷；waiver 保留）；**M6-4 PARTIAL**（真实 s2idle suspend/resume 与 FIRMWARE hold/显式 `systemctl reload sv` 恢复 managed 已验证；RTC 可控自唤醒未验证：alarm +45 s 读回有效但 suspend 立即返回/同秒清 alarm、实际睡眠约 353 s、唤醒源未明确；state 冻结快照 `last_reason=suspend` 与 sysfs `resume` 差异及 AC/online 1→0 已记录；waiver 保留）；证据 `ec/evidence/m6/m6d-*`。
  - **M6E 最终文档收口与提交推送**：按本轮契约完成文档同步（`docs/gates.md`、`docs/test-report.md`、`docs/upstream.md`、`packaging/README.md`、`README.md`、`docs/contract.md`、`docs/abi.md`、`docs/daemon.md`、`docs/cli.md`、`docs/authorization.md §5`、`design.md` 最小澄清；`tasks/TASKS.md` 由 lead 更新后原样纳入；不修改 kernel/userspace/systemd/service/udev/打包 deb 逻辑/系统状态），新增 `ec/evidence/m6/m6e-final-commit.txt` 记录最终 commit/push 与只读核验；不把整体写成“M0–M6 全部完整通过”，保留 M6-3/M6-4 与其余历史 waivers/carry-over；长期授权（§1–4）与安全边界不变。
  - **M6F 文档收口记录（2026-12-23，按 §1–4 长期授权与用户最新指令；纯文档/任务提交，不改证据/系统/代码/打包）**：用户于 2026-12-23 07:59（M6D cold boot 之后）purge `linux-image-7.0.0-48-generic` 与 `linux-headers-7.0.0-48-generic`；当前只读核实：仅 `7.0.0-56-generic`（`/lib/modules` 仅 56 目录）、`dkms status` 仅 `panasonic-ec/0.1.0, 7.0.0-56-generic, x86_64: installed`、GRUB `GRUB_DEFAULT=0`/`grub.cfg` 仅 56 菜单（无 48 备用启动项）、`/boot/grub/grub.cfg` 无 48 条目且 `grub-script-check` exit0、`sv 0.1.0-2` active+enabled MainPID 848 `sv:sv`（UID/GID 974）无 CAP/NRestarts=0、state managed/balanced/17 W/no_turbo=0/quiet/errors 0/0/0/0/die_source=ok/last_reason=none/doctor exit0 healthy、AC online=1/BAT1 Full/100、hwmon6、`acpi_call` 不加载/`/proc/acpi/call` 不存在；同步文档当前 56-only 状态与 M4/M6B/M6D 历史 48 时点标注，修复 verifier 残留（M5 无待 verifier、M6B/M4-5 历史指针、`docs/daemon.md` cold boot waiver 列表、`docs/test-report.md` M4/M5 历史快照标注）；M6B/M6D 中 48 记录保留为当时历史时点（未改写历史证据/结论）；不重装 48 或任何内核包、不创建/修改证据文件（`ec/evidence/m6/` 保持递归 49 文件）、不改 `tasks/TASKS.md` 内容（lead 更新后原样纳入提交）、不 amend/不 force push；长期授权（§1–4）与安全边界不变。
- **P4 纯离线记录（2026-12-23，按 `tasks/TASKS.md` 顶部 P4 契约与 §1–4 长期授权；仅离线实现/构建/校验/文档/证据）**：完成 systemd/udev/sysusers/tmpfiles、`sv 0.2.0-1`/DKMS `panasonic-ec/0.2.0` 离线 Deb 构建（RPM/Arch 仅静态）、postinst 旧 0.1.0 DKMS 清理/默认配置迁移非致命告警、prerm/postrm remove-vs-purge、P3 观察项小修与 m4 门禁适配；测试 182、`m3`/`m4` 离线门禁通过；证据 `ec/evidence/p4/`。**本轮 P4 明确纯离线：未授权也未执行真机安装/升级/回退/卸载/部署任何包或内核，未启停/reload 服务、未加载/卸载模块、未写 EC/ACPI/AML/`/sys`、未改 `/etc`/`/var/lib/sv`/`/run`/GRUB/系统，未修改旧仓库/旧证据/旧 deb/48 或 56 内核**；升级/回退步骤仅作为文档冻结（`docs/contract.md §9.5`），真机安装/升级/回退/部署与 P5 真机验证须另行契约/授权；§1–4 长期授权原话与技术安全边界、L2 独立 verifier、单一 EC 写者与证据纪律不变，历史 M2/M3/M4/M5/M6 记录不改写。
- **P4 修复轮纯离线状态注记（2026-12-23，按 `tasks/TASKS.md` 顶部 P4 修复轮契约与 §1–4 长期授权；仅离线实现/构建/校验/文档/证据）**：按独立 verifier FAIL 完成 Debian `preinst` 升级顺序修复（旧 `panasonic-ec/0.1.0` 在 dpkg 删旧源前清理；broken 精确旧树清理、失败 fail、fresh no-op/幂等）、RPM `%pre`/Arch `pre_install`/`pre_upgrade` 同语义与 post 阶段仅断言、tmpfiles 仅目录（不预创建空 `manual-fan`）、`FsBackend::write_atomic` O_EXCL/唯一后缀/重试、离线升级顺序/脚本模拟（仅 /tmp 临时 root + mock dkms，不改宿主 `/usr/src`/`/var/lib/dkms`/dpkg 状态/系统）、测试 183、最终 deb 重建与证据刷新；**本轮明确纯离线：未授权也未执行真机安装/升级/回退/卸载/部署任何包或内核，未启停/reload 服务、未加载/卸载模块、未写 EC/ACPI/AML/`/sys`、未改 `/etc`/`/var/lib/sv`/`/run`/GRUB/系统，未修改旧仓库/旧证据 m0–p3/旧 deb/内核**；升级/回退步骤仅作为文档冻结（`docs/contract.md §9.5`），真机安装/升级/回退/部署与真机验证须另行契约/授权；§1–4 长期授权原话与技术安全边界、L2 独立 verifier、单一 EC 写者与证据纪律不变，历史 M2/M3/M4/M5/M6/P4 首轮记录不改写；P4 修复轮未获 verifier 复核，不宣称 P4 verifier/真机通过。
