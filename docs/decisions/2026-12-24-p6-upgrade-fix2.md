# 2026-12-24 — P6-UPGRADE-FIX2 Phase 1：修复 verifier 唯一阻断（模块 probe/thermal timer 安全断言不实），fresh 改为 enable+重启生效，文档/测试/默认解析边界纠正（版本 `0.2.0-7`）

状态：**Phase 1 离线实现/测试/证据/文档完成；尚无独立 L2 verifier（待复核）；Phase 2 不执行**。
基线 HEAD `a4f8ea0f370c59cff6c3b61e5ba6fd9ea997b7ed`（父 `cf4ff4e5682b53c2e382e3b96f3b744d5d9f688f`）；本轮零系统写入/不部署/不改 live/不改 `kernel/**`/不改旧证据 raw/旧包/旧仓库/不改菜单隔离克隆 `/root/sv-next-menu`。

## 背景（verifier FAIL 唯一阻断）

独立 L2 verifier 对 `0.2.0-6`（HEAD `a4f8ea0...`）返回 FAIL：提交范围/原阻断 1–3/fresh 大部分/权限/门禁/205 tests/离线包/live 均 PASS；**唯一阻断**是模块 probe/thermal timer 安全断言不实。源码核实：
- `kernel/panasonic-ec/panasonic-ec.c:261-304` delayed `panasonic_ec_thermal_workfn` 在 init（`798` 行调度）后每秒无条件运行；`295-298` 在 thermal hit 时调用 `thermal_trip`。
- `kernel/panasonic-ec/panasonic-ec-core.h:504-549` `thermal_step` 无 ownership 检查；`thermal_trip` 无条件 `fail_safe` + `plan_handback`（`370/468-497`），即使 FIRMWARE 也执行 4 个 EC/AML 写（`FSL(0)`/`SEFM(0)`/`SEPL(1)`/`EC88(curve cool)`）。
- `tests/m3/test_panasonic_ec_m3.c:222-232` 已断言调用 4 次且 “even when already FIRMWARE, trip forces a best-effort handback”。
- `kernel/panasonic-ec/README.md:27`、`docs/abi.md:21` 早有记录。

旧 `ec/evidence/p6/upgrade-fix-module-probe.txt` 与 README/docs/decisions/authorization 多处错误结论（trip 受 MANAGED 保护、周期路径只读、FIRMWARE 无写、fresh 自动加载模块安全）必须纠正。旧证据 raw 文件原样保留不改，在新证据/文档明确标 SUPERSEDED；旧 `0.2.0-6` deb（`e81b95a5...`）保留不改。

## 决策/实现

### 1) fresh 安装移除自动加载/启动/轮询（只 enable + reboot required）
- Debian `postinst` fresh 路径（`configure` 且 `$2` 为空）移除 `modprobe panasonic_ec`、`systemctl start sv.service`、`systemctl stop sv.service`、`is-active`/active+managed 轮询/`/run/sv/state.json` 检查、loaded 模块预加载比对与自动 start/stop；packaging 脚本不再出现 modprobe 自动命令，仍无 rmmod/insmod/EC/sysfs 写/root shell/哨兵/自动修复守护。
- 支持硬件（只读 DMI `product_name`，仅 `CFSV1*`）+ `AUTO_ENABLE_CLOSED_LOOP=yes` 首次安装：仅首次写 `/var/lib/sv/mode` `sv\n` `chown sv:sv-ctl` `chmod 0664`（已存在不覆盖；symlink/非普通文件拒绝）、`systemctl preset sv.service`（必要时 `systemctl enable sv.service`）、`daemon-reload`；**不加载模块、不启动服务**。输出明确 `fresh install complete: sv.service enabled; reboot required — panasonic_ec will load via modules-load.d and sv.service will start after reboot (not started now)`；不假称 started/managed，不是静默 inactive。
- 模块/DKMS/headers 失败：warning + repair hints（headers/DKMS/reboot），继续 sysusers/tmpfiles/迁移/daemon-reload/udev，仍 preset/enable、跳过加载/启动、`reboot required`、configure rc0；非模块硬错误仍 fail。
- 不支持硬件 / `AUTO_ENABLE_CLOSED_LOOP=no` / 非法值：dormant，不写 mode、不 preset/enable/start；非法/空值有明确警告，不静默回落 yes。
- 若模块已预加载，fresh 仍不自动 start/不热操作，统一要求重启。
- `systemd/sv.service` 已含 `After=systemd-modules-load.service systemd-sysusers.service systemd-tmpfiles-setup.service`（重启后模块先加载），保留无 `ExecStartPre`、`ExecStart=/usr/bin/sv daemon`、主进程 precheck exit2 + `RestartPreventExitStatus=2`、`Restart=on-failure` 与既有安全项。
- 升级路径保持：`$2` 非空不写 mode/不自动 preset/enable/start/stop（含 `--force-confnew`）、保留 disabled/mode/conffile；仅 active+模块一致安全 try-restart（mismatch/unknown/missing/modinfo fail/DKMS 源不一致 skip + `reboot required` + rc0）；阻断 1/2/3 原修复保留；真正 DKMS 硬失败仍严格 fail。

### 2) `/etc/default/sv` 解析边界
- `read_auto_enable` 逐行解析，不 source/exec：去 CR、trim 首尾空白、忽略空行与 `#` 整行注释、可选 `export ` 前缀、`key = value` 允许空白、可选匹配单/双引号；仅处理后精确 `yes` 启用。
- 文件或变量缺失默认 `yes`；`no` → dormant note；空值（`""`/`''`/裸空）、非法/未知值、未闭合引号、尾随垃圾 → dormant + 明确 warning（不静默回落 yes）。
- `scripts/p6-fresh-install-tests.sh` 新增 defaults-* 覆盖：缺文件、缺变量、注释/空行/CRLF、前导空白、export、`"yes"`/`'yes'`、`"no"`、`""`/`''`/裸空、非法 `maybe`、`yesfoo`、`yes # comment`、未闭合引号。

