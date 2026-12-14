# 内核 `platform_profile` 落地后的共存计划（2026-12-14）

> **状态：P0 sv 侧完成（2026-12-14）；r245 直接写 7/7 PASS、0-VM suspend PASS；
> PPD 0.30 后端与 v5 choices 不兼容（probe 要 `balanced` + `performance`，见
> `ec/evidence/r245-ppd-backend.md`）；P1 未做。**
> 证据：`ec/evidence/r244-platform-profile-collision/r244-platform-profile-collision.md`、
> `ec/evidence/r245-direct-thrash.md`、`ec/evidence/r245-suspend-0vm.md`。
> 控制律（风扇设定点/PI/gate/bleed/PL 包络/trust）不动。
> 本文件只回答三件事：合并后会变什么、现在能先做什么、什么必须等。
> **执行任务仍以 `/root/sv1/tasks/TASKS.md`（`mint/sv-tasks`）为准**；本文是跨轮次的计划底稿。

## 0. 一句话

v5 只提供 `cool` / `quiet` / `performance` 三个策略档，写 `SEFM`/`SEPL`，**不碰 `_FSL`**；
`sv` 继续做主动治理：风扇仍归 `sv`，PL 靠 `CEFM`/`EPLE` 漂移检测 + 有界重断言串行化。
合并后要补的不是控制律，而是**观测、真实对撞实验、文档措辞**。

## 1. 上游状态：四个阶段不要混

| 阶段 | 状态（2026-12-14） | 依据 |
|---|---|---|
| 补丁提交 | **完成** 2026-12-03（v5，2 补丁，非 RFC） | lore / Patchwork series `1230365` |
| 测试者验证 | **完成** 2026-12-04（我们的 `Tested-by:` + 数据更正） | `mint/panasonic-cf-sv1-upstream` |
| 维护者接受 | **未**（两个补丁仍 `new`） | Patchwork |
| 主线合并 | **未**（`pdx86/for-next`、`review-ilpo-next` 均无 `CFSV1`/`platform_profile`） | 2026-12-14 核对 |
| 发行版内核 | **未**（本机 7.3.4 无该 ABI） | `/sys/firmware/acpi/platform_profile*` 不存在 |

- 7.5 合并窗口 ≈ **12-07 → 12-21**；赶不上则下一次 7.6（约 2027-02），发行版更晚。
- **不要提前**把 README/工作簿标成“已合并”。合并后记录 merge commit 与首个包含它的内核版本，
  再关 issue #2、归档 2/2 补丁与测试报告。

## 2. 合并后新增什么（已核对 v5 补丁与本机 PPD 0.30）

| 项 | 行为 |
|---|---|
| ABI | 出现 `/sys/firmware/acpi/platform_profile*`；7.3.4 内核另有 `/sys/class/platform-profile/` 类（当前为空） |
| choices（CF-SV1-2） | `cool` / `quiet` / `performance`（复用 `quirk_cf_sr4`） |
| 驱动写什么 | 只写 `SEFM` / `SEPL`；**不写 `_FSL`**，提交信息明确“非零 `_FSL` 掩蔽 profile 变化” |
| resume | 驱动没有 resume 回调；7.3.4 的 `platform_profile_ops` 也没有 resume 钩子 → 唤醒后仍由固件重推导，`sv` 照旧重贴 |
| `profile_get` | 读 EC 的 `CEFM` + `EPLE`；映射不上的组合报告 `custom`（本机对应 passive + unlocked） |
| 功率语义 | `performance` = 解锁 TDP（补丁实测约 26 W）；`cool`/`quiet` = 锁定（约 10 W） |

PPD 0.30 本机在跑（`CpuDriver: intel_pstate`，当前 `PlatformDriver: placeholder`）。核对其二进制映射：

| PPD 档位 | SV1 profile | 后果 |
|---|---|---|
| `balanced` | `cool` | 恰好等于 `sv` 的 durable pin，通常**无漂移** |
| `power-saver` | `quiet` | 一次 `CEFM` 漂移 → 下一 tick 重新 pin 回 cool |
| `performance` | `performance` | `SEFM(0)` + `SEPL(0)`，PL 解锁窗口（`sv` 同拍重断言） |

因此“PPD 只写 performance、其余 emulated”的担心不成立：**若 PPD 启用该后端，三档都会真写**。
**2026-12-14 实测修正**：本机 PPD 0.30 在此 choices（`cool/quiet/performance`）下 probe 未通过——
源码要求 choices 同时含 `balanced` 和 `performance`（`verify_acpi_platform_profile_choices()`），
否则 `DEFER`；`cool`/`quiet` 只是读取映射。`PlatformDriver` 仍是 `placeholder`，三档都没有写
`SEFM`/`SEPL`；真实外部写由直接 sysfs 写验证。
PPD 同时还写 EPP
（intel_pstate）；`no_turbo` 是否由 PPD 写**未证实**（`tuned` 会写），对撞实验里单独观测，不预设。

