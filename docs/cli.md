# sv CLI 参考（M4 离线 + M4-6 真机实测；P2 策略层；P3 完整用户可见命令面；P4 观察项小修）

> **状态边界（当前，2026-12-24，P5-3B/P5-3B-2 后；P5-1/P5-2/P5-3A/P5-4A 历史保留；P5-3B 尚无独立 L2 verifier）**：当前 live boot `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`/MainPID **875**，AC=1，managed/balanced/17/17/no_turbo=0/errors clean/doctor 18/18，只读 CLI status/status --json/--version exit0（`sv 0.1.0` 已知常量）。M0–M6 历史结论/waivers 保留（M4 最终 PASS 按“通过 + 明确保留 waiver/carry-over”收口；M6D 56 cold boot 关闭 cold boot 时序 waiver；M6-3 NOT MET/M6-4 PARTIAL 等保留；不宣称 M0–M6 全部完整通过）。**P2 离线实现 + P2 独立 verifier FAIL 修复轮 8 项已获 verifier PASS**（`e25887e`，161 tests）。**P3 纯离线实现/测试/离线门禁并已获独立 verifier PASS（`f1cb3f0e510b83b23159a737ca255b439b621052`，179 tests，无阻塞；保留未真机部署、未真机运行真实 daemon 写路径边界）**：完整用户可见命令面、交互菜单 `menu`、`overview --follow`、doctor 18 项、`preset`/`completions`/`probe`/`off`/`on`/`autostart`/`restore`/`config migrate`/`fan-speed` 与意图控制 CLI；全部测试使用 mock backend/临时目录/注入时钟/注入 runner，不调用真实 `systemctl`（仅 `userspace/src/service.rs` 内唯一 `Command::new("systemctl")` 供生产 `run_fs`）；`systemd/config.toml` 未改且与 `Config::default().to_toml()` 逐字一致。**未验证=真机/部署**；P3 详见 `docs/gates.md` 与 `ec/evidence/p3/`。 **P4（纯离线 + 修复轮；独立 verifier PASS `8fd345c`，183 tests；P4 纯离线、真机升级/切换由 P5-1 执行）**：P3 观察项小修完成——意图文件/manual marker `FsBackend::write_atomic` 改 `create_new`/O_EXCL + 唯一后缀 `.{name}.tmp.{pid}.{nanos}.{counter}` + `AlreadyExists` 有限重试（保留同目录 sync+rename+权限 0664、失败清理、不破坏原目标；MockBackend 回退记录写入；不用于 sysfs/proc），tmpfiles 仅目录不预创建 `manual-fan`（`fan-speed` 按需原子创建 0664、`fan-speed 0` 删除、空文件仍 `Invalid`）、doctor `pl`/`vendor_perf` 属性缺失可接受但存在读失败/非法/越界不健康、命令级 flag 严格校验（不适用 exit2）；测试 **183 passed**（P3 179 + 4 P4 tests：`p3_fixes.rs::fs_backend_atomic_write_intent_and_marker`、`p3_fixes.rs::fs_backend_atomic_write_unique_temp_and_retry`、`p3_fixes.rs::command_scoped_flags_rejected_when_misplaced`、`p3_doctor.rs::doctor_pl_and_vendor_read_errors_are_unhealthy`）；无新 CLI 命令；Debian `preinst` 清理旧 `panasonic-ec/0.1.0` 后 postinst 仅断言并在默认配置时调用 `config migrate --from /etc/sv.conf --to /etc/sv/config.toml.migrate.$$`（失败非致命告警、保留旧文件/配置、不覆盖已改新配置；P5-1 真机升级时 `/etc/sv.conf` 不存在未触发真实迁移）。P3 历史说明保留。**P5（2026-12-23）**：P5-0 离线终检（183 tests、`m3`/`m4` 离线门禁通过）+ P5-1 真机升级/切换与只读验证完成（`sv 0.1.0-2`→`sv 0.2.0-1`/`panasonic-ec/0.2.0`；P5-1 已获独立 L2 verifier PASS `29df6b05...`，父 `8fd345c...`，无阻塞；P5-1 时点 MainPID 196762；`/usr/bin/sv --version` 实际输出 `sv 0.1.0` 为 P3/P4 已知 CLI 常量、记录不判失败）；**P5-2 受控写 EC 专项真机验证完成并已获快速独立 verifier PASS（最终提交 `f488fb10ff1ec74c3de0264e38ff97ff91211205`，父 `a74b4d76c7f7a4b8c29ac1d5472e668333f68fff`；历史链 `29df6b0`/`8bfd8e1`/`a74b4d7`/`f488fb1`；初始 FAIL 仅文档/证据汇总事实准确性 → VFIX 修正（`p5-2-verifier-fix.txt`）→ 快速 verifier PASS 历史保留）**：P5-2-A 授权/预检/回退计划；P5-2-B step 0–4 通过 + 一次非计划 watchdog 停止线事件如实记录（操作间隔问题、B 原始记录保留）；P5-2-B2 单脚本连续执行（42 次 heartbeat 写全 exit0（41 条 HB 日志 + 1 条显式 WRITE heartbeat=1）；40 条 HB gap 记录最大 1284 ms（无 >15 s 间隔）；B2 共 44 条 WRITE = 19 exit0 + 25 预期拒绝（18 PL 非法 + 2 bogus/ON + 2 vendor-on EPERM + 3 FIRMWARE EPERM））补齐 steps 5–7 + 计划 step 8：PL 双值/`power1_cap` 兼容/18 次安全非法写零写、vendor on/off 交互/幂等/非法拒绝、显式 handback + FIRMWARE 拒绝、计划 watchdog 精确 +1、`CEFM/EPLE/PEN1/PEN2` 仅只读属性/AML 观测（不称 `0x79` 读回），未发送 PL 0/0xFF/255；**P5-3A 结果 PARTIAL（执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL））**：A-0 授权/只读预检/回退计划（零写入）；A-1 s2idle suspend/resume 56 s/FIRMWARE hold/显式 SIGHUP 恢复通过，但 **RTC 自唤醒未确认/失败**（IRQ1 i8042/serio0 键盘源提前唤醒、未二次 suspend；停止线安全恢复 PID 236232）；A-2 MANAGED `rmmod` 交还 PASS（201 ms <15 s、exit0/无残留/dmesg clean、不伪称读回 handback）；P5-3A-2 时点 MainPID 239680。**P5-4A（2026-12-23，独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点）；post-commit 外部 llama-server 269881 22:19:54→22:21:40 thermal trip/safety-hold；IR-1 首次恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束关闭后 IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））**：A-0 授权/只读预检/回退计划（零写入）；A-1 正常回滚 `0.2.0-1`→`0.1.0-2` 成功（旧栈 PID 259140、旧 0.1.0-2 ABI 无 `panasonic_pl1_w`/`pl2_w`/`vendor_perf`、doctor 11/11）+ 重装 `0.2.0-1` 成功（P5-4A-1 时点新栈 PID 261676、doctor 18/18）+ 已安装 CLI `sv config migrate` 临时文件迁移验证成功（`/tmp/p5-4-mig-1K0Vtq`；dry-run 零写；actual 生成 target/`old.conf.bak` 且 old 保留；target 与 dry-run `toml` 字节一致、`tomllib` 解析通过；`skin_gate_c=42`/`skin_gate_hyst_c=3`/`die_reflex_c=92` 等于 Config 默认值 42/3/92，`to_toml` 省略默认值属正常映射非忽略；`/etc/sv/config.toml` sha 未变、`/etc/sv.conf` 始终不存在）；无停止线/无 failure 文件。P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点），高严重度；post-commit 外部 llama-server 269881 于 22:19:54 启动→22:21:40 thermal trip/safety-hold；IR-1 首次恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束关闭后 IR-2 只读确认无外部负载/温度安全，恢复成功、5 次稳定采样排除 errors/EBUSY/跳变，无停止线触发）。P5-4A-IR-2/P5-4B 时点 live MainPID **284949**（IR-2 恢复后；P5-4A-1 时点 261676；P5-3B-2 后当前 live boot 702e5fdc/PID 875）`sv:sv` 无 CAP、active+enabled/managed/balanced/17/17/quiet/vendor off/no_turbo=0/errors clean/doctor 18/18、config 默认 sha `c2b9c0b1...` 未变、无 `acpi_call`、旧资产未变（历史 P5-1 196762/P5-2-B 205150/P5-2 final 212268/P5-3A-1 236232/P5-3A-2 239680/P5-4A-1 回滚旧栈 259140 为各自时点）；真机只读 CLI smoke 在 P5-1/P5-2/P5-3A-2/P5-4A-1 后均成功（`status --json`/`doctor --json`（18 checks）/`doctor` 文本/`overview --json`/`sensors --json`/`policy --json`/`probe --json`/`config --json` 均 exit0）；回退未触发（无 `p5-2-rollback.txt`/`p5-3-rollback.txt`；P5-4A 为计划内正常回滚演练并已重装回 0.2.0-1）；`sv menu`/`overview --follow`/`off`/`on`/`autostart` 真实交互未执行；P5-3B 当时未做（后续 2026-12-24 已只读验收，尚无独立 L2 verifier），P5-4 其余（soak/负载等）/真机交互/负载/真实超温/ACPI 失败注入/真实 `/etc/sv.conf` 迁移/回滚失败恢复/回退演练未验证；**P5-4B 受控 CPU 负载 soak 已尝试（2026-12-23；P5-4B-1；目标 1800 s）：transient unit `sv-p5-4b-soak.service`（8× `yes` + 1 s 独立自动停止线监控）停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）（11 样本；max skin 27250/VR 34450/die 49000 m°C；errors 全程 clean；无 thermal trip/无需恢复；自负载清理无残留；停止后 live 同 PID 284949 健康/doctor 18/18/config sha 未变）；soak 未达 1800 s，不得宣称达标/P5-4B PASS/M6-3 waiver 关闭；M6-3 30–60 min 长时 soak waiver 保留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）；未重跑第二轮**；**M6-4 RTC 自唤醒 waiver 仍未关闭**；不宣称 P5-4B/P5-4A 全量/P5-3/P5 全量通过或旧 waivers 关闭；证据 `ec/evidence/p5/`。

