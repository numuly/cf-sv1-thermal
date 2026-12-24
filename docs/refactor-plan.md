# sv-next 旧功能保留与补齐实施计划

> **文档性质**：计划文档（2026-12-23 重写；P0 文档/决策/契约完成；P1 受控 ABI 离线实现完成；**当前阶段：P2 用户态策略层离线实现完成（verifier PASS `e25887e`）+ P3 完整用户可见命令面/菜单/doctor 离线实现完成（verifier PASS `f1cb3f0`）+ P4 systemd/udev/打包 0.2.0-1/DKMS 0.2.0 与升级/回退离线实现/构建/校验完成 + P4 修复轮（verifier FAIL 修复：preinst 升级清理、RPM/Arch pre 阶段、tmpfiles 仅目录、write_atomic O_EXCL、离线升级模拟）离线完成并获独立 verifier PASS（最终提交 `8fd345c76dfe5b5288f4249ba193364100ea9225`，183 tests；P4 纯离线、未真机）+ P5-0 离线终检与 P5-1 真机升级/切换与只读验证完成（`sv 0.1.0-2`→`sv 0.2.0-1`/`panasonic-ec/0.2.0`；P5-1 已获独立 L2 verifier PASS `29df6b05...`）+ P5-2 受控写 EC 专项真机验证完成（A 授权/预检/回退计划；B step 0–4 通过 + 一次非计划 watchdog 停止线事件如实记录；B2 修正轮单脚本补齐 steps 5–7 + 计划 step 8；**P5-2 已获快速独立 verifier PASS：最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`（父 `a74b4d76c7f7a4b8c29ac1d5472e668333f68fff`；历史链 `29df6b0`/`8bfd8e1`/`a74b4d7`/`f488fb1`）；初始 L2 verifier FAIL（仅文档/证据事实准确性）→ VFIX 修正（`p5-2-verifier-fix.txt`）→ 快速 verifier PASS 历史保留**）+ **P5-3A 新栈 suspend/resume（RTC 自唤醒）与 MANAGED `rmmod` 交还真机验证完成，总体 PARTIAL**（A-0 授权/只读预检/回退计划；A-1 s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过，**RTC 自唤醒未确认/失败**（IRQ1 i8042/serio0 键盘源提前唤醒、未二次 suspend）、停止线安全恢复 PID 236232；A-2 MANAGED `rmmod` 交还 PASS（201 ms <15 s、无残留/dmesg clean、不伪称读回 handback）；**P5-3A-2 时点 MainPID 239680**（P5-4A-IR-2/P5-4B 时点 live 见下 P5-4A-IR 记录 284949；P5-3B-2 后当前 live boot 702e5fdc/PID 875 见 P5-3B/P5-3B-2 节）；**P5-3A 执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL）**）+ **P5-4A 真机回滚 `0.2.0-1`→`0.1.0-2`→重装 `0.2.0-1` 与已安装 CLI 临时文件迁移完成（旧栈 PID 259140、重装后 P5-4A-1 时点 MainPID 261676、doctor 18/18、config sha 未变；IR-1 首次恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE，用户确认外部测试结束关闭后 IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点）、5 次稳定采样无 errors 增长/EBUSY/跳变；无停止线/无失败恢复触发；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 热负载致 thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束、IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））**）**（P5-1/P5-2/P5-3A/P5-4A 真机执行按 `docs/authorization.md §5` 与 P5/P5-2/P5-3A/P5-4A 契约；P5-3B 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）），P5-4 其余（soak/负载等）留后续契约/授权；**P5-4B 已尝试受控 CPU 负载 soak（2026-12-23；P5-4B-1；目标 1800 s）：transient unit `sv-p5-4b-soak.service`（8× `yes` + 1 s 独立自动停止线监控）停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）（11 样本；max skin 27250/VR 34450/die 49000 m°C；errors 全程 clean；无 thermal trip/无需恢复；自负载清理无残留）；停止后 live 同 PID 284949 健康/doctor 18/18/config sha 未变；**soak 未达 1800 s（停止线提前停止），不得宣称达标/P5-4B PASS/M6-3 waiver 关闭；M6-3 30–60 min 长时 soak waiver 保留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）；未重跑第二轮；不进入 P5-3B/P5-4 其余；不宣称 P5-4A 全量/P5 全量通过或旧 waivers 关闭**）。
> **实施主体**：`/root/sv-next`。历史/计划基线 commit `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`（P5-4A 提交；当前 HEAD 见 git 记录；父 `3dba230086b323c2de3bdedce95f437bc8de5aad`；P5-4A 基线曾为 `3dba230...`（父 `f488fb10ff1ec74c3de0264e38ff97ff91211205`）；P5-3A 基线曾为 `f488fb1...`；P0 文档轮基线曾为 `bfe94d9505910984fb8b48f1f9cf61ed1046b9e5`，P1 基线 `9917c1065a47eb48ffc6d0fabcbc514f91302c80`）；P5-4A-IR-2/P5-4B 时点运行栈（P5-4A-IR-2 后）为 `sv 0.2.0-1` + `panasonic-ec/0.2.0`（kernel `7.0.0-56-generic`；P5-4A-IR-2/P5-4B 时点 MainPID 284949（P5-4A-1 时点 261676；P5-3B-2 后当前 live boot 702e5fdc/PID 875）；历史 P0–P4/P5-1 时点为 `sv 0.1.0-2`/P5-1 PID 196762、P5-2-B 恢复 205150、P5-2 final 212268、P5-3A-1 安全恢复 236232、P5-3A-2 239680、P5-4A-1 回滚旧栈 259140）；旧栈未恢复、`acpi-call-dkms` 未重装、`linux-image-7.0.0-48-generic`/headers 已 purge、仅 56、无 48 备用。
> **只读来源**：`/root/sv1/sv`（HEAD `4b517f6f6940b42837d98bcc883149b852dac50e`，只读参考，不改不运行）。
> **决策依据**：用户 2026-12-23 最新决策，记录于 `docs/decisions/2026-12-23-sv-next-refactor.md`；冻结契约与 ABI 规格见 `tasks/TASKS.md` 顶部 P0/P1/P2 契约。先前计划草案与相关旧结论已被该决策记录标记 superseded，本文件为独立重写。
> **当前阶段边界**：P0 文档轮已完成；P1 仅完成受控 ABI 离线实现与离线门禁（未真机加载/写入/部署）；**P2 已完成用户态策略层离线实现/测试/离线门禁与 P2 独立 verifier FAIL 修复轮 8 项（PI 风扇、skin-trust、vendor/staging、PL 双值/duty 稳定门控、EPP/no_turbo、重断言/60 s 退避、配置定时接入、外部 vendor on + manual marker、生产 5 s tick、reload 重开 skin settle、意图错误 `policy_errors`、mode 覆盖 handback/中性 EPP、意图/配置迁移纯逻辑；mock/临时目录/注入时钟，未真机加载/写入/验证/部署，未运行真实 daemon 写路径，未改系统/旧栈/旧证据/旧仓库；未验证=真机/部署/独立 verifier 复核）**；**P3 已完成完整用户可见命令面/交互菜单 `menu`/`overview --follow`/doctor 18 项/意图控制与 `config migrate` CLI 的纯离线实现、测试（179 tests）与离线门禁，并已获独立 verifier PASS（`f1cb3f0e510b83b23159a737ca255b439b621052`，179 tests；保留未真机/未部署/未运行真实 daemon 写路径的历史边界）**；**P4 已完成 systemd/udev/sysusers/tmpfiles、DKMS `panasonic-ec/0.2.0`/`sv 0.2.0-1` Deb 离线构建（13 payload，RPM/Arch 仅静态）、配置迁移 postinst、prerm/postrm remove-vs-purge、P3 观察项小修（FsBackend 意图/marker 原子写、doctor pl/vendor_perf 读错误区分、命令级 flag 严格校验）与 P4 修复轮（Debian `preinst` 在 dpkg 删旧源前清理旧 `panasonic-ec/0.1.0`（正常/broken/fail 策略、postinst 仅防呆断言）、RPM `%pre`/Arch `pre_install`/`pre_upgrade` 同语义、tmpfiles 仅目录不预创建 manual-fan、`FsBackend::write_atomic` O_EXCL+唯一后缀+重试、离线升级顺序/脚本模拟）的纯离线实现/构建/门禁（**183 tests**：P3 179 + 4 P4 tests；P4 纯离线、未真机安装/升级/回退/部署；P4 修复轮已获独立 verifier PASS `8fd345c76dfe5b5288f4249ba193364100ea9225`）**；**P5-0/P5-1 已完成离线终检与真机升级/切换与只读验证（P5-1 已获独立 L2 verifier PASS `29df6b05ee9f6aa85313955f0368c62422ea948f`，父 `8fd345c76dfe5b5288f4249ba193364100ea9225`，无阻塞；P5-1 时点 MainPID 196762）**；**P5-2 受控写 EC 专项完成并获快速独立 verifier PASS（最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`，父 `a74b4d7...`；初始 FAIL 仅文档/证据事实准确性 → VFIX → PASS 历史保留；P5-2-A 授权/预检/回退计划；P5-2-B step 0–4 + 一次非计划 watchdog 停止线事件如实记录；P5-2-B2 单脚本补齐 steps 5–7 + 计划 step 8；恢复时点 MainPID 212268；config 默认未变；回退未触发）；P5-3A 总体 PARTIAL**：A-0 授权/预检/回退计划；A-1 s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过，**RTC 自唤醒未确认/失败**（IRQ1 i8042/serio0 键盘源提前唤醒、未二次 suspend；停止线安全恢复 PID 236232）；A-2 MANAGED `rmmod` 交还 PASS（201 ms <15 s、无残留/dmesg clean、不伪称读回 handback）；P5-3A-2 时点 live MainPID 239680 `sv:sv` 无 CAP、managed/balanced/17/17/quiet/vendor off/no_turbo=0/errors clean、doctor 18/18、config 默认 sha `c2b9c0b1...` 未变、无 `acpi_call`、旧资产未变（P5-4A-IR-2/P5-4B 时点 live 为 MainPID 284949（P5-4A-1 时点 261676；P5-3B-2 后当前 live boot 702e5fdc/PID 875）；P5-4A 独立 L2 verifier 结论 FAIL 仅 C 当时活机（P5-4A 时点），IR-2 恢复后后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））；回退未触发（无 `p5-3-rollback.txt`）；**P5-3A 执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL）**；**P5-4A 真机正常回滚 `0.2.0-1`→`0.1.0-2`→重装 `0.2.0-1` 与已安装 CLI 临时文件迁移完成（旧栈 PID 259140、P5-4A-1 时点 MainPID 261676；P5-4A-IR-2/P5-4B 时点 live MainPID 284949（P5-3B-2 后当前 live boot 702e5fdc/PID 875）、doctor 18/18；`/etc/sv.conf` 不存在故真实迁移仍未验证；无停止线/无失败恢复触发；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 热负载致 thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束、IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））**；P5-3B 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）），P5-4 其余（soak/负载等）按后续契约/授权推进；**不宣称 P5-4A 全量/P5-3/P5 全量通过、不宣称其他未记录 verifier 通过、不关闭旧 waivers**。

> **P5-5 当前状态（2026-12-24，P5-5 版本一致性离线收尾；L1 离线源码/打包/文档/证据；零系统写入/不部署/不重启）**：源码/构建版本对齐 `sv 0.2.0`（`userspace/Cargo.toml`/`Cargo.lock` `version=0.2.0`、`userspace/src/cli.rs` `VERSION_LINE = "sv 0.2.0"`、`userspace/tests/p3_cli_read.rs` 断言同步；构建 release 二进制与解包新包 `usr/bin/sv --version` 均精确 `sv 0.2.0`）；Debian revision `0.2.0-2`（`packaging/deb/control.in`、`packaging/deb/build-deb.sh` `REVISION=2` 并默认输出 `ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb`），RPM `Version: 0.2.0`/`Release: 2%{?dist}`、Arch `pkgver=0.2.0`/`pkgrel=2` 同步（`rpmbuild`/`makepkg` 缺失，仅只读工具检查/静态校验，未实际构建）；DKMS `panasonic-ec/0.2.0` 源、历史旧 `0.1.0` DKMS 清理逻辑与 P4 `0.2.0-1` 记录保留。离线门禁全部 exit0：`cargo fmt --check`、`cargo test --offline --locked`（**183 tests passed**）、`cargo clippy --offline --locked --all-targets -- -D warnings`、`cargo build --offline --locked --release`、`bash scripts/m3-offline-check.sh`（末行 `M3 OFFLINE CHECK: OK`）、`bash scripts/m4-offline-check.sh`（末行 `M4 OFFLINE CHECK: OK`；临时 deb Version `0.2.0-2`/Depends `systemd, dkms`/13 payload/无静态 `.ko`）；为修复既有 P1 静态检查，`docs/abi.md` 当前状态含 `当前活机仍运行` 措辞（历史 P1 原文保留）。新离线 deb `ec/evidence/p5/p5-5-sv_0.2.0-2_amd64.deb`（437316 B，sha256 `064f1d4625bc248ce7a17078f2ea44dfca0843c97936c0778e612001b3e5b664`；`dpkg-deb -f`=`sv 0.2.0-2 systemd, dkms amd64`；13 payload、无静态模块、无 0.1.0 源、脚本 0755、default config 与 `systemd/config.toml` 一致；解包 `--version`=`sv 0.2.0`）。**未部署/未安装/未 `dpkg -i`/未替换在线 binary**：当前活机仍运行 `sv 0.2.0-1`，boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/PID 875/在线 `/usr/bin/sv --version` 仍 `sv 0.1.0`（已知常量）/DKMS 仅 `panasonic-ec/0.2.0` 56/模块 zst `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9BE1E882C9734FB3`/config sha `c2b9c0b1...`/doctor 18/18/AC=1/无 EBUSY；旧证据/旧仓库/旧 deb/旧 sha verify 未变。证据 `ec/evidence/p5/p5-5-{precheck,build,final-state,git-check,sha256sum}.txt` + 新 deb。**用户 2026-12-24 补充决定摘要**：RTC 自唤醒/suspend/resume/电池档冷启动/AC↔电池边沿暂缓（仅只读分析/测试方案，不 suspend/RTC 实验，电池测试标记未验证）；30–60 min 8 核满载 soak 不无人值守硬跑、保留 M6-3 waiver，短时受控检查本阶段不做/另定；正常回滚/重装不重复；不做故意 thermal trip/真实超温/ACPI 失败注入/真机 PL `0`/`0xFF`/`255`；真实 `/etc/sv.conf` 迁移留待归档 fixture 临时目标验证，不改在线 `/etc/sv.conf` 或 `/etc/sv/config.toml`；RPM/Arch 实际构建留待下轮；live A/B、恢复旧栈、重装 acpi-call-dkms、额外内核、MOK 不做；`cli.rs`/`daemon.rs` 拆分暂缓；全部历史/waivers/未验证项保留，不宣称 P5 全量通过/旧 waivers 关闭/P5-5 verifier 结果。

