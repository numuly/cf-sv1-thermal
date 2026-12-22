# Panasonic CF-SV1 真机测试报告（M5 初版 + M6 真机收尾/冷启动，2026-12-23）

> **范围/状态**：本报告汇总既有 M1–M4 真机实测证据与 M6 真机收尾/冷启动/DKMS 打包实测证据（`ec/evidence/`，git 忽略），不新增测试轮次之外的系统变更、不改代码/历史证据；M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/当前活机状态 PASS），M4 按“通过 + 明确保留 waiver/carry-over”收口；M5 文档/报告已完成（无待 verifier；未实际提交 upstream；可选 `sv-tray` 决定 defer/not implemented）；M6-1 PASS、M6B PASS（独立 verifier）、M6C/M6D PASS（独立 verifier，真实 56 cold boot）、M6-3 NOT MET（VR 硬停止线安全提前停止，waiver 保留）、M6-4 PARTIAL（真实 suspend/resume 与 FIRMWARE/显式 reload 恢复通过；RTC 可控自唤醒未验证，waiver 保留）；**cold boot/重启后 udev/no_turbo 时序 waiver 由 M6D 关闭**；不宣称 M0–M6 全部完整通过或 M2/M3 完整通过。所有未执行/waiver 项见 §6。

## 1. 环境与测试对象

- 测试日期：2026-12-23（部分 M1/M2 证据记录为 2026-12-22，按证据原始日期引用）。
- 机器：Panasonic CF-SV1，`DMI product_name=CFSV1-2`（`ec/evidence/m1/env.txt`、`ec/evidence/m4/m4-6-precheck.txt`、`ec/evidence/m6/m6d-coldboot-56.txt`）。
- **当前 M6 环境（2026-12-23）**：内核 `7.0.0-56-generic`（`BOOT_IMAGE=/boot/vmlinuz-7.0.0-56-generic`），boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`；软件包 `sv 0.1.0-2`（`Depends: systemd, dkms`，新 deb `ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` sha256 `d4cb6b980af7763a7363fd19dac5a3deab803502e2ea262018f4a66b53f170b9`）；DKMS `panasonic-ec/0.1.0` 48/56 installed（`dkms 3.2.2-1ubuntu1`）；`linux-image/headers-7.0.0-{48,56}-generic` 均 installed（48 保留 Advanced 备用，56 当前）；模块路径仅 `/lib/modules/<kver>/updates/dkms/panasonic-ec.ko.zst`（无 `extra/` 静态模块）：48 sha256 `5f5ba5d1c3cb9630020cc024db2e1a2f7479c3a16bee1f15065274e114645310`（解压 `cb8c012429fee6c4805bc5c0150f61080cbe179cf837a52c5696120b9474f9f4`），56 sha256 `64cbf0d61d0f0ee4b222554b92eadf9887dc43d28da7ac481c7b5eb38364c17c`（解压 `21fc3a62ecf0622ae6521a1b24ef10f8e2273304c08b0efe4af1433b60c38c67`），vermagic 分别为对应内核；内核源码未变（C `d4733d9f6a5e8663f2529d2543b5772871749a57bbbfd7ab81f781375e393c66`、header `d6fab01b17d1e354fcd3c410315f79f729c6e93382654eaff62b4edb9cea9cdc`）；hwmon `hwmon6`；`sv.service` MainPID 848 `sv:sv` 无 CAP、NRestarts=0、managed/heartbeat1/errors 0/0/0/0/die_source=ok/last_reason=none、doctor exit0 healthy；AC 已插回，实时策略 `balanced/17W/no_turbo=0/on_battery=false`；`acpi_call` 不加载、`/proc/acpi/call` 不存在；旧 `sv` 栈卸载/备份未改/未恢复。
- **历史 M1–M4 环境（保留为历史快照，不改写为 56 测得）**：内核 `7.0.0-48-generic`；`uname`: `Linux mint 7.0.0-48-generic #48-Ubuntu SMP PREEMPT_DYNAMIC Wed Dec  2 13:12:37 UTC 2026 x86_64 GNU/Linux`；构建/测试工具（`ec/evidence/m1/env.txt`）：gcc 15.2.0、GNU Make 4.4.1、kmod/modinfo 34.2、udevadm 259、python3 3.14.4；软件包 `sv 0.1.0-1`（M4 新 deb `m4-6-sv_0.1.0-1_amd64.deb` sha256 `dfb77afa72bedef41eb5c8765672e83275431a684561ad5fbe42e55159557ea3`；`Depends: systemd`）；模块 `panasonic-ec.ko` / modinfo `name=panasonic_ec`，license GPL，vermagic `7.0.0-48-generic SMP preempt mod_unload modversions`；M3/M4 历史模块 sha256 `6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`（M2 阶段为 `12702a9c...`，按历史证据区分）。
- 证据根：`/root/sv-next/ec/evidence/`（M0–M6 子目录；以下证据路径均为该根下路径）。当前活机只读观测见 `ec/evidence/m6/m6e-final-commit.txt`（及历史 `ec/evidence/m5/m5-completion.txt`）。

