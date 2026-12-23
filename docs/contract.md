# CF-SV1 硬件契约（M0 抽取）

> 状态：M0 抽取 + M1 完成（离线 + 真机只读验收，2026-12-22），零 EC 写入。
> 依据：`/root/sv1/sv`（commit `4b517f6f6940b42837d98bcc883149b852dac50e`，只读）的 `docs/sv-spec.md`、`docs/FINDINGS.md`、`docs/GATES.md`、`docs/OWNERSHIP.md`、`crates/sv-hw/src/platform.rs`、`crates/sv-core` 常量/测试、`crates/sv-sim/traces/*.json`、`systemd/sv.conf.example`、`sentinel/sv-sentinel.sh`；以及本仓库 `design.md`。
> 证据等级只使用四档：`实测`（本机 CF-SV1 现场测过）、`上游已验`（旧项目引用的上游/他人已验证结论）、`推断`（从代码/AML/文档推导，未独立实测）、`未验证`（未证实或明确列为 open）。
> 新内核临界保护阈值已由用户决定（skin ≥ 43 °C、VR ≥ 52 °C、die ≥ 90 °C，连续 3 次 1 s 采样触发；die 源缺失时降级仅用 EC 传感器 skin+VR 并报告；任何模块参数不得放宽安全上限，见 §8.4/§9）；不把旧实现常量冒充硬件实测，新架构约束单列为 design 来源（非硬件实测）。

## 1. 访问路径与协议

| 条目 | 契约内容 | 来源 | 证据等级 | 备注 |
|---|---|---|---|---|
| EC 设备路径 | ACPI 命名空间 `\_SB.PC00.LPCB.EC0`（PNP0C09），I/O 为 0x62/0x66，OperationRegion `ECR` EmbeddedControl 0..0xFF | `sv-spec.md §1`；`FINDINGS.md §1`；`platform.rs:108`（`EC_PATH`） | 实测 | 旧实现所有 AML 调用与 `platform.rs` 使用同一路径 |
| 邮箱 | EC RAM `0x04–0x07` = `ER04..ER07`；ER04 命令/状态，ER05 寄存器号/返回 lo，ER06/ER07 参数/返回 hi | `sv-spec.md §1`；`FINDINGS.md §1` | 实测 | 同一时刻只允许一个访问者（旧 `OWNERSHIP §2.1`） |
| `EC88` 邮箱与返回 | `ECST==1` → `EC87`：写 ER05=reg、ER06=lo、ER07=hi、ER04=cmd；返回 `(ER07<<24)\|(ER06<<16)\|(ER05<<8)\|ER04`；`ER04==0xFF` → 返回 `0xFFFFFFFF`（超时/无效）；`ECST==0` → `EC86`/`ASRV(0x11,0x30,...)` | `sv-spec.md §1`；`FINDINGS.md §1` | 实测 | 邮箱布局与错误固定值一致；轮询终止条件见下一行与 §9 |
| `EC88` 轮询终止条件（M1 离线核对） | **当前结论**：`sv-spec.md §1` 写“轮询 ER04 直到 0 或 0xFF”正确；`FINDINGS.md §1` 写“轮询 ER04 直到非 0 且非 0xFF”不准确/冲突。本机 DSDT 原始 AML（只读字节、未执行 AML）：EC88 偏移 `0x4f993`，EC87 偏移 `0x4f9bb`；EC87 循环条件 `Local1 != 0 && ER04 != 0 && ER04 != 0xFF`（超时计数 `0x0FA0`），退出后 ER04==0xFF 返回 `0xFFFFFFFF`，否则 `(ER07<<24)\|(ER06<<16)\|(ER05<<8)\|ER04` | `sv-spec.md §1`（正确）；`FINDINGS.md §1`（不准确）；`ec/evidence/m1/ec88-aml-check.txt`；DSDT `0x4f993`/`0x4f9bb` | 实测（离线 DSDT 核对） | 只读静态 DSDT 字节核对，未调用任何 ACPI 方法/未碰硬件；详细字节/解码见证据 |
| 命令字节全集 | 全 AML 静态扫描只出现 4 个命令字节：`0xB5`、`0xC0`、`0x8C`、`0xEE` | `sv-spec.md §1`（注明扫描 `EC88 (0x..` 调用点）；`FINDINGS.md §6`/line 135 | 实测（观测） | `0x8C`/`0xEE` 只记录存在与观测；名义语义 `未验证`；`0xEE` 经受控实验为单调时间/事件计数器，与风扇无关（`sv-spec.md §4/§9`），不推断其他语义 |
| bank Y（数据） | 命令 `0xB5`：`EC44(reg,val16,arg2)=EC88(0xB5,reg,lo,hi)`；写 val 后回读 `(ret>>8)&0xFFFF`；数据寄存器含 0x60–0xA5 传感器、0xCA/0xCB PL、0x77/0x79 风扇 | `sv-spec.md §1`；`FINDINGS.md §1` | 实测 | 控制寄存器 `0x77/0x79/0xCA/0xCB` 不可非破坏读回（§6） |
| bank X（命令） | 命令 `0xC0`：`EC88(0xC0,reg,sel,arg)` 命令/选择子接口（电池信息、曲线读尝试等），payload 在 ER05/ER06；对 0x79 读恒返回 `0xFFFFFFFF` | `sv-spec.md §1/§4`；`FINDINGS.md §1` | 实测 | 不得把 0x79 读回失败当作可忽略错误 |
| 派生方法 | `EC44(reg,val16,extra)`；`EC50(reg)=EC44(reg,0,0)&0xFFFF`（温度读）；`EC89(reg,default)` 直读 EC RAM 16 位 LE；`A21B(a,b)` 按 `bufA[8]` 地址读 1 字节 | `sv-spec.md §1`；`FINDINGS.md §1` | 实测 | `EC50` 会先向 reg 写 0：对温度寄存器安全，绝不能用于控制寄存器（`FINDINGS.md §1` 注） |
| 风扇覆盖入口 | `\_SB.PC00.LPCB.EC0.TFN1._FSL`（`platform.rs:110`）；`TFN1._FSL(n)` → `SEFD(n,1)` → `REFD` → `EC88(0xB5,0x77,n,0)` | `sv-spec.md §4`；`platform.rs:110,314-316` | 实测 | `n=0` 释放，`1..=100` 百分比 |
| 根级状态 | `\S0IX`（DSDT 根级 `Name(S0IX, Zero)`）、`\PWRS`（根级 GNVS 字段）；`REPL` 读绝对路径 `\S0IX`/`\PWRS` 选 S0i1/S0i3 分支；`EC0.S0IX`/`\_SB.S0IX` = `AE_NOT_FOUND` | `sv-spec.md §5`（F1/R1 修订）；`platform.rs:135`（`ROOT_FLAGS=["PWRS","S0IX"]`） | 实测 | 不在 EC0 下 |
| DMI / 平台白名单路径 | **已决定（用户，具约束力）**：DMI 白名单只按 `CFSV1*`，fail-closed；旧 `SUPPORTED_PREFIX="CFSV1"` 行为与 M1 模块绑定规则一致（非 `CFSV1*`/空/缺失拒绝绑定，白名单不放宽）；DMI 路径 `/sys/class/dmi/id`，读取 `product_name`（`SV_HW_DMI_DIR` 仅测试/演练覆盖）；本机只读预检确认 `product_name=CFSV1-2` | 用户决定 2026-12-22；`crates/sv-hw/src/platform.rs:23-45,50-105,345-363`；`crates/sv-core/src/platform.rs:12-19,111-135`；`ec/evidence/m0/preflight.txt` | 实测（仅 CFSV1-2） | 跨 SKU/BIOS 兼容性保留为 M2+ 验证清单（不是放行依据，白名单不放宽，§9） |
| 禁止裸端口 | 禁止直接写 EC 端口 0x62/0x66 绕过 AML；会丢 `SEFM`/`SEPL` 固件重派生副作用并与内核 ACPI EC 驱动冲突 | `design.md §1`（非目标） | 推断 | 架构约束，不是硬件实测 |
| 禁止任意 AML 执行 | 不得暴露任意 AML 字符串执行（`acpi_call` 式接口）；内核模块只走白名单方法与值域 | `design.md §0/§3.1/§7` | 推断 | 架构约束；`acpi_call` 非目标 |

## 2. 温度

### 2.1 7 路传感器表（`EC50(reg)`，deci-Kelvin，`°C = v/10 - 273.15`）

| 传感器 | 名称 | 有效? | `EC50` reg | RAM 镜像 | 阈值写 reg（PAT0/PAT1） | 来源 | 证据等级 |
|---|---|---|---|---|---|---|---|
| SEN1 | Memory Temperature Sensor | ✅ | 0x66 | 0x88 (LE) | 0x67 / 0x68 | `sv-spec.md §2`；`FINDINGS.md §2` | 实测（命令空间） |
| SEN2 | Skin1 Temperature Sensor | ✅ | 0x60 | 0x94 (LE) | 0x62 / 0x63 | 同上 | 实测 |
| SEN3 | Skin2 Temperature Sensor | ✅ | 0x61 | — | 0x64 / 0x65 | 同上 | 实测 |
| SEN4 | Vr Temperature Sensor | ✅ | 0x70 | — | 0x71 / 0x72 | 同上 | 实测 |
| SEN5 | Dgpu Temperature Sensor | ❌（0xFFFF） | 0x9D | — | 0x9E / 0x9F | 同上 | 实测 |
| SEN6 | Charger1 Temperature Sensor | ✅ | 0xA1 | — | 0xA2 / 0xA3 | 同上 | 实测 |
| SEN7 | Charger2 Temperature Sensor | ❌（0xFFFF） | 0xA0 | — | (0xA4/0xA5?) | 同上 | 实测 |

- 本机实测 5 路有效；内核只注册 5 个 thermal zone：`thermal_zone3=SEN1`、`4=SEN2`、`5=SEN3`、`6=SEN4`、`7=SEN6`（SEN5/SEN7 因 `0xFFFF` 未注册）。来源 `FINDINGS.md §2`，证据等级 `实测`。
- RAM 镜像仅 SEN1(0x88)/SEN2(0x94) 做过关联确认（2/7）；其余未验证（`FINDINGS.md §2`，见 §2.3）。
- `platform.rs:125-131` 的 `TEMPERATURE_REGISTERS` 只列 5 路有效：memory 0x66、skin1 0x60、skin2 0x61、vr 0x70、charger1 0xA1；并明确「控制寄存器绝不可放进此表」。来源 `platform.rs`，等级 `推断`（代码约束，与 §2.1 映射一致）。
- 注意：EC50 有效表**没有 die/package 温度**（SEN5 无效）。旧 die 温度来自 Linux `coretemp`/`TCPU`（`GATES.md §1`，`skin_trust.rs` 文档），不是 EC50。

### 2.2 `EC50` 解码与钳位/丢弃精确规则

| 规则 | 内容 | 来源 | 证据等级 |
|---|---|---|---|
| 原值 | `EC50(reg) = EC44(reg,0,0) & 0xFFFF`，单位 deci-Kelvin | `sv-spec.md §1`；`FINDINGS.md §1` | 实测 |
| 丢弃 | `== 0xFFFF` 或 `>= 0x1088`（`0x1088`=4232→150050 m°C / 150.05 °C 起无效）→ 丢弃该样本 | 同上（F7 精确化） | 实测 |
| 低温回退 | `< 0x0AAC`（`0x0AAC`=2732→50 m°C / 0.05 °C；以下）→ 替换为 `0x0B10`（10050 m°C / 10.05 °C） | 同上 | 实测 |
| 有效输出 | 可输出有效范围 `[50, 149950]` m°C（`0.05–149.95 °C`，按 raw 步进；低温替换得 `10050 m°C / 10.05 °C`；`0x1087`→149950 m°C / 149.95 °C） | 同上 | 实测 |

### 2.3 `EC89` RAM 直读（推断/待验证）

| 地址 | 含义 | 来源 | 证据等级 |
|---|---|---|---|
| 0x80 (EC34) | EC 用于 PL 降额的温度（疑） | `sv-spec.md §2`；`FINDINGS.md §2` | 推断（待验证） |
| 0x82 (EC35) | 未知 | 同上 | 推断（待验证） |
| 0x84 (EC36) | 多次采样恒定（疑为阈值） | 同上 | 推断（待验证） |
| 0x88 | SEN1 RAM 镜像 | 同上 | 实测（仅 2/7 RAM 镜像确认） |
| 0x8E (EC3B) | 多次采样恒定（疑为阈值） | 同上 | 推断（待验证） |
| 0x94 | SEN2 RAM 镜像 | 同上 | 实测（仅 2/7） |

- `sv-spec.md §2` 明确标注 EC RAM 直读段为「推断，待验证」；`FINDINGS.md §2` 警告 7 路中仅 SEN1/SEN2 做了 RAM 关联确认。M1 不得把未验证地址当事实。

## 3. 风扇

| 条目 | 契约内容 | 来源 | 证据等级 | 备注 |
|---|---|---|---|---|
| 曲线寄存器 | `0x79`：`0x00` = cool，`0x05` = quiet，`0x02` = S0i3；写 `EC88(0xB5,0x79,byte,0)` | `sv-spec.md §4`；`model.rs:167-175`（`Curve::byte`）；`platform.rs:114` | 实测 | cool/quiet 的 `0x00/0x05` 在 `sv-spec.md §9` 列为本机已验证、§6 一致性矩阵标上游已验；`0x02` S0i3 用途未定（见 §9） |
| 覆盖寄存器 | `0x77`：`0` = 交回曲线，`1–100` = 百分比；经 `TFN1._FSL(n)` → `SEFD(n,1)` → `REFD` → `EC88(0xB5,0x77,n,0)` | `sv-spec.md §4`；`platform.rs:110,314-316` | 实测 | `_FSL` 跨唤醒自动保留（见 §5） |
| AML 覆盖变量 | `PEN1`/`PEN2` = 覆盖值；`_FST.Speed` 返回 `PEN1`（设定值，非 RPM） | `sv-spec.md §4`；`FINDINGS.md §3` | 实测 | `_FST` 包 `[Status, PEN1, 0xFFFFFFFF]`（`FINDINGS.md` 修订记录） |
| 固件配置位 | `IETM.P015=1`（fan1 使能）、`P056=0`（fan2 关） | `sv-spec.md §4` | 推断（来自 AML 表） | 非写入口 |
| 无 RPM/tach | 本机无风扇 RPM 读回；`0xEE` 受控实验证明为时间/事件计数器（与风扇无关，全 RAM 快照无字节随风扇切换）；不得伪造 tach | `sv-spec.md §4/§9`；`FINDINGS.md §0/§4` | 实测（负结论） | 新接口不提供 `fan1_input` |
| `TFN1._FSL` 跨唤醒 | 唤醒 `WAK` 后 `REFD` 自动保留 `_FSL` 覆盖值，无需重发 | `sv-spec.md §5`（2026-10-06 实测细化，2/2） | 实测 | 与自定义 PL/曲线不同 |
| `0x79` 不可读回 | `0xC0` 对 `0x79` 读恒返回 `0xFFFFFFFF`；`0xB5` 读法会先写 0（破坏性） | `sv-spec.md §1/§4`；`FINDINGS.md §1` | 实测（负结论） | 验证只能看外部效果/AML 状态 |

## 4. 功率

### 4.1 固件表（`\_SB.IETM.Pxxx`，单位 1W，`CTOK(x)=x*10+2732`）

| 场景（REPL 分支） | PL1 | PL2 | 热项 EPLT | 来源 | 证据等级 | 备注 |
|---|---|---|---|---|---|---|
| eco 活跃 `EPLE==1` | P140=10 | P143=10 | CTN2(P142=1)=10 | `sv-spec.md §3` | 实测 | RAPL 实测 eco 9.96 W |
| ↳ 若 `EC34()>CTOK(P145=75)` | P141=7 | P143=10 | 10 | 同上 | 推断 | 固件表分支；未做 M0 实测 |
| S0i1+电池（`S0IX==1 && PWRS==0`） | P152=7 | P154=15 | CTN2(P153=28) | 同上 | 推断 | 固件表分支；未做 M0 实测 |
| S0i3（`S0IX==3`） | P164=3 | P166=7 | CTN2(P165=28) | 同上 | 推断 | 固件表分支；未做 M0 实测 |
| perf / 其它 `EPLE==0` | 0xFF（无限） | 0xFF | — | 同上；`sv-spec.md §6` | 上游已验 | RAPL 满载 >28 W |

### 4.2 写入协议与自定义 PL 实测

