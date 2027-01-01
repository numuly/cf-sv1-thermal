# CF-SV1 Thermal 设计文档（2.x 主线）

> 状态：已定稿（2026-12-22），作为本仓库的唯一设计基线。
> 2.1.3 及更早版本的历史源码与发行资料已归档在 `CF-SV1 Thermal old/`（只读归档，仅供追溯，不参与当前 2.x 主线构建和发行）；外部原始仓库 `/root/sv1/sv` 亦为只读参考，不修改。
> 硬件写入类里程碑（M2 起）必须先满足本文件的阶段门禁。
>
> **2026-12-23 决策覆盖（superseded 指注）**：用户 2026-12-23 最新决策已由 `docs/decisions/2026-12-23-sv-next-refactor.md` 记录，实施方案见重写后的 `docs/refactor-plan.md`，冻结契约见 `tasks/TASKS.md` 顶部 P0 契约。要点：实施主体为 `/root/sv-next`（旧仓库只读来源）；保留除 `sv-tray` 外全部旧功能（含连续 PI、skin-trust、vendor 0xFF/staging、EPP）；行数上限仅计划目标/监控指标，非安全/验收硬门禁；新增模块 ABI（PL 双值、受控 `panasonic_vendor_perf`）为 planned/未实现；`docs/abi.md` 已验证事实不变。

## 0. 一句话定论

把 CF-SV1 的风扇/功耗控制重做为：**一个自研内核模块独占 EC 硬件，一个无特权的 Rust 守护进程做策略，其余全部删除。**

不再使用 `acpi_call`、没有特权用户态执行器、没有自定义 socket 协议、没有 root shell 哨兵、没有运行时 Python/Bash。

## 1. 目标与非目标

### 目标

1. 在 `CFSV1*` 上达到并保持旧实现已验证的能力：风扇曲线档（cool/quiet）、1–100% 转速覆盖、自定义封装功耗上限（实测 3–20 W）、把硬件交还固件的模式、自动档、turbo 开关。
2. 安全边界下沉：内核驱动做白名单、钳位、串行化、超时、看门狗、临界温度保护；任何异常默认回到固件接管。
3. 运行栈只有内核模块 + Rust 二进制 + systemd。发行包不依赖 `python3`、`bash`、`acpi_call`。
4. 用户态进程无特权，不需要 root 执行器。
5. 终态把驱动提交上游 `drivers/platform/x86`（扩展现有 `panasonic-laptop` 或新平台驱动）；树外 DKMS 只是过渡。
6. 规模受控：内核 C ≤ 1500 行；用户态 Rust 生产代码 ≤ 2500 行、含测试 ≤ 6000 行。（2026-12-23 决策覆盖：行数上限仅计划目标/监控指标，非安全/验收硬门禁，不得为压行删功能或降低安全阈值/保护；见 `docs/decisions/2026-12-23-sv-next-refactor.md`。）

### 非目标

- 不支持 CF-SV1 以外的机型；不做配置式新增机型。
- 不写 GUI、不把托盘算进 MVP；托盘若做，是独立小二进制。
- 不用 Rust 写内核驱动（对齐 ACPI/EC/hwmon 上游惯例，C 的接受度和可维护性更好）。
- 不通过直接写 EC 端口（0x62/0x66）绕过 AML：`SEFM`/`SEPL` 等方法的固件重派生副作用会丢，还会和内核 ACPI EC 驱动冲突。
- 不替代 PPD/thermald：PPD 的 `platform_profile` 只作为输入信号，不竞争写；EPP 留给内核/PPD，本项目管理器不重复实现。（2026-12-23 决策覆盖：EPP 恢复为保留功能，由 daemon 经 udev 权限直接写；仍不写 `platform_profile`、不替代 PPD、不竞争 PPD 所有权；见 `docs/decisions/2026-12-23-sv-next-refactor.md`。）
- 不实现休眠（S4）支持；本机旧记录显示不可用。

## 2. 现状与可复用资产

旧项目 `/root/sv1/sv`（v2.1.3，MIT）是唯一事实来源，但只取其逆向结果与行为证据：