## 2. M1 实测摘要（只读内核模块）

- 离线/静态：内核头文件/构建、静态无写路径审计、ABI/udev 语法检查；M1-5 首次真机加载返回 `EINVAL`（未加载，已记录），M1-7 补齐 `.is_visible` 后重建并在 M1-8 真机重试成功（证据 `m1/real-load-*`、`m1/real-retry-*`）。
- 真机只读验收：`insmod` exit 0，hwmon 注册为 `/sys/devices/panasonic_ec/hwmon/hwmon8`；`rmmod` exit 0，无模块/sysfs 残留、dmesg 无 WARN/Oops；只读属性与权限符合 M1 ABI。
- 5 路温度/labels（M1-8 重试，`m1/real-retry-attrs.txt`）：`temp1..5_input`=`26750,25750,24750,29150,25750` m°C，`temp1..5_label`=`memory,skin1,skin2,vr,charger1`；`panasonic_ownership=firmware`；`panasonic_cefm=0x0`/`eple=0x1`/`pen1=0x0`/`pen2=0x0`；`panasonic_errors` 两次计数 0/0；目标写/控制属性该阶段不存在或只读。
- 温度对照（`m1/real-retry-temp-compare.txt`）：`memory↔SEN1(zone3)`、`skin1↔SEN2(zone4)`、`skin2↔SEN3(zone5)`、`vr↔SEN4(zone6)`、`charger1↔SEN6(zone7)` 差值均 0 m°C。
- 零写审计（`m1/real-retry-zero-write-audit.txt`）：M1-8 真机全程仅只读预检/只读 sysfs/thermal 与授权加载/卸载；未写 EC/sysfs、未调用 `acpi_call`、未读写 `/proc/acpi/call`、未执行非授权 AML；errors 0/0、dmesg 无错误。跨 SKU/BIOS 与 udev 规则真实组权限留给 M4/后续（见 §6）。

## 3. M2 实测摘要（真机受控写 EC 步骤 0–6）

- 证据：`m2/real-write-summary.txt` 及 `m2/real-write-step0..step6*.txt`；M2 模块 sha `12702a9ce2c4292646b9c9fdfc434aa02a1bf1784470b47c662e6bd6943173da`。
- 步骤结果（全部 PASS，按长期授权执行）：
  - Step 0/1：锁定只读/解锁 ABI、MANAGED takeover、非法 ownership 拒绝。
  - Step 2：`panasonic_curve` quiet/cool、非法 curve 拒绝。
  - Step 3：`pwm1_enable=1`、`pwm1=1/50/100`、非法 `101`/`abc` 拒绝、`pwm1=0` 释放。
  - Step 4：PL 10/5/20 W（manual override 保留、非法 PL 拒绝）。
  - Step 5：auto 10 W + `pwm1_enable=3` handback + 可选 `ownership=firmware` handback。
  - Step 6：MANAGED + manual 50 + 20 W 后 `rmmod` 交还并观测卸载后基线。