| 条目 | 契约内容 | 来源 | 证据等级 | 备注 |
|---|---|---|---|---|
| 固件模式映射 | `SEFM`/`SEPL` 的 `0`/`1` 语义：`MODE_PERF={sefm:0,sepl:0}`、`MODE_ECO={sefm:1,sepl:1}`；`mode_for(Performance)=MODE_PERF`；`mode_for(Balanced\|PowerSaver)=MODE_ECO` | `platform.rs:138-162`；`sv-spec.md §6/§10` | 推断 | 旧代码映射；`sv-spec.md §6` 记录 eco 本机实测、perf 上游已验；M0 未新实测 |
| 写入形式 | `EC88(0xB5,0xCA,PL1,EPLT)` + `EC88(0xB5,0xCB,PL2,0)` | `sv-spec.md §3/§10`；`platform.rs:277-292` | 实测 | PL1 高字节为 EPLT，PL2 高字节 0 |
| 单位 | 1 W（eco 表值 10 ↔ 实测 9.97 W）；四舍五入到整数瓦 | `sv-spec.md §3`；`FINDINGS.md §3` | 实测 | |
| `min(PL1,PL2)` | 稳态功率受 `min(PL1,PL2)` 支配：`(5,15)` 与 `(15,5)` 均 ≈5 W；PL1 为持续限、PL2 为短时限 | `sv-spec.md §3` | 实测 | 自定义时两者设同值 |
| 实测对照 | `SEPL(1)` eco 基线 **9.96 W**；直写 3 W→**3.73 W**；1 W→**3.73 W**（平台地板 ~3.7 W 托底）；6 W→**5.96 W**；10 W→**9.96 W**；12 W→**11.96 W**；15 W→**14.95 W**；20 W→**17.01 W**（疑有二级限制，待查）；`SEPL(1)` 恢复→**9.96 W** | `sv-spec.md §3`（pl-experiment-2026-10-06.log，两轮） | 实测 | 1/3 W 被接受且不锁死；20 W 见到二级限制现象 |
| 重应用 | 自定义 PL=5 W 在 `SEFM(1)`、`SEFD(0,1)` 后仍为 4.96 W；仅 `SEPL(1)`(REPL) 后回 9.96 W；唤醒 `WAK` 后 PL 被 `REPL` 冲回 eco（5 W→9.96 W，2/2） | `sv-spec.md §3/§5`；`sv-spec.md §9` 已验证 | 实测 | 每次 `SEPL`/唤醒后必须重发（§5） |
| RAPL 独立 | EC 限功率与内核 RAPL 独立：`constraint_0_power_limit_uw`=28 W，EC 在其之上独立限到 ~10 W | `sv-spec.md §3` | 实测 | 新栈仍以 RAPL 定窗实测为效果验证 |
| 旧建议范围 | 实测 1/3 W 被接受，建议安全范围 `[3 W, 20 W]`（平台地板 ~3.7 W） | `sv-spec.md §3` | 实测 | 与新契约硬边界冲突见 §9 |
| 新架构硬边界 | 只接受 `[3, 20]` 整数瓦（`power1_cap` 微瓦展示，内部取整并钳位到 `[3 W, 20 W]`）；`PL_FLOOR_W=3`、`MIN_WATTS=3`、`MAX_WATTS=20` | `design.md §1/§2/§3.1/§7`；`model.rs:17,79-81` | 推断 | design 约束 + 旧模型边界；非新硬件实测 |
| `0x00` 必须拒绝 | **用户决定**：PL `0x00` 永久拒绝，不得写入/不得在 M0/M1 做硬件测试；验证方式仅代码校验/单测拒绝路径（M2 起），不列硬件实测待办 | 用户决定 2026-12-22；`design.md §2/§3.1/§8`；`sv-spec.md §3/§7` | 未验证（语义） | 语义仍未知（可能 0 W/锁死）；拒绝是具约束力硬约束 |
| `0xFF` 不得作自定义值 | `0xFF` 表示无限，不作为自定义值暴露 | `design.md §2` | 推断 | 旧 `SEPL(0)` 路径会派生 0xFF |
| PL1=PL2 设定值 | 自定义时 PL1=PL2=设定值（`PowerLimits::clamped(w)` 对称 pair；旧实测与 `design.md §2` 均要求同值） | `design.md §2`；`sv-spec.md §3`；`model.rs:106-111` | 实测（旧实现） | 新契约同值要求来自 `design.md §2`（设计约束，非新硬件实测）；档位包络可 17/20（见 §8） |
| EPLT 当前常量 | **用户决定**：EPLT 沿用 10，自定义 PL 写入高字节固定 `0x0A`；旧语义说明保留（`PL_EPLT=10`，旧实测 `EPLT ∈ {0,10,30,60}` 对 RAPL 限值无影响，真实语义未知）；列入 M2 验证清单受控观测，不改变取值 | 用户决定 2026-12-22；`platform.rs:119-121`；`sv-spec.md §3` | 未验证（语义） | 常量值来自旧代码（非硬件实测）；已收口，M2 受控观测不改值 |

## 5. 顺序约束与旧 `platform.rs` 命名动作

### 5.1 顺序约束（实测）

| # | 约束 | 来源 | 证据等级 |
|---|---|---|---|
| 1 | `0x79` 在 `_FSL != 0` 时被 EC 忽略 → 改曲线前必须先释放 `_FSL`（`Fsl(0)`） | `sv-spec.md §10 #4`；`OWNERSHIP.md §1/§2.1`；`platform.rs:7-8,186-196` | 实测 |
| 2 | `SEFM` 的 `REFM` 从 `CEFM` 重派生 `0x79` → 换档后必须重写期望曲线 | `sv-spec.md §6 脚注/§10 #3`；`platform.rs:9-10,205-220` | 实测 |
| 3 | `SEPL` 的 `REPL` 重派生 `0xCA/0xCB` → 自定义 PL 在 `SEPL` 后要重发 | `sv-spec.md §10 #2/§9`；`platform.rs:11-12,205-225` | 实测 |
| 4 | 唤醒 `WAK` 重跑 `REPL/REFM/REFD/SCGR(0)`，覆盖自定义 PL/曲线；`_FSL` 覆盖自动保留 → 唤醒后必须重发 PL/曲线，无需重发 `_FSL` | `sv-spec.md §5`（2026-10-06 实测，2/2）；`platform.rs:11-12` | 实测 |

补充：
- `SEPL(1)` 而非 `SEPL(0)` 的原因：`SEPL(0)` 的 REPL 派生写 `0xFF`（无限制），不是 fail-safe 方向；`SEPL(1)` 恢复固件有界 eco 表 10/10 W。来源 `platform.rs:227-248,300-309`；`OWNERSHIP.md §2.3`；行为机制证据等级 `实测`；选择理由为旧代码/文档约束（见来源）。
- `leave_vendor_with_limits_actions` 故意不包含 `Fsl(0)`：手动风扇覆盖必须跨 PL 写入存活（r120）；改动这里会破坏手动覆盖优先级。来源 `platform.rs:250-273`；证据等级 `推断`（代码/测试约束）。
- `pin_durable_curve_actions` 只写 `SEFM(0)` 不碰 `SEPL`：`SEFM(0)` 的 REFM 在每次 `WAK`/`SEFM` 把 `0x79` 派生为 `0x00`(cool) 作为 fail-safe 底线；`SEPL` 留空以免误入 0xFF。来源 `platform.rs:300-309`；`OWNERSHIP.md §2.3`；行为证据等级 `实测`；设计理由见来源。

### 5.2 旧 `platform.rs` 命名动作精确序列

> 这些是旧执行器 `platform.rs` 的动作序列，作为新内核命名操作的语义参考。新内核必须内建为命名操作（如 set_curve/set_override/set_power_mode/set_pl/release_to_firmware 等），**不得暴露裸寄存器写 ABI**（`design.md §2/§3.1/§4`，等级 `推断`）。

| 动作 | 精确顺序（`EC_PATH=\_SB.PC00.LPCB.EC0`，`FSL_PATH=...EC0.TFN1._FSL`，`B5=0xB5`） | 来源行 | 证据等级 |
|---|---|---|---|
| `fan_profile_actions(curve)` | `Fsl(0)` → `EC88(B5, 0x79, curve.byte, 0)` | `platform.rs:186-196` | 推断（旧动作序列） |
| `power_mode_actions(mode, desired_curve, desired_limits?)` | `Fsl(0)` → `SEFM(mode.sefm)` → `SEPL(mode.sepl)` → `EC88(B5,0x79,desired_curve.byte,0)` →（若有 limits）`power_limit_actions(limits)` | `platform.rs:205-225` | 推断（旧动作序列） |
| `power_limit_actions(limits)` | `EC88(B5,0xCA,pl1,0x0A)` → `EC88(B5,0xCB,pl2,0)` | `platform.rs:277-292` | 推断（旧动作序列） |
| `release_to_firmware_actions(desired_curve)` | `Fsl(0)` → `SEFM(0x00)` → `SEPL(0x01)` → `EC88(B5,0x79,desired_curve.byte,0)`；用 `SEPL(1)` 而非 `SEPL(0)`（0xFF 非 fail-safe） | `platform.rs:236-248` | 推断（旧动作序列） |
| `leave_vendor_with_limits_actions(limits, desired_curve)` | `SEFM(0x00)` → `SEPL(0x01)` → `EC88(B5,0x79,desired_curve.byte,0)` → `power_limit_actions(limits)`；**故意不 `Fsl(0)`** 以保留手动覆盖 | `platform.rs:257-273` | 推断（旧动作序列） |
| `pin_durable_curve_actions()` | `SEFM(0)` 仅此一步，不碰 `SEPL` | `platform.rs:307-309` | 推断（旧动作序列） |
| `fan_speed_actions(step)` | `Fsl(step)` 仅此一步，故意不碰 `0x79` | `platform.rs:314-316` | 推断（旧动作序列） |
| `release_fan_speed_actions()` | `Fsl(0)` | `platform.rs:296-298` | 推断（旧动作序列） |
| `state_actions()` | 5 个 `EC50`（按顺序：0x66 memory、0x60 skin1、0x61 skin2、0x70 vr、0xA1 charger1）→ 4 个 `EcRead`（`CEFM`、`EPLE`、`PEN1`、`PEN2`）→ 2 个 `RootRead`（`PWRS`、`S0IX`） | `platform.rs:322-343`（`TEMPERATURE_REGISTERS` 顺序见 :125-131；`AML_STATE_VARIABLES` :133；`ROOT_FLAGS` :135） | 推断（旧读取动作） |
| `governor_state_actions()` | 同上 5 个 `EC50` → 2 个 `EcRead`（`CEFM`、`EPLE`）共 7 读 | `platform.rs:322-331` | 推断（旧精简读） |

## 6. AML 状态与读回限制

| 条目 | 契约内容 | 来源 | 证据等级 |
|---|---|---|---|
| EC0 状态变量 | `CEFM`（曲线档）、`EPLE`（功率档）、`PEN1`/`PEN2`（覆盖值），位于 EC0 下 | `sv-spec.md §5`；`platform.rs:132-133` | 实测 |
| 根级变量 | `\S0IX`（0/1/3 等）、`\PWRS`（GNVS 字段）；`REPL` 用绝对路径读取 | `sv-spec.md §5`；`platform.rs:134-135` | 实测 |
| 可信前提 | 仅在经 AML setter 写入后可信（`SEFM`/`SEPL`/`SEFD`）；仅反映最近一次 setter 调用 | `sv-spec.md §1/§5` | 实测 |
| 无破坏性读回 | `0x79/0x77/0xCA/0xCB` 无破坏性读回：`0xB5` 读法会先写 0；`0xC0` 读 `0x79` 恒 `0xFFFFFFFF` | `sv-spec.md §1/§4`；`FINDINGS.md §1` | 实测（负结论） |
| 验证方式 | 控制寄存器的验证只能看外部效果/AML 状态：温度、RAPL 实测功率、`cooling_device2`、`CEFM/EPLE/PEN1/PEN2`；不得声称寄存器读回成功 | `sv-spec.md §1/§6/§10 #1`；`design.md §2` | 实测 |

## 7. 安全边界与故障方向（design 来源，非硬件实测）

> 本节来源为 `design.md §3.1/§4`。证据等级 `推断` 表示「架构设计要求」，不是硬件实测。M3 必须对每行给出可复现证据（`design.md §6 M3`）。

| 失效场景 | 期望行为 | 来源 | 证据等级 |
|---|---|---|---|
| 模块刚加载 / daemon 未启动 | `FIRMWARE`，默认加载本身零 EC 写（M3-5 澄清：不禁止有效 `ownership=firmware`/`pwm1_enable=3` 交还写、`managed` takeover 写及 FIRMWARE 下 thermal 触发 handback 写；thermal work 每秒 `EC50` 读而非写；详见 `docs/abi.md §4`） | `design.md §4` | 推断 |
| daemon 崩溃、被 kill、卡死 > 15 s（默认 watchdog 15 s，可配 5–30 s） | 心跳超时，模块交还固件并记录原因；不依赖用户态 | `design.md §3.1/§4` | 推断 |
| daemon 退出/重载 | 主动交还；重新 `MANAGED` 前保持固件 | `design.md §4` | 推断 |
| AML 调用超时/返回错误 | 事务失败、不重试裸写，回到 `FIRMWARE`，错误计数上报；返回 `-EIO/-ETIMEDOUT` | `design.md §3.1/§4` | 推断 |
| 非法写入（0 PL、越界瓦数、未知档位） | 参数校验直接拒绝，零硬件写 | `design.md §3.1/§4` | 推断 |
| 事务锁/超时 | 所有 AML 事务经同一互斥锁串行化；每次调用有界 | `design.md §3.1` | 推断 |
| 任意温度超临界阈值 | 内核工作线程独立强制交还/安全姿态（cool + 固件控制），不依赖 daemon；阈值已由用户决定：skin ≥ 43 °C、VR ≥ 52 °C、die ≥ 90 °C，连续 3 次（1 s 采样）触发；die 源缺失时降级仅用 EC 传感器（skin+VR）并报告；任何模块参数不得放宽安全上限；M3 实现（M1 只读不实现主动保护） | `design.md §3.1/§4/§8`；用户决定 2026-12-22；`docs/contract.md §8.4` | 推断（用户决定） |
| suspend / resume | suspend 前交还；resume 后停在 `FIRMWARE` 等 daemon 重新声明 `MANAGED` | `design.md §3.1/§4` | 推断 |
| 模块卸载 / 关机 | 恢复固件控制、释放覆盖值 | `design.md §3.1/§4` | 推断 |
| 异常/参数放宽 | 模块参数不得放宽安全上限；写路径 M2 显式解锁、M3 默认可用 | `design.md §3.1` | 推断 |
| 归属状态机 | 默认 `FIRMWARE`；只有显式声明 `MANAGED` 并持续心跳才接管；PPD 外部写入按模块状态机恢复自有旋钮 | `design.md §3.1/§7` | 推断 |

## 8. 旧策略标定阈值（旧实现值）

> 这些都是**旧实现/旧配置/旧测试**的值，来源已逐条列出。其中自动档 10/60/5/60、全核 >50%、电池强制 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持已由 `tests/behavior/decisions.md §B.1` 收口为 M0 基线；新内核临界保护阈值已由用户决定（§8.4）；其余旧阈值（§8.2 温度线、PL 包络/门控/其余时间阈值等）是否成为新内核/新用户态常量仍待 M1+ 验证流程，采用前结合对应里程碑实测确认（§9.2 M1/M2 验证清单），M0/M1 不重新选择临界阈值。

### 8.1 自动档与电池/PL 包络

| 条目 | 值 | 来源 | 证据等级 |
|---|---|---|---|
| 自动档入口 | `AUTO_ENTRY_S=10` s（全核 busy 持续 10 s；busy_core 阈值 `> 50%`，`busy_cores == ncpu` 才升级） | `policy_state.rs:11-21`；tests `one_to_seven_busy_cores_stay_balanced_and_eight_enters` / `the_auto_outcome_carries_the_dwell_clocks` | 实测（旧策略） |
| 自动档出口 | `AUTO_EXIT_S=60` s（任一核空闲 60 s 降回 balanced） | `policy_state.rs:22-24`；test `eight_to_seven_cores_exits_after_sixty_seconds` | 实测（旧策略） |
| 最小驻留 | `AUTO_MIN_UP_S=5` s（升级），`AUTO_MIN_DOWN_S=60` s（降级） | `policy_state.rs:26-29`；test `auto_min_dwell_blocks_a_fast_bounce` | 实测（旧策略） |
| 电池/系统/传感器丢失 | 电池强制 power-saver（`effective_tier`）；AC unknown=fail-safe battery（`battery_failsafe(None)=true`）；`mode=system` 与 sensor_loss 保持当前档不升级（hold） | `governor.rs:802-830`；`policy_state.rs:197-218`；tests `battery_system_sensor_loss_and_manual_still_win_over_cores`、`an_unknown_power_source_reads_as_battery_not_as_ac` | 实测（旧策略） |
| 电池 PL 上限 | `BATTERY_PL_CAP_W=10`；battery envelope 将 `PowerLimits` 夹到 ≤10 W 对称 | `governor.rs:753-779`；test `the_battery_envelope_caps_at_ten_watts` | 实测（旧策略） |
| 连续功率天花板 | `PL_CONTINUOUS_CEILING_W=17` | `governor.rs:572`；test `the_loop_ceiling_and_applied_limits_respect_the_battery_cap` | 实测（旧策略） |
| 档位包络 | `power-saver=10/10`、`balanced=17/17`、`performance=17/20` W（`applied_pl_limits`：长时 ≤17，短时=档位值）；`Spp::pl_envelope_w`: 10/17/20 | `model.rs:220-235`；`governor.rs:755-779`；tests `the_pl_envelope_follows_the_tier`、`the_loop_ceiling_and_applied_limits_respect_the_battery_cap` | 实测（旧策略） |
| PL 步进 | 硬线 −3 W、压力 −1 W、room +1 W；`PL_FLOOR_W=3` | `governor.rs:463-506`、`model.rs:17`；tests `the_pl_envelope_loop_watches_vr_and_die`、`the_pl_skin_backstop_only_steps_at_the_line` | 实测（旧策略） |
| 上升周期/滞回 | 常规上升 60 s（`PL_UP_INTERVAL_S`），快速 20 s（`PL_UP_FAST_S`，VR 远低于 room）；VR 滞回 2 °C（`PL_ROOM_HYST_C`） | `governor.rs:514-529`；test `the_pl_envelope_loop_watches_vr_and_die` | 实测（旧策略） |
| skin backstop | `SKIN_BACKSTOP_STEP_W=3` W（仅下压，≥43 °C 触发） | `governor.rs:419-437`、`828-832`；test `the_pl_skin_backstop_only_steps_at_the_line` | 实测（旧策略） |

