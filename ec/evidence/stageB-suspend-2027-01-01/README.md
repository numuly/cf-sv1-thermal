# Stage B 真机 A/B：Stage A suspend-only 交还（2027-01-01，CF-SV1）

> 范围：只验证正常 `MANAGED` + `vendor_perf=off` 的 `PM_SUSPEND_PREPARE` 交还是否走两步 `FSL(0)→SEPL(1)`，以及现场是否仍听到此前的 suspend 风扇爆音。**不**验证、也不宣称 WAK/resume（含 `REFM`）或 daemon 接管曲线行为已修复；不关闭任何历史 M3/P5/P6 waiver；不标 M3 完整通过。

## 1. 被测模块与现场恢复

- Stage A 实现提交：`6e7c6968a9aed761e39fc0e0fbb08460c50191cc`（`fix: use suspend-only handback when vendor perf is off`）。
- 真机测试期间临时加载构建产物 `/root/sv-next/kernel/panasonic-ec/panasonic-ec.ko`（sha256 `211bf59807c115a659cd3dcb7815be4e2f979815a0ef2d73258ea9510dc166fd`），`/proc/kallsyms` 可见 `panasonic_ec_suspend_handback`；**未修改**已安装 DKMS 源码/模块 `/usr/src/panasonic-ec-2.1.4`。
- 测试结束后已恢复系统安装的 DKMS 模块：`systemctl stop sv.service` → `rmmod panasonic_ec` → `modprobe panasonic_ec` → `systemctl start sv.service`。恢复验证见 `live_restore_dkms.txt` 与 `live_final_check.txt`：
  - `/proc/kallsyms` 中 `panasonic_ec_suspend_handback` 计数 `0`；
  - `modinfo -n panasonic_ec = /lib/modules/7.0.0-56-generic/updates/dkms/panasonic-ec.ko.zst`（sha256 `d025f1f45600827de1a6a2a461ed86228f223222b325862a76054b7c1810d1fb`）；
  - `sv.service` active+enabled，`sv doctor` `ok=true healthy=true checks=25/25`；
  - 现场状态 `managed`/`quiet`/`vendor_perf=off`/`PL 17/17 W`/`errors` 全 0/`last_reason=none`；
  - Cinnamon `lid-close-ac-action='nothing'` 已恢复，`lid-close-battery-action='suspend'` 保持原值；tracing 关闭、kprobe 清空、`arecord` 无残留。

## 2. 采集条件与方法

按约定顺序：AC 先测，再电池；两次均有操作者在场，各完成 2 个 suspend/resume 周期。

- 方法（脚本归档于 `capture/`，版本说明见 `capture/README.md`）：`stageB_arm.sh <ac|battery>` 挂 ftrace kprobe（`pm_notify`、`exec_op`、`exec_op_ret`），启动 `arecord -D plughw:0,6 -f S16_LE -r 48000 -c 1 -t raw` 录内部 DMIC；`stageB_stop.sh` 停止并保存 trace、前后状态和 journal。
- 采集脚本版本差异：归档的 `capture/stageB_arm.sh` 是**电池采集时**的最终版本（含 `echo boot > trace_clock` 和 `cal_wall/cal_boot` + `trace_marker` 校准块）；AC 采集使用的是较早版本（默认 `local` 时钟、无校准 marker），原件未单独留存。`capture/stageB_arm_ac.sh` 是依据 `ac_pre.txt`（`trace_clock=[local]`）、`ac_meta.txt`（无 `cal_*`）、`ac_trace.txt`（无 `tracing_mark_write` 标记）重建的版本，**不是逐字节原件**；AC 实际产物以 `ac_meta.txt`/`ac_trace.txt`/`ac_arecord.log` 为准。
- 电池采集 ftrace 使用 `boot` 时钟并写入校准标记：`cal wall=1798803063.975220 boot=12658.886778`（`wall-boot` 偏移 `1798790405.088442 s`）。
- AC 采集 ftrace 为默认 `local` 时钟（per-CPU；跨 CPU/跨 suspend 的绝对时间与间隔只有近似值，约 ±0.7 s 量级），**精确 wall 对齐与毫秒耗时以电池采集为准**；AC 音频窗口用 arecord 重连日志和 journal PM entry/exit 锚定。
- AC 电源状态说明：`ac_pre.txt` 是 16:51:18 的快照，当时仍为 `AC=0 / Discharging`；UPower 历史（`upower_power_timeline.txt`）显示 16:52:23 接上适配器、16:52:34 以 `18.580 W` charging，早于第 1 次 `PM: suspend entry`（16:52:36.749571）；第 2 次 suspend 也在 charging；`ac_post.txt` 为 `AC=1 BAT=Charging`。因此两个 AC 周期实际均在 AC 供电下完成，初始 pre 快照只是插电前旧值。
- 电池采集前后均为 `AC=0 / Discharging`（容量 100%），无 AC 供电。

