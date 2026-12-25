# sv-next — Panasonic CF-SV1 thermal/power control rewrite

> **P6-ONSITE 现场验证当前状态（2026-12-25；纯文档/只读收尾；不宣称 P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭）**：
> - **已完成步骤及独立 L2 verifier PASS**：步骤 1 AC 重启（复核 HEAD `6438508ad1834a581e77b344c283cc7bb85f1b88`）；步骤 2 安全写/TTY/root gating（`9ac307084d84632b4ffe28739a29d704d8ccf32f`）；步骤 3 AC↔电池边沿（`43c64089c96b185ce8127aaf83e6df2ab9294b8a`）；步骤 4 电池冷启动+插回恢复（`0d2f0922fdc06ad87c2535f72de646e4ffef5bce`）；步骤 5 RTC 自唤醒（`b1521f6df5349fa1d02e6d5259430fc57621b2b8`）；步骤 6A 受控短负载评估（`51766e31b4b23ecfd39aaf2272987eb1a5f1c1a2`，Stage 1 2 核 20.000 s 触发 rise10_die 停止线早停，Stage 2/vendor 未执行）；步骤 6B 温和分级负载（`f65a4564a1367905419707c9ba3b536a83d36f9b`，1 核 20.000 s 触发 rise10_die 停止线早停，Stage 2/3 未执行）；步骤 6C 分级负载（`9f2d6ece176d5a77a5f333925ca72ef93eafb6fc`，首次因外部 `flatpak-update-worker 62.2%` external_load 停止线 16s 安全停载；rerun `0fcba0a3f5e21af0f04b54f3afb227def168c533`：Stage1 2c60s 完整，Stage2 4c120s 在 60.000s 触发绝对 VR 安全线 51.75°C≥51.5（硬线 52.0 未触及）后安全停载/清理/settle，Stage3 8c300s/30min soak NOT_EXECUTED）。6A–6C 均独立 L2 verifier **PASS**（无阻断）；6B 低项更正（不改 raw）：precheck raw 实际 skin 27.75/VR 31.05/state die 34/coremax 35（保守 35）；idle mtime 间隔 raw 5.064/5.065/5.107/5.064 s≈5 s；selftest 最终 24870 B；旧 sha 实际 20 文件；fail-closed 为最终组合值 None 才停/单源失败回退另一源；父进程 SIGKILL 无法自清理（本次 cleanup_ok=true 无残留）。6C rerun 低项：settle pwm 14→7→0 中间样本未单独落盘（final-state 已证实恢复）；precheck 摘要 die 37 与 raw 35 不一致；tasks 无 6C-rerun 专段（已补记）；Stage2 从 Stage1 settle 后非冷基线启动；VR 停线距硬线 0.5°C 且 PI 约 15s 后抬 fan；elapsed/stop_time 表述以 raw 为准。
> - **剩余阻塞/未验证（保留）**：8 核满载、vendor 0xFF/staging、30 min soak（4c 下 60s 已触及 VR 51.75°C 安全线边界，后续 8c/soak 需新契约 + 冷基线 + 明确授权；不得放宽停止线）、步骤 7（新内核/DKMS 自动重建/MOK/fresh install 等）、真实 `/etc/sv.conf` 迁移、RPM/Arch 实际构建、真机交互写/危险 confirm/root-only 跨用户写、加热/真实超温/ACPI 注入/PL 0/0xFF/255、live A/B/旧栈/acpi-call/额外内核/cli-daemon 拆分等均未执行/阻塞；旧 waivers 未关闭。
> - **当前包版本（源码/离线打包）**：`0.2.0-11`（`packaging/version.env`）；本轮为离线审计整改，**未做真机部署/未验证 live 版本**。
> - **历史 live baseline（只读，2026-12-25 时点记录，非本轮验证）**：boot `f559f128-cc04-4b36-b021-154a1373f3af`、PID **870** 单 `/usr/bin/sv daemon`、`sv 0.2.0-9`（`sv --version`=`sv 0.2.0`）、doctor 25/25 healthy hints={}、config `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`/150 B/0644、`/etc/sv.conf` 不存在、`/var/lib/sv`+`/run/sv-sentinel` 空、state managed/balanced/17/17/auto:quiet/quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=resume/hb=true/on_battery=false、AC=1、EPP balance_performance、hwmon pwm1=0/pwm1_enable=2/PL 17/17/vendor off、温度安全、无 acpi_call/EBUSY/8080/18080/自有负载/残留 monitor/临时 unit/外部高负载；旧仓库/隔离 clone clean、旧资产/旧 sha/旧包/模块未变。
> - **用户已表示去睡觉/不在电脑旁，现场物理配合结束；本轮仅记录/只读收尾，零系统写/负载/物理操作；待命等待用户回来或新契约/明确授权。** 新证据 `ec/evidence/p6/onsite-step6c-rerun-verifier-pass.txt`/`onsite-step6c-rerun-docfix-git-check.txt`/`onsite-step6c-rerun-docfix-sha256sum.txt`（及既有 6A–6C 证据）；保留全部历史/未验证项（真机 fresh install/reboot modules-load、真实内核升级 DKMS 自动重建/reboot、Secure Boot/MOK、真实交互写/危险 confirm/root-only 跨用户真机、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor 0xFF/staging、RTC 之外的电源/加热/ACPI/PL 边界/live A/B/旧栈/acpi-call/额外内核/cli-daemon 拆分等）。
> **P6-MENU-INT Phase 2 当前状态（2026-12-24；最终集成 HEAD `82cafbacdbdc01d50a8899b64e40c1d652a20468` 独立 L2 verifier PASS 已记录；真机升级部署 `0.2.0-9` 验证 postinst `try-restart`；只读 TTY 菜单冒烟 PASS；**Phase 2 独立 L2 verifier PASS（复核 HEAD `5ebe1f834ee58e2f21c4070217c3f3315d55d4cc`/父 `5f1e0d2b241c8c28135f01ab00fa8c3ba0d02d3f`/基线 `82cafbacdbdc01d50a8899b64e40c1d652a20468`；A–E 全 PASS、无阻断、低严重度观察；本记录提交 P6-MENU-INT-P 本身待后续历史处理），不宣称 P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭**）**：
> - **Phase 2 独立 L2 verifier PASS（2026-12-24，lead 转达）**：A 提交/范围/授权/旧资产/sha、B 部署真实性与范围、C 当前 live/doctor 25/25/模块/温度、D TTY 只读冒烟真实性及独立复跑、E 文档/证据准确性 **全部 PASS**；无阻断。低严重度观察：① `menu-int-live-post-deploy.txt` 追加 addendum 澄清原始 `daemon count=2`/`dkms.conf` 误报（原始行保留）；② `menu-int-final-state.txt` 追加 addendum + `menu-int-sha` 仅刷新该项（保留旧 git-check 快照），`menu-int-live-final-state/git-check` 在 DOCFIX 后追加；③ 宿主 `/tmp` 仍有早期 `sv-p2-test-*` 等无关遗留（无 `p6*/menu-int*` 本轮残留，未删无关遗留）；④ 只读边界未联网查远端 refs、未重放旧十组 mount namespace bind；try-restart 瞬时 firmware 状态由代码/journal/前后健康推证。新证据 `ec/evidence/p6/menu-int-phase2-verifier-pass.txt`。
> - **最终集成 verifier PASS / 低项处置**：独立 L2 verifier 复核 HEAD `82cafbac...`（父 `9f4cc2b...`，基线 `e422e05...`；A–E 全部 PASS、无阻断；低项：`menu-int-final-state.txt` HEAD 快照、宿主旧 `/tmp` 残留、PTY 高负载潜在时序 flake、历史 authorization 行号）；已向 `ec/evidence/p6/menu-int-final-state.txt` append-only 追加最终 HEAD 说明、PTY flake 注记与历史行号说明；历史 `ESC[1J` 笔误原行不改，正确 `ESC[J`。
> - **真机部署/真实升级路径（仅 AC、用户不在场、单 EC 写者、未手动 stop/rmmod）**：预检 `ec/evidence/p6/menu-int-live-precheck.txt`（boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`、PID 122849、`sv 0.2.0-4`、`/usr/bin/sv --version`=`sv 0.2.0`、config `8648d4a9...`/150 B/0644 root:root、`/etc/sv.conf` 不存在、`/var/lib/sv`+`/run/sv-sentinel` 空、state managed/balanced/17/17/auto:quiet/curve quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=none/hb=true/on_battery=false、doctor 18/18、AC=1、温度安全（skin max 31.55/VR 38.65/die 48.0 °C，低于保守停止线 40/49/84）、无外部负载/8080/18080、无 acpi_call/EBUSY、DKMS 仅 `panasonic-ec/0.2.0` 56、模块 zst `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9...`、旧证据/旧包/旧仓库 clean `4b517f6f...`/隔离 clone clean `5bbc0f4...`、无并发/无 `/tmp/p6*`/`menu-int-*` 残留）；备份 `/etc/sv/config.toml` 到 `ec/evidence/p6/menu-int-live-config-0.2.0-4-backup.toml`（sha `8648d4a9...`/150 B/0644，`cmp` 相同）。`DEBIAN_FRONTEND=noninteractive dpkg --force-confnew --install /root/sv-next/ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb` **rc0**：dpkg 仅升级 `sv 0.2.0-4→0.2.0-9`（无其他包/内核）；postinst 升级路径（`$2` 非空）确认 loaded/on-disk `panasonic_ec` srcversion `7B7E06B9BE1E882C9734FB3` 与 vermagic/`dkms.conf`/`source.sha256` 一致 → **恰好一次** `systemctl try-restart sv.service`（旧 PID 122849 经既有 shutdown 交还 firmware，17:33:34 stop→17:33:35 start，新 PID **411131**）；未自动 modprobe/rmmod/stop 后不启动；未写 mode/未重写 config 内容（config 仍 `8648d4a9...`/150 B/0644 root:root；`/etc/sv.conf` 仍不存在；`/var/lib/sv`+`/run/sv-sentinel` 仍空）。详见 `menu-int-live-deploy.txt`。
> - **部署后只读验证**（`menu-int-live-post-deploy.txt`）：`sv 0.2.0-9` installed、`dpkg --audit`/`dpkg -V sv` rc0、`/usr/bin/sv --version`=`sv 0.2.0`；旧 PID 122849 不存在、仅一个 `/usr/bin/sv daemon`（PID 411131）、`sv:sv` 974 全零 Cap/NoNewPrivs=1/Seccomp=2、cgroup `0::/system.slice/sv.service`、`/proc/411131/exe` sha `8b95d0d8...` 与 `/usr/bin/sv`/deb payload/repo release 一致；服务 enabled symlink/active/running/Result=success/NRestarts=0；`/etc/default/sv` 0644 root:root 859 B sha `94408b54...`（`AUTO_ENABLE_CLOSED_LOOP=yes`）；`/usr/lib/systemd/system-preset/50-sv.preset` 0644 含 `enable sv.service`；`/usr/src/panasonic-ec-0.2.0/source.sha256` 安装且 `sha256sum -c` OK、源文件与仓库 kernel hash 一致、`dkms.conf` sha `a8a60a5a...` 与 `packaging/dkms/dkms.conf` 一致；sv-ctl 成员前后差异仅普通登录用户 `mint`（UID 1000）幂等补加（`sv-ctl:x:973:` → `sv-ctl:x:973:mint`），无系统用户误加；state managed/balanced/17/17/auto:quiet/curve quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=none/hb=true/on_battery=false；`sv doctor --json` 新二进制 **25/25 healthy**（checks 25/25；`kernel=7.0.0-56-generic`/`secure_boot=disabled`/`setup_mode=true`）；AC=1；EPP cpu0..7 `balance_performance`；模块 zst `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9...`/vermagic `7.0.0-56-generic` 未变；DKMS 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`；无 acpi_call/EBUSY/新 dmesg 错误；18 s 7 样本稳定采样（skin≤33.45/VR≤41.85/die 48–59 °C，低于保守 40/49/84 与严格 42/51/88/硬件 43/52/90）无 errors/trips/跳变；旧证据/旧包/旧仓库 clean `4b517f6f...`/隔离 clone clean `5bbc0f4...` 未变；`/tmp` 无自有残留；journal/dpkg.log 仅一次 `0.2.0-4→0.2.0-9`、无 rmmod/modprobe/insmod、无重启/boot id 未变。
> - **只读 TTY 菜单冒烟**（`menu-int-live-tty-smoke.txt`；Python3 stdlib `pty` 脚本用后清理；仅发送 `d\n`/`d\n`/`q\n`，**未发送** `1–4/f/r/off/on/autostart confirm` 或任何写/危险键）：宽 80x24 `TERM=xterm-256color` `/usr/bin/sv menu` rc0，首屏含 ESC7/13 行 Menu/`> `，`d` 进 Details 原地重绘 `ESC[14F ESC[J`，`d` 返回 `ESC[18F ESC[J`，`q` 退出，无 panic/error；窄 50x20 rc0 自动输出 `too narrow: 64 columns needed (now 50)`+`read-only overview; need 64 cols`+只读 overview 且无 ANSI；非 TTY `printf 'q\n' | timeout 5 /usr/bin/sv menu` rc0 线性兼容无 ANSI（`line mode`/`sv> `）；裸 `sv` 非 TTY help exit2 无 ANSI；每场景前后 config `8648d4a9...`、`/var/lib/sv` 空、`/run/sv-sentinel` 空、PID 411131 不变、journal 无新错误、无 menu 进程/临时文件残留。
> - **结果/边界**：无异常/无回退（`menu-int-live-failure.txt`/`menu-int-live-rollback.txt` 未生成）；证据 `ec/evidence/p6/menu-int-live-{precheck,config-backup,config-0.2.0-4-backup.toml,deploy,post-deploy,tty-smoke,final-state,git-check,sha256sum}.txt` + `menu-int-phase2-verifier-pass.txt`；**Phase 2 独立 L2 verifier PASS 已记录（HEAD `5ebe1f8...`/父 `5f1e0d2...`/基线 `82cafba...`；A–E PASS、无阻断；本记录提交 P6-MENU-INT-P 本身待后续历史处理）；不宣称 P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭/本记录提交已获独立 verifier**；真机仍仅 AC、用户不在场；保留全部历史/waivers/未验证项（真机 fresh install/reboot modules-load、真实内核升级 DKMS 自动重建/reboot、Secure Boot/MOK、真实交互写/危险 confirm/root-only 跨用户真机、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor 0xFF/staging 8 核、RTC/电池/边沿/30–60 min soak、加热/真实超温/ACPI 注入/真机 PL 0/0xFF/255/0x79、live A/B/旧栈/acpi-call/额外内核/cli-daemon 拆分等）。