## 1. 入口与命令表（P3；P4 命令级 flag 校验）

`sv` 二进制（`userspace/src/main.rs`）：
- `sv daemon`：运行 daemon（M4-6A/6B 真机已运行；额外参数退出 2）。启动/tick/shutdown 失败退出码 **2**（systemd `RestartPreventExitStatus=2`）；正常 SIGTERM/SIGINT shutdown 退出 0；SIGHUP reload 失败只记录并继续等待。
- `sv menu`：显式进入线性交互菜单（std-only，无 raw mode/无新依赖/无托盘）；裸 `sv` 在 TTY（stdin+stdout 均为终端，`std::io::IsTerminal`）进入菜单；非 TTY 保持既有打印帮助并退出 2。
- `sv --help`/`-h`/`help [command]`/`<cmd> --help`：帮助退出 0（未知帮助主题 exit2）；`sv --version`/`-V`：输出 `sv 0.1.0` 退出 0。
- **命令级 flag 严格校验（P4）**：非全局 flags 仅允许所属命令：`--all` 仅 `doctor`；`--follow`/`--watch`/`--interval` 仅 `overview`；`--reset`/`--clear` 仅 `pl`；`--ec` 仅 `probe`；`--from`/`--to` 仅 `config migrate`（`config --from`/`config --to` 无 `migrate` exit2）。不适用组合（如 `status --reset`、`doctor --follow`、`pl --ec`、`sensors --all`）exit2（human stderr 或 `--json` error envelope `invalid_argument`）；`--dry-run` 为全局 flag（任意命令可用），`--json`/`--kv`/`-h/--help`/`-V/--version` 全局；既有合法用法不回归。
- 其余命令由 `userspace/src/cli.rs` 的命令表 `COMMANDS` 驱动 dispatch/help/completions；`run_fs` 使用 `FsBackend`+默认路径，reload 经 `service::default_reload`（`systemctl reload sv` → 单元 `ExecReload=/bin/kill -HUP $MAINPID` → SIGHUP）；`off`/`on`/`autostart` 经注入 `ServiceRunner` 调 `systemctl`，测试一律 mock runner。