### 8.2 温度线（旧实现值，非新内核结论）

| 线 | 值 | 来源 | 证据等级 |
|---|---|---|---|
| die hard / reflex | `DIE_HARD_C=92`，`DIE_REFLEX_C=DIE_HARD_C=92` | `governor.rs:458,832`；tests `the_skin_rule_orders_safety_and_fails_safe`、`the_pl_envelope_loop_watches_vr_and_die` | 实测（旧策略） |
| die pressure | `DIE_PRESSURE_C=88` | `governor.rs:452`；test `the_pl_envelope_loop_watches_vr_and_die` | 实测（旧策略） |
| die room | `DIE_ROOM_C=85` | `governor.rs:460`；同上 | 实测（旧策略） |
| turbo guard die | deny `TURBO_GUARD_DIE_DENY_C=85`，allow `TURBO_GUARD_DIE_ALLOW_C=78` | `turbo_guard.rs:15-22`；test `every_hard_line_denies_and_a_single_sensor_can_deny`、`thermal_recovery_needs_thirty_seconds_below_the_allow_lines` | 实测（旧策略） |
| skin hard/backstop | `SKIN_HARD_LINE_C=43`，`SKIN_BACKSTOP_C=43` | `governor.rs:419,828`；`GATES.md §1` | 实测（旧策略） |
| skin gate/hyst | `DEFAULT_SKIN_GATE_C=42`，`DEFAULT_SKIN_GATE_HYST_C=3`（释放点 39）；raw 43 触发硬线 | `governor.rs:62-72`；tests `the_skin_red_line_pins_cool_at_or_above_the_gate`、`the_skin_gate_hysteresis_holds_the_previous_curve`、`the_skin_hard_line_fires_at_raw_43` | 实测（旧策略） |
| turbo guard skin | allow `TURBO_GUARD_SKIN_ALLOW_C=40`，deny `TURBO_GUARD_SKIN_DENY_C=SKIN_HARD_LINE_C=43` | `turbo_guard.rs:11-20`；`GATES.md §1` | 实测（旧策略） |
| VR hard/pressure/room | `VR_HARD_C=52`、`VR_PRESSURE_C=50`、`VR_ROOM_C=47` | `governor.rs:446-452`；test `the_pl_envelope_loop_watches_vr_and_die` | 实测（旧策略） |
| vendor VR 软线/fallback | `VENDOR_VR_SOFT_C=48`；vendor VR fallback `vendor_vr_fallback_c=55`（生产；drill 可降 52） | `governor.rs:548`；`systemd/sv.conf.example:187`；`pl.rs` vendor test | 实测（旧策略） |
| 旧 shell 热哨兵 | ceiling `90 °C × 3` 次（`SV_SENTINEL_CEIL_C=90`、`SV_SENTINEL_STREAK=3`）；grace 90 s < stale 150 s；cooldown 300 s；executor cooldown 60 s | `sentinel/sv-sentinel.sh:45-55,96-106`；`GATES.md §1/§2` | 实测（旧行为） |

> 注：上表是旧策略标定值；新内核临界保护采用用户决定的 skin ≥ 43 °C、VR ≥ 52 °C、die ≥ 90 °C、连续 3 次（1 s 采样）触发（§8.4），不再从旧候选线中选择单一值。

### 8.3 时间/门控/发布阈值

| 条目 | 值 | 来源 | 证据等级 |
|---|---|---|---|
| 治理器通用 | `DEFAULT_LOW=40`、`interval=5`、`gap_reset=30`、`reassert_cool=300`、`reassert_quiet=1800`、`bootstrap_at=45,180`、`pl_reassert=60`、`pl_step_interval=20` | `governor.rs:62,75-115`；`sv.conf.example:18-43`；`GATES.md §2` | 实测（旧策略） |
| 心跳/重试 | `HEARTBEAT_STALE_S=150`、`GRACE_S=90`、`RETRY_BACKOFF_S=60`、`FAN_SOURCE_MAX_AGE_S=180`、`AUTO_TIER_MAX_AGE_S=180`、`FAN_SOURCE_REFRESH_S=60` | `policy.rs:419-427,570,706-710`；`lib.rs:55`；`GATES.md §2` | 实测（旧策略） |
| fan idle/load 门控 | shipped：`fan_idle_power_w=7.0` W、`fan_load_power_w=10.0` W；`fan_idle_dwell_s=30` s、`fan_load_dwell_s=5` s；`fan_load_kick_pct=30`；skin > idle target + 2 也算 load；开机宽限 `BOOT_GRACE_S=60` s 内 idle/load dwell 均为 `BOOT_GRACE_IDLE_DWELL_S=5` s；功率缺失时保持（绝不释放） | `fan.rs:55-57,639-891`；`sv.conf.example:112-123`；`GATES.md §2` | 实测（旧策略） |
| fan 目标/增益 | 全局 target 34 °C，performance 28 °C，balanced 28 °C（电池折 power-saver→34）；`fan_kp_pct_c=6`、`fan_ki_centi_pct_c=20`、`fan_release_bleed_centi_pct=500`、`fan_rate_pct=5`（默认）、`fan_duty_min=0`、`fan_duty_max=100`、`fan_deadband_c=1`、`fan_die_target_c=88`、`fan_die_scale=5` | `sv.conf.example:92-145`；`fan.rs`；`config.rs` tests `the_shipped_config_is_the_production_control_law`、`the_idle_gate_is_shipped_sane` | 实测（旧策略） |
| GovernorConfig 默认 vs shipped | 单元测试默认 `fan_idle_power_w=5`，shipped 配置 7.0（有意不同，`GATES.md §2`） | `GATES.md §2` | 实测（旧策略，有意差异） |
| skin trust | `SKIN_RANGE_C=(5,80)`、`SKIN_SETTLE_S=120`、`SKIN_DEBOUNCE_TICKS=3`、`SKIN_RECOVER_S=300`、`SKIN_FREEZE_S=300`；HI margin 2；VR margin 3 / still 15 s / tol 6；die margin 2；`VR_VALID_MAX_C=42`；`DIE_STEADY_SPREAD_C=12`；`SKIN_LAG_TAU_S=137`；`SKIN_LATCH_MAX_S=60`；`SKIN_FREEZE_DIE_DELTA_C=10`；`SKIN_FREEZE_DUTY_DELTA_PCT=5.0`；`SKIN_DUTY_NONE_TICKS=3`；`SKIN_ENVELOPE_MAX_W=21.0` | `skin_trust.rs:55-203`；`GATES.md §3` | 实测（旧策略） |
| vendor staging | busy ≥ `vendor_min_busy_pct`（默认 50）连续 2 拍；fan in position：duty ≥ `STAGING_READY_DUTY_PCT=90` × `STAGING_READY_TICKS=5` 且 VR ≤ 48；超时 `STAGING_TIMEOUT_S=90`；冷却 `STAGING_RETRY_BLOCK_S=300`；`VENDOR_VR_SHIFT_MAX_C=6` | `pl.rs:47-61`；`governor.rs:548-553`；`sv.conf.example:171-187`；`GATES.md §2` | 实测（旧策略） |
| turbo guard 恢复 | `TURBO_GUARD_RECOVER_S=30` s、`TURBO_GUARD_REFRESH_S=5` s、`TURBO_GUARD_MAX_AGE_S=15` s | `turbo_guard.rs:24-28`；test `thermal_recovery_needs_thirty_seconds_below_the_allow_lines` | 实测（旧策略） |
| 曲线 bootstrap/心跳 | cool 300 s / quiet 1800 s；bootstrap 45/180 s（`GATES.md §2` 明确） | `governor.rs:75-115`；`sv.conf.example:31-36`；`GATES.md §2` | 实测（旧策略） |

### 8.4 新内核临界保护（用户已决定；M3 实现，M1 只读不实现主动保护）

- **决定（用户 2026-12-22，具约束力）**：临界保护阈值 `skin ≥ 43 °C`、`VR ≥ 52 °C`、`die ≥ 90 °C`，**连续 3 次（1 s 采样）触发**。
- **传感器与降级**：skin/VR 来自 EC50 有效表（skin1 0x60 / skin2 0x61 / vr 0x70）；EC50 有效表**没有 die**（SEN5 Dgpu 0x9D 无效、SEN7 Charger2 0xA0 无效）；die 来自内核 `coretemp`/`TCPU`（旧实现文档 `skin_trust.rs`/`GATES.md §1`）。**die 源缺失时降级只用 EC 传感器（skin+VR）并报告**。
- **安全上限**：任何模块参数不得放宽安全上限（阈值/钳位等）；来源 `design.md §3.1` + 用户决定。
- **实现里程碑**：M3 实现独立于用户态的临界保护；M1 只读，不实现主动保护、不写 EC。
- **证据等级**：`推断`（用户决定 + design 约束，非硬件新实测；旧候选线仅作来源记录，已收口）。来源：用户决定 2026-12-22；`design.md §3.1/§4/§8`；`tests/behavior/decisions.md §C`。

## 9. 已收口决定与 M1/M2 验证清单（非阻塞）

### 9.1 已收口决定（M1-1）

| 决定项 | 结论 | 来源 | 证据等级 |
|---|---|---|---|
| `EC88` 轮询终止条件 | 已离线核对（只读 DSDT 字节，未执行 AML）：`sv-spec.md §1` “直到 0 或 0xFF”正确；`FINDINGS.md §1` “直到非 0 且非 0xFF”不准确。EC88 偏移 `0x4f993`，EC87 偏移 `0x4f9bb`；EC87 循环 `Local1 != 0 && ER04 != 0 && ER04 != 0xFF`（超时计数 `0x0FA0`），退出后 ER04==0xFF 返回 `0xFFFFFFFF` | `sv-spec.md §1`；`FINDINGS.md §1`；`ec/evidence/m1/ec88-aml-check.txt`；DSDT 偏移 | 实测（离线 DSDT 核对） |
| 临界保护阈值与降级 | skin ≥ 43 °C、VR ≥ 52 °C、die ≥ 90 °C，连续 3 次（1 s 采样）触发；die 源缺失时降级只用 EC 传感器（skin+VR）并报告；任何模块参数不得放宽安全上限；M3 实现，M1 只读不实现主动保护 | 用户决定 2026-12-22；`design.md §3.1/§4/§8`；§8.4 | 推断（用户决定） |
| `EPLT` | 沿用 10，自定义 PL 写入高字节固定 `0x0A`；旧语义说明保留；M2 验证清单受控观测不改变取值 | 用户决定 2026-12-22；`sv-spec.md §3`；`platform.rs:121` | 实测（旧实测） |
| PL `0x00` | 永久拒绝；不得写入，不得在 M0/M1 做硬件测试；仅 M2+ 代码校验/单测拒绝路径（不列硬件实测待办） | 用户决定 2026-12-22；`design.md §2/§3.1`；`sv-spec.md §3/§7` | 推断（用户决定） |
| DMI 白名单 | 只按 `CFSV1*`，fail-closed；旧 `SUPPORTED_PREFIX="CFSV1"` 行为与 M1 模块绑定规则一致；跨 SKU/BIOS 兼容性保留为 M2+ 验证清单（不是放行依据，白名单不放宽） | 用户决定 2026-12-22；`platform.rs`；`ec/evidence/m0/preflight.txt` | 实测（仅 CFSV1-2） |
| `§B.1` 基线 | auto 10/60/5/60、全核 >50%、电池 power-saver + 10 W cap、AC unknown=battery、手动优先、缺遥测保持不再讨论（已收口） | `tests/behavior/decisions.md §B.1`；用户决定 | 实测（旧策略） |
| 旧 1W 实测 vs 新硬边界 [3,20] | 旧 1W 实测被接受但新边界固定拒绝 1W；不再验证 1W 写入 | `sv-spec.md §3`；`design.md §1/§2/§3.1` | 实测（旧实测） |
| 旧行为去留 | 连续 PI fan、skin trust voting、vendor 0xFF/perf staging、旧 shell 哨兵丢弃；turbo thermal guard 适配保留为安全能力；非 B.1 旧 allow/deny 线采用前按 M1/M2 验证清单实测确认 | `design.md §1/§3.1/§3.2/§7`；`tests/behavior/decisions.md` | 推断（决策记录） |
| `S4` 休眠 | 本机旧记录不可用；`design.md §1` 不实现；非待办 | `sv-spec.md §5/§9`；`design.md §1` | 实测（本机不适用） |

> **2026-12-23 决策覆盖（superseded 指注）**：本表“旧行为去留”行关于连续 PI fan、skin trust voting、vendor 0xFF/perf staging 的“丢弃”结论，以及关于 EPP/platform_profile 管理的旧结论已由用户 2026-12-23 决策覆盖（见 `docs/decisions/2026-12-23-sv-next-refactor.md`、`docs/refactor-plan.md`、`tasks/TASKS.md` P0 契约）：除 `sv-tray` 外旧功能保留；**但须区分：EPP 恢复保留（daemon 经 udev 权限直接写）；`platform_profile`/PPD 仍只读、不写 `platform_profile`、不竞争 PPD 所有权（不是“EPP/platform_profile 管理均恢复保留”）**；新模块 ABI（PL 双值、受控 `panasonic_vendor_perf`）为 planned/未实现；`docs/abi.md` 已验证事实不变；本表其余历史决定与记录不改写。

### 9.2 M1/M2/M3/M4 验证清单（非阻塞；后续轮次按授权执行）