> **P6-MENU-INT 集成时点记录（历史时点；最终集成 HEAD `82cafba...` 已获独立 L2 verifier PASS，Phase 2 结果见顶部；以下为集成完成时快照）**：
> - **基线与集成**：集成父提交 `e422e058ffc4074ded37c4005f4280a44332c6c0`（FIX2 0.2.0-7，verifier PASS）；从隔离克隆 `/root/sv-next-menu`（`p6-menu`，`5bbc0f4...`，只读未改）移植菜单实现；版本统一 `0.2.0-9`（`REVISION=9`/RPM Release 9/Arch pkgrel 9/`build-deb.sh` 默认 `ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb`/m4 期望 0.2.0-9；Cargo/`VERSION_LINE` 保持 `0.2.0`/`sv 0.2.0`）；零系统写入/不部署/不联网/不改 live/不改 `/root/sv1/**`/不改 kernel/不改旧证据 raw/旧包/旧仓库/不覆盖隔离 `0.2.0-8` 包。
> - **FIX2 安全语义保留**：fresh 安装仅 enable + `reboot required`（无自动 modprobe/start/stop/active-managed 轮询）、`/etc/default/sv` 解析边界、升级保留选择且仅 active+模块一致一次 try-restart（skip+`reboot required`+rc0）、`source.sha256`/通用旧 DKMS 清理/主进程 precheck/unit 无 `ExecStartPre`、旧错误 probe 断言已纠正（旧 `upgrade-fix-module-probe.txt` SUPERSEDED）；`packaging/deb/sv.default` 注释修正为 fresh 仅 enable、重启后模块/服务生效（不写 “starts it”）。
> - **菜单集成**：`userspace/src/{menu,tty,cli,lib}.rs` 富 TTY 菜单（5s 刷新/60 idle、13 行 Menu/动态 Details、ESC7/ESC8/ESC[nF/ESC[2K/ESC[J、窄终端 <64 只读 overview、`1–4`/`f`/`r`/`d` details/`t` 无 tray/`?`/`q`、危险确认门控/`--dry-run` 零写/root-only 提示/非 TTY 与 `TERM=dumb` 线性 `sv>` 兼容/线性 `d`=doctor、`t`=tier）；`tty.rs` 仅只读 `ioctl(TIOCGWINSZ)` + COLUMNS/80 fallback；m4 `unsafe` allowlist 仅 main.rs 信号 + tty.rs ioctl；`userspace/tests/p6_menu_rich.rs`（14 + 低修新增 1 线性非 root 注入测试，按实际）、`scripts/p6-menu-pty-tests.sh`；`SV_MENU_TEST_TICK_MS`/`SV_MENU_TEST_IDLE_TICKS` 仅测试用，生产默认 5s/60 不变、无安全影响；root-only 线性测试改为显式注入身份（保留安全断言），`p6-menu-pty-tests.sh` 需 root 的私有 mount namespace 记为环境限制。
> - **历史/修正**：隔离 `0.2.0-8` 包基于 FIX2 前 `a4f8ea0`、含旧不安全 fresh 自动 modprobe/start，**SUPERSEDED/未集成不可部署**、未复制进主仓库；旧 `menu-sha256sum.txt` 覆盖措辞（实为 clone `.ko`）已更正，集成证据覆盖以 `ec/evidence/p6/menu-int-sha256sum.txt` 实际为准（覆盖新 deb/旧 deb/config/旧 config 备份/模块 zst/旧 sha/menu-int 证据，不含自身）；历史 `docs/authorization.md` 的 `ESC[1J` 笔误保留原行不改，正确为 `ESC[J`（实现核实用 `ESC[J`）。
> - **证据/未验证**：集成证据 `ec/evidence/p6/menu-int-{precheck,merge-notes,unit-tests,pty-smoke,build,test-summary,deb-inspect,final-state,git-check,sha256sum}.txt`；保留全部历史/waivers/未验证项；不宣称最终集成 HEAD verifier PASS/P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭/真机 fresh install 已测；Phase 2 仅草案不执行（详见 `docs/decisions/2026-12-24-p6-menu-int.md`）。

> **P6-UPGRADE-FIX2 Phase 1 历史状态（FIX2 独立 L2 verifier 已 PASS（e422e05），见顶部集成状态与 authorization；原 2026-12-24 记录：修复独立 L2 verifier 对 `0.2.0-6` 的唯一阻断“模块 probe/thermal timer 安全断言不实” + fresh 语义改为 enable+重启生效 + 文档/证据/测试纠正 + `/etc/default/sv` 解析边界；版本 `0.2.0-7`；本轮零系统写入/不部署/不装内核/不联网/不改 live/不改 `/root/sv1/sv`/不改 `kernel/**`/不改旧证据 raw/旧包/旧仓库/不改菜单隔离克隆 `/root/sv-next-menu`；FIX2 独立 L2 verifier PASS 已记录，见顶部与 authorization）**：
> - **基线/授权**：基线 HEAD `a4f8ea0f370c59cff6c3b61e5ba6fd9ea997b7ed`（父 `cf4ff4e5682b53c2e382e3b96f3b744d5d9f688f`；origin/master 同）；`docs/authorization.md` 已 append P6-UPGRADE-FIX2 Phase 1 授权修订 + 结果段（append-only、相对 `3dba230` 0 deletions）。live 保持未变：boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`、MainPID 122849、`sv 0.2.0-4`、`/usr/bin/sv --version`=`sv 0.2.0`、config `8648d4a9...`/150 B/0644 root:root、`/var/lib/sv` 空、state managed/balanced/17/17/errors clean/doctor 18/18/AC=1；旧 `0.2.0-6` deb `e81b95a5...`、`0.2.0-5` `71879373...`、`0.2.0-4` `bc751e16...`、p5-7/p5-5/p4/旧 config 备份 `c2b9c0b1...`/旧证据 raw/旧仓库 clean `4b517f6f...` 未改；菜单隔离克隆 `/root/sv-next-menu`（`p6-menu`，版本 `0.2.0-8`）未触碰。
> - **模块 probe/thermal timer 源码事实（纠正旧错误结论）**：`kernel/panasonic-ec/panasonic-ec.c:261-304` delayed `panasonic_ec_thermal_workfn` init 后每秒无条件运行（`panasonic-ec.c:798` 调度；`295-298` trip 调用 `thermal_trip`）；`panasonic-ec-core.h:504-549` `thermal_step` 无 ownership 检查、`thermal_trip` 无条件 `fail_safe`/`plan_handback`（`panasonic-ec-core.h:370/468-497`），即使 FIRMWARE 也会写 4 个 EC/AML 值（`FSL(0)`/`SEFM(0)`/`SEPL(1)`/`EC88(curve cool)`）；`tests/m3/test_panasonic_ec_m3.c:222-232` 断言 4 calls 且 even FIRMWARE trip forces handback；`kernel/panasonic-ec/README.md:27`、`docs/abi.md:21` 已有记录。因此旧 `ec/evidence/p6/upgrade-fix-module-probe.txt` 的旧安全结论（错误地假定 trip 受 MANAGED 保护、周期路径完全只读、FIRMWARE 下无写、安装时加载模块安全）错误且已 **SUPERSEDED**（旧 raw 文件原样保留不改）；新 `ec/evidence/p6/upgrade-fix2-module-probe.txt` 记录准确源码行/4 ops/M3 断言/结论。
> - **fresh 安装新语义（Debian `postinst configure` `$2` 为空）**：移除自动模块加载、自动 `systemctl start sv.service`、active/managed 轮询、loaded 模块预加载比对/自动 start/stop；packaging 脚本不再含 modprobe/start/stop 自动逻辑，仍无 rmmod/EC/sysfs 写/root shell/哨兵/自动修复守护。支持硬件（DMI `CFSV1*`）+ `AUTO_ENABLE_CLOSED_LOOP=yes` 首次安装：写 `/var/lib/sv/mode` `sv\n` 0664 sv:sv-ctl（仅首次/不覆盖/拒 symlink 非普通文件）、`systemctl daemon-reload`/`systemctl preset sv.service`/ensure enable；**不加载模块、不启动服务**；输出明确 `fresh install complete: sv.service enabled; reboot required — panasonic_ec will load via modules-load.d and sv.service will start after reboot (not started now)`（不假称 started/managed；非静默 inactive）。模块/DKMS/headers 失败仍 enable + skip 加载/启动 + `reboot required`/修复提示 exit0 可见；不支持硬件/auto=no dormant 不写 mode/不 preset/enable/start。`systemd/sv.service` 保留 `After=systemd-modules-load.service systemd-sysusers.service systemd-tmpfiles-setup.service` 顺序（重启后模块先加载）、无 `ExecStartPre`、主进程 precheck exit2 + `RestartPreventExitStatus=2`；**未真机验证重启后 modules-load/服务启动顺序**。
> - **`/etc/default/sv` 解析边界**：解析不 source/exec；支持行首空白、`export AUTO_ENABLE_CLOSED_LOOP=...`、可选匹配引号、`#` 注释/空行/CRLF；文件或变量缺失默认 yes；存在但空值/非法/未知值/尾随垃圾按 dormant + 明确警告（不静默回落 yes）；`no` dormant note；仅 trim/export/引号处理后精确 `yes` 启用。`p6-fresh-install-tests.sh` 新增 defaults-* 场景覆盖（缺文件/缺变量/前导空白/export/单双引号 yes/no/空 `""`/`''`/空值/非法/未知/尾随垃圾/注释空行 CRLF/未闭合引号）。
> - **升级路径保持**：`$2` 非空不写 mode/不自动 preset/enable/start/stop（含 `--force-confnew`）、保留 disabled/mode/conffile；仅 active+模块一致安全 `try-restart`（mismatch/unknown/missing/modinfo fail/DKMS 源不一致 skip+`reboot required`+rc0）；阻断 1/2/3 原修复保留（RPM `%postun` 真卸载才清理、主进程 precheck、try-restart skip + `source.sha256` 校验）；真正 DKMS 硬失败仍严格 fail。
> - **低严重度同修**：旧 `upgrade-fix-sha256sum.txt` 实际 entries=26（+1 注释行，不含自身）；HEAD/父记录以实际 commit 为准；Debian `postrm remove` 清理 `/run/sv`/`/run/sv-sentinel`/DKMS（保留 `/var/lib/sv` 用户意图、账户、`/etc/sv`），`purge` 额外清理 `/var/lib/sv/{tier,mode,turbo}`（保留非空目录）、`userdel sv`、`groupdel sv`/`sv-ctl`（与 `packaging/README.md` 一致）。
> - **版本/门禁/新包/证据**：`0.2.0-7`（`packaging/version.env` REVISION=7、RPM Release 7、Arch pkgrel 7、`m4` 期望 0.2.0-7）；Cargo/`VERSION_LINE`=`0.2.0`/`sv 0.2.0`；门禁 `cargo fmt --check`、`cargo test --offline --locked`、clippy `-D warnings`、release build、`check-versions.sh` OK (0.2.0-7)、`m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`（kernel hash 不变）、`m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`（静态扫描要求 fresh 无 modprobe/start/stop/active/managed 轮询）、p6-try-restart/version-cleanup/fresh-install/permission/header-dkms-sim 全 rc0；新 deb `ec/evidence/p6/upgrade-sv_0.2.0-7_amd64.deb`（旧 `0.2.0-6`/`0.2.0-5`/`0.2.0-4` 不覆盖不改）；证据 `ec/evidence/p6/upgrade-fix2-{precheck,verifier-fail2,module-probe,fresh-install,defaults-parse,unit-fix,try-restart-tests,cleanup-tests,header-dkms,build,test-summary,deb-inspect,final-state,git-check,sha256sum}.txt`（旧 `upgrade-fix-*`/`upgrade-*`/`cli-*`/`p5-*` raw 不改）。
> - **保留未验证/waivers（逐项不宣称通过）**：Phase 1 独立 L2 verifier PASS 已记录（e422e05；见顶部/authorization）；真机部署/升级/回退/try-restart 实测、真机 fresh install/reboot 后 modules-load+sv.service 启动/真实 thermal trip、真机 systemd 对主进程 exit 2 的重启行为、新内核安装/DKMS 自动重建/reboot、Secure Boot/MOK、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor `0xFF`/staging 8 核、RTC/suspend/电池/边沿/M6-3/M6-4、加热/真实超温/ACPI 注入/真机 PL 0/0xFF/255/0x79/pl_active/security 0.2.0/live A/B/旧栈/acpi-call/额外内核/`cli.rs`/`daemon.rs` 拆分等；不宣称 P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭；Phase 2 不执行。详见 `docs/decisions/2026-12-24-p6-upgrade-fix2.md`。

`sv-next` re-implements the CF-SV1 (CFSV1-2 target) thermal/power stack as a small
out-of-tree kernel module plus a single non-privileged Rust crate (`sv` daemon +
CLI), systemd/udev integration and Debian/RPM/Arch packaging skeletons.

## Repository layout

- `kernel/panasonic-ec/` — out-of-tree hwmon module (`panasonic-ec.ko`, modinfo
  name `panasonic_ec`); M1/M2/M3 ABI and host/M3 tests.
- `userspace/` — single std-only Rust crate: `model`/`config`/`json`/`policy`
  core, `backend`/`sysfs`/`state`, `daemon`, `cli`, `sv` binary, and tests
  (including `p1..p4` integration suites). Line counts are report-only
  (current production 10933 / test 10865 / combined 21798; the plan targets
  2500/6000 are exceeded and reported only, not a hard gate).
- `systemd/` — `sv.service`, sysusers/tmpfiles/modules-load, default
  `config.toml`, permission-only udev rules.
- `packaging/` — Debian maintainer/build files, RPM spec and Arch PKGBUILD
  skeletons, DKMS source config, packaging/deployment notes.
- `scripts/` — milestone offline gates (`m1/m2/m3/m4-offline-check.sh`, plus
  read-only preflight); development/evidence only, not installed.
- `docs/` — contract, ABI, gates, daemon/CLI references, authorization record.
- `tests/behavior/` — M0 behavior corpus/decisions; `design.md` is the baseline
  design document.

## Current status (2026-12-24; P6-CLI-1 Phase 2: real-machine deployed `sv 0.2.0-4` live + AC-only B1–B5 verification; **Phase 2 independent L2 verifier PASS** (reviewed HEAD `0c47c7f...`, parent `1715fbf...`, grandparent `dba3ed1...`; A–E PASS; no blockers; recorded in P6-CLI-1-P; this record commit itself awaits later historical handling); no P6/P5 full or old-waiver-closed claim)

- **P6-CLI-1 Phase 2 (2026-12-24; real-machine deploy `0.2.0-4` with rollback plan + AC-only B1–B5 + evidence/docs/commit; historical time point: at execution Phase 2 had NO independent L2 verifier yet; subsequently independent L2 verifier PASS — reviewed HEAD `0c47c7f...`, parent `1715fbf...`, grandparent `dba3ed1...`; A–E PASS; no blockers; recorded in P6-CLI-1-P; this record commit itself awaits later historical handling)**: `docs/authorization.md §5` appended Phase 2 authorization first (append-only, 0 deletions vs `3dba230`, citing Phase 1 verifier PASS and 4 low-severity observations). Read-only precheck (`ec/evidence/p6/live-precheck.txt`) baseline boot `702e5fdc-...`/PID 78701/`sv 0.2.0-3`/config `8648d4a9...`/150 B/0644/`/var/lib/sv` empty/doctor 18/18/AC=1/no external load/old repo clean `4b517f6f...`; old config backed up byte-for-byte to `ec/evidence/p6/live-config-0.2.0-3-backup.toml` (sha `8648d4a9...`). Single-EC-writer deployment: `systemctl stop sv`→`rmmod panasonic_ec`→`dpkg --force-confnew --install ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb` rc0→verify package/DKMS `panasonic-ec/0.2.0` 56/module zst `a738f1a0...`/decompressed `8e23f064...`/srcversion `7B7E06B9...` unchanged + unit/sysusers/tmpfiles/udev/modules-load/config identical to repo + no 0.1.0/`/etc/sv.conf` absent→`modprobe` default firmware/errors clean→`systemctl start sv` rc0 ready 24 ms; initial new MainPID **118698**; `sv 0.2.0-4` installed, `/usr/bin/sv --version`=`sv 0.2.0`, `sv:sv` 974 no CAP/NoNewPrivs=1, active/running/enabled/Result=success/NRestarts=0, state managed/balanced/17/17/fan=auto:quiet (config `fan=pi`)/curve=quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=none/hb=true/on_battery=false, EPP `balance_performance`, doctor 18/18, 18 s stable sampling. **B1** read/`--dry-run` all rc0 and zero-write (config `8648d4a9...`, `/var/lib/sv` empty, PID unchanged, reload count 0). **B2** safe-write `turbo off` (config `7b78beb4...`, intent, `no_turbo=1`, doctor 18/18) and asymmetric `pl 12 15` (config `1a053dc1...`/171 B manual pair 12/15 `vendor_perf=false`, hwmon pl1=12/pl2=15/cap=12000000, readback, doctor 18/18), each restored to config `8648d4a9...`/150 B and pl 17/17/no_turbo=0/empty dirs; observed `sv policy` displayed `desired_no_turbo=0` under temporary `turbo off` while daemon applied `no_turbo=1` (recorded as display observation, no code change). **B3** menu non-interactive pipe smoke (read commands, bare off/on/autostart only prompt/no action, `--dry-run` zero service/write, EOF/unknown zero write), `overview --follow` timeout 5 (interval 1: 5 frames; default: 1 frame; rc=124, no residue), `config migrate` temp fixture `/tmp/p6-mig-*` (dry-run zero files; actual target 150 B sha `8648d4a9...`/backup identical/old preserved/parse ok/rerun refused; cleaned; `/etc/sv.conf` never touched). **B4** 2-core controlled load ≤15 s triggered conservative `rise10_die=+18000 mC` stopline at sample 4 (4.15 s, loop 4.48 s; max skin 28.65/VR 33.45/die 54 °C, far below 40/49/84 and strict 42/51/88/hardware 43/52/90, not relaxed), auto-cleaned own 2 `yes`, no errors/trips/EBUSY/service anomaly, doctor 18/18; observed `pwm1=0`/`pwm1_enable=2` throughout → **no duty response / PI closed-loop verification claimed**; **real-machine vendor 0xFF/staging 8-core NOT executed** (blocked: 0xFF unbounded PL/high risk, AC-only no user onsite for local monitoring, recent thermal history; trigger: user onsite + local monitoring + explicit authorization + stoplines; offline coverage `userspace/tests/p2_vendor.rs`/`p2_daemon.rs`). **B5** offline code review (`daemon.rs reload_at()` parse failure → `abort()` writes `ownership=firmware`, phase=Error, hb=false; `main.rs` keeps loop; valid config+SIGHUP recovers via `explicit_safe`): SIGHUP invalid config 49 B (`watts=0`) → same PID active, phase=error/ownership=firmware/hb=0/pwm1_enable=3/pwm1=0/vendor off/errors clean/doctor unhealthy config=false rc1; restore `8648d4a9...` + SIGHUP → managed healthy doctor 18/18; restricted `systemctl stop sv` (rc0 729 ms → inactive/dead/MainPID=0/firmware/pwm1_enable=3/pwm1=0/errors clean) + `systemctl start sv` (rc0 16 ms) → **final MainPID 122849**, healthy state/config unchanged. **C-class NOT passed/waiting for user onsite**: RTC self-wake/suspend (M6-4), true battery cold boot, AC↔battery live edge, 30–60 min full-load soak (M6-3) not executed; draft `scripts/p6-onsite-checks.sh` (default read-only plan/`--preflight`/`--show`, refuses auto-run) + `ec/evidence/p6/live-onsite-plan.txt`. Addendum `ec/evidence/p6/cli-verifier-observations-addendum.txt` records the 4 low-severity Phase 1 observations (① counting convention: top-level regular m2=32/m6=39 vs recursive m2=115/m6=49; ②③④ retained, no code/package change). Evidence `ec/evidence/p6/live-*`; `cli-git-check.txt`/`cli-sha256sum.txt` refreshed (old sections retained; p6 sha covers old/new p6 evidence + new deb `bc751e16...` + old debs + config backup + current config + module zst + old sha files, not itself), verified rc0; p5-8 sha rc0; old ten namespace bind old config backup verify rc0; old evidence/debs/repo unchanged; final live read-only healthy (PID 122849, config `8648d4a9...`/150 B, `/var/lib/sv` empty, doctor 18/18, AC=1, no external load/EBUSY); independent commit (not amend; parent `dba3ed1...`) + non-force push; tracked paths only (README/docs/tasks unchanged from lead/scripts new). **Phase 2 has NO independent L2 verifier yet; retain all history/waivers; do not claim Phase 2 verifier PASS, P6 full, P5 full, M0–M6 all pass, or old waivers closed.**

- **P6-CLI-1 Phase 2 verifier PASS recorded (2026-12-24; P6-CLI-1-P pure docs/evidence round; this record commit itself awaits later historical handling)**: independent L2 verifier **PASS** on reviewed HEAD `0c47c7f5813465741dfb7de31172b0a4facc898a` (parent `1715fbf31f89febba7267585a1982f06bdf8660a`, grandparent `dba3ed131b308db0c2a2c0f3a1568797ff409e85`): A commit/scope/chain, B deploy authenticity/scope, C B1–B5 raw evidence, D current read-only live/old assets, E docs/authorization/evidence accuracy all PASS; no blockers. Low-severity notes (not affecting acceptance; no source/package/raw-evidence edits): `cli-git-check.txt` line 125 `EADME.md` spelling flaw (raw retained, noted only), `cli-sha256sum.txt` 44 entries/45 lines incl comment + p5-8-config indirect coverage, B2 `sv policy` text `desired_no_turbo=0` vs actual `no_turbo=1` already recorded, `--preflight` read-only draft/hardcoded hwmon6 without ownership/vendor/no_turbo checks, old Phase 1/Phase 2 doc sections retained as historical time points. New evidence `ec/evidence/p6/cli-phase2-verifier-pass.txt`; refreshed `cli-git-check.txt`/`cli-sha256sum.txt` verified; zero system writes/deploy/restart; `docs/authorization.md` append-only (0 deletions vs `3dba230`); `tasks/TASKS.md` included as lead-written unchanged; current live read-only unchanged (PID 122849, `sv 0.2.0-4`, `sv --version` `sv 0.2.0`, config `8648d4a9...`/150 B/0644, `/var/lib/sv` empty, managed/balanced/17/17/auto:quiet/quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=none/doctor 18/18/AC=1); no claim of P6 full/P5 full/M0–M6 all pass/old waivers closed/PI closed-loop/real staging pass; this record commit itself awaits later historical handling. Details in docs (`docs/{abi,authorization,cli,cli-compat,contract,daemon,gates,refactor-plan,test-report,upstream}.md`).

## Previous status (historical; 2026-12-24; P6-CLI-1 Phase 1 offline CLI compatibility A1–A6 + 196 tests + `0.2.0-4` offline package [no deploy/install, no verifier yet; live unchanged `sv 0.2.0-3`/`sv --version` `sv 0.2.0`/config `8648d4a9...`/PID 78701]; P5-8 deployed `sv 0.2.0-3` + new defaults live [fan PI/vendor_perf/skin_trust] + AC-only short controlled check stopline early-stop/cleanup + P5-7 verifier PASS; P5-7 defaults aligned to old machine [fan PI + vendor_perf AC/performance + skin_trust] + incident read-only evidence/conditional recovery EXECUTED after external llama.cpp load ended; offline/earlier history retained; P5-6 AC-only closeout + P5-6/P5-5+DOCFIX verifier PASS; P5-5 offline version alignment `sv 0.2.0` / Debian `0.2.0-2`; P5-FINAL verifier PASS recorded for `e22a35d` in P5-FINAL-P — P5-3B re-review PASS after ERRATA + all P5 stage final status/verifier records/retained waivers; earlier history retained)

- **P6-CLI-1 Phase 1 (2026-12-24; offline CLI compatibility A1–A6 + tests + offline `sv 0.2.0-4` package; zero system writes/deploy/service ops/network; no independent L2 verifier yet)**: `docs/authorization.md §5` appended P6-CLI-1 authorization first (append-only, 0 deletions vs `3dba230`); user accidental `sv mode on` event recorded without blame (config restored `8648d4a9...`, `/var/lib/sv/mode` removed, SIGHUP managed, live healthy) and motivated A2 direction clarity/menu confirmation. A1–A6 implemented/tested: `tier`/`turbo`/`firmware`/`firmware status` no-arg reads (intent override config/missing fallback/invalid fail-closed `invalid_config` exit 2, `--json`/`--kv`); `mode` accepts `system|sv` and `on|off` (`system|on`→handback true+intent system; `sv|off`→false+intent sv; `firmware` text on/off, `mode` text system/sv); asymmetric manual PL (`PlMode::ManualPair`, config `watts` or `pl1`+`pl2`, CLI `sv pl N M`, pair validation/order write, battery/unknown each ≤10 W and ≥3 W, legacy `power1_cap` fallback min, resend timer; CLI manual with `vendor_perf=true` explicitly disables and reports `vendor_perf_disabled=true`; hand TOML explicit `vendor_perf=true`+manual fails closed); `pl --reset` (auto preserve `vendor_perf`+clear marker+reload) vs `--clear` (auto+`vendor_perf=false`+clear marker+reload; full handback `sv firmware on`); line menu new reads/controls + confirmation-gated `off`/`on`/`autostart on|off` (bare only prompts, confirm forms invoke CLI, `--dry-run` zero service calls, EOF/blank/unknown zero write); `sv ctl <cmd>` prefix alias; additive old read `--json` top-level aliases (`intent/tier`, `firmware/mode`, `turbo/effective/source/error`, `pl1/pl2/known/mode`; writes keep new shape). `docs/cli-compat.md` + `docs/decisions/2026-12-24-cli-compat.md` + `ec/evidence/p6/cli-compat-matrix.txt` document deliberate incompatibilities (old socket/`sv-hw`/sentinel/`sv-tray`/ACPI EC path, daemon options, bare non-TTY `sv`, old JSON/exit codes, old `pl --clear` hardware handback, old turbo refusals) and low-cost compatibility. Offline gates exit 0: `cargo fmt --check`; `cargo test --offline --locked` **196 tests passed** (186 baseline + 10 new: `p6_cli` 8, `p6_daemon` 2); clippy `-D warnings`; release build; `bash scripts/m3-offline-check.sh` `M3 OFFLINE CHECK: OK`; `bash scripts/m4-offline-check.sh` `M4 OFFLINE CHECK: OK` (temp deb `0.2.0-4`); new offline deb `ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb` (450354 B, sha256 `bc751e16b5d4f53c2b938e76fc0b36e9b4c2559058a341975715ca71c18afc80`; Version `0.2.0-4`/Depends `systemd, dkms`/amd64; 13 payload; no static module/`0.1.0`; unpacked `usr/bin/sv --version`=`sv 0.2.0`; default config sha `8648d4a9...` matches `systemd/config.toml`; DKMS 0.2.0 source matches repo). Cargo/`VERSION_LINE` remain `0.2.0`/`sv 0.2.0`; kernel/`dkms.conf` unchanged; old p5-5 `0.2.0-2` deb sha `064f1d46...` and p5-7 `0.2.0-3` deb sha `47fa7174...` unchanged. **Not deployed**: live remains P5-8 `sv 0.2.0-3`/`/usr/bin/sv --version`=`sv 0.2.0`/config `8648d4a9...`/MainPID 78701 healthy/doctor 18/18/`/var/lib/sv` empty/AC=1/no ACPI EC mailbox/no EBUSY/no external load. Evidence `ec/evidence/p6/cli-*.txt`; P6-CLI-1 has no independent L2 verifier yet; Phase 2 deployment/real-machine verification awaits verifier PASS; no P6/P5 full pass or old waiver closure claimed.

- **P5-8 (2026-12-24; real-machine deploy `sv 0.2.0-3` + new defaults
  live + AC-only mild short controlled check with safety stopline early stop/
  cleanup; zero code/kernel/packaging changes; **P5-8 independent L2
  verifier PASS (HEAD `6a6bd82...`, parent `1ea9e2c...`, grandfather
  `2623c87...`, great-grandparent `796cb5c...`; A/B/C/D PASS; no blockers;
  low-severity explanatory observations do not affect acceptance; P5-8-P
  record commit awaits later historical handling)**)**: P5-7 verifier PASS recorded at `796cb5c32206a8abea4f402e220d8e23a2e566c7`
  (parent `e5dc7e4...`; A/B/C/D/E PASS; P5-7-P record commit awaits later
  historical handling). Authorization appended first to
  `docs/authorization.md §5` (append-only, 0 deletions vs `3dba230`).
  Read-only precheck passed (no external llama/bench/cli/strings/opencode
  model or high-CPU load, no 8080/18080 listener, load 0.30, safe temps,
  AC=1, old PID 68981 healthy doctor 18/18/errors clean, old config sha
  `c2b9c0b1...`, old assets unchanged, no `/tmp/p5-8*`). Old config backed up
  to `ec/evidence/p5/p5-8-config-0.2.0-1.toml` (sha `c2b9c0b1...`/133 B/0644
  root:root). Deployment (single EC writer): `systemctl stop sv` (inactive/
  dead/MainPID=0/firmware) -> `rmmod panasonic_ec` (no residue) ->
  `dpkg --force-confnew --install ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`
  rc0 (dpkg installed new conffile `/etc/sv/config.toml`) -> verified
  `sv 0.2.0-3`, `/usr/bin/sv --version` = `sv 0.2.0`, DKMS only
  `panasonic-ec/0.2.0` 56 (zst `a738f1a0...`/decompressed `8e23f064...`/
  srcversion `7B7E06B9...` unchanged), `/usr/src/panasonic-ec-0.2.0` matches
  repo, no 0.1.0 residue, installed unit/sysusers/tmpfiles/udev/modules-load
  match repo, `udevadm` reload/trigger/settle rc0, EPP/no_turbo `0664 root:sv`,
  `/var/lib/sv` + `/run/sv-sentinel` 2775 `sv:sv-ctl` empty, `/etc/sv.conf`
  absent -> `modprobe panasonic_ec`+settle (default firmware/errors clean) ->
  `systemctl start sv` rc0 (ready 1 s). New live healthy defaults: MainPID
  **78701** `sv:sv` UID/GID 974 no CAP/NoNewPrivs=1, active+enabled/running/
  Result=success/NRestarts=0; `/etc/sv/config.toml` sha
  `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`
  (150 B/0644 root:root) byte-identical to `systemd/config.toml`
  (`fan=pi`/`pl=auto`+`vendor_perf=true`/`skin_trust=true`/`tier=auto`/
  `turbo=auto`); state `managed/balanced/17/17/fan=auto:quiet/curve=quiet/
  vendor off/no_turbo=0/errors clean/thermal_trips=0/last_reason=none/
  heartbeat_ok=true` (config fan mode=pi; state fan field actual
  `auto:quiet`); hwmon managed/hb1/mode2/quiet/pl1=pl2=17/cap=17000000/vendor
  off/errors clean; EPP cpu0..7 `balance_performance`; `sv doctor --json`
  18/18 healthy; AC=1/on_battery=false; 15 s stable sampling (6 samples
  12:29:54–12:30:10) no errors/jumps/EBUSY; evidence `p5-8-deploy.txt`,
  `p5-8-post-deploy.txt`. **AC-only mild short controlled check**: 3-core
  `yes` (cpu0/1/2) planned 18 s with 1 s sampling; 3-core load stopped early
  at ~10 s when `rise10_die` safety stopline triggered (sample0->9 +11000 mC
  and sample1->9 +8000 mC both >= +5000 mC threshold; `rise10_vr=+2400 mC`;
  stopline not relaxed) -> script auto-stopped and cleaned only its own 3
  `yes` children (no
  residue/unit/tmp); no errors/thermal_trips/EBUSY/phase/hb/pwm/vendor/
  no_turbo/active anomaly; effective_tier stayed balanced, vendor off, config
  fan mode=pi, actual pwm1/fan duty 0 (recorded; duty>0 not required); did
  not extend load or relax thresholds; post-stop 15 s/6-sample recheck still
  healthy/doctor 18/18; deployment healthy and no failure -> no rollback
  (`p5-8-failure.txt`/`p5-8-rollback.txt` absent); **real-machine vendor
  0xFF/staging 8-core trigger NOT executed per contract/lead safety decision,
  remains unverified/deferred**; evidence `p5-8-short-check.txt`. Online now
  `sv 0.2.0-3`/`sv --version` `sv 0.2.0`/new config sha `8648d4a9...`/boot
  `702e5fdc...`/MainPID 78701/AC=1/no acpi_call/no EBUSY; old config backup
  `p5-8-config-0.2.0-1.toml` sha `c2b9c0b1...`; old debs (p4 `9982aa0a...`/
  p5-5 `064f1d46...`/p5-7 `47fa7174...`) and old evidence/repo clean
  `4b517f6f...` unchanged. **P5-8 independent L2 verifier PASS** (HEAD
  `6a6bd82...`, parent `1ea9e2c...`, grandfather `2623c87...`,
  great-grandparent `796cb5c...`; A/B/C/D PASS; no blockers; low-severity
  explanatory observations do not affect acceptance; P5-8-P record commit
  awaits later historical handling); no claim of P5 full pass, all M0-M6
  fully passed, or old waivers closed; retain all history/waivers/unverified items
  (RTC/suspend/battery/edges, M6-3/M6-4, real `/etc/sv.conf` migration
  fixture-only, RPM/Arch builds, real vendor 0xFF/staging unverified/deferred,
  failure/rollback drills, real interactive/thermal/ACPI/PL-boundary, live A/B/
  old stack/acpi-call/extra kernel/MOK/cli-daemon split, etc.).**

- **P5-7 (2026-12-24; historical time-point: P5-7 verifier PASS `796cb5c...`;
  online old `0.2.0-1`/old config `c2b9c0b1...` was later updated by P5-8 to
  `0.2.0-3`/`8648d4a9...`; offline source/packaging/docs/evidence + read-only
  incident evidence + conditional recovery EXECUTED after external load ended;
  zero deploy/install/kill; online restored old-default healthy state;
  no independent L2 verifier yet [historical wording])**: new default configuration now matches the
  old machine backup (`ec/evidence/m2/old-sv-backup/root/etc/sv.conf`, sha
  `cffe2437c121f63519f8d6e248b8500cdfaead7e3cbabdc2b504fb06f00c3247`,
  12494 B): `fan.mode="pi"`, `pl.mode="auto"`, `vendor_perf=true`,
  `skin_trust=true`, `vendor_min_busy_pct=50`, `vendor_vr_fallback_c=55`,
  `tier/pl/turbo=auto`. The old repo example's `# vendor_perf = false` line
  is the sv-sim characterization baseline; the old machine has active
  `vendor_perf = true` since 2026-11-14, so the machine backup/user decision
  wins (documented in `docs/decisions/2026-12-24-sv-next-defaults-alignment.md`).
  `Config::default().to_toml()` now equals `systemd/config.toml` byte-for-byte
  (`[fan] mode = "pi"`, `[pl] mode = "auto"` + `vendor_perf = true`);
  `[pl]` always emits explicit `vendor_perf = true|false`. `wants_vendor_perf`
  semantics are unchanged: only AC + performance/staging may want vendor
  (battery/balanced/unknown never); safety gates and turbo guard are
  unchanged; `turbo=auto` keeps `no_turbo=0` on AC balanced/performance when
  the guard allows (guard deny still yields 1). Migration maps the old machine
  backup to the new defaults, preserves explicit `vendor_perf=false`, treats
  missing `vendor_perf` as the new default true, and keeps manual `pl_watts`
  valid with `vendor_perf=false` unless `vendor_perf=true` is explicit
  (explicit true + manual still fails closed). Read-only tracked fixture
  `userspace/tests/fixtures/old-machine-sv.conf` is byte-identical to the old
  machine backup (sha `cffe2437...`/12494 B); migration/default tests updated
  and extended. Offline gates all exit 0: `cargo fmt --check`, `cargo test
  --offline --locked` (**186 tests passed**), `cargo clippy --offline --locked
  --all-targets -- -D warnings`, `cargo build --offline --locked --release`,
  `bash scripts/m3-offline-check.sh` (`M3 OFFLINE CHECK: OK`; kernel C/header
  hash unchanged), `bash scripts/m4-offline-check.sh` (`M4 OFFLINE CHECK: OK`;
  temporary deb Version `0.2.0-3`). Packaging is bumped offline to Debian
  `0.2.0-3` (`control.in`, `build-deb.sh` `REVISION=3` default output
  `ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`), RPM Release 3, Arch pkgrel 3;
  Cargo/`VERSION_LINE` remain `sv 0.2.0`; DKMS 0.2.0 sources/`dkms.conf`/
  kernel C/header unchanged. New offline deb: 438088 bytes, sha256
  `47fa7174a0106509c441afa960e32dcad0733ed65e4c52642f448d595d30a320`,
  Version `0.2.0-3`, Depends `systemd, dkms`, 13 payload files, no static
  module/0.1.0, unpacked `usr/bin/sv --version` -> `sv 0.2.0`, DKMS source/
  `dkms.conf`/default config match repo; historical P5-5 `0.2.0-2` deb sha
  `064f1d46...` and evidence untouched; RPM/Arch builds remain unverified
  (tools absent). **Thermal incident / recovery result**: read-only
  `ec/evidence/p5/p5-7-live-incident.txt` records the incident-time boot
  `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/MainPID 875, `phase=firmware`/
  `ownership=firmware`/`heartbeat_ok=false`/`no_turbo=1`/`pl_w=19`/
  `errors.thermal_trips=1`/`last_reason=thermal`/`last_error=safety hold`,
  doctor `ok=true healthy=false` (thermal_trips/last_reason false), incident
  VR 51.75 °C. The initial short-window gate in `p5-7-live-recovery.txt` found
  external `llama-minicpm5.service`/`llama-server` PID 47764 (later PID
  66882, ~550% CPU, model `MiniCPM5-2B-heretic-abliterated-Q4_K_M.gguf`)
  still active, so it was **BLOCKED** (FIRMWARE held, no kill, no recovery
  commands) — that segment is retained as history. After the user confirmed
  llama.cpp was closed, read-only recheck confirmed `llama-minicpm5.service
  inactive/MainPID=0`, no llama-server/llama-bench/llama-cli/strings/model/
  opencode model process, no 8080/18080 listener, load 0.59, safe temperatures
  (VR 25.75 °C, skin 22.15/21.65 °C, die 22.65 °C), AC=1. Recovery executed
  under the authorized gate: `systemctl reload sv` rc0 (managed but historical
  `thermal_trips=1/last_reason=thermal` remained, doctor unhealthy) ->
  `systemctl stop sv` rc0 (inactive/dead/MainPID=0, no daemon, hwmon firmware)
  -> `rmmod panasonic_ec` rc0 (no residue) -> `modprobe panasonic_ec` rc0
  (default firmware/errors clean) -> `systemctl start sv` rc0. **Recovery
  SUCCESS**: new MainPID `68981` (`sv:sv` UID/GID 974, no CAP/NoNewPrivs=1,
  active+enabled/NRestarts=0), state `phase=managed`/`ownership=managed`/
  `tier=auto`/`effective_tier=balanced`/`pl_w=17`/`pl1_w=17`/`pl2_w=17`/
  `fan=auto:quiet`/`curve=quiet`/`no_turbo=0`/all errors 0/`thermal_trips=0`/
  `last_reason=none`/`heartbeat_ok=true`; hwmon managed/hb1/mode2/quiet/
  pl1=pl2=17/cap17000000/vendor off/errors clean; `sv doctor --json` 18/18
  healthy; config sha `c2b9c0b1...` unchanged; `/etc/sv.conf` absent; no
  acpi_call/EBUSY; 15 s / 6-sample stable window (12:08:11–12:08:27) no errors/
  jumps. **Online status after recovery / new package NOT deployed**: live
  boot `702e5fdc...`/MainPID 68981/`sv 0.2.0-1`/online `/usr/bin/sv --version`
  `sv 0.1.0`/DKMS `panasonic-ec/0.2.0` 56/module zst `a738f1a0...`/config sha
  `c2b9c0b1...` (old config fan auto/vendor false) unchanged and healthy; new
  defaults (`fan=pi`, `vendor_perf=true`) and `0.2.0-3` package exist only in
  offline source/package and are NOT deployed [historical time-point; later P5-8 deployed `0.2.0-3`/`8648d4a9...` and new defaults are live]; old repo clean `4b517f6f...`;
  old evidence/old sha/old debs unchanged.
  Evidence `ec/evidence/p5/p5-7-{live-incident,live-recovery,precheck,build,
  fixture-migrate,deb-inspect,final-state,git-check,sha256sum}.txt`.
  **P5-7 has independent L2 verifier PASS (`796cb5c...`; P5-7-P record
  commit awaits later historical handling); historical time-point notes:
  online old `0.2.0-1`/old config `c2b9c0b1...` was later updated by P5-8 to
  `0.2.0-3`/`8648d4a9...`; no claim of P5 full pass, all M0-M6 fully passed,
  or old waivers closed; all history/
  waivers/unverified items remain retained (RTC/suspend/battery/edges,
  M6-3/M6-4, no long soak, real `/etc/sv.conf` migration fixture-only, RPM/
  Arch builds, failure/rollback drills, real interactive/thermal/ACPI
  injection/PL boundary, live A/B/old stack/acpi-call/extra kernel/MOK/
  cli-daemon split; P5-7 deployment + short verification awaits a separate
  contract after verifier PASS).**

- **P5-5 (2026-12-24, source/packaging/docs/evidence offline only; zero system
  writes; no deploy/restart/load)**: aligned repository source/binary version
  to `sv 0.2.0` (`userspace/Cargo.toml`/`Cargo.lock` `0.2.0`, `cli.rs`
  `VERSION_LINE = "sv 0.2.0"`, `p3_cli_read.rs` assertion updated; built
  release binary and unpacked new-package binary both print `sv 0.2.0`) and
  Debian revision to `0.2.0-2` (`control.in`, `build-deb.sh` `REVISION=2`,
  new default output `ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb`; RPM
  `Version: 0.2.0`/`Release: 2`, Arch `pkgver=0.2.0`/`pkgrel=2` synced and
  statically checked only; DKMS source remains `panasonic-ec/0.2.0`; historical
  0.1.0 DKMS cleanup and P4 `0.2.0-1` records retained). `docs/abi.md` restored
  the historical P1 wording token `当前活机仍运行` required by the existing P1
  static check (`m3` regression had been failing on the prior commit).
  Offline gates all exit 0: `cargo fmt --check`, `cargo test --offline
  --locked` (**183 tests passed**), `cargo clippy --offline --locked
  --all-targets -- -D warnings`, `cargo build --offline --locked --release`,
  `bash scripts/m3-offline-check.sh` (`M3 OFFLINE CHECK: OK`), `bash
  scripts/m4-offline-check.sh` (`M4 OFFLINE CHECK: OK`; temporary deb Version
  `0.2.0-2`, Depends `systemd, dkms`, 13 payload files, no static `.ko`).
  New offline deb `ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb` (437316 bytes,
  sha256 `064f1d4625bc248ce7a17078f2ea44dfca0843c97936c0778e612001b3e5b664`;
  `dpkg-deb -f` -> `sv 0.2.0-2 systemd, dkms amd64`; 13 payload, scripts 0755,
  no 0.1.0 payload, default config matches `systemd/config.toml`; extracted
  `usr/bin/sv --version` -> `sv 0.2.0`). **NOT deployed**: nothing installed/
  `dpkg -i`/replaced; live remains boot `702e5fdc-...`/PID 875/`sv 0.2.0-1`/
  online `/usr/bin/sv --version` still `sv 0.1.0` (known constant)/DKMS only
  `panasonic-ec/0.2.0` 56/module zst `a738f1a0...`/decompressed `8e23f064...`/
  srcversion `7B7E06B9BE1E882C9734FB3`/config sha `c2b9c0b1...`/doctor 18/18/
  AC=1/no EBUSY; old evidence/old repo/old debs/old sha unchanged. Evidence
  `ec/evidence/p5/p5-5-{precheck,build,final-state,git-check,sha256sum}.txt` +
  new deb. **User 2026-12-24 supplemental decisions (recorded; do not treat
  deferred items as verified)**: (1) continue low-risk closeout with P5-5
  version alignment first, keep online `0.2.0-1` stable, offline-only changes,
  no unnecessary restart/deploy; (2) RTC self-wakeup/suspend/resume/battery
  cold boot/AC<->battery edges deferred to read-only analysis/test-plan only,
  no suspend/RTC experiment, battery tests marked unverified; (3) 30-60 min
  8-core full-load soak is not run unattended, retain waiver/stop lines; short
  controlled checks not done this stage/deferred; (4) normal rollback/
  reinstall not repeated; no deliberate thermal trip/real over-temp/ACPI
  failure injection/real PL `0`/`0xFF`/`255`; (5) real `/etc/sv.conf`
  migration left for archived-fixture temp-target validation, never change
  online `/etc/sv.conf` or `/etc/sv/config.toml`; (6) RPM/Arch actual builds
  deferred (tools absent, read-only check only); (7) live A/B, restoring old
  stack, reinstalling acpi-call-dkms, extra kernels, MOK not done (weak-
  baseline limitation retained); (8) `cli.rs`/`daemon.rs` split deferred.
  All prior history/waivers/unverified items remain; no P5 full pass/old
  waivers closed/verifier claim for P5-5.

- **P5-6 AC-only closeout + P5-6/P5-5+DOCFIX verifier PASS (2026-12-24;
  read-only analysis + /tmp fixture + docs/evidence/commit; zero system
  writes, no deploy/restart/suspend/RTC/wakealarm or wakeup-source write/
  load/network)**: **P5-6 + P5-6-DOCFIX independent L2 verifier PASS** at HEAD
  `08c0f9df20b7dfa7fcef63d8191842230055b86f` (parent
  `620e11a3b4cc2ef0fccd7ff92d2ed4beefd29309`; grandparent
  `60d819f52b68700871798dc261c28a3464228c14`; A commit/scope/chain, B RTC/
  fixture/RPM raw evidence, C online read-only live/old assets, D docs/
  authorization all PASS; no blockers, no system anomaly; low-severity text
  observations do not affect acceptance; the P5-6-P record commit itself
  awaits later historical handling; no P5 full pass / all M0-M6 fully passed /
  old waivers closed). Commit/evidence status (complete): P5-6 main commit
  `620e11a...` (parent `60d819f...`) + P5-6-DOCFIX `08c0f9d...` (parent
  `620e11a...`) both independent commits (no amend) + non-force pushes; post
  `p5-6-git-check.txt`/`p5-6-final-state.txt` and `p5-6-sha256sum.txt`
  completed; nine-group sha verify (p5-6 + old eight groups p5/p5-2/p5-3/
  p5-4/p5-4b/p5-3b/p5-final/p5-5) exit 0; P5-6-P refreshes final evidence
  hashes (see `ec/evidence/p5/p5-6-verifier-pass.txt` and the p5-6 sha file).
  **P5-5 + DOCFIX independent L2 verifier PASS** at HEAD `60d819f...` (parent
  `bf39c4b...`; A/B/C/D PASS; no blockers; low-severity observations do not
  affect acceptance; source/new packages `0.2.0`/`0.2.0-2` offline only;
  **live still `sv 0.2.0-1`, online `/usr/bin/sv --version` still
  `sv 0.1.0`, P5-5 new package NOT deployed**).
  **RTC read-only analysis** (P5-3A raw `ec/evidence/p5/p5-3-suspend-resume.txt`
  unchanged; no suspend/RTC/wakealarm/wakeup-source write; still deferred/
  unverified): +60 s alarm target `1798030432`, actual wake `1798030428.9`
  (56 s PM entry/exit), wakealarm still `[1798030432]` unconsumed, `/proc/
  driver/rtc` alarm_IRQ=yes/alrm_pending=no, RTC wake counters all 0, IRQ8
  rtc0 count=0, PNP0B00:00/alarmtimer wakeup `event_count=0`,
  `pm_wakeup_irq=1` i8042, IRQ1 i8042 count=551, serio0 `event_count=535`,
  20:53:51 cinnamon/keyring activity -> **RTC self-wakeup not confirmed/
  failed; evidence points to IRQ1 i8042/input early wake** (no extrapolation
  to exact key/user action or whether RTC would fire with inputs quiet);
  **M6-4 RTC waiver remains open**. Current read-only wakeup enumeration:
  `/proc/acpi/wakeup` enabled PEG0/RP08/GLAN/XHCI/TXHC/TDM0/TRP0/LID0;
  `/sys/class/wakeup/*` 66 entries all wakeup_count=0; serio0 and rtc0
  `power/wakeup=enabled` 0644 root:root; USB 3-3 enabled, 3-10/usb1..4
  disabled; wakealarm empty; `mem_sleep=[s2idle]`; `state=freeze mem disk`;
  `/usr/sbin/rtcwake` present; nothing written. Future reversible plan
  documented (only with user physically present and separate authorization:
  temporarily disable input wake sources while keeping lid/power-button
  fallback, +90 s alarm readback without pre-suspend clear, single `systemctl
  suspend`, prove RTC wake via PM entry/exit duration + wakealarm consumption
  + IRQ8/rtc0 wakeup_count + PNP0B00/alarmtimer event + `pm_wakeup_irq` with
  serio0 event_count unchanged, FIRMWARE hold, explicit SIGHUP recovery,
  restore every wake source, stop line/manual power-button fallback); not
  executed; RTC self-wakeup/battery/edges remain unverified.
  **Archived legacy config fixture temp migration** (never touched `/etc`;
  fixture temp target only): source read-only `/root/sv1/sv/systemd/
  sv.conf.example` sha256
  `6d043dfea7a3297dd7431bb51770f2a0645ec79ae75b0d9d9a15084c6a1a2c85` (12499 B);
  installed `/usr/bin/sv config migrate` in `/tmp/p5-6-mig-p7urz8`: dry-run
  rc0 zero files created/no overwrite/errors=[] (3 warnings: `dry_run`,
  `interval`, `socket` no equivalent); actual rc0 target.toml 131 B sha256
  `1b8e42c3546326bdcc26d4e0683e4413c6949ebd2392e7b707a81e58acd82dae`,
  `old.conf` retained, `old.conf.bak` byte-identical, target bytes == dry-run
  `toml`, `tomllib` parse OK (`fan.mode=pi`; default-equal values omitted as
  normal mapping); `/etc/sv/config.toml` sha `c2b9c0b1...` unchanged before/
  after, `/etc/sv.conf` absent before/after, `/etc/sv` only config.toml,
  `/tmp/p5-6-*` cleaned. Real `/etc/sv.conf` migration still unverified.
  **RPM/Arch tools read-only check**: `rpmbuild`/`rpm`/`rpm2cpio`/`makepkg`/
  `bsdtar` all ABSENT (same as P5-5); no build attempted, no package install/
  network; static `bash -n` on PKGBUILD/sv.install rc0 and version fields
  `0.2.0`/2; RPM/Arch actual build remains unverified.
  **User 2026-12-24 supplemental decisions (retained; do not treat deferred
  items as verified)**: RTC self-wakeup/suspend/resume/battery cold boot/
  AC<->battery edges deferred (read-only analysis/plan only; battery tests
  marked unverified); no unattended 30-60 min full-load soak, keep M6-3 and
  M6-4 waivers; no deliberate thermal trip/real over-temp/ACPI injection/real
  PL `0`/`0xFF`/`255`; normal rollback/reinstall not repeated; real `/etc/sv.conf`
  migration only via fixture temp target; live A/B, old stack restore,
  acpi-call-dkms reinstall, extra kernels, MOK not done (weak-baseline
  limitation retained); `cli.rs`/`daemon.rs` split deferred.
  Offline live unchanged (boot `702e5fdc...`/PID 875/`sv 0.2.0-1`/online
  `/usr/bin/sv --version` `sv 0.1.0`/DKMS `panasonic-ec/0.2.0` 56/module zst
  `a738f1a0...`/config `c2b9c0b1...`/AC=1/managed balanced 17/17/no_turbo=0/
  errors clean/doctor 18/18); all history/waivers/unverified items retained;
  do NOT claim P5 full pass / all M0-M6 fully passed / old waivers closed /
  P5-6-P commit reviewed.

- **P5-FINAL-P (2026-12-24, docs/evidence/commit only; zero system writes;
  records the final independent L2 verifier re-review PASS for P5-FINAL
  `e22a35d8229e305c7e4b91a1ca9566acfd580863` [parent `26ae3b6...`; A/B/C/D PASS;
  no must-fix items; only 3 low-severity non-blocking text observations]; this
  P5-FINAL-P record commit itself [parent `e22a35d...`] awaits later historical
  handling; do NOT claim the P5-FINAL-P commit was reviewed or P5 full pass /
  all M0-M6 fully passed / old waivers closed)**: P5 authorized real-machine staged
  verification and documentation closeout completed for the verified subsets
  listed below; retained waivers/unverified items are NOT claimed passed.
  Stage final status/verifier records (historical FAIL->fix->PASS chains
  retained): P5-0 offline final check completed (zero system writes; 183
  tests); P5-1 real upgrade/switch + read-only verification, independent L2
  verifier PASS `29df6b05ee9f6aa85313955f0368c62422ea948f` (parent `8fd345c...`,
  no blockers). P5-2 controlled EC-write specialist: initial L2 verifier FAIL
  (documentation/evidence-summary factual accuracy only) -> VFIX -> fast
  independent verifier PASS, final commit
  `f488fb10ff1ec74c3de0264e38ff97ff91211205` (parent `a74b4d76...`).
  P5-3A suspend/resume + MANAGED rmmod handback: overall PARTIAL (s2idle
  suspend/resume 56 s/FIRMWARE hold/SIGHUP recovery/rmmod handback PASS; RTC
  self-wakeup not confirmed/failed, M6-4 RTC waiver remains open); independent
  L2 verifier PASS `3dba230086b323c2de3bdedce95f437bc8de5aad` (parent
  `f488fb1...`, functional PARTIAL). P5-3B cold-boot: initial independent L2
  verifier FAIL (only B raw-evidence factual labeling + D docs/authorization
  accuracy; A/C/P5-3B-2 AC-online cold-boot part PASS; no system/security
  anomaly) -> ERRATA `26ae3b6ce5aac74791abe3ac0cbed0d6ebc7f5b8` (parent
  `81f81eaf...`) -> re-review PASS at `26ae3b6...` (ERRATA-corrected P5-3B
  record only: AC-online cold boot boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`
  PID 875 passed read-only acceptance; boot `5592f300-...` PID 853 was
  AC-online cold boot + ~07:20 battery runtime after unplug, NOT battery cold
  boot; boot `63e43057-...` PID 815 was true battery-powered boot but the
  07:37:36-07:39:05 battery-window policy values were not sampled;
  battery-profile cold-boot policy values not directly measured/pending,
  AC<->battery real-time edges unobserved; history FAIL retained); do not
  claim the whole P5-3B branch/P5 full pass/old waivers closed. P5-4A (+IR)
  rollback `0.2.0-1`->`0.1.0-2`->reinstall `0.2.0-1` + CLI temp-file migrate:
  initial independent L2 verifier FAIL (only C current live at that time:
  post-commit external llama-server 269881 -> thermal trip/safety-hold; IR-1
  first recovery PID 279256 then external concurrent CPU sysfs writes caused
  EBUSY safe FIRMWARE; IR-2 recovery healthy MainPID 284949 at that time) ->
  re-review PASS `86c8c928897883b2e5fab54d1599c24c5f3232f7` (parent `dcba7a1...`;
  A/B/C/D PASS; 2 low-severity doc nits fixed); recorded in P5-4A-P
  `113ca86...`; history FAIL/IR retained. P5-4A-P docs/verifier record PASS.
  P5-4B controlled CPU-load soak: STOPLINE early stop (condition at sample
  n=11 elapsed 10.969 s `rise10_die>=5000(49000-41000)`; STOPLINE log 11.418 s;
  soak duration 12.195 s [unit wall 12.214 s]; 10 s window trigger valid;
  did not reach 1800 s; no thermal trip/no recovery); subsequent independent
  L2 verifier PASS (HEAD `d43dbbf0e76ccb887928920a05b65514017a7ed9`, parent
  `113ca86...`; 3 low-severity doc blemishes fixed in P5-4B-P; soak <1800 s,
  M6-3 long-soak waiver retained); recorded in P5-4B-P `853774ac...`. Commit
  chain: `... -> 853774a -> ad95c2b -> f939bfa -> dc36d81 -> 81f81ea ->
  26ae3b6 -> e22a35d (P5-FINAL) -> P5-FINAL-P record commit (this round;
  parent e22a35d...)`. Current live (read-only):
  boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a` (uptime -s 2026-12-24 07:58:11),
  MainPID 875 `/usr/bin/sv daemon` `sv:sv` 974 no CAP,
  enabled/active/running/Result=success/NRestarts=0, AC=1/BAT1 Full/100/
  on_battery=false, state managed/ownership managed/effective_tier balanced/
  pl_w=17/pl1_w=17/pl2_w=17/curve quiet/vendor_perf off/no_turbo=0/
  heartbeat_ok=true/errors acpi=0 invalid=0 watchdog=0 thermal_trips=0/
  die_source=ok/last_reason=none/drift_count=0, EPP cpu0..7
  `balance_performance` 0664 root:sv, `intel_pstate/no_turbo=0` 0664 root:sv,
  governor powersave, `sv doctor --json` ok=true healthy=true 18/18, read-only
  CLI status/status --json/--version exit0 (`sv 0.1.0` known constant);
  `sv 0.2.0-1`, DKMS only `panasonic-ec/0.2.0, 7.0.0-56-generic` installed,
  module zst sha `a738f1a0...`/decompressed `8e23f064...`/srcversion
  `7B7E06B9BE1E882C9734FB3`, config sha `c2b9c0b1...` 0644 root:root,
  `/etc/sv.conf` absent, no `acpi_call`//proc/acpi/call, old stack not
  restored; old repo clean `4b517f6f...`, old evidence counts unchanged
  (m0=8/m1=39/m2=115/m3=22/m4=68/m5=1/m6=49/p1=11/p2=13/p3=16/p4=21), old
  debs unchanged, six old sha groups verify exit0. Retained waivers/unverified
  (all retained, none claimed passed): M6-3 long soak not reaching 30-60 min/
  1800 s (P5-4B 12.195 s early stop-line); M6-4 RTC self-wakeup not confirmed/
  waiver open (P5-3A no second suspend); battery-profile cold-boot policy
  values not directly measured/pending + AC<->battery real-time edges
  unobserved; real `/etc/sv.conf` migration unverified (file absent, only
  installed-CLI temp-file migration verified); failure-recovery/rollback drill
  not drilled; real `off/on/autostart/menu/follow`, heating/real over-temp/
  critical/ACPI failure injection, real PL `0`/`0xFF`/`255` (offline only),
  `0x79` readback (no sysfs attribute), `pl_active` direct readback,
  `systemd-analyze security` 0.2.0, RPM/Arch actual builds unverified; M3 G
  skipped items, M2 carry-over/old-stack restore, M5 upstream not submitted/
  `sv-tray` deferred, security exposure items (`ProtectKernelTunables`
  disabled by design etc.), PPD/real power state, MOK/Secure Boot, weak
  `tests/m3/check_static.py` check retained; `/usr/bin/sv --version` still
  prints `sv 0.1.0` (known constant; package is `0.2.0-1`). Conclusion: P5
  authorized real-machine staged verification and documentation closeout
  completed for the verified subsets listed (waivers/unverified retained);
  final independent L2 verifier re-review PASS for P5-FINAL
  `e22a35d8229e305c7e4b91a1ca9566acfd580863` recorded in P5-FINAL-P (A/B/C/D
  PASS; no must-fix items; only 3 low-severity non-blocking text observations;
  P5-FINAL scope only; P5-FINAL-P record commit itself awaits later historical
  handling); do NOT claim P5 full pass / all M0-M6 fully passed / old waivers
  closed / P5-FINAL-P commit reviewed.

- **M0/M1**: completed (contract/corpus; M1 read-only module built and
  real-machine read-only acceptance passed earlier).
- **M2**: offline implementation and real-machine steps 0–6 passed; **M2 complete
  gate is still not closed** (old-stack recovery drill not executed; other
  carry-over hardware checks remain unverified).
- **M3**: offline implementation/self-check verifier PASS; real-machine
  low-risk subset A/B/C/E/F passed, **G items SKIPPED** (real suspend/resume,
  AML failure injection, real over-temperature, reboot/shutdown notifier);
  **M3 is not marked completely passed**.
- **M4**: offline implementation (core/config/daemon/CLI/sysfs), systemd/udev
  files, packaging skeletons, offline `.deb` build, docs and offline gate are
  complete; M4-5 verifier fixes (`7e2e076`) were accepted by the offline
  verifier (`a141b1f`). M4-6A/6B real-machine deployment, permissions, service,
  CLI smoke, `systemd-analyze security` (3.9 OK), fault drills (invalid-config
  SIGHUP, stop/start, SIGKILL clean restart, watchdog handback + safety gate +
  explicit SIGHUP, module reload cleanup), 33.2 min soak (1994 s, 384 samples,
  0 alerts, MainPID/NRestarts stable, errors clean), rollback/purge, reinstall
  and 3 min post-reinstall observation were executed and passed. **The final
  independent verifier PASSED M4 (accepting `916ff70`/M4-6E document closure;
  M4-6 real-machine/code/evidence/current live state PASS). M4 is closed as
  "passed with explicitly retained waivers/carry-over" (waivers are not
  claimed as passed)**: cold-boot/reboot udev/`no_turbo` timing; real
  higher-load/long-duration thermal soak; M3 G skipped items (real
  suspend/resume, AML injection, real over-temperature, reboot/shutdown
  notifier); M2 carry-over/old-stack recovery-drill waiver (old stack not
  restored); RPM/Arch static-only (not actually built); security exposure items
  (`ProtectKernelTunables` disabled by design etc.); PPD/real power-state
  unverified; `tests/m3/check_static.py` weak check; other M2 hardware items.
  The new `sv` stack is currently enabled/active, managed with clean
  errors/doctor healthy; the old stack remains uninstalled and was not
  restored. **M2/M3 are still not marked completely passed** (M3 G items and
  M2 carry-over remain open). The cold-boot/reboot udev/`no_turbo` timing
  waiver was later closed by M6D (real 56 cold boot); the other waivers above
  remain retained.
- **M5**: document/report closeout completed — added `docs/upstream.md`
  (upstream kernel patch-channel organization; not submitted upstream, no
  upstream account/email flow executed) and `docs/test-report.md`
  (2026-12-23 real-machine test report; M1–M4 based on existing evidence,
  later updated with M6 closeout); optional `sv-tray` decided
  **deferred/not implemented** (optional/non-core; avoids new GUI/system
  dependencies and maintenance/security surface). M5 has no pending verifier;
  no code/system changes.
- **M6 (final real-machine closeout + DKMS 0.1.0-2 packaging)**:
  - **M6-1 PASS**: removed only `/etc/modules-load.d/acpi_call.conf` (backup in
    evidence, sha `8ac9c63a...`); `acpi-call-dkms` was autoremoved by the user
    and not reinstalled; 56 cold boot confirmed `acpi_call` not loaded,
    `/sys/module/acpi_call` and `/proc/acpi/call` absent.
  - **M6B PASS (M6B historical time point; independent verifier)**: `sv 0.1.0-2`
    (`Depends: systemd, dkms`), DKMS-only packaging (no static `.ko`), postinst
    registers/builds/installs `panasonic-ec/0.1.0` for the running kernel, added
    `prerm`/`postrm` cleanup, upgrade removes old `extra` module; at the time
    (M6B) modules were at
    `/lib/modules/7.0.0-{48,56}-generic/updates/dkms/panasonic-ec.ko.zst`
    (then 48 sha `5f5ba5d1...`, 56 sha `64cbf0d6...`/decompressed `21fc3a62...`;
    48 was later purged by the user on 2026-12-23 07:59, current only 56);
    new deb `m6b-sv_0.1.0-2_amd64.deb` sha
    `d4cb6b980af7763a7363fd19dac5a3deab503502e2ea262018f4a66b53f170b9` was
    installed/upgraded/idempotently verified; `bash
    scripts/m4-offline-check.sh` (run at M6B on kernel 48) exited 0 `M4
    OFFLINE CHECK: OK`; RPM/Arch remain static-only (Arch/RPM DKMS removal
    ordering recorded as a known static limitation).
  - **M6C/M6D PASS (M6C/M6D historical time point, 48 still present then;
    independent verifier)**: delayed reboot scheduled with
    `shutdown -r +3` after read-only precheck (boot_id unchanged until check);
    real cold boot entered `7.0.0-56-generic`, new boot_id
    `a75266d8-4ebb-4ab9-8afd-14ffe256279d`; `systemd-modules-load` inserted
    `panasonic_ec` at 07:22:50 before `sv.service` started at 07:22:52;
    MainPID 848 `sv:sv` (UID/GID 974) no CAP, NRestarts=0, managed/heartbeat1/
    errors clean/die_source=ok/last_reason=none, doctor healthy; hwmon6 write
    attrs and `no_turbo` `0664 root:sv`, read `0444 root:sv`, sv-group write
    test rc 0; initial battery policy power-saver/10 W/no_turbo=1/quiet, then
    AC re-plugged -> balanced/17 W/no_turbo=0/on_battery=false; at that time
    48 kernel/headers were kept installed as Advanced fallback (later purged
    by the user on 2026-12-23 07:59; current only `7.0.0-56-generic`, no 48
    fallback); **cold boot/reboot udev/`no_turbo` timing waiver closed**.
    Observations: Secure Boot
    disabled/Setup Mode and local MOK key not enrolled -> module taints/
    `module verification failed` log (signed by mint key but not trusted);
    early `die_source` warning recovered to ok; early `systemd-modules-load`
    journal records lack `_SYSTEMD_UNIT`; unrelated `ucsi_acpi PPM init
    failed`; `/usr/bin/svlc` is a vlc-plugin-skins2 file (not old-stack
    residue).
  - **M6-3 NOT MET (waiver retained)**: 8-core full-load soak hit the VR
    hard stop line (51.25 degC >= 51 degC) at elapsed 185.3 s and the monitor
    safely stopped the load cgroup; did not reach 30-60 min/>=340 samples
    (51 samples/250 s total incl. cool-down). Observed tier balanced->
    performance @10 s, PL 17->20 W @10 s, PL 20->19 W @180 s; after stop
    performance->balanced/PL 19->17 W; curve/no_turbo not switched (below
    switch lines); errors stayed clean, no new journal/kernel errors/trips;
    final managed/balanced/quiet/17 W/no_turbo=0/doctor healthy. Not a code
    defect; no threshold change/forcing.
  - **M6-4 PARTIAL (waiver retained)**: real s2idle suspend/resume occurred
    (`PM: suspend entry` 06:32:42 -> `PM: suspend exit` 06:38:35); post-wake
    held FIRMWARE (ownership=firmware/heartbeat=0/pwm1_enable=3/curve=cool,
    errors 0/0/0/0/die_source=ok/last_reason=resume, no auto-managed), and
    explicit `systemctl reload sv` (SIGHUP, not restart) restored managed/
    heartbeat=1/errors clean/doctor healthy stably (same PID 440540). RTC
    controllable auto-wake was **not verified** (alarm +45 s read back valid,
    but suspend returned immediately/same-second alarm clear, actual sleep
    ~353 s, wake source unclear); state frozen snapshot `last_reason=suspend`
    vs sysfs `resume` and AC/online 1->0 change recorded (orchestrator did not
    change power state; later AC re-plug returned to balanced/17 W).
  - **M6F doc-only closeout (2026-12-23)**: after the user purged
    `linux-image-7.0.0-48-generic`/`linux-headers-7.0.0-48-generic` at 07:59
    (after M6D cold boot), read-only checks confirmed current state is
    `7.0.0-56-generic` only, DKMS only `panasonic-ec/0.1.0, 7.0.0-56-generic,
    x86_64: installed`, GRUB 56-only (no 48 fallback), `acpi_call` not loaded/
    `/proc/acpi/call` absent; docs aligned to current 56-only state while
    keeping M6B/M6D 48 records as historical time points. No evidence/system/
    code/packaging change, no kernel reinstalled (M6F creates no evidence
    file; `ec/evidence/m6/` stays 49 files recursively).
  - Historical live (2026-12-23, P5-1 前 read-only): `/root/sv-next` ran
    `sv 0.1.0-2` on `7.0.0-56-generic`, boot_id `a75266d8-...`, PID 848
    `sv:sv` no CAP, NRestarts=0, enabled+active, hwmon6, DKMS only
    `7.0.0-56-generic` installed, managed/balanced/17 W/no_turbo=0/quiet/errors
    clean/doctor healthy, AC online=1/BAT1 Full/100; **no 48 kernel/headers/
    module and no 48 fallback boot entry** (48 purged by user 2026-12-23 07:59
    after M6D cold boot; no kernel package reinstalled — risk noted); old stack
    remains uninstalled/backup untouched/not restored; `acpi_call`/`/proc/acpi/
    call` absent. At the P5-1 time point live was `sv 0.2.0-1`/
    `panasonic-ec/0.2.0`, MainPID 196762 `sv:sv` no CAP, doctor 18 checks
    healthy; at the P5-2 final time point MainPID 212268; at the P5-3A-2 time point
    MainPID was 239680; at the P5-4A-1 time point
    MainPID was 261676; at the P5-4A-IR-2/P5-4B time point MainPID was 284949
    (unchanged through P5-4B; P5-4B-1 stop-line condition was met at sample n=11 (elapsed 10.969 s;
    STOPLINE log 11.418 s; soak end 12.195 s [unit wall 12.214 s]),
    no thermal trip/no recovery); after the P5-3B/P5-3B-2 reboots the current
    live is boot_id `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a` (reboot
    2026-12-24 07:58:11) MainPID **875** `sv:sv` (UID/GID 974, no CAP,
    NoNewPrivs=1, Seccomp=2), AC=1/BAT1 Full/100/on_battery=false,
    managed/balanced/17/17/quiet/vendor off/no_turbo=0/errors clean, doctor
    18/18 — see the P5/P5-1, P5-2, P5-3A, P5-3B/P5-3B-2, P5-4A, P5-4A-IR and
    P5-4B bullets below.
  - **Not all milestones M0–M6 are claimed fully passed**: M6-3/M6-4 waivers
    and M2/M3/M4 retained carry-over (except the closed cold-boot timing
    waiver) remain; **P5-4B soak did not reach 1800 s (STOPLINE early stop),
    M6-3 long-soak waiver retained; P5-4B subsequently passed independent L2 verifier re-review (HEAD=d43dbbf..., parent 113ca86...; P5-4B execution/evidence/docs PASS; soak did not reach 1800 s, M6-3 long-soak waiver retained; 3 low-severity blemishes fixed in P5-4B-P: errata corrects high_n summary to raw n=1/8/9/10 high_n=1/high_maxc=1% [1% CPU transient only, never >=80% CPU for 10 ticks, stop-line not triggered], exact timing/window wording, tasks stale progress updated; P5-4A-P doc fix/record also received verifier PASS, P5-4A+IR PASS 86c8c92... historical record retained)**;
    M5 docs completed (no pending verifier), `sv-tray` deferred/not
    implemented, no upstream patch/email submitted.
- **P4 (offline, 2026-12-23; independent verifier PASS `8fd345c`, 183 tests)**:
  systemd/udev/sysusers/tmpfiles (`sv-ctl` group, `/var/lib/sv`, EPP
  permission-only rule, tmpfiles 4 active lines without pre-created
  `manual-fan`), `sv 0.2.0-1`/DKMS `panasonic-ec/0.2.0` Debian deb (payload 13,
  no static `.ko`; `preinst` cleans old `panasonic-ec/0.1.0` DKMS before dpkg
  removes old source; `postinst` assertions/install/verify + optional default
  config migrate; RPM/Arch static only) and `FsBackend::write_atomic` O_EXCL +
  unique-suffix retry. P4 is purely offline: it did not install/upgrade/
  rollback/deploy on the real machine; P4 real-machine upgrade/switch was
  executed and read-only verified by P5-1 (P4 real-machine rollback/purge not
  executed/drilled). Do not claim the full P4 real-machine install/upgrade/
  rollback flow passed.
- **P5-0/P5-1 (2026-12-23)**: P5-0 offline final check (183 tests, `m3`/`m4`
  offline gates) and P5-1 real-machine upgrade/switch + read-only verification
  completed (`sv 0.1.0-2` -> `sv 0.2.0-1`/`panasonic-ec/0.2.0`, kernel
  `7.0.0-56-generic`, DKMS only 0.2.0 installed, module zst sha `a738f1a0...`);
  P5-1 historical time point live MainPID 196762 `sv:sv` no CAP,
  managed/balanced/17 W dual 17/17, EPP/`no_turbo` `0664 root:sv`, `doctor`
  18 checks healthy, default `/etc/sv/config.toml` unchanged (sha
  `c2b9c0b1...`), rollback not triggered, old `sv` stack not restored, old
  evidence/old repo/old debs unchanged; P5-1 was later reviewed PASS by the
  independent L2 verifier (`29df6b05...`, parent `8fd345c...`, no blockers);
  at the P5-1 time point P5-2+ (controlled EC writes/faults/RTC/reboot/soak/
  rollback drill) was not executed; evidence `ec/evidence/p5/`.
- **P5-2 (2026-12-23, controlled EC-write real-machine specialist; P5-2-C-1
  doc sync + C-2 commit/push; P5-2 passed the fast independent verifier:
  final commit `f488fb10ff1ec74c3de0264e38ff97ff91211205`, parent
  `a74b4d76c7f7a4b8c29ac1d5472e668333f68fff`, history chain
  `29df6b0`/`8bfd8e1`/`a74b4d7`/`f488fb1`; retained history: initial L2
  verifier FAIL (documentation/evidence-summary factual accuracy only,
  low-medium doc-only; real-machine execution/stop-line/rollback/matrix+raw
  logs/current live/commit/scope/old assets/authorization all PASS; no
  real-machine re-run needed) -> VFIX fix `p5-2-verifier-fix.txt` -> fast
  verifier PASS; do not claim full P5 pass or old waivers closed)**:
  P5-2-A authorization/precheck/rollback plan (zero writes); P5-2-B steps 0–4
  passed (stop `sv` -> FIRMWARE non-MANAGED reject -> MANAGED takeover -> curve
  quiet/cool/bad reject -> manual `_FSL` 1/50/100, release, same-value PL 17/17
  write does not change pair and does not release manual `_FSL`)
  and then hit one **unplanned watchdog stop-line event** because two
  independent shell calls were >15 s apart (last HB 19:19:52 -> ~19:20:07
  auto firmware -> 19:20:10 HB EPERM; `watchdog_timeouts` 0->1,
  `last_reason=watchdog`, firmware/mode3/cool/hb0/pwm1=0/vendor off/pen1,2
  0x0, other errors 0, temps low); the matrix was stopped immediately per the
  hard stop line (steps 5–8 not run in B), counts cleared via firmware
  `rmmod`/`modprobe` and `systemctl start sv` restored health (then PID 205150);
  rollback not triggered (no `p5-2-rollback.txt`); B raw record kept unchanged.
  **P5-2-B2 corrective round** ran the remaining matrix in one single
  continuous script (42 heartbeat writes all exit 0: 41 HB log lines + 1
  explicit WRITE heartbeat=1; 40 HB gap records max 1284 ms, no >15 s gap;
  B2 44 WRITE lines = 19 exit 0 + 25 expected rejects): steps 5–7 + planned step 8
  passed — PL pair 10/17 -> 10/10 -> 17/10 -> 17/17 -> 17/20 ->
  `power1_cap=12000000` -> 12/12; 18 safe invalid writes (`2`/`21`/`abc`/
  `3.5`/`12x`/multi-newline) all exit 1 EINVAL zero writes; vendor on/off
  interaction/idempotence/illegal rejects; explicit `ownership=firmware`
  handback and FIRMWARE rejections zero writes; planned watchdog (~16 s,
  timeout 15 unchanged) -> firmware/mode3/cool/hb0/pwm1=0/vendor off/pair
  17/20, `watchdog_timeouts` exact 0->1, `last_reason=watchdog`;
  `CEFM/EPLE/PEN1/PEN2` observed only as read-only attributes/AML state
  (never claimed as `0x79` register readback); max temps: B2 skin temp2/3
  24.75/24.25 degC, full P5-2 incl B baseline skin temp2/3 25.25/24.75 degC,
  VR temp4 30.65 degC and die coretemp 41 degC throughout; all far below
  42/51/88 degC stop lines; no PL 0/0xFF/255 sent. Restore: firmware
  `rmmod`/`modprobe` then `systemctl start sv` -> MainPID at the P5-2 final
  time point **212268** `sv:sv` (UID/GID 974, no CAP, NoNewPrivs=1),
  active/enabled/Result=success/NRestarts=0, managed/balanced/17/17/quiet/
  vendor off/no_turbo=0/errors clean, doctor 18/18 healthy, read-only CLI
  exit 0, config sha `c2b9c0b1...` unchanged, `/etc/sv.conf` absent, old
  evidence/old repo/old debs unchanged; rollback not triggered; `sv --version`
  still prints `0.1.0` (known constant). Unverified/not executed (P5-2 time point): P5-3A/P5-3B/
  P5-4 (P5-3A results in the next bullet, P5-4A in the following bullet,
  P5-4B attempt/early STOPLINE in the P5-4B bullet), real `off/on/autostart`/menu/follow,
  load/heating, real over-temp/critical/ACPI failure injection, real-machine
  PL 0/0xFF/255 rejection (offline only), `0x79` readback, `pl_active` direct
  readback, real `/etc/sv.conf` migration, failure-recovery/rollback drill,
  `systemd-analyze security` for 0.2.0, RPM/Arch actual builds. Evidence
  `ec/evidence/p5/p5-2-*`.
- **P5-3A (2026-12-23, new-stack suspend/resume (RTC self-wakeup) + MANAGED
  `rmmod` handback; L2 real machine; P5-3A overall PARTIAL; P5-3A later
  passed the independent L2 verifier (`3dba230...`, parent `f488fb1...`;
  functional conclusion PARTIAL))**: P5-3A-0 authorization/precheck/rollback plan
  (zero writes; `mem_sleep=[s2idle]`, wakealarm empty,
  `/proc/driver/rtc alarm_IRQ=no`, RTC wakeup path
  `/sys/class/rtc/rtc0/device/power/wakeup=enabled`, AC online=1, baseline PID
  212268 healthy, config sha `c2b9c0b1...`, old assets unchanged). P5-3A-1
  single real s2idle suspend/resume: +60 s alarm set (target epoch
  `1798030432`), journal `PM: suspend entry (s2idle)` 20:52:52 -> `PM: suspend
  exit` 20:53:48 (**56 s**, boot_id unchanged, suspend_stats.success 0->1,
  `last_hw_sleep=53248852 us`); post-wake FIRMWARE hold passed (same PID
  212268 active/NRestarts=0, no auto-managed; hwmon all 3 samples
  ownership=firmware/pwm1_enable=3/curve=cool/hb=0/pwm1=0/vendor off/pl1=pl2=17/
  cap=17000000/errors clean/last_reason=resume; state.json sample 1 20:53:49 was
  still the pre-suspend frozen snapshot timestamp=4745/phase=managed/
  heartbeat_ok=true/last_reason=none/die_c=52 stale (not a measured stopline
  value; status in-memory state already firmware), sample 2-3 20:53:51/52
  updated to phase=firmware/last_error `safety hold ... last_reason=resume`
  consistent with sysfs; 3 stopline checks stopline_ok=true die=41000/40000/
  42000 m°C, skin<=31.55 °C, VR<=35.35 °C, telemetry die_c 41-42 °C/coretemp
  38 °C, all far below 43/52/90 °C stop lines); explicit
  `systemctl reload sv` (SIGHUP, not restart) restored managed/balanced/17/17/
  quiet/vendor off/no_turbo=0/errors clean/`last_reason=resume`/doctor 18/18
  with the same PID within <=10 s (5 stable samples ~10 s). **RTC self-wakeup
  NOT confirmed / failed**: wake at 20:53:48.9 was ~3.1 s before the alarm
  target, wakealarm still `1798030432` unconsumed, IRQ8 `rtc0` count=0, RTC
  wakeup source entries PNP0B00:00 (x2) event_count=0/active_count=0/
  last_change_ms=0 and rtc0 wakeup_count=0/wakeup_active_count=0/
  wakeup_last_time_ms=0, `pm_wakeup_irq=1` (i8042), `serio0` event_count=535,
  20:53:51 cinnamon-screensaver-pam-helper activity -> wake source points to
  IRQ1 i8042/serio0 keyboard input, not RTC alarm; per hard stop line no
  second suspend and P5-3A-1 step 6 not executed; safe recovery stop sv ->
  rmmod 0.2.0 exit 0 no residue -> modprobe default firmware/errors clean ->
  start sv new PID 236232 healthy/doctor 18/18; no rollback (no
  `p5-3-rollback.txt`). **P5-3A-2 MANAGED `rmmod` handback PASS** (no second
  suspend): stop sv -> single continuous shell `managed` write 72 ms ->
  `heartbeat=1` 3 ms -> read back managed/mode2/cool/hb1/errors clean ->
  `rmmod panasonic_ec` rc 0 101 ms (**201 ms from managed write start to
  rmmod start, <15 s**); post-rmmod no `/sys/module/panasonic_ec`/
  `/sys/devices/panasonic_ec`/hwmon6/`/dev/panasonic_ec`/`/proc/modules`
  residue, dmesg 0 new lines/no errors, no `acpi_call` (handback/errors cannot
  be read back after rmmod; evidence is exit 0/no residue/dmesg clean, no
  readback claimed); `modprobe`+settle restored 0.2.0 56 module default
  firmware/mode3/cool/hb0/pwm1=0/cap0/pl1=0/pl2=0/vendor off/errors clean/
  srcversion `7B7E06B9BE1E882C9734FB3`/vermagic 56/`heartbeat_timeout=15`;
  `systemctl start sv` -> at the P5-3A-2 time point **MainPID 239680**
  `sv:sv` (UID/GID 974 no CAP/NoNewPrivs=1; P5-4A-IR-2/P5-4B time-point live is 284949; after P5-3B-2 the current live is boot 702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a/PID 875), active+enabled/NRestarts=0, managed/balanced/17/17/
  quiet/vendor off/no_turbo=0/errors clean, doctor 18/18, read-only CLI exit 0,
  config sha `c2b9c0b1...` unchanged, `/etc/sv.conf` absent, no `manual-fan`,
  no `acpi_call`, temps safe/AC=1, old evidence/P5-1/P5-2 evidence/old repo/old
  debs unchanged, no rollback. **P5-3A overall PARTIAL; P5-3A later passed the
  independent L2 verifier (`3dba230...`, parent `f488fb1...`; functional
  conclusion PARTIAL); M6-4 RTC self-wakeup waiver STILL NOT CLOSED**; P5-3B
  reboot/cold boot, P5-4 remaining (soak/load etc.) and failure-recovery/
  rollback drill, real `off/on/autostart/menu/follow`, load/heating, real
  over-temp/ACPI failure injection, real PL 0/0xFF/255, `0x79` readback,
  `pl_active` direct readback, real `/etc/sv.conf` migration (installed CLI
  temp-file migration verified in P5-4A), failure-recovery/rollback drill,
  `systemd-analyze security` 0.2.0, RPM/Arch actual builds remain unverified;
  historical PIDs 196762 (P5-1), 205150 (P5-2-B restore), 212268 (P5-2 final),
  236232 (P5-3A-1 safe restore), 239680 (P5-3A-2), 259140 (P5-4A-1 rollback
  old stack) are time-point records; do not claim P5-3/P5 full pass or old
  waivers closed. Evidence `ec/evidence/p5/p5-3-*`.
- **P5-4A (2026-12-23, real-machine rollback `0.2.0-1` -> `0.1.0-2` ->
  reinstall `0.2.0-1` + installed-CLI config-migrate temp-file verification;
  L2 real machine; P5-4A independent L2 verifier initially concluded FAIL
  (only item C current live; post-commit external llama-server 269881 thermal
  trip/safety-hold); IR-1/IR-2 recovery recorded below; subsequent independent
  L2 verifier re-review PASS (`86c8c92...`, parent `dcba7a1...`; A/B/C/D PASS;
  only 2 low-severity non-blocking doc blemishes fixed; P5-4A+IR scope only))**:
  P5-4A-0 appended the authorization to `docs/authorization.md §5` before any
  system write and wrote read-only precheck / full rollback plan / auth note
  (`p5-4-precheck.txt`, `p5-4-rollback-plan.txt`, `p5-4-auth-note.txt`; zero
  writes). Rollback `sv 0.2.0-1` + DKMS `panasonic-ec/0.2.0` -> `sv 0.1.0-2`
  + DKMS `0.1.0` succeeded: stop sv -> rmmod no residue -> `dkms remove -m
  panasonic-ec -v 0.2.0 --all` -> `dpkg --install
  ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` (sha `d4cb6b98...`; old postinst
  registered/built/installed `0.1.0` for 56; old 0.2.0 source/tree removed,
  `/var/lib/dkms` only 0.1.0) -> verified `sv 0.1.0-2`, module only `0.1.0`
  (zst sha `64cbf0d6...`/decompressed `21fc3a62...`/srcversion
  `CE3CBEE2672F7F6EED8176C`/vermagic 56/`heartbeat_timeout=15`; new ABI
  `panasonic_pl1_w`/`pl2_w`/`vendor_perf` ABSENT on the old 0.1.0-2 package,
  old ABI observed, errors clean) -> modprobe default
  firmware/mode3/cool/hb0/pwm1=0 -> start sv old stack **PID 259140**
  (active+enabled/running/NRestarts=0, `sv:sv` no CAP/NoNewPrivs=1,
  managed/balanced/pl_w=17/quiet/errors clean, doctor 11/11 healthy, config
  sha unchanged, `/etc/sv.conf` absent, dirs preserved, no acpi_call, temps
  safe). Reinstall `0.1.0-2` -> `0.2.0-1` succeeded: stop sv -> rmmod no
  residue -> `dpkg --install ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb` (sha
  `9982aa0a...`; preinst cleaned old 0.1.0 DKMS, postinst installed 0.2.0;
  `/usr/src/panasonic-ec-0.2.0` and unit/sysusers/tmpfiles/udev match repo;
  0.1.0 source/tree absent) -> cpu udev trigger+settle left EPP cpu0..7 and
  `intel_pstate/no_turbo` `0664 root:sv` (read-only check, no value write) ->
  modprobe default firmware/mode3/cool/hb0/pwm1=0/cap0/pl1=pl2=0/vendor
  off/pen1=0x0/pen2=0x0/cefm=0x0/eple=0x1/errors clean/`heartbeat_timeout=15`
  -> start sv **new MainPID 261676** (P5-4A-1 time point; P5-4A-IR-2/P5-4B time-point live 284949; after P5-3B-2 current live boot 702e5fdc/PID 875; `sv:sv` 974, Cap=0, NoNewPrivs=1,
  active+enabled/running/NRestarts=0, state managed/balanced/17/17/quiet/
  vendor off/no_turbo=0/errors clean/last_reason=none, hwmon
  managed/mode2/quiet/hb1/pwm1=0/power1_cap=17000000/pl1=pl2=17/vendor off,
  doctor **18/18 healthy**, read-only CLI `status`/`doctor`/`overview`/
  `sensors`/`policy`/`probe`/`config` exit 0, config sha `c2b9c0b1...`
  unchanged, `/etc/sv.conf` absent, no acpi_call, journal/dmesg no new
  error/WARN/Oops/trip, temps safe). CLI migrate temp-file verification (only
  `/tmp/p5-4-mig-1K0Vtq`, cleaned afterwards; old `/tmp/p5-*` preserved):
  dry-run rc0 (`dry_run=true/applied=false/new_written=false/backup_written=false/errors=[]`,
  warnings `high`/`reset_band` retired + `socket` + `[other] custom`
  no-equivalent), actual rc0 (`applied=true/new_written=true/backup_written=true/errors=[]`,
  old retained sha `108ee9eb...`, `old.conf.bak` byte-identical, target 0644
  251 B sha `e096dfb8...` byte-identical to dry-run JSON `toml` (cmp/diff rc0)
  and `tomllib`-parseable; mapped `low=45`/`gap_reset=31`/`reassert_cool=30`/
  `reassert_quiet=181`/`bootstrap_at="30,200"`/fan `pi`/`skin_trust=false`/pl
  `manual watts=12`; the sample `skin_gate_c=42`/`skin_gate_hyst_c=3`/
  `die_reflex_c=92` equal Config defaults 42/3/92, so `to_toml` omits defaults
  normally — not ignored/unmapped, clarified in `p5-4-cli-migrate.txt`
  post-run addendum; installed CLI `sv config --json` read-only default config
  exit0; target validated via dry-run TOML equality + tomllib because the
  installed CLI has no arbitrary-path flag; `/etc/sv/config.toml` sha
  `c2b9c0b1...` unchanged throughout, `/etc/sv.conf` always absent). No stop
  line triggered; no `p5-4-rollback-failure.txt`/`p5-4-reinstall-failure.txt`
  (normal rollback/reinstall succeeded; failure-recovery path not drilled).
  P5-4A independent L2 verifier initially concluded **FAIL** (only item C
  current live, high severity; A/B/D PASS); after the IR-2 recovery the live
  state was healthy again at the P5-4A-IR-2/P5-4B time point (new MainPID 284949; current live after P5-3B-2 is boot 702e5fdc/PID 875); **subsequent independent L2
  verifier re-review PASS** (`86c8c92...`, parent `dcba7a1...`; A/B/C/D PASS;
  only 2 low-severity non-blocking doc blemishes fixed; P5-4A+IR scope only;
  do not claim P5-4A full pass, P5 full pass, or old waivers closed);
  rollback/reinstall
  failure-recovery drills, real `/etc/sv.conf` migration (file absent;
  postinst migrate no-op), P5-3B reboot/cold boot was not done at that time (later read-only acceptance on 2026-12-24, then independent L2 verifier initially FAIL on evidence labeling/docs, after ERRATA `26ae3b6` subsequently passed independent L2 verifier re-review at `26ae3b6` [ERRATA-corrected record only: AC-online cold boot 702e verified; battery-profile cold-boot policy values pending; AC<->battery real-time edge unobserved]; see P5-3B/P5-3B-2 bullet), P5-4 remaining soak/load,
  real `off/on/autostart/menu/follow`, heating/real over-temp/ACPI failure
  injection, real PL 0/0xFF/255, `0x79` readback, `pl_active` direct readback,
  `systemd-analyze security` for 0.2.0, RPM/Arch actual builds remain
  unverified; M6-4 RTC self-wakeup waiver still not closed; do not claim
  P5-4A full / P5 full pass or old waivers closed. Evidence
  `ec/evidence/p5/p5-4-*` (`p5-4-cli-migrate.txt` addendum,
  `p5-4-git-check.txt` pre-commit, `p5-4-sha256sum.txt`).
- **P5-4B (2026-12-23, controlled CPU-load soak; L2 real machine; P5-4B-1
  STOPLINE early stop — 1800 s target NOT reached; no thermal trip/no recovery
  needed; P5-4B subsequently passed independent L2 verifier re-review (HEAD=d43dbbf..., parent 113ca86...; P5-4B execution/evidence/docs PASS; soak did not reach 1800 s, M6-3 long-soak waiver retained; 3 low-severity blemishes fixed in P5-4B-P: errata corrects high_n summary to raw n=1/8/9/10 high_n=1/high_maxc=1% [1% CPU transient only, never >=80% CPU for 10 ticks, stop-line not triggered], exact timing/window wording, tasks stale progress updated; P5-4A-P doc fix/record also received verifier PASS, P5-4A+IR PASS 86c8c92... historical record retained); doc-sync only, no commit/push)**:
  P5-4B-0 appended the authorization to `docs/authorization.md §5` before any
  load and wrote a read-only precheck (`p5-4b-precheck.txt`; zero load/zero
  system writes; baseline HEAD `113ca866...`, parent `86c8c928...`; live PID
  284949 healthy, `sv 0.2.0-1`/DKMS 0.2.0/56, config sha `c2b9c0b1...`, no
  `acpi_call`, no external llama/8080/18080). P5-4B-1 ran a transient unit
  `sv-p5-4b-soak.service` (`--collect`, `KillMode=control-group`,
  `TimeoutStopSec=10`, `RuntimeMaxSec=2100`, `Type=exec`) executing a
  self-contained script: 8x `yes >/dev/null` controlled CPU load plus a 1 s
  independent monitor with automatic stop-line (state/errors, sv PID/service/
  failures, journal/dmesg, external llama/ports/high CPU, 10 s temperature
  window, timeout/trap self-load cleanup); target 1800 s (30 min minimum
  acceptance boundary; old M6-3 30–60 min scope). **The stop-line condition was met at sample n=11 (elapsed 10.969 s):
  `rise10_die>=5000(49000-41000)`** (STOPLINE log elapsed 11.418 s; 10 s window
  by 10-sample index ~10.6 s, exact 10 s window still >= +7–8 °C (trigger valid);
  soak end/total duration 12.195 s [unit wall 12.214 s]; sample n=1
  die=41000 m°C, n=11 die=49000 m°C, +8000 m°C over a 10 s window; 11 samples;
  max skin=27250 m°C=27.25 °C, VR=34450 m°C=34.45 °C, die=49000 m°C=49 °C;
  `panasonic_errors` stayed acpi/invalid/watchdog/thermal_trips=0,
  die_source=ok, last_reason=none; phase/ownership managed, hb=true,
  pwm1_enable=2, vendor off, no_turbo=0; no EBUSY). The script immediately
  wrote STOPLINE and cleaned up only its own 8 `yes` children (TERM/KILL+wait);
  unit rc0/Result=success, `--collect` removed it, cgroup absent, no yes/soak
  unit residue. **No thermal trip/safety-hold occurred; no recovery was needed
  or performed** (no stop/start sv, no rmmod/modprobe). After the stop the live
  stack remained healthy with the same **PID 284949** (active+enabled/Result=
  success/NRestarts=0, managed/balanced/17/17/quiet/vendor off/no_turbo=0/
  errors clean/thermal_trips=0/last_reason=none, doctor 18/18, read-only CLI
  rc0, config sha unchanged, no `acpi_call`, temps safe); no external llama/
  ports; no `/tmp/p5-4b*` residue; old evidence/old repo/old debs unchanged.
  **Conclusion: the soak did NOT reach the 1800 s target (early stop-line
  auto-stopped the load) — do not claim soak met/P5-4B PASS/M6-3 waiver
  closed. The M6-3 30–60 min long-soak waiver remains retained; P5-4B subsequently passed independent L2 verifier re-review (HEAD=d43dbbf..., parent 113ca86...; P5-4B execution/evidence/docs PASS; soak did not reach 1800 s, M6-3 long-soak waiver retained; 3 low-severity blemishes fixed in P5-4B-P: errata corrects high_n summary to raw n=1/8/9/10 high_n=1/high_maxc=1% [1% CPU transient only, never >=80% CPU for 10 ticks, stop-line not triggered], exact timing/window wording, tasks stale progress updated; P5-4A-P doc fix/record also received verifier PASS, P5-4A+IR PASS 86c8c92... historical record retained);
  no second round was re-run (stopped on trigger
  unless a later contract/authorization says otherwise); do not enter P5-3B or
  the rest of P5-4; do not claim P5 full pass or old waivers closed; M6-4 RTC
  self-wakeup waiver remains open.** Still unverified: real `/etc/sv.conf`
  migration, failure-recovery/rollback drill, P5-3B reboot/cold boot was not done at that time (later read-only acceptance on 2026-12-24, then independent L2 verifier initially FAIL on evidence labeling/docs, after ERRATA `26ae3b6` subsequently passed independent L2 verifier re-review at `26ae3b6` [ERRATA-corrected record only: AC-online cold boot 702e verified; battery-profile cold-boot policy values pending; AC<->battery real-time edge unobserved]; see P5-3B/P5-3B-2 bullet), real
  `off/on/autostart/menu/follow`, real over-temperature/ACPI failure injection,
  real PL 0/0xFF/255, `0x79` readback, `pl_active` direct readback,
  `systemd-analyze security` 0.2.0, RPM/Arch actual builds. Evidence
  `ec/evidence/p5/p5-4b-{precheck,soak,stopline,final-state}.txt` (P5-4B-2
  doc sync does not refresh git-check/sha).
- **P5-3B / P5-3B-2 (2026-12-24, new-stack real-machine reboot/cold-boot
  acceptance; L2 real machine; read-only after reboot; initial independent L2
  verifier FAIL (only B raw-evidence factual labeling + D docs/authorization
  accuracy; A commit/scope chain, C current live and the P5-3B-2 AC-online
  cold-boot part PASS; no system/security anomaly, no rollback/real-machine
  action needed) -> ERRATA `26ae3b6ce5aac74791abe3ac0cbed0d6ebc7f5b8` (parent
  `81f81eaf...`) -> re-review PASS at `26ae3b6...`, ERRATA-corrected P5-3B
  record only: AC-online cold boot boot `702e5fdc-...` PID 875 passed
  read-only acceptance; boot `5592f300-...` PID 853 was AC-online cold boot +
  ~07:20 battery runtime after unplug (NOT battery cold boot); boot
  `63e43057-...` PID 815 was true battery-powered boot but 07:37:36-07:39:05
  battery-window policy values were not sampled; battery-profile cold-boot
  policy values not directly measured/pending, AC<->battery real-time edges
  NOT observed/not claimed passed; history FAIL retained; do not claim the
  whole P5-3B branch/P5 full pass/old waivers closed)**:
  Boot `5592f300-a84e-4d1a-90d6-901d0d585683` (PID 853) was NOT a
  battery-profile cold boot: boot 00:43:43; kernel 00:43:47 `ACPI: AC: AC
  Adapter [AC] (on-line)`; anacron normal; systemd-modules-load 00:43:46.956
  inserted `panasonic_ec` before sv.service Started 00:43:49.604; pre-reboot
  `p5-3b-precheck.txt` (AC online=1/BAT Not charging 100%) and
  `p5-3b-reboot.txt` (AC online=1), plus UPower 00:43:50 100% fully-charged,
  all show AC online. AC was unplugged ~07:11/07:12 (UPower 07:12:07
  discharging 99%); first `ConditionACPower=true` unmet 07:20; the 07:20–07:21
  samples (`on_battery=true`, state managed/power-saver/PL10/10/no_turbo=1/
  EPP=power/curve quiet/vendor off/errors clean, doctor 18/18, no EBUSY) are
  the same boot's battery runtime state AFTER AC unplug — NOT a battery cold
  boot. Boot 5592 was an AC-online cold boot + later 07:20 battery runtime
  (its AC-profile state was not sampled on that boot; do not treat it as a
  fully verified AC cold boot or label the 07:20 data as battery cold boot).
  Boot `63e43057-5a7a-4dd8-b5ca-8e91c072dec6` (PID 815) was the true
  battery-powered boot (07:37:34 kernel `AC Adapter [AC] (off-line)`, 07:37:36
  anacron skipped on `ConditionACPower=true`, sv.service Started 07:37:36, AC
  recognized ~07:39:05); AC runtime state from 07:39:23 was verified
  (managed/balanced/17/17/no_turbo=0/EPP `balance_performance`, PID 815,
  doctor 18/18, no EBUSY), but the 07:37:36–07:39:05 battery window did not
  sample state/EPP/PL policy values -> **battery-profile cold-boot policy
  values not directly measured/pending**; that boot was NOT an AC-online cold
  boot (user confirmed only the intentional reboot, logs prove boot-early AC
  off-line). **AC-online cold boot (P5-3B-2)**: after a pre-authorized
  scheduled reboot (`shutdown -r +2`, planned 07:57:50; actual boot
  `uptime -s` 2026-12-24 07:58:11 = +21 s, journal start 07:58:14; previous
  boot 63e43057 ended 07:57:52), new boot_id
  `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a` (kernel `7.0.0-56-generic` only;
  `/lib/modules`/`/boot`/GRUB 56 only, `GRUB_DEFAULT=0`). Boot-early AC
  evidence: 07:58:15 kernel `ACPI: AC: AC Adapter [AC] (on-line)` (only AC
  Adapter line in the boot, no off-line), `ConditionACPower` satisfied
  (anacron.service Started 07:58:17, not skipped), UPower line_power_AC
  online=yes, current AC=1/BAT1 Full/100/on_battery=false. Startup timing:
  systemd-modules-load inserted `panasonic_ec` 07:58:14 before sv.service
  Started 07:58:17; `sv.service` enabled symlink/is-enabled, active/running/
  Result=success/NRestarts=0/ExecMainStatus=0/ConditionResult=yes; MainPID
  **875** `/usr/bin/sv daemon` `sv:sv` UID/GID 974, CapPrm/CapEff/CapBnd/
  CapAmb=0, NoNewPrivs=1, Seccomp=2, cgroup `/system.slice/sv.service`;
  no failed units/no sv-p5/soak/pending units/no jobs. Package/module/config:
  `sv 0.2.0-1`, `dpkg --audit` rc0, DKMS only `panasonic-ec/0.2.0,
  7.0.0-56-generic, x86_64: installed`, single module `.ko.zst` zst sha
  `a738f1a0...`/decompressed `8e23f064...`/srcversion
  `7B7E06B9BE1E882C9734FB3`/vermagic 56/`heartbeat_timeout=15`; `/usr/src`
  only `panasonic-ec-0.2.0` matching repo; config sha
  `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90` unchanged
  0644 root:root; `/etc/sv.conf` absent; `/var/lib/sv`+`/run/sv-sentinel`
  2775 `sv:sv-ctl` empty; installed unit/sysusers/tmpfiles/udev/modules-load/
  config match repo; no `acpi_call`//proc/acpi/call; old stack not restored.
  Cold-start AC profile: state managed/balanced/pl1=pl2=17/curve=quiet/
  vendor off/no_turbo=0/heartbeat_ok=true/errors all 0 (acpi/invalid/watchdog/
  thermal_trips)/die_source=ok/last_reason=none/on_battery=false/drift_count=0;
  hwmon6 read 0444 / write 0664 root:sv with correct values; EPP cpu0..7
  `balance_performance` 0664 root:sv; `intel_pstate/no_turbo=0` 0664 root:sv;
  governor powersave; `sv doctor --json` ok=true healthy=true 18/18 rc0;
  read-only CLI `status`/`status --json`/`--version` exit0 (`sv 0.1.0` known
  constant); temps safe; 6 read-only samples 08:32:20–08:32:41 (~25 s) stable
  (same PID 875, no errors growth/EBUSY/permission regression/temp jump).
  Current-boot journal/dmesg clean of project errors/WARN/Oops/ACPI Error/
  thermal trip/EPP EBUSY/`Device or resource busy`/sv tick failed/failed
  restart (historical 22:47:40 EBUSY not recurred; only known baseline noise:
  MOK taint/module verification, early `die thermal source unavailable`
  fallback warning then die_source=ok, ucsi_acpi, tailscale, desktop noise);
  sv.service has a single Started line. Old evidence p5/p5-2/p5-3/p5-4/
  p5-4b sha verify all rc0; old repo clean `4b517f6f...`; old debs unchanged;
  p4 deb retained; external apt packages (tailscale 1.106.6/openssh-server
  1:10.2p1-2ubuntu3.8) only recorded, not uninstalled, no project asset
  impact; no llama/8080/18080/yes load; no `/tmp/p5*` residue; no failure
  file; no stop line/recovery. Evidence `ec/evidence/p5/p5-3b2-cold-boot.txt`
  (full raw), `p5-3b2-reboot.txt` ACTUAL BOOT ADDENDUM, `p5-3b-final-state.txt`
  current-boot section (old 63e43057 history preserved),
  `p5-3b2-ac-boot-timeline.txt`. ERRATA addenda were appended (append-only,
  original bytes unchanged) to `p5-3b-cold-boot.txt`,
  `p5-3b-final-state-battery.txt`, `p5-3b-reboot.txt`,
  `p5-3b2-cold-boot.txt`, `p5-3b-cold-boot-ac.txt`,
  `p5-3b-final-state.txt`, `p5-3b-ac-transition.txt`,
  `p5-3b2-reboot-plan.txt`; summary `p5-3b-errata.txt`. Retained waivers remain (M6-3 long soak,
  M6-4 RTC, real `/etc/sv.conf` migration, failure-recovery/rollback drill,
  real off/on/autostart/menu/follow, PL 0/0xFF/255, `0x79` readback,
  `pl_active`, `systemd-analyze security` 0.2.0, RPM/Arch builds).
- **P5-4A-IR (2026-12-23, incident handling + recovery; L2 real machine;
  P5-4A independent L2 verifier initially FAIL item C current live only;
  subsequent independent L2 verifier re-review PASS `86c8c92...`, parent
  `dcba7a1...`; A/B/C/D PASS; only 2 low-severity non-blocking doc blemishes
  fixed; P5-4A+IR scope only)**:
  P5-4A execution/evidence passed at the 21:46–22:19 time point (normal
  rollback `0.2.0-1` -> `0.1.0-2` PID 259140, reinstall `0.2.0-1` PID 261676,
  CLI temp-file migration; no failure files), but after commit/push
  `dcba7a1` an external `llama-server` PID 269881 (non-sv-next; shared
  opencode-pty 4600 session) started 22:19:54 -> i915 22:19:56 -> client
  PID 270270 22:20:25 -> 22:21:40 state frozen firmware/firmware ownership/
  pl1=pl2=14/no_turbo=1/temps [44.25,33.95,30.65,52.75,32.55] (VR
  52.75 °C)/die_c=64/thermal_trips=2/last_reason=thermal, sysfs
  thermal_trips=4, doctor unhealthy (thermal_trips/last_reason); PID 261676
  stayed alive without ticking; protection action fail-safe by design.
  IR-1 stopped external llama/bench process trees (SIGTERM only, no KILL,
  protected PIDs 4433/4600 untouched), temps fell, first recovery succeeded
  **PID 279256** (22:46:39; 5 stable samples 22:46:50–22:47:11, doctor 18/18,
  managed/balanced/17/17/quiet/vendor off/no_turbo=0/errors clean), then
  22:47:40 the external opencode session again ran a benchmark and
  concurrently wrote CPU sysfs (governor/EPP/no_turbo), causing
  `sv[279256]: energy_performance_preference: Device or resource busy (os
  error 16)` and sv.service failed (exit-code); per stop-line 22:48:32
  `systemctl stop sv` + `rmmod panasonic_ec` held safe FIRMWARE (no retry);
  external llama-server PID 282086 was seen at 22:51. User confirmed the
  external model tests finished/closed; IR-2 read-confirmed no external
  llama process/listener (5 s quiet second check; PIDs 4433/4600 alive/
  untouched) and safe temps; CPU sysfs handling: `scaling_governor` baseline
  was not recorded in `p5-4-precheck.txt`/`p5-4-final-state.txt`, so current
  state is recorded as-is without manual change (pre-recovery
  governor=powersave/EPP=balance_performance/no_turbo=1; EPP/no_turbo are
  daemon-managed, no manual concurrent write; after recovery no_turbo=0);
  recovery via `systemctl reset-failed sv` -> `modprobe panasonic_ec` +
  `udevadm settle` -> `systemctl start sv` succeeded with new MainPID
  **284949** `sv:sv` (UID/GID 974, no CAP, NoNewPrivs=1), active+enabled/
  running/Result=success/NRestarts=0, state managed/balanced/pl_w=17/
  pl1=17/pl2=17/quiet/vendor off/no_turbo=0/errors clean/thermal_trips=0/
  last_reason=none, hwmon managed/mode2/quiet/hb1/pwm1=0/cap17000000/pl17/17/
  vendor off/pen1=0x0/pen2=0x0/cefm=0x0/eple=0x1/errors clean, doctor 18/18
  healthy, read-only CLI exit 0, config sha `c2b9c0b1...` unchanged,
  `/etc/sv.conf` absent, no `acpi_call`, dirs 2775 `sv:sv-ctl` empty,
  EPP/no_turbo 0664 root:sv, stable 5 samples 23:04:48–23:05:06 (~18 s) no
  errors growth/EBUSY/temp jump, temps skin ~21–22 °C/VR ~25–26 °C/die_zone
  29–31 °C, no external load during period. Evidence
  `ec/evidence/p5/p5-4-thermal-incident.txt` (IR-0/IR-1/IR-2 sections),
  `p5-4-final-state-ir2.txt`; old evidence/old repo/old deb/config unchanged;
  `p5-4-git-check.txt`/`p5-4-sha256sum.txt` not refreshed in IR-2a (deferred
  to IR-2b). **Subsequent independent L2 verifier re-review PASS
  (`86c8c928897883b2e5fab54d1599c24c5f3232f7`, parent
  `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`; A/B/C/D PASS; only 2
  low-severity non-blocking doc blemishes fixed: `docs/gates.md:162`
  duplicate PID and `README.md:482` old EPP/platform-profile sentence, fixed
  in P5-4A-P; P5-4A+IR scope only); do not claim P5-4A full pass, P5 full
  pass, or old waivers closed.**
M4 is closed as passed with the explicit waivers/carry-over listed above (the
cold-boot timing waiver is now closed by M6D; the rest remain); do not claim
the retained waivers passed, all M0–M6 fully passed, or M2/M3 complete. The old `sv` stack
remains uninstalled and its backup is kept untouched; it is not restored by
these rounds.

## Build and offline checks

```sh
# Userspace (offline, locked; std-only)
cd userspace
CARGO_NET_OFFLINE=true cargo test --offline --locked
CARGO_NET_OFFLINE=true cargo clippy --offline --locked --all-targets -- -D warnings
CARGO_NET_OFFLINE=true cargo build --offline --locked --release
cd ..

# Module/host/static/udev regression (offline)
bash scripts/m3-offline-check.sh

# Full M4 offline gate: M3 regression + cargo + budgets + static checks +
# systemd/udev verification + offline .deb build/inspect (no system writes)
bash scripts/m4-offline-check.sh
```

The M4 gate ends with `M4 OFFLINE CHECK: OK`, builds any `.deb` into a
temporary directory (never overwriting historical evidence artifacts), checks
kernel source hashes / in-place module hash only at `/root/sv-next`, and writes
ignored evidence under `ec/evidence/m4/`; it never installs packages, loads
modules, starts services, runs the daemon, touches `/etc`/`/run`/`/usr`/`/sys`/
`/lib/modules` or uses the network. `rpmbuild`/`makepkg` are absent in this
environment; RPM/Arch files are syntax/static checked only.

## Documentation map

- `design.md` — architecture, safety model, milestones and code budgets.
- `docs/contract.md` — hardware/behavior contract, evidence levels and
  verification checklist (§9.2).
- `docs/abi.md` — frozen kernel module sysfs ABI and M4 consumer mapping.
- `docs/gates.md` — milestone acceptance records, evidence index, M4 final
  PASS closure with retained waivers/carry-over, M5 closeout, and M6 final
  closeout (M6-1/M6B/M6C/M6D PASS, M6-3 NOT MET, M6-4 PARTIAL).
- `docs/daemon.md` — configuration schema, daemon lifecycle/policy, state JSON
  and safety boundaries.
- `docs/cli.md` — CLI commands, exit codes, JSON shapes, dry-run and config
  write/reload flow.
- `docs/authorization.md` — long-term authorization and safety boundaries.
- `docs/upstream.md` — M5 upstream kernel patch-channel organization, path
  options, submission checklist, known gaps (not submitted upstream).
- `docs/test-report.md` — 2026-12-23 real-machine test report (M1–M4
  historical summaries plus M6 real-machine/cold-boot/DKMS results, evidence
  index and retained waivers/carry-over).
- `packaging/README.md` — package contents, DKMS/MOK notes, deployment plan and
  `no_turbo` permission-rule risk.

## Safety boundaries

- Single EC writer; the old `sv` stack stays uninstalled and is not restored.
- Kernel module owns EC/ACPI and is the fail-safe backstop; daemon is
  non-privileged, communicates only via sysfs (no custom socket/IPC), and backs
  off to firmware on heartbeat/control/state failures. Before starting,
  re-declaring managed on drift, or resuming after errors, it requires readable
  clean `panasonic_errors` and safe temperatures; historical
  thermal/watchdog/acpi_fail/suspend/resume/reboot reasons stay FIRMWARE
  automatically and require explicit SIGHUP acknowledgement while safe. Sensor
  loss in an existing managed loop keeps the cool/release/manual-off fail-safe.
- Auto-PL uses the tested 20/60 s envelope step and skin backstop (manual PL is
  fixed); `no_turbo` failure fails safe and exits 2 so systemd does not restart
  loop; package scripts fail loudly rather than swallowing errors and purge
  cleans `sv` user/group, `/run/sv` and only an empty `/etc/sv` (conffile-safe).
- No direct EC/ACPI/AML access from userspace; no `/proc/acpi/call`; EPP and
  `no_turbo` are written directly by the unprivileged daemon through
  permission-only udev rules (`0664 root:sv`, per the 2026-12-23 decision and
  EPP keep/restore); `platform_profile` is never written; PPD is
  detection/report only; PL never 0/0xFF; no Python/Bash runtime dependency.
- `no_turbo` permission-only udev rule was verified in M4 reload/module-reload
  deployment and on M6D real `7.0.0-56-generic` cold boot (`0664 root:sv`,
  sv-group write access passed); the M4 cold-boot timing waiver is closed.
  M6-3 long full-load soak (VR stop line at 185.3 s) and M6-4 RTC controllable
  auto-wake remain retained waivers; M4 other waivers and M3/M2 carry-over
  items remain open. Not all M0–M6 milestones are claimed full pass.


## P6-UPGRADE Phase 1（收敛修订版，2026-12-24）当前状态

> **状态：Phase 1 离线实现/测试/证据/文档已完成（独立 commit 由本轮提交，父必须 `4c595513fef3bf272a5214c6b7660122182f8ddc`；最终提交 hash 见 git 记录与 `ec/evidence/p6/upgrade-git-check.txt`）；尚无独立 L2 verifier（待复核），不写 verifier PASS；不宣称 P6/P5 全量、M0–M6 全部通过、新内核真机/boot 已验证、Secure Boot 已验证或旧 waivers 关闭。**
> - **收敛决定**：废弃并删除复杂升级 helper/模块热切换（stop→rmmod→换模块→modprobe→start）；最终 packaging 无 `/usr/lib/sv/` 升级 helper payload（13 payload）、无 rmmod/模块热切换实现；仅保留修复提示文本中的加载模块提示。`docs/authorization.md §5` 保留原始 P6-UPGRADE 授权并已追加收敛修订授权（append-only 0 deletions；相对 `3dba230` 0 deletions）；详见 `docs/decisions/2026-12-24-p6-upgrade-phase1.md`。
> - **普通包升级最小行为**：Debian `postinst` 仅升级 `configure`（`$2` 非空）在迁移/`depmod`/`systemctl daemon-reload`/udev reload 后，仅当 `systemctl is-active --quiet sv.service` 时执行一次 `systemctl try-restart sv.service`；RPM `%post`（`$1 >= 2`）与 Arch `post_upgrade` 同等固定逻辑；首次安装/inactive 不启动不重启；先比对 loaded `/sys/module/panasonic_ec/srcversion` 与 `modinfo -k <kver>` 的 srcversion/filename/vermagic 及 DKMS 源，不一致/未知则跳过并提示 **reboot required**；无 `systemctl restart`、无 rmmod/modprobe/模块热切换、无直接 EC/sysfs 写；失败提示且不循环；重复调用安全。
> - **内核自动适配**：Debian `Depends: systemd, dkms`、`Recommends: linux-headers-generic | linux-headers-amd64, mokutil`；RPM `Recommends: kernel-devel, mokutil`；Arch `optdepends: linux-headers, mokutil`；`dkms.conf` `AUTOINSTALL="yes"` 与 `/lib/modules/${kernelver}/build` 的 MAKE/CLEAN；不重复打包发行版 `/etc/kernel/postinst.d/dkms`。新内核流程依赖发行版 hook `dkms autoinstall` 重建 + reboot + `modules-load.d`。离线验证：私有临时目录本机 headers 真实编译（name=`panasonic_ec`/license=`GPL`/vermagic 含 `7.0.0-56-generic`/srcversion `7B7E06B9BE1E882C9734FB3`；仓库 kernel C/header/`.ko` hash 不变）；私有 mount namespace + fake `dkms` 模拟真实发行版 hook→autoinstall 调用路径及 headers 缺失跳过分支；**未真机安装新内核/未真机 dkms 重建/未 reboot/未验证新内核 boot 与 modules-load**。
> - **模块缺失可见/可恢复**：`systemd/sv.service` 去除静默 `ConditionPathExists`，新增固定 `ExecStartPre=/usr/bin/sv doctor --unit-precheck`（缺失模块/hwmon exit 2，配合 `RestartPreventExitStatus=2` 不重启风暴，journal/stderr 修复提示；无 root shell/哨兵/权限放宽/EC 写）。`sv doctor` 从 18 增至 **25 checks**（新增 `module_loaded`、`module_file`、`kernel_headers`、`dkms`、`postinst_hook`、`dkms_stale`、`secure_boot`），文本/`--json`/`--kv` 含 `kernel`/`secure_boot`/`setup_mode`/失败 `hints`（`apt install linux-headers-$(uname -r)`、`dkms autoinstall`、加载模块提示、`mokutil --sb-state`/`mokutil --import /var/lib/dkms/mok.pub` 等），只读/无新外部命令/不自动修复或签名。新 release 二进制只读跑当前 live 25/25 healthy、`--unit-precheck` exit 0，前后 config sha/PID/`/var/lib/sv` 未变。
> - **版本集中/清理**：单一版本源 `packaging/version.env`（`VERSION=0.2.0`、`REVISION=5`），`scripts/check-versions.sh` 校验 Cargo/Cargo.lock/`VERSION_LINE`/`dkms.conf`/模板化 Debian control 渲染/RPM Version+Release 5/Arch pkgver 0.2.0+pkgrel 5/m4 期望 `0.2.0-5`；`build-deb.sh` 渲染 `@VERSION@`/`@REVISION@` 到 control 与控制脚本；默认输出 `ec/evidence/p6/upgrade-sv_0.2.0-5_amd64.deb`。升级预阶段通用清理旧 `panasonic-ec` 数字版本源/树/注册（保留当前 `0.2.0` 及 `kernel-*` 链接），卸载清理全部含当前及 `kernel-*` 链接；严格包名/数字版本模式、拒 symlink/异常路径、缺 dkms 安全、幂等、不误删其他包。
> - **离线门禁结果**：`cargo fmt --check`、`cargo test --offline --locked` **203 tests passed**（含新增 7 个 `p6_upgrade_doctor` 测试；`p3_doctor` 适配 25 checks）、`cargo clippy --offline --locked --all-targets -- -D warnings`、`cargo build --offline --locked --release` 均 exit 0；`scripts/check-versions.sh`=`check-versions: OK (0.2.0-5)`；`scripts/m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`（kernel hash 不变）；`scripts/m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`（临时 deb `0.2.0-5`/Depends `systemd, dkms`/Recommends/13 payload/无静态 ko/无复杂 helper/新 unit precheck）；`p6-try-restart-tests.sh`、`p6-version-cleanup-tests.sh`、`p6-header-dkms-sim.sh` 全部 exit 0。
> - **离线新包**：`ec/evidence/p6/upgrade-sv_0.2.0-5_amd64.deb`（454998 B，sha256 `71879373e142f200b728c3fe1021099dcdadcc751754254adfe88719d330ec96`），`dpkg-deb -f/-c/-x/-e` 校验：Version `0.2.0-5`、Depends `systemd, dkms`、Recommends `linux-headers-generic | linux-headers-amd64, mokutil`、13 payload、无静态 `.ko`/无 `/usr/lib/sv`、解包 `/usr/bin/sv --version`=`sv 0.2.0`、config/default 与仓库一致、DKMS 源一致、控制脚本 `sh -n` 与安全检查通过、unit ExecStartPre 存在且无静默 Condition。
> - **在线未变/未部署（只读）**：boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`、MainPID **122849**、`sv 0.2.0-4`、`/usr/bin/sv --version`=`sv 0.2.0`、`/etc/sv/config.toml` sha `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`/150 B/0644、`/etc/sv.conf` 不存在、`/var/lib/sv` 空、state managed/balanced/17/17/auto:quiet/quiet/vendor off/no_turbo=0/errors clean/trips=0/last_reason=none/hb=true/on_battery=false、doctor(旧在线 binary) 18/18、AC=1、无 acpi_call/EBUSY/外部负载；旧仓库 clean `4b517f6f...`；旧包 `0.2.0-4` `bc751e16...`/p5-7 `47fa7174...`/p5-5 `064f1d46...`/p4 `9982aa0a...`/旧 config 备份 `c2b9c0b1...` 未变；Phase 1 零系统写入/不部署/不装内核/不联网/不改 `/root/sv1/sv`/不改 `kernel/**`/不改旧证据旧包旧仓库/未 kill 外部进程。
> - **证据**：`ec/evidence/p6/upgrade-{precheck,old-semantics,convergence-addendum,try-restart-tests,version-cleanup,header-build,dkms-hook,doctor-tests,compat,build,test-summary,deb-inspect,final-state,git-check,sha256sum}.txt` + 新 deb；旧证据保留未覆盖。
> - **保留未验证/waivers**：真机部署 `0.2.0-5`/升级/回退/try-restart 实测、新内核安装/dkms 自动重建/reboot/新内核 boot、Secure Boot 开启/MOK 签名/enrollment、真实 `/etc/sv.conf` 迁移、RPM/Arch 实际构建（工具缺失仅静态）、真机 vendor 0xFF/staging 8 核、RTC/suspend/电池档冷启动/AC↔电池边沿/30–60 min soak/加热/真实超温/ACPI 注入/真机 PL 0/0xFF/255/0x79/pl_active/security 0.2.0/live A/B/旧栈恢复/acpi-call/额外内核/`cli.rs`/`daemon.rs` 拆分等；不宣称 P6/P5 全量、M0–M6 全部通过、新内核真机/boot 或 Secure Boot 已验证、旧 waivers 关闭、Phase 1 verifier PASS。


## P6-MENU Phase 1 详细说明（2026-12-24，隔离分支 `p6-menu`，版本 `0.2.0-8`）

- **旧行为只读参考**：`/root/sv1/sv/crates/sv/src/menu.rs`（line input、独立 stdin 线程 + mpsc + `recv_timeout(5s)`、`REFRESH_S=5`、`MENU_IDLE_TICKS=60`、固定 13 行 Menu/动态 Details、`ESC 7`/`ESC 8`/`ESC [nF`/`ESC [2K`/`ESC [1B`/`ESC [J`、prompt `> `、窄终端 <64 列 too-narrow + 只读 overview、`1–4/f/d/r/q/?/t`、详情动作后返回、信号默认、EOF/q 0 + newline）；`/root/sv1/sv/crates/sv/src/main.rs` 窄终端与 TTY 入口、`crates/sv-client/src/present.rs` title/PROMPT/ESC 常量仅只读核对、未修改旧仓库。
- **实现映射**：`userspace/src/menu.rs` 保留线性 `run_menu_with`（`sv> `、无 ANSI、全部旧命令/测试），新增 `run_ui`/`read_view`；`userspace/src/tty.rs` 仅只读 `ioctl(TIOCGWINSZ)` + `COLUMNS`/80 fallback；`userspace/src/cli.rs::cmd_menu` 在 stdin+stdout TTY 且 `TERM != dumb` 时进入富 TTY 菜单，否则走线性；`scripts/m4-offline-check.sh` 的 `unsafe` allowlist 仅允许既有 `main.rs` 信号与 `tty.rs` ioctl 两行；不引入旧 `sv_client::present`/`View`/socket/executor/tray/`rustix`/新 crate/raw mode/termios；不新增 `Command::new`（仅既有 `systemctl`）。
- **键位/差异**：富 TTY `1–4`=tier、`f`=固件切换（新语义 `sv firmware on|off`：sv→handback on，system/未知→off）、`r`=turbo 切换、`d`=Details/返回、`?`/`help`、`q/quit/exit`、`t` 明确提示无 tray 等价且不映射写入；`doctor` 命令输入 `doctor`；非 TTY 线性保留 `d`=doctor、`t`=tier 兼容；`TERM=dumb`/非 TTY 回退线性 plain（无 escape）；窄终端 <64 列只读 overview 退出；危险 `off/on/autostart on|off` 裸命令仅提示、仅 `confirm` 执行、`--dry-run` 零写零 runner；root-only 写命令非 root 打印 `needs root: sudo sv ...` 不写，普通用户意图/`fan-speed` 按 sv-ctl 权限交 CLI 返回真实结果；无 SIGINT 安装、EOF/q exit0+newline；生产默认 5s/60，仅 `UiOptions`/test-only env `SV_MENU_TEST_TICK_MS`/`SV_MENU_TEST_IDLE_TICKS` 加速测试。
- **测试/包/证据**：新增 `p6_menu_rich` 14 测试，总 `cargo test --offline --locked` **219 passed**；`fmt`/`clippy -D warnings`/release build、`check-versions.sh` `0.2.0-8`、`m3`/`m4` 末行 OK、既有 p6 脚本与新 `scripts/p6-menu-pty-tests.sh`（Python3 stdlib PTY + 私有 mount namespace + fake systemctl + 只读/`--dry-run`）全 rc0；新包 `ec/evidence/p6/menu-sv_0.2.0-8_amd64.deb`（大小/sha256 见 `menu-deb-inspect.txt`/`menu-sha256sum.txt`）；隔离证据 `ec/evidence/p6/menu-*`。
- **边界**：仅隔离分支/离线，无独立 L2 verifier、无真机 TTY/部署/真实 systemctl/EC 写；不宣称 verifier PASS/P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭；Phase 2 不执行；详见 `docs/decisions/2026-12-24-p6-menu.md`。


## P6-MENU-INT 集成记录（2026-12-24，主仓库 `0.2.0-9`；集成时点记录；最终集成 HEAD `82cafba...` 后来已获独立 L2 verifier PASS，Phase 2 结果见顶部/文末）

- **两份前置 PASS**：① P6-UPGRADE-FIX2 独立 L2 verifier PASS（HEAD `e422e058ffc4074ded37c4005f4280a44332c6c0`，父 `1854698...`，基线 `a4f8ea0...`；无阻断；低项 `sv.default` 注释已修正）；② 隔离菜单分支独立 L2 verifier PASS（`/root/sv-next-menu` `p6-menu` commit `5bbc0f42ebd0e2e45b13eb21c5cff51b91d68ae4`，父 `a4f8ea0...`；无阻断；仅对该隔离分支成立，不是最终集成 HEAD 验证；低项已于集成修正/记录）。
- **集成内容**：主仓库含 FIX2 安全修复 + 菜单实现（`userspace/src/{menu,tty,cli,lib}.rs`、`userspace/tests/p6_menu_rich.rs`、`scripts/p6-menu-pty-tests.sh`、m4 unsafe allowlist main.rs+tty.rs、文档菜单章节）；版本 `0.2.0-9`；`packaging/deb/sv.default` 注释为 fresh 仅 enable+reboot；`packaging/README.md` 已合并。冲突时保留 FIX2 语义与菜单功能/测试，无 FIX2 回退。
- **菜单行为/边界**：富 TTY 菜单（5s 刷新/60 idle、13 行 Menu/动态 Details、ANSI ESC7/ESC8/ESC[nF/ESC[2K/ESC[J、窄终端 <64 只读 overview）；线性/非 TTY/`TERM=dumb` 兼容（无 ANSI、`d`=doctor、`t`=tier）；富 TTY `d`=Details、`doctor`=doctor、`t` 无 tray 等价；危险 off/on/autostart 裸命令仅提示、confirm 执行、`--dry-run` 零写零 runner；root-only 写非 root 打印 `needs root: sudo sv ...` 不写；普通用户意图/`fan-speed` 交 CLI 真实权限；`SV_MENU_TEST_*` 测试-only（默认 5s/60）；线性测试通过显式 root 注入消除环境依赖并新增非 root 门控断言；`p6-menu-pty-tests.sh` 需 root 的私有 mount namespace 作为已知环境限制记录。
- **历史修正**：隔离 `0.2.0-8` 包基于 `a4f8ea0`（FIX2 前）、含旧不安全 fresh 自动 modprobe/start，superseded/未集成不可部署、未复制进主仓库；`menu-sha256sum` 的模块 zst 措辞更正为 clone `.ko`，集成覆盖以 `menu-int-sha256sum.txt` 为准；`ESC[1J` 历史笔误保留原行，正确为 `ESC[J`（实现核实用 `ESC[J`）。
- **证据/门禁/未验证**：`ec/evidence/p6/menu-int-*`（precheck/merge-notes/unit-tests/pty-smoke/build/test-summary/deb-inspect/final-state/git-check/sha256sum）；最终代码门禁：`cargo fmt --check` rc0；`cargo test --offline --locked` **220 passed / 0 failed**（205 FIX2 + 14 menu + 1 新增线性非 root 门控测试）；`cargo clippy --offline --locked --all-targets -- -D warnings` rc0；`cargo build --offline --locked --release` rc0；`check-versions.sh` `check-versions: OK (0.2.0-9)`；`m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`（kernel hashes 不变）；`m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`（0.2.0-9/16 payload/unsafe allowlist/FIX2 no fresh modprobe/start 规则）；`p6-try-restart-tests.sh`、`p6-version-cleanup-tests.sh`、`p6-fresh-install-tests.sh`、`p6-permission-tests.sh`、`p6-header-dkms-sim.sh`、`p6-menu-pty-tests.sh` 全 rc0；`setpriv --reuid=1000` 运行 `p3_menu`/`p6_cli`/`p6_menu_rich` 测试二进制全 rc0；新 deb `ec/evidence/p6/menu-sv_0.2.0-9_amd64.deb`（520364 B，sha256 `5f95c865c1eea09c2c0c89a646a4bb4aa53f3ca683f4f908421e09a1e1e53872`；Version `0.2.0-9`/Depends `systemd, dkms`/Recommends `linux-headers-generic | linux-headers-amd64, mokutil`/amd64/16 payload/conffiles `/etc/sv/config.toml`+`/etc/default/sv`/无 helper/无静态 ko/无运行时脚本/解包 `sv --version`=`sv 0.2.0`/`sv --help` 含 rich TTY menu 摘要/config `8648d4a9...` 与仓库一致/DKMS 源+`source.sha256` 校验通过/unit 无 ExecStartPre 含 ExecStart+`RestartPreventExitStatus=2`/控制脚本 `sh -n` 无自动 modprobe/start/stop/rmmod、升级仅 active-guarded try-restart；解包二进制 PTY 只读冒烟 rc0）；保留全部历史/waivers/未验证项（真机 TTY/部署/真实 systemctl/EC 写、新内核/DKMS/reboot、Secure Boot/MOK、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor 0xFF/staging、RTC/电池/边沿/soak/加热/ACPI/PL 边界/live A/B/旧栈/acpi-call/额外内核/cli-daemon 拆分等）；不宣称最终集成 HEAD verifier PASS/P6/P5 全量/M0–M6 全部通过/旧 waivers 关闭/真机 fresh install 已测；Phase 2 仅草案不执行。


## P6-MENU-INT Phase 2 独立 L2 verifier PASS 记录（2026-12-24，P6-MENU-INT-P 纯文档/证据记录轮；本记录提交本身待后续历史处理）

- **Verifier PASS**（lead 转达）：独立 L2 verifier 复核 Phase 2 HEAD `5ebe1f834ee58e2f21c4070217c3f3315d55d4cc`（父 `5f1e0d2b241c8c28135f01ab00fa8c3ba0d02d3f`，基线 `82cafbacdbdc01d50a8899b64e40c1d652a20468`）：A 提交/范围/授权/旧资产/sha、B 部署真实性与范围、C 当前 live/doctor 25/25/模块/温度、D TTY 只读冒烟真实性及独立复跑、E 文档/证据准确性 **全部 PASS**；无阻断。
- **低严重度观察（不影响验收；旧证据 raw 不改）**：① `menu-int-live-post-deploy.txt` 已追加 addendum 澄清原始 `daemon count=2`（pgrep 自匹配 shell）/`dkms.conf` 路径误报（原始行保留）；② `menu-int-final-state.txt` 已追加 addendum + `menu-int-sha256sum.txt` 仅刷新该项（保留旧 git-check 快照）；`menu-int-live-final-state.txt`/`menu-int-live-git-check.txt` 在 tasks DOCFIX 后已追加；③ 宿主 `/tmp` 仍有早期 `sv-p2-test-*` 等无关遗留（无 `p6*/menu-int*` 本轮残留，未删无关遗留）；④ 受只读边界未联网查远端 refs、未重放旧十组 mount namespace bind；try-restart 瞬时 firmware 状态由代码/journal/前后健康推证。
- **当前 live 最终态（只读核实，未回退）**：boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`、PID **411131** `/usr/bin/sv daemon`、`sv 0.2.0-9` installed、`/usr/bin/sv --version`=`sv 0.2.0`、config `/etc/sv/config.toml` sha `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`/150 B/0644 root:root、`/etc/sv.conf` 不存在、`/etc/default/sv` 859 B 0644 root sha `94408b54...` + `/usr/lib/systemd/system-preset/50-sv.preset` 0644 root sha `ada77b52...` + `/usr/src/panasonic-ec-0.2.0/source.sha256` 318 B sha `be56d923...` 安装、`/var/lib/sv`+`/run/sv-sentinel` 空、state managed/balanced/17/17/auto:quiet/quiet/vendor off/no_turbo=0/errors clean/trips=0/hb true/on_battery=false、`sv doctor --json` **25/25 healthy** hints={}、`sv-ctl:x:973:mint`、模块 zst `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9...`/DKMS `panasonic-ec/0.2.0` 56、AC=1、EPP `balance_performance`、无 acpi_call/EBUSY/外部负载；TTY 只读冒烟已通过、未回退；旧仓库 clean `4b517f6f...`、隔离 clone clean `5bbc0f4...`。
- **本轮 P6-MENU-INT-P 范围/红线**：纯文档/证据记录；零系统写入/不部署/不重启/不改 live/源码/打包/kernel/旧包/旧证据 raw/旧仓库/隔离 clone；新增 `ec/evidence/p6/menu-int-phase2-verifier-pass.txt`，append-only 刷新 `menu-int-live-{git-check,final-state}.txt` 与重新生成 `menu-int-live-sha256sum.txt`（旧段保留）；`docs/authorization.md` 仅文末 append（相对 `3dba230` 0 deletions）；`tasks/TASKS.md` 由 lead 预写原样纳入未编辑；独立 commit（父 `5ebe1f8...`）+ 非 force push。
- **声明边界**：不宣称 P6 全量/P5 全量/M0–M6 全部通过/旧 waivers 关闭；本记录提交本身待后续历史处理，不宣称已获独立 verifier 复核；保留全部历史/waivers/未验证项（真机 fresh install/reboot modules-load、真实内核升级 DKMS 自动重建/reboot、Secure Boot/MOK、真实交互写/危险 confirm/root-only 跨用户真机、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor 0xFF/staging、RTC/电池/边沿/soak、加热/ACPI/PL 边界/live A/B/旧栈/acpi-call/额外内核/cli-daemon 拆分等）。
