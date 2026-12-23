# Panasonic CF-SV1 内核补丁上游通道与提交通道整理（M5 初版 + M6 收尾更新，2026-12-23）

> **状态边界**：本文件仅整理上游提交通道、路径选项、提交清单与已知缺口；**尚未向上游提交任何 patch、未创建/发送邮件、未执行 upstream 账号或补丁提交流程，也未修改内核树/Kconfig/MAINTAINERS**。当前工作仍是 out-of-tree 模块与 `sv-next` 用户态/打包栈；M4 已按“通过 + 保留 waiver/carry-over”收口（见 `docs/gates.md`、`docs/authorization.md §5`）；M5 文档/报告完成（无待 verifier）；M6 真机收尾历史（P5-1 前）：当时测试机 cold boot `7.0.0-56-generic`、`sv 0.1.0-2`（`Depends: systemd, dkms`）、DKMS 当时仅 56 installed（48 内核/headers 于 2026-12-23 07:59 被用户 purge；M6B/M6D 的 48 记录为当时历史时点；M6F 纯文档收口不改证据/系统/代码），M6-1 PASS/M6B PASS/M6C/M6D PASS、M6-3 NOT MET/M6-4 PARTIAL（waiver 保留）；cold boot 时序 waiver 由 M6D 关闭。**P4 修复轮独立 verifier PASS（`8fd345c`，183 tests，纯离线）；P5-1 独立 L2 verifier PASS（`29df6b05...`，父 `8fd345c...`，无阻塞）；P5-0 离线终检 + P5-1 真机升级/切换与只读验证 + P5-2 受控写 EC 专项完成并获快速独立 verifier PASS（最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`，父 `a74b4d7...`；初始 FAIL→VFIX→快速 PASS 历史保留）+ P5-3A suspend/resume 与 MANAGED `rmmod` 交还结果 PARTIAL（s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过；**RTC 自唤醒未确认/失败**；MANAGED `rmmod` 交还 PASS；尚无独立 L2 verifier 复核）；当前测试机 `7.0.0-56-generic`、`sv 0.2.0-1`/`panasonic-ec/0.2.0`、DKMS 仅 0.2.0 installed，当前 live MainPID **239680** `sv:sv` 无 CAP（历史 P5-1 196762/P5-2-B 205150/P5-2 final 212268/P5-3A-1 安全恢复 236232 为各自时点）、managed/balanced/17 W 双值 17/17/quiet/vendor off/errors clean、doctor 18 checks healthy、config 默认未变、无 `acpi_call`、旧栈未恢复；回退未触发（无 `p5-2-rollback.txt`/`p5-3-rollback.txt`）；未发送 PL 0/0xFF/255、无 `0x79` 读回、`CEFM/EPLE/PEN1/PEN2` 仅只读属性观测；**M6-4 RTC 自唤醒 waiver 仍未关闭**；P5-3B reboot/cold boot、P5-4 soak/rollback/reinstall 演练、真机交互/负载/真实超温/ACPI 失败注入/回退演练未执行；不宣称 P5-3/P5 全量通过或旧 waivers 关闭**；不宣称 M0–M6 全部完整通过。

## 1. 当前 out-of-tree 实现事实

### 1.1 目录与预算

- `kernel/panasonic-ec/panasonic-ec.c`：780 行；`kernel/panasonic-ec/panasonic-ec-core.h`：675 行；合计 **1455 行 ≤ 1500 行预算**。
- `kernel/panasonic-ec/Makefile`：Kbuild 文件（15 行），构建 out-of-tree `panasonic-ec.ko`；无 RPM 实现（当前设计不暴露 RPM 接口）。
- `kernel/panasonic-ec/README.md`：41 行，out-of-tree 构建/约束说明。
- 证据：`ec/evidence/m1/`、`ec/evidence/m2/`、`ec/evidence/m3/`、`docs/abi.md`、`docs/contract.md`。

### 1.2 模块与 ABI 边界

- 模块文件与源码：`panasonic-ec.ko`（实际安装为 DKMS 压缩模块 `panasonic-ec.ko.zst`）；`modinfo`：`name=panasonic_ec`、`license=GPL`；M3 引入唯一模块参数 `heartbeat_timeout`（5–30，默认 15）；description 为 CF-SV1 EC telemetry / managed-write driver。
- **历史 M1–M6 源码 C/头文件 sha256（0.1.0 冻结源码，未变）**：`kernel/panasonic-ec/panasonic-ec.c`=`d4733d9f6a5e8663f2529d2543b5772871749a57bbbfd7ab81f781375e393c66`；`kernel/panasonic-ec/panasonic-ec-core.h`=`d6fab01b17d1e354fcd3c410315f79f729c6e93382654eaff62b4edb9cea9cdc`。**P1–P4/P5 0.2.0 源码（P5-1 当前 DKMS 源）**：`panasonic-ec.c`=`83a990d803aad3d3985d5aec5f421c605df5f9d1ded7eb8d493324ac81f27084`；`panasonic-ec-core.h`=`835b55b3dd9fd82c282a04e20c38a27edd9fe90c9da414a47de41c9398cf432b`（与 `docs/abi.md §10/§11` 一致）。
- **模块二进制 sha256（区分历史预编译与 DKMS 产物）**：
  - 历史 M3/M4 `7.0.0-48-generic` 预编译 `extra/panasonic-ec.ko`：`6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`（M4/0.1.0-1 历史阶段；M6B 已移除静态模块，不再部署）。
  - **历史 M6B/M6D DKMS 模块（0.1.0；48 后于 2026-12-23 07:59 被用户 purge；当前仅 56 installed，无 48 备用）**：当时（M6B/M6D 历史时点）48 `/lib/modules/7.0.0-48-generic/updates/dkms/panasonic-ec.ko.zst` sha256=`5f5ba5d1c3cb9630020cc024db2e1a2f7479c3a16bee1f15065274e114645310`（解压 `.ko` `cb8c012429fee6c4805bc5c0150f61080cbe179cf837a52c5696120b9474f9f4`），vermagic `7.0.0-48-generic`；**历史（M6B/M6D 0.1.0）** 56 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst` sha256=`64cbf0d61d0f0ee4b222554b92eadf9887dc43d28da7ac481c7b5eb38364c17c`（解压 `.ko` `21fc3a62ecf0622ae6521a1b24ef10f8e2273304c08b0efe4af1433b60c38c67`），vermagic `7.0.0-56-generic`；模块 `srcversion=CE3CBEE2672F7F6EED8176C`。**P5-1 当前（0.2.0）** 同一 56 唯一路径 `/lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst` sha256=`a738f1a038d88cb2d9245d811d3158a0c786bca05cb7f5a9c40b95a8fac07494`（解压 `.ko` `8e23f06401d0de5ad601fba83f81be015d64c8fc9113722e39c635e1a656f1b0`），vermagic `7.0.0-56-generic SMP preempt mod_unload modversions`，`srcversion=7B7E06B9BE1E882C9734FB3`。
