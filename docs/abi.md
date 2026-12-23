# panasonic-ec ABI（M1 冻结 + M2 受控写入 + M3 安全硬化）

> 状态：M1 只读接口已完成并通过真机只读验收（`docs/gates.md` M1-8）；M2-1/M2-2/M2-3 完成并获独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已通过，M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；曲线短窗热差有限、20W 实测偏低但容差内观察项），不标 M2 全量通过/完成。**M3 离线实现与 host/静态自检已获独立 verifier PASS（接受 `81ec1d7`；证据 `ec/evidence/m3/m3-offline-*.txt`）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过（G 项 SKIPPED，证据 `ec/evidence/m3/real-*.txt`）；M3 真机演练未执行完整全量（仅低风险子集；真实超温/AML 真机注入/reboot-shutdown/suspend-resume 未验证），不标 M3 通过/完成（不标完整通过/完成）；M4–M5 未执行（M1/M2/M3 历史时点记录，后续 M4 最终 PASS、M5 完成与 M6 收口见下）**。M2 carry-over 未验证项（EPLT 受控观测、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）保持未验证；旧栈恢复演练 carry-over 到 M4。
> 依据：`design.md §3.1/§4/§7`；`docs/contract.md §1–§6/§8.4/§9`；`docs/gates.md` M1/M2/M3 状态；`tasks/TASKS.md` M3 契约。
> 当前加载默认即暴露 M2 写属性（0664）与只读属性（0444），归属仍默认 `FIRMWARE`；默认加载本身零 EC 写；非 `MANAGED` 仅拒绝普通控制写（`heartbeat`/`pwm1_enable=1/2`/`pwm1`/`power1_cap`/`panasonic_curve` 等），`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC），`managed` takeover 也会写 EC；临界保护触发即使 FIRMWARE 也可 best-effort handback 写 EC；thermal work 每秒 `EC50` **读**（非写）；零写/交还详见 §4 末段。M2 的 `allow_writes` 解锁参数已移除（M1/M2 历史 ABI 保留说明，不返工历史证据）。
> M4 当前状态：**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/活机状态 PASS），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口；M4 离线实现/门禁/证据完成（M4-5 `7e2e076` verifier PASS 接受 `7e2e076`+`a141b1f`；M4-6A/6B 真机部署/权限/服务/CLI/`systemd-analyze security` 3.9 OK/故障演练/soak 1994s 384 样本/回滚/重装/184s 36 样本短观察通过；M4-6D `fb6c934`、M4-6E `916ff70` 已推送）。保留 waiver/carry-over：cold boot/重启后 udev/no_turbo 时序（**已由 M6D 真机 56 cold boot 验证关闭**）；真实高负载/长时热 soak（M6-3 因 VR 51.25 °C 硬停止线于 185.3 s 安全停止，waiver 保留）；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active（PID 848）、managed/balanced/17 W/no_turbo=0/errors clean/doctor healthy，旧 `sv` 栈保持卸载未恢复。M5 文档/报告完成（`docs/upstream.md`、`docs/test-report.md`、`sv-tray` defer/not implemented；无待 verifier）。**M6 当前状态（2026-12-23）**：M6-1 PASS；M6B PASS（独立 verifier；`sv 0.1.0-2`、`Depends: systemd, dkms`、DKMS-only 无静态模块、当时 48/56 DKMS installed；当前仅 56 installed，48 内核/headers 于 2026-12-23 07:59 被用户 purge，当前仅 `7.0.0-56-generic`、无 48 备用）；M6C/M6D PASS（独立 verifier；真实 cold boot 进入 `7.0.0-56-generic`、新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`、PID 848 `sv:sv` 无 CAP、hwmon6 权限 `0664 root:sv`+sv 写测试 rc0、managed/heartbeat1/errors clean/doctor healthy、AC 在线 balanced/17 W/no_turbo=0）；M6-3 NOT MET（waiver 保留）；M6-4 PARTIAL（真实 suspend/resume 与 FIRMWARE hold/显式 reload 恢复验证；RTC 可控自唤醒未验证，waiver 保留）；cold boot 时序 waiver 关闭；M6E 文档收口见 `ec/evidence/m6/m6e-final-commit.txt`；M6F 纯文档收口（当前仅 56/无 48 备用，不改证据/系统/代码）。M4/M6 不改变本文件冻结的内核模块 ABI 与源码（C `d4733d9f...`/header `d6fab01b...`）；历史 48 预编译模块 sha256=`6bcea743...`，当前 DKMS 模块哈希/路径见 §10；M2/M3 仍未完整通过，不宣称 M0–M6 全部完整通过。**