全局标志（任意位置）：`--json`、`--kv`、`--dry-run`、`-h/--help`、`-V/--version`。
- `--json` 与 `--kv` 同时出现 → `invalid_argument` exit2。
- `--dry-run`：写命令不写文件、不删/写 marker、不 reload、不调用 service runner，输出计划/预览与 JSON `dry_run:true`；读命令接受但无副作用（`overview --follow` 与 `--json`/`--kv` 冲突 exit2）。
- 未知 flag/命令 exit2；未知命令给出近似建议（如 `statsu` → `did you mean 'status'?`）；错误文本到 stderr，`--json` 错误 JSON 到 stdout。

| 命令（别名） | 参数 / flags | 类型 | 行为摘要 |
|---|---|---|---|
| `overview` | `[--follow [--interval N]\|--watch]`，`--json`/`--kv` | 读 | 人类摘要行+详情（config/policy/telemetry/state：tier/effective/control/fan/curve/双 PL/vendor/temps/功率 CPU owner/errors/PPD 只读）；JSON `data{line,details}`；`--follow` 默认 5 s、范围 1..=3600、`--watch` 同义、`--follow` 与 `--json/--kv` 冲突 exit2、非法/越界 interval exit2；生产循环每次追加完整块（无控制码），Ctrl-C 走默认 SIGINT 终止（不新增 unsafe）；可注入时钟/输出/帧数 `overview_follow_with` |
| `status` | `--json`/`--kv` | 读 | 保留既有 `data.config/telemetry/state` 与文本前缀；telemetry additive `observed_pl1_w`/`observed_pl2_w`/`observed_vendor_perf`；`--kv` flat 键 |
| `sensors` | `--json`/`--kv` | 读 | 温度/遥测/双 PL/vendor/errors/RAPL/no_turbo/PPD 只读；缺 hwmon → 输出 `degraded:true` 数据并 exit3 |
| `doctor` | `[--all]`，`--json`/`--kv` | 检查 | 18 项 checks（见 §3）；healthy exit0 / unhealthy exit1；文本 `healthy:` + `check <name>: ok\|FAIL`；`--kv` 为 `healthy=...`、`checks.<name>=true\|false`、`ppd_maybe=...` |
| `policy` | `--json`/`--kv` | 读 | 只读有效 control/tier/turbo/intent sources/manual marker/on_ac/effective_tier/desired_no_turbo/desired_lever/errors/ppd_maybe；缺/非法意图仍 exit0 并带 source/error；marker 用 backend 只读 `/proc/uptime`+`boot_id` 与 P2 `classify_manual_fan` |
| `pl` | 无参只读；`auto\|N`；`N M`（仅 N==M）；`--reset`/`--clear`；`--dry-run` | 读/写 | 无参显示 config/effective(双值)/observed 双值；`N`/`N M`(3..=20) 写 config；`--reset`/`--clear` 写 `PlMode::Auto`（无直接硬件/root 写）；dry-run 零写 |
| `fan-profile` | 无参；`list`；`quiet\|cool`；`--dry-run` | 读/写 | 读配置+观测 claim+marker；`list` 列 cool/quiet；`quiet\|cool` 写 config fan mode 并清 manual marker + reload（dry-run 不写/不清/reload 不调） |
| `fan-speed <0-100>` | `--dry-run` | 写 marker | 1..=100 经 backend 原子语义写 `Paths.manual_fan_file`：`boottime=<floor uptime>\nboot_id=<boot_id>\nspeed=N\n`（兼容 P2 `classify_manual_fan`）；0 删除 marker；不写 config、不 reload；dry-run 零写；非法/越界 exit2；缺 `/proc` 文件 exit3 |
| `restore` | `--dry-run` | 写 | 写默认 config（`firmware_handback=true`）、意图 `tier/mode/turbo=auto/system/auto`、删 marker、非 dry-run reload；不停服务、不改 autostart；JSON `data.steps`；dry-run 计划零写 |
| `tier`（`intent`） | `auto\|power-saver\|balanced\|performance`，`--dry-run` | 写意图+config | 写 `/var/lib/sv/tier`；config 可写时原子写 config + reload 保持既有 `data.config`/reload/退出码；config 写失败但意图已写成功 → 成功、不 reload、`intent_written=true`/`config_updated=false`；既有 config 非法仍 exit2；dry-run 两者不写不 reload |
| `firmware`（`mode`） | `on\|off`，`--dry-run` | 写意图+config | `on`=交还固件 `firmware_handback=true` + mode=`system`；`off`=收回控制 `false` + mode=`sv`；双写/fallback/dry-run 同 `tier`；既有 JSON `command` 归 canonical `firmware` |
| `turbo` | `auto\|on\|off`，`--dry-run` | 写意图+config | 写 `/var/lib/sv/turbo` + config 双写（同上） |
| `preset` | `[quiet\|cool\|max]`，`--dry-run` | 写 config | quiet=balanced+quiet；cool=balanced+cool；max=performance+cool；无参列预设+当前；更新 config fan+tier 原子写+reload；不改 mode/vendor/PL；无效预设 exit2 |
| `config` | 无参/`--json`/`--kv`；`config migrate [--from PATH] [--to PATH] [--dry-run]` | 读 / 迁移 | 只读有效配置（含 toml）；migrate 调 P2 纯逻辑：默认 `/etc/sv.conf`→`/etc/sv/config.toml`，输出 plan/warnings/errors/backup 路径；冲突/计划错误 fail-closed exit2，IO exit3；dry-run 零写不建备份；不写系统 |
| `completions <shell>` | bash/zsh/fish（由 `completions.rs` 生成） | 输出 | stdout 静态脚本覆盖所有可见命令/别名（含 `menu`），不安装；未知 shell/missing exit2；脚本字面量 `bash` 仅存在于受控 `userspace/src/completions.rs` |
| `probe [--ec]` | `--ec` | 读 | 只读本地 hwmon/telemetry/state 适配；健康/可读 exit0 默认无输出；`--ec` 输出只读 JSON envelope 快照；缺失/不可读 exit3；不访问 socket/不写 EC |
| `off` | `--dry-run` | service | 经 runner `stop sv.service`；dry-run 只计划不调用；runner 失败 exit3；JSON `data{action,dry_run,steps}` |
| `on` | `--dry-run` | service | 经 runner `reset-failed sv.service` 后 `start sv.service`（顺序固定）；失败 exit3；dry-run 不调用 |
| `autostart` | `[on\|off\|status]`，`--dry-run` | service | 默认 status=`is-enabled sv.service`；on=`enable sv.service`；off=`disable sv.service`；JSON `data{units:{sv:...},steps}`；dry-run 不调用；status disabled 非零退出按 stdout 值解析；失败 exit3 |
| `menu` | `--dry-run`（透传操作） | 交互 | 线性交互菜单：overview/status/doctor/tier/preset/fan-profile/fan-speed/pl/firmware/turbo/restore/q；操作复用与 CLI 相同的库/语义（同 `execute_with_runner`），无效输入重提示，EOF 正常退出 0 不写；可注入输入输出/backend/reload/runner；生产 `sv menu`/TTY 裸 `sv` |
| `fan` | `auto\|quiet\|cool\|percent N`，`--dry-run` | 写 config | 既有行为保留 |
| `daemon` | 无参数 | 运行 | 见 `docs/daemon.md`（systemd 启动） |
| `help [cmd]` | — | 帮助 | 命令表驱动帮助 |

