# panasonic-ec ABI（M1 冻结 + M2 受控写入，离线实现）

> 状态：M1 只读接口已完成并通过真机只读验收（`docs/gates.md` M1-8）；**M2-1/M2-2/M2-3 完成并经独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过（详见 `real-write-summary.txt`，摘要见 §8）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；曲线短窗热差有限、20W 实测偏低但容差内为观察项），不标 M2 全量通过/完成；M3–M5 未执行**（详见 `docs/gates.md` 与 `ec/evidence/m2/real-write-*.txt`）。M3 的 `panasonic_heartbeat`/watchdog/临界保护/suspend-resume 均为 **not implemented（M3 延迟）**。
> 依据：`design.md §3.1/§4/§7`；`docs/contract.md §1–§6/§8.4/§9`；`tasks/TASKS.md` M2 离线契约；`docs/gates.md` M2 当前状态。
> 默认加载（`allow_writes=0`）保持 M1 只读兼容；仅在显式 `allow_writes=1` 时暴露 M2 写 ABI。

## 1. 名称与 sysfs 位置

| 项 | 值 |
|---|---|
| 模块对象 | `panasonic-ec.ko`（`obj-m := panasonic-ec.o`） |
| 加载参数 | 仅一个：`module_param_named(allow_writes, ... , int, 0444)`，默认 `0`；仅 `0`/`1` 合法 |
| `modinfo -F name` | `panasonic_ec` |
| `modinfo -F license` | `GPL` |
| hwmon 器件 `name` | `panasonic_ec` |
| 父设备 | root device `panasonic_ec` |
| sysfs 位置 | `/sys/devices/panasonic_ec/hwmon/hwmonN`（M1-8 本机实测为 `hwmon8`；编号动态） |
| 属性组 | 与 hwmon 标准属性同在 `hwmonN/` 下；M2 写属性使用 0664，只读属性 0444 |

## 2. DMI 白名单（fail-closed）

- 仅接受 DMI `product_name` 以 `CFSV1*` 开头（`CFSV1` 前缀匹配）；空、缺失或其他型号返回 `-ENODEV`，不注册 sysfs、不调用 ACPI 评估。
- `init` 执行顺序：校验 `allow_writes` 仅 0/1 → DMI 检查 → `acpi_get_handle` 命名空间解析（EC0，解锁时另解析 `\_SB.PC00.LPCB.EC0.TFN1._FSL`）→ root device/hwmon 注册；init/exit 本身不调用任何 ACPI 评估方法。
- 没有可放宽 DMI 白名单、PL 范围、曲线或安全上限的模块参数；跨 SKU/BIOS 兼容性保留为 M2+ 验证清单，白名单不放宽。

## 3. 锁定模式（默认 `allow_writes=0`，M1 只读兼容）

- 仅暴露 M1 只读属性集（5 路温度 + vendor 只读），**no write path**、**no fan1_input**，不存在 `pwm1`/`pwm1_enable`/`power1_cap`/`power1_cap_min`/`power1_cap_max`/`panasonic_curve`/`panasonic_heartbeat`。
- `panasonic_ownership` 为 0444 只读，恒显示 `firmware\n`；内部状态保持 `FIRMWARE`，不提供任何 store 属性。
- 写回调（即使未注册）入口按 `allow_writes != 1` 返回 `-EPERM`，零 ACPI/EC 写。
- init 只做 DMI 检查、EC0 命名空间解析与注册；exit 不调用任何 ACPI 写/评估方法。
- **5 路 M1 hwmon 温度**（全部 0444，`.is_visible` 仅允许 `hwmon_temp_input`/`hwmon_temp_label`，恰好 5 个 `HWMON_T_INPUT | HWMON_T_LABEL` 通道）：

| 属性 | 来源寄存器（`EC50(reg)`） | `label` |
|---|---|---|
| `temp1_input` | `0x66` | `memory` |
| `temp2_input` | `0x60` | `skin1` |
| `temp3_input` | `0x61` | `skin2` |
| `temp4_input` | `0x70` | `vr` |
| `temp5_input` | `0xA1` | `charger1` |

- 温度换算：每次 read 经 `EC50(reg)` 实时读取；`raw == 0xFFFF` 或 `raw >= 0x1088` 无效（`-EIO`、累加 `invalid_temp`）；`raw < 0x0AAC` 替换为 `0x0B10`；有效 `millidegC = raw*100 - 273150`，可输出有效范围 `[50, 149950]` m°C（`0.05–149.95 °C`；低温替换得 `10050 m°C / 10.05 °C`）。
- 只读 vendor 属性（0444）：`panasonic_cefm`/`panasonic_eple`/`panasonic_pen1`/`panasonic_pen2`（读 `CEFM`/`EPLE`/`PEN1`/`PEN2`，输出 `0x%llx\n`）与 `panasonic_errors`（固定两行 `acpi_errors=<u64>\ninvalid_temp=<u64>\n`，读不重置）。

## 4. M2 解锁模式（`allow_writes=1`）

