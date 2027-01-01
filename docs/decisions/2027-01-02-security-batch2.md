# 2027-01-02 — security 批次 2：mode 意图 root-only 文件系统边界与文档/小代码一致性

> 状态：离线实现、离线测试/门禁通过；**fix1（独立 verifier 对批次 2 FAIL 的修复轮）已完成**：AC1 legacy 迁移 TOCTOU 改为先隔离后校验，AC2 cold-boot/`no_turbo` 文档状态统一，另修复 m4 静态检查 SIGPIPE 非阻塞项；**未真机安装/升级/启停服务**、未读写真实 `/etc`/`/var`/`/run`/EC/sysfs、未部署、未 push；**尚无独立 L2 verifier 复核**（本记录不宣称真机 PASS 或 verifier PASS）。基线 commit `e83afe88378f854421995cac9728fbbd742fbd13`；fix1 前 HEAD `134ddd1f1a7bad924453e32f1e68f5af4341d734`。不改 kernel、`tasks/TASKS.md`、`docs/authorization.md`、`design.md`、`CF-SV1 Thermal old/**`、旧证据/旧包/旧仓库；不引入新依赖（std-only，`Cargo.lock` 仅 `sv`）；无新 IPC/socket/第二 EC 写者；版本保持 `2.1.4`/`REVISION=1`；不放宽安全阈值/ABS/HARD/PL/曲线/心跳。

## 1. 问题与核心决定

旧实现把 mode 意图放在 `/var/lib/sv/mode`（`0664 root:sv-ctl`，目录 2775 `sv:sv-ctl`），`sv-ctl` 组用户可写/替换/删除该文件，绕过 CLI 的 root-only `firmware/mode` config-first 约定。本轮把边界提升到文件系统/服务层：

- **canonical root-only 路径 `/etc/sv/mode`**：`/etc/sv` 保持 `0755 root:root`；`/etc/sv/mode` 为 `0644 root:root`（至少 root 所有且 group/other 不可写）。`sv` daemon 以 `sv:sv` 运行，在 `ProtectSystem=strict` 下只读 `/etc/sv/mode` 与 `/etc/sv/config.toml`；`/etc/sv/mode` **不在** `ReadWritePaths=/run/sv /var/lib/sv` 中。`sv-ctl` 组用户不可追加/覆盖/替换/删除/重命名 `/etc/sv/mode`，也不可在 `/etc/sv` 创建/rename/删除任何文件（目录不属于 group）。
- **`/var/lib/sv/{tier,turbo}` 与 `/run/sv-sentinel/manual-fan` 保持既有权限/行为**：目录 `2775 sv:sv-ctl`，组用户可写 `tier`/`turbo`（`0664`）与 manual-fan marker；daemon 仍是唯一 EC 写者。
- **legacy `/var/lib/sv/mode` 关闭**：`userspace` 所有 mode 读取/写入（daemon/CLI/menu/doctor）只用 `Paths.mode_file`（新 `/etc/sv/mode`），**绝不回退读取 legacy**；即使 legacy 存在且内容合法也忽略。缺失/非法/symlink/非普通文件/超大/不可读继续保守 `System`（firmware handback），保留 F-002 有界/no-follow 读取语义（`O_NOFOLLOW|O_NONBLOCK`+fstat，小 symlink/目录/FIFO 不阻塞）。
- **root CLI 落点与权限**：`Backend` 增加 `write_atomic_with_mode`（默认回退 `write_atomic`，Mock 测试仍记录写入；`FsBackend` 以指定 mode 原子写）；`firmware/mode` 与 `restore` 写 mode 意图使用 `0o644`，`tier/turbo` 保持 `0o664`。CLI 仍严格 config-first，非 root 因 config 写失败 exit3 且不产生新/旧 mode 意图；dry-run 零写。

## 2. 打包迁移信任策略与不丢失设置

Debian `postinst.in`、RPM `%post`、Arch `install_or_upgrade_dkms` 采用同一逻辑（分别渲染到 `packaging/rpm/sv.spec`、`packaging/arch/sv.install`）：