> **P1 当前状态（2026-12-23，纯离线）**：P1 离线实现与离线门禁已完成（**P1 离线实现、未真机加载/验证**）；新增受控属性 `panasonic_pl1_w`/`panasonic_pl2_w`（含旧 `power1_cap` 兼容映射）与 `panasonic_vendor_perf`（受控 on/off），语义/序列/失败/交互见 §11。**未加载模块、未写 EC/ACPI/AML、未部署**；当前活机仍运行旧模块 `panasonic-ec/0.1.0`（`7.0.0-56-generic` DKMS，sha 见 §10）与 `sv 0.1.0-2`；`docs/abi.md §1–§10` 已验事实/历史哈希不改写；P1 离线测试证据见 §11（`ec/evidence/p1/`）。

## 1. 名称、模块参数与 sysfs 位置

| 项 | 值（M3） |
|---|---|
| 模块对象 | `panasonic-ec.ko`（`obj-m := panasonic-ec.o`） |
| 加载参数 | **仅一个**：`heartbeat_timeout`（`module_param_named(heartbeat_timeout, ..., int, 0444)`），默认 `15`，允许 `5–30` 秒；init 对 `<5`、`>30`、`0`、负值返回 `-EINVAL`。无 `allow_writes` 参数，无任何放宽 DMI/PL/曲线/安全上限/关闭保护的参数。 |
| `modinfo -F name`/license | `panasonic_ec` / `GPL` |
| hwmon 器件 `name` | `panasonic_ec` |
| 父设备 | root device `panasonic_ec` |
| sysfs 位置 | `/sys/devices/panasonic_ec/hwmon/hwmonN`（编号动态；M1-8 实测为 `hwmon8`） |
| 属性权限 | 写属性 `0664`（root/组可写）；只读属性 `0444`。hwmon 规则仍仅 `chgrp -R sv /sys%p`，组 `sv` 由 M4 创建。M4 另加 `intel_pstate/no_turbo` 仅权限规则（`chgrp sv` + `chmod 0664`，因默认 `0644 root:root`；无值写/无脚本/无服务/无 EC 写）；真机启动/驱动加载时序与 `sv` 组写权限在 M4 reload/模块重载与 **M6D 真实 56 cold boot** 已验证（`0664 root:sv`、`sv` 写测试 rc0），cold boot 时序 waiver 关闭；其他硬件/BIOS/内核实测仍待扩展。 |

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
- doctor 检查消费 `panasonic_errors` 的 `watchdog_timeouts`/`thermal_trips`/`die_source`/`last_reason`（允许 none/exit/resume/suspend/reboot，thermal/watchdog/acpi_fail/未知/缺失 false）与 acpi/invalid 0；udev `no_turbo` 仅权限规则匹配 cpu* add/change，仅 chgrp/chmod 0664，无值写/脚本/服务/EC 写（**M6D 56 cold boot 已实测权限/写 access 通过，cold boot 时序 waiver 关闭**）；打包 scriptlet 严格失败不静默（M6B DKMS-only `0.1.0-2` 打包已测试；RPM/Arch 静态骨架卸载顺序限制见 `packaging/README.md`）。
- M4 不改变模块 ABI、默认 `FIRMWARE` 语义、M3 心跳/临界保护、模块 sha256（`6bcea743...`）；无自定义 socket/IPC；不写 EPP/platform_profile（PPD 只报告）；`/run/sv/state.json` 是用户态状态文件，不属于内核 ABI。
- **M4-6 真机 ABI 实测摘要（2026-12-23，按授权执行）**：模块 sha256 始终 `6bcea743...` 未变；加载后 hwmon=`/sys/devices/panasonic_ec/hwmon/hwmon8`，默认 `ownership=firmware`/heartbeat 0/curve cool/pwm1=0/pwm1_enable=3/power1_cap=0/min-max 3000000/20000000/errors 0/0/0/0/die_source=ok/last_reason=none；hwmon 写属性 0664 root:sv、读属性 0444、`intel_pstate/no_turbo` 实测 0664 root:sv 且 `sv` 组写 access 通过（实际写入由 daemon 0/1 执行）；daemon 运行后实际 managed/heartbeat1/curve quiet/power1_cap=17000000/pwm1_enable=2/pwm1=0/no_turbo=0/errors 0/0/0/0/die ok/none；stop/rmmod/watchdog 交还显示 firmware/heartbeat0/curve cool/pwm1_enable=3，watchdog SIGSTOP 15–16s 后 watchdog_timeouts=1/last_reason=watchdog，safety gate 保持 FIRMWARE 且 doctor 按新语义 unhealthy，显式 SIGHUP 后 managed 保留历史 errors；模块重载清除历史计数。ABI 语义未改；cold boot/重启后 udev 权限时序后由 M6D 关闭；真实高负载热变化（M6-3 提前安全停止）、M3 G 跳过项与 M2 carry-over/旧栈不恢复保留未验证。最终独立 verifier 已确认 M4-6 真机/代码/证据/当前活机状态 PASS；M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称通过）”收口：cold boot/重启后 udev 权限时序、真实高负载/长时热变化 soak、M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）、M2 carry-over/旧栈恢复 waiver（旧栈未恢复）、RPM/Arch 仅静态检查、security 暴露项（`ProtectKernelTunables` 按设计未启用等）、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M5 文档/报告完成（无待 verifier）；M6 见 §10；不宣称 M0–M6 全部完整通过、M2/M3 完整通过或 waivers 已通过。