- hwmon 标准遥测：5 路 `tempN_input` + `tempN_label`（`memory`/`skin1`/`skin2`/`vr`/`charger1`），只读属性；实际平台位于 `/sys/devices/panasonic_ec/hwmon/hwmonN`（M1-8 48 内核为 `hwmon8`；M6D 56 cold boot 为 `hwmon6`）。
- vendor/控制属性：`panasonic_ownership`、`panasonic_errors`、`pwm1`、`pwm1_enable`、`power1_cap`、`panasonic_curve`、`panasonic_heartbeat`、`panasonic_pen1`/`panasonic_pen2`/`panasonic_cefm`/`panasonic_eple` 等（详见 `docs/abi.md`）；默认加载归属 `FIRMWARE` 且默认加载零普通控制写；受控写由 M2/M3 ABI 与安全门控约束。
- ACPI/AML/EC 边界：仅对白名单 DMI `CFSV1*`（真机 `CFSV1-2`）工作；模块通过既有 ACPI EC 命名空间/AML 对象只读遥测与受控写入，不调用 `acpi_call`、不使用裸 EC/任意 AML、不做 `/proc/acpi/call` 访问；单 mutex 串行化状态/写入，失败/交还路径为 best-effort 交还 `FIRMWARE`；M3 安全硬化包括心跳/看门狗、临界温度独立保护、suspend/resume 保持 `FIRMWARE`、reboot/exit 交还与 `panasonic_errors` 扩展（详见 `docs/abi.md`、`docs/contract.md`）。
- 测试/证据：M1 只读真机验收、M2 真机写 EC 步骤 0–6、M3 离线 PASS 与真机低风险子集 A/B/C/E/F（G SKIPPED）、M4 离线/部署/soak/回滚/重装（历史 48/0.1.0-1）、M6 真机收尾（acpi_call 清理、满载 soak 提前安全停止、suspend/resume 部分、DKMS 打包 0.1.0-2、真实 56 cold boot）均记录在 `ec/evidence/` 与 `docs/gates.md`；详见 `docs/test-report.md`。