| 资产 | 位置（旧仓库） | 用法 |
|---|---|---|
| 硬件契约 | `docs/sv-spec.md`、`crates/sv-hw/src/platform.rs` | M0 抽取为新的 `docs/contract.md` 与测试向量 |
| 行为基线与仿真场景 | `crates/sv-sim/traces/`、`crates/sv-core` 测试 | 移植为行为验收语料，不照搬代码结构 |
| 运维/标定知识 | `docs/GATES.md`、`docs/OWNERSHIP.md`、部署脚本 | 仅作风险清单参考 |
| 反例（不复用） | 7 crate / 6.3 万行结构、JSON-over-socket 协议、root 执行器、`sentinel/` 等脚本 | 新项目不重现 |

必须继承的硬件要点（完整内容见 `sv-spec.md`，M0 逐条核对并标注「实测/上游已验/推断」）：

- EC 设备是 ACPI 命名空间里的 `\_SB.PC00.LPCB.EC0`；访问经厂商 AML 方法 `EC88`/`EC44`/`EC50`/`EC89` 与 `TFN1._FSL`、`SEFM`、`SEPL` 等，不是通用 EC 寄存器协议。
- 邮箱命令字节 `0xB5`；关键可写对象：曲线 `0x79`（`0x00` cool / `0x05` quiet）、覆盖值 `0x77`（经 `TFN1._FSL(n)`，1–100%）、功耗寄存器 `0xCA`/`0xCB`。
- 温度经 `EC50(reg)` 读取，deci-Kelvin，输出范围钳在 [10°C, 150°C]；无效/越界样本必须丢弃。
- 顺序约束（实测，驱动必须内建为命名操作，不能暴露裸寄存器写）：
  1. `0x79` 在 `_FSL != 0` 时被 EC 忽略 → 改曲线前先释放 `_FSL`；
  2. `SEFM` 的 REFM 会从 `CEFM` 重派生 `0x79` → 换档后必须重写期望曲线；
  3. `SEPL` 的 REPL 会重派生 `0xCA/0xCB` → 自定义 PL 在 `SEPL` 后要重发；
  4. 唤醒 `WAK` 会重跑 `REPL/REFM/REFD`，覆盖自定义 PL/曲线；转速覆盖经 `_FSL` 自动保留。
- 控制寄存器 `0x79/0x77/0xCA/0xCB` 没有可信的读回；验证只能看外部效果（温度、RAPL 实测功率、AML 状态变量 `CEFM/EPLE/PEN1/PEN2`）。
- 本机无风扇 RPM 读回，不能伪造 tach。
- 自定义 PL：单位 1 W，建议范围 [3, 20]；PL1=PL2=设定值；`0x00` 语义未知，必须拒绝写入；`0xFF` 表示无限，不作为自定义值暴露。（2026-12-23 决策覆盖：旧 `power1_cap` 兼容保持对称；新 `panasonic_pl1_w`/`panasonic_pl2_w` 双值为 planned/P1 受控 ABI，见 `docs/decisions/2026-12-23-sv-next-refactor.md` 与 `tasks/TASKS.md` 契约；仍 3..20、拒绝 0/0xFF、EPLT 0x0A。）
- 旧实现采用 AML 变量可信、寄存器写后验证靠重派生与效果观测的模型，继续沿用。

## 3. 目标架构

```
硬件 / EC / DSDT AML
        │  仅内核态 ACPI 解释器调用
┌───────▼────────────────────────────────────────────┐
│ panasonic-ec 内核模块（C，唯一 EC 写者）             │
│  · 白名单方法/寄存器 + 值域钳位 + 单一事务互斥锁     │
│  · 归属状态机 FIRMWARE / MANAGED + 心跳看门狗         │
│  · 临界温度保护（独立于用户态）                      │
│  · suspend/resume、模块卸载、关机自动交还固件         │
│  · 向上：hwmon 属性 + 文档化的少量 vendor sysfs 属性  │
└───────▲────────────────────────────────────────────┘
        │ sysfs（组权限，非 root 可读/受控写）
┌───────┴────────────────────────────────────────────┐
│ sv 守护进程（Rust，单 crate，非特权）                 │
│  · 读温度/RAPL/配置 → 带滞回的状态机 → 写受控旋钮      │
│  · 每秒刷新内核心跳；退出/重载时硬件自动回固件         │
│  · 纯函数策略库 + 薄 sysfs 适配；无自定义 IPC         │
└────────────────────────────────────────────────────┘
        ▲
        │ 读 sysfs + /run/sv/state.json；改配置 + systemctl reload
   sv CLI（同一 crate 的二进制；配置写入经 sudo/root，读状态无特权）
```