旧 M4 命令/退出码/JSON 形状/断言全部保留；新增字段仅 additive。旧命令 `fan` 与 `pl auto`/`pl N`/`tier`/`turbo`/`firmware` 既有测试断言不回退。菜单不提供托盘/GUI/DBus/raw mode。

## 2. 退出码与错误码

| 退出码 | 含义 |
|---|---|
| 0 | 成功；doctor healthy；menu 退出/EOF；probe 健康 |
| 1 | doctor unhealthy（检查未全通过） |
| 2 | 参数/未知命令/flag；`--json`+`--kv` 冲突；config 解析失败（`invalid_config`）；写命令参数/迁移冲突 fail-closed；`sv daemon` 启动/tick/shutdown 失败或多余参数 |
| 3 | `io_error`（配置/状态/backend 读取/迁移 IO、marker 写入等）、`reload_failed`（写 config 后 reload 失败，config/marker/意图已写入）、`service_error`（runner/systemctl 失败）、sensors 缺 hwmon/`probe` 缺失不可读降级 |

- 稳定 `error.code`：`invalid_argument`、`invalid_config`、`io_error`、`reload_failed`、`service_error`（P3 新增受控 service 失败码）；`not_found` 未使用。
- 成功 envelope：`{"schema_version":1,"ok":true,"command":"<canonical>","data":{...}}`；错误：`{"schema_version":1,"ok":false,"command":"<command>","error":{"code","message"}}`；`--json` 错误到 stdout（stderr 空），文本模式错误到 stderr；doctor unhealthy 为成功 envelope + `data.healthy:false` + exit1；`sensors` 缺 hwmon 为成功 envelope + `data.degraded:true` + exit3。
- `--kv` 成功输出平坦 `key=value` 行（嵌套用 `.`、数组用 `.0`；`null` 字面量），至少覆盖 `status`/`sensors`/`overview`/`policy`/`config`/`doctor`/`pl`/`fan-profile`（以及其余命令的通用 flatten）。`--kv` 与 `--json` 冲突 exit2。

## 3. doctor 18 项检查与旧项映射

`doctor` 保留原 11 项键/语义/文本格式/退出码并追加 7 项（均为 bool，`healthy = all(checks)`，`ppd_maybe` 仅只读信息不影响 healthy）：

