# sv-next 下一阶段任务书：全面超越旧 sv

> 制定日期：2026-12-30
> 当前代码基线（归档任务书前）：`HEAD 226d07f`，版本 `2.1.4`，离线验证 `cargo test --offline --locked` = 341 passed / 0 failed；任务书最初制定于 `5ac0690`（当时 334 passed），历史记录保留。`scripts/check-versions.sh` OK (2.1.4)。
> 旧版基线：`CF-SV1 Thermal old/`（旧 sv v2.1.3，只读归档；外部原始仓库 `/root/sv1/sv` 只读参考，不修改）。
> 历史任务账本：原 `tasks/TASKS.md` 已原文归档到 `tasks/archive/TASKS-2026-12-30.md`；历史证据/旧 waivers 不改写，只在新证据中逐项关闭。
>
> **总目标**：在保留 2.x 架构安全优势（内核独占 EC、无特权用户态、受控 ABI、fail-safe）的前提下，关闭全部未验证项/waivers，并补齐旧 sv 在测试、仿真、真机验证、运维工具、打包发布、文档上的全部优势；以**可审计指标明确超过旧 sv**，最终形成可复现的“全面超越”结论，而不是口头宣称。

---

## 0. 硬约束、非目标与完成判据

### 0.1 不可退让的安全/架构红线
- [ ] 单一 EC 写者：只有 `panasonic_ec` 内核模块调用白名单 ACPI/AML；禁止重新引入 `acpi_call`、`/proc/acpi/call`、root `sv-hw` 执行器、自定义 socket/IPC、root shell 哨兵、运行时 Python/Bash、裸 EC 端口写。
- [ ] DMI 白名单只接受 `CFSV1*`，fail-closed；不做多机型配置。
- [ ] PL 只接受整数 `3..=20` W，EPLT `0x0A`，永久拒绝 `0x00`/`0xFF`/`255`；不向真机发送 `PL 0/0xFF/255`。
- [ ] 曲线只接受 `cool`/`quiet`；`_FSL` 只接受 `0` 或 `1..=100`；不伪造风扇 RPM/tach。
- [ ] 内核临界保护固定 `skin >= 43°C / VR >= 52°C / die >= 90°C`，连续 3 次 1 s 采样，不放宽；任何异常默认交还固件/更凉。
- [ ] daemon 非特权（`sv:sv`，无 CAP、NoNewPrivs），不写 `platform_profile`；PPD 只读、不竞争其所有权；EPP/no_turbo 只用 udev 权限规则。
- [ ] 不引入新的外部 Rust 依赖（保持 std-only）；任何新增依赖必须先单独审批并说明必要性。
- [ ] 不修改 `CF-SV1 Thermal old/`、历史证据 raw 文件、历史失败记录；不把未验证项写成通过，不伪造 evidence/verifier 结论。

### 0.2 明确不保留/需用户另行决策（不要遗漏）
- [ ] `sv-tray`：按 2026-12-23 用户决定**不保留**（以 CLI/TTY 菜单/overview 替代）。在最终对比表中单列为“旧版独有、用户决策豁免”；若目标改为 100% 功能覆盖，需用户显式改变决定后才能排期。
- [ ] 旧栈恢复/acpi_call 重装/额外内核安装/live A/B：默认不做；如确需，必须另写授权并保留回滚路径（旧栈只读保留）。
- [ ] 真机故意热过温/ACPI 故障盲注入/人为加热/堵风道：禁止；只能用受控、可回退方案，严格遵守既有关闭停止线。
- [ ] `cli.rs`/`daemon.rs` 拆分：暂缓；仅在可维护性/审查指标需要时另立任务，不影响功能/安全验收。
- [ ] 行数目标（内核 1500 / Rust 生产 2500 等）仅作为监控指标，不是硬门禁；不得为压行删功能或降低安全阈值。