> **P5-6 当前状态（2026-12-24，AC-only 收尾完成：只读 RTC 分析/方案 + 归档旧配置 fixture /tmp 迁移验证 + RPM/Arch 工具只读检查 + 文档/证据/提交；L1 零系统写入/不部署/不重启/不 suspend/不 RTC/不写 wakealarm/不改唤醒源/不负载/不联网）**：**P5-6 + P5-6-DOCFIX 独立 L2 verifier PASS**（HEAD `08c0f9df20b7dfa7fcef63d8191842230055b86f`，父 `620e11a3b4cc2ef0fccd7ff92d2ed4beefd29309`，祖父 `60d819f52b68700871798dc261c28a3464228c14`；A 提交/范围/链、B RTC/fixture/RPM 原始证据、C 在线只读活机/旧资产、D 文档/授权均 PASS；无阻塞、无系统异常；低严重度文本观察不影响验收；P5-6-P 记录提交本身待后续按历史处理；不宣称 P5 全量/M0–M6 全部完整通过/旧 waivers 关闭）。**P5-5 + DOCFIX 独立 L2 verifier PASS**（HEAD `60d819f...`，父 `bf39c4b...`；A/B/C/D PASS；无阻塞；低严重度观察不影响验收；源码/新包 `0.2.0`/`0.2.0-2` 仅离线，**在线仍 `sv 0.2.0-1`/`/usr/bin/sv --version` 仍 `sv 0.1.0`/未部署 P5-5 新包**）。**提交/证据状态（已完成）**：P5-6 主提交 `620e11a...`（父 `60d819f...`）+ P5-6-DOCFIX `08c0f9d...`（父 `620e11a...`）均已独立 commit（不 amend）+ 非 force push；post `p5-6-git-check.txt`/`p5-6-final-state.txt` 与 `p5-6-sha256sum.txt` 已完成；九组 sha verify（p5-6 + 旧八组 p5/p5-2/p5-3/p5-4/p5-4b/p5-3b/p5-final/p5-5）exit0；证据 `ec/evidence/p5/p5-6-{rtc-analysis,mig-fixture,rpm-arch,final-state,git-check,sha256sum,verifier-pass}.txt`（P5-6-P 刷新后最终值见证据）。**RTC 只读分析（未执行 suspend/RTC/wakealarm 写/唤醒源写；仍暂缓/未验证）**：复核 P5-3A 原始证据（+60 s alarm target 1798030432、实际唤醒 1798030428.9/56 s、wakealarm 未消耗仍在、`/proc/driver/rtc` alarm_IRQ=yes/alrm_pending=no、RTC wake 计数全 0、IRQ8 rtc0 count=0、PNP0B00:00/alarmtimer event_count=0、`pm_wakeup_irq=1` i8042、IRQ1 i8042 count=551、serio0 event_count=535、20:53:51 cinnamon/keyring 活动）→ 结论 **RTC 自唤醒未确认/失败，证据指向 IRQ1 i8042/输入事件提前唤醒**（不脑补具体按键/不证明排除输入后 RTC 必可唤醒）；**M6-4 RTC waiver 仍未关闭**；当前只读枚举 wakeup 源/权限（`/proc/acpi/wakeup` enabled PEG0/RP08/GLAN/XHCI/TXHC/TDM0/TRP0/LID0；`/sys/class/wakeup/*` 66 项全 wakeup_count=0；serio0 与 rtc0 `power/wakeup=enabled` 0644 root:root；USB 3-3 enabled、3-10/usb1..4 disabled；wakealarm 空；`mem_sleep=[s2idle]`；`rtcwake` 存在；均未改）与未来可逆测试方案（用户在场且另授权：临时禁输入唤醒、+90 s alarm 读回、suspend 前不清、单次 `systemctl suspend`、以 PM entry/exit 时长 + wakealarm 消耗 + IRQ8/rtc0 wakeup_count + `pm_wakeup_irq` 证明 RTC 唤醒、FIRMWARE hold、显式 SIGHUP 恢复、显式恢复 wake 源、停止线/人工电源键回退；本轮未执行；RTC 自唤醒/电池/边沿仍未验证）。**归档旧配置 fixture 临时迁移（不动 `/etc`；仅 fixture 临时目标）**：来源只读 `/root/sv1/sv/systemd/sv.conf.example` sha256 `6d043dfe...` 12499 B；用已安装 `/usr/bin/sv config migrate` 在 `/tmp/p5-6-mig-*`：dry-run rc0 零文件创建/不覆盖/errors=[]（warnings：`dry_run`/`interval`/`socket` no equivalent），actual rc0 生成 target.toml 131 B sha256 `1b8e42c3...`、`old.conf` 保留、`old.conf.bak` 字节一致、target == dry-run `toml`、`tomllib` 解析通过（`fan.mode=pi` 等；默认值省略属正常映射）；`/etc/sv/config.toml` 前后 sha 均 `c2b9c0b1...`、`/etc/sv.conf` 前后均不存在、`/etc/sv` 仅 config.toml、`/tmp/p5-6-*` 已清理；**真实 `/etc/sv.conf` 迁移仍未验证**（仅 fixture 临时目标验证）。**RPM/Arch 工具只读检查**：`rpmbuild`/`rpm`/`rpm2cpio`/`makepkg`/`bsdtar` 均缺失（与 P5-5 一致）；未构建、未联网/装包/改系统；仅静态 `bash -n` PKGBUILD/sv.install rc0 与版本字段 0.2.0/2；**RPM/Arch 实际构建仍未验证**。**用户 2026-12-24 补充决定（暂缓/不做/弱基线限制保留，不得当已验证）**：RTC 自唤醒/suspend/resume/电池档冷启动/AC↔电池边沿暂缓（仅只读分析与测试方案，电池标记未验证）；不无人值守长时 soak、保留 M6-3 与 M6-4 waivers；不故意 trip/真实超温/ACPI 注入/真机 PL `0`/`0xFF`/`255`；正常回滚/重装不重复；真实 `/etc` 迁移仅 fixture 临时目标；live A/B、恢复旧栈、acpi-call、额外内核、MOK 不做并接受弱基线限制；`cli.rs`/`daemon.rs` 拆分暂缓。**在线 live 保持 boot `702e5fdc...`/PID 875/`sv 0.2.0-1`/`/usr/bin/sv --version`=`sv 0.1.0`/DKMS `panasonic-ec/0.2.0` 56/模块 zst `a738f1a0...`/config `c2b9c0b1...`/AC=1/managed balanced 17/17/no_turbo=0/errors clean/doctor 18/18 未变；全部历史/waivers/未验证项保留；不宣称 P5 全量/M0–M6 全部完整通过/旧 waivers 关闭/P5-6-P 提交已复核**。

> **P5-7 当前状态（2026-12-24，默认行为对齐旧机器 + thermal 事件只读留证/条件恢复（初始阻塞后用户确认负载结束并恢复成功）+ 离线源码/打包/文档/证据；L1 离线，零部署/零安装/零 kill/不部署新包；在线已恢复旧默认健康态；尚无独立 L2 verifier，待复核）**：**默认对齐旧机器**：`Config::default()` 现为 `fan=Pi`、`pl=Auto`、`vendor_perf=true`、`skin_trust=true`、`vendor_min_busy_pct=50`、`vendor_vr_fallback_c=55`、`tier/pl/turbo=auto`；`systemd/config.toml` 与 `Config::default().to_toml()` 逐字一致（`[fan] mode="pi"`、`[pl] mode="auto"` + `vendor_perf = true`）；`to_toml` 在 `[pl]` 始终显式输出 `vendor_perf = true|false`，其余省略规则保持；`wants_vendor_perf` 语义不变（仅 AC + performance/staging；battery/balanced/unknown 不触发；安全 gate/turbo guard 保留；`turbo=auto` 在 AC balanced/performance 保持 `no_turbo=0`，guard 拒绝时 1）；manual PL 未显式 `vendor_perf=true` 时有效为 false，显式 true+manual 仍 fail-closed。**默认来源/迁移**：旧机器备份 `ec/evidence/m2/old-sv-backup/root/etc/sv.conf`（sha `cffe2437...`/12494 B，`pl_per_tier=true`/`fan_continuous=true`/`vendor_perf=true`/`vendor_vr_fallback_c=55`、缺 `skin_trust`→默认 true）与旧仓库示例 `/root/sv1/sv/systemd/sv.conf.example`（sha `6d043dfe...`/12499 B，第 171 行注释 `# vendor_perf = false` 为 sv-sim characterization 基线）差异以旧机器备份/用户决定为准，详见 `docs/decisions/2026-12-24-sv-next-defaults-alignment.md`。只读 fixture `userspace/tests/fixtures/old-machine-sv.conf` 与旧机器备份字节一致（sha `cffe2437...`/12494 B）；迁移测试映射等于新默认、显式 `vendor_perf=false` 保留、缺省 `vendor_perf`→true、manual `pl_watts` 未显式 true→false 且有效、显式 true+manual fail-closed；`cargo test --offline --locked` **186 tests passed**；fmt/clippy/build exit0；`m3-offline-check.sh` 末行 `M3 OFFLINE CHECK: OK`（kernel C/header hash 不变）；`m4-offline-check.sh` 末行 `M4 OFFLINE CHECK: OK`（临时 deb Version `0.2.0-3`）。**版本/打包（离线未部署）**：Debian `0.2.0-3`（`control.in`、`build-deb.sh` `REVISION=3` 默认输出 `ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`）、RPM Release 3、Arch pkgrel 3；Cargo/`VERSION_LINE` 保持 `sv 0.2.0`；新 deb（438088 B，sha256 `47fa7174a0106509c441afa960e32dcad0733ed65e4c52642f448d595d30a320`，Version `0.2.0-3`/Depends `systemd, dkms`/13 payload/无静态 ko/0.1.0，解包 `usr/bin/sv --version`=`sv 0.2.0`，DKMS 0.2.0 源/`dkms.conf`/默认 config 与仓库一致）；P5-5 `0.2.0-2` deb sha `064f1d46...` 与证据未改；RPM/Arch 未实际构建。**thermal 事件与恢复结果（初始 gate 阻塞后按授权恢复成功）**：`ec/evidence/p5/p5-7-live-incident.txt` 记录事件时点 boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/PID 875、`phase=firmware`/`ownership=firmware`/`heartbeat_ok=false`/`no_turbo=1`/`pl_w=19`/`curve=cool`/`errors.thermal_trips=1`/`last_reason=thermal`/`last_error=safety hold`、doctor `ok=true healthy=false`（thermal_trips/last_reason false）、VR incident 51.75 °C；初始短窗口 gate 见 `ec/evidence/p5/p5-7-live-recovery.txt`（原 BLOCKED 段保留）：外部 `llama-minicpm5.service`/`llama-server` PID 47764（后见 66882，~550% CPU，模型 `MiniCPM5-2B-heretic-abliterated-Q4_K_M.gguf`）等外部负载仍活动，按契约判定 **BLOCKED，保持 FIRMWARE，不恢复、不 kill、未执行 reload/stop/rmmod/modprobe/start**。随后用户确认 llama.cpp 已关闭；只读复核确认 `llama-minicpm5.service inactive/MainPID=0`、无 llama-server/llama-bench/llama-cli/strings/root/models/opencode 模型进程、无 8080/18080 listener、loadavg 0.59、温度安全（VR 25.75 °C/skin1 22.15/skin2 21.65 °C/die 22.65 °C）、AC=1；按授权 gate 执行：`systemctl reload sv` rc0（进入 managed 但历史 `thermal_trips=1/last_reason=thermal` 仍在、doctor unhealthy）→ `systemctl stop sv` rc0（inactive/dead/MainPID=0/无 daemon、hwmon firmware）→ `rmmod panasonic_ec` rc0（无 sysfs/hwmon/proc 残留）→ `modprobe panasonic_ec` rc0（默认 firmware/errors clean）→ `systemctl start sv` rc0；**恢复成功**：新 MainPID `68981`（`sv:sv` UID/GID 974、无 CAP/NoNewPrivs=1、active+enabled/NRestarts=0）、state `phase=managed`/`ownership=managed`/`tier=auto`/`effective_tier=balanced`/`pl_w=17`/`pl1_w=17`/`pl2_w=17`/`fan=auto:quiet`/`curve=quiet`/`no_turbo=0`/errors 全 0/`thermal_trips=0`/`last_reason=none`/`heartbeat_ok=true`；hwmon managed/hb1/mode2/quiet/pl1=pl2=17/cap17000000/vendor off/errors clean；`sv doctor --json` 18/18 healthy；config sha `c2b9c0b1...` 未变、`/etc/sv.conf` 不存在、无 acpi_call/EBUSY；15 s 6 样本（12:08:11–12:08:27）稳定无 errors/跳变；证据 `p5-7-live-recovery.txt`（追加 RECOVERY 段）。**在线恢复后状态/未部署（只读）**：在线仍 boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/MainPID `68981`（恢复后；事件时点 PID 875）/`sv 0.2.0-1`/在线 `/usr/bin/sv --version`=`sv 0.1.0`/DKMS `panasonic-ec/0.2.0` 56/模块 zst `a738f1a0...`/config sha `c2b9c0b1...`（旧 config：fan auto/vendor false）保持未变，`/etc/sv.conf` 不存在；在线已恢复旧默认健康态（managed/balanced/17/17/quiet/vendor off/no_turbo=0/errors clean/thermal_trips=0/last_reason=none/doctor 18/18 healthy）；新默认 `fan=pi`/`vendor_perf=true` 与 `0.2.0-3` 新包仅在离线源码/新包、不部署不安装；旧仓库 clean `4b517f6f...`、旧证据/旧 sha/旧 deb 未改。**P5-7 尚无独立 L2 verifier（待复核）；P5-7-P 记录提交待后续按历史处理；不宣称 P5-7 verifier PASS、P5 全量/M0–M6 全部完整通过或旧 waivers 关闭；保留全部历史/waivers/未验证项（RTC/suspend/电池/边沿、M6-3/M6-4、无长时 soak、真实 `/etc/sv.conf` 迁移仅 fixture、RPM/Arch 未构建、失败/回退演练、真机交互/加热/ACPI 注入/真机 PL 边界、live A/B/旧栈/acpi-call/额外内核/MOK/cli-daemon 拆分、P5-7 部署+短时验证留待 verifier PASS 后独立契约等）**。


---

## 0. 结论摘要

在 `/root/sv-next` 已验安全底盘（内核模块 `panasonic-ec` 唯一 EC 写者 + 非特权单 crate daemon/CLI + systemd/udev + DKMS-only 打包）之上，**保留并补齐除 `sv-tray` 外的全部旧 `sv` 功能**：

1. **P0**：冻结方案/决策/ABI 规格/功能矩阵/弱基线与测试分拣方法（本轮完成文档；实现须另行授权）。
2. **P1**：在现有模块上受控扩展 planned ABI：PL1/PL2 双值（保留 `power1_cap` 兼容）与受控 vendor 0xFF（`panasonic_vendor_perf`）；先做 host/静态/离线测试，不真机。
3. **P2**：用户态策略补齐：连续 PI 风扇、skin-trust、vendor/staging、双值 PL 输出、EPP/`no_turbo`、启动/恢复重断言、`/var/lib/sv` 意图文件与配置迁移；纯逻辑 + mock 测试。
4. **P3（离线实现完成 + 独立 verifier PASS `f1cb3f0`；未真机/未部署，P4/P5 真机/部署另授权）**：完整 CLI/菜单/`overview --follow`/doctor 18 项/`preset`/`completions`/`probe`/`off`/`on`/`autostart`/`restore`/`config` 等用户可见命令面（不做托盘）。
5. **P4（离线实现/构建/校验完成 + P4 修复轮完成并获独立 verifier PASS `8fd345c`，183 tests；P4 未真机安装/升级/回退，真机升级/切换已由 P5-1 执行）**：systemd/udev（EPP 仅权限规则、`sv-ctl` 组、`/var/lib/sv`、配置迁移）、打包 `sv 0.2.0-1`/DKMS `panasonic-ec/0.2.0`、Debian `preinst`/RPM `%pre`/Arch pre 阶段旧 0.1.0 DKMS 清理、tmpfiles 仅目录（marker 按需创建）、`write_atomic` O_EXCL、`sv 0.1.0-2 → 0.2.0-1` 升级/回退步骤（P5-1 已真机执行升级/切换，回退步骤未演练）与旧包过渡回退。
6. **P5（P5-0 离线终检 + P5-1 真机升级/只读验证完成且 P5-1 已获独立 L2 verifier PASS `29df6b05...`；P5-2 受控写 EC 专项完成并获快速独立 verifier PASS `f488fb1...`（初始 FAIL/VFIX/PASS 历史保留）；P5-3A suspend/resume 与 MANAGED rmmod 交还完成，总体 PARTIAL（s2idle/FIRMWARE hold/SIGHUP 恢复通过、MANAGED rmmod 交还 PASS、RTC 自唤醒未确认/失败、P5-3A-2 时点 PID 239680（P5-4A-IR-2/P5-4B 时点 live 284949；P5-4A-IR-2 恢复后；P5-3B-2 后当前 live boot 702e5fdc/PID 875）、执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL））；P5-3B 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）），P5-4 其余（故障/reboot/cold boot/soak/负载/真机交互/失败恢复与回退演练）未做；**P5-4B 已尝试受控 CPU 负载 soak（P5-4B-1）；停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）（11 样本；max skin 27250/VR 34450/die 49000 m°C；errors 全 0；无 trip/无需恢复；自负载清理无残留；live 同 PID 284949 健康）；未达 1800 s，不得宣称 soak 达标/P5-4B PASS/M6-3 waiver 关闭；M6-3 30–60 min 长时 soak waiver 保留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）；未重跑第二轮**；P5-4A 已执行正常回滚/重装/CLI 临时迁移，P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），post-commit 外部热负载 thermal trip/safety-hold），IR-1/IR-2 已恢复健康 MainPID 284949，后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围）；不宣称 P5 全量/旧 waivers 关闭）**：离线门禁、授权真机分阶段验证（已执行升级/切换、只读验证、P5-2 受控写、P5-3A suspend/resume+rmmod 交还与 P5-4A 回滚/重装/CLI 临时迁移；P5-3B reboot/cold boot 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）；见 P5-3B/P5-3B-2 记录）、P5-4 其余（soak/负载等）与失败恢复/回退演练留后续契约/授权）及文档收口；live A/B、内核升级/额外内核、恢复旧栈均需单独授权。

