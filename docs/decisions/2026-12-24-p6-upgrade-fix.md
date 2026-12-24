# 2026-12-24 — P6-UPGRADE-FIX Phase 1：修复 `0.2.0-5` verifier FAIL 的 3 阻断 + Debian `.deb` 开箱即用（版本 `0.2.0-6`）

> **更正注记（2026-12-24，P6-UPGRADE-FIX2 Phase 1 / `0.2.0-7`）**：独立 L2 verifier 对本文档对应的 `0.2.0-6` 判定 FAIL，唯一阻断为“模块 probe/thermal timer 安全断言不实”。源码事实：`kernel/panasonic-ec/panasonic-ec.c:261-304` delayed thermal work 每秒无条件运行，`panasonic-ec-core.h:504-549` `thermal_step` 无 ownership 检查、`thermal_trip` 无条件 `fail_safe`/`plan_handback`（`370/468-497`），即使 FIRMWARE 也写 4 个 EC/AML 值（M3 测试 `tests/m3/test_panasonic_ec_m3.c:222-232` 已断言；`kernel/panasonic-ec/README.md:27`、`docs/abi.md:21` 已有记录）。因此 `0.2.0-6` 的 fresh 自动 `modprobe panasonic_ec`/启动语义不安全，且旧 `ec/evidence/p6/upgrade-fix-module-probe.txt` 结论错误（旧 raw 保留不改，已标 SUPERSEDED）。`0.2.0-7` 起 fresh install 仅写 mode + preset/enable + 输出 `reboot required`，不加载模块、不启动服务、不轮询 active/managed；新证据 `ec/evidence/p6/upgrade-fix2-*`，新文档 `docs/decisions/2026-12-24-p6-upgrade-fix2.md`。下文为 `0.2.0-6` 历史记录，其中模块 probe 安全依据/fresh modprobe+start 描述已被更正文取代。

状态：**Phase 1 离线实现/测试/证据/文档完成；尚无独立 L2 verifier（待复核）；Phase 2 不执行**。
基线 HEAD `a9fd602703e09bee596ab94cefce80d3fda8fcac`（父 `e9eb0c0...`）；本轮零系统写入/不部署/不装内核/不联网/不改 live/不改 `/root/sv1/sv`/不改 `kernel/**`/不改旧证据旧包旧仓库。

## 背景（历史/FAIL 记录）

P6-UPGRADE Phase 1（`0.2.0-5`，HEAD `a9fd602` 的上一轮）独立 L2 verifier FAIL：提交范围/门禁/离线包/live 本身 PASS，但存在 3 个阻断缺陷及相关测试/文档/证据覆盖问题，不得进入 Phase 2 部署。已 FAIL 的 `0.2.0-5` deb（`71879373...`）与全部 `upgrade-*` 旧证据保持原样不改。

1. **RPM `%postun` 升级误清理**：`$1=1` 升级也执行 DKMS 全清理并删 `/run/sv`、`/run/sv-sentinel/manual-fan` 等。
2. **`RestartPreventExitStatus=2` 对 `ExecStartPre` 无效**：按 `systemd.service(5)` 该指令只作用于主进程（`ExecStart`），precheck 在 `ExecStartPre` 失败仍会被 `Restart=on-failure` 重启。
3. **try-restart skip/错误语义不符**：postinst/`%post`/`post_upgrade` 对磁盘模块缺失/vermagic 不一致仍 `fail` 中止配置；`set -e` 下 `modinfo` 命令替换失败直接中止；DKMS 源仅查存在未校验版本/内容；无法确认一致时应 skip + `reboot required` + rc0。

## 决策/实现

### 1) RPM `%postun` 与清理一致性
- `%postun` 仅 `${1:-0} -eq 0`（真卸载）执行 `cleanup_dkms_all`、kernel 链接、`/run/sv`、`/run/sv-sentinel/manual-fan`、账户、`/etc/sv` 清理与 `depmod`/daemon-reload/udev reload；升级（`$1>=1`，含 `1`）仅执行 `systemctl daemon-reload`、`udevadm control --reload-rules`、`depmod -a`，保留当前 `0.2.0` 源/DKMS 树/kernel 链接/`/run/sv`/账户/配置。
- Debian `prerm`/`postrm`（仅 `remove`/`purge`）、Arch `pre_remove`/`post_remove` 与 `pre_*` 清理语义核对一致；`scripts/p6-version-cleanup-tests.sh` 扩展覆盖 Debian preinst/prerm/postrm、RPM `%preun/%postun` 升级+卸载、Arch `pre_install/pre_upgrade/pre_remove/post_remove`（保留当前/删旧/卸载清全部/无 dkms/symlink 拒绝/幂等/不误删他包/升级保护 `/run/sv`）。

