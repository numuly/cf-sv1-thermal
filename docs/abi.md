# panasonic-ec ABI（M1 冻结 + M2 受控写入 + M3 安全硬化）

> 状态：M1 只读接口已完成并通过真机只读验收（`docs/gates.md` M1-8）；M2-1/M2-2/M2-3 完成并获独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已通过，M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；曲线短窗热差有限、20W 实测偏低但容差内观察项），不标 M2 全量通过/完成。**M3 离线实现与 host/静态自检已获独立 verifier PASS（接受 `81ec1d7`；证据 `ec/evidence/m3/m3-offline-*.txt`）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过（G 项 SKIPPED，证据 `ec/evidence/m3/real-*.txt`）；M3 真机演练未执行完整全量（仅低风险子集；真实超温/AML 真机注入/reboot-shutdown/suspend-resume 未验证），不标 M3 通过/完成（不标完整通过/完成）；M4–M5 未执行（M1/M2/M3 历史时点记录，后续 M4 最终 PASS 与 M5 收尾见下）**。M2 carry-over 未验证项（EPLT 受控观测、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）保持未验证；旧栈恢复演练 carry-over 到 M4。
> 依据：`design.md §3.1/§4/§7`；`docs/contract.md §1–§6/§8.4/§9`；`docs/gates.md` M1/M2/M3 状态；`tasks/TASKS.md` M3 契约。
> 当前加载默认即暴露 M2 写属性（0664）与只读属性（0444），归属仍默认 `FIRMWARE`；默认加载本身零 EC 写；非 `MANAGED` 仅拒绝普通控制写（`heartbeat`/`pwm1_enable=1/2`/`pwm1`/`power1_cap`/`panasonic_curve` 等），`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC），`managed` takeover 也会写 EC；临界保护触发即使 FIRMWARE 也可 best-effort handback 写 EC；thermal work 每秒 `EC50` **读**（非写）；零写/交还详见 §4 末段。M2 的 `allow_writes` 解锁参数已移除（M1/M2 历史 ABI 保留说明，不返工历史证据）。
> M4 当前状态：**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口；M4 离线实现/门禁/证据完成（M4-5 `7e2e076` verifier PASS 接受 `7e2e076`+`a141b1f`；M4-6A/6B 真机部署/权限/服务/CLI/`systemd-analyze security` 3.9 OK/故障演练/soak 1994s 384 样本/回滚/重装/184s 36 样本短观察通过；M4-6D `fb6c934`、M4-6E `916ff70` 已推送）。保留 waiver/carry-over：cold boot/重启后 udev/no_turbo 时序；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，旧 `sv` 栈保持卸载未恢复。M5 文档/报告收尾完成（`docs/upstream.md`、`docs/test-report.md`、`sv-tray` defer/not implemented），待最终 verifier 快速复核。M4 不改变本文件冻结的内核模块 ABI 与模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`；M2/M3 仍未完整通过。**

## 1. 名称、模块参数与 sysfs 位置

| 项 | 值（M3） |
|---|---|
| 模块对象 | `panasonic-ec.ko`（`obj-m := panasonic-ec.o`） |
| 加载参数 | **仅一个**：`heartbeat_timeout`（`module_param_named(heartbeat_timeout, ..., int, 0444)`），默认 `15`，允许 `5–30` 秒；init 对 `<5`、`>30`、`0`、负值返回 `-EINVAL`。无 `allow_writes` 参数，无任何放宽 DMI/PL/曲线/安全上限/关闭保护的参数。 |
| `modinfo -F name`/license | `panasonic_ec` / `GPL` |
| hwmon 器件 `name` | `panasonic_ec` |
| 父设备 | root device `panasonic_ec` |
| sysfs 位置 | `/sys/devices/panasonic_ec/hwmon/hwmonN`（编号动态；M1-8 实测为 `hwmon8`） |
| 属性权限 | 写属性 `0664`（root/组可写）；只读属性 `0444`。hwmon 规则仍仅 `chgrp -R sv /sys%p`，组 `sv` 由 M4 创建。M4 另加 `intel_pstate/no_turbo` 仅权限规则（`chgrp sv` + `chmod 0664`，因默认 `0644 root:root`；无值写/无脚本/无服务/无 EC 写）；真机启动/驱动加载时序与 `sv` 组写权限**未验证**。 |