### 1.3 DKMS 过渡与打包/M4/M6 部署事实

- DKMS 过渡：`packaging/dkms/dkms.conf` 当前 `PACKAGE_NAME="panasonic-ec"`、`PACKAGE_VERSION="0.2.0"`（P4/P5；历史 M6B 为 `0.1.0`）、`BUILT_MODULE_NAME[0]="panasonic-ec"`、`BUILT_MODULE_LOCATION[0]="."`、`DEST_MODULE_LOCATION[0]="/updates"`、`AUTOINSTALL="yes"`，通过 `make -C /lib/modules/${kernelver}/build M=...` 构建/清理；DKMS 是 out-of-tree 过渡方案，不是上游最终形态。
- 打包骨架：`packaging/deb/{build-deb.sh,control.in,postinst.in,prerm.in,postrm.in,conffiles}`、`packaging/rpm/sv.spec`、`packaging/arch/{PKGBUILD,sv.install}`、`packaging/README.md`；RPM/Arch 因 `rpmbuild`/`makepkg` 缺失仅做静态检查，未实际构建（Arch `post_remove`/RPM `%postun` DKMS 卸载顺序为已知静态限制）。
- **历史 0.1.0-2 DKMS-only 打包事实（M6B，独立 verifier PASS；历史时点）**：新 deb `ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` sha256=`d4cb6b980af7763a7363fd19dac5a3deab803502e2ea262018f4a66b53f170b9`；Package `sv 0.1.0-2`、`Depends: systemd, dkms`；仅安装 DKMS 源 `/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}`，不再包含静态 `.ko`；`postinst` 对当前内核幂等注册 `panasonic-ec/0.1.0` 并 `dkms add/build/install`、校验模块路径与 vermagic；`prerm`/`postrm` 清理 DKMS 注册；升级 `0.1.0-1→0.1.0-2` 由 dpkg 移除旧 `extra/panasonic-ec.ko`；`AUTOINSTALL="yes"` 用于内核更新后重构建；当时（M6B 时点）48/56 模块位于 `/lib/modules/<kver>/updates/dkms/panasonic-ec.ko.zst`（见 §1.2；48 后于 2026-12-23 07:59 被用户 purge，当前仅 56 installed、无 48 备用）；M6B `bash scripts/m4-offline-check.sh` exit0 `M4 OFFLINE CHECK: OK`。
- **P4/P5 当前打包与真机升级事实（2026-12-23，P5-1 后）**：P4 最终 deb `ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb` sha256=`9982aa0a0393d301d70e7becd1067551bfc35b386b15c369cfbaba467ba2d1ab`；Package `sv 0.2.0-1`、`Depends: systemd, dkms`、payload 13 文件含 `/usr/share/doc/sv/config.toml.default`（与 `systemd/config.toml` 逐字一致）、无静态 `.ko`；Debian 新增 `preinst` 在 dpkg 删除旧源前清理旧 `panasonic-ec/0.1.0`（源存在→`dkms remove ... --all` 失败 fail；broken 旧源缺失→精确 `/var/lib/dkms/panasonic-ec/0.1.0` 目录清理并拒绝 symlink；fresh no-op/幂等），`postinst` 仅保留防呆断言并幂等注册/构建/安装/校验 `panasonic-ec/0.2.0`、sysusers/tmpfiles/chown/chmod、默认配置才调用 `config migrate`（失败非致命告警、保留旧文件/配置、不覆盖已改新配置）、depmod/daemon-reload/udev reload；RPM `%pre`/Arch `pre_install`/`pre_upgrade` 同语义（工具缺失仅静态检查未实际构建）。P5-1 真机 `dpkg --install` 升级成功（exit0；`sv 0.2.0-1 install ok installed`；`preinst` 清旧 `0.1.0` DKMS，`postinst` 安装 `0.2.0` 并创建 `sv-ctl`；`dkms status` 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`；`/etc/sv.conf` 不存在故真实配置迁移未触发、无 conffile 提示；回退未触发（无 `p5-2-rollback.txt`）；P5-1 已获独立 L2 verifier PASS `29df6b05...`；**P5-2 已获快速独立 verifier PASS `f488fb10ff1ec74c3de0264e38ff97ff91211205`（父 `a74b4d7...`；历史初始 FAIL（仅文档/证据汇总事实准确性）→ VFIX 修正（`p5-2-verifier-fix.txt`）→ 快速 verifier PASS 保留）**，已完成受控写 EC 子集（PL 双值/`power1_cap` 兼容/安全非法拒绝、vendor on/off 交互、显式 handback、计划 watchdog fail-safe 已验证；其余未验证见 §4）；**P5-3A 结果 PARTIAL（尚无独立 L2 verifier 复核）**：s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过、**RTC 自唤醒未确认/失败**（IRQ1 i8042/serio0 键盘源提前唤醒、未二次 suspend）、MANAGED `rmmod` 交还 PASS（201 ms <15 s、无残留/dmesg clean、不伪称读回 handback）；当前 live MainPID **239680**（历史 P5-1 196762/P5-2-B 205150/P5-2 final 212268/P5-3A-1 恢复 236232 为各自时点）、managed/balanced/17/17/quiet/vendor off/errors clean/doctor 18/18；P5-3B/P5-4 等未执行；**M6-4 RTC 自唤醒 waiver 仍未关闭**；不宣称 P5-3/P5 全量通过或旧 waivers 关闭。
- **M6C/M6D 真机 cold boot 事实（独立 verifier PASS）**：真实 cold boot 进入 `7.0.0-56-generic`（新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`）；`systemd-modules-load` 07:22:50 自动加载 `panasonic_ec` 早于 `sv.service` 07:22:52；PID 848 `sv:sv` 无 CAP、NRestarts=0、managed/heartbeat1/errors 0/0/0/0/die_source=ok/last_reason=none、doctor exit0 healthy；hwmon6 写属性/`no_turbo` 0664 root:sv、读属性 0444 root:sv、`sv` 组写测试 rc0；初始 AC=0 电池策略 `power-saver/10W/no_turbo=1/quiet`，插回 AC 后 `balanced/17W/no_turbo=0/on_battery=false`；`acpi_call` 不加载、`/proc/acpi/call` 不存在；**当时（M6C/M6D 历史时点）** 48 内核/headers 保留 Advanced 备用、DKMS 当时 48/56 installed（后于 2026-12-23 07:59 被用户 purge 48 内核/headers；当前仅 56 installed、无 48 备用，未重装任何内核）；旧 `sv` 栈保持卸载/备份未改/未恢复。**cold boot/重启后 udev/no_turbo 时序 waiver 关闭**。观察：本地 MOK key 未 enrolled、Secure Boot disabled/Setup Mode → 内核日志 `panasonic_ec: loading out-of-tree module taints kernel`/`module verification failed...`（模块已签名但当前未获信任，签名/enrollment 流程未执行）。
- **历史 M4-6A/6B 部署事实（2026-12-23 当时，保留为历史快照，不改写为 56 测得）**：内核 `7.0.0-48-generic`；新 deb `m4-6-sv_0.1.0-1_amd64.deb` sha256=`dfb77afa72bedef41eb5c8765672e83275431a684561ad5fbe42e55159557ea3`；`sv 0.1.0-1` 安装成功（`Depends: systemd`），`sv` 用户/组 UID/GID 974、`/run/sv` 0755 `sv:sv`、config 0644 root:root（默认 sha `c2b9c0b1...`）；udev 规则安装并实测 hwmon 写属性 0664 `root:sv`/读属性 0444、`intel_pstate/no_turbo` 0664 `root:sv` 且 `sv` 组写 access 通过（当时 cold boot 时序为 waiver，后由 M6D 关闭）；`sv.service` enabled+active、`sv:sv` 无 CAP、state `managed/heartbeat1/errors clean`、`sv doctor --json` exit 0；`systemd-analyze security` 3.9 OK（`ProtectKernelTunables` 按设计未启用等暴露项已记录）；soak 1994 s/384 样本、回滚/purge、重装与 184 s/36 样本短观察通过；旧 `sv` 栈保持卸载/备份未改/未恢复。