## 3. ftrace 结果（交还路径精确断言）

`analysis.txt` 由 `python3 analyze.py` 生成；脚本对两个 Stage B trace 做硬断言（失败则非零退出）：
所有 `exec_op_ret` 均 `ret=0`（电池 40 条，AC 76 条）；每个 `PM_SUSPEND_PREPARE` 期间仅出现两条 `systemd-sleep` 操作，顺序 `kind=0,arg=0`（`FSL(0)`）→ `kind=2,arg=1`（`SEPL(1)`），没有 `kind=1`（`SEFM(0)`）、没有 `kind=3/EC88(0x79,...)`；两次均无失败、无 fallback。

| 采集/周期 | `PM_SUSPEND_PREPARE` action=3 | 两步交还实际耗时 | `PM_POST_SUSPEND` action=4 | daemon resume 写入完成（首个 `write_pl2` 批次末） |
|---|---|---|---|---|
| AC cycle 1 | trace(local) `3152.019910`；≈16:52:36.760 | FSL(0) `ret=0`；SEPL(1) `ret=0`；总计约 46 ms（`local` 跨 CPU 近似，仅量级参考） | trace(local) `3174.806406`（≈16:52:58.826） | trace(local) `3176.121546`；约 1.3 s 后（local/跨 CPU 近似） |
| AC cycle 2 | trace(local) `3199.804765`；≈16:53:23.848 | FSL(0) `ret=0`；SEPL(1) `ret=0`；总计约 64 ms（`local` 跨 CPU 近似，仅量级参考） | trace(local) `3213.411944`（≈16:53:37.915） | trace(local) `3219.147095`；约 5.7 s 后（local/跨 CPU 近似） |
| 电池 cycle 1 | wall `19:31:27.394311`；trace(boot) `12682.305869` | FSL(0) `ret=0` 20.232 ms；SEPL(1) `ret=0`，总计 46.615 ms | wall `19:31:43.969318`；trace `12698.880876` | wall `19:31:49.609278`；trace `12704.520836`；+5.640 s |
| 电池 cycle 2 | wall `19:32:00.620142`；trace(boot) `12715.531700` | FSL(0) `ret=0` 12.234 ms；SEPL(1) `ret=0`，总计 37.616 ms | wall `19:32:08.889861`；trace `12723.801419` | wall `19:32:10.268428`；trace `12725.179986`；+1.379 s |

基线旧模块对照（`baseline_battery_trace.txt`，旧 `fail_safe`）：`PM_SUSPEND_PREPARE` 执行完整四步 `[(0,0),(1,0),(2,1),(3,181/EC88 0x79)]`，总计约 55 ms（基线 trace 为 `local`/未校准时钟，仅近似）。Stage B 新路径确实只写两步，不含 `SEPL` 之外的 `SEFM`/`EC88`。

> AC trace 使用默认 `local` per-CPU 时钟，`ac_pre.txt` 也记录了 `trace_clock=[local]`；归档的最终 `stageB_arm.sh` 虽然含 `boot` 设置，但那是电池采集前修改后的版本，不能反推 AC 当时使用该版本（详见 `capture/README.md`）。因此上表 AC 的耗时/段间隔为近似值，不得当作精确测量；操作类型、顺序、参数和返回码仍可直接核对。