### 3.1 内核模块 `panasonic-ec`

- **控制方式**：在模块里直接走内核 ACPI 解释器（`acpi_get_handle` + `acpi_evaluate_integer`/`acpi_evaluate_object` 等）调用与旧项目完全相同的 AML 方法。`acpi_call` 本身只是一个暴露任意 AML 字符串执行的树外模块，这里换成专用模块后不再需要它。
- **单一写者**：模块加载后默认处于 `FIRMWARE` 归属，不改变 EC 状态；只有用户态显式写入归属为 `MANAGED` 并持续心跳后才接管。`MANAGED` 状态下模块独占风扇/自定义 PL；PPD 若写 `platform_profile`，由模块作为外部事件感知并在允许范围内恢复自己拥有的旋钮，规则从旧 `docs/OWNERSHIP.md` 提炼为内核层的明确状态迁移。
- **对外接口**（M1 冻结为 `docs/abi.md`，写实现前先评审）：
  - 标准 hwmon：各有效温度 `tempN_input`（毫摄氏度；N/标签固定映射自 `EC50` 表）；`pwm1`（1–100% 手动覆盖，映射 `TFN1._FSL`）与 `pwm1_enable`（手动/自动曲线/固件交还，语义按 hwmon ABI 校准）；`power1_cap`（微瓦展示，内部取整为整数瓦并钳位到 [3 W, 20 W]，同时写 `0xCA`/`0xCB`），`power1_cap_min/max`。
  - 无 RPM，不提供 `fan1_input`。
  - 少量 vendor sysfs 属性（名字在 M1 定稿）：曲线档选择（cool/quiet）、归属模式读写、心跳、当前 AML 状态只读（`CEFM`/`EPLE`/`PEN1`/`PEN2`）、错误计数。语义与标准 hwmon 不匹配的属性不得伪装成标准属性。
  - hwmon/sysfs 属性由 udev 规则授予 `sv` 组读写；模块本身不依赖任何用户态守护进程存在。
- **安全**：
  - 写操作只接受枚举档位、1–100 的覆盖值、3–20 的整数瓦 PL；`0x00` PL 永远拒绝。
  - 所有 AML 事务经同一互斥锁串行化；每次调用有界；出错返回 `-EIO/-ETIMEDOUT` 并保持/回到 `FIRMWARE`。
  - 心跳看门狗：`MANAGED` 后若超过默认 15 s（可配 5–30 s）无心跳，自动退回固件接管并记录原因。
  - 临界温度保护：独立 delayed work 轮询有效温度，超过沿用旧项目标定的临界阈值即强制交还/进入安全姿态（cool + 固件控制），不依赖 daemon。阈值由 M0 从旧契约提取，不自行发明。
  - 临界阈值、曲线、PL 钳位以常量/模块参数形式存在，但任何模块参数不能放宽安全上限。
  - `rmmod`、关机、`suspend` 前交还固件；`resume` 后保持 `FIRMWARE` 直到 daemon 重新声明 `MANAGED`。
  - M1 模块仅只读；写路径在 M2 以显式模块参数解锁，M3 完成安全机制后转为默认可用。
- **交付形态**：M1–M4 为树外模块，Makefile 对接发行版内核头文件，提供 DKMS 与 MOK 签名说明；M5 提交上游。

### 3.2 用户态守护进程 `sv`

