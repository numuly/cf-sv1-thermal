# 2027-01-02 — F-002：intent / manual-fan marker 统一有界安全读取（离线安全修复）

> 状态：离线实现与门禁通过；**未真机验证、未写真实 `/var/lib/sv` 或 `/run/sv-sentinel`、未加载模块、未启停服务、未部署、未 push、尚无独立 L2 verifier 复核**。仅处理审计发现 F-002（Should fix）；不重做 F-001，不改温度/控制/阈值/ABI、systemd/tmpfiles/目录权限/打包布局，不新增依赖（std-only，`Cargo.lock` 仍仅 `sv`），不改 `tasks/TASKS.md`。

## 问题与范围

- 旧实现对 `/var/lib/sv/{tier,mode,turbo}` 与 `/run/sv-sentinel/manual-fan` 先 `exists()` 再 `read()`，存在 symlink 跟随/竞态、FIFO 阻塞、超大文件无界读取、非 UTF-8 失败处理不一致，以及 `classify_*` 错误输出回显无界原始内容的问题。
- 本轮为所有 intent（tier/mode/turbo）与 manual-fan marker 读取提供统一安全实现，并覆盖 daemon、启动 precheck/doctor、CLI、menu 全部读取入口；state/config/sysfs/proc 读取保持现状（范围外）。

## 统一安全读取（`userspace/src/backend.rs`）

- 上限常量：`MAX_INTENT_BYTES = 64`（tier/mode/turbo 合法值/换行远小于此）、`MAX_MARKER_BYTES = 256`（`boottime=`/`boot_id=`(36 字符)/`speed=` 与换行足够且留余量）；错误串上限 `MAX_ERROR_CHARS = 160`（ASCII）。
- 新增 `BoundedRead { Missing, Value(String), Invalid(String) }` 与 `read_bounded_regular(path, max_bytes)`：
  - read-only 打开并带 `O_NOFOLLOW | O_NONBLOCK`（Linux asm-generic/x86_64 值 `0o400000`/`0o4000`，std-only 常量，不引入 crate；不阻塞 FIFO、不跟随最终 symlink）。
  - 打开后用 fd 的 `metadata()`（fstat）校验必须为普通文件；目录/FIFO/设备等特殊文件全部拒绝；symlink（含 →普通文件、→`/dev/zero`、悬空、环）由 `O_NOFOLLOW` 拒绝为 Invalid。
  - 用 `Read::take(max_bytes + 1)` 最多读取 `max+1` 字节；超过上限拒绝为 too large，不保留/不输出内容；严格 UTF-8 解码，非 UTF-8 拒绝且错误不含字节内容。
  - ENOENT/NotFound → `Missing`；其它错误（权限、symlink、非普通文件、过大、非 UTF-8、IO）→ `Invalid(bounded_reason)`，仅含路径/原因/长度类信息（≤160 ASCII），不含原始文件内容。
- `Backend` trait 新增默认 `read_bounded(path, max_bytes)`（内存类 Mock 按相同上限/缺失语义）与 `exists_no_follow(path)`（Mock 默认委托 `exists`）；`FsBackend` 覆盖为真实 `read_bounded_regular` 与 `symlink_metadata` 存在性检查；原 `Backend::read` 保留用于 sysfs/proc/config/state。
- `intent.rs`：`PolicyRead::from_bounded` 转换安全读取结果；`PolicyRead::from_path` 直接走 `read_bounded_regular(..., MAX_INTENT_BYTES)`（单次 open，无 `exists()`+read 竞态）；`classify_tier/mode/turbo` 非法值错误改为有界 `invalid value (len=N, preview="...")`（预览最多 24 个 ASCII，控制字符替换为 `?`，不放大输出），保留 `intent/mode/turbo file invalid` 前缀与保守值（tier balanced / mode system / turbo off）；`Invalid(reason)` 包装与 `ManualFan::warning` 均按 `bounded_reason` 截断/清理。

## 入口覆盖