**安全/行为硬事实不变**：单一 EC 写者、先读后写、fail-safe 方向（失败交还固件/更凉）；DMI `CFSV1*` fail-closed；内核临界保护 skin ≥43 °C / VR ≥52 °C / die ≥90 °C 连续 3 次（1 s 采样）不放宽；PL 整数 3..20 W、EPLT=`0x0A`、永久拒绝 `0x00`/`0xFF`；曲线仅 cool/quiet；`_FSL` 仅 0 或 1..100；新模块 ABI 在真机验证前标 **P1 离线实现/未真机验证**（P0 冻结时 planned；不写入 `docs/abi.md` 已验证事实、不写成已真机验证）。行数上限仅为计划目标/监控指标，不作安全/验收硬门禁，不得为压行数删功能或降低安全阈值/保护。

---

## 1. 目标、非目标与边界

### 1.1 目标

1. **在 sv-next 已验安全底盘上补齐旧功能**：保留除 `sv-tray` 外全部旧用户可见能力与自动调度；不重新引入被替换的旧架构内部件。
2. **安全边界不回退**：模块继续是唯一 EC 写者；白名单 AML/寄存器、单一 mutex、归属状态机、心跳看门狗、临界保护、PM/reboot/rmmod fail-safe、默认 FIRMWARE 零普通写全部保留；新增 ABI 仅受控值域与受控序列。
3. **行为可回归**：旧控制律标定值、阈值、序列、状态机经新栈单测/契约测试/host 自检/仿真/授权真机证据逐项验收；旧 trace/corpus 仅作参考，不直接当新 ABI 验收。
4. **完整用户面**：CLI/菜单/`overview --follow`/doctor ~17 项/EPP+`no_turbo`/意图文件/配置迁移/Deb-RPM-Arch 打包/升级回退。
5. **可审计、可回退**：阶段化交付；保留 `sv 0.1.0-2` + `panasonic-ec/0.1.0` + `ec/evidence/m6` 作过渡回退；每阶段不跳过安全/fail-safe/独立 verifier/证据纪律。

### 1.2 非目标

- 不做多机型/配置式新增机型；不写 `platform_profile`、不替代 PPD、不竞争 PPD 所有权（PPD/`platform_profile` 只读）；不伪造 RPM；不实现 S4/hibernate。
- 不重新引入 `acpi_call`/`/proc/acpi/call`、root `sv-hw` 执行器、自定义 socket/JSON IPC、root shell 哨兵、运行时 Python/Bash、旧 `--python` 回滚分支、旧多文件内部状态协议。
- 不恢复旧栈（`/root/sv1/sv` 只读）；不重装 `acpi-call-dkms`；不卸载当前实测栈；不额外安装内核/包（这些均需单独授权）。
- 不做 live A/B（弱基线 + 明确限制；后续单独授权）。
- 不把 planned ABI 写成已实现；不修改 `docs/abi.md` 已验证事实。

### 1.3 边界与红线

- 单一 EC 写者：`panasonic_ec` 模块 + 非特权 `sv` daemon；任何阶段不得出现第二 EC 写者；写入前先读后写；失败/退出/心跳超时/临界/suspend/reboot/rmmod 均交还固件（fail-safe）。
- 所有真机操作、模块加载/写 EC、部署/回滚须另行契约写明授权来源、旧栈/当前栈停用与回滚步骤、逐项测试与证据；保留 L2 独立 verifier 与证据纪律。
- 本计划不授权任何实现或系统操作；本轮仅文档。

---

## 2. 复用资产（当前 sv-next 安全底盘）与新增工作

### 2.1 复用资产（已验证/已有，不重做安全底盘）

| 资产 | 现状 | 复用方式 |
|---|---|---|
| 内核模块 `kernel/panasonic-ec/` | 白名单 AML（`EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`/`SEFM`/`SEPL`/`EC88` 命令 `0xB5` 寄存器 `0x79`/`0xCA`/`0xCB`/`TFN1._FSL`）、单一 mutex、归属 FIRMWARE/MANAGED、唯一参数 `heartbeat_timeout` 5–30、默认 15、心跳看门狗、临界保护 skin≥43/VR≥52/die≥90×3、PM/reboot/rmmod 交还、DMI `CFSV1*` fail-closed、错误计数/原因 | 保留全部既有 ABI/安全语义；在其上做受控扩展（P1） |
| 模块测试与静态检查 | `tests/m1`/`m2`/`m3` host 自检与静态检查、`scripts/m{1,2,3}-offline-check.sh`、`tests/m3/check_static.py`（已知弱检查保留待补强） | 扩展 host/static 覆盖新 ABI；不删既有断言 |
| 用户态 `userspace/` | 单 crate std-only；daemon/CLI/config/state/policy；已有自动档 10/60/5/60、电池强制省电+10 W、单值 PL 包络/皮肤背板/地板 3 W、cool/quiet 曲线、auto/quiet/cool/percent 风扇、turbo guard、`no_turbo` 写、启动/漂移安全 gate、`/run/sv/state.json` | 保留结构；补齐 PI/skin-trust/vendor/双值 PL/EPP/重断言/意图文件/完整命令面（P2–P3） |
| 系统集成 `systemd/`、`packaging/` | 非特权 `sv.service`（无 CAP、`RestartPreventExitStatus=2`、安全加固）、`sv` 用户/组、hwmon `chgrp sv`、`no_turbo` 仅权限规则、DKMS-only `sv 0.1.0-2`（`Depends: systemd, dkms`）、Deb 实测；RPM/Arch 仅静态骨架 | 增 `sv-ctl`/`/var/lib/sv`/EPP 仅权限规则/配置迁移；补 RPM/Arch 实际构建安装（P4） |
| 测试与语料 | `tests/behavior/` M0 语料/决策；`userspace/tests/` 31 个测试；离线脚本 `scripts/m4-offline-check.sh` | 扩展行为契约测试；旧 trace/场景作参考，新建/重定基线（P2/P5） |
| 证据与文档 | M0–M6 证据（`ec/evidence/m0..m6`；`m6` 49 文件）与 `docs/{abi,contract,daemon,cli,gates,test-report,upstream}.md` | 保留历史证据不改写；新阶段证据另建 `ec/evidence/p*`（仅实现阶段经授权） |

### 2.2 新增/补齐工作

1. **内核模块**：新增 planned `panasonic_pl1_w`/`panasonic_pl2_w` 与 `panasonic_vendor_perf` 属性及受控序列/失败 fail-safe（P1）。
2. **用户态策略**：连续 PI 风扇、skin-trust 投票、vendor/staging、双值 PL、EPP、启动/恢复/漂移重断言、`/var/lib/sv/{tier,mode,turbo}` 意图合并、旧 `/etc/sv.conf` → `/etc/sv/config.toml` 迁移（P2）。
3. **用户界面/运维**：完整 CLI 命令面、交互菜单、`overview --follow`、doctor ~17 项、`preset`/`completions`/`probe`/`off`/`on`/`autostart`/`restore`/`config`（P3）。
4. **部署/打包/升级**：systemd/udev/sysusers/tmpfiles 补齐、Deb/RPM/Arch 实际构建安装、`0.1.0-2 → 0.2.0-1` 升级/回退、旧包保留（P4）。
5. **验证/门禁**：新 ABI host/static 测试、行为契约测试、仿真/场景、授权真机分阶段验证、独立 verifier、文档收口（P5）。

---

## 3. 冻结的新模块 ABI（P0 冻结；P1 离线实现、未真机验证）

> 以下为**计划新增**，与本轮契约 `tasks/TASKS.md` P0 契约 §3 完全对齐。**P1 已按 P1 契约完成离线实现/离线门禁（未真机加载/验证）；在真机验证通过并经独立 verifier 前不得写成已真机验证/已完成验证，不得改写 `docs/abi.md` 已验证事实**；`docs/abi.md` 追加 P1 离线状态/语义（明确未真机验证）。任何实现/文档改写须另行契约/授权。

### 3.1 现有已验证 ABI 全部不变

- sysfs 位置：`/sys/devices/panasonic_ec/hwmon/hwmonN/`（同现有 vendor/hwmon 属性组）。
- 温度 `temp1..5_input`/`label`（0444）；`pwm1`/`pwm1_enable`（0664）；`power1_cap`（0664，µW 整数，3..20 W = 3,000,000..20,000,000）、`power1_cap_min/max`（0444 = 3000000/20000000）。
- vendor 属性 `panasonic_ownership`、`panasonic_curve`、`panasonic_heartbeat`（0664）与 `panasonic_cefm`/`panasonic_eple`/`panasonic_pen1`/`panasonic_pen2`/`panasonic_errors`（0444）。
- 唯一模块参数 `heartbeat_timeout`（5–30，默认 15）；DMI `CFSV1*` fail-closed；归属状态机 FIRMWARE/MANAGED、心跳看门狗、临界保护、suspend/resume/reboot/rmmod 交还与 `panasonic_errors` 六字段格式全部不变。

### 3.2 PL1/PL2 双值（P1 离线实现、未真机验证）

- **新属性名**：`panasonic_pl1_w`、`panasonic_pl2_w`（0664，与现有属性同 hwmon 组）。
- **读**：十进制整数瓦 + `\n`；从未写入 PL 时为 `0`；否则为最后声明的 3..20 整数值。
- **写**：仅 `MANAGED` 允许（否则 `-EPERM`、零 EC 写）；仅接受十进制整数 `[3,20]`（可带单个尾随换行）；`0`、`0xFF`/`255`、非整数、越界、多余字节均 `-EINVAL`，零 EC 写、状态不变。
- **原子提交对 `(pl1_w, pl2_w)`**：写其中一个时，若另一个从未设置（0）则同步设为本次值（避免向 EC 写 0）；否则保留另一个最后声明值；每次有效写执行完整序列（整段持锁）：
  `SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,current_curve,0) → EC88(B5,0xCA,pl1_w,0x0A) → EC88(B5,0xCB,pl2_w,0x00)`；
  **不调用 `Fsl(0)`**（保留手动 `_FSL` 覆盖）；绝不写 PL `0` 或 `0xFF`；成功后 `pl_active=1`。若 `panasonic_vendor_perf=on`，该写自动执行离开 0xFF 序列（见 3.3）并将 `vendor_perf=off`。
- **兼容旧 `power1_cap`**：接口/权限/µW 语义不变；写 `W×1,000,000`（3..20 整数瓦）通过同一序列设置 `(W,W)` 并更新两者；读返回 `pl1_w×1,000,000` µW（0 表示尚未声明）；使当前 `sv 0.1.0-2` 可继续使用（旧行为 PL1=PL2=W）。`power1_cap_min/max` 不变。

### 3.3 受控 vendor 0xFF（P1 离线实现、未真机验证）

- **新属性名**：`panasonic_vendor_perf`（0664，同 hwmon 组）；读 `on\n`/`off\n`（默认 `off`）；写仅接受 `on`/`off`（可带单个尾随换行），其他 `-EINVAL` 零 EC 写；写需 `MANAGED`（否则 `-EPERM` 零 EC 写）；写当前同状态为幂等成功且零 EC 写。**不暴露裸 `0xFF`/`SEPL(0)` 属性或任意值**。
- **`on` 序列**：`Fsl(0) → SEFM(0x00) → SEPL(0x00) → EC88(B5,0x79,current_curve,0)`；成功后 `vendor_perf=on`、`pwm_mode=2(auto)`、`override_pct=0`、`pl_active=0`（保留 `pl1_w/pl2_w` 声明值用于读和 `off` 重发）；期望外部状态 `CEFM=0x0`/`EPLE=0x0` 属真机/受控验证观测项，不得声称寄存器读回。
- **`off` 序列**：`SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,current_curve,0)`；若已声明 PL 对（两者非 0）追加 `EC88(B5,0xCA,pl1_w,0x0A) → EC88(B5,0xCB,pl2_w,0x00)`；**不调用 `Fsl(0)`**（保留手动覆盖）；成功后 `vendor_perf=off`（有 PL 对则 `pl_active=1`，否则 0）。
- **交互**：`vendor_perf=on` 期间有效 PL 写自动先执行 `SEFM(0)→SEPL(1)→curve→PL1→PL2` 并置 `vendor_perf=off`；`pwm1=0`/`pwm1_enable=2`/`panasonic_curve` 写允许且成功 `pwm1` 为 auto/override 0、`vendor_perf` 保持 `on`；`pwm1_enable=1`/`pwm1=1..100` 返回 `-EPERM` 零 EC 写（状态不变、vendor 保持 on）；旧 `LeaveManual` 行为由 P2 daemon 以“先写 `panasonic_vendor_perf=off` 离开 0xFF，再写 `pwm1_enable=1`+`pwm1=N` 重take manual speed”实现，模块 ABI 不提供组合操作；`ownership=firmware`/`pwm1_enable=3`/`ownership=managed` 的 handback/takeover 以及心跳超时、临界触发、suspend/resume、reboot、rmmod、写序列失败均走既有 fail-safe/handback（含 `SEPL(1)`，离开 0xFF）并置 `vendor_perf=off`；任何失败 `acpi_errors++`、`last_reason=acpi_fail`（生命周期事件按既有 reason）、零 EC 写校验拒绝且状态不变、返回 `-EIO`。任何路径都不得让固件停在 0xFF 且归属 FIRMWARE。
- 现有 `panasonic_errors` 六字段格式不变；`panasonic_vendor_perf` 状态只经该属性读写（无需新增 errors 字段）。

### 3.4 EPP / `no_turbo`（不扩模块 ABI；planned 用户态/udev）

- 模块**不新增** EPP/`no_turbo`/`platform_profile` 属性或 AML 路径。
- `no_turbo` 继续由 daemon 经 udev 权限直接写 `/sys/devices/system/cpu/intel_pstate/no_turbo`（现有权限规则）。
- EPP 由 daemon 经 udev **仅权限规则**直接写：udev glob `KERNEL=="cpu[0-9]*"`（匹配 `cpu0…cpuN`，不匹配 `cpufreq`/`cpuidle`）的 `cpufreq/energy_performance_preference` 在 add/change 时 `chgrp sv` + `chmod 0664`，无值写/脚本/服务/root helper；实际规则/目标路径在 P4 契约冻结并 `udevadm verify`（仅权限规则，无值写/脚本/服务）。
- 保留旧 `epp_for`/AC 边沿语义与 `platform_profile`/PPD 只读；**不写 `platform_profile`**、不竞争 PPD 所有权。

### 3.5 后续 host/静态测试要求（P1+ 实现契约必须纳入）

- **模块 host 自检**：新属性解析/权限/未 MANAGED 拒绝/非法值（0、0xFF、2、21、非整数、额外尾随字节）零写；PL 对 unset 镜像、双值独立、旧 `power1_cap` 兼容/读映射、PL 写不调用 `Fsl(0)`、EPLT=0x0A/PL2 hi=0、从不产生 0/0xFF 写；`vendor_perf` on/off 序列精确顺序、幂等、on 期间 PL 自动离开 0xFF、手动写拒绝、curve 交互；每一步 AML/EC88 失败注入→fail-safe 序列（`Fsl(0)→SEFM(0)→SEPL(1)→cool`）、FIRMWARE、vendor off、计数/reason；心跳超时/临界触发/suspend/resume/reboot/exit 在 vendor on 时仍 fail-safe 离开 0xFF；既有 M1/M2/M3 行为回归不退化。
- **静态检查**：仅白名单 AML/命令 0xB5/寄存器 0x79/0xCA/0xCB；无裸端口/任意 AML/`acpi_call`/`/proc/acpi/call`；无新增放宽参数（唯一 `heartbeat_timeout` 5–30）；无 0/0xFF PL 常量写入；新属性名精确冻结、权限 0664；模块不引用 EPP/`platform_profile`；udev 规则仅权限（无 `ATTR{...}=` 值写/脚本/服务）；旧 `docs/abi.md` 事实不改。
- **行数检查**：旧行数硬检查改为计划目标报告（不得因行数拒绝验收/删功能）；安全/静态/行为断言全部保留并扩展。

---

## 4. 阶段计划（P0–P5）

> 每阶段独立可回溯、可回滚；**任何阶段不得跳过安全/fail-safe/独立 verifier/证据纪律**；真机操作/写入需按阶段契约另行授权。实现阶段的提交/证据/验证要求由对应阶段契约细化。

### P0 — 冻结、方案、决策与契约（本轮完成文档部分；实现另行授权）