- RAPL 实测（`m2/real-write-step4-rapl.txt`、`real-write-summary.txt`）：10/5/20 W 分别为 **9.96219 / 4.96277 / 14.66970 W**；handback/baseline **9.96368 W**；额外 20 W→handback `15.34506→9.96382 W`；`rmmod` 后基线 **9.96249 W**。20 W 实测 14.66970 W 低于旧参考 17.01 W，但在约定 `[12.76,21.26] W` 容差内，作为观察项保留（不声称读回/RPM；quiet/cool 短窗热差有限，无 RPM/`0x79` 读回）。
- 安全/状态：PEN1=`0x1/0x32/0x64`，PEN2=`0x0`、CEFM=`0x0`、EPLE=`0x1`；`panasonic_errors` 全程 0/0；最高 skin/VR/die=`21150/26750/39000 m°C`；无 fail-safe 触发；未写 PL `0x00`/`0xFF`，无裸 EC/ACPI/AML 调用；最终无模块/无 sysfs、旧 `sv` 无残留、旧仓库未变。M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；其余 M2 硬件项见 §6）。

## 4. M3 实测摘要（安全硬化与低风险真机子集）

- 离线实现/自检（独立 verifier PASS 接受 `81ec1d7`；`m3/m3-offline-*.txt`）：移除 `allow_writes`，唯一参数 `heartbeat_timeout` 默认 15/范围 5–30（越界 `-EINVAL`）；`panasonic_heartbeat` 0664（写 `1` 需 MANAGED，非法/未 MANAGED 拒绝）；watchdog/thermal 周期 1 s，skin≥43000/VR≥52000/die≥90000 m°C 连续 3 次，die 缺失降级；suspend/resume 保持 `FIRMWARE`，reboot/exit 交还；`panasonic_errors` 兼容扩展；静态检查内核 C 780 + header 675 = **1455 ≤ 1500**；模块 sha `6bcea743...` 不变。
- 真机低风险子集 A/B/C/E/F PASS、G SKIPPED（证据 `m3/real-{precheck,stepA-default,stepB-params-heartbeat,stepC-watchdog,stepE-thermal,stepF-reload,drill-summary}.txt`）：
  - **A 默认加载/零写**：`insmod` exit0、hwmon8、`heartbeat_timeout=15`，`ownership=firmware`/`pwm1_enable=3`/`curve=cool`/`heartbeat=0`/`pwm1=0`/`power1_cap=0`/min-max=`3000000/20000000`/CEFM=`0x0`/EPLE=`0x1`/PEN1=`0x0`/PEN2=`0x0`；temps=`21150/20050/19550/23750/22650 m°C`；errors 两次 `acpi=0 invalid=0 wd=0 thermal=0 die_source=ok last_reason=none`；未执行 sysfs 写（默认加载零 EC 写，thermal 1 s 读 `EC50`）；`rmmod` exit0 无残留。
  - **B 参数/心跳边界**：合法 5/30 加载 exit0 回读 5/30；非法 4/31/0/-1 `insmod` exit1 `Invalid parameters`、无模块/sysfs/EC 读写；非 MANAGED heartbeat 写 exit1 状态/errors 不变；MANAGED takeover/heartbeat 写/有效 handback 读回一致（handback 写 EC 为有效交还，非零写测试）。
  - **C 心跳保持 + watchdog**：`heartbeat_timeout=5` 加载/managed exit0，8 次每秒 `heartbeat=1` 写 exit0；停止 sleep 8 后交还 `ownership=firmware`/`pwm1_enable=3`/`curve=cool`/`heartbeat=0`/`watchdog_timeouts=1`/`thermal_trips=0`/`acpi_errors=0`/`invalid_temp=0`/`die_source=ok`/`last_reason=watchdog`；+1 s 再读稳定；`rmmod` exit0。
  - **E 临界低风险观察**：默认加载 sleep 5 后 `die_source=ok`/`thermal_trips=0`/`acpi=0`/`invalid=0`/`wd=0`/`last_reason=none`，temps `21150/20050/19550/23750/22150 m°C`；未加热/未改阈值/无 false trip。
  - **F 卸载/重载**：默认 5 次 `insmod/rmmod` exit0 无残留/dmesg 无错；1 次 MANAGED 加载 + heartbeat 写 + `rmmod` exit0 无残留/dmesg 无错（卸载后无法读回 handback 结果/errors，以 `rmmod exit0`/无残留/无 dmesg 异常为证）。