### 0.3 “全面超越旧 sv”完成判据（全部满足才可宣告）
- [ ] 所有下列任务关闭；除 0.2 中显式用户决策豁免外，**零 open waiver、零未验证项**。
- [ ] 存在单一自包含门禁 `scripts/run-all-tests.sh`，最后一行输出 `ALL GATES PASSED`，可在离线环境执行且不依赖私有 oracle；每个阶段均有独立 verifier（全新上下文）PASS 记录。
- [ ] 旧 sv 869 个 Rust 测试全部完成分类映射（KEEP/ADAPT/DROP），无 TBD；行为断言 100% 落到新测试/真机证据；当前项目 Rust 测试数**超过 869 个**（且全部通过），另加 C host 自检、脚本自测、属性/负面测试。
- [ ] 旧 sv 13 条 trace / 18 个仿真场景全部在 2.x 语义下重建/覆盖；新增至少覆盖双值 PL、vendor/EPLE、EPP、PI、skin-trust、配置迁移、CLI/菜单、suspend/resume、RAPL 故障的新场景。
- [ ] 真机全矩阵通过（含 AC/电池边沿、电池冷启动、RTC 唤醒、24 h 长跑、热/ACPI 受控故障、vendor 0xFF/staging、RAPL 权限丢失、PPD/thermald 共存、三种发行版包、Secure Boot/MOK、内核升级 DKMS、失败回滚演练、真实 `/etc/sv.conf` 迁移等，详见 N3）。
- [ ] Debian/RPM/Arch 三平台包均实际构建并完成安装/升级/卸载/回滚验证；`2.1.4` 之后的正式版本号/标签/CHANGELOG/校验和/可复现构建齐全。
- [ ] 运维工具链至少达到旧版并超过：部署/回滚自动化与演练、独立 soak verdict、bench/对照、repro-build、依赖/供应链审计、文档真值检查、公共发布卫生检查。
- [ ] 文档达到旧版以上：无过期状态横幅干扰、单一当前状态源、完整中文 + 英文 README、`man sv(1)` 随包安装、最终 `docs/sv-vs-legacy.md` 对比报告给出逐项证据链。
- [ ] 性能/资源基准明确不劣于旧版，并在关键指标上更优：二进制体积、常驻内存、空闲 CPU、启动时延、CLI 延迟、构造/部署复杂度、依赖数（当前 0 外部 Rust 依赖为硬优势）。
- [ ] 上游项目完成 Phase 0（方法—调用点—执行上下文清单、DKMS 自动加载防护、双写者冲突复现），并在用户授权后提交第一个上游系列；未获授权时明确标 BLOCKED，不冒充完成。
- [ ] 最终输出 `docs/sv-vs-legacy.md`：功能、架构、安全、测试、真机证据、运维、文档逐项旧新对照与结论；由独立 verifier 复核 PASS 后才可对外宣称“全面超越旧 sv”。

---

## N0. 基线与流程准备（先做，快速收口）

- [ ] **N0-1 账本归档**：原 `TASKS.md` 已归档 `tasks/archive/TASKS-2026-12-30.md`；确认 git 仅新增归档与新账本，历史证据未变。
- [ ] **N0-2 工作树清理**：清理/忽略 `scripts/__pycache__/` 等构建残留；建立干净基线提交并记录 HEAD、版本、资产哈希。
- [ ] **N0-3 红线机器检查**：把 0.1 红线做成可失败静态/自检脚本（无 `acpi_call`/无裸 EC 端口/无第二写者/无 runtime Python-Bash/PL 0xFF 拒绝/阈值/DMI/权限/udev 仅权限等），纳入 `run-all-tests.sh` 并做 --self-test 反证。
- [ ] **N0-4 Verifier 与证据纪律**：每个 Gate 交付 L2 独立 verifier 记录（命令、输出、sha、未验证项）；禁止自审 PASS；证据目录 `ec/evidence/next/` 开始新编号，旧 raw 不改。
- [ ] **N0-5 状态源与版本/标签清理**：明确当前版本唯一来源（`packaging/version.env` / Cargo / `VERSION_LINE` / 包模板），消除历史 `2.2.0-1 → 2.1.4` 造成的叙事歧义；处理已存在的 `v2.1.4` tag（当前指向旧提交 `e9437b1`，不得直接用于当前源码发行）：经显式批准后重定向，或改用下一版本号（如 `2.2.0`），并保证最终 tag、源码提交、DEB/RPM/Arch 包与校验文件一致；建立 CHANGELOG 与下一正式版本。
- [ ] **N0-6 交付节奏**：按 N1 → N2（可并行 N3 准备）→ N3 → N4 → N5 推进；每个阶段完成后跑全量门禁 + 独立 verifier；任何真机动作先写授权/停止线/回滚步骤。

---

## N1. 立即修复/硬化当前遗留风险（代码与离线证据）

> 目标：先清掉当前审计与 P6/M6 残留风险，避免带病进入大验证。