## 3. 现有机制接不接得住

- **风扇：安全。** `_FSL≠0` 时 EC 忽略曲线重写；v5 不碰 `_FSL`。
- **曲线：接得住。** `CEFM` 变化 → 当拍 pin 回 `CEFM=0` 并 reconcile。
- **PL：接得住。** `EPLE` 变化 → 同一拍重断言；own-pair 记账防止把自己的写误判成外部写。
- **精度口径（重要）：** 不要写“5 秒恢复”。准确说法是三层：

  | 指标 | 承诺 |
  |---|---|
  | 发现外部变化 | 正常轮询下 ≤1 tick（5 s） |
  | 第一次修复尝试 | 检测到漂移的同一 tick |
  | 修复成功 | 必须由后续 EC 读回 + 功率实测确认；被拒绝时按 60 s 心跳重试，不承诺 ≤5 s |

- **真实写者已实测（2026-12-14，out-of-tree v5 on 7.3.4）。** 直接写 sysfs profile：
  `CEFM`/`EPLE` 0.11–0.12 s 可见，sv 同一 tick 重断言，读回回到 cool/PL 用 2.0 s（quiet）/
  3.6 s（performance，空载）；负载下 performance 窗口峰值 34.7 W、约 4 s。PPD 0.30 未启用
  该后端（见 §2 修正），故 PPD 三档没有产生写。`status.limits` 是 desired，不是 EC 实际；
  功率窗口以 RAPL 为准。细节见
  `ec/evidence/r244-platform-profile-collision/r244-platform-profile-collision.md`。

## 4. 已知文档缺陷（先改措辞，不改契约）

`README.md:6`、`AGENTS.md:9,66`、`systemd/README.md:105`、`docs/OWNERSHIP.md:21,96` 把
“`sv-hw` 是唯一的 EC 写者”写成绝对句；`OWNERSHIP.md §3.4` 还指向 README「安全 / fail-safe」，
但那一节并没有登记外部写者。这与 §2.5“第二写者登记”自相矛盾。

建议统一为：

> `sv-hw` 是 **SV 内部唯一**的 EC 执行器；固件、内核 `platform_profile` 驱动、PPD 是**外部写者**，
> 不受 `sv-hw` 的进程内锁保护。`sv` 通过状态观测、`_FSL` 掩蔽和有界重断言处理外部写入。

注意：改的是“系统唯一写者”的绝对措辞，不是 EC 契约，也不是允许 SV 内部再引入第二个执行器。

## 5. 工作项

### P0 — 真实对撞实验（sv 侧完成 2026-12-14；PPD 策略层未测）

前提：v5 驱动**已经在本机同款 7.3.4 上编译、加载、往返测试过**（工作簿 `REPORT.md`、
`data/driver/v5-20261204/`），不需要等新内核；缺的只是“驱动 + PPD + sv 同时跑”。

- 操作：`rmmod panasonic_laptop && insmod build/panasonic-laptop.ko`；确认
  `platform_profile_choices`；PPD 保持运行；`sv` 保持 `mode=sv`。
- 回滚：`rmmod panasonic_laptop && modprobe panasonic_laptop`。代价是实验期间暂时没有
  热键/亮度；选可控窗口，取证配置不动，记录 boot id 与时间，避免与死机二分混淆。
- 矩阵：SV × PPD 三档；AC ↔ 电池；suspend/resume；`mode=system` 回归；`_FSL` 持有/释放/重取；
  手动写 `platform_profile`。
- 指标：profile/choices/driver；PPD `ActiveProfile`；`CEFM`/`EPLE`；`_FSL`/claim；PL/`0xCA`/`0xCB`；
  EPP/`no_turbo`；RAPL 封装功率；die/skin/VR；journal 与写入时间戳（区分 PPD 请求、EC 变化、
  `sv` 检测、`sv` 写入）。
- 判据：检测 ≤1 tick；当拍尝试；成功以 EC 读回 + 功率确认；风扇不被夺；无高频重写（不拉锯）；
  记录最坏 PL 窗口；`mode=system` 交还/接管无残留。
- 产出：`ec/evidence/r244-platform-profile-collision/r244-platform-profile-collision.md` + raw
  `.jsonl`（已完成）；r245 直接写 7/7 与 0-VM suspend 证据见 `r245-direct-thrash.md`、
  `r245-suspend-0vm.md`；`OWNERSHIP.md §5` 已回填。

