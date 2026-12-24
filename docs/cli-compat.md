# CLI 兼容对照矩阵（P6-CLI-1 Phase 1；旧 `sv` → `sv-next`）

> 状态（2026-12-24）：仅离线实现/测试/证据/文档 + 独立 commit（Phase 1；**不部署/不安装/不改在线系统**）。P6-CLI-1 尚无独立 L2 verifier（待复核）；不宣称 verifier PASS、P5 全量/M0–M6 全部完整通过或旧 waivers 关闭。当前在线仍为 P5-8 部署的 `sv 0.2.0-3`（`/usr/bin/sv --version`=`sv 0.2.0`、`/etc/sv/config.toml` sha `8648d4a9…`、MainPID 78701 健康）；新离线包为 `sv 0.2.0-4`（`ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb`）。旧仓库 `/root/sv1/sv` 仅只读参考（`4b517f6f…`，未改）；旧语义摘录见 `ec/evidence/p6/cli-old-semantics.txt`，对照矩阵证据见 `ec/evidence/p6/cli-compat-matrix.txt`。

## 1. 架构差异（不可直接用旧调用方式覆盖的部分）

旧栈：`sv` CLI + socket `/run/sv/control.sock` → `sv-hw` 执行器（root + `acpi_call` 写 EC）+ root shell 哨兵 + `sv-tray`；多进程/多单元。新栈：单一非特权 `sv daemon`（systemd `sv.service`，User=sv；hwmon/EPP/no_turbo sysfs 唯一写者）+ 一个 `sv` CLI（直接读 sysfs/config/state，写 config/意图文件并 `systemctl reload sv`）。因此下列旧接口/形态为**故意不兼容**（技术理由 + 受影响调用 + 迁移建议）。