### VendorPerf / 传感器 / RAPL / 生命周期
- [ ] **N1-1 VendorPerf handoff 全路径 fail-safe**
  - 处理 `observed_vendor_perf` 未知/无法解析 token 的盲区（当前不尝试 leave）；明确 fail-safe 退出策略并有 mock 测试。
  - 处理 resume 重发现只在 `observed=="on"` 的盲区；覆盖 observed `None`/garbage/非标准字符串。
  - 覆盖 sensor-loss + vendor-on + off 写失败窗口（记录 `vendor_exit_pending`，确认 300 s timeout 后 Error/handback，不长时间停留在不可控状态）。
  - 验证 vendor off 失败/卡住时真实 EC 行为与 firmware handback 是否足够（真机受控项放 N3-7；先完成模块/daemon mock 与静态证据）。
- [ ] **N1-2 RAPL 与遥测新鲜度硬化**
  - 真实 RAPL 权限丢失/读失败/解析错误/计数器回绕/时间回退/大前跳/恢复 fresh-baseline，全部有回归测试与证据。
  - 补 VR 缺失 + power unknown + sensor-loss 组合集成测试，确认 Load/VR floor/sensor_loss_cool 优先级无缺口。
  - 给传感器数据加新鲜度/时间戳校验（避免陈旧非 None 值被当新值）；确认 die 缺失降级边界。
- [ ] **N1-3 suspend/resume 瞬态 EPERM 消除或确定性收敛**
  - 固化已落地的有界同 tick resume-race 重试与耗尽后下一 tick 收敛（`e57e3c7`/`614162a`，最多 3 次尝试）；继续补齐通用 chk/tick EPERM 路径、长延迟/并发注入测试，并验证持续 race 的收敛边界。
  - 验证成功恢复后 `last_error` 清理；覆盖跨天/长睡眠/带负载 suspend/AC↔电池期间 suspend（真机项联动 N3-3）。
- [ ] **N1-4 内核 `thermal_zone` 生命周期风险 P1-2**
  - 评估目标内核及可支持内核范围内的安全引用 API / 生命周期方案（禁止伪造修复）；选择修复或记录经独立评审的明确残余风险与降级边界。
  - 目标：消除 `panasonic_ec_zone_temp()` raw pointer 理论 UAF，或提供上游可接受的安全替代（如兼容层/独立读取路径）并加 host/静态检查。
- [ ] **N1-5 6i 负载/soak 脚本收尾**
  - 处理脚本被 SIGKILL 时无法执行 finally 的残留 worker 风险（外层 watchdog/cgroup/systemd transient unit 清理与超时保证）。
  - 固化当前已修复项：preflight/control-state allowlist/temp safety/cleanup 计时/signal/超时；补真实 2c/4c/8c 分级与 `pwm1_enable` 采样回归。
- [ ] **N1-6 配置/CLI/解析器鲁棒性**
  - 覆盖畸形 TOML/旧 INI 迁移/意图文件/state JSON/`--json`/`--kv`/hwmon sysfs 解析/菜单输入/非 UTF-8/超长/巨大文件/符号链接/权限错误/损坏数据；fail-closed、零写、可诊断。
  - 增加属性测试/模糊式自测（std-only 实现，不引入外部依赖）；对 CLI broken-pipe/退出码/权限/root-only 跨用户再回归。
- [ ] **N1-7 内核模块故障注入/静态加固**
  - 扩展 C host 自检：ACPI 失败/超时/无效返回值、thermal trip（含 FIRMWARE 下强制 handback 4 写序列）、watchdog timeout、resume/reboot/rmmod、PL 非法值零写、vendor 交互/fail-safe。
  - 增加内核编译 warning/静态检查（如 `make W=1`/可用的 sparse/clang 分析在离线环境能跑的部分），保持可复现源码哈希。
- [ ] **N1-8 关闭审计遗留观察项**
  - 逐条核对 `docs/audit-2026-12-30.md`、`docs/cli-compat.md`、`docs/daemon.md`、`docs/abi.md` 中所有 NOT VERIFIED/FINDING/已知风险；已解决项补回归测试，未解决项转成明确真机/上游任务并跟踪到关闭。

---

## N2. 测试、仿真与门禁：在深度和数量上超过旧 sv

> 旧版优势：869 Rust 测试、13 traces、18 场景、独立 oracle、soak/verdict/bench/drill。目标：全部补齐并超过。