- **单 crate**：`sv`（lib + `sv` 二进制 + 可选 `sv-tray` 独立 bin）。模块划分参考旧 `sv-core` 的纯状态机思路，但合并成一个 crate，不设 IPC crate。
- **无特权**：systemd 服务以专用用户 `sv` 运行，靠 udev 组权限访问 hwmon/sysfs 与 turbo 开关；无 CAP、无 root helper。
- **策略**：把旧实现的行为语料（自动档滞回、电池强制省电、固件交还、手动覆盖优先、失败回退）移植为确定性状态机；阈值与优先级从旧测试/trace 抽取，遇到旧实现里疑似历史包袱的逻辑不盲抄，列入 M0 的行为清单逐条决定。
- **控制面**：`/etc/sv/config.toml` 是唯一配置，root 所有、`sv` 只读；CLI 的写命令（`sv tier ...`、`sv pl ...` 等）通过 `sudo` 原子改配置并 `systemctl reload sv`，daemon 收到 `SIGHUP` 重新加载并重新声明 `MANAGED`。读命令（`status`、`policy`、`doctor`）直接读 sysfs 与 `/run/sv/state.json`，不需要守护进程在线也能给出诊断。**没有自定义 socket。**
- **心跳**：daemon 正常运行时每秒写一次心跳；进入/保持 `MANAGED` 必须显式写入并开始心跳；退出、崩溃、重载超时都由内核看门狗兜底。
- **CLI 最小面**：`status`、`tier`、`fan`（auto/quiet/cool/percent）、`pl`（auto/瓦数）、`turbo`（auto/on/off）、`firmware`（on/off，交还/收回）、`doctor`、`--dry-run`、`--json`。JSON 成功/失败形状沿用旧约定但版本化；不保留恒为 `null` 的遗留字段。
- **系统接口**：温度/功率读数来自模块自己与标准 powercap RAPL；turbo 写 `intel_pstate/no_turbo`（udev 授权 `sv` 组）；EPP 与 `platform_profile` 不写，留给 PPD/内核。若检测到 PPD 活跃，只在 `status`/`doctor` 报告，不抢所有权。（2026-12-23 决策覆盖：EPP 恢复保留，由 daemon 经 udev 权限直接写；仍不写 `platform_profile`、不替代 PPD、不竞争 PPD 所有权；见 `docs/decisions/2026-12-23-sv-next-refactor.md`。）
- **运行依赖**：仅 systemd（运行时进程）。发行包安装依赖另有 `dkms`（用户 2026-12-23 明确要求，用于 out-of-tree 模块在安装与内核更新时的注册/构建/安装；非运行时进程依赖；Debian `Depends: systemd, dkms`）。soak/bench/trace 脚本留作开发工具，不进安装包。

## 4. 安全模型（失效即回到固件）

| 失效场景 | 期望行为 |
|---|---|
| 模块刚加载 / daemon 未启动 | `FIRMWARE`，零 EC 写入 |
| daemon 崩溃、被 kill、卡死 > 15 s | 心跳超时，模块交还固件并记录 |
| daemon 退出/重载 | 主动交还；重新 `MANAGED` 前保持固件 |
| AML 调用超时/返回错误 | 事务失败、不重试裸写，回到 `FIRMWARE`，计数上报 |
| 任意温度超临界阈值 | 内核工作线程独立强制交还/安全姿态，不依赖 daemon |
| suspend / resume | suspend 前交还；resume 后停在 `FIRMWARE` 等重新声明 |
| 模块卸载 / 关机 | 恢复固件控制、释放覆盖值 |
| 非法写入（0 PL、越界瓦数、未知档位） | 参数校验直接拒绝，零硬件写 |

## 5. 仓库结构与代码预算

```
sv-next/
  design.md                 # 本文件（基线）
  docs/contract.md          # M0：硬件契约与证据等级
  docs/abi.md               # M1：内核模块对外 ABI（冻结）
  docs/gates.md             # 各里程碑验收命令与真机演练清单
  kernel/panasonic-ec/      # C 模块 + KUnit/自检 + Makefile/DKMS
  userspace/                # 单个 Rust crate（lib + sv bin；托盘另算）
  systemd/                  # sv.service、udev 规则、tmpfiles
  packaging/                # deb / rpm / arch（M4 起）
  tests/                    # 行为语料、HIL 检查单、故障演练（非运行时）
  scripts/                  # 仅开发/门禁脚本；安装包不携带
```

预算硬约束：内核 C ≤ 1500 行；Rust 生产代码 ≤ 2500 行、含测试 ≤ 6000 行；运行时零 Python/Bash。超预算必须回到设计评审，不许用“暂时多一个 crate”。（2026-12-23 决策覆盖：上列行数为计划目标/监控指标，非安全/验收硬门禁；超目标只报告并评估，不得为压行删功能或降低安全阈值/保护；见 `docs/decisions/2026-12-23-sv-next-refactor.md`。）

## 6. 里程碑与门禁

严格顺序推进；每个里程碑结束提交一个可回溯 commit，并把证据写入 `docs/gates.md`（命令、输出摘要、真机现象、未验证项）。

### M0 — 契约抽取与验收语料（零写入）