### 2) 主进程只读 precheck
- `systemd/sv.service` 移除 `ExecStartPre`，保留 `ExecStart=/usr/bin/sv daemon`、`Restart=on-failure`、`RestartPreventExitStatus=2`、StartLimit 与既有安全项；注释按 `systemd.service(5)` 语义说明。
- `cli::daemon_precheck`（复用 `doctor --unit-precheck` 只读检查）在 `main.rs` `run_daemon` 的 `Daemon::start` 之前调用：模块/hwmon 缺失 → stderr 输出 headers/DKMS/module/MOK 修复提示并 exit 2（`RestartPreventExitStatus=2` 对主进程生效、不循环）。`sv doctor --unit-precheck` 保留为只读 CLI 检查。不加 root shell/哨兵。
- 未在真机验证 systemd 重启行为（仅静态语义核对+离线 Rust 测试+静态断言）；不运行真实 daemon 第二写者。

### 3) try-restart skip/错误语义 + DKMS 源一致性
- Debian configure/RPM `%post`/Arch `post_upgrade`：`modinfo` filename/name/vermagic/模块文件检查一律非致命 notice/warning；`set -e` 下命令替换失败显式捕获；新增 tracked `packaging/dkms/source.sha256`（`Makefile`/`panasonic-ec.c`/`panasonic-ec-core.h`/`dkms.conf`），随包安装并校验 `dkms.conf` `PACKAGE_NAME`/`PACKAGE_VERSION` + `sha256sum -c --quiet source.sha256`。
- 保留 loaded `/sys/module/panasonic_ec/srcversion` vs on-disk `modinfo` srcversion/filename/vermagic/name 比较；任何 mismatch/unknown/missing/modinfo 失败/未加载/DKMS 源缺失/内容/版本/清单不一致 → skip try-restart、0 调用、无 rmmod/modprobe、无 EC/sysfs 写、configure rc0、stderr `reboot required`；try-restart 失败 warning+no loop；重复调用安全。
- 升级路径真正硬失败（headers/build 缺失、`dkms add/build/install` 命令失败）仍严格 fail（保留“真正 DKMS 硬失败严格语义”）。

### 4) Debian fresh-install 开箱即用（`$2` 为空；`0.2.0-6` 历史；`0.2.0-7` 已改为 enable+reboot，不自动加载模块/不启动）
- 新增 conffile `/etc/default/sv`（默认 `AUTO_ENABLE_CLOSED_LOOP=yes`；安全解析不 source；缺失=yes；仅精确 `yes` 启用；`no`/其他 dormant+提示）与 `/usr/lib/systemd/system-preset/50-sv.preset`（`enable sv.service`）。
- 普通用户组：UID `1000..65533`、shell 非 `nologin/false`（排除 `sv`/`sv-hw`）幂等加入 `sv-ctl`（`usermod -aG sv-ctl`，回退 `adduser <user> sv-ctl`；单用户失败 warning；实际添加才打印 re-login/newgrp）；升级也幂等补加。
- DMI 只读 `/sys/class/dmi/id/product_name`，仅 `CFSV1*`；不支持/缺失 → `unsupported hardware (...); closed loop left dormant`，不写 mode/不 preset/enable/start。
- 支持+auto=yes（仅首次安装，`0.2.0-6` 历史行为；**`0.2.0-7` 已替换**）：写 `/var/lib/sv/mode` `sv\n`+`chown sv:sv-ctl`+`chmod 0664`（已有不覆盖；symlink/非普通文件拒绝）；`systemctl preset sv.service`→`is-enabled` 否则 `systemctl enable sv.service`；**`0.2.0-7` 不加载模块、不启动服务、不轮询 active/managed，仅 enable + 输出 `reboot required`**；模块由重启后 modules-load.d 加载、服务由 systemd 启动。
- fresh 模块/DKMS 失败（`0.2.0-7`）：warning+继续 sysusers/tmpfiles/迁移/daemon-reload/udev、至少 enable、skip 加载/启动、`reboot required`、rc0；其它非模块硬错误仍 fail。
- **升级（`$2` 非空）严格保留已有选择**：不写 mode、不 preset/enable/start/stop（即使 `--force-confnew` 覆盖 `/etc/default/sv=yes`）；保留 disabled/mode/conffile；仅 active+一致 try-restart 与 skip 语义。
- **模块 probe 安全依据（已更正/SUPERSEDED）**：`0.2.0-6` 旧安全断言（安装时自动加载模块对 EC/sysfs 安全）错误且已被 `ec/evidence/p6/upgrade-fix2-module-probe.txt` 取代：`panasonic-ec.c:261-304` delayed thermal timer 每秒无条件运行，`panasonic-ec-core.h:504-549/370/468-497` trip 无 ownership 检查并执行 4 个 EC/AML handback 写（即使 FIRMWARE），M3 测试 `222-232` 已断言；因此 fresh 安装不自动加载模块/不启动服务，只 enable+提示重启；旧 `upgrade-fix-module-probe.txt` raw 保留不改、已标 SUPERSEDED。
### 5) 普通用户权限 vs root-only
- `ec/evidence/p6/upgrade-fix-permissions.txt`：UID 1000 + 仅附加 `sv-ctl` 组（CapEff=0）：`sv tier`/`firmware`/`turbo` 写 `/var/lib/sv/{tier,mode,turbo}` rc0 `intent_written=true`/`config_updated=false`、config 不变；`sv fan-speed N`/`0` 写/删 `/run/sv-sentinel/manual-fan`；`/etc/sv/config.toml` 0644 root 不可写；root-only `fan-profile`/`pl`/`fan percent`/`preset`/`restore` rc3 `config write failed` 且无副作用。无 setuid/sudo。备注：`fan-profile` 在 config 写失败前删组可写 marker（既有语义，无越权）；`config migrate --to <可写目标>` 非 CLI root-gated（既有语义）。