- **目的**：把 2026-12-23 用户决策固化为计划/决策/最小指注/P0 契约（含冻结 ABI 规格），确保后续实现不偏离“sv-next 主体、保留旧功能、安全不回退”。
- **动作（本轮）**：重写 `docs/refactor-plan.md`；新增 `docs/decisions/2026-12-23-sv-next-refactor.md`；在 `design.md`、`tests/behavior/decisions.md`、`docs/contract.md §9.1` 加最小 superseded 指注；`tasks/TASKS.md` 顶部 P0 契约由 lead 写入并原样纳入提交；`docs/abi.md` 不动。
- **产物**：计划（功能矩阵/阶段/弱基线/869 分拣方法/冻结 ABI/包版本/回退/授权边界/风险）、决策记录、最小指注、P0 契约。
- **出口**：文档一致性经独立 verifier 复核 PASS；无代码/系统/证据改动；`docs/abi.md` 无差异。
- **回滚/授权**：纯文档，可回退提交；实现须另立契约/授权。

### P1 — 内核受控 ABI 扩展（已离线实现/离线门禁；未真机）

- **目的**：在不破坏现有 ABI/安全语义的前提下实现 P0 冻结的 planned 属性与序列。
- **动作**：在 `kernel/panasonic-ec/` 实现 `panasonic_pl1_w`/`panasonic_pl2_w`（含 `power1_cap` 兼容映射）与 `panasonic_vendor_perf`（on/off/交互/fail-safe）；模块 host 自检覆盖 P0 契约 §4 全项；静态检查扩展（白名单/权限/禁止 0/0xFF/无放宽参数/无 EPP 引用/udev 仅权限）；更新离线脚本与文档草案（`docs/abi.md` 不写 planned 为已实现；实现验证后另行追加）；**不加载模块、不写真机**。
- **产物**：模块源码/头文件、host/static 测试、离线构建与检查记录（实现阶段经授权写证据）。
- **出口**：模块离线构建、host 自检、静态检查、既有 M1/M2/M3 回归全绿；独立 verifier PASS；无真机操作。
- **回滚/授权**：代码回退提交；保留当前已验证 `panasonic-ec 0.1.0` 与 `sv 0.1.0-2` 包不动；真机加载/验证须阶段契约授权。

### P2 — 用户态策略补齐（纯逻辑 + mock 测试，不真机）

- **目的**：在保守安全 gate/状态机基础上补齐全部旧控制律与状态语义。
- **动作**：
  - 连续 PI 风扇：移植 `fan_duty` 纯公式（Kp=6/Ki=20/bleed=500/deadband=1/rate=5/die target 88/scale 5）、idle/load gate（7/10 W，30/5 s，kick 30%）、boot grace 60 s、写拒绝 60 s 退避、3 次回退 cool、duty 0 释放；通过 `pwm1_enable=1`+`pwm1`（或 auto 曲线/释放）输出；
  - skin-trust 投票（range/settle/debounce/freeze/latch/VR/die 域投票）纯逻辑移植 + 轻量有效性校验；内核临界保护仍为独立第二层；
  - vendor 0xFF/staging 状态机（busy≥50%×2、duty≥90%×5 且 VR≤48、90 s 超时、300 s 重试块、VR fallback 55）与 `panasonic_vendor_perf`/双值 PL 适配；
  - 旧 vendor 下 `fan-speed` 的 `LeaveManual` 行为保留：P2 daemon 以“先写 `panasonic_vendor_perf=off` 离开 0xFF，再写 `pwm1_enable=1`+`pwm1=N` 重take manual speed”实现（模块 ABI 在 vendor on 时对直接手动写返回 `-EPERM` 零写、不提供组合离开+手动操作，避免误认为 P2 丢失该行为）；
  - 双值 PL 输出：`applied_pl_limits`（10/10、17/17、17/20 与 PL1=min(w,17)、PL2=w）映射新 ABI，保留电池 10 W/地板 3 W/皮肤背板/步进/回差；
  - EPP/`no_turbo`：移植 `epp_for`/AC 边沿语义，daemon 经 udev 权限写 EPP 与 `no_turbo`；`platform_profile`/PPD 只读；
  - 启动/恢复重断言：bootstrap 45/180 s、reassert cool 300 s/quiet 1800 s、gap reset 30 s、BOOTTIME/MONOTONIC 短挂起检测、漂移检测重断言、失败退避 60 s；与模块 ownership/安全 gate 组合；
  - `/var/lib/sv/{tier,mode,turbo}` 意图文件合并与旧 `/etc/sv.conf` → `/etc/sv/config.toml` 迁移逻辑（含 retired key 告警/备份/`--dry-run` 语义）；
  - 纯逻辑/契约测试与 mock sysfs/back-end 测试覆盖上述全部；旧 trace/corpus 作为参考向量重建。
- **产物**：策略模块/测试、mock 测试、行为契约测试草案、配置迁移逻辑。
- **出口**：离线测试/clippy/fmt 全绿；无真机写；独立 verifier PASS（P2 首轮 verifier FAIL 8 项已按 P2 修复轮契约纯离线修复并重跑门禁/证据；后续 P2 修复轮已获 verifier PASS `e25887e`，161 tests）。
- **回滚/授权**：代码回退提交；不触碰现有 `panasonic_ec`/运行服务；真机验证留 P5 并按授权。

### P3 — 完整用户可见命令面与 doctor（不做托盘）【离线实现完成 + 独立 verifier PASS `f1cb3f0`（179 tests）；未真机/未部署】

- **当前状态**：P3 已完成纯离线实现/测试/离线门禁（`userspace/src/{cli,menu,completions,service}.rs` 等；179 tests 全绿；`cargo fmt/clippy/build --release`、`bash scripts/m3-offline-check.sh`→`M3 OFFLINE CHECK: OK`、`bash scripts/m4-offline-check.sh`→`M4 OFFLINE CHECK: OK`；`systemd/config.toml` 与 `Config::default().to_toml()` 逐字一致；证据 `ec/evidence/p3/`），并已获**独立 verifier PASS（`f1cb3f0e510b83b23159a737ca255b439b621052`，179 tests，无阻塞）**；保留未真机部署/未运行真实 daemon 写路径的历史边界；不宣称 P3 真机通过，M0–M6/P2 waivers 保留。
- **目的**：补齐除 `sv-tray` 外全部用户可见 CLI、菜单、overview/follow、doctor ~17 项与意图控制。
- **动作**：
  - 全命令面：`overview`（含 `--follow`）、`status`、`sensors`、`doctor`、`policy`、`pl`、`fan-profile`、`fan-speed`、`restore`、`tier`/`intent`、`firmware`/`mode`、`turbo`、`preset`、`config`、`completions`、`probe`、`off`/`on`/`autostart`、`daemon`、`help`；`--json`/`--kv`/`--dry-run` 语义保留；`off`/`on`/`autostart` 内部改调 `systemctl`；保留旧别名中仍有文档承诺的部分，不引入旧的 `--python` 死分支；
  - 交互菜单保留（接新后端与配置/意图）；
  - doctor ~17 项适用检查语义（executor/ownership/errors/heartbeat/PL 心跳/三温度/曲线/PL/EPP/`no_turbo`/权限/service 用户 CAP/部署哈希或包 manifest/DKMS 状态/config/state/意图/PPD 只读/platform/turbo guard/power 等），删除已无对象的旧 socket/第二执行器/旧 unit 项；
  - 意图文件非特权控制：`/var/lib/sv/{tier,mode,turbo}` 与 `sv-ctl` 组语义保留（普通用户可写意图；root 写配置）；
  - 托盘 `sv-tray` 不实现（旧 3,646 行/47 测试归档为只读历史）。
- **产物**：CLI/菜单/doctor/意图模块与测试、文档更新（`docs/cli.md`/`docs/daemon.md` 等实现阶段修订）。
- **出口**：CLI 契约测试/JSON 形状/退出码/意图文件/menu/doctor 测试全绿；静态无 `acpi_call`/无运行时 Python/Bash/无第二写者；独立 verifier PASS。
- **回滚/授权**：代码回退提交；不真机部署；真机部署归 P4/P5 授权。

### P4 — systemd/udev、打包与 0.1.0-2 → 0.2.0-1 升级/回退【离线实现/构建/校验 + 修复轮完成 2026-12-23；独立 verifier PASS `8fd345c`（183 tests）；P4 未真机安装/升级/回退；真机升级/切换已由 P5-1 执行】

- **当前状态（P4 修复轮后，独立 verifier PASS；保留 P4 纯离线边界）**：P4 修复轮已获独立 verifier **PASS**（最终提交 `8fd345c76dfe5b5288f4249ba193364100ea9225`，父 `2c053ce2f783f0a9b5036c919b25d8bc0bf49932`；P4 离线验证 183 tests；P4 首轮 `p4-diff-stat.txt` pre-commit 旧值残留仅为历史注记、由 post-commit 29 文件/1305+ 覆盖且不阻塞）；P4 首轮已完成纯离线实现/构建/校验，并已按 verifier FAIL 修复轮完成：`sv.service` `ReadWritePaths=/run/sv /var/lib/sv`；sysusers 新增 `sv-ctl`（人工 `usermod -aG sv-ctl <user>`）；tmpfiles 仅保留 4 条 active 行（`/var/lib/sv 2775 sv sv-ctl -`、`/run/sv-sentinel 2775 sv sv-ctl -` 等，**不再预创建 `manual-fan` 文件**；CLI `fan-speed` 原子按需创建 0664，`fan-speed 0` 删除，空文件仍 `Invalid`）；udev 新增 EPP `KERNEL=="cpu[0-9]*"` 仅权限规则（`%k/cpufreq/energy_performance_preference` `chgrp sv`+`chmod 0664`，无值写/无 `TEST`/无脚本/无平台写）并 `udevadm verify`；打包 `sv 0.2.0-1` / DKMS `panasonic-ec/0.2.0`（Deb payload 13 文件含 `/usr/share/doc/sv/config.toml.default`、无静态 `.ko`；新增 DEBIAN `preinst` 在 dpkg 删除旧源前清理旧 `panasonic-ec/0.1.0`（旧源存在→`dkms remove ... --all` 失败 fail；broken 旧源缺失→仅精确 `/var/lib/dkms/panasonic-ec/0.1.0` 目录清理并拒绝 symlink、不碰 0.2.0/模块文件；fresh no-op/幂等；dkms 缺失且旧树存在 fail）、postinst 仅保留防呆断言并完成 0.2.0 幂等 add/build/install/校验、sysusers/tmpfiles/chown/chmod、默认配置才迁移且失败非致命告警、不删旧 `/etc/sv.conf`；prerm/postrm 0.2.0、remove 保留 `/var/lib/sv`、purge 仅已知意图文件/用户组；RPM `%pre`/Arch `pre_install`/`pre_upgrade` 同语义，post 阶段仅断言；RPM/Arch 静态一致但工具缺失未实际构建）；P3 观察项小修（`FsBackend::write_atomic` 改 `create_new`/O_EXCL + 唯一后缀 `.{name}.tmp.{pid}.{nanos}.{counter}` + `AlreadyExists` 有限重试、保留同目录 sync+rename+0664/失败清理、不用于 sysfs/proc；doctor `pl`/`vendor_perf` 存在但读失败判不健康、命令级 flag 严格校验不适用 exit2）；测试 **183 passed**（P3 179 + 4 P4 tests：`p3_fixes` 3 + `p3_doctor` 1，新增 `fs_backend_atomic_write_unique_temp_and_retry`）；`cargo fmt/test/clippy/release`、`scripts/m3-offline-check.sh`→`M3 OFFLINE CHECK: OK`、`scripts/m4-offline-check.sh`→`M4 OFFLINE CHECK: OK`、`git diff --check` 通过；离线升级顺序/脚本模拟证据 `ec/evidence/p4/p4-upgrade-sim.txt`（dpkg 临时 root 顺序 + chroot/mock dkms 正常/fresh/失败/broken/缺 dkms 场景，未改宿主）；最终离线 Deb `ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`（payload 13、default config 与 `systemd/config.toml` 一致、sha256 `9982aa0a0393d301d70e7becd1067551bfc35b386b15c369cfbaba467ba2d1ab`；保留旧失败轮 `.pre-fix` sha `fd7c1909...` 与阶段 A `.fix-a` sha `67dcdc48...`）；行数报告 production Rust 10933 / test Rust 10865 / combined 21798、kernel C+header 1719（仅报告）；证据 `ec/evidence/p4/`；**P4 未真机安装/升级/回退/部署/真实权限时序/真实 `/etc/sv.conf` 迁移/真实 broken 注册/外部工具行为/RPM/Arch 实际构建**（真机升级/切换已由 P5-1 执行并只读验证，见下；真机回退/purge 未执行/未演练；独立 verifier 已 PASS）；升级/回退步骤见 `docs/contract.md §9.5`。M0–M6/P1–P3 历史与 waivers 保留。P4 首轮记录保留历史，修复轮替代其 preinst/tmpfiles/write_atomic/测试数与证据。
- **目的**：把新功能变成可安装、可升级、可回滚、运行时最小的系统栈。
- **动作**：
  - systemd/udev：`sv.service` 保持非特权/安全加固；新增 `sv-ctl` 组（sysusers）；udev 增加 EPP **仅权限规则**（glob `KERNEL=="cpu[0-9]*"`（匹配 `cpu0…cpuN`，不匹配 `cpufreq`/`cpuidle`）的 `cpufreq/energy_performance_preference` add/change `chgrp sv`+`chmod 0664`，无值写/脚本/服务；实际规则/目标路径在 P4 契约冻结并 `udevadm verify`），保留 no_turbo 仅权限规则；tmpfiles 保留 `/run/sv`，新增/保留 `/var/lib/sv 2775 sv:sv-ctl`（`tier/mode/turbo` 意图文件 0664）与 `/etc/sv`；
  - 配置迁移：旧 `/etc/sv.conf` → `/etc/sv/config.toml`（映射 tier/mode/turbo/fan/PI/PL/vendor_perf/EPP/turbo guard 等有效键；retired key 警告/备份 `/etc/sv.conf.bak`；不删除旧文件；`--dry-run` 预览）；
  - 打包：包名 `sv`、版本 `0.2.0-1`、DKMS 源 `panasonic-ec/0.2.0`（离线实现；Deb 构建/静态验证，RPM/Arch 静态一致待实际构建）；`Depends: systemd, dkms`、无 Python/Bash/`acpi_call`；Deb/RPM/Arch 实际构建/安装/卸载验证（记录发行版差异与已知限制）；postinst 幂等 DKMS add/build/install 当前内核；prerm/postrm 清理；
  - 升级/回退：实现阶段必须覆盖 `sv 0.1.0-2`（`panasonic-ec/0.1.0`）→ `sv 0.2.0-1`（`panasonic-ec/0.2.0`）升级与回退，确保无重复/歧义模块（`dkms status` 单一版本/唯一模块路径，无静态 `extra/.ko` 残留，vermagic/加载模块一致）；保留 `sv 0.1.0-2` deb/包与 `ec/evidence/m6` 作过渡回退；旧栈不恢复。
- **产物**：systemd/udev/sysusers/tmpfiles、打包脚本、迁移逻辑、升级/回退步骤与证据（实现阶段授权）。
- **出口**：离线打包/静态检查/模拟迁移通过；真机安装/升级/回退/无重复模块验证按授权通过；独立 verifier PASS；包内容检查通过。
- **回滚/授权**：回退到保留的 `sv 0.1.0-2` + `panasonic-ec/0.1.0`（同一 `panasonic_ec` 模块路径，verify `dkms status` 单一条目）；真机安装/升级/回退须另行契约授权。

### P5 — 离线门禁、授权真机分阶段验证与文档收口（P5-FINAL 文档总收口完成 2026-12-24；最终独立 L2 verifier 对 `e22a35d8229e305c7e4b91a1ca9566acfd580863` 复核 PASS 记录于 P5-FINAL-P）【P5-0 + P5-1 完成且 P5-1 独立 L2 verifier PASS `29df6b05...`；P5-2 受控写 EC 专项完成并获快速独立 verifier PASS `f488fb1...`（初始 FAIL/VFIX/PASS 历史保留）；P5-3A 完成，总体 PARTIAL，后续已获独立 L2 verifier PASS `3dba230...`（父 `f488fb1...`；功能 PARTIAL：s2idle suspend/resume 56 s/FIRMWARE hold/SIGHUP 恢复通过；RTC 自唤醒未确认/失败；MANAGED rmmod 交还 PASS；P5-3A-2 时点 PID 239680）；P5-4A 完成正常回滚/重装/CLI 临时文件迁移（旧栈 PID 259140、P5-4A-1 时点 PID 261676、IR-2 恢复后（P5-4A-IR-2/P5-4B 时点）live PID 284949（P5-3B-2 后当前 live boot 702e5fdc/PID 875）、doctor 18/18；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 热负载致 thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束、IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））；P5-3B 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）），P5-4 其余（soak/负载等）及失败恢复/回退演练未做；P5-4B 尝试受控 CPU 负载 soak 停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）、未达 1800 s（无 trip/无需恢复/清理无残留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）；M6-3 waiver 保留）；不宣称 P5-4B/P5-4A 全量/P5 全量通过或旧 waivers 关闭】

