# sv daemon, configuration, state and safety boundary (M4 offline implementation)

> **状态边界**：M4 用户态实现、配置/策略核心、sysfs 后端、daemon/CLI、systemd/udev/packaging 骨架和离线门禁已完成，**待独立 verifier 复核**。M4 真机安装、服务启用、daemon 实跑、udev/sysfs 权限实测、`systemd-analyze security`、soak/故障演练与回滚**尚未执行**；M4 完整门禁未关。M2、M3 也仍不标完整通过（M3 G 项 SKIPPED、M2 carry-over 保留）。本文件描述已实现行为，不宣称真机验证。

## 1. 架构与路径

- 单一 Rust crate `userspace/`（lib `sv` + bin `sv`）；仅使用标准库，无外部 crate，无 Python/Bash 运行时；运行依赖仅 `systemd`。
- 非特权服务：systemd 单元以 `User=sv`/`Group=sv` 运行；无 root helper、无自定义 socket/Unix socket/网络 IPC。
- 配置唯一来源：`/etc/sv/config.toml`（root 所有，0644，daemon/CLI 读取；CLI 写命令原子改写并触发 reload）。
- 状态输出：`/run/sv/state.json`（原子写 0644；由 `systemd-tmpfiles` 创建 `/run/sv 0755 sv sv`）。
- sysfs 输入/输出：
  - hwmon：`/sys/devices/panasonic_ec/hwmon/hwmonN`，通过 `name == panasonic_ec` 发现；`temp1..5_input` 对应 memory/skin1/skin2/vr/charger1，skin 取 skin1/skin2 有效最大，VR 取 temp4。
  - thermal：`/sys/class/thermal` 中 `type` 为 `TCPU` 或 `x86_pkg_temp` 的 `temp`（m°C）有效最大值作为 die。
  - RAPL：`/sys/class/powercap/intel-rapl:0/{energy_uj,max_energy_range_uj}`。
  - power_supply：`/sys/class/power_supply/*/type`；`Mains` 的 `online=1` → `on_battery=false`，`online=0` → `true`，缺失/读取失败 → `None`；额外报告 `Battery` 存在性。
  - PPD：只读检查 `/run/power-profiles-daemon.pid` 或 `/sys/firmware/acpi/platform_profile` 是否存在，报告 `ppd_maybe`；**不抢所有权、不写 EPP、不写 platform_profile**。
  - turbo：写 `/sys/devices/system/cpu/intel_pstate/no_turbo`（0/1）。
- daemon 不直接访问 EC/ACPI/AML、不读 `/proc/acpi/call`、不调用 `acpi_call`；仅通过内核模块暴露的 hwmon sysfs ABI 交互。

## 2. 配置 `/etc/sv/config.toml`

严格解析，fail-closed；未知 section、未知 key、重复 section/key、retired key、非法值、缺 `[sv]`（若缺省 section 仍取默认；文件可空/仅注释）等按解析器实现拒绝或默认处理。缺失 section/key 使用默认值。默认值如下，示例文件 `systemd/config.toml` 与 `Config::default().to_toml()` 完全一致：

| section | key | 允许值与默认 | 说明 |
|---|---|---|---|
| `[sv]` | `version` | 只接受 `1`（默认 1） | 其他版本拒绝 |
| `[sv]` | `firmware_handback` | bool，默认 `false` | `true` 表示交还固件，不接管/不写 heartbeat |
| `[governor]` | `tier` | `auto`（默认）/`power-saver`/`balanced`/`performance` | 固定值优先于自动档 |
| `[fan]` | `mode` | `auto`（默认）/`quiet`/`cool`/`percent`；`percent` 时另需 `percent = 1..=100` 整数 | 非 percent 模式出现 `percent` 视为 stale percent 拒绝 |
| `[pl]` | `mode` | `auto`（默认）/`manual`；`manual` 时另需 `watts = 3..=20` 整数 | 拒绝 0、2、21、255、0xFF、非整数；非 manual 模式出现 `watts` 视为 stale watts 拒绝 |
| `[turbo]` | `mode` | `auto`（默认）/`on`/`off` | 映射到 `intel_pstate/no_turbo` |

- 解析器拒绝 retired keys：`high`、`reset_band`、`quiet_hold`、`skin_band_c`、`ambient_*`（及未知 key）；拒绝未知 section、重复 key/section、未加引号字符串、越界整数/非整数、`version != 1`。
- CLI 写命令读取现有配置；解析失败返回 `invalid_config`（退出码 2）且**不覆盖**原文件；配置缺失时写命令使用默认 `Config` 再写。写入采用同目录临时文件 + write_all + sync_all + rename，并显式设置临时文件权限 0644（不受 umask 影响），随后调用 reload hook。