**M1 已完成（离线 + 真机只读验收通过，2026-12-22）**：内核头文件/编译、静态无写路径审计（含可见性/通道配置检查）、ABI/udev 冻结；M1-7 可见性修复后 M1-8 真机重试通过：`insmod`/`rmmod` 成功且无残留，hwmon/vendor 只读属性、5 路温度与 SEN1/SEN2/SEN3/SEN4/SEN6 对照（差值 0 m°C）、只读权限/无写属性、零 EC 写入审计均实测通过。**未验证（非阻塞）**：跨 SKU/BIOS 兼容性（M2+，白名单不放宽）、udev 规则实际安装/组权限与 `sv` 组创建（M4）。**M2 离线实现已完成并经 M2-1/M2-2/M2-3 独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`；2026-12-22；M2-0 旧栈已卸载）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并实测通过（`real-write-summary.txt`）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；曲线短窗热差有限、20W 实测偏低但容差内观察项），不标 M2 全量通过/完成**：默认 `allow_writes=0` 只读兼容锁定、`allow_writes=1` 受控写 ABI、归属状态机/顺序/失败回退、静态与 host 自检、离线模块构建/udev 校验完成；**下列 M2 硬件验证项仍为未验证**：EPLT 语义受控观测（值固定 10）、0x79 不可读回、曲线 0x02 S0i3/0x0D+、冷启动窗口、电池 80% 充电阈值、TFN2、跨 SKU/BIOS 兼容性、自动档/电池基线真机复核、其余旧阈值采用前实测确认、PL 0x00 仅拒绝路径验证、旧文档 S0i1/S0i3 分支。**当时 M3–M5 未执行（当前 M3 状态/真机低风险演练与跳过项见下；当时 M4–M5 未执行，历史时点记录）**。

**M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`；2026-12-23）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过（G 项 SKIPPED；证据 `ec/evidence/m3/real-*.txt`）；M3 真机演练未执行完整全量（仅低风险子集），不标 M3 完整通过/完成**：默认写路径可用（移除 `allow_writes`；唯一参数 `heartbeat_timeout` 默认 15、允许 5–30，init 对越界/0/负值返回 `-EINVAL`）；`panasonic_heartbeat`、心跳看门狗、临界温度独立保护（skin≥43000/VR≥52000/die≥90000 m°C、连续 3 次、die 缺失降级仅 EC skin+VR）、suspend/resume 保持 `FIRMWARE`、reboot/exit 交还、`panasonic_errors` 兼容扩展已离线实现；`bash scripts/m3-offline-check.sh` exit 0（M1/M2/M3 host selftest、静态检查 C 780 + header 675 = 1455 ≤ 1500、udev verify、modinfo）；M3-2 init 修正为仅 `thermal_zone_get_zone_by_name("x86_pkg_temp"/"TCPU")` 存在性检查（不读温度/不调用 `thermal_zone_get_temp`/不评估 ACPI）；M3-3 零写/交还语义澄清（摘要详见 `docs/abi.md §4` 与 `docs/gates.md` M3-3：默认加载本身零 EC 写；`panasonic_ownership=firmware`/`pwm1_enable=3` 是有效交还写命令、会写 EC；`managed` takeover 与 FIRMWARE 下 thermal 触发 handback 也会写 EC；thermal work 每秒 `EC50` 读；未 `MANAGED` 仅拒绝普通控制写；零写验证不得执行交还写入）；M3-4A 低风险子集结果：A 默认加载（HWMON=hwmon8、`heartbeat_timeout=15`、firmware/mode3/cool/heartbeat0/pwm1=0/cap=0/min-max=3000000/20000000/CEFM=0x0/EPLE=0x1/PEN1=0x0/PEN2=0x0、temps 21150/20050/19550/23750/22650 m°C、errors 两次 acpi=0 invalid=0 wd=0 thermal=0 die_source=ok last_reason=none、零 sysfs 写、rmmod exit0 无残留）；B 参数边界（合法 5/30 加载 exit0/回读 5/30、非法 4/31/0/-1 insmod exit1 `Invalid parameters` 无模块/sysfs/EC 读写；非 MANAGED heartbeat 1\n/2\n/\n/1\n\n 均 exit1 状态/errors 不变；managed takeover exit0 读回 managed/mode2/cool/hb1/CEFM0x0/EPLE0x1/PEN1 0x0/PEN2 0x0/errors 0/0；MANAGED heartbeat=1 写 exit0 读回1/errors0/0；有效 handback `ownership=firmware` exit0 读回 firmware/mode3/cool/hb0/errors0/0）；C 心跳保持+超时（timeout5 加载/managed exit0、8 次每秒 heartbeat=1 写 exit0、停止 sleep8 后 firmware/mode3/cool/hb0、watchdog_timeouts=1、thermal_trips=0、acpi_errors=0、invalid_temp=0、die_source=ok、last_reason=watchdog，+1s 稳定）；E 临界低风险（默认加载 sleep5：die_source=ok、thermal_trips=0、acpi=0、invalid=0、wd=0、last_reason=none、temps 21150/20050/19550/23750/22150 m°C，未加热/未改阈值/无 false trip）；F 卸载重载（默认 5 次 insmod/rmmod 均 exit0 状态/errors 正常无残留、dmesg 无错；1 次 MANAGED timeout15 managed/hb1 写 exit0 读回 managed/mode2/cool/hb1/errors0/0、rmmod exit0 无残留/dmesg 无错，卸载后无法读回 handback 结果/errors，以 rmmod exit0/无残留/无 dmesg 异常为证、exit handback 为 best-effort 写 EC）；G 跳过项：`real-suspend-resume.txt` SKIPPED（`mem_sleep=[s2idle]`、无本地控制台/未验证可靠 RTC 唤醒，禁止经 SSH 强行 `echo mem`）、`real-aml-fail.txt` SKIPPED（无安全非后门真机注入器，host mock 覆盖，不新增放宽/调试参数）、`real-over-temp.txt` SKIPPED（不人为加热/改阈值/越安全线，host/static 覆盖，真机仅低风险 `die_source`/`thermal_trips=0`/无 false trip）、`real-reboot-notify.txt` SKIPPED（不执行 reboot/shutdown/poweroff，notifier 未触发未验证）；最终无模块/无 `/sys/devices/panasonic_ec`/`/sys/module/panasonic_ec`、hwmon 恢复 8 项、旧 `sv` 无包/无 unit、旧仓库 HEAD=`4b517f6f...` status 空、dmesg 错误过滤空、无 rollback 触发、模块 sha256 不变；跳过项保留未验证；M2 carry-over 保留；已知 `tests/m3/check_static.py` 空/弱检查本轮未改留后续；当时 M4–M5 未执行（历史时点记录，当前见下注记）。

> 历史快照注记：上述 M2/M3 段落中的“M4–M5 未执行”是当时快照，保留历史事实不重写；当前 M4 最终 PASS 收口与 M5 文档/报告收尾见下（M5 完成、无待 verifier；M6 收口见下）。

**M4 离线实现/打包/离线门禁与证据完成；M4-5 `7e2e076` 修复已获 verifier PASS（接受 `7e2e076`+`a141b1f`）；M4-6A/6B 真机部署/权限/服务/CLI/`systemd-analyze security` 3.9 OK/故障演练/soak 1994s（33.2min）/384 样本/回滚/重装/最终 184s/36 样本短观察已实际执行并通过；M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS），M4 里程碑按“通过 + 明确保留 waiver/carry-over（逐项不宣称已通过）”收口：cold boot/重启后 udev/no_turbo 时序（后由 M6D 关闭）；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 暴露项（`ProtectKernelTunables` 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。M4 时点新栈 enabled+active managed/errors clean、旧栈未恢复（P5-1 后当前 live 见 §9.6）；M5 文档/报告收尾完成（`docs/upstream.md`、`docs/test-report.md`、`sv-tray` defer/not implemented；无待 verifier）**（提交链 M4-0 `a02aac0`、M4-1 `75ff9e2`、M4-2 `cc829b0`、M4-2b `1a46508`、M4-3 `54d006b`、M4-4 `519bf23`、M4-4b `980585e`、M4-5 `7e2e076`、M4-6D `fb6c934`、M4-6E `916ff70`）：单 crate std-only；M4-5 修复 ExecReload/RestartPreventExitStatus=2/退出码2、安全交还 gate/显式 SIGHUP ack、动态 auto-PL/skin backstop、doctor 新检查、udev `no_turbo` `cpu*` 权限规则、严格 packaging 清理、路径无关/clean-copy 门禁；生产 2489 行/测试 1688 行/合计 4177 行（≤2500/≤6000）；内核 C 780 + 头 675 = 1455 ≤1500；内核源码 sha C=`d4733d9f...`/头=`d6fab01b...`；模块 sha=`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df` 未变；M4-6A/6B 实际结果：新 deb `m4-6-sv_0.1.0-1_amd64.deb` sha=`dfb77afa72bedef41eb5c8765672e83275431a684561ad5fbe42e55159557ea3`；安装/`sv` 用户组/权限/no_turbo 0664 root:sv 与 sv 写 access/服务 managed/heartbeat1/errors 0/0/0/0/die ok/last none/doctor healthy 均实测通过；`systemd-analyze security` 3.9 OK（`ProtectKernelTunables` 设计未启用等暴露项已记录）；非法配置 SIGHUP fail-safe 恢复、stop/start、SIGKILL 约 6s clean 重启（未触发 watchdog，独立 watchdog 演练覆盖）、SIGSTOP 约 15–16s 内核 watchdog 交还 firmware + 安全 gate FIRMWARE + 显式 SIGHUP 恢复 + doctor unhealthy 保留历史、模块重载清零；soak **1994 s/384 样本**（MainPID 恒定、NRestarts 0、errors 全程 clean、temps min/max 记录、RAPL Δ=3,383,753,240 µJ、RSS 2908 kB/CPU 0.5% 恒定）；回滚/purge 全清理、旧 backup/旧仓库/旧 deb 未变；重装后 config 默认 sha `c2b9c0b1...`、最终短观察 **184 s/36 样本** 正常，当前新栈 enabled+active managed/errors clean；**保留 waiver/carry-over（逐项不宣称通过）**：cold boot/重启后 udev 权限时序、真实高负载/长时热变化 soak、M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）、M2 carry-over/旧栈恢复（旧栈不恢复）、RPM/Arch 仅静态检查、security 暴露项（`ProtectKernelTunables` 按设计未启用等）、PPD/真实电源状态、`tests/m3/check_static.py` 弱检查、其余 M2 硬件验证项；M5 文档/报告收尾完成（无待 verifier）；不标 M2/M3 完整通过（M4 按通过+waivers 收口，cold boot 时序 waiver 已由 M6D 关闭；M6 见下 M6 行与注记）。