- `intent.rs`：`PolicyRead::from_path` 使用统一安全读取。
- 启动 precheck / doctor（`cli.rs` `intent_files_healthy`）：intent 安全读取；Missing 视为 healthy/continue；symlink/FIFO/目录/设备/oversize/非 UTF-8/不可读 → unhealthy(false)，不阻塞、不读内容。`cmd_doctor(unit_precheck=true)` 保持既有 ABI 语义（仅按 `module_loaded && hwmon.is_some()` 判定 precheck 通过；intent 检查仍被评估但完整 doctor 才影响 healthy/exit）；`daemon_precheck`（main 启动路径）不因恶意 intent 卡死。
- daemon（`daemon.rs`）：`read_policy`（intent 64）与 `read_manual_fan`（marker 256）改安全读取；policy 非法按既有保守语义并产生有界 `policy_errors`；marker Missing → Inactive；marker symlink/FIFO/oversize/非 UTF-8/不可读 → `ManualFan::Invalid(bounded)`，产生有界 `manual-fan marker invalid` warning，绝不当 Active 或合法速度控制；合法 marker/时钟/速度语义不变。
- CLI（`cli.rs`）：`read_policy_file`、`read_manual_fan` 及 `eval_policy`/`fan-profile`/policy/overview/tier/mode/turbo 读取统一走安全读取；marker 读取错误 → Invalid(bounded) 而非静默 Inactive；`pl/fan-profile/preset` 的 `marker_present`/`marker_cleared` 使用 `exists_no_follow`，不跟随 symlink；合法读写/删除/创建 marker 与 intent（含 CLI 写 intent、迁移、dry-run 零写）保持既有行为。
- menu（`menu.rs`）：`read_policy_value` 与 marker 读取走安全读取；坏文件不阻塞、不输出无界内容（`manual_fan=invalid:{bounded reason}`）；其他逻辑不变。
- 上述 intent/marker 读取路径不再先 `backend.exists(path)`，消除 symlink 竞态/TOCTOU。

## 测试清单（全部离线、确定性、不碰系统路径）

新增 `userspace/tests/f002_safe_read.rs`（10 项，测试内使用临时目录 + 自建 EntryBackend 仅在临时目录真实执行安全读取，其余 sysfs/proc/config/state 在内存夹具；不触真实 `/var/lib/sv`、`/run/sv-sentinel`、sysfs 或服务）：

1. `f002_safe_read_rejects_symlinks_without_following`：symlink→合法 intent 目标/`/dev/zero`/悬空/环全部 Invalid，不读目标内容，错误 ASCII 有界且不含目标内容；`exists_no_follow` 不跟随。
2. `f002_safe_read_fifo_nonblocking_and_non_regular`：无写者 FIFO 经工作线程 + 2 s `recv_timeout` 验证立即返回 Invalid（`read_bounded_regular` 与 `PolicyRead::from_path` 均不挂起）；目录、`/dev/null` 字符设备 Invalid；缺失 → Missing。
3. `f002_safe_read_bounds_utf8_and_error_size`：intent 64 字节可读 / 65 拒绝 too large；marker 256 可读 / 257 拒绝；10 KiB 输入错误串有界且不回显内容；非 UTF-8 拒绝且错误不含字节、不 panic；合法带空白/换行 intent 仍解析为 Value。
4. `f002_intent_classify_and_policy_read_errors_bounded`：`classify_tier/mode/turbo` 对 60 个 ESC、超长/控制字符 payload 与超长 `PolicyRead::Invalid` reason 保持保守值、正确前缀、`len() <= 200` 且不回显完整重复 payload；`ManualFan::warning` 有界；合法 marker truth table 回归。
5. `f002_cli_policy_marker_symlink_fifo_oversize_non_utf8_bounded`：CLI `policy`/`fan-profile` 对 symlink/FIFO/oversize/非 UTF-8 marker 返回 `invalid` + 有界 warning（不进入 active、不泄露 `speed=73`），缺失仍 inactive；`pl --clear --dry-run/真实` 的 `marker_present`/`marker_cleared` 不跟随 symlink 且只删除 symlink 本身、目标文件内容不变；FIFO 经工作线程超时保护不阻塞。
6. `f002_cli_tier_symlink_fifo_oversize_non_utf8_fail_closed_bounded`：CLI `tier` 读对 symlink/FIFO/oversize/非 UTF-8 intent fail-closed exit2、错误有界且不含目标值；FIFO 不阻塞。
7. `f002_cli_doctor_and_precheck_intent_safety`：doctor 全量对 symlink/FIFO/oversize/非 UTF-8 intent 返回 exit1 且 `checks.intent=false`、无目标内容；缺文件 healthy；`daemon_precheck` 保持 unit-precheck 语义，快速返回 Ok、不阻塞、不回显目标内容（FIFO 工作线程 2 s 超时保护）。
8. `f002_menu_read_view_safe_marker_and_intents_bounded`：menu `read_view` 合法 marker 仍 `active:61`；symlink/FIFO/oversize/非 UTF-8 marker → `invalid:` 有界，不进入 active；symlink intent 产生有界 `policy_errors` 且不回显目标值；缺失 → inactive。
9. `f002_daemon_marker_symlink_fifo_oversize_non_utf8_not_active`：daemon `start`+`tick` 对 symlink→active marker（speed=73）/FIFO/oversize/非 UTF-8 marker 均 `ManualFan::Invalid`、`last_error` 有界、state `fan != manual:73`、无 `pwm1=73` 写入、不读 symlink 目标；FIFO 经工作线程 2 s 超时保护不阻塞。
10. `f002_daemon_policy_symlinks_conservative_and_bounded`：symlink tier/turbo → policy_errors 有界且不含目标内容、effective_tier=balanced、no_turbo=1 且无 `no_turbo=0` 写入；symlink mode→"sv" 按保守 system 交还 firmware 且 policy_errors 有界；合法 tier/mode/turbo 仍 managed 回归。