- G SKIPPED（未验证）：`real-suspend-resume.txt`、`real-aml-fail.txt`、`real-over-temp.txt`、`real-reboot-notify.txt`（原因见 §6）；已知 `tests/m3/check_static.py` 弱检查保留。M3 真机演练未执行完整全量，不标 M3 完整通过/完成；最终无模块/无 sysfs、hwmon 恢复 8 项基线、旧仓库 HEAD=`4b517f6f...` status 空。

## 5. M4 实测摘要（用户态 daemon/CLI/systemd/udev/packaging/soak/回滚/重装）

- 离线/可部署性：M4-5 `7e2e076` 修复获 verifier PASS（接受 `7e2e076`+`a141b1f`）；生产 Rust 2489 / 测试 1688 / 合计 4177 行（≤2500/≤6000）；内核 C 780 + header 675 = 1455 ≤1500；模块 sha 未变。M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口）。
- **M4-6A 部署/权限/服务/故障演练**（证据 `m4/m4-6-*`）：
  - Precheck：DMI `CFSV1-2`、内核 `7.0.0-48-generic`、`systemd is-system-running=degraded`（基线实际记录）、旧栈/备份 manifest OK、旧包/进程/unit/udev/账号/sysfs/模块干净。
  - 安装：`m4-6-sv_0.1.0-1_amd64.deb` sha=`dfb77afa...`；`dpkg -i` exit0；`sv` UID/GID 974、`/run/sv` 0755 `sv:sv`、config 0644 root:root、payload 13 文件/模块完整；postinst 未自动启动/加载。
  - 权限：udev reload + cpu trigger + `modprobe panasonic-ec`；hwmon8 默认 firmware/errors clean；hwmon 写属性 0664 `root:sv`、读 0444；`no_turbo` 0664 `root:sv` 且 `sv` 组写 access 测试通过（reload/模块重载路径；cold boot 时序为 waiver）。
  - 服务/健康：`enable --now` → enabled+active；MainPID `sv:sv` 无 CAP；state `schema_version=1`/`phase=managed`/`ownership=managed`/`heartbeat_ok=true`/`errors=0/0/0/0`/`die_source=ok`/`last_reason=none`；hwmon managed/heartbeat1；`sv doctor --json` exit0 healthy；`systemd-analyze security` **3.9 OK**（`ProtectKernelTunables` 按设计未启用、PrivateDevices/SystemCallFilter/RestrictAddressFamilies 等暴露项记录）。
  - CLI smoke：help/version/status/doctor、dry-run 不写配置、非法参数 exit2 且不写配置；合法 `tier balanced` 原子写 config 0644 + ExecReload SIGHUP 后 managed/errors clean；`tier auto` 恢复后 config sha 回到 `c2b9c0b1...`、MainPID 未重启/NRestarts 0、doctor exit0。
  - 故障演练：非法配置 SIGHUP → daemon 不崩溃，state `phase=error`/`ownership=firmware`/`heartbeat_ok=false`/last_error 含 `invalid config: pl watts 0...`（未直接打印 hwmon heartbeat 读数，heartbeat 0 由 state/ownership/代码语义推断）；恢复配置+reload 后 managed/errors clean/doctor exit0。stop/start → stopped/firmware/heartbeat0/pwm1_enable=3/curve cool，再 start managed/doctor exit0。SIGKILL → journal 记录 KILL 03:05:41→Scheduled restart 03:05:47（约 6s），脚本前后 wall 约 **8s**（19:05:41→19:05:49），NRestarts=1；未触发 15 s watchdog，重启为 clean 接管 managed。Watchdog 演练：SIGSTOP 后约 15–16s 内核 watchdog 交还 firmware/heartbeat0/cool/pwm1_enable3/watchdog_timeouts=1/last_reason=watchdog；CONT 后不自动抢回，doctor exit1 按语义；显式 SIGHUP 后确认接管 managed/heartbeat1，历史计数保留、doctor exit1。模块重载：stop→`rmmod panasonic_ec` exit0 无模块/sysfs→`modprobe panasonic-ec` exit0 hwmon8 默认 firmware/errors clean，权限/no_turbo 0664 root:sv 与 sv 写 access 通过→start 后 managed/doctor exit0。