| 清单项 | 里程碑 | 方法与说明 | 来源 | 证据等级 |
|---|---|---|---|---|
| 内核头文件/编译 | M1 | `/lib/modules/7.0.0-48-generic/build` 离线构建通过（含 M1-7 修复后重建），生成 `panasonic-ec.ko`（vermagic 匹配内核；sha256 见证据） | `ec/evidence/m1/build.log`、`ec/evidence/m1/m1-7-fix-modinfo.txt`、`m1-7-fix-sha256sum.txt`；`design.md §6 M1` | 实测（离线构建） |
| 静态无写路径审计 | M1 | 静态检查无写属性/写路径/module 参数，仅只读 ACPI integer 调用；无后台轮询；M1-7 新增强制检查 hwmon 可见性（`.is_visible` 仅 temp input/label 返回 0444）与恰好 5 个 `HWMON_T_INPUT \| HWMON_T_LABEL` 通道 | `ec/evidence/m1/static-checks.txt`、`m1-7-fix-offline-check.txt`；`tests/m1/check_static.py`；`design.md §3.1/§6 M1` | 实测（离线静态检查） |
| ABI / udev 冻结 | M1 | `docs/abi.md` 冻结 + `udevadm verify` 语法通过（udev 规则未安装/未真机验证）；M1-7 未改变冻结 ABI 语义 | `ec/evidence/m1/udev-verify.txt`；`docs/abi.md` | 实测（离线检查） |
| hwmon 可见性修复（离线+真机确认） | M1 | M1-5 加载 `EINVAL` 根因静态分析指向 `hwmon_ops` 缺 `.visible`/`.is_visible`；M1-7 补齐 `.is_visible`（仅 `type==hwmon_temp`、channel 在 `[0,PANASONIC_EC_TEMP_COUNT)`、`attr` 为 `hwmon_temp_input`/`hwmon_temp_label` 返回 `0444`，其他 `0`），离线重建/静态/host/udev 检查通过；M1-8 真机重试 `insmod` exit 0 确认修复有效 | `ec/evidence/m1/m1-7-fix-*.txt`、`real-retry-insmod.txt`；`tests/m1/check_static.py`；`design.md §6 M1` | 实测（离线修复+真机重试通过） |
| 真机加载/卸载 | M1 | M1-5 首次加载 `insmod` 返回 `EINVAL`（未加载，已记录）；M1-7 修复后 M1-8 重试：`insmod` exit 0，`/sys/devices/panasonic_ec/hwmon/hwmon8` 注册成功，`rmmod panasonic_ec` exit 0，模块/sysfs 无残留、dmesg 无 WARN/Oops、hwmon 列表恢复基线 | `ec/evidence/m1/real-retry-{precheck,insmod,rmmod}.txt`、`real-load-insmod.txt`；`design.md §6 M1` | 实测（真机重试通过） |
| hwmon/vendor 只读属性 | M1 | M1-8 实测：`temp1..5_input`=`26750,25750,24750,29150,25750` m°C，`temp1..5_label`=`memory,skin1,skin2,vr,charger1`；`panasonic_ownership=firmware`；`panasonic_cefm=0x0`/`eple=0x1`/`pen1=0x0`/`pen2=0x0`；`panasonic_errors` 两次均 `acpi_errors=0`/`invalid_temp=0`；目标属性 444；`pwm1`/`pwm1_enable`/`power1_cap*`/`fan1_input`/`panasonic_curve`/`panasonic_heartbeat` 均不存在 | `ec/evidence/m1/real-retry-attrs.txt`；`design.md §3.1/§6 M1` | 实测（真机只读验收通过） |
| 与现有只读工具温度对照 | M1 | M1-8 同轮读取：`memory↔SEN1(zone3)`、`skin1↔SEN2(zone4)`、`skin2↔SEN3(zone5)`、`vr↔SEN4(zone6)`、`charger1↔SEN6(zone7)` 均标签对应且差值 0 m°C（EC 与 thermal zone 原始值一致） | `ec/evidence/m1/real-retry-temp-compare.txt`；`design.md §6 M1` | 实测（真机对照通过） |
| 零 EC 写入审计 | M1 | 离线静态审计无写属性/写路径（仅只读 ACPI integer 调用）；M1-8 真机全程仅只读预检/只读 sysfs/thermal/stat 与授权加载/卸载，未写 EC/sysfs、未调用 `acpi_call`、未读写 `/proc/acpi/call`、未执行非授权 AML；采样后 errors `0/0`、dmesg 无错误 | `ec/evidence/m1/static-checks.txt`、`real-retry-zero-write-audit.txt`；`design.md §4/§6 M1` | 实测（真机只读/零写审计通过） |
| DMI fail-closed 行为验证 | M1 | 离线 host 自检覆盖非 `CFSV1*`/空/NULL 反例；真机预检 `product_name=CFSV1-2`，M1-8 加载/属性验收走 `CFSV1-2` 正路径并成功；跨 SKU/BIOS 未验证（白名单不放宽，M2+） | `tests/m1/test_panasonic_ec_core.c`、`ec/evidence/m1/real-retry-precheck.txt`、`real-retry-insmod.txt`；`platform.rs`；用户决定 | 实测（离线反例+真机 CFSV1-2 正路径） |
| M2 离线实现（锁定兼容+受控写 ABI） | M2 | `allow_writes` 仅默认 0/显式 1（无放宽参数）；锁定默认仅 M1 只读属性+写入口 `-EPERM`；解锁 ABI ownership/pwm1_enable/pwm1(0–100)/power1_cap([3,20]整数W,EPLT 0x0A)/panasonic_curve(cool/quiet)，命名序列/同锁串行/失败回退一次 best-effort 交还；无 M3 功能；离线构建、host 自检、静态检查、udev verify 通过；**M2-1/M2-2/M2-3 独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已通过；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；观察项见 M2-4A 行）；不标 M2 全量通过/完成** | `ec/evidence/m2/m2-offline-*.txt`；`docs/abi.md`；`tasks/TASKS.md`；`design.md §3.1/§4/§6 M2` | 实测（离线实现/静态/host 自检） |
| M2 真机写 EC 步骤 0–6 | M2 | 按长期授权执行且全部通过：锁定只读/解锁 ABI、MANAGED、curve、pwm1/_FSL、PL 10/5/20W（保留 manual 50%）、auto+handback、rmmod 交还；RAPL 10/5/20W=`9.96219/4.96277/14.66970 W`、handback=`9.96368 W`、额外 20W→handback=`15.34506→9.96382 W`、rmmod 后=`9.96249 W`（20W 偏低但容差内观察项；quiet/cool 短窗热差有限，无 RPM/0x79 读回）；PEN1=`0x1/0x32/0x64`、PEN2=0x0、CEFM=0x0、EPLE=0x1；errors 全程 0/0、最高 skin/VR/die=`21150/26750/39000 m°C`、无 fail-safe；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；旧栈恢复演练未执行、suspend/resume 归 M3；完整门禁仍未全关/不标全量通过/完成；当时 M3–M5 未执行（当前 M3 见 M3 行，当时 M4–M5 未执行；历史记录） | `ec/evidence/m2/real-write-summary.txt` 及 `real-write-*.txt`；`docs/gates.md` M2-4A；`tasks/TASKS.md` | 实测（M2 真机写 EC 步骤 0–6） |
| M3 离线实现（安全硬化：默认写/心跳/临界/PM/卸载） | M3 | 移除 `allow_writes`；唯一参数 `heartbeat_timeout` 默认 15/范围 5–30（越界 `-EINVAL`）；`panasonic_heartbeat` 0664（1/0；写仅 `1` 需 MANAGED，非法 `-EINVAL`/未 MANAGED `-EPERM` 零写）；watchdog/thermal delayed work 周期 1 s，阈值 skin≥43000/VR≥52000/die≥90000、连续 3 次，die 缺失降级报告，suspend/resume 强制 FIRMWARE 不自动 MANAGED，reboot/exit 交还；`panasonic_errors` 前两行兼容并追加计数/原因；离线构建、M1/M2/M3 host 自检、静态（1455≤1500）、udev verify 通过；M3-2 init 仅 die zone 存在性检查（不读温度/不评估 ACPI）；**M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`）；M3-3 文档/方案澄清完成（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已通过、G SKIPPED（不标 M3 完整通过/完成；跳过/未验证见真机行）；模块 sha256 不变（6bcea743...）；已知 `tests/m3/check_static.py` 空/弱检查未改留后续** | `ec/evidence/m3/m3-offline-*.txt`；`docs/abi.md`；`docs/gates.md` M3；`design.md §3.1/§4/§6 M3` | 实测（离线实现/静态/host 自检） |
| M4 离线 + M4-6A/6B 真机实测（用户态守护/CLI/systemd/udev/packaging/soak/rollback/reinstall；M4 最终 PASS 接受 916ff70/M4-6E 文档收口 + 保留 waivers） | M4 | 离线 verifier 初核 FAIL → M4-5 `7e2e076` 修复获 PASS（接受 `7e2e076`+`a141b1f`）；M4-6A/6B 实际完成安装/权限/服务/CLI/`systemd-analyze security` 3.9 OK/故障演练（reload/stop-start/SIGKILL journal ~6s & wall ~8s clean restart/watchdog 15–16s + 显式 SIGHUP + module reload）/soak 1994s 384 样本（MainPID 436592 恒定、NRestarts 0、errors 全程 clean、temps min/max、RAPL Δ=3,383,753,240 µJ、RSS 2908 kB/CPU 0.5%/段3时间戳±1s脚注）/rollback+purge 全清理/重装（new deb sha `dfb77afa...`，config 默认 sha `c2b9c0b1...`）/最终 184s 36 样本观察（CPU 0.5–0.7%）；当前新栈 enabled+active managed/errors clean，旧栈未恢复；**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS）；M4 按“通过 + 保留 waiver/carry-over”收口（cold boot udev/no_turbo 时序后由 M6D 关闭、真实高负载/长时热 soak、M3 G 跳过项、M2 carry-over/旧栈恢复 waiver、RPM/Arch 静态、security 暴露项、PPD/电源状态、check_static 弱检查、其余 M2 硬件项，逐项不宣称通过）**；该行数值为 `7.0.0-48-generic`/`0.1.0-1` 历史快照，不改写为 56 测得（当前 M6 见下）；M5 文档/报告完成（无待 verifier）；M2/M3 未关（历史/waivers 保留） | `ec/evidence/m4/m4-6-*`（22 文件，含 `m4-6c-doc-commit.txt`/`m4-6-push.txt`/`m4-6d-doc-fix.txt`/`m4-6e-doc-fix.txt`）、`ec/evidence/m4/m4-5-clean-copy-check.log`、`docs/gates.md` M4、`docs/daemon.md`、`docs/cli.md`、`docs/abi.md`、`docs/authorization.md`、`tasks/TASKS.md` | 实测（离线 + 真机 L2 部署/soak/回滚/重装；最终 verifier PASS 接受 916ff70/M4-6E；M4 按通过+waivers 收口） |
| M6 真机收尾 + DKMS 打包 0.1.0-2 + 56 cold boot（M6-1 PASS；M6B PASS；M6C/M6D PASS；M6-3 NOT MET；M6-4 PARTIAL；不宣称 M0–M6 全部完整通过） | M6 | **M6-1 PASS**：仅删除 `/etc/modules-load.d/acpi_call.conf`（备份 sha `8ac9c63a...`）；用户 autoremove `acpi-call-dkms` 未重装；56 cold boot 确认 `acpi_call` 不加载、`/sys/module/acpi_call` 与 `/proc/acpi/call` 不存在。**M6-3 NOT MET（waiver 保留）**：8 核满载 185.3 s 时 VR=51.25 °C≥51 °C 硬停止线安全停载；未达 30–60 min/≥340 样本（51 样本/250 s 含冷却）；观察 tier balanced→performance @10 s、PL 17→20 @10 s、20→19 @180 s、停载后 balanced/17 W，curve/no_turbo 未切换；errors 全程 clean、无新增 journal/kernel error/WARN/Oops/trip，非代码缺陷。**M6-4 PARTIAL（waiver 保留）**：真实 s2idle suspend/resume 与 FIRMWARE hold（firmware/heartbeat0/pwm1_enable3/cool/errors clean/last_reason=resume、不自动抢回）、显式 `systemctl reload sv` 恢复 managed/heartbeat1/errors clean/doctor healthy 已验证；RTC 可控自唤醒未验证（alarm +45 s 读回有效但 suspend 立即返回/同秒清 alarm、实际睡眠约 353 s、唤醒源未明），state 冻结快照 `last_reason=suspend` 与 sysfs `resume` 差异及 AC/online 1→0 已记录。**M6B PASS（独立 verifier PASS；M6B 历史时点，当时 48/56 均存在）**：`sv 0.1.0-2`（`Depends: systemd, dkms`）、仅 DKMS 源无静态 `.ko`、postinst 幂等注册并 build/install 当前内核、新增 `prerm`/`postrm`、升级移除旧 extra；当时（M6B）48/56 模块 `/lib/modules/<kver>/updates/dkms/panasonic-ec.ko.zst`（当时 48 sha `5f5ba5d1...`/解压 `cb8c0124...`，56 sha `64cbf0d6...`/解压 `21fc3a62...`），vermagic 正确（48 后于 2026-12-23 07:59 被用户 purge）；新 deb `m6b-sv_0.1.0-2_amd64.deb` sha `d4cb6b98...` 安装/升级/幂等通过；`m4-offline-check.sh`（M6B 时点）exit0 `M4 OFFLINE CHECK: OK`；RPM/Arch 仅静态（Arch `post_remove`/RPM `%postun` DKMS 卸载顺序为已知限制）。**M6C/M6D PASS（独立 verifier PASS；cold boot 时序 waiver 关闭）**：07:19:22 CST `shutdown -r +3` 延迟调度（计划 07:22:22，可取消，核验时 boot_id 未变）；真实 cold boot 进 `7.0.0-56-generic`，新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`，`systemd-modules-load` 07:22:50 加载 `panasonic_ec` 早于 `sv.service` 07:22:52，PID 848 `sv:sv` 无 CAP/NRestarts=0，managed/heartbeat1/errors 0/0/0/0/die ok/last none/doctor healthy，hwmon6 写属性与 `no_turbo` `0664 root:sv`/读 `0444 root:sv`/sv 写测试 rc0，初始电池 power-saver/10 W/no_turbo=1/quiet，插回 AC 后 `balanced/17 W/no_turbo=0/on_battery=false`；**当时** 48 保留 Advanced 备用（后于 2026-12-23 07:59 被用户 purge；当前仅 56、无 48 备用）；观察 MOK key 未 enrolled/Secure Boot disabled/Setup Mode taint、早期 `die_source` warning 后恢复 ok、`systemd-modules-load` 早期日志缺 `_SYSTEMD_UNIT`、无关 `ucsi_acpi PPM init failed`、`/usr/bin/svlc` 为 VLC 系统文件；**cold boot/重启后 udev/no_turbo 时序 waiver 关闭**。M6/P5-1 前历史时点 live：仅 56/`sv 0.1.0-2`/DKMS 仅 56 installed（无 48 内核/headers/模块，无 48 备用；48 于 2026-12-23 07:59 被用户 purge，未重装任何内核）/PID 848/AC online=1/BAT1 Full/100/balanced/17 W/no_turbo=0/quiet/doctor exit0；旧栈保持卸载/备份未改/未恢复；不宣称 M0–M6 全部完整通过，M6-3/M6-4 与 M2/M3/M4 其余 waivers 保留 | `ec/evidence/m6/m6-*`、`m6b-*`、`m6c-*`、`m6d-*`、`m6e-final-commit.txt`（M6F 不创建证据文件；目录当前递归 49 文件未改）；`docs/gates.md` M6；`docs/test-report.md` §5A；`tasks/TASKS.md` | 实测（M6-1/M6-3/M6-4/M6B/M6C/M6D；独立 verifier M6B PASS/M6D PASS；M6E 最终文档收口；M6F 纯文档收口与 48 purge 现状同步） |
| M3 真机演练（watchdog/心跳/临界/AML 失败/suspend-resume/卸载重载） | M3 | **低风险子集 A/B/C/E/F 已执行并通过（实测）**：A 默认加载 user-visible 值 firmware/mode3/cool/hb0/pwm1=0/cap=0/min-max=3000000/20000000/CEFM=0x0/EPLE=0x1/PEN1=0x0/PEN2=0x0、temps 21150/20050/19550/23750/22650 m°C、errors 两次 acpi=0 invalid=0 wd=0 thermal=0 die_source=ok last_reason=none、零 sysfs 写、rmmod exit0；B 合法 5/30 加载 exit0 参数回读 5/30、非法 4/31/0/-1 insmod exit1 `Invalid parameters` 无模块/sysfs/EC 读写；非 MANAGED heartbeat 1\n/2\n/\n/1\n\n 均 exit1 状态/errors 不变；managed takeover exit0 读回 managed/mode2/cool/hb1/CEFM0x0/EPLE0x1/PEN1 0x0/PEN2 0x0/errors0/0；MANAGED heartbeat=1 写 exit0 读回1；有效 handback ownership=firmware exit0 读回 firmware/mode3/cool/hb0/errors0/0；C timeout5 加载/managed exit0、8 次每秒 heartbeat=1 写 exit0、停止 sleep8 后 firmware/mode3/cool/hb0/watchdog_timeouts=1/thermal_trips=0/acpi=0/invalid=0/die_source=ok/last_reason=watchdog，+1s 稳定；E 默认加载 sleep5 die_source=ok/thermal_trips=0/acpi=0/invalid=0/wd=0/last_reason=none/temps 21150/20050/19550/23750/22150 m°C、未加热/未改阈值/无 false trip；F 默认 5 次 insmod/rmmod 均 exit0 无残留/dmesg 无错；1 次 MANAGED timeout15 写 managed/hb1 exit0 读回 managed/mode2/cool/hb1/errors0/0、rmmod exit0 无残留/dmesg 无错（卸载后无法读回 handback 结果/errors，以 rmmod exit0/无残留/无 dmesg 异常为证，exit handback 为 best-effort 写 EC）。**G SKIPPED（未验证）**：`real-suspend-resume.txt`（mem_sleep=[s2idle]、无本地控制台/未验证可靠 RTC 唤醒，禁止经 SSH 强行 echo mem）、`real-aml-fail.txt`（无安全非后门真机注入器，host mock 覆盖，不得新增放宽/调试参数）、`real-over-temp.txt`（不人为加热/改阈值/越安全线，host/static 覆盖，仅低风险观察）、`real-reboot-notify.txt`（不执行 reboot/shutdown/poweroff，notifier 未触发）。最终无模块/无 sysfs、hwmon 恢复 8 项、旧 `sv` 无包/无 unit、旧仓库未变、dmesg 错误过滤空、无 rollback；**不标 M3 完整通过/完成** | `ec/evidence/m3/real-{precheck,stepA-default,stepB-params-heartbeat,stepC-watchdog,stepE-thermal,stepF-reload,suspend-resume,aml-fail,over-temp,reboot-notify,drill-summary,drill-git-check}.txt`；`docs/gates.md` M3 真机演练方案/记录 | 实测（M3 真机低风险子集；G 跳过未验证） |
| `EPLT` 语义受控观测（值固定 10） | M2 | 经授权停旧栈后受控对照，固定 PL1/PL2/负载只观察 EPLT；自定义 PL 高字节保持 `0x0A` | `sv-spec.md §3`；用户决定 | 未验证（待 M2） |
| `0x79` 不可读回验证 | M2 | 只做写入顺序审查 + 受控负载外部效果；不得声称读回 | `sv-spec.md §1/§4/§10` | 未验证（待 M2） |
| 曲线 `0x02` S0i3 / `0x0D+` | M2 | 受控 S0i3/热基准会话，看温度/曲线外部效果（无 RPM） | `sv-spec.md §4/§7/§8 T4.2/§9` | 未验证（待 M2） |
| 冷启动 `[0,~3s]` 窗口 | M2 | 受控 cold boot/boottime 精确采样 | `sv-spec.md §9` | 未验证（待 M2） |
| 电池 80% 充电阈值 | M2 | Windows 侧佐证或受控充电实验 | `sv-spec.md §7/§9` | 未验证（待 M2） |
| `TFN2` 映射 | M2 | 后续逆向/对照实验 | `sv-spec.md §7/§9` | 未验证（待 M2） |
| 跨 SKU/BIOS 兼容性 | M2+ | 多台/多 BIOS 的 DMI 与 AML 对象/表值对比；不是放行依据，白名单不放宽 | `design.md §8`；用户决定 | 未验证（待 M2+） |
| 自动档/电池基线真机复核 | M2 | 新栈真机复核 auto 10/60/5/60、全核 >50%、电池 power-saver+10 W cap、AC unknown=battery、手动优先、缺遥测保持 | `tests/behavior/decisions.md §B.1` | 未验证（待 M2） |
| 其余旧阈值采用前实测确认 | M2 | `docs/contract.md §8.1–§8.3` 非 B.1 旧阈值（温度线、PL 包络、门控、其余时间阈值等）采用前结合对应里程碑实测确认 | `docs/contract.md §8`；用户决定 | 未验证（待 M2） |
| PL `0x00` 仅拒绝路径验证 | M2+ | 代码校验/单测拒绝路径；不硬件测试 | `design.md §2/§3.1`；用户决定 | 未验证（待 M2+） |
| 旧文档 `S0i1/S0i3` 分支 | M2 | 受控电源态读回分支效果（只读观测） | `sv-spec.md §3/§5` | 未验证（待 M2） |

> 以上清单均为后续轮次/授权后的验证项，不是 M1 阻塞的人类决定项；M1 已于 2026-12-22 完成（离线构建/静态检查/host 自检/ABI 与 udev 冻结 + M1-7 可见性修复 + M1-8 真机只读验收：`insmod`/属性/温度对照/零写审计/`rmmod` 全部通过有证据）；M1 未验证非阻塞项为跨 SKU/BIOS（M2+）与 udev 规则实际组权限/`sv` 组（M4）；**M2 离线实现与 M2-3 独立 verifier 快速复核 PASS（接受 `86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并实测通过（`real-write-summary.txt`）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；曲线短窗热差有限、20W 实测偏低但容差内观察项），不标 M2 全量通过/完成；M2 硬件验证项仍为未验证；M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`）、M3-3 文档/方案澄清（`046c15b`）、M3-4A 真机低风险子集 A/B/C/E/F 通过、G SKIPPED、M3 真机演练未执行完整全量、跳过项保留未验证、不标 M3 完整通过/完成；M4-5 `7e2e076` 修复已获 verifier PASS（接受 `7e2e076`+`a141b1f`），M4-6A/6B 真机部署/soak（1994s/384 样本）/回滚/重装/184s 短观察已实际执行并通过；M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/当前活机状态 PASS），M4 按“通过 + 保留 waiver/carry-over”收口（cold boot/重启后 udev 权限时序后由 M6D 关闭、真实高负载/长时热变化 soak、M3 G 跳过项、M2 carry-over/旧栈不恢复、RPM/Arch 静态、security 暴露项、PPD/电源状态、check_static 弱检查、其余 M2 硬件验证项，逐项不宣称通过）；当前新栈 enabled+active managed/errors clean、旧栈未恢复；M5 文档/报告完成（无待 verifier）；M6-1 PASS/M6B PASS/M6C/M6D PASS（独立 verifier；真实 56 cold boot、当时 DKMS 48/56、`sv 0.1.0-2`、PID 848、cold boot 时序 waiver 关闭；48 后于 2026-12-23 07:59 被用户 purge，当前仅 56 installed、无 48 备用，M6F 纯文档收口不改证据/系统/代码）、M6-3 NOT MET/M6-4 PARTIAL（waiver 保留），不宣称 M0–M6 全部完整通过；M2/M3 未关（历史/waivers 保留）**。

### 9.3 P2 离线状态与旧阈值来源映射（2026-12-23，纯离线；未真机）

> P2 契约（`tasks/TASKS.md` 顶部）已完成用户态策略层**离线实现/测试/离线门禁**；未真机加载/写入/部署、未运行真实 daemon 写路径、未改系统/旧仓库/旧证据；M0–M6 历史结论/waiver 不变，不宣称 P2 真机通过。证据 `ec/evidence/p2/`。