- **新装（Deb fresh / RPM `$1=1` / Arch `post_install`）**：支持硬件（DMI `CFSV1*`）+ `AUTO_ENABLE_CLOSED_LOOP=yes` 时，仅当 `/etc/sv/mode` 不存在且 `/etc/sv` 合规（非 symlink、目录、root uid 0、group/other 写位为 0）才在 `/etc/sv` 内以 `mktemp -- /etc/sv/.sv-mode.XXXXXX` 创建不可预测临时文件，`chmod 0600` 后写入 `sv\n`，`chown root:root` + `chmod 0644`，再 `ln` 无替换发布；失败清理临时并 warn、不覆盖、不跟随 symlink/非普通文件。已有 `/etc/sv/mode` 普通文件保留；若为 symlink/非普通文件拒绝覆盖并 `mode_ok=0`（enabled 仍按既有约定继续，rc0 + `reboot required`）。不再 `chown sv:sv-ctl`/`chmod 0664`，不再写 legacy `/var/lib/sv/mode`。
- **升级**：不创建默认 mode；保留已有 canonical（任意内容）；不自动 preset/enable/start/stop（既有升级语义不变）。
- **legacy `/var/lib/sv/mode` 迁移/清理（fresh + upgrade 幂等；fix1 起先隔离后校验）**：
  - **fix1 威胁模型**：旧路径位于组可写目录 `/var/lib/sv`（`2775 sv:sv-ctl`），原实现 `stat`/`cat` 检查后 `rm`/迁移，`sv-ctl` 组用户可在检查与读取间替换文件（TOCTOU），使可信判定与内容读取分离。fix1 先把 legacy 目录项原子移入 root-only 隔离目录，再仅对固定隔离对象检查/读取，消除“检查后再按路径读组可写目录项”。
  - **`/var/lib` 前提校验**：仅当 `/var/lib` 为 root（uid 0）所有、非 symlink 的真实目录、group/other 写位清零（`mode & 0022 == 0`）、`/var/lib/sv` 为非 symlink 目录且与 `/var/lib` 同设备时才隔离；否则 warn、不 move/不 stat/不 cat 读取 legacy、保留 legacy（daemon 已忽略 legacy，fail-closed）。
  - **隔离目录**：`mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX`，`chmod 0700` + `chown root:root`；`mktemp`/`chmod`/`chown` 失败时 warn、尽力 `rmdir` 空目录、保留 legacy、不迁移。
  - **原子隔离**：`mv -T -- /var/lib/sv/mode "$ml_qdir/mode"`；失败时若 legacy 仍在则 warn 保留 legacy，尽力 `rmdir` 空隔离目录。移动后只对 `$ml_qfile`（固定隔离对象）做 `stat`（uid/权限/size ≤64）与 `cat --` 内容读取；源码/渲染脚本中不得再出现对 `$ml_legacy` 的 `stat`/`cat`/`head`/`dd`（m4 静态负向规则检查）。
  - **symlink**：隔离后为 symlink 时绝不跟随；`rm -f`（不跟随）移除隔离 symlink + warn；若 canonical 已存在则仅提示保留 canonical，不迁移。
  - **目录/FIFO/其他非普通文件**：隔离后不读取、不递归删除；用 `mv -T -n` 还原回 `/var/lib/sv/mode` 并 warn；若还原目标已存在导致无法还原，warn 并明确打印保留的隔离路径（不静默丢设置；这是唯一允许遗留隔离目录的路径）。
  - **canonical 已存在（含 symlink）**：不读取 quarantined 文件内容，直接 `rm -f` 丢弃并清理隔离目录。
  - **普通文件信任判定**：仅当隔离对象为普通文件、owner uid = 0、`mode & 0022 == 0`、大小 ≤64、内容去尾部换行后严格为 `sv` 或 `system` 时可信；以同一安全 staging 原子发布为 `0644 root:root`（内容规范化为单换行）。不可信（含旧安装常见 `0664 root:sv-ctl` 组可写、非法/未知内容、非 root owner、读失败）一律不提升，warn 原因后丢弃隔离文件并清理隔离目录。
  - **失败不丢可信设置/无部分文件**：可信但 `/etc/sv` 不合规或 `mode_stage_publish` 失败（含 chown/chmod/mktemp 失败）时无部分 `/etc/sv/mode`，隔离文件还原到 legacy 供后续安装/升级重试并 warn；发布返回“canonical 已出现”时保留 canonical、丢弃隔离 legacy；成功发布后丢弃隔离 legacy 并清理隔离目录。正常/失败路径（除还原被目标占用阻塞外）不遗留隔离目录；重复运行幂等。
  - **不丢失设置**：`sv firmware/mode` 写 config 时已同步 root-owned `/etc/sv/config.toml` 的 `firmware_handback`（`0644 root:root`）。可信 legacy 迁移到 `/etc/sv/mode`；不可信 legacy 不移交时，有效设置由受信 config 默认决定，不会信任组用户可写内容。迁移/清理失败均明确 stderr warning。
  - 旧实现（fix1 前）的 check-then-read 描述已废弃并由上列实现替代；仅保留为修复轮背景。