- **M4-6B soak/回滚/重装/短观察**（证据 `m4/m4-6-soak.txt`、`rollback`、`reinstall`、`post-reinstall`）：
  - Soak：4×480 s 段，**elapsed 1994 s（33.2 min ≥1800 s）/384 样本/0 alert**；启动 1797966561/2026-12-22T19:09:21Z，结束 1797968555/2026-12-22T19:42:35Z；MainPID **436592 恒定**、NRestarts 0→0、service active、phase/ownership managed、heartbeat_ok true、hwmon managed/heartbeat1、errors 连续 0/0/0/0/die ok/last none、curve quiet/pl 17W/no_turbo 0；温度范围（m°C）：temp1 25250–26750、temp2 24250–25750、temp3 23150–25250、temp4 27750–29150、temp5 24250–25750；skin 24250–25750、vr 27750–29150、die 32000–37000；RAPL energy 首 106026948418→末 109410701658 µJ（**Δ=3,383,753,240 µJ**）；RSS 2908 kB 恒定、CPU 0.5% 恒定；config sha `c2b9c0b1...` 全程未变；journal/kernel 无新增 error/WARN/Oops。采样脚注：段 3 个别 ISO 时间戳与 epoch 跨秒差约 1 s（例 `seg=3 sample=5`），采样间隔约 5s±1s，总 elapsed 以首末 epoch=1994 s 计。
  - 回滚/purge：`disable --now`→inactive/disabled、phase stopped/ownership firmware/heartbeat_ok=false/pwm1_enable3/curve cool、无 sv 进程；`rmmod panasonic_ec` exit0 无模块/sysfs（rmmod 后无法读回 handover/errors，以 stop state + rmmod exit0/无残留/无 dmesg 异常为证）；`dpkg --purge sv` exit0，无包/`/usr/bin/sv`/unit/sysusers/tmpfiles/modules-load/udev/module/DKMS 源/`/run/sv`/sv 用户组残留，`/etc/sv` 最终 absent；旧 backup/旧仓库/旧 deb 未变、dmesg 无新错误。
  - 重装/最终短观察：同一 deb 重装成功，config 恢复默认 sha `c2b9c0b1...`；udev reload/cpu trigger/modprobe 后 hwmon8 默认 firmware/errors clean、权限 `no_turbo` 0664 root:sv 且 sv 写 access 通过；`enable --now` 后 active/enabled、新 MainPID 440540（证据时点；`sv:sv`，CapEff=0）、managed/heartbeat1/errors clean/doctor exit0。最终 **184 s（≥180 s）/36 样本/0 alert**，CPU **0.5–0.7%**，RSS 2876–2884 kB，RAPL 首 109631829815→末 110004945864 µJ，`no_turbo`/hwmon 写权限持续通过，无 `/tmp/m4-6-*` 残留。
  - 当前活机只读状态（2026-12-23 M5 检查，见 `m5/m5-completion.txt`）：`sv.service` active+enabled、MainPID 使用 `sv:sv` 无 CAP、state `schema_version=1/phase=managed/ownership=managed/heartbeat_ok=true/errors 0/0/0/0/die_source=ok/last_reason=none`、`sv doctor --json` exit0、package `sv 0.1.0-1` installed、module sha `6bcea743...`、config 0644 root:root sha `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90`（完整值见证据；前文缩写 `c2b9c0b1...`）；旧 `sv` 栈卸载/备份未改/未恢复。