| 键 | 判定 |
|---|---|
| `config` | config 存在且严格解析成功 |
| `hwmon` | 发现 `name=panasonic_ec` hwmon |
| `ownership` | telemetry ownership 可读 |
| `errors` | `acpi_errors==0 && invalid_temp==0` |
| `watchdog_timeouts` | `watchdog_timeouts==Some(0)` |
| `thermal_trips` | `thermal_trips==Some(0)` |
| `die_source` | `die_source==Some("ok")` |
| `last_reason` | `none/exit/resume/suspend/reboot` |
| `state` | `read_state` 返回 Ok（缺失→Ok(None) 通过；读取/解析错误 false） |
| `rapl` | `energy_uj` 与 `max_energy_range_uj` 可读 |
| `no_turbo` | `intel_pstate/no_turbo` 可读 |
| `heartbeat` | `ownership==managed` 时需 `heartbeat==1` 或 state `heartbeat_ok=true`；`firmware`/缺席可 ok |
| `temps` | `skin_c`/`vr_c`/`die_c` 三温度 present 且可解析/有限 |
| `curve` | observed curve 为 `cool`/`quiet`（raw 值合法）；缺失时 `ownership==firmware` 或 ownership 缺失可接受；非法/非预期不健康 |
| `pl` | `panasonic_pl1_w`/`panasonic_pl2_w` 若存在：各为 `0` 或 `3..=20`；旧 `power1_cap` 若存在：解析且 0 或 3..=20 W；缺失不失败；**P4：属性存在但读取失败/解析非法/越界 → 不健康（不得当缺失）** |
| `vendor_perf` | `panasonic_vendor_perf` 若存在必须 `on\|off`；缺失旧模块可接受；**P4：属性存在但读取失败 → 不健康** |
| `intent` | `/var/lib/sv/{tier,mode,turbo}` 缺失/合法为 ok；任一 invalid/读取错误/空 unhealthy |
| `epp` | 发现的 `cpuN/cpufreq/energy_performance_preference` 值均属 `performance\|balance_performance\|power` 且一致；无节点可接受（只读，不写） |

旧 ~17 项映射/删除理由：`executor`/`writer` → `hwmon`/`ownership`/`errors`；`units`/`socket` → 删除（新栈无 socket/旧单元，用 `state`/`ownership`/`heartbeat` 替代）；`heartbeat` → `heartbeat`；`pl_heartbeat` → `pl`；`policy` → `config`/`intent`；`epp` → `epp`；`turbo_guard` → `no_turbo`+`temps`；`privileges`/`deploy`/`versions` → 并入 `config`/`state`/`ownership`（真机权限/部署版本/P4/P5 检查留 P4/P5，离线不 root 探测）；`platform`/`platform_profile`/`power` → 顶层只读 `ppd_maybe` + `rapl`/`on_battery` 展示，不写 `platform_profile`。`doctor --all` 可接受（与默认相同输出）。

## 4. 写命令流程、意图与迁移

1. 读现有 config（缺失→默认；解析失败→`invalid_config` exit2 且不覆盖；读 IO→`io_error` exit3），参数校验，dry-run 结束。
2. `fan`/`pl`/`fan-profile`/`preset`/`restore`/`config migrate` 走 config/文件/后端，不直接写 sysfs；写 config 用 `Config::write_atomic`（临时文件+sync+rename，0644）后 reload；reload 失败 `reload_failed` exit3（配置已写入）。**P4 原子写语义（修复轮）**：意图文件 `/var/lib/sv/{tier,mode,turbo}` 与 manual marker `/run/sv-sentinel/manual-fan`（tmpfiles 仅建目录 `/run/sv-sentinel 2775 sv sv-ctl`，不预创建 marker；`fan-speed` 按需原子创建）经 `Backend::write_atomic`：`FsBackend` 用 `OpenOptions::new().write(true).create_new(true)`（O_EXCL）+ 唯一后缀 `.{name}.tmp.{pid}.{nanos}.{counter}`（std-only：SystemTime nanos + pid + 进程内 `AtomicU64` 计数），遇 `AlreadyExists` 有限重试（16 次）生成新后缀；保持同目录 temp+`sync_all`+`rename`+显式权限 0664，失败清理自建临时文件且不破坏原目标/不触碰旧可预测临时名；不用于 sysfs/proc；`MockBackend` 走 trait 默认回退 `write` 并记录写入。
3. `tier`/`intent`、`firmware`/`mode`、`turbo` 双写：先原子写意图文件（经 backend `write_atomic`），再写 config+reload；若 config 写失败但意图写成功 → 视为成功（exit0、不 reload、`data.intent_written=true`、`config_updated=false`）；意图写失败 → `io_error` exit3 且不写 config；dry-run 两者都不写、不 reload。
4. `fan-speed` 只原子写/删 `Paths.manual_fan_file`（不写 config、不 reload）；daemon 每 tick 读取执行，vendor on 下按 P2 `LeaveManual`（off→enable→pwm）处理。
5. `config migrate` 调用 P2 `migrate::migrate`（P4 中 Debian postinst 在默认配置时以 `--from /etc/sv.conf --to /etc/sv/config.toml.migrate.$$` 调用并仅在成功后 `mv -f`；失败非致命告警且保留旧文件/现有配置；CLI 语义不变）：旧缺失 no-op；目标存在/备份已存在且内容不同/计划错误 fail-closed exit2；IO exit3；dry-run 不创建/覆盖任何文件（含 backup）；成功先备份 `<old>.bak` 再原子写新配置，保留旧文件。
6. `restore` 写默认 config（`firmware_handback=true`）+ 意图 `auto/system/auto` + 删 marker + reload；不停止服务/不改 autostart。

## 5. 交互菜单与 overview --follow