- **卸载**：Deb purge、RPM `%postun $1=0`、Arch `post_remove` 增加 `rm -f /etc/sv/mode || fail`（失败 fail）；Deb remove（非 purge）保留 `/etc/sv/mode`（类似 config）；既有 legacy `/var/lib/sv/{tier,mode,turbo}` purge 清理、`/etc/sv` 非空保留/空 `rmdir` 语义保留。

## 3. 文档/小代码一致性修复（不改安全语义）

- **ExecStartPre 历史文本**：`docs/daemon.md` 的 P6-UPGRADE Phase 1 段落（及 `docs/cli.md`/`docs/contract.md`/`docs/abi.md`/`docs/test-report.md` 同类历史段落）标注为**历史临时方案，已被 FIX2 superseded**；当前 `systemd/sv.service` **无 `ExecStartPre`**，precheck 在 `/usr/bin/sv daemon` 主进程内执行，配合 `RestartPreventExitStatus=2`；详见 `docs/decisions/2026-12-24-p6-upgrade-fix2.md`。unit 文件未改。
- **cold-boot/`no_turbo` 时序**：M6D 真机 56 cold boot 关闭结论仅属**旧版本历史（`0.1.0-2`/0.2.0 时代）**；**当前 2.1.4 发布包与 udev 规则的 cold-boot `no_turbo`（及 EPP）时序 UNVERIFIED，不计为已关闭 waiver**（`docs/daemon.md`、`docs/test-report.md`、`docs/gates.md`、`packaging/README.md`、`systemd/70-panasonic-ec.rules` 注释统一；udev 规则匹配/动作/权限未改）。**fix1（AC2）统一**：补齐 `docs/cli.md`（顶部批次 2 状态含当前 2.1.4 cold-boot UNVERIFIED 声明；历史状态边界块与 §7 保留历史已验证/未验证条目均改为“M6D 仅旧版本历史（`0.1.0-2`/0.2.0 时代）；当前 2.1.4 发布包/udev（含 `no_turbo`/EPP）cold-boot 时序 UNVERIFIED，不计为已关闭 waiver”，历史原文保留）、`docs/upstream.md`（M6C/M6D 事实段、M4-6 历史快照、§4 冷启动/重启后 udev/`no_turbo` 时序缺口、M2/M3 完整通过段统一）、`docs/abi.md`、`docs/contract.md`、`docs/test-report.md`、`docs/daemon.md`、`docs/gates.md`、`docs/refactor-plan.md` 同类表述；所有历史时点仍标注为历史，不把旧 M6D 结论当作当前 2.1.4 已验证或已关闭 waiver。
- **manual tier + battery Turbo**：按 `userspace/src/policy.rs` 与既有测试，非手动 tier 在电池拒绝 Turbo（`allow=false`）；**manual tier + 电池允许 Turbo**（仍受 TurboGuard 温度/故障 guard 与 deny 约束）；AC 状态未知 `None` 总拒绝；mode invalid/sensor missing 总拒绝。仅修正 `docs/daemon.md` §3.2 描述，不改 `policy.rs`/测试。
- **`release_bleed_centi_pct` 与 `rate_pct`**：`release_bleed_centi_pct`（0..=10000，默认 500 = 5%/tick）是 legacy 独立的 release bleed 速率；`fan_duty` 在 deadband 负误差（低于目标）路径以 `ceil(value/100)` duty-%/tick 下降，**不经 `rate_pct` clamp**；`rate_pct` 仅约束 PI 控制路径 `delta.clamp(-rate, rate)`。因此配置允许单拍 release 下降超过 `rate_pct` 属既有 legacy 语义；需与 rate 对齐的用户可自行配置 `release_bleed_centi_pct <= rate_pct*100`，若要改变行为需另立安全评审。评估结论：**仅文档说明**，不改 `config.rs` 校验上限/不加 clamp/不改默认/不改测试；记录于 `docs/daemon.md` PI/config 表、`docs/contract.md` 与本文。
- **`fan.rs` 硬线常量复用**：`fan_duty` 与 `FanController::step` 的 `92` 字面量比较改为复用 `DIE_HARD_C`（`92.0`；`DIE_HARD_C as i32`），阈值/公式/行为/测试不变。
- **WAK 文档临时文件命名**：`docs/wak-observe.md` 改为文档实际：`--out` 内 `mktemp -- "$OUT/.wakobs.XXXXXX"`，tracefs 写回使用 `${TMPDIR:-/tmp}/wakobs-kprobe.XXXXXX` 临时文件（未设置 `TMPDIR` 时默认 `/tmp`）并在成功/失败路径清理；不残留 `.wakobs.*`/`wakobs-kprobe.*`；旧 `*.tmp.*` 命名已不使用。只改文档，不改 `scripts/wak-observe.sh` / `tests/test_wak_parse.py`。