| 旧项 | 旧行为 | 新行为/现状 | 技术理由 / 迁移 |
|---|---|---|---|
| `sv-hw` 执行器、`/run/sv/control.sock`、RPC | CLI 通过 socket 发请求，`sv-hw` 写 EC（含 `acpi_call`） | 删除；无 socket/RPC；单 daemon 经 hwmon 写 | 单 EC 写者安全模型；调用方改用 `sv` 命令或 `sv doctor`/`sv status --json` |
| root shell 哨兵、`acpi_call` | 哨兵根脚本 + ACPI EC 邮箱 | 删除（在线无 `acpi_call`/`/proc/acpi/call`）；hwmon 权限规则 | 去掉根脚本与 ACPI 邮箱写路径；只读/权限 udev 规则保留 |
| `sv-tray` 托盘、旧全屏 TUI 菜单按键 | 终端全屏/按键刷新（`sv` 在 TTY 起 TUI；`sv-tray` 独立） | 无 `sv-tray`；裸 `sv` 在 TTY 起线性行模式菜单（stdin/stdout 均 TTY 才起）；无 raw mode/按键 | 新菜单不依赖终端控制序列；托盘延后（历史 defer 保留） |
| 旧 daemon 选项 `--socket` / `--heartbeat` / `--config` / `--once` / `--max-ticks` / `--shadow` | 全局 daemon 选项可在任意位置 | 不支持（新 CLI 报 unknown flag exit 2）；`sv daemon` 无参由 systemd 启动，路径固定（测试注入 `Paths`） | 单 daemon 由 systemd 管理、无第二写者/影子/一次性决策路径；调试用 `sv status/doctor/policy`/测试 mock |
| 裸 `sv`（stdin/stdout 非 TTY，如管道/重定向/systemd） | 旧：进入 daemon（`sv | cat` 仍是 governor） | 新：非 TTY 打印帮助并 exit 2（不启动 daemon）；TTY 才进行模式菜单；`sv daemon` 才是显式守护进程入口 | 防止脚本误用/误启第二写者；旧脚本请改用 `sv daemon`（仅 systemd）或显式子命令 |
| 旧 status/policy/doctor/sensors JSON 形状 | 旧 `reply`/快照/执行器形状（如 `{"reply":"status",...}`、`policy` 旧快照、`sensors` 已是 JSON 或降级对象、`doctor` 旧 checks 列表） | 新统一 envelope `{schema_version, ok, command, data}`（errors 为 `{schema_version,ok:false,command,error:{code,message}}`）；data 字段按新模型（config/telemetry/state；policy `control/tier/turbo/sources/effective_tier/...`；doctor `healthy/checks` 18 项；sensors telemetry 字段） | 单 daemon/无执行器/无 socket；旧消费者需改为读 `data` 或旧 JSON 别名（仅部分 read 别名，见 §3） |
| 旧 `doctor` 检查项/文本 | 旧 executor/socket/unit/EC 检查项 | 新 18 项（config/hwmon/ownership/errors/watchdog_timeouts/thermal_trips/die_source/last_reason/state/rapl/no_turbo/heartbeat/temps/curve/pl/vendor_perf/intent/epp），exit 1 当不健康 | 新架构检查面；旧脚本按 `data.healthy`/`checks` 阅读 |
| 旧 `config` 输出（旧 INI 解释） | 打印旧 `sv.conf` 生效值 | 新 `sv config` 打印新 TOML config；`sv config migrate` 迁移旧 INI（默认 `/etc/sv.conf` → `/etc/sv/config.toml`） | 新配置格式；迁移保留旧文件/备份策略 |
| 旧命令权限（socket 写 gate：root/sv） | 写命令经 socket root/sv 权限拒绝/允许 | 新 CLI 写 `/etc/sv/config.toml`、意图文件并 `systemctl reload sv`（需相应文件权限/特权）；daemon 仍是非特权单写者 | 无 socket 权限层；系统部署通过文件权限/systemd 控制 |
| 旧 `turbo` 拒绝语义 | 电池/`mode=system`/`tier=auto` 等组合 CLI 直接 exit 4 拒绝 | 新 CLI 写意图/config 并 reload（不复制旧 CLI 拒绝表）；daemon 内 turbo guard 仍按电池/温度/模式强制安全值 | 安全执行在 daemon policy/guard 层；旧脚本若依赖 exit 4 需改查 `sv policy`/`sv doctor` |
| 旧 `off`/`on`/`autostart` | 停/启多个旧单元、tray 用户单元、autostart set | 新仅 `sv.service`（`off` stop、`on` reset-failed+start、`autostart on/off` enable/disable、`status` 只读 `is-enabled sv.service`）；无 tray 单元/登录项字段 | 单 daemon/单单元 |
| 旧 `sv pl --clear` / `--reset` 硬件语义 | `--clear` 交还 0xCA/0xCB + 退出 0xFF + 释放 fan/curve 继续循环；`--reset` 重放系统 profile | 新 ABI 无 PL-only 固件交还：`--reset` 写 `[pl] mode="auto"`（保留 `vendor_perf`）+ 清 manual-fan marker + reload；`--clear` 写 `mode="auto"` + `vendor_perf=false` + 清 marker + reload（安全映射：退出 vendor 0xFF、回 auto 包络、managed 循环继续）；真正全交还固件用 `sv firmware on` | 模块只接受 3..=20 pair 写或 ownership=firmware 全交还，拒绝 0/0xFF；`--clear` 不能直接无保护 sysfs 交还（详见 `docs/decisions/2026-12-24-cli-compat.md`） |
| 旧完整退出码集 | 0 ok / 1 error / 2 usage / 3 unreachable / 4 refused | 新 0 ok / 1 unhealthy(doctor) / 2 usage 或 invalid config / 3 I/O 或 service failure；无 3=executor unreachable、无 4=executor refused | 无执行器/socket；见 §4 映射 |
| 旧 `sv mode`/`firmware` 仅写 mode 意图文件 | `on`=system、`off`=sv（仅 policy 文件写入，不直接改 config） | 新同时写 config `firmware_handback` + mode 意图文件并 reload（双写）；`on/off/system/sv/status`/无参读均支持 | 新 config+intent 一致模型；旧方向映射保持：on/system→true/system，off/sv→false/sv |

## 2. 低成本兼容项（本轮实现并测试）

