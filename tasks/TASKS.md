# sv-next 任务账本 — M2/M3 历史 / M4 用户态守护、CLI 与打包（离线实现）

> 持久化时间：2026-12-23（lead）；长期授权单一来源：`/root/sv-next/docs/authorization.md`
> M2 收口状态（历史）：**M2-0 旧栈清理/卸载完成；M2-1/M2-2/M2-3 完成并经独立 verifier 快速复核 PASS（接受 `86cf40f` + `d3dd9ac` + `40a85b0`）；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过（证据 `ec/evidence/m2/real-write-*.txt`）；M2-4B 文档收口已提交（`35c737c`），README/`docs/authorization.md §5` 状态一致性补齐随 M2-4C 提交（`4bcd49e`）；M2-5 纯文档/临时清理同步；M2 完整门禁仍未全关（旧栈恢复演练按契约默认不恢复、未执行；suspend/resume 归 M3 未执行；其余 M2 硬件验证项未验证），不标 M2 全量通过/完成；当时 M3–M5 未执行（当前状态见下；M4–M5 未执行）**
> M3 当前状态：**M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`）；M3-3 真机前文档澄清已提交（`046c15b`）；M3-4 真机低风险子集 A/B/C/E/F 已执行并通过（证据 `ec/evidence/m3/real-*.txt`），G 项（suspend/resume、真机 AML 失败注入、真实超温、reboot/shutdown notifier）`SKIPPED` 并保留未验证；M3-5 文档残留修正已获独立 verifier 快速复核 PASS（接受 `044cc85`）；仍不标 M3 完整通过/完成（G 项未验证；M2 carry-over 保留）；M5 文档收尾已完成（见下）**
> M4 当前状态：**M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机证据/当前活机状态 PASS），M4 里程碑按“通过 + 明确保留以下 waiver/carry-over（逐项不宣称已通过）”收口**：提交链 M4-0 `a02aac0`、M4-1 `75ff9e2`、M4-2 `cc829b0`、M4-2b `1a46508`、M4-3 `54d006b`、M4-4 `519bf23`、M4-4b `980585e`、M4-5 `7e2e076`、M4-5b `a141b1f`、M4-6C `26067bc`、M4-6D `fb6c934`、M4-6E `916ff70`；**保留 waiver/carry-over**：cold boot/重启后 udev/no_turbo 时序；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、真机 AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over 与旧栈恢复演练 waiver（旧栈未恢复）；RPM/Arch 仅静态检查未实际构建；security 报告暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。当前新 `sv` 栈 enabled+active、managed/heartbeat1/errors clean/doctor healthy，旧 `sv` 栈卸载/备份未改/未恢复；M2/M3 仍未完整通过（waivers 未验证）；M5 文档收尾已提交待最终 verifier 快速复核（见下）**
> M5 当前状态（收尾）：**M5 纯文档/报告交付完成——新增 `docs/upstream.md`（上游内核补丁通道/提交清单/未决缺口；未实际发送 upstream/无账号流程执行）与 `docs/test-report.md`（CFSV1-2/7.0.0-48-generic M1–M4 真机测试报告，仅引用既有证据）；可选 `sv-tray` 决定 defer/not implemented（可选非核心、避免新增 GUI 依赖/安全面）；M4 最终收口文档同步完成；证据 `ec/evidence/m5/m5-completion.txt`；**M4 收口 waivers 与 M3 G/M2 carry-over 全部保留，不宣称通过；待最终 verifier 快速复核**；未改代码/系统/旧仓库/历史证据**
> M2/M3 显式 carry-over/waiver（进入 M4，不宣称已通过）：M3 跳过/未验证项（真机 suspend/resume、真机 AML 失败注入、真实超温、reboot/shutdown notifier）保留为风险；M2 carry-over（旧栈恢复演练→M4 部署/回滚阶段、其余 M2 硬件验证项）保留；`tests/m3/check_static.py` 弱检查已记录留后续；上述不阻塞 M4 离线实现，但**禁止标 M2/M3 完整通过**。
> M2 carry-over（不改写历史）：旧栈恢复演练 carry-over 到 M4 回滚/soak 演练；suspend/resume 验证归 M3（本轮仅离线自检，真机未执行）；其余 M2 硬件验证项（EPLT、0x79 不可读回、曲线 0x02 S0i3/0x0D+、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）作为 carry-over 风险保留；不将 M2 标为全量通过，不宣称未验证项已通过。
> 基线 commit：`de625bf67be18205e63ba5dd1443e26b7da9085c`（M2-1 基线）；M2-1 最终：`86cf40fb2165b4ca1f8df1a5760a2132e1b068db`；M2-4A 测试基线：`40a85b08881800e8daf7b99672e9491238bf143c`；M3 基线：`946aca4435e74c83bfef4248446e47a35d7480e4`；M3-5/M4 基线：`044cc85476f1e1a52068d89cd3bf4258a24db831`
> M2-4A 摘要：模块 sha256=`12702a9ce2c4292646b9c9fdfc434aa02a1bf1784470b47c662e6bd6943173da`；锁定默认无写属性只读正常、解锁 takeover/曲线/pwm/_FSL/PL 10/5/20W（EPLT=0x0A、override 保留、RAPL 9.962/4.963/14.670W，20W 偏低但在容差内）/非法值零写/auto+handback（RAPL 9.964W）/rmmod 交还（RAPL 9.962W）均通过；errors 全程 0/0、dmesg 无错、最高温度 skin 21150/VR 26750/die 39000 m°C；未触发 fail-safe；旧栈恢复演练未执行；无 M3/suspend-resume；详见 `docs/gates.md` M2-4A–C 与 `real-write-summary.txt`。
> M1 已完成且不返工；M1 结论仅覆盖 M1 模块只读行为。

## 本轮（M4 用户态守护、CLI 与打包离线实现）契约

> 持久化：2026-12-23（lead）；基线 commit `044cc85476f1e1a52068d89cd3bf4258a24db831`；授权唯一来源 `docs/authorization.md` 长期全权（本轮**纯离线**；不安装/启停服务或包、不改系统账号/组/配置、不安装 udev 规则、不加载模块、不写 EC/ACPI/AML、不运行 daemon、不改旧仓库/design.md/.opencode/.gitignore；真机部署/安装/soak 待独立 verifier 复核后另行安排）。

### 1. 范围、waiver 与红线

- **M4 范围**：单 crate Rust（`userspace/`：lib + `sv` 二进制，无自定义 socket/IPC，无 `sv-tray`（留 M5））；纯策略状态机、TOML 配置（`/etc/sv/config.toml` 唯一来源）、sysfs 后端与 mock、非特权 daemon（`sv daemon`；显式 MANAGED + 每秒 heartbeat；SIGHUP 重读并重新声明 MANAGED；退出/错误交还 firmware；状态原子写 `/run/sv/state.json`）、CLI 最小面（`status`、`tier`、`fan`、`pl`、`turbo`、`firmware`、`doctor`、`--dry-run`、`--json`）、systemd unit/sysusers/tmpfiles/modules-load/udev 规则（仅组授权、不写 EC）、deb/rpm/arch/DKMS 打包文件与可构建 `.deb`（rpmbuild/makepkg 不存在则如实记录不伪造）、离线测试/门禁/证据/文档。
- **预算/依赖**：Rust 生产代码（`userspace/src/**/*.rs`）≤2500 行，含测试（+ `userspace/tests/**/*.rs`）≤6000 行；**不新增网络/crate 依赖，crate 仅用 std**（缓存 serde 版本 yanked 且离线不可解析；避免依赖/装包）；运行时只依赖 systemd，无 Python/Bash 运行时；不携带 scripts/tests/evidence 进安装包。
- **显式 carry-over/waiver**：不阻塞 M4 离线实现，但禁止标 M2/M3 完整通过——M3 跳过/未验证项（真机 suspend/resume、真机 AML 失败注入、真实超温、reboot/shutdown notifier）保留；M2 carry-over（旧栈恢复演练→M4 部署/回滚阶段、其余 M2 硬件验证项）保留；`tests/m3/check_static.py` 弱检查留下轮。
- **红线**：不改 `kernel/panasonic-ec/{*.c,*.h}`、`kernel/*` 代码、`design.md`、`.opencode/**`、`.gitignore`、旧仓库、历史证据；不改系统 `/etc`/`/var`/`/run`/账号/组/服务/udev/包；不加载模块/不写 EC/ACPI/AML；不运行 daemon；不安装工具/依赖；不 force push/amend/rewrite；不得引入已丢弃的 PI 风扇/skin trust/vendor 0xFF/EPP/platform_profile 管理/旧 shell 哨兵；不伪造 RPM/tach、不写 `platform_profile`、不建自定义 socket。

### 2. M4 ABI/行为定稿（实现与文档一致）

- **配置** `/etc/sv/config.toml`（root 所有 0644，daemon 只读；TOML 唯一来源；非法/未知/retired key fail-safe）：`[sv] version=1`、`firmware_handback=false`；`[governor] tier="auto"|"power-saver"|"balanced"|"performance"`；`[fan] mode="auto"|"quiet"|"cool"|"percent"` + 仅 percent 模式 `percent=1..100`；`[pl] mode="auto"|"manual"` + 仅 manual 模式 `watts=3..20`（拒绝 0/0xFF/越界/非整数）；`[turbo] mode="auto"|"on"|"off"`。缺省值见 `systemd/config.toml` 示例；写命令原子改写配置（同目录临时文件+rename）并（非 dry-run）调用 `systemctl reload sv`；测试用 `--dry-run`/库函数不触碰系统。
- **策略/行为基线**（M0 decisions/§B.1 适配，不发明硬件新阈值）：自动档 10/60/5/60 s、all cores >50% busy（busy_cores==ncpu）、battery/mode=system/sensor_loss/manual/missing hold；电池强制 power-saver + 10 W cap；AC unknown→battery；手动 tier/fan/PL/turbo 优先；缺遥测/缺 skin fail-safe（cool）；曲线 cool/quiet 的 skin gate 42/hyst3、die reflex 92（kernel 独立临界 43/52/90 仍由模块负责）；PL 单值 [3,20] 整数，tier envelope 10/17/20，电池 min(…,10)，拒绝 0/0xFF/越界；turbo 热保护（allow 78/40/48、deny 85/43/52、恢复 30 s、非热拒绝立即清除）并写 `intel_pstate/no_turbo`；PPD 仅检测报告（`/run/power-profiles-daemon.pid` 或 `/sys/firmware/acpi/platform_profile` 存在即报告可能受管，不抢所有权，不写 EPP/platform_profile）；外部漂移（ownership=firmware/错误曲线/PL）检测并重声明/重施策略，失败退避记录。
- **daemon**：服务以 `User=sv Group=sv` 非特权运行；`sv daemon` 读配置→若 handback=false 写 `ownership=managed`+立即 heartbeat，每秒 heartbeat=1；按策略写 `panasonic_curve`/`pwm1_enable=1`+`pwm1=N`/`pwm1=0` release/`power1_cap=W*1e6`/`no_turbo`；每 tick 读 sysfs/thermal/RAPL/power_supply 更新状态；SIGHUP 重读配置并重声明 MANAGED（或 handback=true 交还）；SIGTERM/SIGINT/退出写 `ownership=firmware` 并清状态；非法配置/错误 fail-safe（不写 EC，写 state error；重载非法时先 best-effort handback firmware 并等待合法 SIGHUP）；状态原子写 `/run/sv/state.json`（schema_version=1；无恒 null 遗留字段），读命令离线可读；无自定义 socket。
- **CLI**：`sv status|tier|fan|pl|turbo|firmware|doctor [args] [--dry-run] [--json]`；写命令改配置原子写+reload；`fan auto|quiet|cool|percent N`、`pl auto|N`、`firmware on|off`（on=交还固件 handback=true；off=收回 handback=false）、`tier auto|power-saver|balanced|performance`、`turbo auto|on|off`；read commands 读 sysfs/state，无 daemon 也可用；JSON 成功/失败形状版本化（`{"schema_version":1,"ok":true,"command":...,"data":...}` / `{"schema_version":1,"ok":false,"command":...,"error":{"code":...,"message":...}}`）；稳定退出码（0 ok、1 doctor unhealthy/runtime unhealthy、2 invalid usage/config、3 I/O/runtime failure）；错误信息清晰；不输出恒 null 字段。
- **systemd/udev/打包**：`systemd/sv.service`（非特权 hardening；`ProtectSystem=strict` + `ReadWritePaths=/run/sv`（sysfs 仍可写；不能启用 ProtectKernelTunables 否则无法写 sysfs）；`NoNewPrivileges=yes`、`CapabilityBoundingSet=`、`PrivateTmp=yes`、`ProtectHome=yes`、`ProtectKernelModules=yes`、`ProtectControlGroups=yes`、`RestrictNamespaces=yes`、`LockPersonality=yes`、`MemoryDenyWriteExecute=yes`、`RestrictSUIDSGID=yes`、`RestrictRealtime=yes`、`SystemCallArchitectures=native` 等合理项；`After=systemd-modules-load.service systemd-sysusers.service systemd-tmpfiles-setup.service`、`ConditionPathExists=/sys/devices/panasonic_ec`、`ExecStart=/usr/bin/sv daemon`、`Restart=on-failure`）；`systemd/sv.sysusers.conf` 创建 `sv` 用户/组；`systemd/sv.tmpfiles.conf` 创建 `/run/sv 0755 sv sv`、`/etc/sv 0755 root root`（仅文件不执行）；`systemd/modules-load.d/panasonic-ec.conf`（实际文件名为产物 stem `panasonic-ec`，不是 `panasonic_ec`）；`systemd/70-panasonic-ec.rules` 保持 hwmon 仅 `chgrp -R sv /sys%p` 规则；为 `intel_pstate/no_turbo` 增加仅权限授权规则（该 sysfs 默认 0644 root:root，故采用 `chgrp sv` + `chmod 0664`，不写 `no_turbo` 值/不调用脚本/不启服务/不写 EC，`udevadm verify`；真机启动时序与组写权限未验证）；`systemd/config.toml` 示例；`packaging/{deb,rpm,arch,dkms}` 配置/脚本，deb 可在临时目录构建并校验内容，rpmbuild/makepkg 缺失如实记录不伪造；包内容仅模块（prebuilt + DKMS 源）、`sv` 二进制、systemd/udev/sysusers/tmpfiles/modules-load/config 示例/文档，不含 scripts/tests/evidence。
- **测试/门禁/证据**：`cargo test --offline`、`cargo clippy --offline --all-targets -- -D warnings`、`cargo build --offline --release`；`scripts/m4-offline-check.sh` 纯离线（允许 cargo/gcc/make/udevadm verify/systemd-analyze verify/modinfo/dpkg-deb/临时目录/只读；禁止 install/enable/start/stop/daemon-reload/udevadm control/trigger/写系统路径/insmod/modprobe/rmmod/sudo/ACPI/EC/acpi_call/包安装/网络）；证据 `/root/sv-next/ec/evidence/m4/`（env、test/clippy/build、line-budget、static checks、udev/systemd verify、packaging/tools、sha256、m4-offline-check.log、m3-regression、git-check）；不改历史证据。
- **文档**：`docs/daemon.md`（配置 schema/daemon 行为/状态 JSON/安全边界/PPD 报告）、`docs/cli.md`（命令/退出码/JSON/dry-run/配置写流程）、`docs/gates.md` M4 状态（离线实现完成待真机、证据索引、未验证/carry-over、M4 真机部署/回滚/soak 方案未执行）、`docs/abi.md` 注记模块 ABI 未变、`docs/contract.md §9.2` M4 离线行/真机未执行、`docs/authorization.md §5` 状态、根 `README.md` 顶层指南（如需）；不改 M2/M3 历史事实。
- **M4 真机部署/回滚/soak 方案（仅文档，不执行）**：安装 deb/DKMS、mkdir/config/sysusers/tmpfiles/udev reload、模块加载、enable/start `sv.service`、状态/权限/无 EPP/platform_profile 写验证、soak（含 long-run/故障演练）、`systemd-analyze security` 检查、旧栈恢复演练 carry-over（旧栈仍卸载/备份保留，恢复需单独授权+单一写者+回滚）；回滚：stop sv → handback firmware（ownership=firmware/rmmod 交还）→ disable/remove unit/udev/tmpfiles/sysusers → remove package/module → 恢复配置；不恢复旧栈、不改系统配置于本轮；标注需独立 verifier 与当前未执行。
- **提交/推送**：按逻辑点独立可回溯 commit（M4-0 文档 minor；M4-1 代码/测试；M4-2 打包/systemd；M4-3 docs/evidence/最终；不 amend/不改历史）；仅允许路径；`git diff --check`、工作树干净；非 force push `origin master` 并核对远端 SHA；若工具/预算/依赖阻塞先停止报告，不绕过/不装依赖/不虚报。

### 1.1 M4-5 verifier FAIL 后修复（已完成提交 `7e2e076`，已获离线/可部署性 verifier PASS 接受 `7e2e076`+`a141b1f`）
- **结论来源**：M4 离线独立 verifier 初核 FAIL（提交范围/预算/离线测试/打包基础通过；阻塞/安全缺口）。
- **修复范围**：`systemd/sv.service` 增加 `ExecReload=/bin/kill -HUP $MAINPID` 与 `RestartPreventExitStatus=2`；daemon 在接管/重声明/显式 SIGHUP 前读取并核验 kernel `panasonic_errors`（acpi_errors/invalid_temp/watchdog_timeouts/thermal_trips/die_source/last_reason）与温度安全，thermal/watchdog/acpi_fail/suspend/resume/reboot 等交还保持 FIRMWARE、不自动重施控制/不振荡，显式 SIGHUP 仅在错误可读且温度安全时确认并重新 MANAGED（历史计数保留、doctor 不健康）；`Daemon::start` 不健康状态保持 FIRMWARE，`firmware_handback` 已 FIRMWARE 避免不必要写入；`shutdown` 保留首个错误原因；doctor 健康检查加入 watchdog_timeouts/thermal_trips/die_source/last_reason（区分正常 none/exit/resume/suspend/reboot 与 thermal/watchdog/acpi_fail）；auto PL 模式接入动态 `pl_envelope_step`/`pl_skin_backstop`（固定 manual PL 保持人工上限；步进/上升间隔/滞回按既有旧阈值，失败零写），补测试；`m4-offline-check.sh` 模块 sha 门禁改为路径无关（校验内核源码哈希/构建/modinfo；仅 in-place `/root/sv-next` 核对 `6bcea743...`，deb 校验与当前构建模块一致；`/tmp` `git archive` 干净副本运行必须 exit0 末行 `M4 OFFLINE CHECK: OK`）；udev `no_turbo` 权限规则覆盖 cpu add/change（无值写/脚本/服务/EC），真机部署 precheck 必须 `stat`/`getfacl`/`sv` 组写测试，写失败 fail-safe 交还/退出报告不循环；deb postinst/postrm 对 udevadm/depmod/systemctl/sysusers/tmpfiles 等工具缺失/失败不得吞错，补 purge/卸载清理用户/组、/etc/sv（尊重 conffile）、/run/sv、unit/udev/模块步骤与 precheck 文档，RPM/Arch 静态同步；更新 daemon/CLI/README/gates/contract §9.2/abi/authorization/tasks。
- **红线**：纯离线；不安装/启停服务、不装 udev/包、不建账号/组、不改系统/旧仓库、不加载模块、不写 EC/ACPI/AML、不改历史证据、不改内核代码/ABI/模块（sha 保持 `6bcea743...`）；不新增依赖/后门/脚本运行时；生产 Rust ≤2500、含测试 ≤6000；证据写新文件 `ec/evidence/m4/m4-5-*`；完成后独立 commit、非 force 推 `origin master` 并核对远端 SHA；待 verifier 复核，真机验收仍前置。

### 1.2 M4-6A/6B 真机部署、soak、回滚、重装（最终独立 verifier PASS 接受 `916ff70`/M4-6E 文档收口；M4 按通过+waivers 收口；当前新栈运行）
- **授权/边界**：按 `docs/authorization.md` 长期全权执行；新栈安装/`sv` 用户组/udev/模块/服务/CLI/故障演练/soak/回滚/重装；旧 `sv` 保持卸载/备份不改、不恢复；不恢复旧栈、不改旧仓库/代码/内核/历史证据/旧 deb；禁止 suspend/resume/reboot/shutdown 真机、acpi_call/裸 EC/任意 AML、PL 0x00/0xFF、人为加热。
- **M4-6A 实际**：precheck（DMI `CFSV1-2`、内核 `7.0.0-48-generic`、systemd 基线 degraded、旧栈/备份 manifest OK）；构建 `m4-6-sv_0.1.0-1_amd64.deb` sha=`dfb77afa72bedef41eb5c8765672e83275431a684561ad5fbe42e55159557ea3`（旧 deb 哈希未变），`Depends: systemd`/13 payload/module sha `6bcea743...`；`dpkg -i` exit0 后 postinst 未启动/未加载；`sv` UID/GID 974、`/run/sv` 0755 sv:sv、config 0644 root:root；udev reload/cpu trigger/modprobe 后 hwmon8 默认 firmware/errors clean、hwmon 写 0664 root:sv/读 0444、`no_turbo` 0664 root:sv 且 sv 写 access 测试通过；服务 active+enabled、MainPID `sv:sv` 无 CAP、managed/heartbeat1/errors 0/0/0/0/die ok/none、doctor healthy、`systemd-analyze security` 3.9 OK（ProtectKernelTunables 设计未启等暴露项记录）；CLI dry-run/非法零写/合法 `tier balanced` reload 再 `tier auto` 恢复一致；故障演练：非法配置 SIGHUP fail-safe 恢复、stop/start 交还恢复、SIGKILL 约 6s clean 重启（未触发 watchdog）、SIGSTOP 15–16s watchdog 交还 firmware + 安全 gate 不自动抢回 + 显式 SIGHUP 恢复 + doctor 按语义 unhealthy + 模块重载清零；详见 `m4-6-*` 证据。
- **M4-6B 实际**：soak **1994s（33.2min）/384 样本/0 alert**，MainPID 436592 恒定/NRestarts 0、managed/heartbeat1/errors 全程 0、temps/RAPL Δ=3,383,753,240 µJ、RSS 2908kB/CPU 0.5% 恒定、无 journal/dmesg 新错误；回滚 `disable --now`→firmware/stopped→`rmmod panasonic_ec`→`dpkg --purge sv` 全清理（无包/user/group/`/run/sv`/`/etc/sv`/unit/udev/module/DKMS，旧 backup/旧仓库/旧 deb 未变）；同一新 deb 重装成功、权限/服务恢复 managed/errors clean、doctor exit0；最终短观察 **184s/36 样本** 正常，当前新栈 enabled+active、MainPID 440540 `sv:sv` 无 CAP、managed/heartbeat1/errors clean、config 默认 0644 sha `c2b9c0b1...`；详见 `m4-6-soak.txt`/`rollback`/`reinstall`/`post-reinstall` 等。
- **未验证/残余（M4 收口 waivers/carry-over，逐项不宣称通过）**：M4 最终独立 verifier PASS（接受 `916ff70`/M4-6E 文档收口；M4-6 真机/代码/证据/活机状态 PASS）；保留 waiver/carry-over：cold boot/重启后 udev/no_turbo 时序；真实高负载/长时热 soak；M3 G 跳过项（真机 suspend/resume、真机 AML 注入、真实超温、reboot/shutdown notifier）；M2 carry-over/旧栈恢复 waiver（旧栈未恢复）；RPM/Arch 仅静态检查；security 暴露项（ProtectKernelTunables 按设计未启用等）；PPD/真实电源状态未验证；`tests/m3/check_static.py` 弱检查；其余 M2 硬件验证项。M5 文档收尾见下。
- **M4-6D 已执行（历史时点；文档/清理提交 `fb6c934` 已推送；快速复核残留已由 M4-6E 修复）**：更新过期状态页与索引、清理 `/tmp/__pycache__/m4-6-soak*` 1 个与 `/tmp/sv-io-test-*` 19 个；verifier 快速复核仅指出 `docs/daemon.md` H1 过期、`docs/authorization.md` M4-6A/6B 历史快照“待 verifier”与当前 PASS 矛盾、`tasks` M4-6D 待执行标注及若干时点/推送措辞；无代码/功能/证据/活机缺陷。
- **M4-6E 文档收口（已提交 `916ff70` 并推送；最终 verifier PASS 接受 `916ff70`/M4-6E 文档收口）**：修复上述 2 处残留与历史/当前/推送时点措辞；证据 `m4-6e-doc-fix.txt`；保留全部 waivers/carry-over；M4 里程碑按通过+明确保留 waivers 收口，不把 waivers 写成通过。

### 1.3 M5 收尾（纯文档/报告与可选托盘决策；待最终 verifier 快速复核）
- **范围/边界**：按长期授权，纯文档/证据；不改代码/测试/脚本/内核/打包/服务/系统/历史证据；不启停/重装/写 EC/加载模块/重启；当前新 `sv` 栈保持运行。
- **交付物**：新增 `docs/upstream.md`（内核补丁提交通道整理：out-of-tree `kernel/panasonic-ec` 结构/DKMS 过渡/M4 部署事实；`panasonic-laptop` 扩展 vs 新驱动选项与未决点；patch series/commit message/Signed-off-by/上游接口/测试报告/内核矩阵提交清单；已知缺口与未验证；明确未实际提交 upstream/无账号流程执行）；新增 `docs/test-report.md`（2026-12-23，CFSV1-2/7.0.0-48-generic，`sv 0.1.0-1`，M1/M2/M3/M4 实测摘要与既有证据路径，waivers/carry-over，未执行 suspend/reboot/AML 注入/真实超温/旧栈恢复）；可选 `sv-tray` 决定 **defer/not implemented**（理由：可选非核心、增加 GUI 依赖/安全面/维护；不声称交付）；M4 最终收口文档同步（`docs/gates.md`、`docs/daemon.md`、`docs/cli.md`、`docs/contract.md §9.2`、`docs/abi.md`、`docs/authorization.md §5`、`README.md`）；证据 `ec/evidence/m5/m5-completion.txt`。
- **未验证/残余**：M5 文档/报告待最终 verifier 快速复核；未实际发送 upstream patch/邮件/账号流程；未实现托盘；M4 收口 waivers（cold boot udev/no_turbo、高负载热 soak、M3 G、M2 carry-over/旧栈恢复、RPM/Arch 静态、security 暴露项、PPD/电源状态、check_static 弱检查等）与 M2/M3 未完整通过历史保留，不宣称通过。

## 本轮（M3 安全硬化离线实现）契约（历史快照）

> 历史说明：本节为 M3-3/M3-4 实际真机演练前的历史契约快照（当时状态）；当前结果见 §4/§5 与 `docs/gates.md`；M3-5 仅文档/任务修正，不改历史契约主体。
> 勘误（M3-5）：本节历史正文中“未显式 `MANAGED` 不写 EC”等绝对表述已按 M3-3/M3-5 澄清修正：默认加载本身零 EC 写；`ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC）；`managed` takeover 与 FIRMWARE 下 thermal 触发 handback 也会写 EC；thermal work 每秒 `EC50` 读；未 MANAGED 仅拒绝普通控制写（详见 `docs/abi.md §4`、`docs/gates.md` M3-3）。历史正文保留不改。

> 持久化：2026-12-23（lead）；基线 commit `946aca4435e74c83bfef4248446e47a35d7480e4`；授权唯一来源 `docs/authorization.md` 长期全权 + 预授权真机写 EC（本轮**仅离线**，不加载模块、不写 EC/ACPI/AML、不执行 suspend/resume 真机操作；真机演练方案返回后再执行）。

### 1. 范围、授权与 M2 carry-over

- **M3 范围**：心跳看门狗（默认 15 s，5–30 s 可配；越界拒绝/不得放宽；delayed work，不依赖用户态）；临界温度独立保护（1 s 采样；skin≥43°C、VR≥52°C、die≥90°C，连续 3 次触发；die 源缺失降级只读 EC skin+VR 并报告；模块始终启用）；suspend/resume、关机/重启、模块卸载恢复/交还；默认写路径可用（移除 M2 的 `allow_writes` 解锁参数，安全功能始终生效）；保留统一 mutex/白名单/钳位/零写拒绝/失败一次 best-effort 交还；无 M4 daemon/CLI/IPC/打包。
- **M2 carry-over 记录**：M2 完整门禁未全关项——旧栈恢复演练 carry-over 到 M4 回滚/soak 演练；suspend/resume 验证归 M3（本轮仅离线自检，真机未执行）；其余 M2 硬件验证项（EPLT、0x79 不可读回、曲线 0x02/0x0D+ S0i3、冷启动、电池 80%、TFN2、跨 SKU/BIOS、自动档/电池基线、其余旧阈值等）作为 carry-over 风险保留；不将 M2 标为全量通过，不宣称未验证项已通过。
- **红线**：不改 `design.md`/`.opencode/**`/`/root/sv1/**`/`.gitignore`/系统配置/旧栈；禁止裸 EC 端口/任意 AML/`acpi_call`/`/proc/acpi/call`；不写 PL `0x00`/`0xFF`；不装依赖；不改历史证据；不 force push/amend/rewrite；不加载/卸载模块、不调用 ACPI/AML、不执行 suspend/resume 真机操作。
- **代码预算**：内核 C 总行数（`panasonic-ec.c` + `panasonic-ec-core.h`）≤1500；若无法在预算内完成必须停止并返回 orchestrator，不得超预算或灌水。测试/脚本另计但保持精简。

### 2. M3 ABI / 行为定稿

- **默认可用**：移除 `allow_writes` module param；默认加载即暴露 M2 写属性（0664）与只读属性（0444），仍默认 `FIRMWARE`，未显式 `MANAGED` 不写 EC（历史绝对表述；准确零写/交还语义见本节首部 M3-5 勘误）；M3 安全功能始终启用、无关闭/放宽参数。M1/M2 历史证据不返工；M1/M2 只读属性与 `panasonic_errors` 前两行兼容保留。
- **心跳看门狗**：新增 `panasonic_heartbeat`（0664）：读 `1` 表示 MANAGED/心跳生效、`0` 表示非 MANAGED；写仅接受 `1`（可带单个尾随换行），需 MANAGED；非法 `-EINVAL`、未 MANAGED `-EPERM`、零 EC 写；成功刷新截止时间并在写 `managed` 接管后启动 15 s 截止。新增 `heartbeat_timeout` 模块参数（int 0444，默认 15，允许 5–30；越界/0/关闭值 init 返回 `-EINVAL`，无其他放宽参数）。超时由独立 watchdog delayed work best-effort 交还 `Fsl(0)→SEFM(0)→SEPL(1)→EC88(B5,0x79,0,0)`，进入 FIRMWARE、清 override/PL、计数/原因。
- **临界温度保护**：独立 thermal delayed work 每 1 s 采样有效温度；skin 取 skin1/skin2 有效最大值、VR 取 vr；die 取 thermal zone `x86_pkg_temp`/`TCPU` 有效最大值；任一阈值（skin≥43000 m°C、VR≥52000 m°C、die≥90000 m°C）连续 3 次触发一次 best-effort 交还（即使 FIRMWARE 也强制 cool+firmware 安全姿态）、清 override/PL、进入 FIRMWARE、计数/原因；die 源缺失或读取失败降级只用 EC skin+VR 并报告（`die_source=degraded`，日志警告）；阈值/连续次数硬编码/不可放宽；模块始终启用。
- **suspend/resume/关机/卸载**：`register_pm_notifier`：`PM_SUSPEND_PREPARE` 取消工作、若 MANAGED 交还 cool+firmware（失败计错并保持 FIRMWARE）；`PM_POST_SUSPEND` 保持/强制 FIRMWARE，不自动 MANAGED，重置 streak/心跳并恢复工作。`register_reboot_notifier`：关机/重启交还固件并取消工作。`exit` 反注册 notifier、取消工作、反注册 sysfs、若 MANAGED 先 best-effort 交还，无 work 竞态。
- **错误计数/原因**：`panasonic_errors` 保留前两行 `acpi_errors=`/`invalid_temp=`，追加 `watchdog_timeouts=`、`thermal_trips=`、`die_source=ok|degraded`、`last_reason=none|watchdog|thermal|suspend|resume|acpi_fail|reboot|exit`（实际字符串以 ABI 文档为准）；AML 失败原因计 `last_reason=acpi_fail`，失败序列不重试原操作。
- **测试注入**：host 自检用 mock exec 覆盖任一 AML 步失败、watchdog 超时/刷新、临界三连/边界/单次不触发/die 缺失降级、suspend/resume 状态、卸载/工作取消、M1/M2 回归；不引入真机放宽/后门参数；真机 AML 失败注入说明放入演练方案（不执行）。

### 3. 离线交付、检查与文档

- **允许修改**：`kernel/panasonic-ec/**`；`tests/m3/**`（可新增/扩展；保留并运行 M1/M2 host 自检回归）；`scripts/m3-offline-check.sh` 及 `scripts/m1-offline-check.sh`/`scripts/m2-offline-check.sh`（可委托 M3 统一检查并注明历史）；`docs/abi.md`、`docs/gates.md`、`docs/contract.md §9.2`、`kernel/panasonic-ec/README.md`、`tasks/TASKS.md`（lead 维护）；新增证据 `ec/evidence/m3/m3-offline-*.txt`。不改 `design.md`、`.opencode/**`、`tests/behavior/**`、`docs/contract.md §1–8/§9.1`、旧仓库、历史证据。
- **离线检查**：`bash scripts/m3-offline-check.sh` 纯离线（只 `make`/`gcc`/`python3`/`udevadm verify`/`modinfo`；禁止 `insmod`/`modprobe`/`rmmod`/`sudo`/`systemctl`/ACPI/EC/`acpi_call` 等）；构建模块、运行 M1/M2/M3 host 自检、M3 静态检查、udev verify、modinfo；输出 `M3 OFFLINE CHECK: OK`。
- **证据**（`/root/sv-next/ec/evidence/m3/`）：`m3-offline-env.txt`、`m3-offline-build.log`、`m3-offline-modinfo.txt`、`m3-offline-selftest.txt`、`m3-offline-static.txt`、`m3-offline-udev-verify.txt`、`m3-offline-check.log`、`m3-offline-sha256sum.txt`、`m3-offline-git-check.txt`（环境/构建/自检/静态/udev/门禁/模块 sha/git/当前无模块无 sysfs/旧仓库状态）。
- **文档**：`docs/abi.md`（M3 ABI/状态/未验证）；`docs/gates.md`（M3 离线实现/检查结果/证据索引/未验证/真机演练方案与 M2 carry-over）；`docs/contract.md §9.2`（M3 离线实现/自检完成、真机演练未执行、不标 M3 通过/完成；保留 M1/M2 历史）；`kernel/panasonic-ec/README.md`；如实状态：M3 离线实现/自检完成、真机演练未执行、不标 M3 通过/完成。
- **提交与推送**：独立可回溯 commit（基于 `946aca4`，不改历史/不 amend）；`git diff --check` exit 0；`git status --porcelain` 空；仅允许路径；旧仓库未变；非 force push `origin master` 并核对远端 SHA；若权限阻止返回 orchestrator。
- **验收**：模块构建/离线门禁/自检/静态/udev/证据通过；未加载模块、未写 EC/ACPI/AML、未执行 suspend/resume；C 总行数 ≤1500；文档如实未标 M3 通过/完成；真机演练方案已记录（watchdog 不写心跳/杀用户态模拟、非法参数、AML 失败注入、suspend/resume 循环、卸载重载循环；含命令/预期/停止/回滚/证据/风险）。

### 4. M3-3 真机前文档澄清与 M3-4 真机低风险子集契约（2026-12-23，verifier PASS `81ec1d7` 后）

- **零 EC 写/交还语义澄清（必须写入文档）**：默认加载本身零 EC 写；`panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC）；临界温度触发时即使 `FIRMWARE` 也可强制 best-effort handback 写 EC；thermal work 每秒执行 `EC50` 读（非写）。真机步骤中“未 MANAGED 拒绝写”仅指普通控制写（`heartbeat`/`pwm1_enable=1/2`/`pwm1`/`power1_cap`/`panasonic_curve` 等），不包含有效 `firmware`/`pwm1_enable=3` 交还命令；零写验证不得执行交还写入。
- **心跳/参数真机方案明确化**：`$HWMON` 通过 `/sys/devices/panasonic_ec/hwmon/hwmon*/name == panasonic_ec` 定位实际目录；所有 sysfs 写经 `sudo sh -c`/root。合法边界 `heartbeat_timeout=5`/`=30`、默认 15；非法 `4`/`31`/`0`/`-1` 用 `sudo insmod ... heartbeat_timeout=N` 实测（预期 exit 非 0、无模块/无 sysfs/无 EC 写、记录 dmesg）。空写测试用 `printf '\n'`（零长度写不保证触发 store），另测 `2\n`/`1\n\n`；等待 > timeout + 调度余量；读回 `panasonic_heartbeat` 1→0 与 `panasonic_errors` 各字段精确预期。
- **suspend/resume 安全约束（本轮决定 SKIPPED）**：当前 `/sys/power/mem_sleep=[s2idle]`；本轮无本地控制台且未验证可靠 RTC 唤醒保障，决定**跳过 suspend/resume 真机循环**并记录 `SKIPPED`/原因/未验证；禁止经 SSH/无恢复保障强行 `echo mem`。
- **跳过项与残余风险**：真实超温不人为加热（host/static 覆盖阈值/连续 3 次逻辑；真机仅验证 `die_source`/无 false trip）；AML 失败真机注入无安全非后门注入器→本轮 `SKIPPED` 并记录；reboot/shutdown notifier 真机不触发→记录未验证；suspend/resume 本轮 `SKIPPED`；M3 不因此标完整通过/完成；M2 carry-over 未验证项保留。
- **M3-2 init 修正澄清**：init 仅用 `thermal_zone_get_zone_by_name` 检查 die thermal zone 存在性，不读取温度/不调用 `thermal_zone_get_temp`/不评估 ACPI；历史证据不变；`tests/m3/check_static.py` 的 verifier 指出的非阻塞空检查/弱检查本轮不改（保持已验证模块/测试哈希），记为已知非阻塞项留后续。
- **M3-4 真机可安全执行子集**：在 M3-3 文档 commit 后按长期授权执行 A 默认加载/零写与基本状态、B 参数/心跳边界、C 正常心跳保持+停止后超时、E 临界低风险观察、F 卸载/重载循环（默认 5 次 + MANAGED 后 rmmod 一次）；G 跳过 suspend/resume、AML 注入、真实超温、reboot/shutdown；证据 `ec/evidence/m3/real-*.txt`（含 `real-drill-summary.txt`/`real-drill-git-check.txt`）；异常立即 `firmware`/`pwm1_enable=3`/必要时 `rmmod` 停止上报；不加热、不改阈值、不改代码/测试/脚本/历史证据。
- **收口**：M3-4 后更新 gates/abi/contract §9.2/tasks/README，记录真机低风险子集结果、跳过项原因与未验证风险；不标 M3 完整通过/完成；提交独立 commit（M3-3 与 M3-4 可各一 commit），非 force 推送并核对远端 SHA；不动代码/测试/脚本/历史证据/系统/旧仓库/design.md/.opencode。

### 5. M3-4 真机低风险子集执行结果（2026-12-23，按长期授权执行；基线 `046c15b`）

- **最终状态/证据**：A/B/C/E/F 全部 PASS；G 项 SKIPPED；未触发回滚；未修改代码/测试/脚本/历史证据；证据 `ec/evidence/m3/real-{precheck,stepA-default,stepB-params-heartbeat,stepC-watchdog,stepE-thermal,stepF-reload,suspend-resume,aml-fail,over-temp,reboot-notify,drill-summary,drill-git-check}.txt`。最终无模块/无 `/sys/devices/panasonic_ec`/无 `/sys/module/panasonic_ec`；hwmon 恢复基线 8 项；旧 `sv` 无包/无 unit/无残留；旧仓库 HEAD=`4b517f6f6940b42837d98bcc883149b852dac50e`/status 空；dmesg 错误过滤无匹配；模块 sha256 保持 `6bcea743f6f4b322e3b10e9d6eb740c8f8cd151a3e74aa82346ca0229c5948df`。
- **A 默认加载/零写/基本状态 PASS**：`insmod` exit0；HWMON=`/sys/devices/panasonic_ec/hwmon/hwmon8`；`heartbeat_timeout=15`；`ownership=firmware`、`pwm1_enable=3`、`curve=cool`、`heartbeat=0`、`pwm1=0`、`power1_cap=0`、min/max=`3000000/20000000`、`CEFM=0x0`/`EPLE=0x1`/`PEN1=0x0`/`PEN2=0x0`；temps `21150/20050/19550/23750/22650` m°C；errors 两次 `acpi_errors=0 invalid_temp=0 watchdog_timeouts=0 thermal_trips=0 die_source=ok last_reason=none`；未执行 sysfs 写（默认加载零 EC 写）；dmesg 无错误；`rmmod` exit0 无残留。
- **B 参数/心跳边界 PASS**：合法 `heartbeat_timeout=5`/`=30` 均加载 exit0、参数回读 5/30、卸载无残留；非法 `=4`/`=31`/`=0`/`=-1` 均 `insmod` exit1（`Invalid parameters`）、无模块/无 sysfs/无 `/sys/module/panasonic_ec`、dmesg 无错误、无 EC 写；默认加载后非 MANAGED 写 heartbeat `1\n`/`2\n`/`\n`/`1\n\n` 均 exit1、状态保持 firmware/heartbeat0/errors 0/0/wd0/thermal0/die ok/last none；`managed` takeover exit0 读回 managed/mode2/cool/heartbeat1/CEFM0x0/EPLE0x1/PEN1 0x0/PEN2 0x0/errors 0/0；MANAGED 写 `1\n` exit0 读回 1/errors 0/0；有效交还 `ownership=firmware\n` exit0（会写 EC，非零写测试）读回 firmware/mode3/cool/heartbeat0/errors 0/0；`rmmod` exit0 无残留/dmesg 无错。
- **C 心跳保持 + 超时交还 PASS**：`heartbeat_timeout=5` 加载/managed exit0；8 次每秒写 heartbeat `1\n` 全部 exit0，期间 managed/mode2/cool/hb1/errors 0/0/wd0/thermal0/die ok/last none；停止心跳 sleep 8 后：`ownership=firmware`、`pwm1_enable=3`、`curve=cool`、`heartbeat=0`、`acpi_errors=0`、`invalid_temp=0`、`watchdog_timeouts=1`、`thermal_trips=0`、`die_source=ok`、`last_reason=watchdog`；再 +1s 读回 watchdogs 稳定 1/last_reason=watchdog；dmesg 无错；`rmmod` exit0 无残留。
- **E 临界保护低风险观察 PASS**：默认加载 sleep 5 后 `die_source=ok`、`thermal_trips=0`、`acpi_errors=0`、`invalid_temp=0`、`watchdog_timeouts=0`、`last_reason=none`；ownership=firmware/mode3/cool/hb0；temps `21150/20050/19550/23750/22150` m°C；未加热/未改阈值/无 false trip；dmesg 无错；`rmmod` exit0 无残留。
- **F 卸载/重载循环 PASS**：5 次默认 `insmod`/`rmmod` 均 exit0，每次状态 firmware/mode3/cool/hb0、errors 0/0/wd0/thermal0/die ok/last none、无模块/sysfs/sysmodule 残留、dmesg 无错；1 次 MANAGED（timeout15）managed+heartbeat 写 exit0 读回 managed/mode2/cool/hb1/errors 0/0，`rmmod` exit0 无残留/dmesg 无错；如实记录卸载后无法读回 handback 结果/errors，以 rmmod exit0/无残留/无 dmesg 异常为证（exit best-effort 写 EC）。
- **G 跳过项**：`real-suspend-resume.txt`（`SKIPPED`：`/sys/power/mem_sleep=[s2idle]`，无本地控制台/未验证可靠 RTC 唤醒保障，禁止经 SSH 强行 `echo mem`，保留未验证）；`real-aml-fail.txt`（`SKIPPED`：无安全非后门真机注入器，host mock 覆盖，不新增放宽/调试参数）；`real-over-temp.txt`（`SKIPPED`：不人为加热/不改阈值/不越安全线，host/static 覆盖，真机仅低风险观察）；`real-reboot-notify.txt`（`SKIPPED`：不执行 reboot/shutdown/poweroff，notifier 未触发未验证）。
- **门禁判断**：M3 离线 verifier PASS（`81ec1d7`）+ M3-3 文档澄清（`046c15b`）+ M3-4 低风险子集 A/B/C/E/F PASS；suspend/resume、AML 失败真机注入、真实超温、reboot/shutdown notifier 等仍 SKIPPED/未验证，**不标 M3 完整通过/完成**；M2 carry-over 未验证项保留；已知 `tests/m3/check_static.py` 空/弱检查未改留后续；不进入 M4。
- **收口**：M3-4B 文档与任务同步后单独 commit；非 force push `origin master` 并核对远端 SHA（M3-3/M3-4 commits）；不得改代码/测试/脚本/历史证据/系统/旧仓库/design.md/.opencode。

### 6. M3-5 文档残留修正（verifier FAIL 后，纯文档；不改代码/测试/脚本/历史证据）

- 修正 verifier 列出的文档/任务残留：`docs/abi.md` 第 5/34 行等绝对零写表述按 M3-3 零写/交还语义修正；核对 docs/README/tasks 其他绝对矛盾表述（历史契约加勘误/注记）；`docs/contract.md` 第 246 行 M2 历史段当前状态改为指向下方 M3 状态/真机低风险演练与跳过项；`docs/contract.md §9.2` 补零写/交还要点摘要并指向 `docs/abi.md §4`/`docs/gates.md` M3-3（与 `docs/authorization.md` 引用一致）；`docs/gates.md` 演练方案占位 `real-*-*.txt` 文件名统一为实际 12 个 `real-*` 文件（`real-stepC-watchdog.txt`、`real-stepB-params-heartbeat.txt`、`real-stepE-thermal.txt`、`real-stepF-reload.txt`、`real-suspend-resume.txt`、`real-aml-fail.txt`、`real-over-temp.txt`、`real-reboot-notify.txt` 等）；Step B 证据粒度注明真机只捕获 `write_exit=1` 与状态/errors 不变、未捕获 stderr errno 文本，精确 `-EPERM`/`-EINVAL` 由 host selftest/code 断言；最终温度/RAPL 注明不同时间点读数自然漂移（`real-drill-summary.txt` 00:49 时点 vs `real-stepF-reload.txt` FINAL READ-ONLY STATE，不混为同时刻）；保留 `tests/m3/check_static.py` 已知弱检查记录，不改测试/代码；状态仍为 M3 离线 verifier PASS + M3-4 低风险子集 A/B/C/E/F 通过 + G SKIPPED/未验证 → M3 完整门禁未关、不标 M3 完整通过/完成；M2 carry-over 保留。
- 证据：新增 `ec/evidence/m3/m3-5-doc-fix.txt`（时间戳、修改前后有界 grep、diff --name-only 5aeec43..HEAD 仅允许文档/任务/README、diff --check、status、模块 sha `6bcea743...` 不变、旧仓库未变、无模块/无 sysfs）；不改历史证据文件。
- 提交/推送：独立可回溯 commit（基于 `5aeec43`，不 amend/不改历史）；非 force push `origin master` 并核对远端 SHA（记录到证据）；不改代码/测试/脚本/系统/旧仓库/design.md/.opencode。

## 本轮（M2 离线实现）契约

> 历史说明：本节为 M2 离线轮次历史契约（当时状态；后续真机结果见 `docs/gates.md` M2-4A–C）。M2-5 仅做纯文档/状态同步与临时残留清理，不改变本历史契约内容。

### 1. 范围、授权与红线

- **本轮授权**：仅 M2 **纯离线**实现、构建、静态/host 自检、文档/证据收口与提交；不加载模块、不写 EC、不执行 ACPI/AML 方法、不调用 `acpi_call`/读写 `/proc/acpi/call`、不写 sysfs、不安装/恢复/启停旧 sv、不改系统配置/包/账号/`/root/sv1/**`、`design.md`、`.opencode/**`、不装依赖、不 push。`tasks/**` 仅 lead 维护。
- **真机写 EC 授权状态**：**已预先授权（唯一来源：`docs/authorization.md`）**。M2-1 离线实现/离线门禁与 M2-2/M2-3 规则/文档小修已获独立 verifier PASS（`86cf40f`+`d3dd9ac`+`40a85b0`）；M2-4A 真机写 EC 步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2-4A 真机写 EC 步骤 0–6 已按长期授权执行并全部通过（证据 `real-write-*.txt`）；不再逐项/逐轮请示。M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3 未执行、其余 M2 硬件验证项未验证）；当前无模块加载、无 EC 写入残留。真机阶段技术安全边界不放宽（单一写者、白名单/钳位、失败交还固件、禁止 PL 0x00/0xFF/裸端口/任意 AML/`acpi_call`/改系统配置/旧仓库；异常立即交还固件并停止上报）。
- **旧栈前置（当前事实）**：旧 `sv` 包 `2.1.3-1` 已 purge，旧二进制/units/timers/wants/udev/配置/`/var/lib/sv`/`/run/sv-*`/旧账号均已清理；当前无旧 `sv`/`sv-hw` 进程、无旧单元/包/账号，`panasonic_ec` 未加载/无 sysfs。旧栈快照/备份位于 `/root/sv-next/ec/evidence/m2/old-sv-backup/`（`BACKUP-README.txt`、`manifest.sha256`、`old-sv-files.tar`、`root/`、`accounts/`、`dpkg_status.txt`），旧栈恢复属长期授权覆盖的旧栈改动/回滚，须按 `docs/authorization.md`、`BACKUP-README.txt` 及单一写者/独立 verifier 安全门禁执行（恢复文件/账号 + `systemctl daemon-reload` + `udevadm control --reload-rules` + `sudo sv autostart on && sudo sv on`；**不得在本离线轮执行**）。历史 M2-0 备份证据 `old-sv-backup/BACKUP-README.txt` 的 “explicit/fresh user authorization” 措辞是当时历史快照，不修改该证据，已由 `docs/authorization.md` 长期授权及上述安全门禁取代。
- **单一写者**：M2 真机写入前必须再次确认旧栈不存在/已卸载且无任何旧写者（无旧包/进程/unit/账号/udev 残留），新 `panasonic_ec` 模块是唯一 EC 写者；不得重启/修改旧栈，除非按 `docs/authorization.md` 长期授权、`old-sv-backup/BACKUP-README.txt` 与单一写者/独立 verifier 安全门禁执行回滚；若选择恢复旧栈做回滚，必须先核对并停用其他写者。
- **M3 边界**：不实现临界温度独立保护/心跳看门狗/suspend-resume 回调（按 design 留 M3）；M2 的写路径保留基本归属状态机与安全回退，不引入 workqueue/timer/后台轮询。

### 2. 冻结的硬件语义（引用 contract/decisions，不重开讨论）

- DMI 白名单仅 `CFSV1*`，fail-closed（缺少/空/非前缀拒绝绑定，`-ENODEV`）；无参数可放宽。跨 SKU/BIOS 兼容性仍在 M2+ 验证清单。
- 自定义 PL：仅 `[3,20] W` **整数瓦**，内部以 1 W 表示；PL1 = PL2 = 设定值；**永久拒绝 `0x00`**；`0xFF`（无限）不作为自定义值暴露/写入。EPLT 固定 `10`（`0xCA` 高字节 `0x0A`，`0xCB` 高字节 `0x00`）。越界/非法/0 写入必须在校验阶段拒绝且 **零 EC 写**。任何模块参数不得放宽安全上限。
- 曲线仅 `cool`/`quiet`（`0x79` = `0x00`/`0x05`）；其他档位（含 `0x02` S0i3/`0x0D+`）不在 M2 写 ABI；线性/非法值拒绝且零 EC 写。
- `pwm1`/`_FSL`：仅 1–100%（`_FSL n`，`n=0` 释放交回曲线）；拒绝负数/`>100`/解析失败，零 EC 写。
- 顺序规则（必须内建为命名操作，不暴露裸寄存器写）：
  1. 改曲线前先释放 `_FSL`（`_FSL != 0` 时 EC 忽略 `0x79`）；
  2. `SEFM` 的 `REFM` 会重派生 `0x79` → 每个含 `SEFM` 的事务后必须重写期望曲线；
  3. `SEPL` 的 `REPL` 会重派生 `0xCA/0xCB` → 每个含 `SEPL` 且存在自定义 PL 的事务后必须重发 `0xCA/0xCB`；
  4. 唤醒 `WAK` 会重派生；M2 不实现 suspend/resume 回调，**唤醒后重发（PL/曲线）列入 M3/真机验证清单**（`_FSL` 覆盖跨唤醒保留，无需重发）。
- 引用已定决策：`docs/contract.md §9.1`、`tests/behavior/decisions.md §C.1`（临界保护、EPLT=10、PL 0 拒绝、EC88、DMI、§B.1 基线）；未验证硬件项留对应里程碑清单。

### 3. M2 ABI 与写路径实现（离线）

- **显式解锁参数**：新增 `module_param_named(allow_writes, ...)`（或等价）**默认关闭**（`allow_writes=0`），只能加载时显式设为 1（`insmod ... allow_writes=1`）；参数本身不得改变 PL/DMI/曲线/温度等安全上限，不得提供其他放宽参数。`allow_writes=0` 时保持 M1 只读兼容：完全不暴露任何写属性（`pwm1`/`pwm1_enable`/`power1_cap*`/`panasonic_curve` 不存在；`panasonic_ownership` 为 0444 只读常显 `firmware\n`），且所有 store 路径/写回退路径不可达（双重锁定，写回调入口亦拒绝 `-EPERM`）。`init` 仍只做 DMI 检查 + ACPI 命名空间 `acpi_get_handle` + 注册（无 ACPI 方法评估）；`exit` 仅在 `allow_writes=1` 且处于 `MANAGED` 时执行一次 best-effort 交还，`allow_writes=0` 不调用任何 ACPI 写/评估。
- **M2 写 ABI（`allow_writes=1` 时）**：
  - `panasonic_ownership`（RW，0444 锁定/0664 解锁）：读 `firmware\n`|`managed\n`；写接受 `firmware`/`managed`（允许尾部换行），其他 `-EINVAL` 零写。启动默认 `FIRMWARE`。
    - 写 `managed`：执行 takeover 序列 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,cool,0)`；进入 `MANAGED`、pwm 模式 `2(auto curve)`、curve=cool、override=0、PL 未激活；`last_pl_w` 保留上次声明值（初始 0；仅作读回展示，不伪造硬件读回）。
    - 写 `firmware`：执行交还序列 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,cool,0)`；进入 `FIRMWARE`、pwm 模式 `3(firmware handback)`、curve=cool、override=0、PL 未激活（`last_pl_w` 保留上次声明值）。
  - `pwm1_enable`（RW）：读 `1`=manual、`2`=auto curve、`3`=firmware handback；写仅接受 `1/2/3` 其余 `-EINVAL` 零写；写 `1` 需 MANAGED（切 manual，无 AML 写）；写 `2` 需 MANAGED，执行 `Fsl(0) → EC88(B5,0x79,current_curve,0)` 并回 auto、override=0；写 `3` 等同 `ownership=firmware` 交还序列并进入 FIRMWARE。
  - `pwm1`（RW）：读为缓存的自定义百分比 `0–100`（0 表示无 override；非硬件读回）；写仅允许 `allow_writes=1` 且 `MANAGED`：`0` 释放 `_FSL` 并回 auto（`Fsl(0) → EC88(B5,0x79,current_curve,0)`）；`1–100` 需 manual 模式，执行 `TFN1._FSL(n)`（`_FSL` 仅 0 或 1–100；0 只用于释放）；`>100`/负/非法 `-EINVAL` 零写。**更新 M1 预留的 0–255 说明为用户要求的 0–100 百分比语义**。
  - `power1_cap`（RW）：读返回上次声明的整数 W × `1,000,000` µW（非硬件读回；初始 0）；写仅允许 `allow_writes=1` 且 `MANAGED`，仅接受 `[3,20]` 整数瓦的精确 µW 值（`3,000,000` 的整数倍且 `3≤W≤20`）；`0`/越界/非整数瓦/解析失败 `-EINVAL` 且**零 EC 写**。有效写入序列：`SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,current_curve,0) → EC88(B5,0xCA,W,0x0A) → EC88(B5,0xCB,W,0x00)`（不调用 `Fsl(0)`，保留手动 fan override；PL1=PL2=W，EPLT=0x0A；SEFM 后重写曲线、SEPL 后重发 PL）；更新 `last_pl_w=W`、PL active=true。`power1_cap_min`=`3000000`、`power1_cap_max`=`20000000`（RW? 只读 0444，仅解锁时可见；输出 µW 整数）。
  - `panasonic_curve`（RW）：读 `cool\n`|`quiet\n`；写仅接受 `cool`/`quiet`（允许尾部换行），其他 `-EINVAL` 零写；需 `allow_writes=1` 且 `MANAGED`，序列 `Fsl(0) → EC88(B5,0x79,curvebyte,0)`（`cool=0x00`,`quiet=0x05`）后 curve 更新、override=0、模式回 auto。
  - `panasonic_heartbeat`：**M2 不实现**（M3 心跳看门狗一并实现）；不得伪造。
  - 只读属性：保留 M1 `temp1..5_input/label`、`panasonic_cefm/eple/pen1/pen2/errors`（`panasonic_errors` 保持两行语义；任何 ACPI 评估/EC88 错误包括写失败计入 `acpi_errors`）。`panasonic_ownership` 在解锁时 RW，锁定 0444。
  - 权限：只读属性 0444；解锁后的写属性 0664（由现有 udev `chgrp -R sv /sys%p` 使 `sv` 组可写；规则不调用脚本/服务/写 EC，`udevadm verify` 通过；M2 仍可按 root 测试；`sv` 组 M4 创建）。udev 规则如更新注释需保持只做组授权、不放宽其他属性。
- **归属/状态机与失败回退**：
  - 状态：`FIRMWARE`/`MANAGED`；仅显式写 `managed` 才进入 `MANAGED`；默认 `FIRMWARE`。M2 不设 watchdog（M3 加心跳超时与默认可用）。
  - 所有 ACPI 读写在同一个 mutex 下串行化；多步写序列必须**整段持锁**，不可与读/其他写交错；读回调不得死锁。
  - 只有命名操作可写：允许的 ACPI 调用仅 `EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`（读）与 `EC88`/`SEFM`/`SEPL`/`TFN1._FSL`（写，`EC88` 仅 `0xB5` 命令与已定寄存器/值）；不暴露裸寄存器/任意 AML/`acpi_evaluate_object`；只使用 `acpi_evaluate_integer`（或既有白名单机制）并检查 ACPI status 与 `EC88` 错误 sentinel `0xFFFFFFFF`。
  - **失败回退**：校验失败 `-EINVAL`/`-EPERM` 零 EC 写、状态不变；任意有效写序列中任一 AML 调用失败（包括 `EC88` 返回 `0xFFFFFFFF`）→ 立即标记 `FIRMWARE`、清 override/active PL、curve=cool、mode=firmware，尝试**一次** best-effort 交还 `Fsl(0) → SEFM(0x00) → SEPL(0x01) → EC88(B5,0x79,cool,0)`（不重试失败裸写；交还失败同样计数），返回 `-EIO` 并上报错误计数。`rmmod` 时若 `allow_writes=1` 且 `MANAGED` 执行一次 best-effort 交还。
- **构建与测试预算**：C 总行数 ≤ 1500（当前 356）；新增写路径/状态机/序列实现保持单文件或清晰小头文件，纯逻辑可 host 编译。保持 `Makefile`/内核模块对象 `panasonic-ec.ko`、vermagic 当前内核 `7.0.0-48-generic`。

### 4. 离线实现交付物（本轮实际执行，零真机写入）

- `kernel/panasonic-ec/`：
  - `panasonic-ec.c` 实现上述 M2 写 ABI、`allow_writes` 锁定、归属/序列/失败回退、锁串行化；不加入 M3 功能；保持只读默认零写能力。
  - `panasonic-ec-core.h`（或新增可 host 编译的 M2 纯逻辑头文件）承载可测试的校验/序列/状态转换纯函数（无内核专用类型）；如需扩展仅限本模块。
- `tests/m2/`（或经 lead 同意的 `tests/m1` 扩展）：
  - host selftest（`gcc -std=c11 -Wall -Wextra -Werror` 可编译）：**必须覆盖**
    - DMI `CFSV1*` 白名单正/反例；
    - PL 校验/钳位：`0`、越界（如 `2,999,999`/`20,000,001`）、非整数瓦（如 `3,500,000`）拒绝，`3 W`/`20 W` 接受；PL1=PL2、EPLT=`0x0A`、`PL2 high=0x00`；**不产生 `0x00`/`0xFF` 自定义 PL 写入**；
    - 非法曲线/`pwm1` 范围（0 释放、1/100 边界、101/非法拒绝）、`_FSL` 适用范围；
    - 顺序与重发：改曲线前 `Fsl(0)`；含 `SEFM` 后重写曲线；含 `SEPL` 后重发 PL；takeover/handback/PL 写序列精确顺序；PL 写保留手动 override（不含 `Fsl(0)`）；
    - 异常回退路径：模拟任一 AML 步骤失败 → 状态转 `FIRMWARE`、发出（一次）fail-safe 序列 `Fsl(0)→SEFM(0)→SEPL(1)→curve cool`、不重试原操作；
    - 锁定模式默认无写能力/未 managed 拒绝写等（按纯状态层可测范围）。
  - 静态检查脚本（新增 `tests/m2/check_static.py` 或等价并更新既有脚本以保持离线门禁）：验证白名单方法字符串/无裸寄存器/无 `acpi_evaluate_object`/无额外 module_param（仅 `allow_writes` 默认 0）/PL 范围与 EPLT 常量/曲线值/`_FSL` 范围/`allow_writes` 默认锁定与双保险/无 M3 workqueue/timer/heartbeat 等/只读模式 M1 属性兼容/行数 ≤1500/udev 规则安全/ABI 文档包含新契约。
- `scripts/m2-offline-check.sh`（新增；如同时保留/更新 `scripts/m1-offline-check.sh` 需保持可运行并说明历史对应）：
  - 有界、纯离线：`set -euo pipefail`，检查 `/lib/modules/$(uname -r)/build`，`make -C "$KDIR" M="$ROOT/kernel/panasonic-ec" modules`，编译并运行 host selftest（临时目录清理），运行静态检查，`udevadm verify systemd/70-panasonic-ec.rules`，`modinfo` 检查 name/license/vermagic，输出 `M2 OFFLINE CHECK: OK`。脚本中不得有 `insmod`/`modprobe`/`rmmod`/`insmod` 调用、`/proc/acpi/call`、sudo、系统服务或 EC 读写；不自动加载。
- 证据（新文件到 `/root/sv-next/ec/evidence/m2/`，不得改既有证据）：`m2-offline-env.txt`、`m2-offline-build.log`、`m2-offline-modinfo.txt`、`m2-offline-selftest.txt`、`m2-offline-static.txt`、`m2-offline-udev-verify.txt`、`m2-offline-check.log`、`m2-offline-sha256sum.txt`、`m2-offline-git-check.txt`（原始命令/输出/exit code、时间戳）；确认模块 sha256、`/proc/modules` 仍无 `panasonic_ec`、`/sys/devices/panasonic_ec` 不存在、未调用 ACPI/EC/旧栈/系统配置未变、旧仓库 HEAD `4b517f6f6940b42837d98bcc883149b852dac50e`/status 空。
- 文档更新（仅允许）：
  - `docs/abi.md`：更新为 M2 ABI（`allow_writes` 默认锁定、归属状态、新属性范围/权限/读回语义、PL 范围/整数瓦/EPLT、曲线、`_FSL` 0/1–100、序列与失败回退、M3 延迟项；保留 M1 只读兼容说明；不得与用户硬要求矛盾）。
  - `docs/gates.md`：顶部 M2 当前状态 = **M2 离线实现完成，M2 真机写 EC 已预先授权（见 `docs/authorization.md`）/未执行/未验证，不得标通过**；M2 小节记录 M2-0 旧栈已卸载前置、M2 离线产物/命令结果/证据、未验证项；`## 3` 标题同步；§4 证据目录补列全部 M2 离线证据；M1 历史不变；不得标记 M2 真机通过/完成。
  - `docs/contract.md §9.2`：同步 M2 离线实现状态（离线实现可用；真机写 EC 已预先授权（见 `docs/authorization.md`）但尚未执行/未验证，M2 硬件验证项仍为未验证；保持四档证据等级格式，不改硬件契约/决定）。
  - 不改 `design.md`、`.opencode/**`、`/root/sv1/**`、`tasks/TASKS.md`、`tests/behavior/**`、`docs/contract.md §1–8`。
- 提交与检查：一个可回溯 commit（不改历史/不 amend）；`git diff --check` exit 0；`git status --porcelain` 空；`git diff --name-only <baseline>..HEAD` 仅允许路径；旧仓库未变；提交后更新证据 `m2-offline-git-check.txt`（证据忽略不提交）。返回 commit、改动摘要、所有检查命令/结果、证据路径、未验证/风险。

## 后续阶段（M2 真机写 EC：**已预先授权（见 `docs/authorization.md`）**；M2-4A 步骤 0–6 已于 2026-12-22 执行并全部通过；M2-4A/B/4C 独立 verifier 最终复核 PASS（`4bcd49e`）；M2-4B/M2-4C/M2-5 文档收口完成）

> 授权唯一来源与范围见 `/root/sv-next/docs/authorization.md`。M2-3 verifier 已 PASS；M2-4A 真机写 EC 步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2-4A 真机写 EC 步骤 0–6 已执行并通过（证据 `/root/sv-next/ec/evidence/m2/real-write-*.txt`）；M2-4B 文档收口已提交（`35c737c`），M2-4C 补齐 README/`docs/authorization.md §5` 状态一致性（`4bcd49e`）；旧栈恢复演练按契约默认不恢复、未执行；suspend/resume 等归 M3 未执行；M2 完整门禁仍未全关，保留未验证风险，不标 M2 全量通过/完成；当时 M3–M5 未执行（当前 M3 见上方 M3 契约/当前状态）。

### 5. 真机测试逐项方案（执行前契约；M2-4A 已于 2026-12-22 按长期授权执行并全部通过，结果见 `docs/gates.md` M2-4A–C 与 `ec/evidence/m2/real-write-*.txt`；证据路径 `/root/sv-next/ec/evidence/m2/real-write-*.txt`）

> 历史说明：以下为执行前逐项方案/停止条件；执行结果已记录于 `docs/gates.md` M2-4A–C。旧栈恢复演练未执行（按契约默认不恢复），suspend/resume 等归 M3/未执行。M2 完整门禁未全关，列未验证风险。
>
> **勘误（M2-5）：下方历史计划中 5W 参考值“5.96W”系旧 6W 设定值的笔误；旧 5W 实测约 4.96/4.97W（见 `docs/contract.md §4.2`、旧 `sv-spec.md §3`）。M2-4A 5W 实际 RAPL=`4.96277W`（参考 4.96/4.97W，PASS）；历史步骤主体按原样保留。**
>
> **后续 M3+ 契约要求（M2-5 记录）：含 RAPL 验收的 M3+ 契约必须在测试前预先写明数值容差/窗口，不得事后解释；M2-4A 20W 实测偏低及约定容差仅作观察项保留，不因此改写已通过的实测值。**

**共同前置/停止条件**：
- 旧栈状态核验：`dpkg-query -W sv` 无包、无 `/usr/bin/sv*`、无旧 unit/symlink/udev/账号/进程；旧栈备份仍存在且 manifest 校验通过；若测试需要恢复旧栈，按 `docs/authorization.md` 与 `old-sv-backup/BACKUP-README.txt` 及单一写者/独立 verifier 安全门禁执行（本测试阶段默认不恢复；历史 README 中 explicit/fresh user authorization 措辞为 M2-0 历史快照，已由 `docs/authorization.md` 取代，不改历史证据）；`panasonic_ec` 未加载；DMI `CFSV1-2`；内核 `7.0.0-48-generic`；待测模块 sha256 与离线证据一致；所有旧写者不存在。
- 全程禁止：直接写 EC 端口/任意 AML/`acpi_call`/`/proc/acpi/call`、写 PL `0x00` 或 `0xFF`、停/启/改旧 `sv`（已卸载）、安装 udev 规则/改系统配置、修改 `/root/sv1/**`、`design.md`、`.opencode/**`；不执行非授权操作。
- 停止条件（任一）：旧栈/写者条件不符；模块加载/卸载异常或 dmesg 出现 ACPI 错误/WARN/Oops；任一属性读取/写入失败或返回非预期值；`panasonic_errors` 非零/异常递增；AML 状态与预期不符；温度异常（测试应主动停止负载/交还固件，阈值不超过安全线，建议 skin≥42℃/VR≥51℃/die≥88℃ 提前中止）；RAPL 定窗功率明显超出测试目标或平台异常；需要写 PL `0x00` 或 `0xFF`；出现旧栈/其他写者。立即交还固件（`panasonic_ownership=firmware` 或 `pwm1_enable=3`；若不能，`rmmod panasonic_ec` 触发 best-effort 交还），记录并上报；不重试裸写/不绕过。
- 证据：每步时间戳、命令、原始输出、exit code、温度/AML/RAPL 采样、dmesg、卸载状态；全部落 `real-write-*.txt`。

**逐项（建议顺序；每条均先只读核对再执行；异常按共同停止条件）**：

0. **预检与锁定模式（不写 EC）**：
   - 检查旧栈/模块/DMI/内核/模块 sha256；记录既有 thermal zones/RAPL/`dmesg` 基线。
   - 先 `insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko`（**默认 `allow_writes=0`**）；读 `/sys/devices/panasonic_ec/hwmon/hwmonN/`：确认 M1 只读属性正常、**不存在** `pwm1`/`pwm1_enable`/`power1_cap*`/`panasonic_curve`，`panasonic_ownership` 0444 且 `firmware`，`panasonic_errors` 0/0；`rmmod panasonic_ec` exit 0、无残留。预期：默认锁定零写能力，无 EC 写；失败即停止。
   - 之后加载写测试实例：`insmod /root/sv-next/kernel/panasonic-ec/panasonic-ec.ko allow_writes=1`；确认模块加载、`/proc/modules`、`panasonic_ownership=firmware`、`pwm1_enable=3`、`pwm1=0`、`power1_cap=0`、`power1_cap_min=3000000`、`power1_cap_max=20000000`、`panasonic_curve=cool`、`panasonic_cefm/eple/pen1/pen2` 可取、errors 0/0、dmesg 无错误。
1. **归属 MANAGED（takeover）与安全序列**：
   - 命令：`printf 'managed\n' | sudo tee "$HWMON/panasonic_ownership"`（或等价 root 写）；
   - 预期：write exit 0；读回 `managed`、`pwm1_enable=2`、`panasonic_curve=cool`、`pwm1=0`、`panasonic_pen1=0x0`、`panasonic_cefm=0x0`、`panasonic_eple=0x1`、`panasonic_pen2=0x0`；`panasonic_errors` 0/0；无 dmesg 错误；记录 RAPL 基线（firmware/eco 10W 预期后续负载对照）。
   - 回滚：`printf 'firmware\n' | ... panasonic_ownership`（或 `pwm1_enable=3`）。
2. **曲线 cool/quiet（顺序与可见效果）**：
   - 命令：`printf 'quiet\n' > panasonic_curve` → 预期 exit 0、读回 `quiet`、`pwm1_enable=2`、`panasonic_pen1=0x0`、`panasonic_cefm=0x0`、errors 0/0；观察无 RPM 可读，记录温度/负载下曲线效果（与 cool 对比趋势，不伪造 RPM/`0x79` 读回）；再 `printf 'cool\n' > panasonic_curve` 读回 cool；非法 `printf 'hot\n' > panasonic_curve` 预期 `-EINVAL` 且状态/errors 不变。
   - 预期额外：写曲线前先 `Fsl(0)`（PEN1 保持 0x0）；不声称从 `0x79` 读回。
   - 回滚：`panasonic_ownership=firmware`。
3. **`_FSL`/`pwm1` 手动覆盖范围**：
   - 命令：`printf '1\n' > pwm1_enable`（manual）；`printf '50\n' > pwm1` → 预期 `panasonic_pen1=0x32`（50）、`pwm1=50`、`pwm1_enable=1`、errors 0/0；`printf '0\n' > pwm1` → 预期释放：`panasonic_pen1=0x0`、`pwm1=0`、`pwm1_enable=2`（按 ABI）；`printf '101\n' > pwm1`（或非法）预期 `-EINVAL` 且 PEN1/errors 不变（可先 manual 再试）；`printf '100\n' > pwm1` 边界可接受（预期 PEN1=0x64），再 `0` 释放。
   - 回滚：`printf '0\n' > pwm1` 或 `panasonic_ownership=firmware`。
4. **PL 自定义与 RAPL 定窗效果**：
   - 命令：`printf '10000000\n' > power1_cap`（10W）→ 预期读回 `10000000`、`panasonic_eple=0x1`、`panasonic_cefm=0x0`、`panasonic_pen1` 保持（若手动保持）、errors 0/0；在受控满载/定窗 RAPL（沿用旧项目测量方法）下记录功率，期望接近 10W（参考旧实测 9.96W；按环境容差评审）；再测试 `printf '5000000\n' > power1_cap`（5W，参考旧 5.96W）或 `printf '20000000\n' > power1_cap`（20W，参考旧 17.01W，记录平台二级限制现象）；记录每步 RAPL/温度/AML/errors。
   - 非法参数（不测 `0` 硬件写入！）：`printf '2999999\n'`、`printf '20000001\n'`、`printf '3500000\n'` 预期 `-EINVAL`、无状态/errors 改变、零 EC 写；`power1_cap_min/max` 只读 `3000000/20000000`。
   - 回滚：`printf 'firmware\n' > panasonic_ownership`（SEPL(1) 恢复固件有界 eco 10W/cool）；或 `pwm1_enable=3`。
5. **自动模式、重发与 firmware handback**：
   - 命令：`printf '2\n' > pwm1_enable`（auto curve）；再设置 `10W` PL；然后 `printf '3\n' > pwm1_enable` 或 `printf 'firmware\n' > panasonic_ownership`；预期：所有权 `firmware`、`pwm1_enable=3`、`pwm1=0`、`panasonic_curve=cool`、`panasonic_cefm=0x0`、`panasonic_eple=0x1`、`panasonic_pen1=0x0`、errors 0/0，RAPL 回到固件有界 ~10W 基线（无自定义 PL 残留）；无 dmesg 错误。
   - 回滚/终止：已是 firmware，可直接 `rmmod`。
6. **卸载恢复**：
   - 处于 `MANAGED` 并写入自定义 PL/override 后执行 `rmmod panasonic_ec` → 预期 exit 0、模块/sysfs 消失、dmesg 无 WARN/Oops、退出时 best-effort 交还固件（可通过 RAPL/温度基线观察；若无法验证记录未验证）；`panasonic_errors` 仅在加载期间可读；确认无残留。
   - 回滚/异常：若 `rmmod` 失败或残留，停止并上报；不强制清理、不跳过。
7. **suspend/resume、S0i3/曲线0x02/0x0D+、TFN2、电池80%、冷启动等**：按 M3/后续里程碑验证清单，不在本轮执行；保留为未验证项。
- **操作者授权**：已预先授权，长期授权唯一来源与范围见 `docs/authorization.md`；M2-1 离线实现/门禁完成并经独立 verifier 复核后，sv-executor 可不再逐项确认直接执行上述步骤，同时必须遵守技术安全边界（仅当前 CFSV1-2/7.0.0-48-generic、旧 sv 已卸载不恢复、`insmod allow_writes=0/1`、列出的只读/写属性实验与 `rmmod`、RAPL/温度采样、证据 `/root/sv-next/ec/evidence/m2/real-write-*.txt`；禁止写 PL 0x00/0xFF、裸端口/任意 AML/acpi_call/`/proc/acpi/call`、恢复/启停旧 sv、改系统/udev/账号、改 `/root/sv1/**`/design/opencode；遇异常交还固件、卸载并停止上报）。

### 6. 验收/返回（M2 离线本轮）
- `bash scripts/m2-offline-check.sh` → exit 0、`M2 OFFLINE CHECK: OK`；模块构建/rebuilt；host selftest 全部覆盖上述项并 OK；static checks OK；`udevadm verify` exit 0；modinfo name/license/vermagic 正确。
- 默认 `allow_writes=0` 的只读兼容/无写能力有代码/静态/单测证据；M2 写路径/状态机/顺序/回退有 host/静态证据；无 M3 功能。
- `git diff --check` exit 0；工作树干净；仅允许路径改动；旧仓库未变；`/proc/modules` 无 `panasonic_ec`、无 sysfs、未调用 ACPI/EC/旧栈/系统配置未变；证据齐全。
- 文档 `docs/abi.md`/`docs/gates.md`/`docs/contract.md §9.2` 一致；M2 离线与真机写步骤 0–6 已通过并有证据，但 M2 完整门禁未全关（旧栈恢复演练未执行、suspend/resume 归 M3/未执行；旧栈恢复按长期授权+备份 README+安全门禁，不在本轮执行），不标 M2 全量通过；M1 不返工。