## 4. 测试与离线门禁（原始输出见 `ec/evidence/security-2027-01-02/security-b2-*` 与 fix1 `security-b2-fix1-*`）

- 新增 `userspace/tests/security_b2.rs` 6 项：默认/新路径与不变路径；FsBackend mode 0644/tier+marker 0664/owner/no temp；legacy 忽略（canonical 优先、缺失回落 config、不读 legacy）；CLI firmware 路径/dry-run 零写/config 失败零写/真实文件 0644；canonical invalid/symlink/dir/oversize/不可读 → 保守 System（CLI policy + Daemon start firmware）；UnavailableRunner 只读回归。
- `scripts/p6-permission-tests.sh`：fixture `/etc/sv/mode 0644 root:root` + `/etc/sv 0755`；sv-ctl 组对 mode append/truncate/remove/rename/symlink replace/创建/mv 全部失败；legacy 可写但被 CLI 忽略的多场景；root CLI 在私有 namespace 写 canonical 0644 root:root、无 legacy/temp。
- `scripts/p6-fresh-install-tests.sh`：新路径/权限/owner/no-temp/no-legacy；chown/chmod/mktemp/目录不合规失败可见且无部分残留；升级/fresh legacy 矩阵（可信 `sv`/`system`+换行规范化、`0664 root:sv-ctl`、bogus、非 root owner、symlink 不跟随、目录/FIFO 保留或还原、canonical 已存在不读取、迁移失败可重试/幂等）。**fix1 增量**：fake `stat`/`cat`/`mv` 记录调用并注入失败；全局断言 legacy `/var/lib/sv/mode` 从未被 `stat`/`cat` 读取（禁止 `^(stat|cat) .*/var/lib/sv/mode( |$)`）；quarantine 目录创建/`chown`/`chmod`/`mktemp`/`mv -T` 失败均保留 legacy、无部分 `/etc/sv/mode`、无隔离残留；publish（stage chown）失败从隔离还原 legacy；`/var/lib` 可写/非 root owner 不隔离不读取并保留 legacy；隔离 symlink 不跟随丢弃；FIFO（非普通）不读不删、还原；canonical 已存在不读取隔离内容；还原被目标占用阻塞时 warn 并保留隔离路径（测试显式 `ALLOW_QUARANTINE_RESIDUE=1` 仅用于该场景）；正常/失败路径无 `.sv-mode-quarantine.*` 残留。
- `scripts/p6-version-cleanup-tests.sh`：Deb remove 保留 `/etc/sv/mode`、purge 删除并保留非空 config；RPM/Arch 真卸载删除、升级保留；三种格式模板/渲染一致性。
- `scripts/p6-packaging-safety-tests.sh` / `p6-try-restart-tests.sh` / `scripts/m4-offline-check.sh`：静态检查 canonical 路径/迁移 staging/root chown/chmod/无 `sv-ctl`/0664 mode/legacy active 写/卸载删除，保留全部既有规则（fresh 无 modprobe/start/stop/active 轮询等）。**fix1 增量**：模板/渲染静态要求 quarantine 辅助函数（`mode_quarantine_parent_ok`/`restore`/`discard`）、/var/lib 前提、`mktemp -d -- /var/lib/.sv-mode-quarantine.XXXXXX`、原子 `mv -T`、仅对 `$ml_qfile` 的 `stat`/`cat`，并以负向规则禁止对 `$ml_legacy` 的 `stat`/`cat`/`head`/`dd` 读取；同时将 m4 中 `printf ... | grep -Fq/-Eq`（及 `awk ... | grep -Fq`）在 `set -o pipefail` 下可能触发 SIGPIPE 误报的管道改为 here-string（`<<<`）或命令替换，不削弱任何检查。
- 门禁结果（本轮实际执行）：
  - `cargo fmt --check` exit0；`cargo test --offline --locked` exit0 **375 passed / 0 failed**（45 suites；新增 `security_b2` 6）；`cargo clippy --offline --locked --all-targets -- -D warnings` exit0；`cargo build --offline --locked --release` exit0。
  - `scripts/check-versions.sh` → `check-versions: OK (2.1.4)`；`scripts/render-packaging.sh --check` → `render-packaging: OK`；`python3 tests/test_wak_parse.py` → 35 tests PASS。
  - `scripts/m3-offline-check.sh` exit0 末行 `M3 OFFLINE CHECK: OK`（kernel C/H/ko sha `0d34ebce...`/`c721d0bd...`/`5992b34b...` 不变）；`scripts/m4-offline-check.sh` exit0 末行 `M4 OFFLINE CHECK: OK`（kernel hash 不变、payload 16、静态规则加强不弱化）。
  - `p6-permission-tests.sh` → `P6 PERMISSION TESTS: OK`；`p6-fresh-install-tests.sh` → `P6 FRESH-INSTALL TESTS: OK`；`p6-version-cleanup-tests.sh` → `P6 VERSION/CLEANUP TESTS: OK`；`p6-packaging-safety-tests.sh` → `P6 PACKAGING SAFETY TESTS: OK`；`p6-try-restart-tests.sh` → `P6 TRY-RESTART TESTS: OK`；`p6-header-dkms-sim.sh` → `P6 HEADER/DKMS SIM: OK`；`p6-menu-pty-tests.sh` → `P6 MENU PTY TESTS: OK`。
  - 工作树/提交范围 `git diff --check` exit0；未改禁区路径。
  - **fix1 复跑**：`scripts/render-packaging.sh --check` → `render-packaging: OK`；`cargo fmt --check`/`cargo test --offline --locked`（**375 passed / 0 failed**）/`cargo clippy --offline --locked --all-targets -- -D warnings`/`cargo build --offline --locked --release` 均 exit0；`scripts/check-versions.sh` → `check-versions: OK (2.1.4)`；`python3 tests/test_wak_parse.py` → 35 tests PASS；`scripts/m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`；`scripts/m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`；`p6-permission-tests.sh`/`p6-fresh-install-tests.sh`/`p6-version-cleanup-tests.sh`/`p6-packaging-safety-tests.sh`/`p6-try-restart-tests.sh`/`p6-header-dkms-sim.sh`/`p6-menu-pty-tests.sh` 全部 OK；`git diff --check`（工作树与 `e83afe8..HEAD` 提交范围）exit0；原始输出 `ec/evidence/security-2027-01-02/security-b2-fix1-*`。