- `menu`：启动打印 overview 摘要与帮助；命令：`o|overview`、`s|status`、`d|doctor`、`tier <value>`/`t <value>`、`preset <value>`/`p <value>`、`fan-profile quiet|cool|list`（`fan ...` 同义）、`fan-speed <0-100>`/`speed <0-100>`、`pl auto|N|reset|clear`、`firmware on|off`/`mode on|off`、`turbo auto|on|off`、`restore`、`?|help`、`q|quit`。操作经 `execute_with_runner` 走与 CLI 相同语义（同 backend/reload/runner/paths）；无效输入打印提示重提示、不 panic；EOF/非 TTY 正常结束 exit0 且不误写；`--dry-run` 透传为零写模式。无 raw mode/无新依赖/无托盘/GUI/DBus。
- `overview --follow`/`--watch`：`--interval N` 范围 1..=3600（默认 5），非法/越界 exit2；与 `--json`/`--kv` 冲突 exit2；生产每周期追加完整文本块（无控制符/转义序列），Ctrl-C 默认终止；测试用 `overview_follow_with` 注入 sleep/emit/帧数，不真实 sleep。

## 6. 示例（P3 离线可验证；未见真机）

```sh
sv overview --json
sv overview --kv
sv overview --follow --interval 5
sv status --json
sv sensors --json
sv doctor --json                  # healthy=0；unhealthy=1
sv doctor --kv
sv policy --json
sv pl --json
sv pl 12 --json
sv pl --reset --dry-run --json
sv fan-profile quiet --json
sv fan-speed 55 --json
sv fan-speed 0 --json
sv tier performance --json        # config + 意图双写 + reload
sv intent balanced --json         # alias → canonical command tier
sv mode off --json                # alias → canonical command firmware
sv turbo on --json
sv preset cool --json
sv restore --dry-run --json
sv config --json
sv config migrate --from /tmp/sv.conf --to /tmp/config.toml --dry-run --json
sv completions zsh
sv probe --ec
sv off --dry-run --json
sv on --dry-run --json
sv autostart status --dry-run --json
sv menu
```

## 7. 未验证边界