## 2. DMI 白名单（fail-closed）

- 仅接受 DMI `product_name` 以 `CFSV1*` 开头；空、缺失或其他型号返回 `-ENODEV`，不注册 sysfs、不调用 ACPI 评估。
- `init` 顺序：校验 `heartbeat_timeout` 范围 → DMI 检查 → `acpi_get_handle` 解析 `EC0` 与 `TFN1._FSL` → 初始化状态/注册 root+hwmon → 注册 PM/reboot notifier → 启动两个 delayed work；`init` 失败路径反注册已注册资源，`init`/`exit` 本身不调用任何 ACPI 评估方法。
- 白名单不放宽；跨 SKU/BIOS 兼容性仍为 M2+ carry-over 未验证项。

## 3. M1 只读 ABI 与 M2 历史锁定模式（保留说明）

- M1 已完成并保留：5 路温度 `temp1..5_input`（`0x66` memory / `0x60` skin1 / `0x61` skin2 / `0x70` vr / `0xA1` charger1；`label` 同名），`.is_visible` 仅允许 `hwmon_temp_input`/`hwmon_temp_label` 且返回 `0444`，恰好 5 个 `HWMON_T_INPUT | HWMON_T_LABEL` 通道。
- 温度换算：`EC50(reg)` 实时读取；`raw == 0xFFFF` 或 `raw >= 0x1088` 无效（`-EIO`、累加 `invalid_temp`）；`raw < 0x0AAC` 替换为 `0x0B10`；`millidegC = raw*100 - 273150`（有效范围 `[50, 149950]` m°C）。
- 只读 vendor 属性（0444）：`panasonic_cefm`/`panasonic_eple`/`panasonic_pen1`/`panasonic_pen2`（输出 `0x%llx\n`）与 `panasonic_errors`（见 §5）。
- **M1/M2 历史锁定模式**：M1 与 M2 当时默认 `allow_writes=0` 仅暴露只读属性；M2 的 unlock ABI 通过 `allow_writes=1` 解锁。M3 已将写路径默认启用并移除 `allow_writes`；M1/M2 历史真机证据保留不改。`panasonic_ownership`/`pwm1_enable`/`pwm1`/`power1_cap`/`panasonic_curve` 的 M2 语义保持（除默认可用与 M3 新增安全状态外），`power1_cap_min/max` 仍为只读 `3000000`/`20000000`。

## 4. M3 默认写 ABI 与心跳