## 5. 未验证项与风险

- 纯离线：未真机验证新装/升级包、legacy 迁移、`/etc/sv` 真实权限、`systemd` 服务运行读取 `/etc/sv/mode` 或 `ProtectSystem=strict` 下可读性；仅私有 mount namespace/临时目录与 fake 工具覆盖。
- 假 root/fake chown/chmod/stat 测试不能替代真实包管理器/dpkg/rpm/arch 交互；RPM/Arch 无 `rpmbuild`/`makepkg`，仅模板/渲染/静态/脚本逻辑检查。
- 真实迁移失败（磁盘满/只读文件系统/并发写入）与 daemon 读取权限拒绝未做系统级注入；代码/测试按保守 System + 临时清理路径覆盖。
- 尚无独立 L2 verifier 复核；不宣称真机通过、verifier PASS、P5/P6/M0–M6 全量通过或旧 waivers 关闭；保留全部历史 waivers/未验证项（真机 vendor 0xFF/staging、RTC/suspend、电池冷启动/边沿、长时 soak、M6-3/M6-4、Secure Boot/MOK、真实 `/etc/sv.conf` 迁移、真机部署/升级/回退等）。
- **fix1 仍未验证**：隔离/还原流程仅在私有 mount namespace + fake `stat`/`cat`/`mv`/`chown`/`chmod`/`mktemp` 与临时目录验证，未在真实 `/var/lib`、真实 dpkg/rpm/pacman 事务或并发写入下执行；真实文件系统满/只读、真实并发 `sv-ctl` 组用户替换、真实 restore-blocked 场景未系统级注入；restore-blocked 保留隔离目录并打印路径为明确记录的例外设计，未做真实宿主人工恢复演练。