## 3. daemon 生命周期与策略

### 3.1 启动（`Daemon::start`）

1. 读取并严格解析 `paths.config`；缺失或非法 → 写最小 error state（`phase=error`,`last_error`），**不写任何 sysfs/EC 控制**，返回 Err。
2. 发现 hwmon；缺失 → 写 error state、不写控制、返回 Err。 (`main` 中启动失败退出码 1。)
3. `firmware_handback=true`：写 `ownership=firmware\n`（有效交还写命令，会触发模块 handback 写 EC）；成功则 `phase=firmware`、`ownership=firmware`、不写 heartbeat、持久化 state；写失败 → `phase=error` 并写 state、返回 Err。
4. `firmware_handback=false`：写 `ownership=managed\n` + `heartbeat=1\n`，随后应用初始控制（curve/fan/PL/no_turbo）；任一写失败或 state 写失败 → best-effort `ownership=firmware\n`、`phase=error`、记录 `last_error`、尽量写 state，并返回 Err。`phase=managed`。

### 3.2 每秒 tick（`Daemon::tick_at(now)`；`now` 为 daemon 启动后的单调秒数）

- 仅 `phase == managed` 时运行；否则返回 Err。
- 先写 `heartbeat=1`；若失败：
  - 若读取遥测发现 `ownership != managed`（外部漂移/心跳被拒），尝试写 `ownership=managed` + heartbeat；成功后 `drift_count += 1`、重置已应用缓存并继续 apply；失败则 abort（best-effort `ownership=firmware`，`phase=error`，返回 Err）。
  - 若 ownership 仍为 managed，则直接 abort（best-effort firmware 交还、`phase=error`、写 state、返回 Err）。
- 读 telemetry（温度/errors/ownership/heartbeat/observed curve/observed power1_cap/RAPL/power_supply/PPD/no_turbo）与 `/proc/stat` CPU 采样；以相邻两拍累计值计算每核 busy% > 50 的核数（`busy_cores`/`ncpu`/`avg_pct`）；首次或缺失无可比 delta 时 hold。
- 若遥测 `ownership != managed`：再次重声明 `managed` + `heartbeat=1`，计数 `drift_count += 1`；成功后重置已应用缓存（`last_fan/last_curve/last_pl/last_no_turbo` 清空），使本次 apply 重施全部控制（尤其 manual fan 与 PL）；此后控制 mismatch 因缓存为空不再重复加 drift。
- 传感器缺失 fail-safe：`sensor_loss = skin_c.is_none() || vr_c.is_none() || die_c.is_none()`（任一必需温度缺失，即使 thermal die 仍存在）。sensor loss 时：AutoTier 传入 `sensor_lost=true`（hold 当前档，不升级）；`effective_fan_plan` 走 `AutoCurve(Cool)` 并在从 manual 切换时写 `pwm1=0` 释放 manual；TurboGuard `sensor_ok=false` 立即清除并拒绝；`no_turbo=1`。恢复完整传感器后下一 tick 按配置重施（manual fan 重新写 `pwm1_enable=1` + `pwm1=N`）。
- 策略应用：
  - AutoTier：全核忙（`busy_cores == ncpu`，每核 >50%）持续 10 s 且距上次升级 ≥5 s → Performance；非全忙持续 60 s 且距上次变化 ≥60 s → Balanced；7/8 核忙保持 Balanced；battery、AC unknown、mode=system、手动固定档、sensor loss、缺 CPU/缺 busy 均 hold；电池/AC unknown 强制 `power-saver` + PL cap 10 W；手动 tier/fan/PL/turbo 优先。
  - 曲线：die ≥ 92°C 或 VR ≥ 52°C → Cool；skin 缺失 → Cool；gate 缺失保持 prev；skin ≥ gate(42) → Cool；skin ≤ gate - hyst(3)=39 → Quiet；区间保持 prev。daemon 使用 `CURVE_SKIN_GATE_C=42`、`CURVE_SKIN_HYST_C=3`、`CURVE_DIE_REFLEX_C=92`。
  - fan：`auto`/`quiet`/`cool` 走 AutoCurve；`percent N` 写 `pwm1_enable=1` 后 `pwm1=N`（N 1..=100）；从 manual 切换到 AutoCurve 写 `pwm1=0` 释放；sensor loss 强制 AutoCurve(Cool)。
  - PL：`effective_pl_w` = manual 模式 3..=20，否则 tier envelope（PowerSaver 10 W / Balanced 17 W / Performance 20 W），battery/AC unknown 时 `min(...,10)` 并最终 clamp 3..=20；写 `power1_cap = W * 1_000_000` µW；绝不写 0/0xFF。**注意**：纯函数 `pl_envelope_step`/`pl_skin_backstop` 已有核心测试覆盖，但当前 daemon 未按 tick 启用动态包络步进/皮肤 backstop 调整，只使用上述 `effective_pl_w`。
  - turbo：`TurboGuard` 允许阈值 78/40/48（die/skin/VR）、硬拒绝阈值 85/43/52（含 skin2 最大值）、硬拒绝后需连续 30 s 全部低于允许线才恢复（期间回升重置恢复窗口），非热拒绝（mode invalid/sensor missing/battery/AC unknown）立即清除 latch；manual tier 在 battery 下仍受 thermal guard 但跳过 battery 拒绝。`desired_no_turbo`：Off → 1；On → guard allow ? 0 : 1；Auto → 仅 AC 已知且 `effective_tier != PowerSaver` 且 guard allow 时 0，否则 1；写 `intel_pstate/no_turbo` 0/1。
  - 控制写入：仅当计划变化（`last_*` 不匹配）或遥测 observed curve/PL/no_turbo 与期望不一致时重施；observed mismatch 仅在已有期望缓存时计数 drift；每次写失败 abort 交还 firmware。
