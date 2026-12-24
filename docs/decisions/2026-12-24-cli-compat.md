# 2026-12-24 CLI 兼容缺口修复决策（P6-CLI-1 Phase 1）

> 范围：离线源码/测试/打包/文档/证据/独立 commit；**零系统写入/零部署/零安装/零服务操作/不 kill/不联网**。P6-CLI-1 尚无独立 L2 verifier（待复核）；Phase 2 部署与真机验证待 verifier PASS 后另由用户触发/独立契约；不宣称 verifier PASS/P5 全量/M0–M6 全部完整通过/旧 waivers 关闭。

## 背景

旧 `sv`（`/root/sv1/sv`，只读参考 HEAD `4b517f6f…`）与 `sv-next` 架构从根上不同：旧栈是 `sv` CLI + `/run/sv/control.sock` + `sv-hw` 执行器（`acpi_call` 写 EC）+ root shell 哨兵 + `sv-tray`；新栈是单一非特权 `sv daemon`（systemd `sv.service`，hwmon/EPP/no_turbo 唯一写者）+ 一个 `sv` CLI（读 sysfs/config/state，写 config/意图文件并 `systemctl reload sv`）。用户要求 P6-CLI-1 在实际替代旧栈前补齐真实 CLI 兼容缺口（不只留文档/waiver），本轮 Phase 1 先离线实现/测试/打包/证据。

用户误操作事件（只记录、不归责不夸大）：用户核 CLI 时误执行 `sv mode on`（旧/新方向混淆：写配置并 reload）；随后已恢复原 150 B 配置（sha `8648d4a9…`）、删除 `/var/lib/sv/mode` 并 SIGHUP 回 managed。本轮将 `mode` 的旧 `system|sv` 与新 `on|off` 方向做成清晰等价映射（且写前有可读帮助/菜单确认门控），但 Phase 1 不改在线系统。

## 决策

### A1 无参读取（tier/turbo/firmware/firmware status/mode/status）

- 有效值规则：合法意图文件覆盖 config；意图文件 missing 回落 config；意图文件 invalid fail-closed 返回 `invalid_config` exit 2（旧 CLI 部分读在 invalid 时 exit 1/带 error 字段，差异记录于 `docs/cli-compat.md` 映射表）。
- 输出：支持 `--json` 统一 envelope（`data` 含 `action/tier/intent|firmware/mode|turbo/effective/source/error|source`）与 `--kv` flat KV；文本只读输出值（`tier` 值；`firmware` `on|off`；`mode` `system|sv`；`turbo` 值）。
- 旧读 `--json` 顶层 additive 别名在 envelope 根追加（`intent/tier`、`firmware/mode`、`turbo/effective/source/error`、`pl1/pl2/known/mode`），新 `schema_version/ok/command/data` 保留；写命令保持新 shape。

### A2 `mode` 与 `firmware` 双语义兼容

- `mode` 同时接受旧 `system|sv` 与新 `on|off`；`firmware` 也接受 `on|off|system|sv`；两者都支持 `status`/无参读；canonical command 仍 `firmware`（envelope `command="firmware"`，`--json` data 同时含 `firmware` 与 `mode`）。
- 方向：`system`/`on` → `firmware_handback=true` + 意图 `mode=system`；`sv`/`off` → `false` + 意图 `mode=sv`。写 config + intent 双写（`write_intent_cmd`），config 写失败保持 intent 已写 fallback；dry-run 零写不 reload；非法值 exit 2 零写。
- 文本读按调用名区分：`sv firmware` / `firmware status` → `on|off`；`sv mode` / `mode status` → `system|sv`（兼容旧脚本 `mode` 输出与旧 `firmware` 输出）。

### A3 不对称手动 PL（`ManualPair`）