- **P3/P4/P5 边界**：P3 纯离线并获独立 verifier PASS（`f1cb3f0`，179 tests）；P4 纯离线 + 修复轮、独立 verifier PASS（`8fd345c`，183 tests），P4 真机升级/切换已由 P5-1 执行并只读验证；P5-1 独立 L2 verifier PASS（`29df6b05...`，父 `8fd345c...`，无阻塞）；P5-1 真机只读 CLI smoke 成功（`status`/`doctor --json` 18 checks/`doctor` 文本/`overview`/`sensors`/`policy`/`probe`/`config` 均 exit0，config 默认未改，`/usr/bin/sv --version` 输出 `sv 0.1.0` 为已知常量、记录不判失败）；P5-2 受控写 EC 专项完成并获快速独立 verifier PASS `f488fb1...`（历史 FAIL→VFIX→快速 PASS 保留），恢复后（当时 MainPID 212268）只读 CLI exit0；P5-3A 为 PARTIAL（s2idle suspend/resume 56 s/FIRMWARE hold/SIGHUP 恢复通过、MANAGED `rmmod` 交还 PASS、**RTC 自唤醒未确认/失败**、P5-3A-2 时点 live PID 239680、**P5-3A 执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL）**），P5-3A-2 恢复后只读 CLI exit0。**P5-4A（独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点）；post-commit 外部 llama-server 269881 22:19:54→22:21:40 thermal trip/safety-hold；IR-1 首次恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束关闭后 IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））已真机验证**：正常回滚 `0.2.0-1`→`0.1.0-2`（旧栈 PID 259140、旧 ABI、doctor 11/11）与重装 `0.2.0-1`（P5-4A-1 时点 PID 261676、doctor 18/18、只读 CLI exit0）成功；IR-2 恢复后（P5-4A-IR-2/P5-4B 时点）live MainPID 284949 只读 CLI exit0（P5-3B-2 后当前 live boot 702e5fdc/PID 875）；已安装 `/usr/bin/sv config migrate` 临时文件验证成功（`/tmp/p5-4-mig-1K0Vtq`；old.conf 0644 337 B sha `108ee9eb...`；dry-run rc0 零写/`dry_run=true`/`applied=false`/`new_written=false`/`backup_written=false`/`errors=[]`，warnings 含 `high`/`reset_band` retired + `socket` + `[other] custom` no-equivalent；actual rc0 `applied=true`/`new_written=true`/`backup_written=true`/`errors=[]`；old 保留 sha 不变、`old.conf.bak` 字节一致、target 0644 251 B sha `e096dfb8...` 与 dry-run JSON `toml` 字节完全一致（`cmp`/`diff` rc0）、`tomllib` 解析通过；映射 `low=45`/`gap_reset=31`/`reassert_cool=30`/`reassert_quiet=181`/`bootstrap_at="30,200"`/fan `pi`/`skin_trust=false`/pl manual `watts=12`；**`skin_gate_c=42`/`skin_gate_hyst_c=3`/`die_reflex_c=92` 等于 Config 默认值 42/3/92，`to_toml` 省略默认值属正常映射，不是忽略/不映射**；已安装 CLI `config` 无任意路径参数，target 校验以 dry-run TOML 相等 + `tomllib` 解析为准；`/etc/sv/config.toml` sha 未变、`/etc/sv.conf` 始终不存在、`/etc/sv` 无新增；`/tmp/p5-4*` 清理无残留；真实 `/etc/sv.conf` 迁移仍未验证）。**仍未真机运行 `sv menu`/`overview --follow`/`off`/`on`/`autostart` 真实交互**；postinst 真实 `/etc/sv.conf` 迁移未触发（`/etc/sv.conf` 不存在）、回滚失败恢复/回退演练未演练（正常回滚/重装已验证）、P5-3B 当时未做（后续 2026-12-24 已只读验收，尚无独立 L2 verifier），P5-4 其余（soak/负载等）未做（**P5-4B 受控 CPU 负载 soak 已尝试；停止线条件于 sample n=11（elapsed 10.969 s）满足 `rise10_die>=5000(49000-41000)`、自动停载；STOPLINE 日志 elapsed 11.418 s；10s 窗口按 10 样本索引≈10.6 s，精确 10s 窗口亦 ≥+7–8°C（触发有效）；soak 总结束/时长 12.195 s（unit wall 12.214 s）、未达 1800 s；无 trip/无需恢复/清理无残留；M6-3 长时 soak waiver 保留；后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）**）、**M6-4 RTC 自唤醒 waiver 仍未关闭**；不宣称 P5-4B/P5-4A 全量/P5-3/P5 全量通过或旧 waivers 关闭；P3/P4 waivers 保留。
- **保留历史已验证（M4/M6 真机）**：`sv status/doctor --json`、help/version、dry-run、非法参数 exit2、合法 `tier balanced` 原子写 config 0644 + `systemctl reload sv`、真实 sysfs 读取/权限、M6D 56 cold boot 后 healthy 等（详见 `docs/gates.md`/`docs/test-report.md`；48 已于 2026-12-23 07:59 purge，当前仅 56）。
- **仍未验证 / 风险（waivers 保留，逐项不宣称通过）**：cold boot 时序 waiver 已由 M6D 关闭，其余真实高负载/长时热 soak（M6-3 NOT MET）、M6-4 RTC 自唤醒/部分项（P5-3A-1 RTC 自唤醒仍未确认/失败，waiver 仍未关闭）、PPD 真实状态、电源切换、M3 G 跳过项（AML 注入/真实超温/reboot-shutdown notifier 等）、M2 carry-over/旧栈不恢复、RPM/Arch 实际构建、security 暴露项、MOK/Secure Boot、`tests/m3/check_static.py` 弱检查、其余硬件项；P4 离线系统集成/打包完成（含修复轮、独立 verifier PASS `8fd345c`），真机升级/切换已由 P5-1 执行并只读验证，真机回退/重装由 P5-4A 正常路径验证成功（旧栈 PID 259140 → 重装 P5-4A-1 时点新栈 PID 261676；purge 未执行；回滚失败恢复/回退演练未演练；P5-4A 独立 L2 verifier 结论 FAIL（仅 C 当时活机（P5-4A 时点）；post-commit 外部 llama-server 269881 22:19:54→22:21:40 thermal trip/safety-hold；IR-1 首次恢复 PID 279256 后外部并发写 CPU sysfs 致 EBUSY 保持安全 FIRMWARE；用户确认外部测试结束关闭后 IR-2 恢复健康 MainPID 284949（P5-4A-IR-2/P5-4B 时点））；后续已获独立 L2 verifier 复核 PASS（`86c8c928897883b2e5fab54d1599c24c5f3232f7`，父 `dcba7a1d81b44a89f5f1c924603d62fc3fed8434`；A/B/C/D PASS；仅 2 处低严重度非阻塞文档瑕疵已修；仅限 P5-4A+IR 范围））；P5-2 受控写 EC 子集完成并获快速独立 verifier PASS `f488fb1...`（真实超温/临界/ACPI 失败注入、真机 PL 0/0xFF/255、0x79 读回、pl_active 直接读回、真实 `/etc/sv.conf` 迁移、回滚失败恢复/回退演练均未验证；`CEFM`/`EPLE`/`PEN1`/`PEN2` 仅只读属性观测）；P5-3A 为 PARTIAL（s2idle suspend/resume 56 s/FIRMWARE hold/SIGHUP 恢复通过、MANAGED `rmmod` 交还 PASS；RTC 自唤醒未确认/失败、未二次 suspend；P5-3A-2 时点 live PID 239680；P5-3A 执行时点待独立 L2 verifier 复核，后续已获独立 L2 verifier PASS `3dba230...`（功能 PARTIAL））；P5-3B reboot/cold boot 当时未做（后续 2026-12-24 已只读验收，尚无独立 L2 verifier；见 P5-3B/P5-3B-2 记录）、P5-4 其余（soak 未达时长之外的其他项目/负载/加热/失败恢复/回退演练；**P5-4B 受控 CPU 负载 soak 尝试提前停止、未达 1800 s、M6-3 waiver 保留、后续已获独立 L2 verifier 复核 PASS（HEAD=d43dbbf...，父 113ca86...；P5-4B 执行/证据/文档 PASS；soak 未达 1800 s、M6-3 长时 soak waiver 保留；3 处低严重度瑕疵已于 P5-4B-P 修正：errata high_n 摘要按 raw n=1/8/9/10 high_n=1/high_maxc=1% 更正、仅 1% CPU 瞬态未连续≥80% CPU 10s 未触线，精确时点/窗口说明，tasks 旧进展已更新；P5-4A-P 文档修正/记录亦获 verifier PASS，P5-4A+IR PASS 86c8c92... 历史保留）**）与真实 `/etc/sv.conf` 迁移/回滚失败恢复/回退演练等未验证；P5-4A 已安装 CLI 临时文件迁移成功（`skin_gate_c`/`skin_gate_hyst_c`/`die_reflex_c` 等于默认值属正常省略）；P3 与 P5-1 独立 verifier 已 PASS（P3 未真机），不宣称 P5-4A 全量/P5 全量通过或旧 waivers 关闭。