## 10. M6 实测注记（2026-12-23；ABI 与源码未变）

- **冻结 ABI/源码未变**：`docs/abi.md §1–§6` 的 sysfs 名称/权限/状态机/阈值/参数（唯一 `heartbeat_timeout` 5–30/默认 15）与 M1–M3 实现一致；`kernel/panasonic-ec/panasonic-ec.c` sha256 `d4733d9f6a5e8663f2529d2543b5772871749a57bbbfd7ab81f781375e393c66`、`panasonic-ec-core.h` sha256 `d6fab01b17d1e354fcd3c410315f79f729c6e93382654eaff62b4edb9cea9cdc` 未变；无新模块参数/写路径/用户态 ABI 变更。`sv 0.1.0-2`（`Depends: systemd, dkms`）仅改 DKMS 打包，不改变 ABI。
- **DKMS 模块（M6B/M6D 当时；48 后于 2026-12-23 07:59 被用户 purge，当前仅 56 installed、无 48 备用）**：无静态 `extra/panasonic-ec.ko`；**当时（M6B/M6D 历史时点）** 48 `/lib/modules/7.0.0-48-generic/updates/dkms/panasonic-ec.ko.zst` sha256 `5f5ba5d1c3cb9630020cc024db2e1a2f7479c3a16bee1f15065274e114645310`（解压 `cb8c012429fee6c4805bc5c0150f61080cbe179cf837a52c5696120b9474f9f4`），vermagic `7.0.0-48-generic`；**当前** 56 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst` sha256 `64cbf0d61d0f0ee4b222554b92eadf9887dc43d28da7ac481c7b5eb38364c17c`（解压 `21fc3a62ecf0622ae6521a1b24ef10f8e2273304c08b0efe4af1433b60c38c67`），vermagic `7.0.0-56-generic`；`modinfo name=panasonic_ec`/license `GPL`/`heartbeat_timeout` 参数正常；**当时** 48/56 均 installed、48 保留 Advanced 备用（历史 hash 保留说明；当前仅 56 installed、无 48 备用，未重装任何内核）。
- **56 cold boot（M6D，独立 verifier PASS；M6C/M6D 历史时点，当时 48 仍备用，后于 2026-12-23 07:59 被用户 purge）**：真实 cold boot 进入 `7.0.0-56-generic`，新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`；`systemd-modules-load` 07:22:50 自动加载 `panasonic_ec`（早于 `sv.service` 07:22:52）；`acpi_call` 不加载、`/proc/acpi/call` 不存在；hwmon6 注册 `name=panasonic_ec`，写属性与 `no_turbo` `0664 root:sv`、读属性 `0444 root:sv`、`sv` 组写测试 rc0；`sv.service` PID 848 `sv:sv`（UID/GID 974）无 CAP、NRestarts=0、state managed/ownership managed/heartbeat1/errors 0/0/0/0/die_source=ok/last_reason=none、doctor exit0 healthy；初始 AC=0 电池策略 `power-saver/10W/no_turbo=1/quiet`，插回 AC 后 `balanced/17W/no_turbo=0/on_battery=false`；旧栈保持卸载/备份未改/未恢复。**cold boot/重启后 udev/no_turbo 时序 waiver 关闭**。观察：本地 MOK key 未 enrolled/Secure Boot disabled/Setup Mode → taint/module verification failed 日志，启动早期 `die_source` warning 后恢复 ok；未验证 MOK 签名/enrollment。
- **M6-4 suspend/resume 行为实测（PARTIAL）**：真实 s2idle suspend/resume（`PM: suspend entry` 06:32:42 → `PM: suspend exit` 06:38:35）；唤醒后按 §6 保持 `FIRMWARE`（`ownership=firmware`/`heartbeat=0`/`pwm1_enable=3`/`curve=cool`/`pwm1=0`、errors 0/0/0/0/die_source=ok/`last_reason=resume`，daemon 不自动 managed；state 冻结快照 `last_reason=suspend` 与 sysfs `resume` 差异已记录），显式 `systemctl reload sv`（SIGHUP，非 restart）后恢复 managed/heartbeat1/curve quiet/pl 10 W（当时电池）/errors clean/doctor healthy 并稳定；RTC 可控自唤醒未验证（实际睡眠 ~353 s/唤醒源未明），保留 waiver。
- **M6-3 满载 soak（NOT MET）**：8 核满载 185.3 s 时 VR 51.25 °C 触发外部硬停止线安全停载，未达 30–60 min/≥340 样本；观测到自动升档 balanced→performance/17→20 W @10 s、PL 20→19 W @180 s 与停载冷却回 balanced/17 W；errors 全程 clean/无 trip；未触发 ABI 临界保护（阈值 skin/VR/die 为 43/52/90 °C 连续 3 次，停止线更保守）。长时满载热 soak waiver 保留，不宣称冷启动后长期负载已验证。
- **阶段边界**：不宣称 M0–M6 全部完整通过；M6-3/M6-4 waiver、M2 carry-over/旧栈恢复、M3 G 跳过项、真实高负载/长时热 soak、RPM/Arch 实际构建、security 暴露项、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查与其余 M2 硬件验证项保留；M5 文档完成/未提交 upstream。当前环境仅 `7.0.0-56-generic`（DKMS 仅 56 installed，无 48 备用；48 内核/headers 于 2026-12-23 07:59 被用户 purge，未重装任何内核）。

