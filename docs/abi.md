# panasonic-ec ABI（M1 冻结）

> 状态：M1 只读接口冻结版（2026-12-22）。M1 离线构建/静态检查/host 自检/udev verify 与 M1-7 `hwmon_ops` 可见性修复已完成；2026-12-22 M1-8 真机只读重试**通过**（`insmod` exit 0、`hwmon8` 5 路温度/标签、4 个 AML 状态、ownership、errors 0/0、444 只读/无写属性、温度对照差值 0 m°C、`rmmod` exit 0 无残留），真机验收已通过；M2+ 写接口仍未实现（详见 `docs/gates.md` 与 `ec/evidence/m1/real-retry-*.txt`；M1-5 首次加载失败与 M1-7 修复记录保留在 `ec/evidence/m1/real-load-*.txt`、`m1-7-fix-*.txt`）。
> 依据：`design.md §3.1/§4/§7`；`docs/contract.md §1–§6/§8.4/§9`；`docs/gates.md` M1 当前状态。
> M1 模块只读；写属性和任何写 EC 路径属于 M2+，**在 M1 不存在**。

## 1. 名称与 sysfs 位置

| 项 | 值 |
|---|---|
| 模块对象 | `panasonic-ec.ko` |
| Kbuild | `obj-m := panasonic-ec.o` |
| `modinfo -F name`（实测构建结果） | `panasonic_ec` |
| `modinfo -F license` | `GPL` |
| hwmon 器件 `name` | `panasonic_ec`（hwmon 名称不能含 `-`） |
| 父设备 | root device `panasonic_ec`（`root_device_register("panasonic_ec")`） |
| 预期 sysfs 路径 | `/sys/devices/panasonic_ec/hwmon/hwmonN`（`hwmonN` 在注册时由内核分配；M1-8 本机实际注册为 `hwmon8`，编号随系统动态变化） |
| vendor 属性位置 | 与标准属性同在 `hwmonN/` 下，全部以 `panasonic_` 前缀命名，不伪装标准 hwmon |

## 2. DMI 白名单（fail-closed）

- 仅接受 DMI `product_name` 以 `CFSV1*` 开头（`SUPPORTED_PREFIX = "CFSV1"`）；空、缺失或其它型号一律拒绝。
- 模块 `init` 在**任何 ACPI 方法调用之前**读取 `dmi_get_system_info(DMI_PRODUCT_NAME)` 并用纯函数 `panasonic_ec_dmi_allowed()` 检查；非 `CFSV1*`/空/缺失直接返回 `-ENODEV`，不注册 sysfs、不调用 ACPI。
- `CFSV1` 本身允许（前缀匹配）；`XCFSV1-2`、`cfsv1-2`、`CFSV2-1`、空串、NULL 拒绝。
- 模块没有可放宽白名单的 module 参数；白名单只按 `CFSV1*`，不放宽。跨 SKU/BIOS 兼容性属于后续验证清单，不是放行依据。

## 3. M1 hwmon 只读属性（0444）

M1 只注册以下 5 路温度；全部只读（0444），**no write path**、**no fan1_input**，无任何可写 hwmon 属性，M1 不注册 `pwm1`/`pwm1_enable`/`power1_cap*`。

| 属性 | 来源寄存器（`EC50(reg)`） | `label` |
|---|---|---|
| `temp1_input` | `0x66` | `memory` |
| `temp2_input` | `0x60` | `skin1` |
| `temp3_input` | `0x61` | `skin2` |
| `temp4_input` | `0x70` | `vr` |
| `temp5_input` | `0xA1` | `charger1` |

对应 `temp1_label` … `temp5_label` 为上述标签。

### 温度读取与换算

- 每次 read 经 ACPI `EC50(reg)` 实时读取（1 个整数参数 reg），由同一互斥锁串行化；无缓存、无后台轮询、无 workqueue/timer。
- 单位：毫摄氏度（`millidegC`）。
- 换算精确规则：
  - `raw == 0xFFFF` 或 `raw >= 0x1088`（`0x1088` 及以上，含 `0x1088`/`0x1089`/`0xFFFFFFFF`）视为**无效**；
  - `raw < 0x0AAC`（`0x0AAB` 及以下）替换为 `0x0B10`；
  - 有效值：`millidegC = raw*100 - 273150`（可输出有效范围 `[50, 149950]` m°C，即 `0.05–149.95 °C`；按 raw 步进；`0x1088`=4232→`150050 m°C / 150.05 °C` 起无效；`raw<0x0AAC` 替换为 `0x0B10`→`10050 m°C / 10.05 °C`；`0x1087`→`149950 m°C / 149.95 °C`）。
  - 示例：`0x1087` → `149950`；`0x0AAC` → `50`；`0x0AAB` → 替换 `0x0B10` → `10050`；`0x0B10` → `10050`；raw `3000` → `26850`。
- 无效样本不返回伪造值，返回 `-EIO` 并累加 `invalid_temp`；ACPI 评估失败返回 `-EIO` 并累加 `acpi_errors`。
- M1 不注册任何可写 hwmon 属性（`pwm1`/`pwm1_enable`/`power1_cap*` 仅见 §5）。