- [ ] **N2-1 旧 869 测试逐条映射台账**
  - 新建 `tests/behavior/legacy-test-map.*`（含 `crate/file/test_name/分类 KEEP|ADAPT|DROP/对应新测试/F1 功能项/状态`），行数严格 = 869、无遗漏/无重复/无 TBD。
  - DROP 仅限架构内部件（旧 IPC/socket/sv-hw/sentinel/tray 等），行为断言必须改挂新测试；每条 KEEP/ADAPT 指向实际测试名/真机项。
- [ ] **N2-2 测试规模目标**
  - Rust 测试总数超过 869（当前 334），新增覆盖旧行为映射 + 2.x 新特性 + 故障注入；不得用无意义空测试凑数，需行为断言与边界值。
  - 保持 `cargo fmt --check`、`cargo clippy --offline --locked --all-targets -- -D warnings`、`cargo build --offline --locked --release` 全绿；禁止 `#[ignore]` 藏失败。
- [ ] **N2-3 重建仿真/回放能力（对标并超过旧 `sv-sim`）**
  - 用 2.x 语义重建 13 条旧 trace 对应场景 + 18 个旧场景；新增场景至少覆盖双值 PL 17/20、vendor 0xFF/EPLE/staging、EPP/AC 边沿、PI 闭环、skin-trust 投票、配置迁移、CLI/菜单、RAPL 异常、suspend/resume、失效回退。
  - 提供确定性 replay/仿真测试入口与期望 diff 审阅记录；旧 trace 只作意图参考，不直接照搬旧内部动作/文案。
- [ ] **N2-4 单一自包含总门禁 `scripts/run-all-tests.sh`**
  - 聚合：fmt/clippy/test/release build、内核 host 自检/静态检查/m1–m4、打包与模板一致、udev/systemd 校验、Python 脚本自测、红线检查、文档真值/公共发布卫生、版本一致性、bundle/包内容检查；不依赖私有 oracle。
  - 每个检查器带 --self-test 反证（篡改关键常量/红线必须失败）；最后一行严格 `ALL GATES PASSED`；失败不得被吞。
- [ ] **N2-5 覆盖率与测试质量度量**
  - 新增可复现覆盖率/断言统计（可用工具缺失时用仓库自包含映射统计替代），为关键路径设定并达成覆盖率目标；输出到证据。
  - 对安全关键函数（fan/PI、PL envelope、vendor、RAPL、config/migrate、daemon 控制、C ABI 边界）做分支/边界/异常台账。
- [ ] **N2-6 构建/供应链/复现工具**
  - 新增 `scripts/repro-build.sh`（同一源码两次构建对比二进制/包哈希或确定性说明）、`scripts/audit.sh`（Rust 依赖/脚本/许可证/敏感信息/公共发布卫生）。
  - 保持零外部 Rust 依赖为硬优势；记录旧版 98 包依赖 vs 新版的对比证据。

---

## N3. 真机全矩阵验证（需用户在场/授权；失败即停止线）

> 原则：每项先写授权、预检、停止线、回滚步骤；不得为通过而放宽阈值/加热/盲目注入；旧栈/额外内核/live A/B 需单独授权。

### 电源/温控/生命周期
- [ ] **N3-1 AC↔电池实时边沿（物理拔插，至少 3 轮）**：验证 `on_battery/effective_tier/PL 10 W 上限/电池强制 power-saver/AC unknown=battery`、无 crash、恢复 managed/heartbeat；记录时间线 + doctor/state。
- [ ] **N3-2 电池供电冷启动**：确认开机后服务/模块/默认策略、power-saver/PL 上限、无 AC 误判；对比 AC 冷启动策略。
- [ ] **N3-3 多轮 suspend/resume 与长睡眠**：覆盖 30/60/120/300/600 s 多轮、跨天/多天、带载 suspend、AC↔电池期间 suspend；确认 FIRMWARE hold、显式 SIGHUP 恢复、无崩溃/漂移恢复、EPERM 窗口收敛。
- [ ] **N3-4 RTC 自唤醒与关机唤醒**：按可逆方案临时禁输入唤醒，验证 `rtcwake -m mem` 真正由 RTC 唤醒（wakealarm 消耗、IRQ8/rtc0 wakeup_count、pm_wakeup_irq 证据）；再验证 `rtcwake -m off` 关机唤醒后服务/模块健康；结束后显式恢复唤醒源。
- [ ] **N3-5 高环温 H1 与长时间 soak（超过旧版未完成的 24 h）**
  - H1 高环温 30 min（等待自然高室温，不人为加热/堵风道）。
  - 33% duty-cycle 基线与多周期回归。
  - 在受控条件下完成 **24 h 连续 soak / duty-cycle + 负载窗口**，用独立 `soak-verdict` 判读（无盲 PASS、journal 覆盖、采样缺口、门控/PL 包络/trust/skin/VR 指标齐全）；完成即超过旧版从未完成的 24 h 认证。
  - 30–60 min 满载/8 核 soak 重复 ≥3 次并评估 VR 余量（当前峰值 50.85 < 51.5，裕量仅 0.65°C，需明确安全结论，不缩裕量）。