- 控制写完成后写 state；**state 写失败也走 abort**：best-effort 写 `ownership=firmware`、`phase=error`、`last_error`、尽量写 state，并返回 Err（不递归）。`tick_at` 返回 `Result<StateSnapshot, DaemonError>`；`main` 循环遇到 tick Err 会尝试 shutdown 并以 1 退出。
- `main` 的 `sv daemon`：安装 SIGHUP/SIGINT/SIGTERM 信号标志（`main.rs` 中 `unsafe extern "C" signal` 为唯一 allowed unsafe）；进入 1 s `sleep` 循环，读取 elapsed 秒作为 `now`；SIGTERM/SIGINT 调 `shutdown` 后返回 0（shutdown 失败返回 1）；SIGHUP 调 `reload_at`，失败只记录并继续等待下一次合法 SIGHUP；仅 `Phase::Managed` 时 tick。

### 3.3 SIGHUP 重载（`Daemon::reload_at(now)`）

- 重读并严格解析配置。
- 非法/读取失败：best-effort 写 `ownership=firmware`、`phase=error`、设置 `last_error`、停止 heartbeat、尽量写 state，返回 Err；daemon 循环继续运行并等待下一次合法 SIGHUP（不退出）。
- 合法：
  - 更新配置、清除 `last_error`、重置已应用缓存。
  - `firmware_handback=true`：写 `ownership=firmware`（若写失败按 abort 处理），成功则 `phase=firmware`、不写 heartbeat、保留 state。
  - `firmware_handback=false`：写 `ownership=managed` + heartbeat，随后 apply 重施全部控制（重置缓存确保 manual fan/curve/PL/no_turbo 都重新写），`phase=managed`。

### 3.4 关闭（`Daemon::shutdown(now)`）

- 若之前为 managed（或 error/未知）则 best-effort 写 `ownership=firmware`（有效交还写命令）；若已是 firmware 则只记录 ownership；phase=stopped、`heartbeat_ok=false`，写 state（尽力；handback 失败保留 `last_error` 并返回 Err，但 state 仍尽量写）。

## 4. state JSON（`schema_version=1`）

原子写入 `paths.state`（临时文件 + sync + rename，显式 0644；不创建父目录）。全量快照字段：

| 字段 | 类型/示例 | 说明 |
|---|---|---|
| `schema_version` | `1` | 版本 |
| `timestamp` | 整数秒 | daemon 启动后的单调 elapsed 秒（`main` 中 `Instant::elapsed().as_secs()`；不是 Unix wall time；测试可注入 now） |
| `phase` | `managed`/`firmware`/`error`/`stopped` | 当前 daemon phase |
| `tier` | 配置 intent 字符串 | `auto`/`power-saver`/`balanced`/`performance` |
| `effective_tier` | 档位字符串 | 当前有效档（电池 fail-safe 后可能不同） |
| `fan` | `auto:cool`/`auto:quiet`/`manual:N` | 当前 fan plan |
| `curve` | `cool`/`quiet` | 当前曲线状态 |
| `pl_w` | 整数瓦 | 当前已应用/计划 PL；未应用时为 0 |
| `no_turbo` | `0`/`1` | 当前已应用/计划 no_turbo |
| `heartbeat_ok` | bool | 最近 heartbeat/状态是否健康 |
| `ownership` | `managed`/`firmware`/null | 已声明/观察到的归属 |
| `temps_c` | 5 元素数组（浮点或 null） | 5 路温度（°C），缺失为 null（不是恒 null 遗留字段） |
| `skin_c`/`vr_c`/`die_c` | 浮点或 null | 有效温度（°C），缺失 null |
| `errors` | object | `{acpi_errors,invalid_temp,watchdog_timeouts,thermal_trips,die_source,last_reason}`；缺失字段为 null |
| `on_battery` | bool 或 null | AC online 映射结果；null=未知（按 battery fail-safe） |
| `ppd_maybe` | bool | PPD 可能活跃（仅报告） |
| `drift_count` | 整数 | ownership/控制漂移重施计数（ownership 漂移本次只加 1） |
| `last_error` | string（仅存在时出现） | 无错误时省略，不保留恒 null 遗留字段 |