## 6. 回滚注意（降到旧版本）

- **fix1 隔离语义回滚注意**：正常失败路径会把隔离对象还原到 `/var/lib/sv/mode`；仅当还原目标被占用阻塞时保留 `/var/lib/.sv-mode-quarantine.XXXXXX/mode` 并 stderr 打印完整路径。若安装日志出现该 warning，root 应在确认内容后人工合并/移除隔离文件，再回滚到旧版本（旧版读取 `/var/lib/sv/mode`）。正常/成功路径不遗留隔离目录。

旧版本代码读取 `/var/lib/sv/mode`。从本版本回滚到旧版后：
- 旧版不再读取 `/etc/sv/mode`；如需旧栈使用同一显式 mode 设置，**root 必须按当前 `/etc/sv/mode` 内容** 重建 `/var/lib/sv/mode`（旧版期望 `0664 root:sv-ctl`）或依赖 root-owned `/etc/sv/config.toml` 的 `firmware_handback` 配置默认。
- 若旧版需要组可写模式意图，root 需显式恢复旧文件/权限；回滚不自动执行，且不得由组用户创建。
- 旧证据/旧包/旧仓库保留不动；回滚后若再升级到本版本，canonical 的 `/etc/sv/mode` 仍保留（旧版不会删除它），但旧版期间对 `/var/lib/sv/mode` 的修改不会自动迁移回来，需 root 按上述规则同步。

## 7. 提交链与文件