## 4. M1 vendor 只读属性（前缀 `panasonic_`，0444）

| 属性 | 权限 | 内容与语义 |
|---|---|---|
| `panasonic_ownership` | 0444 | M1 恒为 `firmware\n`；M2+ 才变为可写 |
| `panasonic_cefm` | 0444 | 经只读 AML 读取 `CEFM`，输出 `0x%llx\n`（小写十六进制，如 `0x0\n`）；ACPI 读取失败返回 `-EIO` 并累加 `acpi_errors` |
| `panasonic_eple` | 0444 | 同上读取 `EPLE` |
| `panasonic_pen1` | 0444 | 同上读取 `PEN1` |
| `panasonic_pen2` | 0444 | 同上读取 `PEN2` |
| `panasonic_errors` | 0444 | 固定两行文本：`acpi_errors=<u64>\ninvalid_temp=<u64>\n`（十进制；模块加载后单调计数，读不重置；`acpi_errors` 统计 ACPI 评估失败，`invalid_temp` 统计 EC50 无效样本；后续版本仅允许追加键，不改既有键语义） |

- 这些 vendor 属性与 hwmon 标准属性同在 `hwmonN/` 下；不使用标准属性名伪装。
- M1 **无** `platform_profile`、**无** EPP、**无** RPM/tach、**无**任意 AML 字符串接口。
- M1 所有 ACPI 访问仅限 `EC50(reg)` 与 `CEFM`/`EPLE`/`PEN1`/`PEN2` 名称读取；init/exit 不调用任何 ACPI 方法；只有属性 read 回调才读取。
- M1 无后台轮询、无 workqueue/timer、无对 EC 的写路径；所有 ACPI 访问统一由互斥锁串行化。

## 5. M2+ 预留写属性（M1 不注册，写路径不存在）

> 以下接口仅为 M2+ 设计冻结说明，**M1 不注册、不存在任何写属性/写 EC 路径**；M2/M3 实现时按 `design.md §3.1/§4` 与 `docs/contract.md` 的归属/心跳/顺序/失败回退语义执行。任何模块参数不得放宽安全上限。

| 预留接口 | 语义 |
|---|---|
| `pwm1` | 标准 hwmon 0–255 标度；0 拒绝；1–255 映射到 `_FSL` 1–100%，公式 `pct=clamp((pwm*100+127)/255,1,100)`；读回按 `(pct*255+50)/100`；仅在 `MANAGED` 手动模式写入（M1 不存在） |
| `pwm1_enable` | `1`=manual、`2`=auto curve、`3`=firmware handback；其他值 `-EINVAL`；读回当前模式（M1 不存在） |
| `power1_cap` | µW 展示/写入；仅接受 `[3000000, 20000000]` µW（即 `[3,000,000, 20,000,000]`）；越界或 `0` 拒绝 `-EINVAL` 且零 EC 写入；按最近整数 W 四舍五入为对称 PL1=PL2；读返回上次声明值 `W*1,000,000`，不是硬件读回（M1 不存在） |
| `power1_cap_min` | 常量 `3000000`（µW） |
| `power1_cap_max` | 常量 `20000000`（µW） |
| `panasonic_curve` | `cool|quiet` 曲线档选择（M1 不存在） |
| `panasonic_heartbeat` | 只写心跳（M1 不存在） |
| `panasonic_ownership` | M2+ 变为可写，接受 `firmware|managed` |

## 6. udev 规则（`systemd/70-panasonic-ec.rules`）

- 匹配：`SUBSYSTEM=="hwmon"`, `ATTR{name}=="panasonic_ec"`（`ACTION=="add|change"`）。
- 授权：`RUN+="/usr/bin/chgrp -R sv /sys%p"`，把该 hwmon 目录组权限交给 `sv` 组。
- `sv` 组当前不存在（`sv` 用户存在）；M4 打包/部署时创建组，本规则先冻结语法与匹配；M1 加载验收读属性可按 root，不依赖组权限。
- M1 规则只给只读组权限；M2 写属性加入时在同一规则文件追加最小写权限，不放宽其他属性；规则中不调用脚本/服务、不写 EC/ACPI。

## 7. sysfs 错误语义 / 权限与安全边界

- 所有 M1 只读属性：无效样本、ACPI 失败或未初始化返回 `-EIO`；不返回伪造值；错误计数单调累加。
- M1 不存在写属性/写路径；所有属性 0444，只读。
- 权限/安全：`sysfs` 由内核按属性组创建；udev 规则仅变更 `sv` 组所有权；不依赖 SELinux/权限放宽；不提供任意 AML 字符串执行、不引用旧栈、不调用服务。
- M1 模块不自动加载、不在 init/exit 触发任何 EC/ACPI 方法调用；M1-8 真机只读重试已通过（`insmod` exit 0、只读属性/温度对照/零写审计/`rmmod` 无残留），M2+ 写路径不存在。
