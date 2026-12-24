# 2026-12-24 P5-7 决策记录：sv-next 默认行为对齐旧机器

> 日期：2026-12-24；性质：用户 P5-7 指令与默认来源差异的记录。
> 基线 commit：`1b1455ca4d6052236c334c11b3f845276df14034`（父 `28a65813a8e4da93767ea982cf723ec135039102`；origin/master 同）。
> 本轮范围：默认值/迁移/测试/离线打包/文档/证据；零部署、零安装、不改在线 `/etc`/服务/模块、零 kill。授权见 `docs/authorization.md §5` P5-7 授权/结果段，契约见 `tasks/TASKS.md` 顶部 P5-7。

## 1. 用户决定与默认来源差异

用户 2026-12-24 P5-7 指令：新栈默认行为对齐旧机器，旧仓库示例仅作参考差异；以旧机器备份/用户决定为准。

- **旧机器备份（采用的来源）**：`ec/evidence/m2/old-sv-backup/root/etc/sv.conf`
  - sha256 `cffe2437c121f63519f8d6e248b8500cdfaead7e3cbabdc2b504fb06f00c3247`，12494 B。
  - 活跃键：`pl_per_tier = true`、`fan_continuous = true`、`vendor_perf = true`、`vendor_vr_fallback_c = 55`、`skin_gate_c = 42`、`skin_gate_hyst_c = 3`、`low = 40`、`gap_reset = 30`、`reassert_cool = 300`、`reassert_quiet = 1800`、`bootstrap_at = 45, 180`、`fan_target_c = 34`、`fan_target_c_performance = 28`、`fan_target_c_balanced = 28`、`fan_target_idle_c = 34`、`fan_idle_power_w = 7.0`、`fan_load_power_w = 10.0`、`fan_idle_dwell_s = 30`、`fan_load_dwell_s = 5`、`fan_load_kick_pct = 30`、`fan_kp_pct_c = 6`、`fan_ki_centi_pct_c = 20`、`fan_release_bleed_centi_pct = 500` 等；未显式 `skin_trust`（按新默认 `true`），未显式 `vendor_min_busy_pct`（默认 50），`/var/lib/sv/mode=sv`（旧机器运行态；不改变本轮在线）。
  - 文件注释明确：该机器的 `/etc/sv.conf` 自 2026-11-14（r74）起 `vendor_perf = true`（owner 批准恢复，单次 ≤8 min 实机 run 证据 `ec/evidence/r74-vendor-20261114.md`）。
- **旧仓库示例（仅示例/历史基线差异）**：`/root/sv1/sv/systemd/sv.conf.example`
  - sha256 `6d043dfea7a3297dd7431bb51770f2a0645ec79ae75b0d9d9a15084c6a1a2c85`，12499 B（只读旧仓库；未修改）。
  - 第 171 行为注释 `# vendor_perf = false`（文件说明其保持 `false` 是因为它是 sv-sim characterization baseline；该机器生产 `/etc/sv.conf` 实际为 `true`）。
  - 差异处理：以旧机器备份/用户决定为准，新默认 `vendor_perf = true`；显式写成 `vendor_perf = false` 的旧配置在迁移时仍保留 `false`，不被覆盖。该差异不影响 `wants_vendor_perf` 的 AC + performance/staging 安全条件。

## 2. 新默认值（P5-7）

`Config::default()` / `systemd/config.toml` / `Config::default().to_toml()` 逐字一致：

- `[fan] mode = "pi"`（原 P2–P6 默认 `auto`；`[fan]` 调参默认值保持最终一致，仅非默认时输出）。
- `[pl] mode = "auto"` + `vendor_perf = true`（原默认 `vendor_perf = false`）；`vendor_min_busy_pct = 50`、`vendor_vr_fallback_c = 55`（默认值仍省略输出）。
- `[governor] tier = "auto"`、`skin_trust = true`（默认省略）、timers/曲线调参默认保持（40/30/300/1800/`"45,180"`/60/20/42/3/92，仅非默认时输出）。
- `[turbo] mode = "auto"`。
- `[sv] version = 1`、`firmware_handback = false`。

`to_toml` 序列化约定：`[pl]` 始终显式输出 `vendor_perf = true|false`（保证往返且默认 TOML 含 `vendor_perf = true`）；`fan.mode`/`pl.mode`/`turbo.mode` 照常输出；`skin_trust=true`、`vendor_min_busy_pct=50`、`vendor_vr_fallback_c=55` 等默认仍省略。