- 产出 `docs/contract.md`：把 `sv-spec.md` 与 `platform.rs` 的路径、命令、寄存器、顺序约束、安全边界、标定阈值逐条落地，并标注来源与证据等级；列出冲突/待实测项（如 EPLT、PL `0x00`、`0x79` 不可读回的验证方法）。
- 从旧 `sv-sim/traces` 与旧测试提取行为验收语料和期望输出；明确哪些旧行为保留、哪些丢弃。
- 产出 `docs/gates.md` 初稿与真机只读预检脚本（仅用现有工具读 DMI/内核版本/接口存在性，不写 EC）。
- 验收：契约条目均可追溯到旧文档/代码/证据；不修改旧仓库；无任何硬件写入。

### M1 — 只读内核模块

- 模块可对目标内核（当前部署机 Debian 13 内核）编译并加载，仅走只读路径：读取温度、AML 状态，经 hwmon/vendor 属性暴露；`rmmod` 干净。
- 写路径要么不存在，要么由构建期/模块参数双重锁定且文档写明；缺 DMI 白名单支持时拒绝绑定。
- 冻结 `docs/abi.md` 与 udev 规则。
- 验收：真机加载/卸载日志、温度与现有只读工具对照、`docs/gates.md` 记录；零 EC 写入（可用旧项目审计手段/代码审阅确认）。

### M2 — 受控写入模块

- 实现归属状态机、曲线切换、`_FSL` 覆盖、PL 写入与钳位、全部顺序规则与重派生重发；保留旧栈可回滚。
- 真机测试前必须停用并禁用旧 `sv` 整套服务（单一写者）；每项写入有明确回滚步骤，先影子/只读核对再执行。
- 验收：真机逐项对照旧项目已实测现象（RAPL 定窗功率对 PL、温度/曲线可观测效果、`CEFM/EPLE/PEN1` 一致、suspend/resume 后行为）；错误路径测试覆盖非法参数；旧栈恢复演练通过。

### M3 — 安全硬化

- 心跳看门狗、临界温度独立保护、suspend/resume、模块卸载恢复、事务超时/错误路径全部实现并测试。
- 故障演练：强杀（未来）用户态占用者/不写心跳、模块参数非法、模拟 AML 失败（可注入后端）、suspend/resume 循环、卸载重载循环。
- 验收：第 4 节每一行都有可复现证据；临界保护不依赖用户态。

### M4 — 用户态守护进程、CLI 与打包替换

- 单 crate Rust：纯状态机 + sysfs 适配 + CLI + systemd 单元，非特权运行；心跳/归属/重载语义打通。
- 打包 deb/rpm/arch：安装物仅内核模块（DKMS 过渡）、`sv` 二进制、systemd/udev 配置、文档；运行时依赖仅 systemd；无 Python/Bash 运行时依赖。
- 用新栈替换旧栈的部署、回滚、长时 soak 方案；旧栈保持可回退直到 soak 通过。
- 验收：完整门禁（测试、clippy、模块构建、包安装、真机 soak、故障演练）；`systemd-analyze security` 检查；声明能力与旧 README 对齐。

### M5 — 上游与可选托盘

- 整理内核补丁提交通道与真机测试报告；不阻塞 M0–M4。
- 托盘（可选，独立小二进制，仅读 sysfs/触发同样的配置 reload）不进入核心验收。

## 7. 已定决策（不再讨论）

1. 内核驱动用 C；用户态用 Rust 单 crate。
2. 无自定义 IPC；配置 + `SIGHUP` reload + `/run/sv/state.json`。
3. hwmon 为主；不匹配标准语义的属性走文档化 vendor sysfs。
4. 默认固件归属；只有显式声明 + 心跳才接管；写路径 M2 才启用。
5. daemon 非特权；安全校验全部在内核，不靠用户态自律。
6. 不做多机型、不做 EPP 管理、不写 `platform_profile`、不伪造 RPM。（2026-12-23 决策覆盖：EPP 恢复为保留功能，由 daemon 经 udev 权限直接写；仍不做多机型、不写 `platform_profile`、不伪造 RPM；见 `docs/decisions/2026-12-23-sv-next-refactor.md`。）
7. 树外模块先行、上游为终态；DKMS 不算终态。

## 8. 未决与必须先验证的假设（不得当作事实直接实现）