- **当前状态（2026-12-24 更新；P5-3B 结果见下）**：P5-0 离线终检完成（零系统写入；183 tests、`m3`/`m4` 离线门禁通过、基线与回退计划已备；证据 `ec/evidence/p5/{p5-baseline,p5-offline-gate,p5-precheck,p5-rollback-plan}.txt`）；P5-1 真机升级/切换与只读验证完成（`sv 0.1.0-2`→`sv 0.2.0-1`/`panasonic-ec/0.2.0`；stop sv→rmmod→`dpkg --install ec/evidence/p4/p4-sv_0.2.0-1_amd64.deb`→验证→modprobe→只读检查→start sv；P5-1 时点 MainPID 196762 `sv:sv` 无 CAP、managed/balanced/17W 双值 17/17/EPP+no_turbo 0664 root:sv、doctor 18 checks 全 true、CLI 只读 smoke 通过、config 仍默认 sha `c2b9c0b1...`、journal/dmesg 无新异常；无回退触发；旧证据/旧仓库/旧 deb 未变；证据 `ec/evidence/p5/`）；**P5-1 已获独立 L2 verifier PASS（`29df6b05ee9f6aa85313955f0368c62422ea948f`，父 `8fd345c76dfe5b5288f4249ba193364100ea9225`，无阻塞；历史记录保留）**。**P5-2 受控写 EC 专项完成（P5-2-A 授权/预检/回退计划；P5-2-B step 0–4 通过 + 一次非计划 watchdog 停止线事件如实记录（操作间隔问题、非代码/硬件异常、B 原始记录保留）；P5-2-B2 修正轮单脚本连续执行（42 次 heartbeat 写全 exit0（41 条 HB 日志 + 1 条显式 WRITE heartbeat=1）；40 条 HB gap 记录最大 1284 ms（无 >15 s 间隔）；B2 共 44 条 WRITE = 19 exit0 + 25 预期拒绝（18 PL 非法 + 2 bogus/ON + 2 vendor-on EPERM + 3 FIRMWARE EPERM））补齐 steps 5–7 + 计划 step 8：PL 双值/`power1_cap` 兼容/18 次安全非法写零写、vendor on/off 交互/幂等/非法拒绝、显式 handback + FIRMWARE 拒绝、计划 watchdog 精确 +1；温度远低停止线、未发送 PL 0/0xFF/255、无 `0x79` 读回、`CEFM/EPLE/PEN1/PEN2` 仅属性观测；恢复后当时（P5-2 final 历史时点）MainPID 212268 `sv:sv` 无 CAP、managed/balanced/17/17/quiet/vendor off/errors clean/doctor 18/18/config 未变；回退未触发（无 `p5-2-rollback.txt`）；证据 `ec/evidence/p5/p5-2-*`；P5-2-C-1 文档同步与证据刷新完成；**P5-2 初始独立 L2 verifier FAIL（仅文档/证据汇总事实准确性，低-中纯文档；真机执行/安全停止线处置/回退未触发/矩阵与原始日志完整性/当前活机/commit/范围/旧资产/授权均 PASS；无需重跑任何真机操作）→ VFIX 修正（`p5-2-verifier-fix.txt`）→ 已获快速独立 verifier PASS（最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`，父 `a74b4d76c7f7a4b8c29ac1d5472e668333f68fff`；历史链 `29df6b0`/`8bfd8e1`/`a74b4d7`/`f488fb1`；历史 FAIL/VFIX 保留）**）**；**P5-3A 已执行并记录为 PARTIAL（s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过、MANAGED `rmmod` 交还 PASS；**RTC 自唤醒未确认/失败**；P5-3A-2 时点 live PID 239680；执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL））**；**P5-4A 真机回滚 `0.2.0-1`→`0.1.0-2`→重装 `0.2.0-1` 与已安装 CLI 临时文件迁移完成（旧栈 PID 259140、P5-4A-1 时点 MainPID 261676、P5-4A-IR-2/P5-4B 时点 live MainPID 284949（P5-3B-2 后当前 live boot 702e5fdc/PID 875）、旧 0.1.0-2 ABI 无 `panasonic_pl1_w`/`pl2_w`/`vendor_perf`、重装后 0.2.0-1 doctor 18/18、config sha `c2b9c0b1...` 未变、CLI 临时迁移成功且 `skin_gate_c=42`/`skin_gate_hyst_c=3`/`die_reflex_c=92` 等默认值省略非忽略；无停止线/无失败恢复触发；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 热负载致 thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束、IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））**；P5-3B reboot/cold boot 当时未做（后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）；见 P5-3B/P5-3B-2 记录）、P5-4 其余（soak/负载等）与失败恢复/回退演练、真机 `off/on/autostart`/menu/follow、负载/加热、真实超温/临界/ACPI 失败注入、真机 PL 0/0xFF/255 拒绝（仅离线）、`0x79` 读回、`pl_active` 直接读回、真实 `/etc/sv.conf` 迁移（P5-4A 仅验证已安装 CLI 临时文件迁移、`/etc/sv.conf` 不存在故真实迁移仍未验证）、失败恢复/回退演练、`systemd-analyze security` 对 0.2.0 单元、RPM/Arch 实际构建未做/未验证；保留 P4 verifier PASS（`8fd345c`）与 P5-1 verifier PASS（`29df6b05`）记录；**不宣称 P5-4A 全量/P5-3/P5 全量通过或旧 waivers 关闭**；**M6-4 RTC 自唤醒 waiver 仍未关闭**；**P5-4B 受控 CPU 负载 soak 已尝试（2026-12-23；P5-4B-1；目标 1800 s）：transient unit `sv-p5-4b-soak.service`（8× `yes` + 1 s 独立自动停止线监控）停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）（11 样本；max skin 27250/VR 34450/die 49000 m°C；errors 全程 0；无 thermal trip/无需恢复；自负载清理无残留）；停止后 live 同 PID 284949 健康/doctor 18/18/config sha 未变/无 `acpi_call`；**soak 未达 1800 s（停止线提前停止），不得宣称达标/P5-4B PASS/M6-3 waiver 关闭；M6-3 30–60 min 长时 soak waiver 仍保留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）；未重跑第二轮**；证据 `ec/evidence/p5/p5-4b-{precheck,soak,stopline,final-state}.txt`（P5-4B-2 文档同步不刷新 git-check/sha）**；`packaging/README.md` 为 P4 包内快照，当前 live 以 P5/P5-2/P5-3A/P5-4A/P5-4B 记录为准。
- **目的**：证明新栈功能对等、安全不回退、可恢复；清理 waiver；文档/证据与实现一致。
- **动作**：
  - 离线门禁：`cargo test`（含行为契约测试）、clippy `-D warnings`、fmt、模块 host 自检+静态检查、白名单/无 `acpi_call`/无裸端口/无 0/0xFF 写/权限/udev 仅权限/文档真值校验、旧 trace/场景参考对照（diff 审阅）；
  - 真机分阶段（按单独授权契约与回滚步骤）：只读验证（属性/权限/温度/errors/无 EC 写）→受控写（曲线/PL 10/5/20 与双值 17/20/`power1_cap` 兼容、手动 `_FSL` 1/50/100、vendor on/off 与 fail-safe、非法输入零写、PL 写不释放手动 `_FSL`）→故障（心跳超时/临界逻辑 host+低风险观察/suspend/resume/RTC 自唤醒/reboot/rmmod 交还）→cold boot/服务/权限→长时安全 soak→回滚；
  - 保留旧 waivers 并逐项如实记录（M6-3 长时满载 soak、M6-4 RTC 自唤醒、M3 G 跳过项、M2 carry-over/旧栈恢复、RPM/Arch 实际构建、security 暴露项、PPD/真实电源状态、MOK/Secure Boot、`tests/m3/check_static.py` 弱检查等）；不宣称未验证项通过；
  - 文档收口：`README`/`docs/abi.md`（仅实现并验证后追加 documented）/`docs/contract.md`/`docs/daemon.md`/`docs/cli.md`/`docs/gates.md`/`docs/test-report.md` 与代码一致；旧文档/证据只读保留；
  - **live A/B、内核升级/额外内核、恢复旧栈、重装 `acpi-call-dkms` 均需单独授权**（不在本计划默认授权内）。
- **产物**：离线门禁结果、授权真机分阶段证据（`ec/evidence/p*`，仅授权实现阶段创建）、独立 verifier 记录、文档收口。
- **出口**：所有保留行为有对应测试/验收证据；安全/静态断言全绿；未验证项如实列出；独立 verifier PASS；不跳过安全/fail-safe/证据纪律。
- **回滚/授权**：每类真机验证前写回滚步骤（保留 `sv 0.1.0-2`/旧包、停止服务/交还固件）；任何越界/失败按停止线与安全原则停止并如实报告。

---

- **P5-3B / P5-3B-2 结果（2026-12-24；L2 真机只读；独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留））**：P5-3B/P5-3B-2（2026-12-24，新栈真机 reboot/cold boot 验收；L2 真机；重启后只读验收，零系统写入；**独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A 提交/范围链、C 当前活机、P5-3B-2 AC 在线冷启动部分均 PASS；无系统/安全异常、无需回滚/真机操作）；ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留）；AC↔电池实时边沿未观测/不宣称通过；不得宣称 P5 全量/旧 waivers 关闭**）：
- boot `5592f300-a84e-4d1a-90d6-901d0d585683`（PID 853）**不是电池档冷启动**：00:43:43 boot、00:43:47 kernel `ACPI: AC: AC Adapter [AC] (on-line)`、anacron 正常、systemd-modules-load 00:43:46.956 早于 sv.service 00:43:49.604 Started；重启前 `p5-3b-precheck.txt`（AC online=1/BAT Not charging 100%）/`p5-3b-reboot.txt`（AC online=1）及 UPower 00:43:50 100% fully-charged 均显示 AC 在线；约 07:11/07:12 拔 AC（UPower 07:12:07 discharging 99%）、07:20 首次 `ConditionACPower=true` 未满足、07:20–07:21 采样 `on_battery=true`/state managed/power-saver/PL10/10/no_turbo=1/EPP=power/curve quiet/vendor off/errors clean、doctor 18/18、无 EBUSY 是同一 boot 拔 AC 后的电池运行态，**非电池档冷启动**；该 boot 为 AC 在线冷启动 + 之后 07:20 电池运行态（其 AC 档 state 未在该 boot 采样，不将其当作已完整验证的 AC 冷启动）。
- 真正电池供电启动：boot `63e43057-5a7a-4dd8-b5ca-8e91c072dec6`（PID 815）为 07:37:34 kernel `ACPI: AC: AC Adapter [AC] (off-line)`、07:37:36 anacron 因 `ConditionACPower=true` 跳过、sv.service 07:37:36 Started，约 07:39:05 才识别 AC；07:39:23 起 AC 运行态（managed/balanced/17/17/no_turbo=0/EPP `balance_performance`、PID 815、doctor 18/18、无 EBUSY）已验证；但 07:37:36–07:39:05 电池窗口未采样 state/EPP/PL 策略值 → **电池档冷启动策略值未直接实测/待补**；该 boot **非 AC 在线冷启动**；用户仅确认“有意重启”，独立日志证明 boot 早期 AC off-line。
- AC 在线冷启动（P5-3B-2，完全通过只读验收；结论保留）：预授权调度 `shutdown -r +2`（计划 2026-12-24 07:57:50；实际 `uptime -s` 07:58:11，+21 s；journal 首条 07:58:14；上一 boot 63e43057 止于 07:57:52）；新 boot_id `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`；kernel `7.0.0-56-generic`（`/lib/modules`、`/boot`、GRUB 仅 56，`GRUB_DEFAULT=0`）；**boot 早期 07:58:15 kernel `ACPI: AC: AC Adapter [AC] (on-line)`**（整 boot 唯一 AC Adapter 行、无 off-line），`ConditionACPower` 满足（anacron.service 07:58:17 正常启动未跳过），UPower line_power_AC online=yes，当前 AC=1/BAT1 Full/100/on_battery=false；systemd-modules-load 07:58:14 加载 `panasonic_ec` 早于 sv.service 07:58:17 Started；`sv.service` enabled/active+enabled/running/Result=success/NRestarts=0/ExecMainStatus=0/ConditionResult=yes；MainPID **875** `/usr/bin/sv daemon` `sv:sv` UID/GID 974，CapPrm/CapEff/CapBnd/CapAmb=0，NoNewPrivs=1，Seccomp=2，cgroup `/system.slice/sv.service`；无失败 unit/无 sv-p5/soak/pending/无 job；`sv 0.2.0-1`/`dpkg --audit` rc0/DKMS 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`/唯一模块 `.ko.zst` zst sha `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9BE1E882C9734FB3`/vermagic 56/`heartbeat_timeout=15`；`/usr/src` 仅 `panasonic-ec-0.2.0` 与仓库一致；config sha `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90` 未变 0644 root:root；`/etc/sv.conf` 不存在；`/var/lib/sv`+`/run/sv-sentinel` 2775 `sv:sv-ctl` 空；安装 unit/sysusers/tmpfiles/udev/modules-load/config 与仓库一致；无 `acpi_call`/`/proc/acpi/call`；旧栈未恢复；冷启动即 AC 档 state managed/balanced/pl1=pl2=17/curve=quiet/vendor off/no_turbo=0/heartbeat_ok=true/errors 全 0（acpi/invalid/watchdog/thermal_trips=0）/die_source=ok/last_reason=none/on_battery=false/drift_count=0；hwmon6 读 0444/写 0664 root:sv 且值正确；EPP cpu0..7 `balance_performance` 0664 root:sv；`intel_pstate/no_turbo=0` 0664 root:sv；governor powersave；`sv doctor --json` ok=true healthy=true 18/18 rc0；只读 CLI status/status --json/--version exit0（`sv 0.1.0` 已知常量）；温度安全；6 次只读稳定采样 08:32:20–08:32:41（~25 s）PID/state/AC/EPP/no_turbo/doctor/errors 稳定，无 EBUSY/错误增长/权限回退/温度异常；当前 boot journal/dmesg 无项目 error/WARN/Oops/ACPI Error/thermal trip/EPP EBUSY/`Device or resource busy`/sv tick failed/失败重启（历史 22:47:40 EBUSY 未复发；仅已知基线噪声：MOK taint/module verification、早期 die source fallback 警告后 die_source=ok、ucsi_acpi、tailscale、桌面噪声），sv.service 仅一条 Started；旧证据 p5/p5-2/p5-3/p5-4/p5-4b sha verify 全 rc0，旧仓库 clean `4b517f6f...`，旧 deb 未变（p4 deb 保留），外部 apt 包（tailscale 1.106.6/openssh-server 1:10.2p1-2ubuntu3.8）仅记录、未卸载、未影响项目资产，无 llama/8080/18080/yes 负载，无 /tmp 残留，无 failure 文件、无停止线/无需恢复。证据 `ec/evidence/p5/p5-3b2-cold-boot.txt`、`p5-3b2-reboot.txt` ACTUAL BOOT ADDENDUM、`p5-3b-final-state.txt` 新段（保留 63e43057 历史）、`p5-3b2-ac-boot-timeline.txt`。