## 3. 安全语义保持不变

- `wants_vendor_perf(enabled, on_battery, effective_tier)` 语义不变：仅 `enabled && on_battery == Some(false) && effective_tier == Tier::Performance`；battery（`Some(true)`）/unknown（`None`）/balanced/power-saver 均不触发；即使默认 `vendor_perf = true`，AC balanced 不进 vendor，AC performance 仍需既有 staging 门控（busy ≥`vendor_min_busy_pct` 2 ticks、实际已应用 duty ≥90%×5 ticks、VR≤48、90 s timeout、300 s retry block、trip/fallback 等）与安全 gate。
- `turbo = "auto"` 在 AC balanced/performance 仍保持 `no_turbo = 0`（仅 `TurboGuard` 允许时）；over-temperature/guard 拒绝绝不被绕过（guard deny 时仍 `no_turbo = 1`）。
- `manual` PL 边界：`Config::parse` / 迁移在 `[pl] mode="manual"` 且未显式写 `vendor_perf` 时解析为 `vendor_perf=false`（避免违反 `vendor_perf` 仅 auto 不变量）；显式 `vendor_perf=true` + manual 仍 fail-closed。`set_pl(Manual)` 在默认 `vendor_perf=true` 时仍拒绝，旧保存的默认配置需显式 `vendor_perf=false` 才能 manual。
- 既有 safety gate/心跳/ownership/错误处理/内核保护未修改。

## 4. 旧配置迁移

- 只读 fixture：`userspace/tests/fixtures/old-machine-sv.conf` 逐字复制旧机器备份，sha `cffe2437...`/12494 B，与 `ec/evidence/m2/old-sv-backup/root/etc/sv.conf` `cmp` 一致（未改旧证据）。
- 旧机器备份迁移结果：`fan_continuous=true`→`fan.mode="pi"`、`pl_per_tier=true`→`pl.mode="auto"`、`vendor_perf=true`、`vendor_vr_fallback_c=55`、缺省 `skin_trust`→默认 `true`、缺省 `vendor_min_busy_pct`→默认 50、fan tuning 旧值等于默认；迁移结果等于 `Config::default()` 且 `to_toml` 等于新 `systemd/config.toml`（150 B，sha `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`）。
- 唯一 warnings：`[governor] dry_run`、`interval`、`socket` have no equivalent（3 条，不静默丢弃）；errors 为空。
- 显式 `vendor_perf=false`：迁移保留 `vendor_perf=false`（输出显式 `vendor_perf = false`；旧仓库示例差异路径覆盖）。
- 缺省 `vendor_perf`：新默认 true（除 manual 例外）。manual `pl_watts=3..=20` 且未显式 `vendor_perf=true`：迁移得到有效配置 `pl.mode="manual"` + `vendor_perf=false`；显式 `vendor_perf=true`+manual 仍 fail-closed（迁移 plan errors）。`pl_per_tier`/`pl_watts` 互斥、`fan_continuous` 非法等仍 fail-closed。
- 迁移验证证据：`ec/evidence/p5/p5-7-fixture-migrate.txt`（离线 release `sv 0.2.0` 在 `/tmp` 目标验证 dry-run/actual/old 保留/`old.conf.bak`/`tomllib`/`target == systemd/config.toml`；`/etc` 未触碰）。

## 5. 测试与打包/在线边界