- [ ] **N3-6 热/ACPI 故障受控验证**
  - 真实超温/trip 或可安全注入路径（先设计独立停止线与恢复；禁止盲注入）验证内核 critical trip、FIRMWARE 下 handback 4 写、daemon/恢复。
  - ACPI/EC 读取错误、watchdog timeout、SIGHUP 非法配置、无效 intent/config、模块卸载/重载（MANAGED 下交还）、shutdown 保留 Error 等失败路径真机验证。
- [ ] **N3-7 vendor 0xFF/staging 真机验证**
  - 在安全条件下触发/观察 8 核 staging、vendor 0xFF、退出路径（VR 48/52 线、Sensor loss、手动/心跳/临界/suspend/resume/reboot/rmmod），确认 `EPLE`/`CEFM`/状态字段与 fail-safe；若无法安全触发必须说明物理限制并保留明确未验证，不得伪称通过。
- [ ] **N3-8 真实 RAPL 权限丢失/异常恢复**
  - 受控撤销/恢复 `energy_uj` 读取权限或等价故障窗口，验证 unknown power -> Load、VR floor、错误计数/恢复 fresh baseline、无 Idle 误保持；恢复后健康。
- [ ] **N3-9 PPD/thermald/platform_profile 共存**
  - 真机 PPD 活跃、PPD 改档、外部写 `platform_profile`、thermald 存在、CPU governor 变化；验证 sv 只读 PPD、不写 `platform_profile`、漂移重断言、不竞争所有权、doctor 报告正确。

### 打包/升级/安全启动/跨发行版
- [ ] **N3-10 三平台包真机矩阵**
  - Debian：fresh install + 重启后 modules-load 顺序/service 自动启动、升级、降级/回滚、卸载/purge、conffile 保留/自定义、`/etc/default/sv` 各边界、真实旧 `/etc/sv.conf` 在线迁移（备份/不覆盖/失败路径）。
  - RPM 与 Arch：在 CFSV1 真机（或经用户批准的等价可启动系统）实际构建/安装/升级/卸载并验证 EC/风扇/温控/模块/服务路径，不只静态检查/VM。
  - 新内核安装/DKMS 自动重建/重启加载、缺 headers/hook 失败提示；无重复/歧义模块、版本一致。
- [ ] **N3-11 Secure Boot + MOK**
  - 在开启 Secure Boot 的 CFSV1 上完成 MOK 生成/签名/import/enrollment 或明确完整操作路径；验证未签名时 fail-closed 与 doctor 修复提示；不自动签名/不自动执行密钥操作。
- [ ] **N3-12 真实交互/权限/菜单/CLI**
  - 普通用户（mint）写意图/只读、`sv-ctl` 组权限、root-only 写与危险 confirm、跨用户拒绝、真实 TTY 富菜单/线性菜单/follow broken-pipe、`sv off/on/autostart/restore`、配置迁移 dry-run/actual；覆盖 `docs/cli-compat.md` 兼容矩阵与迁移脚本。
- [ ] **N3-13 失败恢复/回滚演练**
  - 包/配置/模块失败场景（安装中断、DKMS 失败、错误配置、模块不可加载、服务反复崩溃、systemd exit 2 不重启循环）与回滚到上一版本/恢复固件交还/恢复配置的端到端演练；记录没有残留、无第二写者、状态健康。
- [ ] **N3-14 硬件未知面与跨 SKU/BIOS**
  - 关闭 M2 carry-over 未验证项或明确写为不支持：EPLT 受控观测、曲线 `0x02`/`0x0D+`、`TFN2`、电池 80%、跨 SKU/BIOS DMI 白名单与非目标机零写；`0x79` 无读回继续作为已知负结论记录。
- [ ] **N3-15 性能/功耗基线与旧版对比**
  - 在允许范围内采集新栈 vs 旧归档/（经授权）live A/B 的 RPM→EC 效果、温度/功耗、启动时延、常驻内存、空闲 CPU、二进制体积、CLI 延迟；无法 live A/B 时用旧归档数据 + 明确限制，不能伪造等价证明。