- 模型：新增 `PlMode::ManualPair { pl1, pl2 }`；`pl1==pl2` 规范化为既有 `PlMode::Manual(w)`（对称）。配置 `[pl] mode="manual"` 支持 `watts=N` 或 `pl1=A`+`pl2=B`（各 3..=20 整数）；拒绝只写一个/混合 watts+pair/auto+任意值/越界/0/0xFF/非整数/负数。`to_toml` 对称输出 `watts=w`，不对称输出 `pl1`/`pl2`；`config_json` 对称/不对称都 additive 输出 `pl1`/`pl2`（并保留对称 `watts`）。
- CLI：`sv pl N` 对称；`sv pl N M` 不对称（移除旧 `N==M` 拒绝）；`sv pl auto` 保持。
- daemon：`manual_mode_limits(mode, on_battery)` 产生最终 pair；battery/unknown 对每个值先 clamp 3..=20 再 cap 到 ≤10 且 ≥3；`write_pl_pair` 先校验两值 3..=20 再写 `panasonic_pl1_w`→`panasonic_pl2_w`（fail-closed 零写）；manual 重发 timer 保持（`pl_reassert`）；旧模块无 pair 属性时 fallback `power1_cap` 写 `min(pl1,pl2)`（安全方向，battery 先逐值 cap 再 min）。单值有效 watts 对 pair 取 PL2（短时上限，与 auto envelope 的单值语义一致）。
- 与 `vendor_perf` 交互：manual PL 与 vendor 0xFF 互斥不变量保持。CLI 手工设置 manual 时若当前 `cfg.vendor_perf=true`，显式置 `vendor_perf=false`（安全方向：manual 有界 3..=20 且关闭 vendor 0xFF），并在 JSON `vendor_perf_disabled=true` 与文本 `(vendor_perf disabled for manual PL)` 报告；若手工编辑 TOML 显式 `vendor_perf=true`+manual 仍 fail-closed。注入/迁移/daemon/策略测试覆盖范围/边界/非法零写/不对称写读回/battery clamp/fallback/resend/失败。

### A4 `pl --reset` vs `--clear`（技术冲突与安全映射）

- 技术事实：新模块 ABI 仅接受 3..=20 的 PL pair 写（`panasonic_pl1_w`/`panasonic_pl2_w`/legacy `power1_cap`）或 ownership=firmware 全交还；**没有“仅释放 PL 寄存器而保留 managed 循环”的 ABI**，写 0/0xFF/255 被拒绝（硬件边界/安全模型）。旧栈 `--clear` 的“hand 0xCA/0xCB back to firmware、退出 0xFF、释放 fan/curve、循环继续”无法逐字映射。
- 决策（安全兼容映射）：
  - `--reset`：写 `[pl] mode="auto"`（保留当前 `vendor_perf` 配置）+ 清 manual-fan marker + 非 dry-run 写 config 并 reload；对应新栈 “回到系统/档位 auto 包络重新 re-apply”。dry-run 零写/不删 marker/不 reload；JSON/text 记录 `mode=reset`、`pl_mode=auto`、`marker_present/marker_cleared`、`vendor_perf_before`。
  - `--clear`：写 `[pl] mode="auto"` + `vendor_perf=false` + 清 manual-fan marker + 非 dry-run 写 config 并 reload。安全映射为：退出 vendor 0xFF（禁用 vendor_perf）、退出手动 PL 上限回 auto 有界包络、managed 循环继续；`--clear` 不直接做无保护 sysfs/ownership 交还；真正把 fan/PL/curve 全交还固件必须使用既有的 `sv firmware on`（走 config `firmware_handback=true` + mode 意图 + reload 的受控 handback 路径）。JSON/text 记录 `mode=clear`、`vendor_perf_before/vendor_perf_cleared`、`marker_present/marker_cleared` 并在文本提示 `'sv firmware on'`。
- 旧 `--clear` 的“PL-only 交还 + 继续闭环”为故意不兼容项（见 `docs/cli-compat.md` §1）；迁移：要退出 vendor/手动上限用 `sv pl --clear`，要全交还固件用 `sv firmware on`。

### A5 线性菜单补齐与确认门控

- 保持 `menu.rs` std-only/无 raw mode/无新依赖/线性输入。新增只读/控制入口：`policy`、`sensors`、`config`（无参只读）、`tier`/`turbo`/`firmware`/`mode` 无参读/有参写、`pl` 无参读 + `auto|N|N M|reset|clear`、`fan-profile` 无参读、`autostart`/`autostart status`（只读）。
- 危险服务命令确认门控：裸 `off`/`on`/`autostart on|off` **只打印“confirmation required … (no action taken)”提示，绝不调 ServiceRunner**；仅 `off confirm`/`on confirm`/`autostart on confirm`/`autostart off confirm` 构造 CLI 参数并调用；其他参数组合视为 unknown/invalid 输入不执行。`--dry-run` 菜单模式给所有 CLI 参数追加 `--dry-run`：即使带 `confirm` 也不调用 systemctl（由 CLI dry-run 生成计划）；EOF/空行/未知输入零写/零 service 调用。
- 选择原因：用户前述误操作（`sv mode on`）与旧全屏菜单的危险键/直接执行历史风险；新线性菜单避免自动执行危险动作，`off/on` 等需要显式确认 token；测试覆盖非交互管道/只读/确认门控/dry-run/EOF。