| P2 行为 | 旧来源（`/root/sv1/sv`，只读） | 新实现/测试（`/root/sv-next/userspace`） | 备注 |
|---|---|---|---|
| PI 风扇公式/门控/状态机 | `crates/sv-core/src/fan.rs` 13 tests + `sentinel/sv-sentinel.sh` 常量 | `src/fan.rs`（13 同名 unit tests 逐项迁移）+ `tests/p2_fan.rs`/`tests/p2_daemon.rs` | 默认仍 `auto`；`mode="pi"` opt-in |
| skin-trust 投票/包络/冻结/VR/die 域 | `crates/sv-core/src/skin_trust.rs` 46 tests | `src/skin_trust.rs`（46 同名 unit tests 逐项迁移）+ `tests/p2_daemon.rs` | daemon 默认 `skin_trust=true`；内核临界保护不变 |
| vendor 0xFF/staging/手动优先 | `crates/sv-core/src/{vendor,pl}.rs`、`engine.rs` tests | `src/vendor.rs` + `tests/p2_vendor.rs`/`tests/p2_daemon.rs` | 适配 P1 ABI `panasonic_vendor_perf`；ready 基于实际已应用 duty≥90×5 且 VR≤48，floor 100 仅 staged+负载；daemon 读取 manual marker，`LeaveManual` 先 off 成功再写 PWM（off 失败 pending/60 s 重试不写手动 PWM） |
| PL 双值/电池 cap/floor/包络 | `model.rs`/`governor.rs`/`pl.rs` 旧阈值（§8.1） | `src/model.rs`/`src/sysfs.rs` + `tests/p2_pl.rs` | `pl1=min(w,17)`,`pl2=w`；battery/unknown 10；floor 3；旧 `power1_cap` fallback 安全方向 |
| EPP/no_turbo/AC 边沿 | `policy.rs`/`turbo_guard.rs` 旧 `epp_for`/`lever_check`；旧 shell EPP 丢弃 | `src/epp.rs` + `tests/p2_epp.rs` | 仅写发现 `cpu[0-9]+/cpufreq/energy_performance_preference`；Sv 每 tick 纠偏，System 仅首次进入/Sv→System 写一次 neutral `balance_performance`（PPD 后续改动保留，reload 重置 transition）；`platform_profile`/PPD 只读 |
| 启动/恢复重断言/漂移 | `engine.rs` bootstrap 45/180、`policy.rs` 周期/gap、旧 `resume_trigger` | `src/reassert.rs` + `tests/p2_reassert.rs`/`tests/p2_daemon.rs` | 时钟注入；失败退避 60 s 不降级安全 gate |
| 意图文件/manual marker | `crates/sv-core/src/{policy,config,...}` 旧 `/var/lib/sv`/marker 语义 | `src/intent.rs` + `tests/p2_intent.rs`/`tests/p2_daemon.rs` | 纯逻辑/临时路径；daemon 每 managed tick 经 backend 只读 `/proc/uptime`（首字段浮点秒向下取整，读不到/解析失败回退传入 boot）与 `/proc/sys/kernel/random/boot_id`（trim 非空才 Some，否则 None），以 `(marker_now,current_boot_id)` 分类 `Paths.manual_fan_file`（默认 `/run/sv-sentinel/manual-fan`）；Active 优先于自动/PI/曲线并阻止 staging，Invalid 仅告警；除只读 `/proc` 与 daemon mock 外不读/不写真实系统路径；生产时钟/P3 命令面未验证 |
| 旧 `/etc/sv.conf` 迁移 | 旧 `sv.conf`/INI 解析；`systemd/sv.conf.example` | `src/migrate.rs` + `tests/p2_migrate.rs` | 仅库/函数测试；CLI 暴露留 P3/P4；不实际迁移系统文件 |
| 新配置 schema/默认省略 | 旧 `fan_*`/timer 键；`systemd/config.toml` | `src/config.rs`/`src/model.rs` + `tests/p2_config.rs` | `Config::default().to_toml() == systemd/config.toml` 逐字一致；默认行为不变 |

- 旧阈值来源映射：§8.1（auto 10/60/5/60、battery 10 W cap、PL 17 W ceiling）、§8.2（skin/VR/die 线、PL 包络/步进/滞回、skin backstop、floor 3）、§8.3（门控/PI/skin-trust/vendor/重断言）为旧标定值来源；P2 按 P2 契约冻结数值移植为纯逻辑常量并测试，不宣称新真机标定；内核临界保护（skin≥43/VR≥52/die≥90×3）与 ABI 语义不变。
- 旧 46 skin/13 fan 行为逐项迁移对应清单见 `docs/gates.md` P2 记录与 `ec/evidence/p2/p2-test-map.txt`（同名 unit tests 保留原名便于核对；新增集成测试见 `tests/p2_*.rs`）。
- **P2 独立 verifier FAIL 修复轮（2026-12-23，纯离线；未真机/未 verifier 复核；契约见 `tasks/TASKS.md` 顶部）**：AC 边沿失败 60 s 退避（期间不重写 `/var/lib/sv/{tier,turbo}`，新边沿/用户更改重置）；resume 强制重断言失败消费 `pending_resume` 并 60 s 退避（`force_resume` 仅清既有退避）；daemon 接入 `config.bootstrap_at`（空禁用/自定义/start+reload origin=now）、PL 步进 `config.pl_step_interval`、`PlMode::Manual` 按 `config.pl_reassert` 周期重发（`pl_last_send` 重置，写失败仍 abort）；自动 PL `PL_DUTY_STABLE_PCT=2`/`PL_ROOM_C=47`/`PL_ROOM_HYST_C=2`/`PL_FAR_VR_C=43=47−2×2` 与 `allow_up=rate_ok&&(duty_stable||far)`（单侧未知不稳定、`(None,None)` 不阻塞）；外部 vendor on + manual marker 记录 `manual_after_leave`，off 成功严格 off→enable→pwm、off 失败 60 s 重试不写手动不伪装 manual、手动写失败 abort；生产控制 tick `DAEMON_TICK_S=5`（`<15` heartbeat 余量，`tick_due` 首 5 s 后每 5 s，main 1 s 信号轮询）；reload managed 接管 `skin.note_gap` 重开 120 s settle；`merge_policy.errors` 仅非空输出 additive state `policy_errors`（不覆盖 last_error）；start/reload 以 `/var/lib/sv/mode` 有效 mode 覆盖 `firmware_handback`（sv 接管/system 交还/missing 用 config/invalid 保守 system），进入 handback 前有 cpuN 节点时写一次 neutral `balance_performance`（失败 abort/交还 firmware），运行时 managed-System 仍仅 transition 写一次中性 EPP、PPD 只读。测试数 157→161（阶段 A +6、阶段 B 新增 4：`p2_daemon::{daemon_tick_constant_is_5s_with_heartbeat_margin_and_schedule,reload_restarts_skin_settle_before_trust_votes_again,invalid_intent_files_surface_additive_policy_errors_without_last_error}`、`p2_epp::daemon_mode_file_overrides_handback_on_start_reload_and_epp_failure`；`p2_epp` System 测试调整为 managed transition 路径）。

### 9.4 P3 离线状态与旧 CLI→新 CLI 映射摘要（2026-12-23，纯离线；已获独立 verifier PASS `f1cb3f0`；未真机/未部署）

> P3 离线实现/测试/离线门禁完成（`userspace/src/{cli,menu,completions,service}.rs` 等；179 tests；`cargo fmt/test/clippy`、release build、`m3-offline-check`/`m4-offline-check` 全通过；证据 `ec/evidence/p3/`），并已获**独立 verifier PASS（`f1cb3f0e510b83b23159a737ca255b439b621052`，179 tests，无阻塞）**；保留未真机部署/未运行真实 daemon 写路径的历史边界；M0–M6/P2 历史结论与 waivers 保留，不宣称 P3 真机通过或 M0–M6 全部完整通过。细节见 `docs/cli.md`、`docs/daemon.md §8`、`docs/gates.md` P3 记录。

| 旧 `sv` CLI/行为（`/root/sv1/sv`，只读参考） | 新 P3 CLI/行为（`userspace`） | 备注 |
|---|---|---|
| `status`/`doctor` | `status`/`doctor`（旧 11 项保留 + 新增 7 项=18 项，`--all`/`--kv`） | 既有 JSON/退出码/文本前缀保持；doctor unhealthy exit1 |
| `tier`/`intent`（旧写意图/旧语义） | `tier` 别名 `intent`：写 `/var/lib/sv/tier` + config 双写/reload；config 写失败意图成功则成功不 reload | `dry-run` 两者不写；非法 config 仍 exit2 |
| `mode`/`firmware` | `firmware` 别名 `mode`：`on`=handback/system、`off`=sv；写 `/var/lib/sv/mode` + config 双写 | 既有 `firmware on|off` JSON/退出码保留 |
| `turbo` | `turbo` 写 `/var/lib/sv/turbo` + config 双写 | 三态 `auto/on/off` |
| `fan`/`fan-speed`/fan profile | `fan` 保持；`fan-profile` 读/list/quiet/cool（清 marker）；`fan-speed <0-100>` 写/删 marker（0 release，不写 config/不 reload） | marker 格式兼容 P2 `classify_manual_fan`；daemon 每 tick 执行/`LeaveManual` |
| `pl` auto/N | `pl` 无参只读（config/effective 双值/observed 双值）；`pl auto\|N` 保持；`pl N M` 仅 N==M；`--reset`/`--clear` 写 Auto | 不直接写硬件/root 写 |
| `restore`/`preset`/菜单 | `restore`（默认 config handback=true + 三意图 + 删 marker + reload）；`preset quiet=balanced+quiet/cool=balanced+cool/max=performance+cool`；`menu` 线性可注入交互菜单（同 CLI 语义，`--dry-run` 透传） | 不停服务/不改 autostart；无托盘/GUI/raw mode |
| `off`/`on`/`autostart`/systemctl | 经注入 `ServiceRunner` 调 `systemctl`：`off=stop sv.service`；`on=reset-failed→start sv.service`；`autostart status/on/off=is-enabled/enable/disable sv.service`；测试 mock runner | 生产唯一 `Command::new("systemctl")` 集中在 `service.rs`；dry-run 不调用；失败 exit3 |
| `overview`/`sensors`/`policy`/`config`/迁移 | `overview`（摘要+详情+`--follow/--watch --interval 1..=3600` 默认5）；`sensors`（缺 hwmon exit3 降级）；`policy`（意图三态/desired lever/marker/PPD 只读）；`config` 只读；`config migrate --from/--to/--dry-run` 调 P2 迁移逻辑 | `overview --follow` 与 `--json/--kv` 冲突 exit2；缺/非法意图 policy exit0 带 source/error；冲突 fail-closed exit2/IO exit3 |
| `completions`/`probe`/全局 flags | `completions bash|zsh|fish`（命令表生成含全部可见命令/别名）；`probe [--ec]` 只读本地适配（缺/不可读 exit3）；`--json`/`--kv`/`--dry-run`/`-h/--help`/`-V/--version`；`--json+--kv` 冲突 exit2；未知命令建议 exit2 | `bash` 字面量仅受控 `src/completions.rs`；脚本/网络/ACPI/平台写/新 deps/unsafe 禁令保持 |
| 旧 doctor ~17 项 / 旧 socket/executor/privileges 等 | 新 18 项，映射/删除：`executor`/`writer`→`hwmon`/`ownership`/`errors`；`units`/`socket` 删除（无 socket/旧 unit，用 state/ownership/heartbeat）；`heartbeat`→`heartbeat`；`pl_heartbeat`→`pl`；`policy`→`config`/`intent`；`epp`→`epp`；`turbo_guard`→`no_turbo`+`temps`；`privileges`/`deploy`/`versions` 并入 config/state/ownership（真机/P4/P5 留后续）；`platform`/`platform_profile`/`power`→只读 `ppd_maybe`+rapl/on_battery（绝不写 `platform_profile`） | `ppd_maybe` 不影响 healthy |

- 静态 m4 最小适配：唯一 `Command::new("systemctl")` 限制在 `userspace/src/service.rs`；`bash` 字面量仅允许 `userspace/src/completions.rs`（仍禁 Python/`/bin/sh`/运行时脚本/网络/ACPI/平台写/新依赖/unsafe allowlist 外/EPP 白名单外），全部旧安全检查与断言保留。
- 未验证：P3 真机命令/菜单/follow/off/on/autostart/部署（独立 verifier 已 PASS `f1cb3f0`）；P4/P5 系统集成与真机校验未执行。


### 9.5 P4 离线状态（systemd/udev/打包 0.2.0-1 与升级/回退步骤；2026-12-23，纯离线 + P4 修复轮；已获独立 verifier PASS `8fd345c`，183 tests；P4 未真机安装/升级/回退；真机升级/切换由 P5-1 执行，见 §9.6）

> P4 契约（`tasks/TASKS.md` 顶部）已完成纯离线实现/构建/校验，并完成 verifier FAIL 修复轮：systemd/udev/sysusers/tmpfiles、Deb `sv 0.2.0-1`（DKMS `panasonic-ec/0.2.0`）离线构建、RPM/Arch 静态一致、升级/回退步骤文档冻结、P3 观察项小修（FsBackend 意图/marker 原子写、doctor pl/vendor_perf 读错误区分、命令级 flag 严格校验），以及 Debian `preinst` 升级顺序修复（旧 0.1.0 DKMS 在 dpkg 删除旧源前清理；RPM `%pre`/Arch `pre_install`/`pre_upgrade` 同步）、tmpfiles 仅目录（不预创建 manual-fan）、`FsBackend::write_atomic` O_EXCL+唯一后缀+重试、离线升级顺序/脚本模拟；**P4 阶段未安装/升级/回退/卸载任何包或内核，未部署、未改系统 `/etc`/`/var/lib/sv`/`/run`/`/sys`、未启停服务、未加载模块、未写 EC**；P4 时点活机为 `7.0.0-56-generic` + `sv 0.1.0-2` + `panasonic-ec/0.1.0`（P5-1 后当前 live 见 §9.6）；测试 **183 passed**；最终证据 `ec/evidence/p4/`（新 deb sha256 `9982aa0a0393d301d70e7becd1067551bfc35b386b15c369cfbaba467ba2d1ab`，保留旧失败轮 `.pre-fix` sha `fd7c1909...` 与阶段 A `.fix-a` sha `67dcdc48...`）；P4 修复轮已获独立 verifier PASS（最终提交 `8fd345c76dfe5b5288f4249ba193364100ea9225`，父 `2c053ce2f783f0a9b5036c919b25d8bc0bf49932`，183 tests；P4 首轮 `p4-diff-stat.txt` pre-commit 旧值残留仅为历史注记、由 post-commit 29 文件/1305+ 覆盖且不阻塞）；P4 不宣称真机安装/升级/回退通过。

- **systemd/sysusers/tmpfiles（repo 内）**：
  - `systemd/sv.service` 保持非特权 `User=sv`/`Group=sv`、`ExecReload`、`RestartPreventExitStatus=2` 与既有加固；`ProtectSystem=strict` 保持；**不启用 `ProtectKernelTunables`**（需写 hwmon/`no_turbo`/EPP sysfs）；`ReadWritePaths=/run/sv /var/lib/sv`（`/run/sv/state.json` 与 `/var/lib/sv` AC 边沿意图）。
  - `systemd/sv.sysusers.conf`：`g sv -`、`u sv - ... /run/sv /usr/sbin/nologin`（主组仍 `sv`，兼容 hwmon `chgrp sv`）；新增 `g sv-ctl -`（不硬编码成员/账号）。管理员人工加入桌面用户：`usermod -aG sv-ctl <user>`（postinst/RPM `%post`/Arch `post_install` 仅打印提示，不自动改用户）。
  - `systemd/sv.tmpfiles.conf` 精确 active 行（4 行；P4 修复轮移除 `f` 行）：`d /run/sv 0755 sv sv -`、`d /etc/sv 0755 root root -`、`d /var/lib/sv 2775 sv sv-ctl -`（setgid 继承 `sv-ctl`，`sv` 可写、`sv-ctl` 成员可写/rename）、`d /run/sv-sentinel 2775 sv sv-ctl -`；**不预创建空 `manual-fan`**（目录 2775 允许 `sv-ctl` 成员创建/rename/删除 marker；CLI `fan-speed` 原子按需创建 0664，`fan-speed 0` 删除；空文件仍 `Invalid("empty")`，不拥有 fan；旧部署空 marker 人工删除或 `sv fan-speed 0`）。