- 测试新增/更新覆盖：默认配置/ shipped config 逐字一致、`vendor_perf` 序列化往返、`wants_vendor_perf` 默认配置 AC balanced/battery/unknown/AC performance staging、`turbo=auto` AC balanced/performance `no_turbo=0` 与 guard deny=1、旧机器 fixture 迁移、显式 false 保留/缺省 true、manual `pl_watts` 边界与显式 true 冲突、旧 auto/vendor false 非默认路径保留（显式构造）。
- 离线门禁：`cargo fmt --check`、`cargo test --offline --locked`（**186 tests passed**）、`cargo clippy --offline --locked --all-targets -- -D warnings`、`cargo build --offline --locked --release`、`m3-offline-check.sh`（`M3 OFFLINE CHECK: OK`，kernel C/header hash 不变）、`m4-offline-check.sh`（`M4 OFFLINE CHECK: OK`，临时 deb Version `0.2.0-3`）。
- 版本/打包：Debian `0.2.0-3`、RPM Release 3、Arch pkgrel 3；Cargo/`VERSION_LINE` 保持 `0.2.0`/`sv 0.2.0`；新 deb `ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`（438088 B，sha `47fa7174a0106509c441afa960e32dcad0733ed65e4c52642f448d595d30a320`）；不覆盖 P5-5 `0.2.0-2`（sha `064f1d46...`）。**离线、未部署**：新默认（fan pi / vendor_perf=true）与 `0.2.0-3` 仅存在于离线源码/新包，未安装/未部署；在线仍 `sv 0.2.0-1`/`/usr/bin/sv --version`=`sv 0.1.0`/旧 config sha `c2b9c0b1...`（fan auto/vendor false）。
- 在线恢复（2026-12-24 后续）：初始 P5-7 短窗口因外部 llama-server 活动判定恢复 BLOCKED 并保持 FIRMWARE（原 blocked 段保留于 `p5-7-live-recovery.txt`/`p5-7-final-state.txt` 历史）。用户确认 llama.cpp 已关闭后，只读复核确认无 llama/bench/strings/模型/opencode 负载、无 8080/18080 listener、loadavg 0.59、温度安全、AC=1；按 P5-7 授权 gate 执行 `systemctl reload sv` rc0（历史 `thermal_trips=1/last_reason=thermal` 仍在）→ `systemctl stop sv` rc0（inactive/dead/MainPID=0）→ `rmmod panasonic_ec` rc0（无残留）→ `modprobe panasonic_ec` rc0（默认 firmware/errors clean）→ `systemctl start sv` rc0，**恢复成功**：新 MainPID `68981`（`sv:sv` UID/GID 974 无 CAP/NoNewPrivs=1）、state managed/balanced/17/17/quiet/fan auto:quiet/no_turbo=0/errors clean/thermal_trips=0/last_reason=none/heartbeat_ok=true、doctor 18/18 healthy、config sha `c2b9c0b1...` 未变、`/etc/sv.conf` 不存在、无 acpi_call/EBUSY；15 s 6 样本稳定；在线恢复旧默认健康态而新默认/新包仍未部署。证据 `ec/evidence/p5/p5-7-live-recovery.txt`（追加 RECOVERY 段）、`p5-7-final-state.txt`（追加恢复后只读）。
- 未验证项保留：RPM/Arch 实际构建（工具缺失）、真实 `/etc/sv.conf` 迁移（仅 fixture 临时目标）、部署/短时验证留待 P5-7 verifier PASS 后独立契约；全部既有 waivers/未验证项不变。

## 6. 相关文件

- 代码/测试：`userspace/src/{model,config,migrate}.rs`、`userspace/tests/**`、`userspace/tests/fixtures/old-machine-sv.conf`。
- 默认配置：`systemd/config.toml`。
- 打包：`packaging/{deb/control.in,deb/build-deb.sh,rpm/sv.spec,arch/PKGBUILD,README.md}`、`scripts/m4-offline-check.sh`。
- 文档/证据：`README.md`、`docs/{abi,authorization,cli,contract,daemon,gates,refactor-plan,test-report,upstream}.md`、本文件、`ec/evidence/p5/p5-7-*`。
- 不修改：`kernel/**`、旧仓库 `/root/sv1/**`、旧证据/旧 sha/旧 deb、在线系统。

## 7. P5-8 部署与在线生效（2026-12-24）