- 基线：`e83afe88378f854421995cac9728fbbd742fbd13`。
- 提交（不 amend/rebase/push；本文件内不自引用记录提交自身 hash，最终链与 hash 以 `git log --oneline e83afe8..HEAD` 及 `ec/evidence/security-2027-01-02/security-b2-git-check.txt` 为准）：
  1. `20169fe4811f52aad67c9d8a6ca454d8d1e00eb3`（父 `e83afe88378f854421995cac9728fbbd742fbd13`）`feat(security): move mode intent to root-only /etc/sv/mode with safe legacy migration` — `userspace/src/{backend,cli,fan}.rs`、`userspace/tests/security_b2.rs`、`systemd/{sv.tmpfiles.conf,sv.service,70-panasonic-ec.rules}` 注释、`packaging/{deb/postinst.in,deb/postrm.in,rpm/sv.spec.in,arch/sv.install.in}`、渲染 `packaging/rpm/sv.spec`/`packaging/arch/sv.install`、`scripts/{p6-permission-tests.sh,p6-fresh-install-tests.sh,p6-version-cleanup-tests.sh,p6-packaging-safety-tests.sh,p6-try-restart-tests.sh,m4-offline-check.sh}`。
  2. `dbb4883438ca0d9446d5127bd9428f1ade39ce0a`（父 `20169fe4811f52aad67c9d8a6ca454d8d1e00eb3`）`docs(security): document root-only mode boundary, migration and batch2 consistency fixes` — 本决策文档、`README.md`、`packaging/README.md`、`docs/{abi,cli,contract,daemon,gates,test-report,wak-observe}.md` 及历史重复状态块标注（`upstream`/`cli-compat`/`refactor-plan` 历史注记）。
  3. `157f4e82f26846626895a2ba534c1e42da7e41ba`（父 `dbb4883438ca0d9446d5127bd9428f1ade39ce0a`）`docs(security): record batch2 commit hashes in decision and gates` — 记录前两项 hash 台账。
  4. `ad09dbd5f64039329e3ba2a3a1062906c5b56e39`（父 `157f4e82f26846626895a2ba534c1e42da7e41ba`）docs-only 补充：`docs/daemon.md` PI 描述补充 `release_bleed_centi_pct`/`rate_pct` 独立语义并同步台账。
  5. lead 复核 docs-only 事实/精确性修正（父 `ad09dbd5f64039329e3ba2a3a1062906c5b56e39`）：`docs/daemon.md` 当前状态块目录权限 `0775`→`2775 sv:sv-ctl`（文件 `0664`）；`docs/wak-observe.md`/本决策文档临时文件模板改为 `${TMPDIR:-/tmp}/wakobs-kprobe.XXXXXX`（默认 `/tmp`，成功/失败清理不变）；同步 `docs/gates.md`；其自身 hash 由 `git log --oneline e83afe8..HEAD` 与刷新后的 `security-b2-git-check.txt` 记录，不在本文件内自引用。
- **fix1 提交链（独立 verifier FAIL 修复轮；父 `134ddd1f1a7bad924453e32f1e68f5af4341d734`；不 amend/rebase/push；docs commit 自身 hash 见 git log/evidence，不在本文件自引用）**：
  6. `6227d5269be06eec8c419a032ad0a2f5213c6968`（父 `134ddd1f1a7bad924453e32f1e68f5af4341d734`）`fix(packaging): quarantine legacy mode before validation to remove TOCTOU` — `packaging/{deb/postinst.in,rpm/sv.spec.in,arch/sv.install.in}` 与渲染 `packaging/rpm/sv.spec`/`packaging/arch/sv.install` 改为先原子隔离到 root-only `/var/lib/.sv-mode-quarantine.XXXXXX` 再校验/读取；`scripts/p6-fresh-install-tests.sh` 增补隔离/失败/还原/race/no-legacy-read 测试；`scripts/m4-offline-check.sh` 增补 quarantine 静态检查/负向 legacy 读取规则并修 SIGPIPE 管道。
  7. docs-only 修复轮记录（父 `6227d5269be06eec8c419a032ad0a2f5213c6968`）：AC2 cold-boot/`no_turbo` 文档统一（`docs/{cli,upstream,abi,contract,daemon,test-report,gates,refactor-plan}.md`）+ 本决策文档/gates fix1 记录；自身 hash 见 `git log --oneline 134ddd1..HEAD` 与 `ec/evidence/security-2027-01-02/security-b2-fix1-git-check.txt`。
- 证据（git ignored，不提交；不覆盖既有 `f001-*`/`f002-*`/`security-b1-*`/`security-b2-*`）：批次 2 原始 `ec/evidence/security-2027-01-02/security-b2-{precheck,mode-perm,fresh-install,version-cleanup,packaging-safety,try-restart,gates,cargo-test,git-check,notes}.txt`；fix1 新增 `ec/evidence/security-2027-01-02/security-b2-fix1-{precheck,race-migration,fresh-install,version-cleanup,permission,packaging-safety,try-restart,gates,cargo-test,git-check,notes}.txt`。