daemon 在 `PM_POST_SUSPEND` 附近的 resume 写入（`write_ownership`/`write_curve`/`write_pl1`/`write_pl2`，全部 `ret=0`）在上表最后一列完成；其中电池 cycle 1 有 3 个 sv 操作在 `action=4` 前 122 ms 记录、AC cycle 2 有 6 个在 `action=4` 前 195 ms 记录（属 resume 路径，不是 suspend handback；已单列，不混入 Stage A 结论）。

## 4. DMIC 三窗口音频结果（48 kHz mono S16LE）

`ac_mic.raw` / `battery_mic.raw` 的 suspend 断点由低电平边界确定（电池 raw 秒 `23.2968`、`39.8517`；AC raw 秒 `78.2508`、`103.0837`）；窗口 2 从 `PM_POST_SUSPEND` 到 daemon 首个完整 `write_pl2` 批次完成；窗口 3 为接管后至下一次 suspend/采集结束。`analysis.txt` 给出每窗 RMS、10 ms 分位与 >3 k RMS 事件列表。

### 窗口 1（`PM_SUSPEND_PREPARE` handback）

**仪表限制（必须与结论一起读）**：内部 DMIC 的 `arecord` 是用户态进程，ALSA 默认周期/流停在 user-space freeze 前；raw 文件最后写入样本的 wall 时间比 `PM_SUSPEND_PREPARE action=3` **早**：

- 电池 cycle 1：raw 停在 19:31:27.249，比 action=3（19:31:27.394）早 **144.8 ms**；cycle 2 早 **36.7 ms**。
- AC cycle 1：raw 停在 16:52:36.696，比近似 action=3 早 **~64 ms**；cycle 2 早 **~143 ms**。

因此严格按时间对齐，**各周期的 EC 两步交还区间（行时长 37.6–64.3 ms）本身没有进入 raw 文件**（已被 ALSA 缓冲/冻结丢弃）。可核实的事实是：

- 操作者现场听感：AC 两周期与电池两周期均**未听到**此前的 suspend 风扇爆音（无爆音报告为现场人工观察，不是麦克风自动检出）；
- 紧邻 raw 断点的“代理尾窗”仅作参考，不能当作 handback 区间声学证据：
  - 电池 c1 末 50 ms RMS `21290.5`（与合盖/现场处理时段重合，0.22 比例削波）；c2 末 50 ms RMS `1077.0`、max10 `1482`、无削波；
  - AC c1 末 50 ms RMS `1087.0`、max10 `1776`、无削波；c2 末 50 ms RMS `5399.9`，其中末尾约 12–20 ms 有一次 `max10≈10294` 的瞬态（发生在近似 action=3 前 ~143 ms，仍早于 PM entry）；
  - 旧基线对照 raw 末 50 ms RMS `5173.3`、max10 `10019`、peak `17342`（基线无 arecord 启动时间戳，wall 对齐为近似值，仅作参考，不作为唯一证据）。

**结论边界**：Stage A 两步交还的“无声学爆音”证据链 = `ftrace` 精确两步/无 `SEFM`/`EC88`/全 `ret=0` + 在场操作者无爆音听感 + 代理尾窗（有限）。不得把本内部 DMIC raw 表述为完整录到了 handback 声学区间；后续若要直接声学采样，需要更小 ALSA period/外接独立录音设备（本轮未做）。

**证据分级（固定口径）**：

| 结论 | 证据等级 |
|---|---|
| 四次真实 suspend 均只执行两步 handback `FSL(0)→SEPL(1)` | 直接 ftrace 证据 |
| 两步均成功、无 `SEFM(0)`/`EC88(0x79)`/fallback，错误计数为 0 | 直接 ftrace 证据 + 前后 sysfs 状态 |
| 四次现场均未听到此前的风扇爆音 | 操作者现场观察（人工听感） |
| handback 精确区间没有声学爆风 | 尚无直接 DMIC 覆盖（raw 未覆盖该 37.6–64.3 ms 区间） |
| resume/WAK 的 `REFM` 曲线切换已修复 | 未验证（本轮不宣称） |
| daemon 接管曲线的瞬态已修复 | 未验证（本轮不宣称） |

### 窗口 2（`PM_POST_SUSPEND` → daemon 接管）与窗口 3（接管后稳态）