## 2. 上游路径选项（未决；不替用户/上游做决定）

> 以下比较按 `design.md §3.1` 与已知约束整理；未与 upstream maintainers 沟通，未做最终选型。所有“待确认/未决”点均保留，不假定上游接受任一方案。

| 比较维度 | 选项 A：扩展现有 `panasonic-laptop` | 选项 B：新驱动 `panasonic-ec` | 未决点 |
|---|---|---|---|
| ACPI EC 访问与命名空间 | 复用现有平台驱动/EC 命名空间的可讨论路径，需确认对象重叠/冲突与回归影响 | 独立 out-of-tree 驱动/ABI 路径清晰（当前实现），但需定义与现有 `panasonic-laptop` 的共存/互斥与 EC 访问边界 | 是否允许与现有驱动共存、`panasonic_ec` 命名空间/设备节点归属、AML 对象所有权待上游确认 |
| hwmon ABI / 标准属性 vs vendor attrs | 可能倾向复用标准 hwmon/power 接口；现有 vendor 属性映射需重审 | 当前 5 路标准 temp/label + vendor 控制属性，迁移/兼容与消费者影响需评审 | 上游是否接受 vendor attrs；标准 `pwm1`/`power1_cap`/`fan1`/温度接口映射与命名待确认 |
| DMI 白名单 / 平台覆盖 | 现有驱动覆盖策略可能更广；`CFSV1*` 专用行为需放入平台表 | 当前 DMI 白名单仅 `CFSV1*`（`CFSV1-2` 实测）；跨 SKU/BIOS 未验证、白名单不放宽 | 上游 DMI 表范围、跨 SKU/BIOS 兼容与 fail-closed 策略待确认 |
| power/platform_profile/PPD 仲裁 | 与 power/platform 框架的交互需重新设计 | 当前明确不写 EPP/platform_profile，仅报告 `ppd_maybe` 检测；PPD/真实电源状态未验证 | 上游 `platform_profile`/EPP/PPD 仲裁与用户态策略接口未决 |
| 维护责任 / ABI 稳定性 | 可借助既有维护者/路径，但需承担扩展维护与回归风险 | 新驱动需明确维护者、ABI 承诺与兼容策略（当前 vendor ABI 有过 M1–M3 演进） | 维护者/提交者责任、ABI 稳定边界待用户与上游讨论 |
| Kconfig/Makefile 集成 | 需在现有驱动 Kconfig/Makefile 内增加配置/依赖 | 当前仅 out-of-tree Kbuild `Makefile`；上游需新 Kconfig/Makefile 接入 | 内核树 Kconfig 依赖、目标架构/配置矩阵待确认 |
| 无 RPM | 现有驱动/平台代码与无 RPM 约束需核对 | 当前驱动不暴露 RPM；上游可能期望/质疑缺少 RPM 遥测 | 是否必须提供 RPM/其他接口，或明确记录为范围外，待评审 |
| 测试方式 | 需回归现有驱动测试并增加 CFSV1 真机测试 | 当前有 host/mock/static + 真机只读/受控/故障/soak/冷启动证据（真机 48 历史 M1–M4/M6B/M6D 时点已测、后于 2026-12-23 07:59 被用户 purge；当前 56 DKMS 构建与 56 cold boot 已测）；更多内核版本/MOK 签名矩阵未全验证 | 上游 CI、KUnit/内核版本矩阵、真机验收与签名矩阵待确认 |