- M4 最终记录：M4-6D 文档/索引与 `/tmp` 清理提交 `fb6c934` 已推送；M4-6E 文档收口提交 `916ff70` 已推送；最终独立 verifier **PASS** 接受 `916ff70`/M4-6E 文档收口（M4-6 真机证据/当前活机状态 PASS）；M4 按“通过 + 明确保留 waiver/carry-over”收口（不宣称 waivers 通过）。

## 5A. M6 真机收尾 / 冷启动 / DKMS 重打包实测摘要（2026-12-23）

- **M6-1 PASS（acpi_call 启动残留清理）**：仅删除 `/etc/modules-load.d/acpi_call.conf`（`ec/evidence/m6/acpi_call.conf.backup`，sha256 `8ac9c63aeaab198fa6ad5646bd891af881cecdb8b3a4f4acc57f91f6ad6cf717`）；未 rmmod；`acpi-call-dkms` 后由用户 autoremove、未重装；旧栈保持卸载/备份未改/未恢复（恢复旧栈需重装等属后续授权）。56 cold boot 确认 `acpi_call` 不加载、`/sys/module/acpi_call` 与 `/proc/acpi/call` 不存在（`m6d-coldboot-56.txt`）。
- **M6-3 NOT MET（waiver 保留：30–60 min 满载 soak）**：8 逻辑核满载（`sv-m6-soak.service`）于 elapsed 185.3 s/2026-12-23T06:30:47+08:00 达到 VR 硬停止线（`temp4_input=51250 m°C` = 51.25 °C ≥ 51 °C），监控当拍停止整个 unit cgroup 并冷却；未达 30–60 min/≥340 样本（实际 51 样本/0–250 s），未改阈值/未硬撑，非代码缺陷。观察时间线：`balanced→performance` @10 s、PL `17→20 W` @10 s、PL `20→19 W` @180 s；停载后 `performance→balanced` @250 s、PL `19→17 W`，最终 managed/balanced/quiet/17 W/no_turbo=0/errors clean/doctor exit0；curve/no_turbo 未切换（skin max 39.05、VR max 51.25、die max 74.0 °C，未达切换线）；errors 全程 0/0/0/0/die_source=ok/last_reason=none，无新增 journal/kernel error/WARN/Oops/trip；卸载后无 `yes` 进程/`sv-m6-*` unit 残留。
- **M6-4 PARTIAL（waiver 保留：RTC 可控自唤醒等）**：真实 s2idle suspend/resume 已发生（`PM: suspend entry (s2idle)` 06:32:42 → `PM: suspend exit` 06:38:35 CST）；唤醒后停在 `FIRMWARE`：`ownership=firmware/heartbeat=0/pwm1_enable=3/curve=cool/pwm1=0/power1_cap=17000000/no_turbo=0`，`panasonic_errors` 0/0/0/0/die_source=ok/`last_reason=resume`，daemon 不自动抢回（state 冻结快照 `phase=firmware`/`last_error` 含 `last_reason=suspend`，与 sysfs `resume` 语义差异已记录）；显式 `systemctl reload sv`（SIGHUP，非 restart）后恢复 managed/heartbeat=1/state managed/errors clean/doctor exit0 healthy 并稳定（MainPID 440540/NRestarts=0 不变）。**RTC 可控自唤醒未验证**：alarm +45 s 读回有效但 `systemctl suspend` 立即返回，脚本同秒清 wakealarm，实际睡眠约 353 s、唤醒源未明确（`/proc/driver/rtc` alarm_IRQ=no）；另观察到 AC/online 1→0 变化（非执行者修改），恢复后按电池策略 `power-saver/10W/no_turbo=1`，之后用户插回 AC 恢复 `balanced/17W/no_turbo=0`。证据 `m6-4-suspend-resume.txt`、`m6-4-journal-{k,sv,systemd}.txt`。
- **M6B PASS（独立 verifier PASS；DKMS 打包 0.1.0-2）**：`sv 0.1.0-2`（`Depends: systemd, dkms`）；postinst 幂等 `dkms add/build/install` 当前内核并校验 `dkms status installed`/`modinfo filename`/`vermagic`，缺工具/头/源码失败即报错；新增 `prerm`/`postrm` DKMS 清理；无静态 `.ko`，仅 DKMS 源 `/usr/src/panasonic-ec-0.1.0/{Makefile,panasonic-ec.c,panasonic-ec-core.h,dkms.conf}`；48/56 模块路径/哈希/vermagic 见 §1；新 deb `ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb` sha256 `d4cb6b980af7763a7363fd19dac5a3deab803502e2ea262018f4a66b53f170b9`，安装/升级/幂等验证通过；`bash scripts/m4-offline-check.sh`（M6B 时点，内核 48）→ exit0 `M4 OFFLINE CHECK: OK`；RPM/Arch 仅静态检查/未实际构建（已知限制：Arch `post_remove`/RPM `%postun` 在文件删除后清理 DKMS，卸载顺序未实际演练）。
- **M6C/M6D PASS（独立 verifier PASS；cold boot 时序 waiver 关闭）**：M6C 于 2026-12-23 07:19:22 CST 预检 PASS 后 `shutdown -r +3` 延迟调度重启（计划 07:22:22 CST，`shutdown -c` 可取消；至核验 boot_id `db1ccf48-...` 未变；证据 `m6c-*`）。M6D 真实 cold boot 进入 `7.0.0-56-generic`，新 boot_id `a75266d8-4ebb-4ab9-8afd-14ffe256279d`；`systemd-modules-load` 07:22:50 `Inserted module 'panasonic_ec'` 早于 `sv.service` 07:22:52；PID 848 `sv:sv`（974）无 CAP、NRestarts=0；managed/heartbeat1/errors 0/0/0/0/die_source=ok/last_reason=none、doctor exit0 healthy；hwmon6 写属性（含 `no_turbo`）`0664 root:sv`、读属性 `0444 root:sv`、`sv` 组写测试 rc0；初始 AC=0 电池策略 `power-saver/10W/no_turbo=1/quiet`，插回 AC 后实时 `balanced/17W/no_turbo=0/on_battery=false`；`acpi_call` 不加载/`/proc/acpi/call` 不存在；48 内核/headers 保留为 Advanced 备用、DKMS 48/56 installed 未卸载；旧栈无包/unit/进程残留。**cold boot/重启后 udev/no_turbo 时序 waiver 关闭**。
- **观察项/风险**：本地 MOK key 未 enrolled、Secure Boot disabled/Setup Mode → 内核日志 `panasonic_ec: loading out-of-tree module taints kernel`、`module verification failed: signature and/or required key missing - tainting kernel`；启动早期 `die thermal source unavailable; using EC skin/VR` 后恢复 `die_source=ok`/die_c 有值；`systemd-modules-load` 早期日志缺 `_SYSTEMD_UNIT` 字段（`journalctl -t`/`_PID=354` 可见自动加载）；无关 `ucsi_acpi PPM init failed` 等日志；`/usr/bin/svlc` 为 vlc-plugin-skins2 系统文件、非旧栈残留。当前 live 状态以 `m6e-final-commit.txt` 与实时只读为准（56/0.1.0-2/PID 848/AC balanced/17W/no_turbo=0/doctor exit0）。