- 启动前配置缺失/非法或 hwmon 缺失时写入的最小 error 快照仅含 `schema_version`、`timestamp`、`phase: "error"`、`last_error`；后续运行期 abort/error/stopped 使用完整快照（含上述字段，`last_error` 存在时）。
- `read_state`：文件不存在返回 `Ok(None)`；解析错误返回 Err；`status` 读取缺失 state 输出 `state: null`，损坏 state 返回 I/O/解析错误。

## 5. systemd/udev 边界与离线实现

- `systemd/sv.service`：`User=sv`、`Group=sv`、`ExecStart=/usr/bin/sv daemon`、`Restart=on-failure`、`RestartSec=5`、`TimeoutStopSec=10`、`KillSignal=SIGTERM`、`UMask=0022`；`NoNewPrivileges=yes`、`CapabilityBoundingSet=`、`AmbientCapabilities=`、`PrivateTmp=yes`、`ProtectSystem=strict`、`ReadWritePaths=/run/sv`、`ProtectHome=yes`、`ProtectKernelModules=yes`、`ProtectControlGroups=yes`、`ProtectKernelLogs=yes`、`ProtectClock=yes`、`ProtectHostname=yes`、`RestrictNamespaces=yes`、`LockPersonality=yes`、`MemoryDenyWriteExecute=yes`、`RestrictSUIDSGID=yes`、`RestrictRealtime=yes`、`SystemCallArchitectures=native`。**不启用 `ProtectKernelTunables=yes`**（保留 hwmon/no_turbo sysfs 写能力）；`ProtectSystem=strict` 下 `/sys` 仍可写，`ReadWritePaths=/run/sv` 依赖 tmpfiles 先创建目录。未启用 `RuntimeDirectory` 以免删状态；无 ExecStartPre 脚本/root helper。
- `systemd/sv.sysusers.conf`：`g sv -` 与 `u sv - ... /run/sv /usr/sbin/nologin`；`systemd/sv.tmpfiles.conf`：仅 `/run/sv 0755 sv sv -` 与 `/etc/sv 0755 root root -`；`systemd/modules-load.d/panasonic-ec.conf` 加载产物 stem `panasonic-ec`（注释说明 `modinfo name=panasonic_ec`、文件 `panasonic-ec.ko`）。
- udev `70-panasonic-ec.rules`：hwmon `SUBSYSTEM=="hwmon", ACTION=="add|change", ATTR{name}=="panasonic_ec", RUN+="/usr/bin/chgrp -R sv /sys%p"`（保留原有仅组授权，无值写/无脚本/无服务）；另加 `intel_pstate/no_turbo` 仅权限规则（`SUBSYSTEM=="cpu", ACTION=="add|change", KERNEL=="cpu0", TEST==...`，仅 `/usr/bin/chgrp sv` 与 `/usr/bin/chmod 0664`），因内核节点默认 `0644 root:root`，仅 chgrp 不足；**不写 no_turbo 值、不写 EC、不调用脚本/服务**。真实启动/驱动加载时序下该规则是否生效仍未验证（design §8 开放假设），M4 真机须用 `stat`/`getfacl` 与 `sv` 组写权限验证。
- `systemd-analyze verify` 在临时 root 离线通过；`systemd-analyze security` 需运行/系统状态，本轮**未执行**。
- M4 真机部署/启用/soak/回滚方案见 `docs/gates.md` M4，本轮仅文档未执行。

## 6. 未验证 / 风险

- 未在真机安装包、创建 `sv` 用户/组、运行 `systemd-sysusers/tmpfiles --create`、启用/启动服务、加载模块、运行真实 daemon/信号循环或执行 systemctl reload；未执行 `systemd-analyze security`。
- 真实 sysfs 路径/权限、udev `no_turbo` 时序、PPD 检测实际状态、真实告警/错误路径、实际电源状态切换（SSD 等）未验证。
- 内核 M3 G 跳过项（真机 suspend/resume、AML 注入、真实超温、reboot/shutdown notifier）与 M2 carry-over（旧栈恢复演练等）保留；旧栈保持卸载，不恢复。
- 不宣称 M2/M3/M4 完整通过；M4 真机部署/soak/rollback 须在独立 verifier 复核与 `docs/authorization.md` 授权后另轮执行。