### A6 低成本兼容与故意不兼容

- 新增 `docs/cli-compat.md` 与 `ec/evidence/p6/cli-compat-matrix.txt`：完整列出故意不兼容（旧 socket/执行器/哨兵/`sv-tray`/`acpi_call`、旧 daemon 选项、裸 `sv` 非 TTY 行为、旧全屏菜单、旧 status/policy/doctor/sensors JSON、旧退出码/拒绝语义、旧 `pl --reset/--clear` 硬件语义、旧 turbo 拒绝表等）与低成本兼容项（A1–A5、`sv ctl <cmd>`、旧读 `--json` 顶层 additive 别名）。
- `sv ctl <command>` 前缀别名：低风险 dispatcher 兼容，实现为去掉 `words[0]=="ctl"` 后按普通命令分发（`sv ctl --json tier` 等价 `sv tier --json`；`sv ctl` 无命令 exit 2）。不引入 socket/执行器语义。
- 旧读 `--json` 顶层字段别名 additive：不改新 envelope/data，仅在成功 envelope 根追加旧字段；写命令不追加（保持新 shape）；`--kv` 仍 data flat KV。详细映射见 `docs/cli-compat.md` §2。

### A7 版本/打包（离线）

- Cargo/`VERSION_LINE` 保持 `sv 0.2.0`；Debian `0.2.0-3`→`0.2.0-4`（`control.in`、`build-deb.sh` `REVISION=4`、默认输出 `ec/evidence/p6/cli-sv_0.2.0-4_amd64.deb`、`m4-offline-check.sh` 临时 deb/期望 Version `0.2.0-4`）；RPM `Release: 4`、Arch `pkgrel=4`；DKMS `panasonic-ec/0.2.0` 源/`dkms.conf` 与 kernel C/header 未改（hash 不变）；不覆盖旧 p5-5 `0.2.0-2`/p5-7 `0.2.0-3`/p4 `0.2.0-1` deb。离线门禁全部 exit 0，**未部署**；在线仍 `sv 0.2.0-3`/`sv --version` `sv 0.2.0`/config sha `8648d4a9…`/PID 78701 健康。

## 后果与待验证

- 正向：旧脚本常见读形态（`tier`/`turbo`/`firmware`/`firmware status`/`mode`/`pl`/`sv ctl <cmd>`/旧 `--json` 顶层字段）恢复可用；不对称手动 PL 与 `vendor_perf` 安全性显式化；`--reset`/`--clear` 语义清晰且不绕过 handback 安全路径；菜单危险命令不会裸执行；新包 `0.2.0-4` 可离线复现。
- 代价/故意不兼容：旧 socket/执行器/托盘/全屏 TUI/daemon 选项/旧 JSON 完整形状/旧 exit 4 拒绝语义不再存在；旧脚本若依赖旧完整 JSON 或 `pl --clear` 硬件语义需按 `docs/cli-compat.md` 迁移。
- 未验证/风险（保留，不宣称通过）：P6-CLI-1 无独立 L2 verifier；Phase 2 部署 `0.2.0-4`（备份/回退 `p5-7-sv_0.2.0-3` deb、旧 config 备份、`p4-sv_0.2.0-1` 回退包）、真机 safe-write/reload/menu/follow/config migrate fixture/停止线/失败回退演练与设备行为尚未执行；真机 vendor `0xFF`/staging 8 核触发仍暂缓；RTC/suspend/电池/边沿、M6-3/M6-4、真实 `/etc/sv.conf` 迁移、RPM/Arch 构建、`systemd-analyze security` 0.2.0、live A/B/旧栈/acpi-call/额外内核/MOK/`cli.rs`+`daemon.rs` 拆分等历史 waivers/未验证项保留；Phase 1 全程零系统写/零真实 `sv` 写命令。
- 安全复核要点：manual PL 显式 vendor_perf 关闭只影响 config 写入 + reload（有界 3..=20）；手工 `vendor_perf=true`+manual 在解析阶段 fail-closed；`--clear` 不执行裸 EC/0xFF 写；菜单 `off/on/autostart` 需显式 `confirm` 且 dry-run 零 runner；`sv ctl`/JSON 别名不改变权限/单写者/阈值/安全 gate。