既有合法行为（合法 intent 写读、合法 marker Active、缺文件 Missing/Inactive、CLI 写 intent/marker/迁移/递增、dry-run 零写等）由既有测试继续覆盖；全量 `cargo test --offline --locked` 0 failed（361 passed，新增 10 项）。

## 门禁静态兼容与 m4 allowlist 最小变更（`scripts/m4-offline-check.sh`）

std 无 mkfifo，真实 FIFO 测试在专用文件 `userspace/tests/f002_safe_read.rs` 仅用最小 FFI 声明与两行调用；`scripts/m4-offline-check.sh` 仅新增一条针对该文件两行形态的 allowlist（当前第 151 行），未放宽其他规则，kernel 哈希常量未改：

```
    | grep -vE '^.*/userspace/tests/f002_safe_read\.rs:[0-9]+:(unsafe extern "C" \{|[[:space:]]*let rc = unsafe \{ mkfifo\(c\.as_ptr\(\), 0o600\) \};)$'; then
```

- 对应 `userspace/tests/f002_safe_read.rs` 实际两行：`unsafe extern "C" {` 与 `    let rc = unsafe { mkfifo(c.as_ptr(), 0o600) };`。
- 失败提示与 echo 文案仅补充 f002 test/FFI 说明；新增源码/测试/注释未含 `libc`/`socket(`/`python`/`bash`/`Command::new`/`/proc/acpi`/EPP 等 m4 禁止 token；`unsafe` 字样仅出现在上述两行。
- kernel 哈希：`panasonic-ec.c=49e56c56a90ddbd49ed80142df73ad44af4b885be4ac7ec190d548ca2e6e3bf5`、`panasonic-ec-core.h=9a65d0187357c6ce3c38b1d1f74b5016d9a5c95c142e5003483eedf4e8dbf1cb`（与 F-001 后一致，未改 kernel）；m3/m4 末行均 `OK`。

## 并发工作区与实际 parent

- 任务基线 `621b5e5ff45b31e5113e6b4ef93ab65f64dbed26`（F-001，仍为祖先）；本轮开始时实际 HEAD `84ded25`（F-004），期间并发合入 F-005 `0e8f93e`、F-006 `d42695e`、F-007 `27e7ef2`、PKG item1 `c2b0a78`、PKG item2 `45f9b8f`。
- 创建本 F-002 commit 时实际 parent 以 `git show --name-status`/证据 `f002-git-check.txt` 记录为准（准备提交时观察 HEAD 为 `45f9b8fade496d33aa771390fb81768f0240e926`）；本 commit 仅显式 `git add` F-002 文件，未修改/回退/stash/提交任何 F-003–F-007/PKG 文件，不 amend/rebase/reset/push，不改 `tasks/TASKS.md`。

## 证据与验证

- 离线门禁：`cargo fmt --check`（exit0）、`cargo test --offline --locked`（361 passed, 0 failed；新增 10 项见上）、`cargo clippy --offline --locked --all-targets -- -D warnings`（exit0）、`cargo build --offline --locked --release`（exit0）、`bash scripts/m3-offline-check.sh`（末行 `M3 OFFLINE CHECK: OK`）、`bash scripts/m4-offline-check.sh`（末行 `M4 OFFLINE CHECK: OK`）、`git diff --check`（exit0）。
- 证据：`ec/evidence/security-2027-01-02/f002-{precheck,gates,cargo-test,git-check,notes}.txt`（git ignored，不提交）。

## 未验证项与边界

- 未真机验证：未读/写真实 `/var/lib/sv/{tier,mode,turbo}` 或 `/run/sv-sentinel/manual-fan`，未写 EC/sysfs，未加载模块、未启停服务、未部署、未 push；无真实 symlink/FIFO/权限拒绝（EACCES/EPERM）故障注入实测（错误映射的权限分支由代码路径与有界格式化覆盖，未做 root/非 root 真机权限测试）。
- 尚无独立 L2 verifier 复核；不宣称真机通过、verifier PASS 或关闭任何历史 waivers。
- 边界保持：未重做 F-001；不改 state/config/proc 的安全读取；不改目录权限/tmpfiles/systemd/打包布局；不改温度/控制/阈值/ABI；不改 `CF-SV1 Thermal old/`、历史证据、`/root/sv1/**`、旧任务账本。