**结论**：两条路径均保留，不在本文件内决定；建议在提交 patch 前先与 hwmon、platform-x86、ACPI/power 维护者确认命名空间/ABI/PPD 仲裁与维护责任，再展开所选路径的系列补丁。

## 3. 提交清单（准备项；本轮未发送）

1. **Patch series 划分**（按逻辑可回溯拆分）：
   - 读遥测/只读 ABI（hwmon 5 路 temp/label、只读 sysfs/错误计数、DMI 白名单/fail-closed）。
   - 受控写/PL/curve/_FSL 等控制路径与顺序/失败交还语义（依据 M2 ABI 与测试）。
   - watchdog/thermal/PM（suspend/resume）/reboot/exit fail-safe 与 `panasonic_errors` 扩展（依据 M3）。
   - 文档/测试/示例（含 `docs/abi.md` 对应上游文档摘要、宿主/静态测试与真机报告引用、Kconfig/Makefile 目标形态说明）。
2. **Commit message / 元数据**：每个 patch 说明问题、硬件范围（`CFSV1-2` DMI）、ACPI/hwmon/安全边界、测试结果与证据路径；附 `Signed-off-by`（DCO）；运行/准备 `checkpatch.pl` 检查；按上游要求处理 `Reported-by`/`Tested-by`/`Reviewed-by`（当前无上游评审，不虚构）。
3. **MAINTAINERS / subsystem 归属**：`hwmon` 与 `platform-x86` 的可能归属待确认；涉及 ACPI EC/AML 命名空间、`power/platform_profile`/PPD 仲裁的接口需 ACPI/power/platform 维护者评审。
4. **需上游评审的接口**：ACPI EC/AML 访问与命名空间共享；hwmon 标准属性与 vendor attrs 去留；`platform_profile`/EPP/PPD 仲裁与只读检测边界；DMI 表范围/跨 SKU 策略；Kconfig/Makefile/依赖；模块参数与 sysfs ABI 稳定性；无 RPM 约束。
5. **随附真机测试报告与证据索引**：`docs/test-report.md`（2026-12-23，含 M1–M4 历史 48/0.1.0-1 证据摘要、M6 真机收尾/冷启动/0.1.0-2 历史时点、P5-0/P5-1 升级/只读验证、P5-2 受控写 EC 专项与 P5-3A suspend/resume+MANAGED `rmmod` 实测；当前环境（P5-3A-2 后，以 `docs/test-report.md` §1/§5C/§5D 为准）`CFSV1-2`/`7.0.0-56-generic`/`sv 0.2.0-1`/DKMS `panasonic-ec/0.2.0`/MainPID 239680；P5-2 已获快速独立 verifier PASS `f488fb1...`（初始 FAIL/VFIX 保留）；P5-3A PARTIAL/RTC 自唤醒未确认/失败、MANAGED `rmmod` 交还 PASS、P5-3A 尚无独立 L2 verifier 复核；P5-3B/P5-4 等未执行）及对应 `ec/evidence/m1..m6` 清单（证据为本地 git-ignored 文件，上游提交时需按上游格式脱敏/附摘要）。
6. **内核版本 / MOK 签名矩阵**：真机曾覆盖 `7.0.0-48-generic`（历史 M1–M4 与 M6B/M6D 时点 DKMS 备用模块；48 内核/headers 后于 2026-12-23 07:59 被用户 purge，当前仅 56 且无 48 备用，未重装任何内核）与当前 `7.0.0-56-generic` cold boot（M6D，DKMS 模块）；本地 MOK 签名/enrollment 流程未执行，M6D 观察到 Secure Boot disabled/Setup Mode、本地 MOK key 未 enrolled、模块加载 taint/module verification failed；DKMS 过渡（`packaging/dkms/dkms.conf`；历史 M6B `sv 0.1.0-2`，当前 P5-1 `sv 0.2.0-1`，均 `Depends: systemd, dkms`）仅覆盖 out-of-tree 装载，不是上游最终形态；更广目标内核版本范围、config 依赖（`CONFIG_ACPI`/`CONFIG_DMI`/`CONFIG_HWMON` 等）与签名矩阵待确认。
7. **实际操作状态**：**未执行 `git format-patch` 发送、未发邮件、未使用 upstream 账号/流程、未向上游仓库推送任何内容（本地 `sv-next` 仓库按轮次提交并推送 `origin/master`，与上游仓库无关）**；本文件只是提交通道整理。