## 11. P1 受控 ABI 扩展（P1 离线实现；未真机加载/验证）

> **状态声明**：本节为 **P1 离线实现**（纯离线 host/静态/构建门禁）；**未真机加载、未真机验证、未部署**。当前活机仍运行旧模块 `panasonic-ec/0.1.0`（`7.0.0-56-generic` DKMS）与 `sv 0.1.0-2`；§1–§10 的 M1–M3 已验证 ABI/安全语义/历史哈希不变。以下新属性/语义在真机验证前不得写成已真机验证。

### 11.1 新增 sysfs 属性（同 `/sys/devices/panasonic_ec/hwmon/hwmonN/`，0664）

- **`panasonic_pl1_w`、`panasonic_pl2_w`**（0664）：读 `%d\n`，为最后成功声明的整数瓦；从未成功写入为 `0`；两者独立读取（旧 `power1_cap` 读 `pl1_w × 1,000,000` µW，0 表示未声明；`power1_cap_min/max` 仍只读 `3000000`/`20000000`）。写需 `MANAGED`（否则 `-EPERM` 零 EC 写、状态不变）；仅接受十进制整数 `[3,20]`（允许单个尾随 `\n`）；`0`、`0xFF`/`255`、越界 `2`/`21`、非整数、空、额外字节、多换行、溢出均 `-EINVAL` 零 EC 写、状态不变。
- **原子 pair**：每次成功写提交 `(pl1_w, pl2_w)`；写一侧时另一侧未声明（0）则镜像为本次值，否则保留另一侧最后成功声明值；序列 `SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,current_curve,0) → EC88(B5,0xCA,pl1,0x0A) → EC88(B5,0xCB,pl2,0x00)`（整段持单 mutex；**不调用 `Fsl(0)`**，保留手动 `_FSL`/pwm 状态；绝不写 PL `0`/`0xFF`）；成功更新 pair、`pl_active=1`（兼容镜像 `last_pl_w=pl1`），不改变 curve/pwm_mode/override。
- **旧 `power1_cap` 兼容**（0664，接口不变）：写仅接受 `[3,20]` 整数瓦精确 µW（`parse_pl_uw`），经同一 pair 序列提交 `(W,W)` 并更新两属性，读回 `W×1,000,000`；拒绝规则与旧行为不变。
- **`panasonic_vendor_perf`**（0664）：读 `on\n`/`off\n`（默认 `off`）；写仅字面 `on`/`off`（可带单个尾随 `\n`），其他/大写/空/多字节 `-EINVAL` 零 EC 写、状态不变；写需 `MANAGED`（否则 `-EPERM` 零写）；同状态写幂等成功且零 EC 写；不暴露裸 `0xFF`/`SEPL(0)` 属性或任意值。