- **udev 仅权限规则**：`systemd/70-panasonic-ec.rules` 保留 hwmon `chgrp -R sv /sys%p` 与 `intel_pstate/no_turbo`（`KERNEL=="cpu*"`、`chgrp sv`+`chmod 0664`）；新增 EPP：`SUBSYSTEM=="cpu", ACTION=="add|change", KERNEL=="cpu[0-9]*"` 对 `/sys/devices/system/cpu/%k/cpufreq/energy_performance_preference` 执行 `/usr/bin/chgrp sv` 与 `/usr/bin/chmod 0664`。glob `cpu[0-9]*` 仅匹配 `cpu0..cpuN`（不含 `cpufreq`/`cpuidle`）；无 `ATTR{...}=` 值写、无 `TEST` guard、无脚本/服务/root helper/EC/AML/平台写；`udevadm verify` 通过；真实 EPP 驱动加载时序未验证（P5）。
- **打包**：Deb `Package: sv`、`Version: 0.2.0-1`、`Architecture: amd64`、`Depends: systemd, dkms`；DKMS `PACKAGE_NAME="panasonic-ec"`/`PACKAGE_VERSION="0.2.0"`/`AUTOINSTALL="yes"`，源目录 `/usr/src/panasonic-ec-0.2.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}`（自 `kernel/panasonic-ec/` 复制，C/H hash 不变 `83a990...`/`8355...`）；Deb payload 13 文件，新增 `/usr/share/doc/sv/config.toml.default`（与 `systemd/config.toml` 逐字一致），`/etc/sv/config.toml` 为 conffile，无静态 `.ko`/scripts/tests/evidence/target/.git/`.py`/`.sh`；`build-deb.sh` 默认输出 `ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`（可 `$1` 覆盖，不覆盖旧 deb）。RPM `sv.spec`/Arch `PKGBUILD`/`sv.install` 同步 0.2.0 路径/默认配置/脚本语义；`rpmbuild`/`makepkg` 缺失，仅 `bash -n`/`sh -n` 与静态检查，未实际构建。
- **preinst（P4 修复轮；DEBIAN 控制脚本 0755，payload 仍 13）**：`build-deb.sh` 安装 `DEBIAN/preinst`；`install|upgrade` 且 dpkg 删除旧源前：检测旧注册 `dkms status -m panasonic-ec -v 0.1.0` 含 `panasonic-ec/0.1.0`；旧源 `/usr/src/panasonic-ec-0.1.0` 存在→`dkms remove -m panasonic-ec -v 0.1.0 --all`（失败 fail 阻止 dpkg 继续/半升级；不 rmmod/不停服务）；旧注册存在但旧源缺失（broken）→校验 `/var/lib/dkms/panasonic-ec/0.1.0` 是目录且非 symlink 后精确 `rm -rf -- /var/lib/dkms/panasonic-ec/0.1.0`（失败 fail；不碰 0.2.0/其他版本/模块文件；stderr note）；清理后断言旧注册不再出现否则 fail；`dkms` 缺失时仅旧 DKMS 树 `/var/lib/dkms/panasonic-ec/0.1.0` 存在才 fail（fresh no-op）；重复调用幂等；无 `|| true`/无 service/模块/EC 命令。
- **RPM/Arch pre 阶段（P4 修复轮）**：`packaging/rpm/sv.spec` `%pre -p /bin/sh` 与 `packaging/arch/sv.install` `cleanup_old_dkms()`（`pre_install`/`pre_upgrade` 调用）执行同语义旧 0.1.0 清理（源存在→dkms remove+fail；源缺失旧树存在→精确目录清理且拒绝 symlink；清理后断言；fresh no-op/幂等）；`%post`/`post_install`/`post_upgrade` 仅保留防呆断言，不再尝试旧 `dkms remove`；`%preun`/`%postun` 与 `pre_remove`/`post_remove` 保持 0.2.0/purge 语义；RPM/Arch 仅语法/静态检查（`rpmbuild`/`makepkg` 缺失）。
- **postinst/配置迁移**：工具检查（含 `chown/chmod/cmp/mv/rm/getent`）→ kver/headers/Makefile/DKMS 源 0.2.0 检查 → **旧 DKMS 0.1.0 防呆断言**（若 `dkms status -m panasonic-ec -v 0.1.0` 仍含 `panasonic-ec/0.1.0` 则 fail 明确提示 preinst 未清理/人工处理；postinst 不再调用旧 `dkms remove`；不 rmmod/不停服务）→ 0.2.0 幂等 `dkms add/build/install` + `: installed` 校验 + `modinfo -k <kver> -F filename/name/vermagic` 严格校验 + 无 0.1.0 注册 → `systemd-sysusers`/`systemd-tmpfiles`/`getent group sv-ctl`/`chown sv:sv-ctl /var/lib/sv`/`chmod 2775 /var/lib/sv` → **配置迁移**（仅当 `/etc/sv.conf` 存在且 `/etc/sv/config.toml` 缺失或 `cmp -s` 与 `/usr/share/doc/sv/config.toml.default` 相同；执行 `/usr/bin/sv config migrate --from /etc/sv.conf --to /etc/sv/config.toml.migrate.$$`；成功 `chown root:root`/`chmod 0644`/`mv -f` 覆盖默认 conffile，打印备份 `/etc/sv.conf.bak` 提示；失败/输出缺失/chown/chmod/mv 失败均**非致命明确 stderr 告警**、清理临时文件、保留旧 `/etc/sv.conf` 与现有配置且 postinst 仍成功；新配置已改则跳过并提示人工迁移；不删除 `/etc/sv.conf`、不改其他 `/etc/sv` 文件）→ 严格 `depmod -a`/`systemctl daemon-reload`/`udevadm control --reload-rules` → 打印 `usermod -aG sv-ctl <user>` 提示。无 `|| true`/`|| :`、无 service start/stop、无模块加载/EC。
- **prerm/postrm remove vs purge**：`prerm` 仅 `remove|deconfigure` 幂等 `dkms remove -m panasonic-ec -v 0.2.0 --all` 已注册时执行（失败 fail clear；`upgrade` 保留）；`postrm` `remove|purge` 幂等兜底 0.2.0 remove、`depmod`/`daemon-reload`/`udevadm control --reload-rules`、清 `/run/sv`、清 `/run/sv-sentinel/manual-fan` 并空目录 `rmdir /run/sv-sentinel`（失败仅 note）、`/etc/sv` 仅空目录 `rmdir`。**remove 保留 `/var/lib/sv`** 意图/用户数据/配置/备份；**purge 仅删除已知意图文件 `/var/lib/sv/{tier,mode,turbo}`**（存在则 `rm -f`，失败 fail），其他用户数据保留、非空目录保留并 note；purge 按序 `userdel sv` → `groupdel sv` → `groupdel sv-ctl`（存在时执行，失败 fail）。
- **P3 观察项小修（userspace，离线测试）**：`Backend::write_atomic`（默认回退 `write` 供 mock 记录写入；`FsBackend` 覆盖实现为同目录 `create_new`/O_EXCL 临时文件 + 唯一后缀 `.{name}.tmp.{pid}.{nanos}.{counter}` + `AlreadyExists` 有限重试（16 次）+ `sync_all` + `rename` + 权限 0664，失败仅清理自建 temp 且不破坏原目标/不触碰旧可预测临时名；不用于 sysfs/proc）用于 `write_intent_cmd`/`restore`/`fan_speed` 及 daemon AC 边沿意图；doctor 对 `panasonic_pl1_w`/`panasonic_pl2_w`/`power1_cap`/`panasonic_vendor_perf` 属性缺失可接受、存在但读失败/非法/越界为不健康（`MockState.fail_reads` 注入测试）；命令级 flag 严格校验：`--all` 仅 doctor、`--follow/--watch/--interval` 仅 overview、`--reset/--clear` 仅 pl、`--ec` 仅 probe、`--from/--to` 仅 `config migrate`，其余（如 `status --reset`、`doctor --follow`、`pl --ec`、`config --from`）exit2（human stderr 或 `--json` error envelope `invalid_argument`）；全局 `--dry-run`/`--json`/`--kv`/`-h/--help`/`-V/--version` 保持。测试 **183 passed**（P3 179 + `p3_fixes` 3 + `p3_doctor` 1；P4 tests：`fs_backend_atomic_write_intent_and_marker`、`fs_backend_atomic_write_unique_temp_and_retry`、`command_scoped_flags_rejected_when_misplaced`、`doctor_pl_and_vendor_read_errors_are_unhealthy`）。离线升级顺序/脚本模拟见 `ec/evidence/p4/p4-upgrade-sim.txt`（dpkg 临时 root 确认 new-preinst 时旧源存在/new-postinst 时不存在；chroot+mock dkms 覆盖 preinst 正常/fresh/remove 失败/broken 精确清理/symlink 拒绝/dkms 缺失+旧树 fail 等，宿主路径前后只读一致）。
- **升级 `sv 0.1.0-2` → `sv 0.2.0-1`（P4 离线阶段文档步骤；真机升级/切换已由 P5-1 按授权执行并只读验证，见 §9.6）**：
  1. 保留旧 `ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` 与旧证据；确认当前运行健康（只读）。
  2. `/usr/bin/dpkg --install ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`（真机为 P5/另行授权；最终 P4-fix deb sha256 `9982aa0a0393d301d70e7becd1067551bfc35b386b15c369cfbaba467ba2d1ab`，保留旧失败轮 `.pre-fix` `fd7c1909...` 与阶段 A `.fix-a` `67dcdc48...`；**preinst** 在 dpkg 删旧源前清理旧 `panasonic-ec/0.1.0`（旧源存在→`dkms remove ... --all`，broken→精确旧树清理），随后新 **postinst** 仅断言旧注册不存在并注册/构建/安装 `panasonic-ec/0.2.0` 当前内核、sysusers/tmpfiles/chown/chmod、仅默认配置才迁移 `/etc/sv.conf` 并备份 `/etc/sv.conf.bak`、严格 depmod/daemon-reload/udev reload；不 rmmod/不重启服务）。
  3. 验证：`dkms status` 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`、无 `panasonic-ec/0.1.0`；`modinfo -k 7.0.0-56-generic -F filename`/`vermagic`/`name` 正确且唯一路径（`updates/dkms/`），无静态 `extra/panasonic-ec.ko`；`/var/lib/sv` 与 `/etc/sv/config.toml` 保留、迁移仅在默认配置时发生且旧 `/etc/sv.conf` 未删；`sv.service` 仍运行旧进程（不 rmmod/不重启；P5 授权部署/重启）；若升级前旧注册已 broken（旧源缺失），preinst 仅精确清理 `/var/lib/dkms/panasonic-ec/0.1.0` 后继续，人工恢复同一路径清理且不碰 0.2.0/模块文件。
- **回退 `sv 0.2.0-1` → `sv 0.1.0-2`（文档/离线步骤；P5-1 正常路径未触发回退、真机回退仍未演练）**：
  1. 先停服务交还固件（真机 P5 执行，如 `systemctl stop sv`）。
  2. `dkms remove -m panasonic-ec -v 0.2.0 --all`（失败不继续；旧包不会自动清 0.2.0，故必须先手动移除；清 0.2.0 注册/模块文件）。
  3. `/usr/bin/dpkg --install /root/sv-next/ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb`（旧包旧 postinst 注册/构建 `panasonic-ec/0.1.0`）。
  4. 验证 `dkms status` 仅 `panasonic-ec/0.1.0, 7.0.0-56-generic, x86_64: installed`、旧模块唯一/路径 `/updates/dkms/panasonic-ec.ko.zst`/旧 hash `64cbf0d6...c17c`、无 0.2.0 残留；保留 `/var/lib/sv` 意图/配置/备份；旧 deb/旧证据未改。
- **未验证/风险**：P4 阶段真机安装/升级/回退/purge 未执行（其中真机升级/切换已由 P5-1 执行并只读验证，见 §9.6；真机回退/purge 仍未执行/未演练）、真实配置迁移（备份冲突/无效旧配置/已改新配置）、新 udev EPP 权限时序与冷启动（P5-1 已实测 CPU trigger 后 EPP 0664 root:sv；cold boot 时序未验证）、systemd/udev 真实 reload、`systemd-analyze security` 对 0.2.0 单元、RPM/Arch 实际构建安装、P5-2+ 真机专项；M0–M6/P1–P3 全部历史 waivers 保留（M6-3/M6-4、M3 G、M2 carry-over、旧栈不恢复、RPM/Arch 静态、security 暴露项、PPD/电源状态、MOK/Secure Boot、`tests/m3/check_static.py` 弱检查等）。P3 观察项小修仅离线测试；P4 未改 `kernel/**`/`docs/abi.md`/`design.md`/`.gitignore`/旧仓库/旧证据/旧 deb/系统。

### 9.6 P5-0/P5-1 离线终检与真机升级/只读验证 + P5-2 受控写 EC 专项（2026-12-23；L2 真机；P5-1 升级/切换成功且已获独立 verifier PASS `29df6b05...`；P5-2 已完成受控写子集；独立 L2 verifier 已复核 P5-2：FAIL（仅文档/证据汇总事实准确性，低-中纯文档；真机执行/安全停止线处置/回退未触发/矩阵与原始日志完整性/当前活机/commit/范围/旧资产/授权均 PASS；无需重跑任何真机操作）；本轮文档/证据修正后待快速 verifier 复核）

> 按 `tasks/TASKS.md` 顶部 P5/P5-2 契约与 `docs/authorization.md §5`（用户 2026-12-23 明确指令 + §1–4 长期授权）执行；P5-0 零系统写入；P5-1 严格单一 EC 写者顺序（停服务→卸载旧模块→安装新包→验证→加载新模块→只读加载检查→启动新服务→只读健康/权限检查）。**回退未触发**（`p5-rollback.txt`/`p5-2-rollback.txt` 均未创建；回退步骤保留未演练）；**P5-1 时点 P5-2+ 受控写/故障/RTC/reboot/soak/负载/off-on-autostart/menu/follow/回退演练未执行（后续 P5-2 完成受控写子集，见下；P5-3/P5-4 等仍未执行）**；P5-1 已获独立 L2 verifier PASS（`29df6b05ee9f6aa85313955f0368c62422ea948f`，父 `8fd345c76dfe5b5288f4249ba193364100ea9225`，无阻塞；历史记录保留）；**独立 L2 verifier 已复核 P5-2：FAIL（仅文档/证据汇总事实准确性，低-中纯文档；真机执行/安全停止线处置/回退未触发/矩阵与原始日志完整性/当前活机/commit/范围/旧资产/授权均 PASS；无需重跑任何真机操作）；本轮文档/证据修正后待快速 verifier 复核；不宣称 P5-2 verifier、P5 全量通过或旧 waivers 关闭**。

- **P5-0**：只读基线与预检匹配（HEAD `8fd345c`、旧 `sv 0.1.0-2`/`panasonic-ec/0.1.0`、模块 srcversion `CE3CBEE2672F7F6EED8176C`、PID 848 `sv:sv` 无 CAP、managed/errors clean/doctor healthy、config 默认 sha `c2b9c0b1...`、无 `sv-ctl`/`/var/lib/sv`/`/run/sv-sentinel`、无 `acpi_call`、旧仓库 clean、旧 deb/旧证据未变）；离线门禁 `cargo fmt --check`/`cargo test --offline --locked`（183 passed）/`cargo clippy --offline --locked --all-targets -- -D warnings`/`cargo build --offline --locked --release`、`scripts/m3-offline-check.sh`→`M3 OFFLINE CHECK: OK`、`scripts/m4-offline-check.sh`→`M4 OFFLINE CHECK: OK`、`git diff --check` 通过；证据 `ec/evidence/p5/{p5-baseline,p5-offline-gate,p5-precheck,p5-rollback-plan}.txt`。
- **P5-1 实际执行结果（成功，无回退）**：
  - 停服务：`systemctl stop sv` exit0；inactive/dead、MainPID 0、无 `/usr/bin/sv` 进程；state `phase=stopped`/`ownership=firmware`/`heartbeat_ok=false`，hwmon `ownership=firmware`/`pwm1_enable=3`/`curve=cool`/`heartbeat=0`/errors clean。
  - 卸载旧模块：`rmmod panasonic_ec` exit0；`/sys/module/panasonic_ec`、`/sys/devices/panasonic_ec`、hwmon、`/proc/modules` 无残留；未触碰 `acpi_call`。
  - 安装新包：`/usr/bin/dpkg --install /root/sv-next/ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb` exit0；`preinst` 清旧 `panasonic-ec/0.1.0`（`dkms remove ... --all`，旧源存在），`postinst` 注册/构建/签名/安装 `panasonic-ec/0.2.0`（56 内核）、创建 `sv-ctl`（GID 973）、无 `/etc/sv.conf` 故未迁移、无 conffile 提示。
  - 安装后验证：`sv 0.2.0-1 install ok installed`（`/usr/bin/sv --version` 实际输出 `sv 0.1.0`，已知 CLI 常量、记录不判失败）；`dkms status` 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`、无 0.1.0 源/树；`/usr/src/panasonic-ec-0.2.0` 与仓库一致；模块唯一路径 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst`（zst sha256 `a738f1a0...`、解压 `8e23f064...`、无 `extra/`）、name=`panasonic_ec`、vermagic=`7.0.0-56-generic SMP preempt mod_unload modversions`；`sv-ctl`=`sv-ctl:x:973:`、`sv` 主组仍 `sv`(974)；`/var/lib/sv`/`/run/sv-sentinel` 2775 `sv:sv-ctl` 且无 `manual-fan`、`/run/sv` 0755 `sv:sv`；`/etc/sv/config.toml` 仍 0644 root:root sha `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90`、`/etc/sv.conf` 不存在、无迁移临时/备份；unit/sysusers/tmpfiles/udev rules `cmp` 一致；`udevadm control --status` 本机不支持（udevadm 259 exit1，记录）；`udevadm trigger --subsystem-match=cpu --action=change`+settle 后 cpu0..7 EPP 与 `no_turbo` 均 0664 `root:sv`；不读/写 `platform_profile`。
  - 加载新模块（只读检查）：`modprobe panasonic_ec`+settle exit0；srcversion `7B7E06B9BE1E882C9734FB3`、`heartbeat_timeout=15`、hwmon=`hwmon6`；默认 `ownership=firmware`/`pwm1_enable=3`/`curve=cool`/`heartbeat=0`/`pwm1=0`/`power1_cap=0`/`pl1=0`/`pl2=0`/`vendor_perf=off`/min-max `3000000/20000000`/errors clean；无 `acpi_call`；无手工写。
  - 启动服务（P5-1 时点；当前 live 见下 P5-2 子节）：`systemctl start sv` exit0；active+enabled、MainPID `196762`（`sv:sv` UID/GID 974、CapPrm/CapEff=0、cgroup `/system.slice/sv.service`）、NRestarts=0；旧 PID 848 已退出；`/run/sv/state.json`（0644 `sv:sv`）schema_version=1/phase=managed/ownership=managed/heartbeat_ok=true/tier=auto/effective_tier=balanced/pl_w=17/pl1_w=17/pl2_w=17/curve=quiet/no_turbo=0/on_battery=false/errors 0/0/0/0/die_source=ok/last_reason=none；hwmon 实际 `ownership=managed`/`pwm1_enable=2`/`curve=quiet`/`heartbeat=1`/`pl1=17`/`pl2=17`/`power1_cap=17000000`/`vendor_perf=off`/`no_turbo=0`/errors clean；温度 25–32 °C 量级；两次采样 errors clean；RSS ~3.6 MB/轻载 CPU。`sv status --json`、`doctor --json`（healthy=true，**18 checks** 全 true）、`doctor` 文本、`overview --json`、`sensors --json`、`policy --json`、`probe --json`、`config --json` 均 exit0；`config` 与默认 `/etc/sv/config.toml` 一致（sha 未变、`/etc/sv` 无新文件）；`/var/lib/sv` 无新增意图文件；journal 仅 "Started sv.service"、关键字 0 命中；新段 dmesg 无 WARN/Oops/ACPI error/trip（MOK/taint 已知基线）。
  - 权限只读实测（不写）：hwmon 写属性/`no_turbo`/cpu0..7 EPP 均 0664 `root:sv` 且 `sv` 可写；读属性 0444 `root:sv` 且 `sv` 可读不可写；`/var/lib/sv`、`/run/sv`、`/run/sv-sentinel` 对 `sv` 可读写执行；无 `manual-fan`；`sv` 主组 974。
- **未变资产/证据**：`ec/evidence/p5/{p5-upgrade-install,p5-readonly-verify,p5-permissions,p5-live-state,p5-sha256sum,p5-git-check}.txt`（`sha256sum -c --quiet` exit0）；旧证据计数未变（m0=8/m1=39/m2=115/m3=22/m4=68/m5=1/m6=49/p1=11/p2=13/p3=16/p4=21）、旧仓库 clean（`4b517f6f...`）、旧 deb m4/m6 与 p4 deb 哈希未变、p4 证据未改；`packaging/README.md` 为 P4 包内快照不改，当前 live 见本节。
- **未执行/未验证（P5-1 执行时点）**：P5-2 受控写 EC（PL 10/5/20/双值、curve、手动 `_FSL`、vendor on/off、失败注入/心跳超时；后续 P5-2 完成子集见下）、P5-3 suspend/resume/RTC 自唤醒/reboot/cold boot、P5-4 soak/rollback/reinstall 演练、真机 `off/on/autostart`/menu/follow、负载、回退演练；P5-0/P5-1 独立 L2 verifier 复核（P5-1 后续已 PASS `29df6b05...`，见上）；既有 M0–M6/P1–P4 waivers 全部保留、不宣称通过。

#### P5-2 受控写 EC 专项（2026-12-23；P5-1 verifier PASS `29df6b05...` 后执行；P5-2-C-1 文档同步；独立 L2 verifier 已复核 P5-2：FAIL（仅文档/证据汇总事实准确性，低-中纯文档；真机执行/安全停止线处置/回退未触发/矩阵与原始日志完整性/当前活机/commit/范围/旧资产/授权均 PASS；无需重跑任何真机操作）；本轮文档/证据修正后待快速 verifier 复核）

> 授权/基线：`docs/authorization.md §1–4` 长期授权 + 用户 2026-12-23 P5-2 指令 + `docs/authorization.md §5` P5-2 授权/红线/停止线/回退；基线 HEAD `29df6b05ee9f6aa85313955f0368c62422ea948f`（父 `8fd345c76dfe5b5288f4249ba193364100ea9225`，origin/master 同）；当前真机 `sv 0.2.0-1`/DKMS `panasonic-ec/0.2.0`/模块 srcversion `7B7E06B9BE1E882C9734FB3`/`heartbeat_timeout=15` 未改；证据 `ec/evidence/p5/p5-2-*`（不改 P5-1 证据/旧证据/旧仓库/旧 deb）。

- **P5-2-A（零系统写入）**：`docs/authorization.md §5` 追加 P5-2 授权记录；只读预检 `p5-2-precheck.txt`（基线/版本/模块/PID 196762/state/doctor 18/config sha `c2b9c0b1...`/EPP+no_turbo 权限/旧资产/温度/errors/dmesg/无 `acpi_call`/无并发写者）；回退计划 `p5-2-rollback-plan.txt`（授权、测试矩阵、停止线、回退步骤、保留资产、预期最终状态）；`p5-2-auth-note.txt`。
- **P5-2-B（step 0–4 通过 + 非计划 watchdog 停止线事件，原始记录保留不改写）**：`systemctl stop sv`→FIRMWARE 未 MANAGED 普通控制写拒绝零写→MANAGED takeover→curve quiet/cool 成功/非法 `bad` 拒绝零写→手动 `_FSL`（`pwm1_enable=1`/`pwm1` 1/50/100→`PEN1=0x1/0x32/0x64`、`pwm1=0` 释放 mode2/pen1=0x0、再手动 50+PL 写（同值 `panasonic_pl1_w=17`/`panasonic_pl2_w=17`，pair 未变 17/17、cap 17000000）读回 `pen1` 仍 `0x32`/`pwm1=50`/`pwm1_enable=1`→`pwm1=0` 释放）。step 4 后因两次独立 shell 调用间隔 >15 s 发生**一次非计划 watchdog 超时**（最后 HB 19:19:52→约 19:20:07 自动 firmware→19:20:10 下次 HB EPERM；`watchdog_timeouts` 0→1、`last_reason=watchdog`、firmware/mode3/cool/hb0/pwm1=0/vendor off/pen1=0x0/pen2=0x0、acpi/invalid/thermal=0/die_source=ok、温度低）；按硬停止线立即停止矩阵（steps 5–8 当时未执行），firmware 下 `rmmod`+`modprobe` 清计数后 `systemctl start sv` 恢复（当时 PID 205150 健康）；回退未触发（无 `p5-2-rollback.txt`）；**属操作间隔问题、非代码/硬件异常；诚实保留为停止线处置记录**（`p5-2-controlled-writes.txt`）。
- **P5-2-B2（修正轮：单脚本一次连续执行，42 次 heartbeat 写全 exit0（41 条 HB 日志 + 1 条显式 WRITE heartbeat=1）；40 条 HB gap 记录最大 1284 ms（无 >15 s 间隔）；B2 共 44 条 WRITE = 19 exit0 + 25 预期拒绝（18 PL 非法 + 2 bogus/ON + 2 vendor-on EPERM + 3 FIRMWARE EPERM）；补齐 steps 5–7 + 计划 step 8）**：`/tmp/p5-2-run-b2` 已清理；完整原始日志 `p5-2-continued-writes.txt`。实测：PL pair `10/17→10/10→17/10→17/17→17/20→power1_cap=12000000→12/12`（各阶段 cap 10000000/17000000/12000000，min/max 3000000/20000000）；18 次安全非法写（`2`/`21`/`abc`/`3.5`/`12x`/`12\n\n` 对 pl1/pl2/power1_cap）全 exit1 EINVAL 零写、pair 12/12/cap12000000/errors 不变（**真机从未发送 PL 0/0xFF/255**）；vendor on/off 交互符合 ABI（起始 12/12；on 时 pwm1_enable=1/pwm1=50 EPERM 零写；pwm1=0/pwm1_enable=2/curve quiet 允许且 vendor 保持 on；有效 pl1=17 自动离开 0xFF→vendor off pair 17/12→pl2=20→17/20；再次 on→off 保留 pair 17/20、off 幂等零写；bogus/ON EINVAL 零写）；显式 `ownership=firmware` handback 成功（firmware/mode3/cool/hb0/pwm1=0/vendor off/pair 17/20/cap17000000/pen1,2=0x0/errors clean），FIRMWARE 下 vendor/pl/curve 写 EPERM 零写；计划 step 8（最后 HB 19:33:27→19:33:43 检测超时约 16 s，`heartbeat_timeout=15` 未改）→firmware/mode3/cool/hb0/pwm1=0/vendor off/pair 17/20、`watchdog_timeouts` 0→1 精确、`last_reason=watchdog`、acpi/invalid/thermal=0/die_source=ok，未重复写 ownership。`CEFM`/`EPLE`/`PEN1`/`PEN2` 仅只读属性/AML 状态观测（takeover/handback/watchdog 后 cefm=0x0/eple=0x1/pen1=0x0/pen2=0x0；vendor on cefm=0x0/eple=0x0；PL auto-off/off cefm=0x0/eple=0x1），**绝不写成 `0x79` 读回**；B2 段最高 skin temp2/3 24.75/24.25 °C；整个 P5-2（含 B 基线）最高 skin temp2/3 25.25/24.75 °C；B2 与全程 VR temp4 max 30.65 °C、die coretemp max 41 °C（均远低 42/51/88 °C 停止线）；无加热/负载/thermal trip；无 ACPI/EC/dmesg/journal 异常。
- **恢复/最终 live（当前）**：firmware 下 `rmmod`+`modprobe` 清计数后 `systemctl start sv` → **MainPID 212268**（`sv:sv` UID/GID 974、CAP=0/NoNewPrivs=1）、active/enabled/running/Result=success/NRestarts=0；state managed/balanced/pl_w=17/pl1=17/pl2=17/quiet/vendor off/no_turbo=0/on_battery=false/errors clean；hwmon `ownership=managed`/`pwm1_enable=2`/curve quiet/hb1/pwm1=0/power1_cap=17000000/pl1=17/pl2=17/vendor off/pen1=0x0/pen2=0x0/cefm=0x0/eple=0x1；doctor 18/18 healthy exit0；`status`/`overview`/`sensors`/`policy`/`probe`/`config` 只读 exit0；config sha `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90` 未变、`/etc/sv.conf` 不存在、`/var/lib/sv`/`/run/sv-sentinel` 空无 `manual-fan`、EPP/no_turbo `0664 root:sv`、无 `acpi_call`、journal/dmesg clean；`sv --version` 仍 `0.1.0` 已知常量；旧证据计数（m0=8/m1=39/m2=115/m3=22/m4=68/m5=1/m6=49/p1=11/p2=13/p3=16/p4=21）未变、旧仓库 `4b517f6f...` clean、旧 deb m4/m6/p4 哈希未变；回退未触发（无 `p5-2-rollback.txt`）；B 原始日志中一次 sha 检查因 cwd 错误的失败仅为原始日志历史，从 repo root 重跑 `p5-2-sha256sum`/`p5-sha256sum` 均 exit0。
- **未验证/未执行（明确保留）**：P5-3 suspend/resume/RTC/reboot/cold boot、P5-4 soak/rollback/reinstall 演练、真机 `off/on/autostart`/menu/follow、负载/加热、真实超温/临界/ACPI 失败注入、真机 PL 0/0xFF/255 拒绝（仅离线）、`0x79` 读回、`pl_active` 直接读回（无 sysfs 属性）、真实配置迁移、回退演练、`systemd-analyze security` 对 0.2.0 单元、RPM/Arch 实际构建；**独立 L2 verifier 已复核 P5-2：FAIL（仅文档/证据汇总事实准确性，低-中纯文档；真机执行/安全停止线处置/回退未触发/矩阵与原始日志完整性/当前活机/commit/范围/旧资产/授权均 PASS；无需重跑任何真机操作）；本轮文档/证据修正后待快速 verifier 复核；不宣称 P5-2 verifier、P5 全量通过或旧 waivers 关闭**；M0–M6/P1–P4 原有 waivers 全部保留。

## 10. 来源索引

| 来源 | 关键位置 | 映射章节 |
|---|---|---|
| `/root/sv1/sv/docs/sv-spec.md` | §1 访问协议/邮箱/命令字节/派生方法/读回限制；§2 温度与 RAM 推断；§3 固件表/自定义 PL/EPLT/安全边界；§4 风扇/无 RPM；§5 AML 状态/WAK 重应用/S4；§6 一致性矩阵；§7 待办；§9 三态清单/不可观测/S4 不适用；§10 M4 接口与语义约束；修订记录 F1–F8/R1–R3/V1–V8/W1–W5/X1 | §1–§6、§9 |
| `/root/sv1/sv/docs/FINDINGS.md` | §0 摘要；§1 EC 接口与邮箱/方法表/读命令空间警告；§2 温度映射/RAM 2/7 caveat；§3 `_FST`/PL；§4 风扇/`0xEE`；§6 命令集；修订记录 F1/R1 | §1–§4、§6、§9 |
| `/root/sv1/sv/docs/GATES.md` | §1 温度/皮肤/VR 阶梯；§2 功率/时间阶梯（门控/staging/PL/哨兵/曲线）；§3 皮肤信任投票；§6 RAPL/watchdog；§8 platform_profile/PPD | §3–§8、§9 |
| `/root/sv1/sv/docs/OWNERSHIP.md` | §0 决定；§1 三层与 `_FSL`/`REFM`/`REPL`；§2.1–§2.2 `_FSL` 语义/掩蔽/外部释放 | §3、§5、§6 |
| `/root/sv1/sv/crates/sv-hw/src/platform.rs` | :23–45,50–105 DMI 读取/路径/记录；:108–135 常量/路径/表；:138–162 模式映射；:186–343 命名动作序列；:345–363 DMI 测试 | §1、§3、§4、§5、§6 |
| `/root/sv1/sv/crates/sv-core/src/platform.rs` | :12–19 `SUPPORTED_PREFIX`/`platform_support`；:111–135 allowlist 测试 `the_allowlist_is_the_cfsv1_family_only`、`unknown_and_mismatch_are_fail_closed_but_forced_may_drive` | §1、§9、tests/behavior |
| `/root/sv1/sv/crates/sv-core/src/model.rs` | :17 `PL_FLOOR_W`；:79–111 `PowerLimits` 边界/clamped；:147–181 `Curve::byte`；:220–235 tier envelope；tests `power_limits_*`/`curve_bytes_match_the_ec`/`spp_display_matches_serde` | §4、§8 |
| `crates/sv-core/src/governor.rs` | :62–115 参数默认；:419–460 skin/VR/die/PL 线；:463–553 包络步进/周期/滞回/vendor 软线；:572 连续天花板；:753–832 battery/effective_tier/skin 硬线；tests 见 §8 表 | §4、§8 |
| `crates/sv-core/src/policy_state.rs` | :11–29 自动档阈值；:197–260 hold/battery/manual/all_busy；tests `one_to_seven_busy_cores...`、`eight_to_seven_cores...`、`battery_system_sensor_loss...`、`an_unknown_power_source...` | §8 |
| `crates/sv-core/src/pl.rs` | :47–61 staging 常量；tests `the_staging_gate_waits_for_the_fan`、`the_vendor_fallback_is_a_real_eco_cut_confirmed_by_power` | §8、§9 |
| `crates/sv-core/src/fan.rs` | :55–57 boot grace；:111–260 gate 谓词；tests `the_gate_needs_a_dwell...`、`the_boot_grace_shortens...`、`an_unknown_power_reading_never_releases_the_fan` | §8 |
| `crates/sv-core/src/policy.rs` | :419–427 policy 常量；:570/706/710；tests `fan_gate_reads...`、`control_reads...`、`auto_tier_needs...`、`tier_reads...`、`turbo_reads...`、`the_manual_marker_has_six_cases`、`the_os_lever_never_runs_performance_on_battery`、`the_turbo_policy...`、`an_invalid_mode_file...` | §8 |
| `crates/sv-core/src/turbo_guard.rs` | :11–33 常量；tests `a_safe_machine_is_allowed_immediately`、`every_hard_line_denies...`、`thermal_recovery_needs_thirty_seconds...`、`a_manual_tier_on_battery_keeps_the_thermal_guard` | §8 |
| `crates/sv-core/src/vendor.rs` | tests `the_vendor_decision_table_is_the_order`、`the_ec_is_the_truth...`、`a_reset_follows_the_ec...` | §8、decisions |
| `crates/sv-core/src/skin_trust.rs` | :55–203 常量/表；tests `a_healthy_skin...`、`a_missing_skin_reading...`、`an_out_of_range_skin...` | §8、decisions |
| `crates/sv-core/src/engine.rs` | tests `the_hand_back_sends_one_sequence`、`the_vendor_episode_writes_in_the_documented_order`、`a_manual_fan_never_stages...`、`battery_unknown_never_enters_vendor_perf...`、`the_180_bootstrap_still_fires_on_a_normal_boot` | §8、tests/behavior |
| `crates/sv-core/src/{skin_trust,vendor,...}` 其余模块 | config/ini/observe/publish_state/sensor_runtime 测试见 `tests/behavior/coverage.md` | tests/behavior |
| `crates/sv-sim/traces/*.json` | 13 个 trace：auto-battery、auto-load、auto-manual、auto-telemetry-none、battery-clamp、claim-mismatch、corrupt-policy、external-release、firmware-eple、load-step、sensor-loss、system-handback、vendor-refusal | `tests/behavior/decisions.md`、`tests/behavior/corpus.json` |
| `systemd/sv.conf.example` | :18–46 心跳/间隔/bootstrap；:62–67 skin gate；:81/88 功能开关；:92–145 fan target/idle/PI/bleed；:171–187 vendor；:202 dry_run | §8 |
| `sentinel/sv-sentinel.sh` | :45–55,96–106 ceiling/streak/grace/stale/cooldown | §8、§9 |
| `/root/sv-next/design.md` | §1 目标/非目标（禁裸端口、S4、PPD/EPP）；§2 必须继承硬件要点/顺序/PL/读回；§3.1 内核安全/接口/watchdog；§3.2 用户态策略；§4 安全模型表；§6 M0–M5 门禁；§7 已定决策；§8 未决项 | §1、§4–§7、§9 |