> **P5-FINAL 最终状态（2026-12-24）**：**P5-FINAL 文档总收口（2026-12-24；纯文档/证据/提交，零系统写入；最终独立 L2 verifier 对 `e22a35d8229e305c7e4b91a1ca9566acfd580863` 复核 PASS（A 提交/范围/链、B 证据/文档准确性、C 即时活机/旧资产、D 收口结论均 PASS；无必须修复项；仅 3 处低严重度非阻塞文本观察；记录于 P5-FINAL-P；P5-FINAL-P 记录提交本身待后续按历史处理））**：P5 授权真机分阶段验证与文档收口完成（实际验证子集逐项列明；保留 waivers/未验证项；不宣称 P5 全量通过/M0–M6 全部完整通过/旧 waivers 关闭/P5-FINAL-P 提交已复核）。各阶段最终状态/verifier 记录（历史 FAIL→修复→PASS 保留）：P5-0 离线终检完成（零系统写入；183 tests）；P5-1 真机升级/切换与只读验证，独立 L2 verifier PASS `29df6b05ee9f6aa85313955f0368c62422ea948f`（父 `8fd345c...`，无阻塞）；P5-2 受控写 EC 专项，初始独立 L2 verifier FAIL（仅文档/证据汇总事实准确性）→ VFIX → 快速独立 verifier PASS，最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`（父 `a74b4d76...`）；P5-3A suspend/resume + MANAGED rmmod 交还，总体 PARTIAL（s2idle suspend/resume 56 s/FIRMWARE hold/SIGHUP 恢复/rmmod 交还 PASS；RTC 自唤醒未确认/失败，M6-4 RTC waiver 仍开），独立 L2 verifier PASS `3dba230086b323c2de3bdedce95f437bc8de5aad`（父 `f488fb1...`，功能 PARTIAL）；P5-3B cold-boot，初始独立 L2 verifier FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常）→ ERRATA `26ae3b6ce5aac74791abe3ac0cbed0d6ebc7f5b8`（父 `81f81eaf...`）→ 重新独立 L2 verifier PASS `26ae3b6...`（仅限 ERRATA 更正后记录：AC 在线冷启动 boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/PID 875 通过只读验收；boot `5592f300-a84e-4d1a-90d6-901d0d585683`/PID 853 为 AC 在线冷启动 + 约 07:11/07:12 拔 AC 后 07:20 电池运行态，非电池档冷启动；boot `63e43057-5a7a-4dd8-b5ca-8e91c072dec6`/PID 815 为真正电池供电启动但 07:37:36–07:39:05 电池窗口策略值未采样；电池档冷启动策略值未直接实测/待补、AC↔电池实时边沿未观测；历史 FAIL 保留；不宣称 P5-3B 分支全部通过）；P5-4A（+IR）正常回滚 `0.2.0-1`→`0.1.0-2`→重装 `0.2.0-1` + CLI 临时迁移，初始独立 L2 verifier FAIL（仅 C 当时活机；post-commit 外部 llama-server 269881 → thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；IR-2 恢复健康 MainPID 284949，均为历史时点），后续独立 L2 verifier PASS `86c8c928897883b2e5fab54d1599c24c5f3232f7`（父 `dcba7a1...`；A/B/C/D PASS；2 处低严重度文档瑕疵已修；记录于 P5-4A-P `113ca86...`；历史 FAIL/IR 保留）；P5-4A-P 文档修正/verifier 记录 PASS；P5-4B 受控 CPU 负载 soak，STOPLINE 提前停止（条件 sample n=11 elapsed 10.969 s 满足 `rise10_die>=5000(49000-41000)`；STOPLINE 日志 11.418 s；soak 结束/时长 12.195 s（unit wall 12.214 s）；10s 窗口按 10 样本索引≈10.6 s/精确 10s 亦 ≥+7–8°C 触发有效；未达 1800 s；无 thermal trip/无需恢复），后续独立 L2 verifier PASS（HEAD `d43dbbf0e76ccb887928920a05b65514017a7ed9`，父 `113ca86...`；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度文档瑕疵已于 P5-4B-P 修正；记录于 P5-4B-P `853774ac843a36df4bdce61d4eb3dc1129619eef`）。commit 链：`... -> 853774a -> ad95c2b -> f939bfa -> dc36d81 -> 81f81ea -> 26ae3b6 -> e22a35d (P5-FINAL) -> P5-FINAL-P 记录提交（本轮记录轮；基线 e22a35d...；P5-FINAL-P 提交本身待后续按历史处理）`。当前 live（只读）：boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`（uptime -s 2026-12-24 07:58:11）、MainPID **875** `/usr/bin/sv daemon` `sv:sv` 974 无 CAP、enabled/active/running/Result=success/NRestarts=0、AC=1/BAT1 Full/100/on_battery=false、state managed/ownership managed/effective_tier balanced/pl_w=17/pl1_w=17/pl2_w=17/curve=quiet/vendor_perf=off/no_turbo=0/heartbeat_ok=true/errors acpi=0 invalid=0 watchdog=0 thermal_trips=0/die_source=ok/last_reason=none/drift_count=0、hwmon 权限/值正常、EPP cpu0..7=`balance_performance` 0664 root:sv、`intel_pstate/no_turbo=0` 0664 root:sv、governor=powersave、`sv doctor --json` ok=true healthy=true 18/18、只读 CLI status/status --json/--version exit0（`sv 0.1.0` 已知常量）、boot 早期 07:58:15 `ACPI: AC: AC Adapter [AC] (on-line)`、无 EBUSY/项目错误、温度安全；`sv 0.2.0-1`、DKMS 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic` installed、模块唯一 `.ko.zst` sha `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9BE1E882C9734FB3`/vermagic 56/`heartbeat_timeout=15`、config `/etc/sv/config.toml` sha `c2b9c0b1...` 0644 root:root、`/etc/sv.conf` 不存在、无 `acpi_call`/`/proc/acpi/call`、旧栈未恢复、`/var/lib/sv`+`/run/sv-sentinel` 2775 sv:sv-ctl 空；旧仓库 `/root/sv1/sv` clean `4b517f6f...`、旧证据计数 m0=8/m1=39/m2=115/m3=22/m4=68/m5=1/m6=49/p1=11/p2=13/p3=16/p4=21、旧 deb 未变、旧六组 sha verify exit0。保留 waivers/未验证（逐项不宣称通过）：M6-3 长时满载 soak 未达 30–60 min/1800 s；M6-4 RTC 自唤醒未确认/waiver 未关闭；电池档冷启动策略值未直接实测/待补、AC↔电池实时边沿未观测；真实 `/etc/sv.conf` 迁移未验证（文件不存在，仅已安装 CLI 临时文件迁移验证）、失败恢复/回退演练未演练；真机 off/on/autostart/menu/follow、加热/真实超温/临界/ACPI 失败注入、真机 PL `0`/`0xFF`/`255`（仅离线）、`0x79` 读回（无 sysfs 属性）、`pl_active` 直接读回、`systemd-analyze security` 0.2.0、RPM/Arch 实际构建未验证；M3 G 跳过项、M2 carry-over/旧栈恢复、M5 upstream 未提交/`sv-tray` defer、security 暴露项（`ProtectKernelTunables` 设计未启用等）、PPD/真实电源状态、MOK/Secure Boot、`tests/m3/check_static.py` 弱检查保留；`/usr/bin/sv --version` 仍输出 `sv 0.1.0`（已知常量；包为 `0.2.0-1`）。结论：P5 授权真机分阶段验证与文档收口完成（实际验证子集逐项列明；保留上述 waivers/未验证项）；最终独立 L2 verifier 对 `e22a35d8229e305c7e4b91a1ca9566acfd580863` 复核 PASS（A/B/C/D 均 PASS；无必须修复项；仅 3 处低严重度非阻塞文本观察；仅代表 P5-FINAL 文档/证据/收口记录 `e22a35d` 通过复核；P5-FINAL-P 记录提交本身待后续按历史处理）；仍不得宣称 P5 全量通过/M0–M6 全部完整通过/旧 waivers 关闭或 P5-FINAL-P 提交已复核。

## 5. 功能对等矩阵

> 状态口径：**已有**（当前 sv-next 已实现并有测试/证据）、**部分**（已有骨架/子集，需补齐语义/标定/入口）、**缺失**（当前 sv-next 未实现）、**需 ABI 扩展**（依赖 P1 新模块属性）、**不保留/不迁移**（用户决策/架构内部件）、**不变**（安全硬事实）。旧阈值/标定值保留为移植基线：见 `docs/contract.md §8` 与旧 `systemd/sv.conf.example`；新内核临界保护仍 skin≥43/VR≥52/die≥90 ×3/1 s，不放宽。

| # | 行为组 | 旧来源（文件/常量/trace） | 当前 sv-next 现状 | 计划阶段 | 验收测试/证据类型 |
|---|---|---|---|---|---|
| 1 | 自动档 10/60/5/60、全核忙进（每核 >50%、`busy_cores==ncpu`）、任一核闲出、最小驻留、缺遥测保持、手动优先 | `crates/sv-core/src/policy_state.rs`（`AUTO_ENTRY_S=10`/`AUTO_EXIT_S=60`/`AUTO_MIN_UP_S=5`/`AUTO_MIN_DOWN_S=60`）；traces `auto-load`/`auto-manual`/`auto-telemetry-none` | 已有（核心规则；支持配置手动档；意图文件与旧 manual marker 见 #16） | P2/P3/P5 | 新栈单测/契约测试（旧向量重组）+ mock/真机授权证据 |
| 2 | 电池强制 power-saver、`BATTERY_PL_CAP_W=10`、AC unknown 按电池 fail-safe | `governor.rs effective_tier`/`battery_failsafe`/`BATTERY_PL_CAP_W`；trace `auto-battery`/`battery-clamp` | 已有 | P2/P5 | 单测/契约测试 + 授权真机 |
| 3 | PL 档位包络 10/17/20、`PL_CONTINUOUS_CEILING_W=17`、单值包络/步进/回差/皮肤背板/地板 3 W | `governor.rs`（`pl_envelope_step`/`applied_pl_limits`/`pl_skin_backstop`/`VR/DIE` 常量）；`sv.conf.example`；traces `battery-clamp`/`load-step` | 部分（单值 `power1_cap` 包络与背板已有；双值语义见 #4） | P1/P2/P5 | host/static + 纯逻辑/契约测试 + 授权真机 RAPL 验证 |
| 4 | PL1/PL2 双值（PL1=min(w,17)、PL2=w；10/10、17/17、17/20）与旧 `power1_cap` 兼容 | `governor.rs applied_pl_limits`；`crates/sv-hw/src/platform.rs` PL1/PL2 序列；旧 `power1_cap` ABI | **P1 离线 ABI 已实现（未真机）**（`panasonic_pl1_w`/`panasonic_pl2_w` 及 `power1_cap` 兼容映射已离线实现，未真机加载/验证） | P1/P2/P5 | host 自检/静态 + mock + 授权真机（不写 0/0xFF、EPLT=0x0A、不释放 `_FSL`） |
| 5 | cool/quiet 曲线（skin 42/39 滞回、die 92、缺皮肤→cool；字节 0x00/0x05） | `governor.rs skin_desired`/`gate_step`；`model.rs`；traces `claim-mismatch`/`sensor-loss` 等 | 已有 | P2/P5 | 单测/契约测试 + 授权真机（无常驻 RPM/0x79 读回，只做外部效果/序列审查） |
| 6 | 手动 `_FSL` 1–100%（0=释放）、`pwm1_enable=1`/`pwm1` 控制、PL 写不释放手动 `_FSL` | `crates/sv-hw/src/platform.rs` `fan_speed_actions`/`leave_vendor_with_limits_actions`；`sv-spec.md §4` | 已有（`pwm1_enable`/`pwm1`）；需补 PL 写保留 `_FSL` 的回归验证 | P1/P2/P5 | 模块 host/静态 + 授权真机（PEN1 0x1/0x32/0x64） |
| 7 | 连续 PI 风扇全部机制：Kp=6/Ki=20/bleed=500/deadband=1/rate=5/die 88×5、idle gate 7/10 W 30/5 s、kick 30%、boot grace 60 s、写拒绝 60 s 退避、3 次回退 cool、duty 0 释放 | `crates/sv-core/src/{governor,fan}.rs`；`sv.conf.example`（`fan_continuous`/target 34/28/28）；traces `load-step`/`battery-clamp`；fan.rs 13 tests | **缺失**（当前仅 auto/quiet/cool/percent，无 PI 闭环） | P2/P5 | 纯公式/状态机契约测试（旧向量重组）+ mock + 授权真机（PI 质量验证不用于删功能） |
| 8 | skin-trust 投票（range 5–80/settle 120/debounce 3/recover 300/freeze 300/latch 60/VR-die 域投票等） | `crates/sv-core/src/skin_trust.rs`（46 tests）；`sensor_runtime.rs`；traces `auto-telemetry-none`/`external-release` | **缺失**（内核临界保护为独立第二层已有） | P2/P5 | 契约测试（46 旧投票向量迁移/重组）+ mock + 授权真机（不人为加热） |
| 9 | vendor 0xFF/staging（busy≥50%×2、duty≥90%×5 且 VR≤48、90 s、300 s 重试、VR fallback 55） | `crates/sv-core/src/{pl,vendor,engine}.rs`；`sv.conf.example`；trace `vendor-refusal` | **P1 离线 ABI 已实现（未真机）+ 用户态缺失**（`panasonic_vendor_perf` 已离线实现，未真机验证；staging 状态机待 P2） | P1/P2/P5 | host/static + 契约测试 + mock + 授权真机（on/off 序列/fail-safe，未真机验证前不宣称真机通过；staging 属 P2 未实现） |
| 10 | vendor 交互与 fail-safe（on 期间 PL 自动离开 0xFF、手动写拒绝、curve/pwm0/enable2 允许且 vendor 保持 on、退出/失败/心跳/临界/suspend/resume/reboot/rmmod 全部离 0xFF 且置 off；旧 `LeaveManual` 由 P2 daemon 先写 `panasonic_vendor_perf=off` 离开 0xFF 再写 `pwm1_enable=1`+`pwm1=N` 重take manual speed，模块 vendor on 时直接手动写返回 `-EPERM` 零写、无组合操作） | `platform.rs leave_vendor_with_limits_actions`；`vendor.rs` 顺序表；旧 `engine.rs` vendor tests | **P1 离线 ABI 已实现（未真机）+ daemon/staging 缺失**（模块交互/fail-safe 已离线实现，未真机验证；daemon/staging 待 P2） | P1/P2/P5 | host 失败注入/静态（含 LeaveManual 拆分语义）+ 授权真机观测 `CEFM/EPLE`（观测非读回） |
| 11 | turbo guard（deny skin 43/VR 52/die 85；allow 40/48/78；30 s 恢复；refresh 5 s/max age 15 s；非热 deny 即时） | `crates/sv-core/src/turbo_guard.rs`（8 tests）；`sv.conf.example`；`policy.rs lever` | 部分（核心 allow/deny/30 s 已有；5 s/15 s 发布时效与旧交互需补齐/对齐） | P2/P5 | 单测/契约测试 + 授权真机 `no_turbo` 观测 |
| 12 | EPP + `no_turbo` 映射（`epp_for`/AC 边沿、`platform_profile`/PPD 只读、不写 `platform_profile`） | `crates/sv-core/src/policy.rs`（`epp_for`/`desired_lever`/`lever_check`）；`sv-client/src/{ppd,platform_profile}.rs`；旧 `sv-epp.sh` 功能 | 部分（`no_turbo` 写已有；EPP 写缺失；PPD 只读报告已有） | P2/P3/P4/P5 | 契约测试 + udev 静态（仅权限规则）+ 授权真机（不写 `platform_profile`） |
| 13 | 启动/恢复重断言（bootstrap 45/180、reassert cool 300/quiet 1800、gap reset 30、BOOTTIME/MONOTONIC 短挂起检测、漂移重断言、60 s 退避） | `governor.rs plan_action`/`due_bootstrap`/`reassert_period`；`engine.rs` boot/resume tests；`sv.conf.example`；traces `firmware-eple`/`claim-mismatch`/`external-release` | 部分（ownership/控制漂移重断言已有；周期 bootstrap/reassert/resume 事件语义待补） | P2/P5 | 契约测试（时钟注入）+ mock + 授权真机（suspend/resume/reload） |
| 14 | 传感器丢失 fail-safe、外部写者漂移恢复、固件交还（`firmware`/`mode`/`restore`） | `sensor_runtime.rs`/`curve.rs`；`platform.rs release_to_firmware_actions`；traces `sensor-loss`/`system-handback`/`corrupt-policy` | 部分（安全 gate/交还已有；`mode`/`restore` CLI 与漂移细化待补） | P2/P3/P5 | 契约测试 + mock + 授权真机 |
| 15 | 旧架构内部件（`acpi_call`/root `sv-hw`/自定义 socket/IPC/root shell 哨兵/运行时 Python-Bash/旧多文件内部状态协议/`--python`） | `crates/sv-hw`、`sv-ipc`、`sv-client::rpc`、`sentinel/`、`scripts/sv-epp.sh`、旧 `rollback.sh` | 不迁移、不重新引入（已由新栈替代） | —（P1–P5 持续红线） | 静态检查（无 `acpi_call`/无裸端口/无运行时 Python-Bash/无第二写者）+ 既有 M1–M6 证据 |
| 16 | `/var/lib/sv/{tier,mode,turbo}` 意图文件、`sv-ctl` 组、非特权用户控制 | `crates/sv-core/src/policy.rs`；旧 sysusers/tmpfiles/udev；旧 CLI `tier/intent`/`mode`/`turbo` | 缺失（当前仅 root 写 `/etc/sv/config.toml`） | P2/P3/P4/P5 | 契约/权限测试 + 静态 sysusers/tmpfiles + 授权真机普通用户写测试 |
| 17 | 旧配置 `/etc/sv.conf` → `/etc/sv/config.toml` 迁移（含 PI/PL/vendor/EPP/turbo guard 等键、retired key 告警/备份、`--dry-run`） | `crates/sv/src/config.rs`、`crates/sv-core/src/{config,ini}.rs`、`systemd/sv.conf.example` | 缺失 | P2/P3/P4/P5 | 迁移单测/契约测试 + 打包 postinst 检查 + 授权真机迁移 |
| 18 | 完整 CLI 命令面（`overview`/`--follow`、`status`、`sensors`、`doctor`、`policy`、`pl`、`fan-profile`、`fan-speed`、`restore`、`tier`/`intent`、`firmware`/`mode`、`turbo`、`preset`、`config`、`completions`、`probe`、`off`/`on`/`autostart`、`daemon`、`help`；`--json`/`--kv`/`--dry-run`） | `crates/sv/src/{cli,main,service,follow}.rs`；`crates/sv-client/src/present.rs`；`docs/cli.md` | 部分（当前仅 `status`/`doctor`/`tier`/`fan`/`pl`/`turbo`/`firmware`/`daemon`/`help`/`version`/`--json`/`--dry-run`） | P2/P3/P5 | CLI 契约测试（命令/参数/退出码/JSON/kv/dry-run）+ 授权真机 smoke |
| 19 | 交互式 TTY 菜单 | `crates/sv/src/menu.rs`（43 tests） | 缺失 | P3/P5 | 菜单状态机/输入测试 + 授权真机 smoke |
| 20 | `doctor` ~17 项适用检查 | `crates/sv/src/doctor.rs`（executor/writer/units/socket/limits/heartbeat/pl_heartbeat/policy/epp/privileges/deploy/versions/config/turbo_guard/platform/platform_profile/power） | 部分（当前 11 项：config/hwmon/ownership/errors/watchdog_timeouts/thermal_trips/die_source/last_reason/state/rapl/no_turbo） | P3/P5 | doctor 契约测试 + 静态/授权真机 healthy/unhealthy 验证（删无对象项需说明） |
| 21 | 传感器/RAPL/PPD/平台只读展示与 `sensors` | `sv-client/src/{sensors,snapshot,platform_profile,ppd}.rs`；`crates/sv/src/host.rs` | 部分（内部读取已有；`sensors` 命令与完整展示缺） | P3/P5 | CLI/JSON 契约测试 + 授权真机只读对照 |
| 22 | Deb/RPM/Arch 打包、DKMS-only、升级/回滚、无重复/歧义模块 | `debian/`、`packaging/`（旧依赖 python/bash/acpi-call）；新栈 `packaging/{deb,rpm,arch,dkms}`、`sv 0.1.0-2` | 部分（Deb `0.1.0-2` DKMS-only 已验；RPM/Arch 仅静态骨架；新版本/新功能打包待做） | P4/P5 | 离线构建/静态 + 授权真机安装/卸载/升级/回退 + 包内容检查 |
| 23 | 13 条旧 trace/18 场景行为语料与仿真 | `crates/sv-sim/{traces,scenarios}`（13 trace、18 scenario、89 tests）；`tests/behavior/corpus.json` | 部分（M0 语料 39 cases；无新仿真 crate；旧 trace 仅参考） | P2/P5 | 旧 trace 对照审阅（不直接当新 ABI 验收）+ 新契约/场景测试 + diff 记录 |
| 24 | 长时 soak/满载热变化/suspend+RTC/cold boot/内核升级/回滚/故障演练 | 旧 `GATES.md`/`ROADMAP.md`/`bench`；新栈 `docs/gates.md`、`ec/evidence/m6`、保留 waivers | 部分（56 cold boot 时序已验；M6-3 soak 未达时长、M6-4 RTC 未验证；新功能未真机） | P5（真机按授权） | 授权真机分阶段证据 + 停止线/回滚 + 独立 verifier；waivers 逐项如实保留 |
| 25 | 安全硬事实：临界保护 skin≥43/VR≥52/die≥90×3/1 s、PL 3..20/EPLT 0x0A/拒绝 0/0xFF、曲线 cool/quiet、`_FSL` 0/1..100、DMI `CFSV1*` fail-closed、单一 EC 写者、先读后写、fail-safe | `docs/contract.md §7/§8.4/§9.1`、`docs/abi.md`、旧 `platform.rs`/`governor.rs` | 已有（模块已有既验实现；扩展不得放宽） | P1 起全程不变 | 模块 host/静态回归 + 授权真机低风险观察 + 独立 verifier |
| 26 | `sv-tray` 托盘 | `crates/sv-tray/src/main.rs`（3,646 行/47 tests） | **不保留**（唯一明确不保留的旧功能；GUI/DBus 依赖不引入，状态/控制由 CLI/菜单/意图文件提供） | — | 归档为只读历史；无新实现/无测试要求 |
| 27 | 旧行数/门禁与 UI 行为断言 | 旧 `check-*.sh`/`present/tests.rs`；旧行数硬检查 | 计划目标/监控（非硬门禁）；展示文案断言不逐字锁；行为断言保留 | P0/P5 | 报告行数目标；静态/行为断言扩展；不得因行数删功能/降安全 |

---

## 6. 弱基线证据清单与限制

### 6.1 弱基线来源（只读/既有，不新增）

**旧仓库 `/root/sv1/sv`（HEAD `4b517f6f6940b42837d98bcc883149b852dac50e`）**：
- 测试：869 个 `#[test]`（按 crate：`sv-core` 288、`sv` 254、`sv-client` 82、`sv-hw` 101、`sv-sim` 89、`sv-ipc` 8、`sv-tray` 47；合计 869）。
- 仿真：13 个 trace 文件（`crates/sv-sim/traces/`）：`auto-battery.json`、`auto-load.json`、`auto-manual.json`、`auto-telemetry-none.json`、`battery-clamp.json`、`claim-mismatch.json`、`corrupt-policy.json`、`external-release.json`、`firmware-eple.json`、`load-step.json`、`sensor-loss.json`、`system-handback.json`、`vendor-refusal.json`；18 个场景（`crates/sv-sim/scenarios/`）：`auto-battery.toml`、`auto-load.toml`、`auto-manual.toml`、`auto-telemetry-none.toml`、`battery-clamp.toml`、`claim-mismatch.toml`、`corrupt-policy.toml`、`external-release.toml`、`firmware-eple.toml`、`firmware-move-fan.toml`、`firmware-move.toml`、`load-step-heavy.toml`、`load-step.toml`、`ppd-change.toml`、`sensor-loss.toml`、`system-handback.toml`、`unreachable.toml`、`vendor-refusal.toml`。
- 旧文档/归档：`docs/GATES.md`、`docs/ROADMAP.md`、`docs/OWNERSHIP.md`、`docs/sv-spec.md`、`docs/FINDINGS.md`、`docs/SKIN-THERMAL.md`、`docs/GLOSSARY.md`、`docs/PLATFORMS.md`；`docs/archive/`（`BENCHMARK.md`、`CLOSED-LOOP.md`、`HISTORY.md`、`capability-matrix.md`、`M4-plan.md`、`TASKS.md`、`UI-DESIGN.md`、`legacy-scripts/`、`upstream-patches/`）；`AGENTS.md`/`DESIGN.md`/`DEPLOYMENT.md`/`README*`；`systemd/sv.conf.example`（旧标定/常量来源）；`tests/bench/bench-ab-*.jsonl/.md` 与 `tests/shadow-summary.jsonl`（历史 bench/对拍记录，规模小、为历史时点）。