### 11.2 序列、失败与交互

- `vendor_perf=on` 序列：`Fsl(0) → SEFM(0x00) → SEPL(0x00) → EC88(B5,0x79,current_curve,0)`；成功 `vendor_perf=on`、`pwm_mode=2(AUTO)`、`override_pct=0`、`pl_active=0`，声明 pair 保留（供读/off 重发）。`CEFM=0x0`/`EPLE=0x0` 仅属后续真机/受控观测项，**不声称寄存器读回**。
- `vendor_perf=off` 序列：`SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,current_curve,0)`；已声明 PL 对（两者均非 0）追加 `EC88(B5,0xCA,pl1_w,0x0A) → EC88(B5,0xCB,pl2_w,0x00)`；**不调用 `Fsl(0)`**；成功 `vendor_perf=off`（有声明对 `pl_active=1`，否则 0），pair 不变。
- `vendor_perf=on` 期间交互：有效 `panasonic_pl1_w`/`panasonic_pl2_w`/`power1_cap` 写自动执行同一 PL 5-op 序列离开 0xFF 并置 `vendor_perf=off`、`pl_active=1`、提交新 pair（不调用 `Fsl(0)`）；无效写仍 `-EINVAL` 零写且 vendor 保持 on；`pwm1_enable=1` 与 `pwm1=1..100` 返回 `-EPERM` 零 EC 写、状态不变（vendor 保持 on）；旧 `LeaveManual` 行为由 P2 daemon 以“先写 `panasonic_vendor_perf=off` 离开 0xFF，再写 `pwm1_enable=1`+`pwm1=N` 重take manual speed”实现，模块 ABI 不提供组合操作；`pwm1=0`/`pwm1_enable=2` 允许并执行 `Fsl(0) → EC88(B5,0x79,current_curve,0)`（成功后 `override_pct=0`、`pwm_mode=2(AUTO)`、vendor 保持 on）；`panasonic_curve` 允许并执行 `Fsl(0) → EC88(B5,0x79,new_curve,0)`（成功后更新 curve、`override_pct=0`、`pwm_mode=2(AUTO)`、vendor 保持 on）；`panasonic_heartbeat=1` 允许并刷新心跳、vendor 保持 on。
- `pwm1_enable=3`/`ownership=firmware` 走既有 4-op handback（`Fsl(0)→SEFM(0)→SEPL(1)→cool`）并 `vendor_perf=off`、`FIRMWARE`；`ownership=managed` 走 4-op handback+takeover 并 `vendor_perf=off`，成功 managed/auto/cool/override 0/pl_active 0、声明 pair 保留；心跳超时/临界触发/`suspend`/`resume`/`reboot`/`exit`/`rmmod` 均走既有 fail-safe/handback（含 `SEPL(1)` 离开 0xFF）并 `vendor_perf=off`。
- **失败语义**：PL 双值/vendor on/off/vendor 下交互任何 AML/EC88 失败（含每一步注入）立即停（不重试）、计错、`last_reason=acpi_fail`、既有 fail-safe 序列 `Fsl(0)→SEFM(0)→SEPL(1)→EC88(0x79,cool,0)`、进入 `FIRMWARE`、`pl_active=0`、`vendor_perf=off`、`curve=cool`、`override_pct=0`、`pwm_mode=3`、清心跳/streak、返回 `-EIO`；**声明值 `(pl1_w,pl2_w)` 不提交请求值也不回滚，保持请求前最后成功声明 pair**；校验失败 `-EINVAL`/`-EPERM` 零 EC 写、状态完全不变。
- `panasonic_errors` 六字段格式/顺序不变（`acpi_errors`/`invalid_temp`/`watchdog_timeouts`/`thermal_trips`/`die_source`/`last_reason`）；不新增 errors 字段，不新增模块参数（唯一 `heartbeat_timeout` 5–30/默认 15 不变）。
- **安全边界不变**：白名单 AML/命令 `0xB5`/寄存器 `0x79`/`0xCA`/`0xCB`；5 次 `acpi_evaluate_integer` 调用不变；单 mutex/临界保护 skin≥43000/VR≥52000/die≥90000 连续 3 次/PM/reboot/rmmod 语义不变；DMI `CFSV1*` fail-closed 不变。