- CF-SV1 不同 BIOS/固件版本的 AML 对象是否一致；DMI 白名单依据与拒绝策略。
- `EPLT` 字节的真实语义与自定义 PL 时的取值规则；`0x00` PL 的语义永远保持拒绝，除非有新实测。
- `platform_profile` 上游驱动与 PPD 实际出现后的具体仲裁状态机。
- 临界温度阈值、自动档滞回/省电规则的权威取值与旧行为的保留清单（M0 决定）。
- ABI 细节：`pwm1_enable` 与 `pwm1` 的具体取值映射、vendor 属性命名、断电/挂起边界行为。
- 目标内核版本矩阵与模块签名流程；上游是扩 `panasonic-laptop` 还是新驱动。
- 用户态获得 turbo 开关与必要 sysfs 写权限的 udev 授权方式在真实发行版上的可用性。

## 9. 给 sv-orchestrator 的执行起点

- 新工作区：`/root/sv-next`（独立 git 仓库，OpenCode 项目级配置在本目录 `opencode.jsonc` 与 `.opencode/agents/`）；旧仓库 `/root/sv1/sv`、旧任务账本（本机外部，不在仓库）、`/root/sv1/ec` 全部只读，不得修改。
- 证据写到 `/root/sv-next/ec/evidence/`（git 忽略）；契约要求持久化时任务账本为 `/root/sv-next/tasks/TASKS.md`，否则不依赖它。
- 首个任务只做 **M0**。在 M0 验收前不创建写 EC 的代码路径，不加载任何会写 EC 的模块，不改动正在运行的旧 `sv` 服务。
- M2 起的每个真机写入里程碑，任务契约必须写明：旧栈停用步骤、回滚步骤、操作者授权、证据路径；风险按旧项目定义属 L2，需独立 verifier 按原始证据复核。
- 本项目 agent 不加载旧项目 skills（`sv-ops` / `sv-project-review` 等默认指向旧仓库）；一律以本文件与任务契约为准。旧项目资料只在契约指定的追溯点按需只读。

## 10. 阶段 A/C 冻结与交付分级（2026-12-27）

> 本节只记录 2026-12-27 决策与边界；不改写第 6 节既有里程碑历史状态，不声称任何未验证项通过。

### 阶段 A：冻结边界

- 默认 `vendor_perf=false`（`Config::default()` 与 `systemd/config.toml`）；显式 `vendor_perf=true` 仅作为实验功能保留，不默认启用。不再增加 EC 绕过路径（禁止裸 EC 端口、任意 AML、`acpi_call`、`/proc/acpi/call`）。
- 冻结当前 PL 策略、风扇曲线、VR 保护线（`VENDOR_VR_EXIT_C = 48.0`，c9fb7f7）、51.5°C 停止线、964cca1 同拍风扇恢复；cfe6735（菜单对齐 + 去 tray stub）已为 master 祖先，随 `0.2.0-12` 纳入。
- 不改 43/52/90°C 硬线与 42.5/51.5/89.0°C 停机线；不放宽 fail-safe、单 EC 写者、心跳/看门狗。
- vendor 0xFF 冻结为实验功能：现有 6j–6m 证据足以暂缓 vendor 长跑开发（6j 干净 B 90min max VR 50.35°C、退出空窗未再现；6k vendor_on 期间强写 manual 100% 返回 EPERM；6l B 组因残留 6k 二进制无效、A 组 vendor-off soak max 48.45°C；6m A1–A3 vendor-off 3 次复测 max 44.65–48.45°C；均限同机/同配置/同负载，不称 P95/群体保证）。只有出现新的可证伪技术假设才允许下一轮 vendor 实验。

### 阶段 C：交付分级

- `sv-next Core Release`：vendor off（默认 `vendor_perf=false`）、日常控制、PL/RAPL、风扇、安全恢复、安装/升级/回滚、默认配置长时间稳定性；不要求解决 vendor 0xFF 的全部热问题。
- `sv-next Full Performance`：额外要求 vendor 0xFF、退出后的 VR 热惯性、47°C 实验门槛、vendor 期间 EC 风扇控制权冲突、长时间高负载；只有达到这些标准才宣称全面超越旧版。

### 阻塞条件

- MOK 签名/注册流与真实新内核升级：`BLOCKED_BY_CONDITION`（当前机 Secure Boot disabled / SetupMode=1，无真实新内核升级条件）；不混入实现缺陷。