显式加载 `insmod panasonic-ec.ko allow_writes=1` 解锁；默认 `allow_writes=0` 永不暴露本表写属性。写属性权限 `0664`（root 可写；现有 udev 规则 `chgrp -R sv /sys%p` 使 M4 的 `sv` 组可写），只读属性 `0444`。`power1_cap_min`/`power1_cap_max` 仅解锁时可见。

| 属性 | 权限 | 读写语义 |
|---|---|---|
| `panasonic_ownership` | 0664 | 读 `firmware\n` 或 `managed\n`；写仅 `firmware`/`managed`（允许末尾换行），其他 `-EINVAL` 零写。写 `managed` 执行 takeover 序列 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(0xB5,0x79,cool=0x00,0)`，进入 `MANAGED`、`pwm1_enable=2(auto)`、curve=cool、override=0、PL 未激活；写 `firmware` 执行交还序列 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(0xB5,0x79,0x00,0)`，进入 `FIRMWARE`、`pwm1_enable=3`、curve=cool、override=0、PL 未激活。`last_pl_w` 保留上次声明值（初始 0；仅读回展示，不伪造硬件读回）。 |
| `pwm1_enable` | 0664 | 读 `1`=manual、`2`=auto curve、`3`=firmware handback；写仅接受 `1`/`2`/`3`，其他 `-EINVAL` 零写。写 `1` 需 `MANAGED`，仅切 manual，无 AML 写；写 `2` 需 `MANAGED`，执行 `Fsl(0) → EC88(0xB5,0x79,current_curve,0)` 并回 auto、override=0；写 `3` 等同 `ownership=firmware` 交还序列并进入 `FIRMWARE`。 |
| `pwm1` | 0664 | 读缓存 override 百分比 `0–100`（非硬件读回）；写仅 `allow_writes=1` 且 `MANAGED`：`0` 释放 `_FSL` 并回 auto（`Fsl(0) → EC88(0xB5,0x79,current_curve,0)`，override=0）；`1–100` 需 `pwm1_enable=1` manual，执行 `TFN1._FSL(n)`（仅一次，`_FSL` 值 0 只用于释放）；`>100`/负/非数字 `-EINVAL` 零写。**取代 M1 预留的 0–255 标度，M2 采用 0–100 百分比语义**。 |
| `power1_cap` | 0664 | 读返回上次声明的整数瓦 × `1,000,000` µW（初始 `0`；非硬件读回）；写需 `MANAGED`，仅接受 `[3,20]` 整数瓦的精确 µW（`3,000,000` 的整数倍、`3≤W≤20`，即 `3000000`..`20000000`）；`0`/越界/非整数瓦/解析失败 `-EINVAL` 且零 EC 写。有效写序列 `SEFM(0x00) → SEPL(0x01) → EC88(0xB5,0x79,current_curve,0) → EC88(0xB5,0xCA,W,0x0A) → EC88(0xB5,0xCB,W,0x00)`（无 `Fsl(0)`，保留手动 override）；PL1=PL2=W、PL1 高字节 `EPLT=0x0A`、PL2 高字节 `0x00`；绝不写自定义 PL `0x00` 或 `0xFF`。 |
| `power1_cap_min` | 0444 | 常量 `3000000`（µW）；仅解锁可见。 |
| `power1_cap_max` | 0444 | 常量 `20000000`（µW）；仅解锁可见。 |
| `panasonic_curve` | 0664 | 读 `cool\n`/`quiet\n`；写仅 `cool`/`quiet`（允许末尾换行），其他 `-EINVAL` 零写；需 `MANAGED`，序列 `Fsl(0) → EC88(0xB5,0x79,curve,0)`（cool=`0x00`、quiet=`0x05`），更新 curve、override=0、回 auto。`0x02`/`0x0D+` 等不在 M2 ABI。 |
| `panasonic_heartbeat` | — | **not implemented**（M2 不注册，不伪造）；M3 才实现心跳/看门狗。 |