| 采集/周期 | W2 时长/RMS/峰值/max10ms/>3k 事件数 | W3 时长/RMS/峰值/max10ms/>3k 事件数 |
|---|---|---|
| 电池 c1 | 5.581 s / 1724.8 / 32768 / 13684 / 5 | 10.974 s / 5123.7 / 32768 / 32767 / 23 |
| 电池 c2 | 1.334 s / 4261.1 / 32768 / 15932 / 8 | 12.147 s / 4526.8 / 32768 / 28422 / 34 |
| AC c1 | 1.268 s / 10610.2 / 32768 / 30690 / 6 | 23.564 s / 3905.6 / 32768 / 31507 / 45 |
| AC c2 | 5.695 s / 5372.5 / 32768 / 27200 / 29 | 34.496 s / 2446.4 / 32768 / 30241 / 20 |

W2/W3 仍有高能量声学事件（多与开关盖/搬动等现场动作时段重合，但音频本身不能自动归因），**不纳入也不影响 suspend handback 的 Stage A 结论**；WAK/resume `REFM`、daemon 重新接管曲线、PL 重写和这些窗口的声学/时序行为均**未宣称已修复**，留待独立验证。

## 5. 前后状态

- AC：pre `AC=0/Discharging/CAP=90/on_battery=true/power-saver/10W/10W/managed/quiet/vendor off/errors 全 0/last_reason=none`（16:51:18，插电前快照）；post `AC=1/Charging/CAP=91/balanced/17W/17W/managed/quiet/vendor off/errors 全 0/last_reason=resume`。
- 电池：pre 与 post 均 `AC=0/Discharging/CAP=100/on_battery=true/power-saver/10W/10W/managed/quiet/vendor off/errors 全 0`；post `last_reason=resume`。
- 两个采集均 `panasonic_heartbeat=1`、`pwm1=0`、`pwm1_enable=2`；无 watchdog/thermal/ACPI/无效温度错误增长。

## 6. 文件与复现

- `ac_*` / `battery_*`：pre/post 状态、meta、stop meta、arecord 日志、trace、raw 音频。
- `baseline_*`：旧模块（完整四步）基线 trace/meta/raw，用于 A/B 对照（基线时钟/arecord 启停时间戳不完整，绝对对齐仅为近似）。
- `upower_power_timeline.txt`：AC 插入/充电和电池放电时间线。
- `capture/`：采集脚本与 `capture/README.md`（`stageB_arm.sh` 为电池最终版；`stageB_arm_ac.sh` 为依据实际 AC 产物重建的 AC 时版本，非逐字节原件；`stageB_stop.sh`/`stageB_mic_wrapper.py` 共用）。
- `analyze.py` + `analysis.txt`：可复现分析（需要 numpy；trace/状态断言失败会非零退出；末行 `ALL STAGE B TRACE/STATE ASSERTIONS: OK`；AC/旧基线耗时只打印近似值）。
- `sha256sum.txt`：本目录文件校验（不含自身）。

```sh
cd ec/evidence/stageB-suspend-2027-01-01
python3 analyze.py > analysis.txt
tail -1 analysis.txt
# ALL STAGE B TRACE/STATE ASSERTIONS: OK
```

## 7. 结论（严格限 Stage A suspend handback 范围）

正常 `MANAGED`+`vendor_perf=off` 下，AC 与电池共 4 次真实 suspend 均在 `PM_SUSPEND_PREPARE` 只执行 `FSL(0)→SEPL(1)`（各 `ret=0`，无 `SEFM(0)`/`EC88(0x79)`、无 fallback、错误计数保持 0），resume 后状态健康，且现场操作者在 AC/电池两轮测试均报告没有此前可闻的 suspend 风扇爆音。**Stage A suspend-only handback 的 Stage B 真机验证通过（限此范围）**；内部 DMIC 未直接覆盖 handback 的声学区间，W2/W3 及其高能量事件单列不归因；WAK/resume、daemon 接管曲线、`REFM`、vendor-on/off_pending 真机与历史 M3/P5/P6 waivers 均保持未宣称/未关闭。