---

## N4. 产品化、兼容、运维与文档：补齐旧版全部优势

- [ ] **N4-1 运维工具链对齐并超过旧版**
  - 实现/验证 `scripts/deploy.sh`、`scripts/rollback.sh`、`scripts/rollback-drill.sh`、`scripts/soak-preflight.sh`、`scripts/soak-verdict.py`（独立实现、不 import 治理器判定、自带 --self-test）、`scripts/bench-ab.py`/shadow 对照（核心逻辑离线可跑）、`scripts/check-doc-truth.sh`、`scripts/check-public-hygiene.sh`（新已有则补强）、`scripts/check-gate-lines.sh` 等价物。
  - 新工具必须有 dry-run/预检/回滚/失败停止；禁止 root helper/写越过模块 ABI。
- [ ] **N4-2 CLI/配置兼容收口**
  - 对 `docs/cli-compat.md` 每项做接受度评审：低风险缺口补齐（旧常用读形状、别名、状态输出、服务命令）；不可兼容项提供迁移脚本/明确检测错误/文档；用自动化契约测试锁住旧脚本常用路径。
  - 验证旧 `/etc/sv.conf` 全键迁移、retired key 告警、dry-run 零写、不覆盖用户新配置、原子写与失败恢复。
- [ ] **N4-3 打包/发布工程**
  - Debian/RPM/Arch 模板、DKMS `source.sha256`、systemd/udev/sysusers/tmpfiles 完全一致；`check-versions.sh` 覆盖所有源；构建脚本离线/可复现；三平台包构建产物哈希/元数据/文件清单留证。
  - 正式版本号、git tag（先完成 N0-5 的 `v2.1.4` 冲突处理）、CHANGELOG/RELEASE notes、签名/校验和流程；安装包不含 evidence/scripts/tests；发布卫生检查通过。
- [ ] **N4-4 文档重构（超越旧版且清除当前债务）**
  - 把 `docs/gates.md`、`docs/test-report.md`、`docs/contract.md`、`docs/abi.md`、`docs/daemon.md`、`docs/cli.md` 顶部巨型历史横幅迁入 `docs/archive/history/`；当前文档只保留当前状态 + 指针，单一真相源。
  - 修正过期表述（如 `TASKS` 旧基线、版本叙述、未更新验证状态）；每条能力写清“已验证/未验证/决策豁免”，与代码/证据一致。
  - 补齐英文 README、完整 `man sv(1)`（随包安装）、安装/升级/回滚/迁移/Secure Boot/DKMS/troubleshooting 文档；文档真值检查与公共发布卫生门禁。
- [ ] **N4-5 最终对比报告**
  - 生成 `docs/sv-vs-legacy.md`：架构/安全/功能/测试/仿真/真机证据/运维/文档/性能逐项对照，引用新证据与旧归档证据；明确旧版独有但用户豁免项（`sv-tray`）与所有已关闭 waiver；结论由独立 verifier 复核 PASS。

---

## N5. 上游化与长期领先（超过旧版未完成的上游目标）

- [ ] **N5-1 Phase 0 完成（授权后）**：按 `docs/future/upstream/architecture-v3.md` 产出方法—调用点—执行上下文完整清单；实现并测试 DKMS 自动加载防护（已有上游独立 writer 时 fail-closed）；在受控环境复现双写者冲突与防护。
- [ ] **N5-2 上游首个系列**：单一硬件所有者 + 安全只读遥测/hwmon/thermal（后续 coarse `platform_profile`），不携带完整六状态策略机；保持 DKMS 精细控制为可选后端；提交上游并记录 review 过程（需用户单独授权；未授权时标 BLOCKED）。
- [ ] **N5-3 上游遗留跟踪**：把 `thermal_zone` 生命周期等内核风险转成上游可接受方案/补丁或明确长期降级边界；持续跟踪新内核 API/ABI 兼容并回归测试。
- [ ] **N5-4 持续验证机制**：将 24 h/长稳/真机矩阵/包升级/回滚做成可重复、可审计的发布前 checklist 与证据脚本，确保后续版本不退回旧 waivers。

---

## 任务关闭记录模板（每项/每 Gate 必须附）

```text
Task/Gate:
Baseline (HEAD/version/date):
Authorized by (用户授权/停止线/回滚):
Commands + raw output path + sha256:
Independent verifier (context/verdict/commit):
Unverified/waiver remaining (must be none unless explicitly user-waived):
Docs/evidence updated:
```