### 3) 测试/静态门禁更新
- `scripts/p6-fresh-install-tests.sh` 改 fresh 成功场景：断言 0 次 modprobe、0 次 `systemctl start/stop/is-active`、0 次 sleep/state.json、服务不 active；preset/enable/mode/reboot 提示；新增预加载模块仍不 start、preset/enable 失败、DKMS/headers/modinfo 失败仍 enable+reboot、mode 非普通/symlink/chown/chmod 失败可见、defaults 解析边界、升级全部保留场景。
- `scripts/m4-offline-check.sh`：packaging 脚本禁止任何 modprobe token；`fresh_install_bootstrap` 不得含 start/stop/is-active/phase managed/modprobe；systemctl 允许动作移除 start/stop；版本期望 `0.2.0-7`；payload 16、source.sha256、/etc/default/sv、50-sv.preset、unit 无 ExecStartPre/含 ExecStart+RestartPreventExitStatus=2。
- `scripts/p6-try-restart-tests.sh` 静态断言同步禁止 modprobe/start/stop。

### 4) 文档/证据纠正
- 新 `ec/evidence/p6/upgrade-fix2-module-probe.txt` 记录准确源码行、4 ops、M3 断言与结论；旧 `upgrade-fix-module-probe.txt` raw 不改并标 SUPERSEDED。
- README、`docs/{abi,cli,cli-compat,contract,daemon,gates,refactor-plan,test-report,upstream}.md`、`packaging/README.md`、旧 decision 更正注记与本文件同步纠正；authorization 仅 append-only 追加修订/结果（0 deletions）；旧证据/旧包/旧仓库/旧 config 备份保留。
- 低严重度校正：旧 `upgrade-fix-sha256sum.txt` 实际 26 entries（+1 注释行）；Debian `postrm remove` 与 `purge` 差异按实际说明。

## 版本/产物/门禁/证据

- 版本 `0.2.0-7`：`packaging/version.env` REVISION=7、RPM Release 7、Arch pkgrel 7、`m4` 期望 0.2.0-7；Cargo/`VERSION_LINE` 保持 `0.2.0`/`sv 0.2.0`。
- 新 deb `ec/evidence/p6/upgrade-sv_0.2.0-7_amd64.deb`（469182 B，sha256 `56a448dee3efae43bac4e9d41fe6029d2b478baa73935790996e096cd0464a9a`；旧 `0.2.0-6` `e81b95a5...`/`0.2.0-5` `71879373...`/`0.2.0-4` `bc751e16...` 不覆盖不改）：Version `0.2.0-7`/Depends `systemd, dkms`/Recommends `linux-headers-generic | linux-headers-amd64, mokutil`/amd64/payload 16（含 `source.sha256`、`/etc/default/sv` conffile、`50-sv.preset`）/无 `/usr/lib/sv` helper/无静态 ko/解包 `sv --version`=`sv 0.2.0`/config `8648d4a9...` 与仓库一致/DKMS 源+清单一致/`conffiles` 含 `/etc/sv/config.toml`+`/etc/default/sv`/unit 无 ExecStartPre 含 ExecStart+RestartPreventExitStatus=2/控制脚本 `sh -n` 与安全检查通过/无 modprobe token/无 systemctl start/stop。
- 门禁：`cargo fmt --check` rc0；`cargo test --offline --locked` **205 passed / 0 failed**（Rust 无改动；新增覆盖在 shell 测试）；clippy `--all-targets -- -D warnings` rc0；release build rc0；`check-versions.sh` `check-versions: OK (0.2.0-7)`；`m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`（kernel C/H/ko hash 不变）；`m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`（静态规则新语义、payload 16）；`p6-try-restart-tests.sh`、`p6-version-cleanup-tests.sh`、`p6-fresh-install-tests.sh`（42 PASS 场景，含 defaults-* 17 项）、`p6-permission-tests.sh`、`p6-header-dkms-sim.sh` 全 rc0。
- 证据 `ec/evidence/p6/upgrade-fix2-{precheck,verifier-fail2,module-probe,fresh-install,defaults-parse,unit-fix,try-restart-tests,cleanup-tests,header-dkms,build,test-summary,deb-inspect,final-state,git-check,sha256sum}.txt`；`upgrade-fix2-sha256sum.txt` 覆盖 fix2 证据+新 deb+旧 deb/当前 config/旧 config 备份/模块 zst/旧 sha 文件，不含自身，verify rc0；旧 sha 仍 verify rc0。

## 未验证/保留

Phase 1 尚无独立 L2 verifier（待复核，不写 PASS）；不宣称 P6/P5 全量、M0–M6 全部通过、旧 waivers 关闭。未验证：真机 fresh install/reboot 后 modules-load 加载模块与 systemd 启动服务顺序/fresh 真实 thermal trip；真机部署/升级/回退/try-restart；真机 systemd 主进程 exit 2 重启行为；新内核安装/DKMS 自动重建/reboot；Secure Boot/MOK；RPM/Arch 实际构建；真实 `/etc/sv.conf` 迁移；真机 vendor 0xFF/staging 8 核；RTC/suspend/电池/边沿/M6-3/M6-4；加热/真实超温/ACPI 注入/真机 PL 边界/0x79/pl_active/security 0.2.0/live A/B/旧栈/acpi-call/额外内核/MOK/cli-daemon 拆分等。Phase 2 不执行。