- 仅允许以下命名 AML 操作：读 `EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`；写 `EC88`（命令仅 `0xB5`，目标寄存器仅 `0x79`/`0xCA`/`0xCB`）、`SEFM`、`SEPL`、`TFN1._FSL`（`_FSL` 0 或 1–100）。不暴露裸寄存器/任意 AML 字符串/`acpi_evaluate_object`；只经 `acpi_evaluate_integer` 并检查 ACPI status 与 `EC88` 错误 sentinel `0xFFFFFFFF`（其他 AML 亦拒绝 `0xFFFFFFFF` 哨兵）。
- 顺序内建为命名操作：改曲线前先 `Fsl(0)`；含 `SEFM` 的事务后重写期望曲线；含 `SEPL` 且存在自定义 PL 的事务后重发 PL；PL 写保留手动 `_FSL` 覆盖（不调用 `Fsl(0)`）。
- 时序/锁：所有读/写 ACPI 调用由同一 mutex 串行化；多步写序列整段持锁，不与读/写交错，执行回调内不重复加锁；无 workqueue/timer/后台轮询/心跳看门狗/临界保护/suspend-resume（M3 延迟）。
- **校验失败与失败回退**：`-EINVAL`/`-EPERM` 在任何写调用前返回，零 EC 写、状态不变；有效写序列任一步 ACPI 失败或 `EC88` 返回 `0xFFFFFFFF` → 立即标记 `FIRMWARE`（清 override/active PL、curve=cool、mode=firmware），尝试**一次** best-effort 交还 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(0xB5,0x79,0x00,0)`，不重试原操作，交还失败同样计错，返回 `-EIO`。任何 ACPI 评估/写失败均计入 `acpi_errors`。
- `exit`：仅在 `allow_writes=1` 且处于 `MANAGED` 时做一次 best-effort 交还；`allow_writes=0` 时 exit 不调用任何 ACPI 写/评估。
- M3 延迟项：`panasonic_heartbeat` 与心跳看门狗、临界温度保护、suspend/resume 唤醒重发回调均未实现，M2 不声称已验证。

## 5. M1/M2 只读错误与权限边界

- 只读属性：无效温度样本、ACPI 失败或未初始化返回 `-EIO`，不伪造值；`panasonic_errors` 两行格式不变（`acpi_errors`/`invalid_temp` 单调累加，读不重置）。
- 所有 M2 写属性仅解锁时可见；锁定模式无写属性、写回调入口拒绝 `-EPERM`；M2 写属性 0664，只读属性 0444。
- 不提供任意 AML 字符串执行、裸端口、直接 EC 端口访问、`acpi_call`、`/proc/acpi/call` 或 M3/M2+ 功能；不引用旧栈、不调用用户态服务。

## 6. udev 规则（`systemd/70-panasonic-ec.rules`）

- 匹配：`SUBSYSTEM=="hwmon"`, `ATTR{name}=="panasonic_ec"`（`ACTION=="add|change"`）。
- 授权：`RUN+="/usr/bin/chgrp -R sv /sys%p"`，仅调整该 hwmon 目录组为 `sv`（M4 才创建 `sv` 组；M1/M2 真机按 root 读写，不安装规则）。
- 规则不启动脚本/服务、不写 EC/ACPI；不改属性 mode；`0664` 由驱动属性本身决定，组权限仅辅助 M4 的 `sv` 组写入；规则保持 `udevadm verify` 通过。

## 7. 安全边界汇总

- DMI `CFSV1*` fail-closed，白名单不放宽；`allow_writes` 默认 0，仅 1 解锁，无放宽安全上限的参数；PL 整数瓦 `[3,20]`、EPLT=`0x0A`、曲线仅 cool/quiet、`_FSL` 仅 0/1–100；M2 默认锁定保持 M1 只读兼容与零写能力。
- M3+（心跳看门狗/临界保护/suspend-resume/`panasonic_heartbeat`）与 M2+ 真机验证项仍未实现/未验证；M2-4A 真机写 EC 步骤 0–6 已通过（实际摘要见 §8），M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3），不标 M2 全量通过/完成；M3–M5 未执行。

## 8. M2 真机写 EC 步骤 0–6 验收摘要（2026-12-22）

> 实际执行记录见 `ec/evidence/m2/real-write-{precheck,step0-locked,step1-managed,step2-curve,step3-pwm,step4-pl,step4-rapl,step5-handback,step6-rmmod,summary}.txt`；本节仅摘要，不替代原始证据。

- **结果**：M2-4A 按长期授权执行步骤 0–6 全部通过；默认锁定只读兼容、解锁 ABI、MANAGED takeover、曲线、`pwm1`/`_FSL`、PL 10/5/20 W、auto/handback 与 `rmmod` 交还均符合冻结 ABI；未触发 fail-safe。
- **实测数值**：`pwm1=1/50/100` → `panasonic_pen1=0x1/0x32/0x64`；PL 10/5/20 W 均保留 manual 50%（`PEN1=0x32`、`PEN2=0x0`、`CEFM=0x0`、`EPLE=0x1`）；RAPL 10 W=`9.96219 W`、5 W=`4.96277 W`、20 W=`14.66970 W`；固件 handback 基线=`9.96368 W`，额外 20 W→handback=`15.34506 W`→`9.96382 W`，`rmmod` 后=`9.96249 W`（均通过约定容差）。全程 `panasonic_errors=0/0`，最高温度 skin=`21150`、VR=`26750`、die=`39000` m°C（低于停止线），无新 dmesg 错误/WARN/Oops。
- **观察项/未验证**：20 W 实测 14.670 W 低于旧参考 17.01 W 约 2.34 W 但仍在约定容差 [12.76,21.26] W 内；quiet/cool 短窗/热惯性下无可观热差（无 RPM/`0x79` 读回，不声称读回/RPM）；`design.md §6 M2` 旧栈恢复演练未执行、suspend/resume 归 M3 未执行；其余 M2 硬件验证项保持未验证。因此 **M2 完整门禁仍未全关，不标 M2 全量通过/完成；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）**；M3–M5 未执行。