- 默认加载即暴露以下写属性（0664）与只读属性（0444），但默认归属 `FIRMWARE`；默认加载本身零 EC 写；非 `MANAGED` 仅拒绝普通控制写（`heartbeat`/`pwm1_enable=1/2`/`pwm1`/`power1_cap`/`panasonic_curve` 等）；`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC），`managed` takeover 与 FIRMWARE 下 thermal 触发 handback 也会写 EC；详见 §4 末段“零 EC 写/交还语义”。
- `panasonic_ownership`（0664）：读 `firmware\n`/`managed\n`；写仅 `firmware`/`managed`（可带单个尾随换行），其他 `-EINVAL` 零写。写 `managed` 执行 takeover `Fsl(0) → SEFM(0) → SEPL(1) → EC88(B5,0x79,cool,0)`，进入 `MANAGED`、`pwm1_enable=2`、curve=cool、override=0、启动 15 秒心跳截止（按 `heartbeat_timeout`）；写 `firmware` 执行 handback 序列并进入 `FIRMWARE`。
- `pwm1_enable`（0664）：`1`=manual、`2`=auto curve、`3`=firmware handback；写 `1`/`2` 需 `MANAGED`，写 `3` 执行 handback 并进入 `FIRMWARE`；其他 `-EINVAL` 零写。
- `pwm1`（0664）：`0` 释放 `_FSL` 并回 auto；`1–100` 需 `pwm1_enable=1` manual，写 `TFN1._FSL(n)`；其他 `-EINVAL` 零写。
- `power1_cap`（0664）：读上次声明的整数瓦 × 1,000,000 µW；写需 `MANAGED`，仅接受 `[3,20]` 整数瓦的精确 µW；序列 `SEFM(0) → SEPL(1) → curve → EC88(B5,0xCA,W,0x0A) → EC88(B5,0xCB,W,0x00)`，保留手动 override；绝不写 PL `0x00`/`0xFF`。`power1_cap_min/max` 0444 恒定 `3000000`/`20000000`。
- `panasonic_curve`（0664）：`cool`/`quiet`，序列 `Fsl(0) → EC88(B5,0x79,curve,0)`；其他 `-EINVAL` 零写。
- `panasonic_heartbeat`（0664）：读 `1\n` 表示 `MANAGED`/心跳生效，`0\n` 表示非 `MANAGED`；写仅接受字面 `1`（可带单个尾随换行），需 `MANAGED`；非法 `-EINVAL`、未 `MANAGED` `-EPERM`、零 EC 写；成功刷新心跳截止时间。写 `managed` 接管后启动截止时间。
- 心跳看门狗：独立 delayed work 每 1 s 检查；超过 `heartbeat_timeout`（默认 15，允许 5–30 秒）后 best-effort 交还 `Fsl(0)→SEFM(0)→SEPL(1)→EC88(B5,0x79,0,0)`，进入 `FIRMWARE`、清 override/PL、`watchdog_timeouts` 递增、原因 `watchdog`；交还失败逐项计入 `acpi_errors`。watchdog 不依赖用户态。
- 所有 AML 操作白名单仅 `EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`（读）、`SEFM`/`SEPL`/`EC88`（命令仅 `0xB5`，目标仅 `0x79`/`0xCA`/`0xCB`）/`TFN1._FSL`（0 或 1–100）；只经 `acpi_evaluate_integer`，检查 ACPI status 与 `0xFFFFFFFF` sentinel；禁止裸端口/任意 AML/`acpi_call`/`/proc/acpi/call`。所有操作由单一 mutex 串行化（整段写序列持锁）。

- **零 EC 写/交还语义（M3-3 澄清）**：默认加载本身零 EC 写；`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC，执行 handback 序列），`panasonic_ownership=managed` takeover 也会写 EC。临界温度触发时即使当前 `FIRMWARE` 也可强制 best-effort handback 写 EC；thermal work 每秒执行 `EC50` **读**（非写）。因此“未 MANAGED 拒绝写”只指普通控制写（`panasonic_heartbeat`、`pwm1_enable=1/2`、`pwm1`、`power1_cap`、`panasonic_curve` 等），不包含有效 `firmware`/`pwm1_enable=3` 交还命令或 `managed` takeover；零写验证应使用不执行交还写入的方式（只读加载/读取属性/校验 errors 等），不能以向 ownership/pwm1_enable 写交还命令声称“未 MANAGED 零写”。

## 5. 临界温度独立保护、错误计数与原因