| 项 | 状态 | 说明 / 测试 |
|---|---|---|
| A1 无参读取 | 已实现 | `sv tier`、`sv turbo`、`sv firmware`、`sv firmware status`（以及 `mode`/`mode status`）不再 exit 2；读取有效值：合法意图文件覆盖 config、文件 missing 回落 config、非法文件 fail-closed `invalid_config` exit 2；支持 `--json`、`--kv`。测试：`p6_cli::a1_...`、`p2/p3` 回归 |
| A2 `mode` 兼容 | 已实现 | `mode` 同时接受 `system`/`sv`（旧）与 `on`/`off`（新）；`system`/`on`→`firmware_handback=true`+意图 `mode=system`；`sv`/`off`→`false`+意图 `mode=sv`；`firmware` 也接受 `on|off|system|sv`；`status`/无参读；`firmware` 文本读输出 `on|off`，`mode` 文本读输出 `system|sv`；`--json` data 同时含 `firmware` 与 `mode`；dry-run 零写；写 config+intent 双写及 config 写失败 fallback 保持。测试：`p6_cli::a2_...` |
| A3 不对称手动 PL | 已实现 | 配置 `[pl]` 支持 `mode="manual"` + `watts=N`（对称）或 `pl1=A`+`pl2=B`（各 3..=20；相等规范化为 `Manual(w)`）；CLI `sv pl N M` 不对称（`sv pl N` 对称）；`config_json` additive 输出 `pl1`/`pl2`（对称含 `watts`）；daemon 先校验 pair 再写 `panasonic_pl1_w`→`panasonic_pl2_w`；battery/unknown 每值 cap 10 W 且 ≥3；旧模块无 pair 属性 fallback `power1_cap` 写 `min(pl1,pl2)`；manual 重发 timer 保持；手工 TOML 显式 `vendor_perf=true`+manual fail-closed；CLI 设置 manual 时若 `cfg.vendor_perf=true` 显式置 `vendor_perf=false` 并报告 `vendor_perf_disabled=true`（JSON+文本）。测试：`p6_cli::a3_...`、`p6_daemon::a3_...`（含 battery/resend/fallback/failure） |
| A4 `pl --reset` / `--clear` | 已实现（安全映射） | 见 §1 与决策文档；dry-run 零写/不删 marker/不 reload；JSON/text 记录 reset/clear、auto、marker_cleared、vendor_perf_before/cleared。测试：`p6_cli::a4_...`、`p3_cli_read::pl_read_reset_clear_...` |
| A5 菜单补齐 | 已实现 | 线性菜单新增 `policy`/`sensors`/`config` 只读、`tier`/`turbo` 无参读与写、`firmware`/`mode` 读与写、`pl` 无参读+`auto|N|N M|reset|clear`、`fan-profile` 无参读、`autostart`/`autostart status` 只读；`off`/`on`/`autostart on|off` 确认门控：裸命令只打印需 `confirm` 提示、绝不调 runner；仅 `off confirm`/`on confirm`/`autostart on|off confirm` 调 CLI；`--dry-run` 下全部零 service 调用；EOF/空行/未知输入零写。测试：`p6_cli::a5_...`（3 个）、`p3_menu` |
| A6 `sv ctl <cmd>` 前缀别名 | 已实现 | 低风险 dispatcher 别名：`sv ctl <command> ...` 等价 `sv <command> ...`（去掉首词 `ctl`；`sv ctl` 无命令 exit 2）；帮助文本说明。测试：`p6_cli::a6_...` |
| A6 旧读 `--json` 顶层别名字段（additive） | 已实现 | 仅读形式附加在 envelope 根顶层（`schema_version/ok/command/data` 保留；写命令保持新 shape）：`tier`/`intent` 读 → `intent` + `tier`；`firmware`/`mode`（含 `status`）读 → `firmware` + `mode`；`turbo` 读 → `turbo` + `effective` + `source` + `error`；`pl` 读 → `pl1` + `pl2` + `known` + `mode`。`--kv` 仍为 data 扁平 KV。测试：`p6_cli::a6_...`、`a1_...` |
| 保留旧命令名/别名 | 已保留 | `sv intent` 仍为 `tier` 别名；`sv mode` 仍为 `firmware` 别名；`sv help <cmd>` / `sv <cmd> --help`；`completions` 含全部命令；`--dry-run` 保持 |

### 旧读 `--json` 顶层别名映射细节