### P1 — 观测与文档（实验之后，按实测结果取舍）

- `sv doctor` 只读检查：ABI 是否存在、新旧路径、choices、驱动名、PPD 状态；**不得写 profile/EC**。
- `sv status` 三层展示：OS 请求（PPD）/ EC 策略（`CEFM`/`EPLE`）/ SV 执行（`_FSL`、claim、PL、功率、温度）。
- soak：schema 版本化，记录 ABI 存在与否 + 漂移次数（字段等实验结论再定）。
- 认证矩阵：增加“带 ABI + PPD”场景；旧内核认证不覆盖新内核；死机二分时内核版本是独立变量。
- 文档：`OWNERSHIP.md §1` 的“已识别、未发生”改成“已落地（kernel x.y）”；README/PLATFORMS 增
  “内核带 ABI 时会发生什么”；发版时写清“控制律未改；与 PPD 共存方式”。

### P2 — 可选

- 新旧 sysfs 同时探测（`/sys/class/platform-profile/*` + legacy）。
- `POLLPRI` 只作为**加速器**：它只能捕获经内核 sysfs 的变化；`sv` 自己的直写、固件改动不会触发，
  轮询仍是 truth。
- “合作模式”研究（用 `platform_profile` 表达 durable 策略）：不做默认；无锁、会被 PPD 覆盖、
  丢掉自定义 PL 与连续风扇。
- 让位：保留现有 `mode=system` 作为显式降级，不自动进入。
- 上游：不另起竞争系列；合并后如确有细粒度风扇/PL 缺口，再单独提。

## 6. 不做

- 不改控制律；不因合并改 DMI 条目（2/2 已进内核）。
- 不删 `acpi_call`，不放弃 `_FSL`。
- 不在实验前大改 `doctor`/`status`/soak。
- 不把 `platform_profile` 当实际状态：`cool` ≠ 风扇低速，`quiet` ≠ 某个 RPM，
  `performance` ≠ 持续瓦数，`custom` ≠ 驱动错误。

## 6.5 认证矩阵：带 ABI + PPD（r246 登记）

- 旧内核（无 ABI）的认证不覆盖带 `platform_profile` ABI 的新内核；内核版本是独立变量。
  窗口证据要带 ABI 是否存在与 `ppd_backend`（soak schema 2）。
- 当前 in-tree 未合并；r244/r245 是 7.3.4 上的 out-of-tree 对撞实验，**不是认证**。
- PPD 0.30 与 v5 choices 不兼容（probe 要 `balanced` + `performance`），直接 sysfs 写是当前
  唯一外部路径；sv 的反应由 r244/r245 的直接写覆盖。
- 合并后用 in-tree 驱动复跑外部写、`_FSL` 边界、`mode=system`、AC↔电池与 suspend；在补完
  认证窗口前**不写“已合并/认证通过”**。

## 7. 顺序

1. **现在**：P0 实验（同一内核 + v5 模块）；同时可修 §4 的措辞（便宜、无风险）。
2. **实验后**：按结果做 P1 观测/文档；再决定是否需要 `POLLPRI` 或 soak 字段。
3. **合并/发行版**：用 in-tree 驱动复跑核心场景；记录版本；关 issue #2；归档工作簿。
4. **认证**：仍等死机原因定性；合并不改变这个结论。

## 8. 评审取舍（2026-12-14）

采纳：EPP 纳入观测；≤5 s 拆成“检测/尝试/成功”；文档“单 EC 写者”措辞；“mode=system”已是完整状态机；
PPD 0.30 映射；新旧 sysfs；`rmmod/insmod` 的回滚窗口。

保留：EC 事务本身由内核 ACPI EC 驱动串行化，**不是硬件级竞态**；交错在策略序列层，靠重断言收敛。
`no_turbo` 是否由 PPD 写未证实。`custom` 在本驱动里是 passive + unlocked 的映射结果，不是多驱动错误。

## 9. 参考

- v5 线程：`20261203085856.1005881-1-alexyeo362@gmail.com`；Patchwork series `1230365`。
- 工作簿：`mint/panasonic-cf-sv1-upstream`（`REPORT.md`、`data/driver/v5-20261204/`、issue #2）。
- 本仓：`docs/OWNERSHIP.md` §1–§5、`crates/sv-core/src/curve.rs`（漂移/own-pair）、
  `crates/sv-core/src/engine.rs`（`firmware_step` / `reassert_step`）、`docs/archive/BENCHMARK.md §9`。
- 本机：PPD 0.30（`/usr/libexec/power-profiles-daemon`）；7.3.4 的 `/sys/class/platform-profile/`
  已存在但为空；legacy ABI 不存在。