### 11.3 EPP / `no_turbo` / `platform_profile`（不扩模块 ABI）

- 模块**不新增** EPP/`no_turbo`/`platform_profile` 属性或 AML 路径，不引用 `energy_performance_preference`/`platform_profile`；`no_turbo` 与 EPP 由 P2/P4 daemon 经 udev 仅权限规则规划直接写（P4 实际规则/目标路径另行冻结并 `udevadm verify`）；保留旧 `epp_for`/AC 边沿语义与 `platform_profile`/PPD 只读、不写 `platform_profile`、不竞争 PPD 所有权。

### 11.4 P1 离线测试与证据（未真机）

- 新增 `tests/p1/test_panasonic_ec_p1.c`（host `-Wall -Wextra -Werror`，覆盖解析/零写拒绝/PL pair 序列/每步失败注入/vendor on/off/交互/生命周期）与 `tests/p1/check_static.py`（静态权限/序列/白名单/无新参数/无 EPP/旧 token）；接入 `scripts/m3-offline-check.sh`；`tests/m3/check_static.py` 与 `scripts/m4-offline-check.sh` 行数改为非阻断报告；既有 M1/M2/M3 host 回归保持通过。
- 证据：`ec/evidence/p1/p1-baseline.txt`、`p1-build.log`、`p1-modinfo.txt`、`p1-selftest.txt`、`p1-static.txt`、`p1-offline-m3.log`、`p1-offline-m4.log`、`p1-sha256sum.txt`、`p1-doc-fix-check.txt`、`p1-live-readonly.txt`、`p1-git-check.txt`（提交阶段）。**以上均为离线结果，不构成真机验证。**