- `tier`/`intent` 读：`intent` 与 `tier` 都为有效 tier 名称（`auto|power-saver|balanced|performance`），`data.source`=`missing|file`，`data.tier` 保留。
- `firmware`/`mode` 读：`firmware`=`on|off`，`mode`=`system|sv`（映射：`on`↔`system`、`off`↔`sv`）。
- `turbo` 读：`turbo` 为有效值（文件合法覆盖 config / missing 回落 config）；`source`=`missing|file`；`error` 成功为 `null`（非法文件 fail-closed error，与旧 exit 0 + error 字段不同，见映射）；`effective` 按旧 `effective_turbo` 方向映射：当有效 mode=`sv` 且有效 tier=`auto` 时为 `auto`，否则为有效 `turbo` 值（`on|off`）。
- `pl` 读：`pl1`/`pl2`/`known`/`mode` 从观测/有效值映射：观测 `vendor_perf=on` → `mode="vendor"`、`pl1=null`/`pl2=null`、`known=true`；观测 pair 任一为正 → `mode="envelope"`、`pl1`/`pl2` 为观测值、`known=true`；观测 pair 均为 0 → `mode="none"`、`pl1=null`/`pl2=null`、`known=true`；无观测 pair（hwmon 缺失）→ 回落有效 limits 数值、`mode="envelope"`、`known=true`。`data.legacy` 保留同内容，`data.effective/observed/config` 保持新 shape。

## 3. 配置/ABI 对照（CLI 相关）

- `[pl]` 合法形态：`mode="auto"`（可带 `vendor_perf`，不能带 `watts/pl1/pl2`）；`mode="manual"` + 恰好一种：`watts=N`（3..=20）或 `pl1=A`+`pl2=B`（各 3..=20）；`pl1==pl2` 序列化为 `watts=w`，不等序列化为 `pl1`/`pl2`；混合/只写一个/auto+pair/越界/0/0xFF/非整数/显式 `vendor_perf=true`+manual 全部 fail-closed。
- `config_json` `pl` 字段 additive：auto→`{mode,vendor_perf}`；symmetric manual→`{mode="manual",watts,pl1,pl2,vendor_perf}`；pair→`{mode="manual",pl1,pl2,vendor_perf}`（省略 `watts`）。旧消费者读 `mode`/`watts`（对称）继续可用。
- 新 CLI 文本 read 值：`tier` 输出 tier 名称；`firmware` 输出 `on|off`；`mode` 输出 `system|sv`；`turbo` 输出 turbo 值；`pl` 输出 `pl config: … / observed: …`（既有风格）。

## 4. 退出码映射表

| 场景 | 旧 `sv` | 新 `sv` |
|---|---|---|
| 成功（含只读） | 0 | 0 |
| 健康检查不健康（doctor） | 1（error）/健康检查旧语义 | 1（`healthy=false`） |
| 使用错误/参数非法/配置非法 | 2（usage）/ 1（error 类含文件无效） | 2（`invalid_argument` / `invalid_config`） |
| 意图文件非法（旧 tier/mode/turbo 读） | 1（error） | 2（`invalid_config`，fail-closed） |
| 执行器/socket 不可达 | 3 | 无对应（无 socket/执行器）；systemd/service 或 I/O 失败为 3（`service_error`/`io_error`/`reload_failed`） |
| 执行器理解但拒绝（旧 turbo/pl 等安全拒绝） | 4 | 无 4；CLI 参数拒绝为 2，daemon 安全策略在运行期防抖/拒绝（`policy`/`doctor` 可查） |
| 新 CLI 写后 reload 失败 | — | 3（`reload_failed`） |

## 5. 未验证 / 保留

- P6-CLI-1 尚无独立 L2 verifier；Phase 2 部署 `0.2.0-4` 与真机验证待 verifier PASS 后另由用户触发/独立契约。
- 真机 `sv ctl`/旧别名在真实硬件栈上的调用冒烟、真实 `/etc/sv.conf` 迁移、`pl --reset/--clear` 真机权限/行为、菜单真机交互/确认门控、`mode`/`firmware` 真机写与 reload 行为、失败/回退演练等均**未执行**（Phase 1 全程零系统写/零真实 `sv` 写命令）。
- 真机 vendor `0xFF`/staging 8 核触发仍未验证/暂缓；RTC/suspend/电池/边沿、M6-3/M6-4、RPM/Arch 实际构建、`systemd-analyze security`、live A/B、旧栈恢复、acpi-call/额外内核/MOK、`cli.rs`/`daemon.rs` 拆分等历史 waivers/未验证项全部保留。
- 不宣称 P6-CLI-1 verifier PASS/P5 全量/M0–M6 全部完整通过/旧 waivers 关闭。