## 6. 未执行 / waivers / carry-over（逐项，不宣称通过）

1. 真机 suspend/resume（M3 G 跳过，历史；M6-4 已实际触发真实 suspend/resume 与 FIRMWARE hold/显式 reload 恢复，但 RTC 可控自唤醒未验证，保留 M6-4 PARTIAL waiver；见第 15 项）。
2. 真机 AML 失败注入（M3 G 跳过；无安全非后门注入器，host/mock 覆盖）。
3. 真实超温/人为加热（M3 G 跳过；未改阈值/越安全线，host/static 与低风险观察覆盖；M6-3 因 VR 触及硬停止线安全停载）。
4. 真机 reboot/shutdown notifier（M3 G 跳过；M6C/M6D 验证了 `shutdown -r`/cold boot 正常路径，notifier fail-safe 未单独注入验证）。
5. 高负载/长时热 soak（M4 soak 为 idle/轻载稳定场景 `1994 s/384 样本`；M6-3 满载尝试于 185.3 s 因 VR 51.25 °C 硬停止线安全停止，未达 30–60 min/≥340 样本；长时高负载/热 soak waiver 保留）。
6. cold boot/重启后 udev/`no_turbo` 时序：**已由 M6D 真实 56 cold boot 验证关闭（不再是 waiver）**（modules-load 先于 `sv.service`、权限 `0664 root:sv`、`sv` 写测试 rc0、managed/doctor healthy；`ec/evidence/m6/m6d-coldboot-56.txt`）。
7. 旧栈恢复/恢复演练 waiver（旧 `sv` 栈保持卸载/备份未改/未恢复；恢复需按授权并重装依赖）。
8. RPM/Arch 实际构建（`rpmbuild`/`makepkg` 不可用，仅静态检查；已知 Arch `post_remove`/RPM `%postun` DKMS 卸载顺序限制未实测）。
9. security 暴露项（`systemd-analyze security` 3.9 OK；`ProtectKernelTunables` 按设计未启用等已记录，不宣称完全硬化）。
10. PPD/真实电源状态未验证（仅检测/报告，不写 EPP/platform_profile；M6D 观察到 AC 状态变化时的策略切换）。
11. `tests/m3/check_static.py` 弱检查/空检查保留未修改。
12. 其余 M2 硬件验证项（EPLT 受控观测、`0x79` 不可读回、曲线 `0x02` S0i3/`0x0D+`、冷启动窗口、电池 80%、`TFN2`、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）。
13. 可选 `sv-tray`：defer/not implemented（不进入核心验收，不声称交付）；M5 文档/报告已完成（无待 verifier）；尚未向上游提交任何 patch/邮件（见 `docs/upstream.md`）。
14. M6-3 长时满载 soak waiver（见第 5 项；NOT MET，非代码缺陷）。
15. M6-4 RTC 可控自唤醒/部分项 waiver（真实 suspend/resume、FIRMWARE 保持与显式 `systemctl reload sv` 恢复已验证；RTC 自唤醒/唤醒源未验证；PARTIAL 保留）。
16. MOK/Secure Boot 签名验证：M6D 观察到 Secure Boot disabled/Setup Mode、本地 MOK key 未 enrolled、模块加载 taint/module verification failed；未执行 MOK enrollment/签名验证流程。

> M2/M3 仍未标完整通过（历史/waivers 保留）；M4 按通过+waivers 收口（cold boot 时序 waiver 已由 M6D 关闭）；M6 按 M6-1 PASS/M6B PASS/M6C/M6D PASS + M6-3 NOT MET + M6-4 PARTIAL 收口，不宣称 M0–M6 全部完整通过或 waivers 已通过。
