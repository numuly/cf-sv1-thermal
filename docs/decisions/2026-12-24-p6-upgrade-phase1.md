# P6-UPGRADE Phase 1（收敛修订版）决策与维护清单

日期：2026-12-24（Phase 1 纯离线；零系统写入/不部署/不装内核/不联网）。
授权：`docs/authorization.md §5` 原始 P6-UPGRADE Phase 1 授权 + 收敛修订授权
（append-only，保留原始原文；相对 `3dba230` 0 deletions）。
契约：`tasks/TASKS.md` 顶部 P6-UPGRADE Phase 1 收敛修订版（executor 未编辑）。
基线：HEAD `4c595513fef3bf272a5214c6b7660122182f8ddc`；本轮独立提交父必须为该
基线；最终提交 hash 见 git 记录与 `ec/evidence/p6/upgrade-git-check.txt`。
当前在线未变（只读）：boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`、
MainPID 122849、`sv 0.2.0-4`、`/usr/bin/sv --version`=`sv 0.2.0`、
config sha `8648d4a9...`/150 B/0644、`/var/lib/sv` 空、doctor 18/18、AC=1。

## 1. 收敛决定（废弃复杂 helper / 模块热切换）

- 废弃并删除原草案的复杂升级辅助脚本（`/usr/lib/sv/sv-upgrade-restart`）
  及 stop→模块卸载→换模块→加载→start 热切换方案；最终包与最终 diff 不包含
  该 helper、`/usr/lib/sv/` payload、`rmmod`/模块热切换实现。
- 普通包升级采用最小受控行为：
  - Debian `postinst`（仅升级 `configure` 且 `$2` 非空）、RPM `%post`
    （仅 `$1 -ge 2`）、Arch `post_upgrade`（仅升级）在迁移/`daemon-reload`/
    udev reload 后，仅当 `systemctl is-active --quiet sv.service` 时执行一次
    `systemctl try-restart sv.service`。
  - 重启前比对 loaded `/sys/module/panasonic_ec/srcversion` 与当前内核
    on-disk `modinfo -k <kver>` 的 `srcversion`/`filename`/`vermagic` 及
    `/usr/src/panasonic-ec-0.2.0/dkms.conf`；任何不一致或无法确认时跳过
    try-restart 并明确提示 **reboot required**。
  - 首次安装/inactive 不启动不重启；无 `systemctl restart` 绕过、无
    rmmod/modprobe/模块热切换、无直接 EC/sysfs 写；失败清晰提示、保持固件
    安全、不循环；重复调用仍至多一次 try-restart（幂等安全）。
  - 内核升级/模块版本变化必须依赖发行版 DKMS `AUTOINSTALL` + kernel postinst
    hook（当前机 `/etc/kernel/postinst.d/dkms`，dkms 3.2.2）重建模块，随后
    重启由 `modules-load.d` 加载，再由新 daemon 接管；postinst 不在运行中
    卸载当前模块。
- 保留的原始 P6-UPGRADE 授权文本仅作历史；收敛修订授权已文末追加说明。

## 2. 内核自动适配 / headers / Secure Boot / MOK

- Debian `Depends: systemd, dkms`；`Recommends: linux-headers-generic |
  linux-headers-amd64, mokutil`。RPM `Recommends: kernel-devel`、`mokutil`；
  Arch `optdepends`：`linux-headers`、`mokutil`。
- `dkms.conf` 保持 `PACKAGE_NAME="panasonic-ec"`、`PACKAGE_VERSION="0.2.0"`、
  `AUTOINSTALL="yes"`，`MAKE/CLEAN` 使用 `/lib/modules/${kernelver}/build`；
  不重复打包/安装发行版已有 kernel postinst hook。
- 文档化新内核流程：安装 headers → 发行版 kernel hook 调用
  `dkms autoinstall` 重建/安装 → reboot → `modules-load.d` 加载模块。
- 离线验证（不写系统路径/不加载模块）：
  - 私有临时目录复制内核源 + `make -C /lib/modules/$(uname -r)/build
    M=<tmp> modules` 真实编译，`modinfo` 校验 name=`panasonic_ec`、
    license=`GPL`、vermagic 含 `7.0.0-56-generic`、srcversion
    `7B7E06B9BE1E882C9734FB3`；仓库内核 C/header/`.ko` hash 前后不变。
  - 私有 mount namespace + tmpfs + fake `dkms` 模拟真实
    `/etc/kernel/postinst.d/dkms` → `dkms_autoinstaller` →
    `dkms autoinstall --kernelver <kver>`；headers 缺失时确认跳过并输出提示。
  - 未做/未验证：真实新内核安装、真实 `dkms autoinstall` 构建/安装、
    reboot/modules-load 真机闭环、Secure Boot 开启/MOK 签名与 enrollment。
- Secure Boot/MOK 指引：`mokutil --sb-state`、查看 `/var/lib/dkms/mok.pub`、
  `mokutil --import <pub>`、reboot enroll；不自动签名/不自动密钥操作/不装包。
  当前机只读记录 Secure Boot disabled + Setup Mode（SetupMode=1），不宣称
  Secure Boot 已验证。

## 3. 模块缺失可见/可恢复

- `sv.service` 移除静默 `ConditionPathExists=/sys/devices/panasonic_ec`；
  新增固定 `ExecStartPre=/usr/bin/sv doctor --unit-precheck`，缺失模块/hwmon
  时 exit 2（配合既有 `RestartPreventExitStatus=2`）使 unit 明确失败并写入
  journal/stderr 修复提示；不引入 root shell/哨兵/额外权限/EC 写。
- `sv doctor` 新增 7 项只读检查（原 18 → 25）：
  `module_loaded`、`module_file`（含 `.ko.zst`）、`kernel_headers`、`dkms`、
  `postinst_hook`、`dkms_stale`、`secure_boot`；文本/`--json`/`--kv` 均输出
  `kernel`、`secure_boot`、`setup_mode`、失败 `hints`（含 `apt install
  linux-headers-$(uname -r)`、`dkms autoinstall`、加载模块提示、
  `mokutil --sb-state` / `mokutil --import /var/lib/dkms/mok.pub` 等）。
  只读、无新外部命令、不自动修复/签名/装包。
- 新 release 二进制只读跑当前 live：25/25 全 true，`--unit-precheck` exit 0，
  前后 config sha/PID/`/var/lib/sv` 未变；在线实际 `/usr/bin/sv` 仍为
  `0.2.0-4`（未部署）。

## 4. 版本集中 / 通用旧 DKMS 清理

- 单一版本源 `packaging/version.env`：`VERSION=0.2.0`、`REVISION=5`；
  `scripts/check-versions.sh` 校验 Cargo/Cargo.lock/`VERSION_LINE`、
  `dkms.conf`、`control.in` 模板化 `@VERSION@-@REVISION@` 与渲染输出、RPM
  Version/Release、Arch pkgver/pkgrel/`CURRENT`、m4 期望 `0.2.0-5`；
  `build-deb.sh` 从该源渲染 control 与 maintainer scripts；默认输出
  `ec/evidence/p6/upgrade-sv_0.2.0-5_amd64.deb`。
- 通用清理替换硬编码旧版本逻辑：严格限定包名 `panasonic-ec` 与数字版本
  模式 `^[0-9]+(\.[0-9]+)+$`，处理 `/usr/src/panasonic-ec-<ver>`、
  `/var/lib/dkms/panasonic-ec/<ver>` 与 dkms 注册；拒绝 symlink/异常路径；
  dkms 缺失时安全做文件系统清理；幂等；不误删其他包/非版本条目。
  升级预阶段保留当前 `0.2.0` 源/树与 `kernel-*` 链接；卸载清理全部版本含
  当前 `0.2.0` 与 `kernel-*` 链接。
- 测试覆盖：正常升级、重复幂等、损坏注册（源缺失仅清树）、缺 dkms、
  symlink（源/树/base）拒绝且目标保留、卸载清全部、其他包保留。

## 5. 离线门禁与产物（Phase 1 结果）

- `cargo fmt --check`、`cargo test --offline --locked`（**203 tests passed**，
  含新增 7 个 `p6_upgrade_doctor` 测试；原 18→25 checks 适配）、
  `cargo clippy --offline --locked --all-targets -- -D warnings`、
  `cargo build --offline --locked --release` 全部 exit 0。
- `scripts/check-versions.sh` → `check-versions: OK (0.2.0-5)`。
- `scripts/m3-offline-check.sh` → 末行 `M3 OFFLINE CHECK: OK`，kernel C/header
  hash 不变（`83a990d8...`/`835b55b3...`），仓库 `.ko` 不变（`0ae1473c...`）。
- `scripts/m4-offline-check.sh` → 末行 `M4 OFFLINE CHECK: OK`；临时 deb
  Version `0.2.0-5`、Depends `systemd, dkms`、Recommends
  `linux-headers-generic | linux-headers-amd64, mokutil`、13 payload、无静态
  `.ko`、无复杂 helper、新 unit ExecStartPre、无静默 Condition。
- 离线新 deb：`ec/evidence/p6/upgrade-sv_0.2.0-5_amd64.deb`（454998 B，
  sha256 `71879373e142f200b728c3fe1021099dcdadcc751754254adfe88719d330ec96`），
  `dpkg-deb -f/-c/-x/-e` 校验通过；解包 `/usr/bin/sv --version`=`sv 0.2.0`；
  config/default 与仓库一致；DKMS 0.2.0 源一致；无 `/usr/lib/sv`。
- 离线脚本全部 exit 0：`p6-try-restart-tests.sh`、
  `p6-version-cleanup-tests.sh`、`p6-header-dkms-sim.sh`（均为私有 namespace/
  临时目录/fake PATH；无真实系统写/无真实升级脚本运行）。
- 旧资产保留：`cli-sv_0.2.0-4_amd64.deb` `bc751e16...`、p5-7 `47fa7174...`、
  p5-5 `064f1d46...`、p4 `9982aa0a...`、旧 config 备份 `c2b9c0b1...`、旧证据/
  旧 sha/旧仓库 clean `4b517f6f...` 未改。

## 6. 未验证/保留边界（不宣称通过）

- Phase 1 尚无独立 L2 verifier（待复核）；不写 verifier PASS。
- 真机部署 `0.2.0-5`/升级/回退/try-restart 实测、新内核安装/dkms 自动重建/
  reboot/模块加载、RPM/Arch 实际构建（`rpmbuild`/`makepkg` 缺失）、
  Secure Boot 开启/MOK 签名/enrollment、真实 `/etc/sv.conf` 迁移、suspend/
  RTC/电池/边沿/长时 soak/加热/ACPI 注入/真机 PL 0/0xFF/255/0x79/pl_active/
  security 0.2.0/live A/B/旧栈恢复/acpi-call/额外内核/`cli.rs`/`daemon.rs`
  拆分等仍保留未验证/waivers；不宣称 P6/P5 全量或 M0–M6 全部通过。
- Phase 2 草案：备份当前 config/保留旧包与回退 config → 单写者 stop→rmmod→
  `dpkg --force-confnew --install upgrade-sv_0.2.0-5_amd64.deb` → 验证升级路径
  触发受控 try-restart（模块一致）/跳过提示重启（不一致）、新 PID、健康、
  doctor 25/25、回退 `0.2.0-4` 或旧包并守 FIRMWARE；不真机做模块热切换/
  新内核 boot/Secure Boot/MOK/硬件压力。

## 7. 未来维护清单（版本、打包、升级、回滚、MOK）

1. 版本 bump：改 `packaging/version.env`（`VERSION`/`REVISION`），同步 RPM
   `Version`/`Release`、Arch `pkgver`/`pkgrel` 与 `arch/sv.install` 的
   `CURRENT`、`dkms.conf`/Cargo/VERSION_LINE、`m4` 期望版本；跑
   `scripts/check-versions.sh`。
2. 打包：`build-deb.sh` 渲染模板；检查 13 payload、无静态 ko、控制脚本
   `sh -n`、Recommends/Depends、unit precheck/无 Condition、README 不含旧
   版本清理硬编码。
3. headers/DKMS：确认 `dkms.conf` `AUTOINSTALL=yes` 与
   `/lib/modules/${kernelver}/build`；不要打包发行版 kernel postinst hook；
   新内核依赖发行版 hook 自动重建 + reboot + modules-load。
4. 升级：普通包升级仅 active 时 try-restart；模块版本/ABI 不一致或未知时
   跳过并提示重启；禁止重新引入复杂 helper/模块热切换/rmmod/modprobe。
5. 清理：通用清理只按 `panasonic-ec` 包名 + 数字版本模式；绝不删除
   symlink/其他包/非版本条目；升级保留当前版本，卸载清全部；验证缺 dkms/
   幂等。
6. 回滚：保留旧包与旧 config 备份；单写者 stop→rmmod→安装旧包→恢复 config
   →modprobe/start→验证；异常保持 FIRMWARE 安全态并记录证据。
7. Secure Boot/MOK：`mokutil --sb-state`；检查 DKMS 生成 MOK pub；需要时
   人工 `mokutil --import` 并重启 enroll；文档/doctor 仅提示，不自动签名或
   装包。
8. 证据/文档：保留旧证据/旧包/旧仓库；Phase 1 仅离线；真机与新内核/Secure
   Boot 验证需独立契约/用户授权/verifier 复核后再宣称。