- 独立 thermal delayed work 每 1 s 采样：skin 取 EC `skin1`（`temp2`/`0x60`）与 `skin2`（`temp3`/`0x61`）有效最大值；VR 取 EC `vr`（`temp4`/`0x70`）；die 取 thermal zone `x86_pkg_temp` 与 `TCPU` 的有效最大值；无效/越界样本视为缺失。
- 阈值硬编码：skin ≥ `43000` m°C、VR ≥ `52000` m°C、die ≥ `90000` m°C；任一阈值连续 `3 次`（每 1 s 采样）成立即触发（精确 `>=`，单次/两次不触发；中间不满足重置 streak；无效样本不触发；die 缺失时仅 EC skin+VR 仍可触发）。阈值/连续次数无参数可放宽，模块始终启用；不依赖用户态。
- 触发时即使当前 `FIRMWARE` 也执行一次 best-effort handback `Fsl(0)→SEFM(0)→SEPL(1)→EC88(B5,0x79,0,0)`（强制 cool+firmware），进入 `FIRMWARE`、清 override/PL、`thermal_trips` 递增、原因 `thermal`；交还失败逐项计入 `acpi_errors`。
- die 源缺失或读失败：降级仅用 EC skin+VR 并报告 `die_source=degraded`（`pr_warn` 一次；不伪造 die 温度）。
- `panasonic_errors`（0444）保持前两行兼容：`acpi_errors=<u64>\ninvalid_temp=<u64>\n`，按行追加 `watchdog_timeouts=<u64>\n`、`thermal_trips=<u64>\n`、`die_source=ok|degraded\n`、`last_reason=none|watchdog|thermal|suspend|resume|acpi_fail|reboot|exit\n`；读不重置。
- 写序列失败或 `EC88` 返回 `0xFFFFFFFF`：立即停止原操作（不重试），计错并置 `last_reason=acpi_fail`，进入 `FIRMWARE`，尝试一次 best-effort handback；校验失败 `-EINVAL`/`-EPERM` 在任何 EC 写前返回（零写、状态不变）。

## 6. suspend/resume、关机/重启与模块卸载

- `PM_SUSPEND_PREPARE`：取消两个 delayed work（`cancel_delayed_work_sync`）；若 `MANAGED` 执行 best-effort 交还，进入 `FIRMWARE`、清 override/PL、原因 `suspend`、失败计错；非 `MANAGED` 也复位为 `FIRMWARE` 并清心跳/streak。
- `PM_POST_SUSPEND`：保持/强制 `FIRMWARE`，**不自动 `MANAGED`**；清 heartbeat/streak、原因 `resume`；重新调度两个 work。resume 后写操作仍被拒绝直到重新显式写 `managed`。
- `register_reboot_notifier`：`SYS_POWER_OFF`/`SYS_HALT`/`SYS_RESTART` 取消 work，若 `MANAGED` 交还 `FIRMWARE`，原因 `reboot`。
- `exit`：反注册 PM/reboot notifier，`cancel_delayed_work_sync` 取消两个 work，反注册 hwmon/root，然后在锁内若 `MANAGED` 执行一次 best-effort 交还并置原因 `exit`；错误计入 `acpi_errors`，无 work 竞态/UAF。

## 7. 安全边界汇总与 M3 未验证项