## 4. 已知上游缺口 / 未验证 / waivers（逐项，不宣称通过）

- **PPD / `platform_profile` 仲裁未决**：当前不写 EPP/platform_profile，仅 `ppd_maybe` 检测报告；真实电源状态/PPD 实际行为未验证。
- **die 源 / `coretemp`**：die 温度来自 `x86_pkg_temp`/`TCPU` 最大值的已知 fallback 语义，跨平台/上游 `coretemp` 对接未决/未验证。
- **历史 M3 G 跳过项（M3/M4 时点快照）**：真机 suspend/resume 当时 skipped（`mem_sleep=[s2idle]`、无本地控制台/可靠 RTC 唤醒保障，未执行 `echo mem`；后续 M6-4 已实际触发真实 suspend/resume，见下）；真机 AML 失败注入无安全非后门注入器，host/mock 覆盖；真实超温不人为加热/改阈值/越安全线；reboot/shutdown notifier 未触发/未验证（M6C/M6D 正常 `shutdown -r`/cold boot 非 notifier fail-safe 注入）。
- **真机 AML 失败注入**：无安全非后门注入器，M3 G 跳过；host/mock 覆盖。
- **真实超温**：不人为加热/改阈值/越安全线；M3 G 跳过，仅 host/static 与低风险 `die_source`/`thermal_trips=0` 观察。
- **reboot/shutdown notifier**：不执行 reboot/shutdown/poweroff；M3 G 跳过，notifier 未触发/未验证。
- **高负载/长时热 soak（历史 M4 时点）**：M4 soak 为 idle/轻载稳定场景（1994 s/384 样本），真实高负载/长时热变化未验证；后续 M6-3 结果见下。
- **真机冷启动/重启后 udev/`no_turbo` 时序**：M4 waiver **已由 M6D 真实 56 cold boot 验证关闭**（modules-load 先于 `sv.service`，权限 0664 root:sv，sv 写测试通过）；更广硬件/Boot 固件组合仍待确认。
- **MOK/Secure Boot 签名验证**：M6D 观察到 Secure Boot disabled/Setup Mode、本地 MOK key 未 enrolled、模块加载 taint/module verification failed；未执行签名/enrollment。
- **高负载/长时热 soak**：M4 为 idle/轻载稳定场景（1994 s/384 样本）；M6-3 满载尝试因 VR 51.25 °C 硬停止线于 185.3 s 安全停止（未达 30–60 min，waiver 保留）。
- **真机 suspend/resume（M6-4 PARTIAL）**：真实 s2idle suspend/resume 与 FIRMWARE 保持、显式 `systemctl reload sv` 恢复 managed 已验证；RTC 可控自唤醒未验证（alarm +45 s 后实际睡眠约 353 s、唤醒源未明确），保留 waiver。
- **旧栈恢复 waiver**：旧 `sv` 栈保持卸载/备份未改，未执行恢复演练；M2 carry-over/旧栈恢复 waiver 保留。
- **RPM/Arch 实际构建缺失**：`rpmbuild`/`makepkg` 不可用，仅静态检查；未实际构建/安装 RPM/Arch 包（Arch `post_remove`/RPM `%postun` DKMS 卸载顺序限制未实测）。
- **security 暴露项**：`systemd-analyze security` 3.9 OK 但 `ProtectKernelTunables` 按设计未启用（需 sysfs 写）及其他暴露项已记录，不宣称完全加固。
- **`tests/m3/check_static.py` 弱检查**：已知空/弱检查保留，未在本轮修改。
- **M2 其余硬件验证项**：EPLT 受控观测、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动窗口、电池 80% 阈值、`TFN2`、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等仍未验证/未确认。
- **P5-2 未验证项（明确保留）**：P5-2 已验证受控写子集（见 `docs/abi.md §11.5`）并获快速独立 verifier PASS `f488fb1...`（初始 FAIL/VFIX/PASS 历史保留）；真实 ACPI/EC 失败注入与 fail-safe（仅离线）、真机 PL `0`/`0xFF`/255 拒绝（仅离线，真机从未发送）、真实超温/临界注入、`pl_active` 直接读回（无 sysfs 属性）、soak/rollback 演练（P5-4）、真机 `off/on/autostart`/menu/follow、负载/加热、真实配置迁移、回退演练、`systemd-analyze security` 对 0.2.0 单元、RPM/Arch 实际构建；`CEFM`/`EPLE`/`PEN1`/`PEN2` 仅只读属性/AML 状态观测，**不声称 `0x79` 寄存器读回**。**P5-3A 结果 PARTIAL（尚无独立 L2 verifier 复核，见 `docs/abi.md §11.6`）**：s2idle suspend/resume 机制/FIRMWARE hold/显式 SIGHUP 恢复通过；**RTC 自唤醒未确认/失败**（IRQ1 i8042/serio0 键盘源提前唤醒、未二次 suspend；**M6-4 RTC 自唤醒 waiver 仍未关闭**）；MANAGED `rmmod` 交还 PASS（201 ms <15 s、exit0/无残留/dmesg clean、不伪称读回 handback）；当前 live MainPID 239680；P5-3B reboot/cold boot、P5-4 soak/rollback/reinstall 演练等仍未验证；不宣称 P5-3/P5 全量通过或旧 waivers 关闭。
- **M2/M3 完整通过**：M2/M3 仍未标完整通过（历史/waivers 保留）；M4 按“通过 + 保留上述 waivers/carry-over”收口（cold boot 时序 waiver 已由 M6D 关闭），不把 waivers 写成通过；M6 为 M6-1 PASS/M6B PASS/M6C/M6D PASS + M6-3 NOT MET + M6-4 PARTIAL，不宣称 M0–M6 全部完整通过。
- **托盘**：可选 `sv-tray` 决定 defer/not implemented（不进入核心验收，不声称交付）。
- **上游提交**：仍未实际提交任何 upstream patch/邮件、未使用 upstream 账号/流程。