- **P5-3B/P5-3B-2 已验证（2026-12-24）**：P5-3B/P5-3B-2（2026-12-24，新栈真机 reboot/cold boot 验收；L2 真机；重启后只读验收，零系统写入；**P5-3B 尚无独立 L2 verifier；AC 0→1 实时边沿切换未直接观测、不宣称该子项通过；历史 boot 63e43057 为电池启动 + 07:39:05 AC 接入/AC 运行态，非 AC 在线冷启动；不得宣称 P5-3B PASS/P5 全量/旧 waivers 关闭**）：
  - 电池档冷启动：boot `5592f300-a84e-4d1a-90d6-901d0d585683`（PID 853，power-saver/PL10/no_turbo=1/EPP=power）。
  - 历史 boot `63e43057-5a7a-4dd8-b5ca-8e91c072dec6`（PID 815）为电池启动（07:37:34 kernel `ACPI: AC: AC Adapter [AC] (off-line)`，07:37:36 anacron 因 `ConditionACPower=true` 跳过），约 07:39:05 才识别 AC，07:39:23 起 AC 运行态（managed/balanced/17/17/no_turbo=0/EPP `balance_performance`）已验证；仅作电池启动/AC 运行态证据，**非 AC 在线冷启动**；用户仅确认“有意重启”，独立日志证明 boot 早期 AC off-line。
  - AC 在线冷启动（P5-3B-2）：预授权调度 `shutdown -r +2`（计划 2026-12-24 07:57:50；实际 `uptime -s` 07:58:11，+21 s；journal 首条 07:58:14；上一 boot 63e43057 止于 07:57:52）；新 boot_id `702e5fdc-7eb1-4d33-b4b0-a342c5dbef9a`；kernel `7.0.0-56-generic`（`/lib/modules`、`/boot`、GRUB 仅 56，`GRUB_DEFAULT=0`）；**boot 早期 07:58:15 kernel `ACPI: AC: AC Adapter [AC] (on-line)`**（整 boot 唯一 AC Adapter 行、无 off-line），`ConditionACPower` 满足（anacron.service 07:58:17 正常启动未跳过），UPower line_power_AC online=yes，当前 AC=1/BAT1 Full/100/on_battery=false；systemd-modules-load 07:58:14 加载 `panasonic_ec` 早于 sv.service 07:58:17 Started；`sv.service` enabled/active+enabled/running/Result=success/NRestarts=0/ExecMainStatus=0/ConditionResult=yes；MainPID **875** `/usr/bin/sv daemon` `sv:sv` UID/GID 974，CapPrm/CapEff/CapBnd/CapAmb=0，NoNewPrivs=1，Seccomp=2，cgroup `/system.slice/sv.service`；无失败 unit/无 sv-p5/soak/pending/无 job；`sv 0.2.0-1`/`dpkg --audit` rc0/DKMS 仅 `panasonic-ec/0.2.0, 7.0.0-56-generic, x86_64: installed`/唯一模块 `.ko.zst` zst sha `a738f1a0...`/解压 `8e23f064...`/srcversion `7B7E06B9BE1E882C9734FB3`/vermagic 56/`heartbeat_timeout=15`；`/usr/src` 仅 `panasonic-ec-0.2.0` 与仓库一致；config sha `c2b9c0b1743bdc20102253e75d1fb07c08790be58ff70c6762456dd9e17c2d90` 未变 0644 root:root；`/etc/sv.conf` 不存在；`/var/lib/sv`+`/run/sv-sentinel` 2775 `sv:sv-ctl` 空；安装 unit/sysusers/tmpfiles/udev/modules-load/config 与仓库一致；无 `acpi_call`/`/proc/acpi/call`；旧栈未恢复；冷启动即 AC 档 state managed/balanced/pl1=pl2=17/curve=quiet/vendor off/no_turbo=0/heartbeat_ok=true/errors 全 0（acpi/invalid/watchdog/thermal_trips=0）/die_source=ok/last_reason=none/on_battery=false/drift_count=0；hwmon6 读 0444/写 0664 root:sv 且值正确；EPP cpu0..7 `balance_performance` 0664 root:sv；`intel_pstate/no_turbo=0` 0664 root:sv；governor powersave；`sv doctor --json` ok=true healthy=true 18/18 rc0；只读 CLI status/status --json/--version exit0（`sv 0.1.0` 已知常量）；温度安全；6 次只读稳定采样 08:32:20–08:32:41（~25 s）PID/state/AC/EPP/no_turbo/doctor/errors 稳定，无 EBUSY/错误增长/权限回退/温度异常；当前 boot journal/dmesg 无项目 error/WARN/Oops/ACPI Error/thermal trip/EPP EBUSY/`Device or resource busy`/sv tick failed/失败重启（历史 22:47:40 EBUSY 未复发；仅已知基线噪声：MOK taint/module verification、早期 die source fallback 警告后 die_source=ok、ucsi_acpi、tailscale、桌面噪声），sv.service 仅一条 Started；旧证据 p5/p5-2/p5-3/p5-4/p5-4b sha verify 全 rc0，旧仓库 clean `4b517f6f...`，旧 deb 未变（p4 deb 保留），外部 apt 包（tailscale 1.106.6/openssh-server 1:10.2p1-2ubuntu3.8）仅记录、未卸载、未影响项目资产，无 llama/8080/18080/yes 负载，无 /tmp 残留，无 failure 文件、无停止线/无需恢复。证据 `ec/evidence/p5/p5-3b2-cold-boot.txt`、`p5-3b2-reboot.txt` ACTUAL BOOT ADDENDUM、`p5-3b-final-state.txt` 新段（保留 63e43057 历史）、`p5-3b2-ac-boot-timeline.txt`。