**sv-next 既有证据**：
- 文档：`docs/contract.md`、`docs/abi.md`、`docs/daemon.md`、`docs/cli.md`、`docs/gates.md`、`docs/test-report.md`、`docs/upstream.md`、`docs/authorization.md`。
- 证据目录：`ec/evidence/m0`–`m5`（历史）、`ec/evidence/m6`（49 文件，保持不动）；M0–M6 各阶段结果/waivers（M6-3 NOT MET、M6-4 PARTIAL、cold boot 时序 waiver 关闭等）。
- 代码/测试：当前 `kernel/panasonic-ec/`（M1–M3 阻断/安全机制）、`userspace/`（31 测试）、`tests/behavior/corpus.json`（39 cases）、`tests/m{1,2,3}`、`scripts/m{1,2,3,4}-offline-check.sh`。

### 6.2 限制（必须如实对待）

- **无 live A/B**：旧栈已卸载且保持不恢复，`acpi-call-dkms` 未重装，当前仅 `7.0.0-56-generic`（48 内核/headers 已 purge，无 48 备用）；无法在旧栈与 sv-next 上做同机实时 A/B 对照；本计划只做**弱基线**（静态旧测试/仿真/归档 + sv-next 既有证据）。
- **环境/架构差异**：旧证据多来自旧内核/旧架构（7 crate + `acpi_call` + root 执行器 + Python/Bash + `sv-tray`）与旧用户态内部协议；其 expected 含旧内部动作、文案、文件路径/状态发布协议，**不能直接作为新 ABI 验收**；只能作为行为意图/常量/向量来源，经重新映射到新 ABI 与安全边界后再用于测试。
- **无法证明实机等价**：弱基线不能证明温度/功耗/噪声/风扇行为与旧实现在真机上等价；需 P5 按授权真机验证；live A/B、内核升级/额外内核、恢复旧栈、重装 `acpi-call-dkms` 均需**单独授权**。
- 旧 bench/shadow 记录样本少、为历史时点、环境不可复现；旧 `GATES.md`/`ROADMAP.md` 自述为历史/阶段证据（部分常量为历史值）；以旧代码/`sv.conf.example`/`docs/contract.md §8` 为移植基线。
- 新模块 ABI 为 **P1 离线实现**（P0 冻结时 planned）；P5-1 已真机加载 `0.2.0` 模块并只读观察到新增属性默认值（`ownership=firmware`/`pl1=0`/`pl2=0`/`vendor_perf=off`/errors clean）；**P5-2 已真机验证受控写子集：MANAGED/FIRMWARE 权限与 handback、curve、手动 `_FSL`/释放/PL 不释放手动、PL 双值/`power1_cap` 兼容/安全非法拒绝、vendor on/off 交互/幂等/非法拒绝、显式 handback、计划 watchdog fail-safe、`CEFM`/`EPLE`/`PEN1`/`PEN2` 只读属性观测（实际值见 `docs/abi.md §11.5`）**；**P5-2 已获快速独立 verifier PASS（`f488fb1...`；初始 FAIL→VFIX→PASS 保留）**；**P5-3A 已执行并记录为 PARTIAL（s2idle suspend/resume/FIRMWARE hold/显式 SIGHUP 恢复通过、MANAGED `rmmod` 交还 PASS、RTC 自唤醒未确认/失败、P5-3A-2 时点 live PID 239680、执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL），见 `docs/abi.md §11.6`）**；**P5-4A 已真机验证回滚到旧 0.1.0-2 包（旧 ABI 无 `panasonic_pl1_w`/`pl2_w`/`vendor_perf`、doctor 11/11）并重装 0.2.0-1（P5-4A-1 时点 PID 261676；P5-4A-IR-2/P5-4B 时点 live 284949（P5-3B-2 后当前 live boot 702e5fdc/PID 875）、doctor 18/18）、已安装 CLI 临时文件迁移（默认值省略非忽略；`/etc/sv.conf` 不存在故真实迁移未验证；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 热负载致 thermal trip/safety-hold；IR-1 首轮恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束、IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围）），见 `docs/abi.md §11.7`**；**未验证**：真实 ACPI/EC 失败注入与 fail-safe（仅离线）、真机 PL `0`/`0xFF`/255 拒绝（仅离线，真机从未发送）、真实超温/临界注入、`pl_active` 直接读回（无 sysfs 属性）、reboot/cold boot（P5-3B 当时未验证；后续 2026-12-24 已只读验收，独立 L2 verifier 曾 FAIL（仅 B 原始证据事实标注 + D 文档/授权准确性；A/C/P5-3B-2 AC 在线冷启动部分 PASS；无系统/安全异常、无需回滚/真机操作），ERRATA `26ae3b6` 后经重新独立 L2 verifier 复核 PASS（`26ae3b6...`；仅限 ERRATA 更正后 P5-3B 记录：AC 在线冷启动 boot 702e5fdc/PID 875 通过；电池档冷启动策略值待补/AC↔电池实时边沿未观测；历史 FAIL 保留））、P5-4 其余（soak/负载等）与失败恢复/回退演练、真实 `/etc/sv.conf` 迁移；真机观测受无 RPM/`0x79` 不可读回限制（`CEFM`/`EPLE`/`PEN1`/`PEN2` 仅属性/AML 状态观测，不称 `0x79` 读回）；**M6-4 RTC 自唤醒 waiver 仍未关闭**；不宣称 P5-3/P5 全量通过或旧 waivers 关闭。

---

## 7. 869 测试分拣方法（旧测试资产处置规则）

- **总数约束**：逐条覆盖旧仓库 869 个 `#[test]`（`sv-core` 288、`sv` 254、`sv-client` 82、`sv-hw` 101、`sv-sim` 89、`sv-ipc` 8、`sv-tray` 47；合计 869），清单行数必须=869；不遗漏/不重复。
- **逐条清单字段**：
  - `crate` / `file` / `test_name`
  - `类别`：`KEEP` / `ADAPT` / `DROP` / `TBD`
  - `对应功能矩阵项`（上表 #）
  - `目标测试与去向`（新栈单测/契约测试/host 自检/静态检查/仿真场景/授权真机验收项；无对应则写明）
  - `理由`（行为保留/接口适配/架构内部件/待定）
- **分类规则**：
  - `KEEP`：锁行为/常量/安全不变量/状态机（如自动档、PL 包络、PI 公式、skin-trust 投票、vendor/staging、EPP/lever 映射、turbo guard、handback、配置校验、DMI 白名单、安全阈值等），在新栈有对应测试/验收项；
  - `ADAPT`：保留意图但换接口/存储/边界（如 engine 决策、CLI/doctor/菜单字段、旧 trace 重建、状态发布、模拟场景等），在新栈有对应测试/验收项；
  - `DROP`：**仅限架构内部件**——旧 IPC/`sv-ipc` 线缆、root `sv-hw` 执行器实现/计划器/socket、root shell 哨兵/`sv-epp.sh` 实现、`--python` 旧回滚实现、`sv-tray`；**不得删除行为断言**（行为断言必须改挂到 KEEP/ADAPT 的新栈测试）；
  - `TBD`：证据/映射暂不足，须在实现阶段关闭并说明去向；不得把行为断言留在 TBD 直接丢弃。
- **旧 trace/corpus expected**：只作参考/历史留档；含旧内部动作/文案/路径的期望不直接当新 ABI 验收；新栈以映射后的契约测试/场景/授权真机证据验收。
- **产出时机**：P0 文档轮已完成方法与规则；**详细 869 条清单在后续行为/用户态实现阶段（P2/P3，按对应阶段契约授权）产出**（新建清单文件由该阶段契约授权），并与功能对等矩阵逐项对应、可机检总数=869；不得为减测试删行为断言。

---

## 8. 过渡回退与包版本

- **过渡回退（保留不动；历史计划/P5-1 后状态）**：保留 `sv 0.1.0-2` deb（`ec/evidence/m6/m6b-sv_0.1.0-2_amd64.deb`）+ `panasonic-ec/0.1.0` DKMS 源/模块记录 + `ec/evidence/m6` 证据作为实现/升级期间与失败时的过渡回退（P5-1 已真机切换到 `sv 0.2.0-1`/`panasonic-ec/0.2.0`，旧 `/usr/src/panasonic-ec-0.1.0` 与 `/var/lib/dkms/panasonic-ec/0.1.0` 由 `preinst` 清理；**P5-4A 已真机正常回滚 `0.2.0-1`→`0.1.0-2`（旧栈 PID 259140、旧 0.1.0-2 ABI 无 `panasonic_pl1_w`/`pl2_w`/`vendor_perf`、doctor 11/11）并重装回 `0.2.0-1`（P5-4A-1 时点 PID 261676；P5-4A-IR-2/P5-4B 时点 live 284949（P5-3B-2 后当前 live boot 702e5fdc/PID 875）、doctor 18/18）；失败恢复/回退演练仍未验证**；回退步骤见 `docs/contract.md §9.5`）；旧栈（`/root/sv1/sv`）**不恢复**。任何实现/验证不得移除/破坏现有可回退包与证据（历史证据不改写）。
- **新包与版本（planned）**：
  - 包名保持 `sv`；新版本计划 `0.2.0-1`；DKMS 源计划 `panasonic-ec/0.2.0`；依赖保持 `systemd, dkms`（运行时无 Python/Bash/`acpi_call`）。
  - 实现阶段必须覆盖 `sv 0.1.0-2` → `sv 0.2.0-1`（`panasonic-ec/0.1.0` → `panasonic-ec/0.2.0`）升级/回退，并验证无重复/歧义模块：`dkms status` 单一版本/路径；`/lib/modules/<kver>/updates/dkms/` 无多版本并存；无静态 `extra/panasonic-ec.ko` 残留；加载模块与目标版本/vermagic 一致；回退后 `dkms status`/`modinfo`/服务健康恢复。
  - 打包实际构建/安装在 P4/P5 按契约授权执行；旧包/旧模块不删除（过渡回退），旧栈不恢复。