- DMI `CFSV1*` fail-closed，白名单不放宽；PL 整数瓦 `[3,20]`、EPLT=`0x0A`、曲线仅 cool/quiet、`_FSL` 仅 0/1–100；仅 `heartbeat_timeout`（5–30，默认 15）一个参数，无放宽/关闭安全保护的参数；单 mutex、零写拒绝、失败交还固件不变；无 M4 daemon/CLI/IPC/打包功能。
- **M3-4A 真机低风险子集结果（2026-12-23，按长期授权；证据 `ec/evidence/m3/real-*.txt`）**：A/B/C/E/F 通过，G SKIPPED，无 rollback 触发，模块 sha256=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df` 与离线一致。A 默认加载/零写：`insmod` exit0，HWMON=`/sys/devices/panasonic_ec/hwmon/hwmon8`，`heartbeat_timeout=15`，`ownership=firmware`/`pwm1_enable=3`/`curve=cool`/`heartbeat=0`/`pwm1=0`/`power1_cap=0`/min-max=`3000000/20000000`/`CEFM=0x0`/`EPLE=0x1`/`PEN1=0x0`/`PEN2=0x0`，temps `21150/20050/19550/23750/22650` m°C，errors 两次 `acpi_errors=0 invalid_temp=0 watchdog_timeouts=0 thermal_trips=0 die_source=ok last_reason=none`，未执行 sysfs 写（默认加载零 EC 写；仅 thermal work `EC50` 读），`rmmod` exit0 无残留。B：合法 `heartbeat_timeout=5`/`30` 加载 exit0 参数回读 5/30、卸载无残留；非法 `4`/`31`/`0`/`-1` `insmod` exit1 `Invalid parameters`、无模块/sysfs/sysmodule、无 EC 读写；非 MANAGED 写 heartbeat `1\n`/`2\n`/`\n`/`1\n\n` 均 exit1 状态/errors 不变（真机仅捕获 write_exit=1 与状态/errors 不变，未捕获 stderr errno 文本；精确 `-EPERM`/`-EINVAL` 由 host selftest/code 断言）；`managed` takeover exit0 读回 managed/mode2/cool/ heartbeat1/errors 0/0/wd0/thermal0/die ok/last none；MANAGED 写 `1\n` exit0 读回 1/errors 0/0；有效交还 `ownership=firmware\n` exit0（写 EC，非零写测试）读回 firmware/mode3/cool/heartbeat0/errors 0/0；`rmmod` exit0 无残留。C：`heartbeat_timeout=5` + `managed` exit0，8 次每秒 heartbeat `1\n` exit0、保持 managed/mode2/cool/hb1/errors 0/0；停止 sleep 8 后 firmware/mode3/cool/hb0、`watchdog_timeouts=1`、`last_reason=watchdog`、`thermal_trips=0`、`acpi_errors=0`/`invalid_temp=0`/`die_source=ok`，+1s 再读稳定；`rmmod` exit0。E：默认加载 sleep 5 后 `die_source=ok`、`thermal_trips=0`、`acpi_errors=0`、`invalid_temp=0`、`last_reason=none`；temps `21150/20050/19550/23750/22150` m°C；未加热/未改阈值/无 false trip；`rmmod` exit0。F：5 次默认加载/卸载均 exit0 每次 firmware/mode3/cool/hb0/errors 0/0/wd0/thermal0/die ok/last none、无残留、dmesg 无错；1 次 MANAGED 加载（timeout15）managed+heartbeat 写 exit0 读回 managed/mode2/cool/hb1/errors 0/0，`rmmod` exit0 无残留、dmesg 无错（卸载后无法读回 handback 结果，以 exit0/无残留/无 dmesg 异常为证）。最终无模块/无 `/sys/devices/panasonic_ec`/`/sys/module/panasonic_ec`；hwmon 恢复基线 8 项；最终状态读数（`real-drill-summary.txt` 00:49:12 时点）：TCPU=25000/SEN1=21150/SEN2=20050/SEN4=23750/x86_pkg_temp=27000 m°C；RAPL energy_uj=93587374612；`real-stepF-reload.txt` FINAL READ-ONLY STATE 为更晚独立时点读数 TCPU=28000/x86_pkg_temp=28000、SEN1=21150/SEN2=20050/SEN4=23750 m°C、RAPL energy_uj=93552372565（不同时间点自然漂移，不混为同时刻）；旧仓库 HEAD=`4b517f6f...` status 空；历史证据/m3-offline-* 未改。G 跳过：`real-suspend-resume.txt` `SKIPPED`（mem_sleep=[s2idle]、无本地控制台/未验证可靠 RTC 唤醒，禁止经 SSH 强行 `echo mem`，保留未验证）；`real-aml-fail.txt` `SKIPPED`（无安全非后门真机注入器，host mock 覆盖，不新增放宽/调试参数）；`real-over-temp.txt` `SKIPPED`（不人为加热/改阈值/越安全线，host/static 覆盖，仅低风险 `die_source`/`thermal_trips=0`/无 false trip）；`real-reboot-notify.txt` `SKIPPED`（不执行 reboot/shutdown/poweroff，notifier 未触发未验证）。**结论：M3 离线 verifier PASS（`81ec1d7`）+ M3-3（`046c15b`）+ M3-4A 低风险子集 A/B/C/E/F 通过，G SKIPPED；M3 真机演练未执行完整全量（仅低风险子集），不标 M3 通过/完成（不标完整通过/完成）**；M2 carry-over 未验证项保留；M4–M5 未执行（M3 历史时点记录；后续 M4 最终 PASS 与 M5 收尾见上/下）。
- **M3-2 init 修正与已知非阻塞项**：`panasonic_ec_init()` 仅通过 `thermal_zone_get_zone_by_name("x86_pkg_temp"/"TCPU")` 检查 die thermal zone 存在性，不读取温度/不调用 `thermal_zone_get_temp`、不评估 ACPI（仅 DMI、`acpi_get_handle` 命名空间解析、注册、notifier/work 初始化）；历史证据与代码不变。已知非阻塞：verifier 指出的 `tests/m3/check_static.py` 空检查/弱检查本轮不修改（保持已验证模块/测试哈希），留后续清理轮。
- M2 carry-over 未验证项（EPLT、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）保持未验证；旧栈恢复演练 carry-over 到 M4；M4–M5 未执行（历史时点；当前 M4 最终 PASS 与 M5 收尾见上/下）。

## 8. M2 真机写 EC 步骤 0–6 验收摘要（历史，2026-12-22）

> 实际执行记录见 `ec/evidence/m2/real-write-*.txt`；本节仅历史摘要。

- **结果**：M2-4A 按长期授权执行步骤 0–6 全部通过；默认锁定只读兼容、解锁 ABI、MANAGED takeover、曲线、`pwm1`/`_FSL`、PL 10/5/20 W、auto/handback 与 `rmmod` 交还均符合当时冻结 ABI；未触发 fail-safe。
- **实测数值**：`pwm1=1/50/100` → `panasonic_pen1=0x1/0x32/0x64`；PL 10/5/20 W 保留 manual 50%；RAPL 10 W=`9.96219 W`、5 W=`4.96277 W`、20 W=`14.66970 W`；固件 handback 基线=`9.96368 W`，额外 20 W→handback=`15.34506 W`→`9.96382 W`，`rmmod` 后=`9.96249 W`。全程 `panasonic_errors` 当时 0/0，最高温度 skin=`21150`、VR=`26750`、die=`39000` m°C。
- **观察项/未验证**：20 W 实测偏低但仍在约定容差 `[12.76,21.26] W` 内；quiet/cool 短窗/热惯性下热差有限（无 RPM/`0x79` 读回，不声称读回/RPM）；M2 旧栈恢复演练未执行、suspend/resume 归 M3；M2 完整门禁仍未全关，不标 M2 全量通过/完成。


## 9. M4 用户态对接（离线实现；真机未验证）

- M4 用户态作为只读/受控消费者使用上述 ABI，不新增/修改内核接口：发现 hwmon（`name=panasonic_ec`）并读取 `temp1..5_input` 与 `panasonic_errors`；读取 `panasonic_ownership`、`panasonic_heartbeat`、`panasonic_curve`、`power1_cap` 观测曲线/PL；按策略写 `panasonic_ownership`（`managed`/`firmware`）、`panasonic_heartbeat`（`1`）、`panasonic_curve`（`cool`/`quiet`）、`pwm1_enable`（manual `1`）、`pwm1`（`N` 或 `0` 释放）、`power1_cap`（整数瓦×1e6，3..=20，绝不 0/0xFF）；写 `intel_pstate/no_turbo`（0/1）；读 thermal `TCPU`/`x86_pkg_temp`、RAPL、power_supply、PPD 只读存在性。所有写路径仅此白名单；daemon 不直接访问 EC/ACPI/AML。
- M4-5 安全/策略注记（不改 ABI）：daemon 在启动/漂移重声明/心跳重声明前要求 `panasonic_errors` 六字段可读且 clean（计数全 0、die_source=ok、last_reason∈{none,exit}）并三温度 present 且 <43/<52/<90 °C；历史 thermal/watchdog/acpi_fail/suspend/resume/reboot、计数非零/不完整/degraded/未知 reason 自动保持 FIRMWARE，不写 managed/heartbeat/控制；显式 SIGHUP 仅在 errors 完整、die_source=ok、known reason、温度安全时确认接管并记录 ack 快照（clean 不设 ack），ack 后 errors 快照变化或 ownership 外部改回 firmware 自动回 FIRMWARE，需再显式 SIGHUP。已在 managed 的 sensor loss 保持 cool/释放 manual/no_turbo=1/hold；温度≥临界线由策略 fail-safe + 内核独立保护兜底，但重接管前必须三温度安全。Auto PL 使用 `power1_cap` 动态包络/皮肤 backstop（manual PL 固定），写失败仍 abort 交还 firmware。
- doctor 检查消费 `panasonic_errors` 的 `watchdog_timeouts`/`thermal_trips`/`die_source`/`last_reason`（允许 none/exit/resume/suspend/reboot，thermal/watchdog/acpi_fail/未知/缺失 false）与 acpi/invalid 0；udev `no_turbo` 仅权限规则匹配 cpu* add/change，仅 chgrp/chmod 0664，无值写/脚本/服务/EC 写（真机时序未验证）；打包 scriptlet 严格失败不静默。
- M4 不改变模块 ABI、默认 `FIRMWARE` 语义、M3 心跳/临界保护、模块 sha256（`6bcea743...`）；无自定义 socket/IPC；不写 EPP/platform_profile（PPD 只报告）；`/run/sv/state.json` 是用户态状态文件，不属于内核 ABI。
- **M4-6 真机 ABI 实测摘要（2026-12-23，按授权执行）**：模块 sha256 始终 `6bcea743...` 未变；加载后 hwmon=`/sys/devices/panasonic_ec/hwmon/hwmon8`，默认 `ownership=firmware`/heartbeat 0/curve cool/pwm1=0/pwm1_enable=3/power1_cap=0/min-max 3000000/20000000/errors 0/0/0/0/die_source=ok/last_reason=none；hwmon 写属性 0664 root:sv、读属性 0444、`intel_pstate/no_turbo` 实测 0664 root:sv 且 `sv` 组写 access 通过（实际写入由 daemon 0/1 执行）；daemon 运行后实际 managed/heartbeat1/curve quiet/power1_cap=17000000/pwm1_enable=2/pwm1=0/no_turbo=0/errors 0/0/0/0/die ok/none；stop/rmmod/watchdog 交还显示 firmware/heartbeat0/curve cool/pwm1_enable=3，watchdog SIGSTOP 15–16s 后 watchdog_timeouts=1/last_reason=watchdog，safety gate 保持 FIRMWARE 且 doctor 按新语义 unhealthy，显式 SIGHUP 后 managed 保留历史 errors；模块重载清除历史计数。ABI 语义未改；cold boot/重启后 udev 权限时序、真实高负载热变化、M3 G 跳过项（suspend/resume/AML/真实超温/reboot-shutdown）与 M2 carry-over/旧栈不恢复保留未验证。最终独立 verifier 已确认 M4-6 真机/代码/证据/当前活机状态 PASS；M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称通过）”收口：cold boot/重启后 udev 权限时序、真实高负载/长时热变化 soak、M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）、M2 carry-over/旧栈恢复 waiver（旧栈未恢复）、RPM/Arch 仅静态检查、security 暴露项（`ProtectKernelTunables` 按设计未启用等）、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M5 文档/报告收尾待最终 verifier 快速复核；不宣称 M2/M3 完整通过或 waivers 已通过。