- P5-7 及其后续 DOCFIX 达到独立 L2 verifier PASS（`796cb5c...`，父 `e5dc7e4...`；P5-7-P 待后续按历史处理）。
- **P5-8 独立 L2 verifier PASS**（HEAD `6a6bd82ef3e017f0c71912f37099b2d7132739f3`，父 `1ea9e2c...`，祖父 `2623c87...`，曾祖 `796cb5c...`；A 提交/范围/链、B 部署/证据真实性、C 当前活机/旧资产、D 文档/授权均 PASS；无阻塞、无系统异常；低严重度说明性观察不影响验收；**P5-8-P 记录提交本身待后续按历史处理**）。
- 按 P5-8 授权（`docs/authorization.md §5` 先 append，append-only 0 deletions）与 precheck（无外部 llama/bench/cli/strings/opencode 模型、无 8080/18080 listener、温度安全、AC=1、旧 PID 68981 健康、旧 config sha `c2b9c0b1...`、旧资产未变）完成部署：旧 config 备份 `ec/evidence/p5/p5-8-config-0.2.0-1.toml`（sha `c2b9c0b1...`/133 B/0644 root:root）；`stop sv` → `rmmod panasonic_ec`（无残留）→ `dpkg --force-confnew --install ec/evidence/p5/p5-7-sv_0.2.0-3_amd64.deb`（rc0；dpkg 安装新 conffile）→ 验证包/DKMS/模块/源/udev 权限 → `modprobe panasonic_ec`+settle（默认 firmware/errors clean）→ `start sv`（ready 1 s）。未改代码/内核/打包，未 kill 外部进程，未重启/suspend/RTC/电池/长时满载/ACPI 注入/PL 边界/旧栈/联网。
- 在线新默认健康态：`sv 0.2.0-3`、`/usr/bin/sv --version`=`sv 0.2.0`、`/etc/sv/config.toml` sha `8648d4a953d1c8dc290356f90120bfb66b6203c096e925805e82c40310ba0126`/150 B/0644 root:root 与仓库 `systemd/config.toml` 逐字一致（`fan=pi`/`pl=auto`+`vendor_perf=true`/`skin_trust=true`/`tier=auto`/`turbo=auto`）；新 MainPID `78701` `sv:sv` UID/GID 974 无 CAP/NoNewPrivs=1、active+enabled/NRestarts=0；state `managed/balanced/17/17`/`fan=auto:quiet`（state 实际字段；config fan mode=pi）/`curve=quiet`/`vendor off`/`no_turbo=0`/errors clean/`thermal_trips=0`/`last_reason=none`/`heartbeat_ok=true`；hwmon managed/hb1/mode2/quiet/pl1=pl2=17/cap=17000000/vendor off/errors clean；EPP cpu0..7 `balance_performance`；doctor 18/18 healthy；AC=1；稳定采样 15 s 无 errors/跳变/EBUSY。
- 短时受控检查（仅 AC）：3 核 `yes`（cpu0/1/2）18 s 计划 + 1 s 采样；**3 核约 10 s 因 `rise10_die` 停止线早停：sample0→9 +11000 mC、sample1→9 +8000 mC 均 ≥+5000 mC 阈值（`rise10_vr=+2400 mC`），停止线未放宽** → 自动停载并清理自己子进程；无 errors/thermal_trips/EBUSY/服务/phase/hb/pwm/vendor/no_turbo 异常，`effective_tier=balanced`、vendor off、config fan mode=pi、实际 fan duty/pwm1=0；未延长负载；停止后 15 s 6 样本复测健康（doctor 18/18）；未回退（无 failure/rollback 文件）；**真机 vendor 0xFF/staging 8 核触发检查未执行（按契约/lead 安全决定），仍标未验证/暂缓（离线测试覆盖）**。
- 证据：`ec/evidence/p5/p5-8-{precheck,config-0.2.0-1.toml,deploy,post-deploy,short-check,final-state,git-check,sha256sum}.txt`；`p5-8-sha256sum.txt` 覆盖 p5-8 证据（含旧 config 备份）+ 新 deb（p5-7 0.2.0-3）+ 当前新 config + 模块 zst + 旧 debs（m4-5/m4-6/m4/m6b/p4/p5-5 0.2.0-2）+ 旧十组 sha 文件，不含自身；十一组 `sha256sum -c --quiet` 全部 exit0。
- 保留：全部历史/waivers/未验证项（RTC/suspend/电池/边沿、M6-3/M6-4、真实 `/etc/sv.conf` 迁移仅 fixture、RPM/Arch 实际构建未验证、真机 vendor 0xFF/staging 未验证/暂缓（离线测试覆盖）、失败恢复/回退演练、真机 off/on/autostart/menu/follow/加热/失败注入/PL 边界/0x79/pl_active/security 0.2.0/live A/B/旧栈/acpi-call/额外内核/MOK/cli-daemon 拆分等）；**P5-8 独立 L2 verifier PASS（`6a6bd82...`，父 `1ea9e2c...`；A/B/C/D PASS；无阻塞；低严重度说明性观察不影响验收；P5-8-P 记录提交待后续按历史处理）**；不宣称 P5 全量/M0–M6 全部完整通过/旧 waivers 关闭。