## 版本/产物/门禁/证据

- 版本 `0.2.0-6`：`packaging/version.env` REVISION=6、RPM Release 6、Arch pkgrel 6（`sv.install` `CURRENT=0.2.0`）、`m4` 期望 `0.2.0-6`、Deb 输出 `ec/evidence/p6/upgrade-sv_0.2.0-6_amd64.deb`；Cargo/`VERSION_LINE` 保持 `0.2.0`/`sv 0.2.0`。
- 新 deb `ec/evidence/p6/upgrade-sv_0.2.0-6_amd64.deb`（468456 B，sha256 `e81b95a519b0bce7c1abadf015c157394ccf342bf65a29def83b7ca4b0a95e08`）：Version `0.2.0-6`/Depends `systemd, dkms`/Recommends headers+mokutil/**payload 16**（新增 `source.sha256`、`/etc/default/sv`、`50-sv.preset`）/无 helper/无静态 ko/解包 `sv --version`=`sv 0.2.0`/config `8648d4a9...`/DKMS 源+清单一致/unit 无 ExecStartPre。
- 门禁：`cargo fmt --check` rc0；`cargo test --offline --locked` **205 passed / 0 failed**（原 203 + 2 新测试）；clippy `-D warnings` rc0；release build rc0；`check-versions.sh` OK (0.2.0-6)；`m3` 末行 `M3 OFFLINE CHECK: OK`（kernel hash 不变）；`m4` 末行 `M4 OFFLINE CHECK: OK`（临时 deb 与交付 deb 仅归档 mtime 不同）；`p6-try-restart-tests`/`p6-version-cleanup-tests`/`p6-fresh-install-tests`/`p6-permission-tests`/`p6-header-dkms-sim` 全 rc0。
- 证据（`ec/evidence/p6/upgrade-fix-*`，旧 `upgrade-*` raw 不改）：precheck、verifier-fail、module-probe、fresh-install、permissions、unit-fix、try-restart-tests、cleanup-tests、header-dkms、build、test-summary、deb-inspect、final-state、git-check、sha256sum。`upgrade-fix-sha256sum.txt` 26 hash entries（+1 注释行），不含自身，`sha256sum -c` rc0；旧 `upgrade-sha256sum.txt`/`cli-sha256sum.txt`/`p5-8-sha256sum.txt` 仍 rc0；旧十组私有 mount namespace bind 旧 config 备份 verify rc0（实际 `/etc` 保持 `8648d4a9...`）。

## 未验证/保留

Phase 1 尚无独立 L2 verifier（待复核，不写 PASS）；不宣称 P6/P5 全量、M0–M6 全部通过、旧 waivers 关闭。未验证：真机部署/升级/回退/try-restart、真机 systemd 对主进程 exit 2 的重启行为、真机 fresh install/reboot 后 modules-load+服务启动验证、新内核安装/DKMS 自动重建/reboot/modules-load、Secure Boot/MOK、RPM/Arch 实际构建、真实 `/etc/sv.conf` 迁移、真机 vendor `0xFF`/staging 8 核、RTC/suspend/电池/边沿/M6-3/M6-4、加热/真实超温/ACPI 注入/真机 PL 边界/0x79/pl_active/security 0.2.0/live A/B/旧栈/acpi-call/额外内核/MOK/cli-daemon 拆分等。Phase 2 不执行。