- **回滚方向**：先停服务/交还固件（若真机）→ 回退到保留的 `sv 0.1.0-2` + `panasonic-ec/0.1.0` → 清理新版本 DKMS 注册避免冲突 → 验证 `sv` 单写者/权限/健康；不涉及恢复旧 `sv` 栈。

---

## 9. 验证与门禁策略

| 层 | 内容 | 时机 | 通过标准 |
|---|---|---|---|
| 静态/安全红线 | 白名单 AML/命令/寄存器；无裸端口/任意 AML/`acpi_call`/`/proc/acpi/call`；无运行时 Python/Bash/第二写者；无新增放宽参数（仅 `heartbeat_timeout` 5–30）；PL 不写 0/0xFF、EPLT=0x0A、曲线 cool/quiet、`_FSL` 0/1..100；新属性权限 0664；udev 仅权限（EPP/no_turbo 无值写/脚本/服务）；`docs/abi.md` 已验证事实不改 | 每次代码/配置/打包提交 | 0 违规；检查器自检能失败；独立 verifier |
| 模块 host 自检 | 新属性解析/权限/未 MANAGED/非法值零写；PL 双值/兼容/序列/不释放 `_FSL`；vendor on/off/交互/失败注入/fail-safe/lifecycle；M1–M3 回归 | P1 起每次模块改动 | 全断言通过；覆盖 P0 契约 §4 |
| 用户态离线测试 | `cargo test`（含行为契约测试）、clippy `-D warnings`、fmt；配置/迁移/意图/CLI/doctor/菜单/mock sysfs | P2/P3 起每次提交 | 全绿；关键常量/行为逐项断言 |
| 语料/仿真 | 旧 trace/场景作参考重建 + 新场景（ownership/drift/suspend/dual-PL/vendor/EPP/PI/skin-trust）；diff 审阅记录 | 行为变更/阶段门禁 | 期望一致；有意差异有批准记录 |
| 文档真值/一致性 | 阈值/命令/ABI/计划/决策/历史指注一致；旧文档不改写；planned 不写成已实现 | 每次文档/实现提交 | 独立 verifier PASS |
| 真机（按授权） | 只读→受控写→故障→cold boot→soak→suspend/RTC→回滚；停止线与回滚步骤；证据落 `ec/evidence/p*`（仅授权阶段） | P5 及阶段契约授权窗口 | 每项通过或如实记未验证/waiver；无第二写者；fail-safe 验证；独立 verifier |
| 打包/升级/回退（按授权） | Deb/RPM/Arch 构建/安装/卸载；`0.1.0-2→0.2.0-1` 升级/回退；无重复模块 | P4/P5 授权 | 包内容/权限/DKMS/服务/回滚验证通过 |
| 保留 waivers | M6-3 满载 soak、M6-4 RTC 自唤醒、M3 G 跳过项、M2 carry-over/旧栈恢复、RPM/Arch、security 暴露项、PPD/真实电源状态、MOK/Secure Boot、`tests/m3/check_static.py` 弱检查等 | 全程 | 逐项如实保留/关闭，不宣称未验证项通过 |

- **独立 verifier**：每阶段/实现/真机/文档收口保留独立 verifier（L2），不得以 lead/executor 结论替代；证据纪律：原始命令/输出/未验证项如实记录，不伪造/不隐瞒。
- **行数目标只报告不硬拒**：计划目标/监控指标（例如内核 C 与用户态生产/测试行数随功能补齐增长只作报告与评审参考），非安全/验收硬门禁；不得为压行数删功能或降低安全阈值/保护。
- **旧门禁/waivers**：旧仓库门禁不直接搬到新栈；新栈门禁在保留既有断言语义前提下扩展；旧 waivers 保留并按 P5 逐项处理。

---

## 10. 风险与缓解

| 风险 | 影响 | 缓解/兜底 |
|---|---|---|
| 新 ABI（PL 双值、vendor_perf）实现/固件行为与预期不符 | 功能失效或危险状态（0xFF/0 写） | P0 冻结精确属性/序列/值域；P1 host/静态/失败注入测试；不写 `Fsl(0)` 的 PL/off 序列与 fail-safe 断言；P5 受控真机观测（不声称读回）；失败回滚保留 `0.1.0-2`/旧模块 |
| vendor on 时退出/异常未离开 0xFF 或停在 FIRMWARE | 固件无限功耗/保护失效 | 所有退出/失败/心跳/临界/suspend/resume/reboot/rmmod 路径强制 `SEPL(1)`+`vendor_perf=off`；host 注错与静态检查；真机受控观测 `CEFM/EPLE`；任何路径不得固件停 0xFF 且 FIRMWARE |
| 连续 PI/skin-trust 移植偏差 | 噪声/温度退化/误触发 | 纯公式/状态机原样移植旧标定与向量；契约测试逐项对齐；内核临界保护独立第二层不放宽；P5 真机质量验证（不用于删功能） |
| 无 live A/B / 旧证据环境差异导致误判 | 高估等价性 | 明确弱基线限制；旧 trace/corpus 仅参考；真机分阶段验证与独立 verifier；live A/B 单独授权 |
| 旧栈不可用、仅 56 内核、无 48 备用 | 升级/内核问题回退受限 | 保留 `sv 0.1.0-2`+`panasonic-ec/0.1.0` 过渡回退；DKMS 升级/失败恢复/回退演练；不触碰当前内核/包，除非单独授权；失败保持安全固件并回退新包 |
| EPP/no_turbo 与 PPD/内核写者竞争 | 状态抖动 | daemon 经 udev 权限直接写 EPP/no_turbo；不写 `platform_profile`；PPD 只读；udev 仅权限规则；doctor 报告一致性 |
| `sv-ctl`/意图文件权限/兼容问题 | 普通用户无法控档 | 保留 `/var/lib/sv`/`sv-ctl` 语义；sysusers/tmpfiles/doctor/真机普通用户写测试；根因失败回退配置路径不提升权限 |
| 配置迁移丢设置/误解 | 用户设置丢失 | 全键映射/retired 告警/备份 `/etc/sv.conf.bak`/`--dry-run`/不删旧文件；迁移测试 + 真机 |
| 旧包/新包并存或重复模块 | 加载歧义/回退失败 | 版本/包名/DKMS 源固定；postinst/prerm 幂等；升级/回退验证 `dkms status` 单一与模块路径；保留旧包直到通过 |
| 功能补齐导致范围/行数膨胀 | 工期/维护压力 | 仅 `sv-tray` 不保留；模型/控制器按阶段复用纯逻辑；行数仅报告不硬拒，禁止为压行走删功能/降安全 |
| 测试分拣漏行为 | 回归漏检 | 869 逐条清单字段/总数=869；DROP 仅架构内部件；行为断言必须 KEEP/ADAPT 到新栈测试；旧 trace 映射审阅 |
| 真机验证触发停止线/异常 | 热风险/中断 | 沿用旧/新安全停止线；不加热/不改阈值/不硬撑；授权契约与回滚步骤；失败如实报告并保持安全固件 |

---

## 11. 授权边界

- **当前流程（2026-12-23）**：P0 文档轮已完成；`tasks/TASKS.md` 由 lead 维护 P0/P1 契约/状态；实现阶段（executor）不直接修改其内容，仅按契约原样纳入提交。P1 为受控 ABI 离线实现（纯离线，不真机加载/写入/部署）。本计划 §11 保留后续阶段授权边界说明，不覆盖当前契约授权。
- 后续实现（P1–P5）必须按阶段契约/授权推进：模块新 ABI 实现与离线验证、用户态功能、系统/打包改动、真机加载/写 EC/部署/回滚、证据创建按对应阶段契约与 `docs/authorization.md` 执行；长期授权须结合契约与安全边界使用，且不覆盖各阶段明确禁止操作。
- **单独授权事项**：live A/B、内核升级/额外内核安装、恢复旧栈、重装 `acpi-call-dkms`、卸载当前实测栈、修改 `/root/sv1/**` 之外的系统状态；未经单独授权不做。
- 全程保留：单一 EC 写者、先读后写、fail-safe、DMI `CFSV1*` fail-closed、PL 3..20/EPLT 0x0A/拒绝 0/0xFF、曲线 cool/quiet、`_FSL` 0/1..100、临界保护 skin≥43/VR≥52/die≥90×3/1 s、不做多机型/不写 `platform_profile`/不伪造 RPM、L2 独立 verifier 与证据纪律。

---

## 12. 未决项

- **预计无真实阻塞项**。用户决策 1–5 已明确，P0 契约已冻结 planned ABI 名称/语义/序列与验收规则；实现阶段按阶段契约推进，无需再询问是否保留旧功能/是否用 sv-next 主体/是否 live A/B（均已有明确结论）。
- 后续仅存在按阶段验证/授权的事项（P5 真机分阶段、live A/B 单独授权、内核升级/额外内核单独授权、恢复旧栈/重装 `acpi-call-dkms` 单独授权），不构成本计划阻塞。

---

## 13. 来源索引

- 决策与契约：`docs/decisions/2026-12-23-sv-next-refactor.md`、`tasks/TASKS.md` P0 契约、`docs/authorization.md`。
- 当前已验 ABI/契约/门禁：`docs/abi.md`（不改）、`docs/contract.md`、`docs/gates.md`、`docs/test-report.md`、`docs/daemon.md`、`docs/cli.md`、`docs/upstream.md`。
- 旧只读仓库 `/root/sv1/sv`（`4b517f6f6940b42837d98bcc883149b852dac50e`）：`docs/{sv-spec,FINDINGS,GATES,ROADMAP,OWNERSHIP,SKIN-THERMAL,GLOSSARY,PLATFORMS}.md`、`docs/archive/`、`systemd/sv.conf.example`、`crates/sv-hw/src/platform.rs`、`crates/sv-core/src/{governor,fan,pl,curve,skin_trust,turbo_guard,policy_state,vendor,engine,policy}.rs`、`crates/sv-sim/{traces,scenarios}`、`crates/sv/src/{cli,menu,doctor,follow}.rs`、`crates/sv-tray`、`tests/bench`、`tests/shadow-summary.jsonl`。
- 当前代码/证据（只读参考）：`kernel/panasonic-ec/`、`userspace/`、`systemd/`、`packaging/`、`tests/`、`scripts/`、`ec/evidence/m0..m6`。

---

## 附录 A：旧控制常量速查（移植基线；来源见列）

| 类别 | 常量/值（旧实现，来源 `docs/contract.md §8`、旧 `systemd/sv.conf.example`、旧代码） |
|---|---|
| 节拍/超时 | tick 5 s；`gap_reset=30`；`bootstrap_at=45,180`；`reassert_cool=300`；`reassert_quiet=1800`；`RETRY_BACKOFF_S=60`；`HEARTBEAT_STALE_S=150`；`GRACE_S=90`；`FAN_SOURCE_MAX_AGE_S=180`；`AUTO_TIER_MAX_AGE_S=180`；`FAN_SOURCE_REFRESH_S=60`；短挂起判据 BOOTTIME−MONOTONIC >3 s |
| 自动档 | `AUTO_ENTRY_S=10`、`AUTO_EXIT_S=60`、`AUTO_MIN_UP_S=5`、`AUTO_MIN_DOWN_S=60`；每核 busy >50%、`busy_cores==ncpu`；电池/缺遥测/`mode=system`/传感器丢失保持；电池强制 power-saver；AC unknown=battery |
| PL | 包络 10/17/20 W；`applied_pl_limits`: PL1=min(w,17)、PL2=w（10/10、17/17、17/20）；`BATTERY_PL_CAP_W=10`；`PL_FLOOR_W=3`；`PL_CONTINUOUS_CEILING_W=17`；步进 20 s、升档 60 s（VR≤43 快升 20 s）；`PL_ROOM_HYST_C=2`；`PL_DUTY_STABLE_PCT=2`；VR 50/47/52；die 88/85/92；皮肤背板 43 → −3 W |
| 曲线 | `skin_gate_c=42`、`hyst=3`（释放 39）、die reflex 92；缺皮肤→cool；字节 cool 0x00/quiet 0x05 |
| PI 风扇 | `fan_target_c=34`、perf/balanced=28、idle=34；deadband=1；Kp=6；Ki=20 centi；bleed=500 centi；rate=5；die target 88/scale 5；idle gate 7/10 W、dwell 30/5 s、kick 30%；boot grace 60 s（idle dwell 5 s）；硬线 skin 43/die 92 → 100%；缺皮肤 100%；拒绝退避 60 s、3 次回退 cool；duty 0=释放 |
| 操作阈值/安全 | `_FSL` 0..100；`SEFM`/`SEPL`；EC path `\_SB.PC00.LPCB.EC0`；`TFN1._FSL`；命令 0xB5；PL 寄存器 0xCA/0xCB；`EPLT=0x0A`；曲线 0x79；覆盖 0x77；DMI `CFSV1*`；新内核临界保护 skin≥43/VR≥52/die≥90 ×3/1 s（不放宽） |
| turbo guard | deny skin 43/VR 52/die 85；allow 40/48/78；recover 30 s；refresh 5 s；max age 15 s；无 EC 写者时 die-only 85/78；非热 deny 即时 |
| EPP/lever | `epp_for`：`mode=system`→`balance_performance`，`sv`+AC 按 tier `performance`/`balance_performance`/`power`（power-saver→`power`）；电池/未知→`power`；turbo auto：AC balanced/performance 开，power-saver 关；电池关（手动 tier 可例外）；不写 `platform_profile` |
| 旧文件/路径（参考） | `/etc/sv.conf`；`/var/lib/sv/{tier,mode,turbo}`；`/var/lib/sv` 意图文件保留；旧 `/run/sv/control.sock`、`/run/sv-sentinel/*`、`/run/sv/executor.lock`、`/run/sv-platform/platform`、`/proc/acpi/call` 为旧架构内部件（不迁移） |

> 注：旧 `model.rs` 注释曾写“balanced 15 W”，实际代码 `pl_envelope_w()` 为 17 W（`governor.rs` 常量/测试为准）；本计划以代码实际值为移植基线，不照抄过时注释。

## 附录 B：旧来源 → sv-next 计划落点（参考映射）

| 旧来源（只读） | 行为/资产 | sv-next 落点（计划） |
|---|---|---|
| `crates/sv-hw/src/platform.rs` | 白名单 AML 动作/序列、DMI `CFSV1*`、PL 序列/EPLT | 模块内部已有同序列；P1 扩展双值/受控 vendor 序列（host/静态断言） |
| `crates/sv-core/src/{governor,fan,pl,curve,skin_trust,turbo_guard,policy_state,vendor,engine,policy}.rs` | 控制律/状态机/映射/投票/重断言 | `userspace/` 纯逻辑/状态机扩展（P2），保持现有安全 gate/ownership 边界 |
| `crates/sv/src/{cli,menu,doctor,follow,service}.rs`、`sv-client/src/present.rs` | 用户命令面/菜单/doctor/overview | `userspace/` CLI/菜单/doctor 扩展（P3；不做托盘） |
| `systemd/sv.conf.example`、旧 `config.rs`/`ini.rs` | 标定/配置键/旧 INI | 常量基线；`/etc/sv/config.toml` + `/etc/sv.conf` 迁移（P2/P4） |
| `systemd/`、`debian/`、`packaging/`、部署/回滚脚本 | 交付形态与打包经验 | 新 `systemd/`/`packaging/`（DKMS-only；P4，Deb/RPM/Arch 实际验证） |
| `crates/sv-sim/{traces,scenarios}`、旧测试/`tests/bench`/`shadow-summary` | 行为证据/参考向量 | 参考/重建为契约测试/场景（P2/P5）；不直接当新 ABI 验收 |
| `crates/sv-tray` | 托盘 | **不保留**（唯一不保留项；归档只读历史） |
| `sentinel/`、`scripts/sv-epp.sh`、`sv-api`/`sv-ipc`/`sv-hw` 执行器、`--python` | 旧架构内部件 | 不迁移；安全由模块 + daemon + systemd 承担；EPP/no_turbo 由 daemon 经 udev 权限写 |

---

*文档完（2026-12-23 重写；计划未实施）。后续阶段须独立契约/授权；本轮仅文档/决策/契约与最小 superseded 指注。*
