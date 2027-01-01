# panasonic-ec (M1 read-only + M2 controlled-write + M3 safety hardening)

离线构建目录；**不自动加载模块、不安装、不调用任何 ACPI/EC 方法**。

- M1 真机只读验收已完成（`docs/gates.md` M1-8）。
- M2 历史：M2-1/M2-2/M2-3 verifier 快速 PASS；M2-4A 真机写 EC 步骤 0–6 通过；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；观察项见 `docs/gates.md` M2-4A–C），不标 M2 全量通过。
- **M3 离线实现/自检已获独立 verifier PASS（接受 `81ec1d7`）；M3-3 真机前文档/方案澄清已提交（`046c15b`）；M3-4A 真机低风险子集 A/B/C/E/F 已执行并通过，G 项 `SKIPPED`；M3 真机演练未执行完整全量，不标 M3 完整通过/完成**：证据 `ec/evidence/m3/m3-offline-*.txt` 与 `ec/evidence/m3/real-*.txt`；M3-4A 实际：A 默认加载/零写（HWMON=hwmon8、firmware/mode3/cool/hb0/errors 0/0、零 sysfs 写、rmmod exit0 无残留）；B 参数/心跳边界（合法 5/30 加载 exit0/回读、非法 4/31/0/-1 exit1 无模块/sysfs/EC 读写；非 MANAGED 普通 heartbeat 写 exit1 状态不变（真机仅捕获 write_exit=1/状态与 errors 不变，未捕获 stderr errno 文本；精确 `-EPERM`/`-EINVAL` 由 host selftest/code 断言）；managed takeover/heartbeat/有效 handback firmware exit0 读回一致）；C 心跳保持 8 次 + 停止 sleep 8 后 watchdog 交还（firmware/mode3/cool/hb0/watchdog_timeouts=1/thermal_trips=0/acpi=0/invalid=0/die_source=ok/last_reason=watchdog，+1s 稳定）；E 临界低风险观察（die_source=ok/thermal_trips=0/acpi=0/invalid=0/last_reason=none，temps 21150/20050/19550/23750/22150 m°C，未加热/未改阈值/无 false trip）；F 默认 5 次加载卸载 exit0 无残留 + 1 次 MANAGED rmmod exit0 无残留（卸载后无法读回 handback 结果，以 rmmod exit0/无残留/无 dmesg 异常为证，exit handback 为 best-effort 写 EC）；G 跳过：suspend/resume（`mem_sleep=[s2idle]`、无本地控制台/未验证可靠 RTC 唤醒，禁止经 SSH 强行 `echo mem`）、AML 失败注入（无安全非后门真机注入器，host mock 覆盖，不新增放宽/调试参数）、真实超温（不人为加热/改阈值/越安全线，host/static 覆盖）、reboot/shutdown notifier（未触发未验证）；最终无模块/无 sysfs、hwmon 恢复 8 项、旧 `sv` 无包/无 unit、old repo 未变、无 rollback、模块 sha256 不变；M2 carry-over 未验证项保留；M4–M5 未执行。

## 离线编译

```sh
make -C /lib/modules/$(uname -r)/build M="$PWD/kernel/panasonic-ec" modules
```

或在 `kernel/panasonic-ec` 目录：`make KDIR=/lib/modules/$(uname -r)/build`。
默认 `KDIR ?= /lib/modules/$(shell uname -r)/build`；`modules` 只生成
`panasonic-ec.ko` 等构建产物，不执行安装或加载。构建产物由本地
`.gitignore` 忽略。

## 模式与 ABI（M3）

- 默认加载即暴露 M2 写属性（0664）与只读属性（0444）；归属仍默认 `FIRMWARE`。默认加载本身零 EC 写；但 `panasonic_ownership=firmware`、`pwm1_enable=3` 是有效交还写命令（会写 EC，执行 handback 序列），`panasonic_ownership=managed` takeover 也写 EC。未 `MANAGED` 仅拒绝普通控制写（`panasonic_heartbeat`、`pwm1_enable=1/2`、`pwm1`、`power1_cap`、`panasonic_curve` 等），不包含有效 `firmware`/`pwm1_enable=3` 交还命令；零写验证必须采用只读加载/读属性/校验 `panasonic_errors` 等不执行交还写入的方式。M2 的 `allow_writes` 解锁参数已移除（M1/M2 历史证据保留）。
- 唯一模块参数：`heartbeat_timeout`（int 0444，默认 15，允许 5–30 秒；init 对越界/0/负值返回 `-EINVAL`）；无放宽 DMI/PL/曲线/安全上限/关闭保护的参数。
- M2 写 ABI：`panasonic_ownership`、`pwm1_enable`(1/2/3)、`pwm1`(0–100%)、`power1_cap`([3,20] 整数 W，EPLT=10)、`power1_cap_min/max`(0444)、`panasonic_curve`(cool/quiet)；写属性 0664，只读属性 0444；所有 ACPI 调用同一 mutex 串行化，失败即标记 FIRMWARE 并尝试一次 best-effort 交还；白名单仅 `EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`/`SEFM`/`SEPL`/`EC88`/`TFN1._FSL`；禁止裸端口/任意 AML/`acpi_call`/PL 0x00/0xFF。
- M3 新增行为（详见 `docs/abi.md`）：
  - `panasonic_heartbeat`（0664）读 1/0；写仅 `1`（可带单个换行）且需 `MANAGED`，非法 `-EINVAL`、未 `MANAGED` `-EPERM`、零 EC 写；接管/刷新启动截止；独立 watchdog delayed work 每 1 s，超时交还固件、`watchdog_timeouts++`、原因 `watchdog`。
  - 独立 thermal delayed work 每 1 s：skin = skin1/skin2 有效最大、VR = vr、die = thermal zone `x86_pkg_temp`/`TCPU` 有效最大；阈值 skin≥43000/VR≥52000/die≥90000 m°C、连续 3 次触发；die 缺失降级仅 EC skin+VR 并报告 `die_source=degraded`；触发即使 FIRMWARE 也强制 cool+firmware 交还、`thermal_trips++`、原因 `thermal`；thermal work 每秒执行 `EC50` 读（非写）。
  - suspend 前取消 work；Stage A 离线设计（历史背景；Stage B 真机结果见下）：正常 `MANAGED`+`vendor_perf=off` 仅尝试 `Fsl(0)→SEPL(1)`（无 `SEFM(0)`/无 `0x79` 写），成功软件置 `FIRMWARE`、清 override/`pl_active`/心跳/streak、原因 `suspend`，预期硬件风扇曲线维持 quiet；任一步失败计错一次、保留 `last_reason=suspend`，回退未改动完整四步 fail-safe（失败项逐项计错、无递归）；`vendor_perf=on`/未知保留完整四步，`FIRMWARE` suspend 零 EC 写。`mark_firmware()` 的 `curve=cool` 仅为软件状态，不证明 `0x79` 变为 COOL；WAK/resume 与 daemon 接管曲线行为不在 Stage A 宣称范围，Stage B 分窗口测量（`PM_SUSPEND_PREPARE` handback / `PM_POST_SUSPEND` 到 daemon 接管 / 接管后稳态）。
  - Stage B 真机结果（2027-01-01；CF-SV1；仅限 Stage A suspend handback）：AC 先/电池后各 2 周期 ftrace 均只记录 `FSL(0)→SEPL(1)` 两条 `ret=0` 操作（无 `SEFM(0)`/`EC88(0x79)`/fallback），post 状态 `managed/quiet/vendor_perf=off/errors=0/last_reason=resume`，操作者两轮均无爆音；内部 DMIC 三窗口已分开记录，但 `arecord`/ALSA 缓冲使 raw 在 `PM_SUSPEND_PREPARE action=3` 前 37–145 ms 停止，精确 handback 声学区间未直接进入 raw（W1 依据听感+ftrace；W2/W3 单列，不宣称 WAK/resume 或 daemon 接管曲线修复）。测试后已恢复安装 DKMS 模块；证据 `ec/evidence/stageB-suspend-2027-01-01/`。
  - resume 后保持 `FIRMWARE`（不自动 `MANAGED`）、清心跳/streak、原因 `resume`、重排 work；reboot 关机/重启交还（原因 `reboot`）；exit 取消 work、注销 notifier/设备后若 `MANAGED` 交还（原因 `exit`）。
  - reboot notifier 边界（批次 1 Item 6，设计边界不伪修）：`SYS_POWER_OFF`/`SYS_HALT`/`SYS_RESTART` 触发后置 `paused=1` 并取消 watchdog/thermal work，MANAGED 时交还固件；模块随后保持 paused，watchdog/thermal 与 F-005 pending handback 重试均停止直到卸载/重载或关机完成。内核 reboot notifier 无“重启取消/失败恢复”回调，且关机阶段停止 AML 写是正确 fail-safe 方向，故不自动恢复；若关机中止且模块仍在内存，操作者/服务应在安全状态下 `rmmod`/`modprobe`（或重新加载）重新启用保护。真机 reboot notifier 未验证。
  - `panasonic_errors` 保留前两行 `acpi_errors=`/`invalid_temp=`，追加 `watchdog_timeouts=`/`thermal_trips=`/`die_source=`/`last_reason=none|watchdog|thermal|suspend|resume|acpi_fail|reboot|exit`；F-005 起在其后追加 `handback_pending=`/`handback_retries=`（前六行兼容、additive）；AML 写失败置 `last_reason=acpi_fail`、不重试原操作。
  - F-005 有界 handback 重试：`fail_safe` 失败后保持 `handback_pending=1`，watchdog work 每 1 s tick 先 `panasonic_ec_handback_retry_step`（等待 `PANASONIC_EC_HANDBACK_RETRY_WAIT=5` 个 tick，最多 `PANASONIC_EC_HANDBACK_RETRY_MAX=5` 次完整 4-op 重试），成功确认清除 pending；达到上限后不再 AML 写，pending 仍可观测；`mark_firmware`/suspend 两段式成功/resume 不清除既有 pending。
- M3-2 init 修正：`panasonic_ec_init()` 仅通过 `thermal_zone_get_zone_by_name("x86_pkg_temp"/"TCPU")` 检查 die zone 存在性，不读取温度/不调用 `thermal_zone_get_temp`/不评估 ACPI。已知非阻塞：verifier 指出的 `tests/m3/check_static.py` 空检查/弱检查本轮不修改（保持已验证模块/测试哈希），留后续清理轮。
- M1/M2 只读属性、温度映射、可见性与 `panasonic_errors` 前两行兼容保留；不实现 M4 daemon/CLI/IPC/打包；udev 规则仅 `chgrp -R sv /sys%p`，`sv` 组与规则安装待 M4；M3 真机低风险子集 A/B/C/E/F 已通过，G 项（suspend/resume、AML 真机注入、真实超温、reboot/shutdown）SKIPPED/未验证；M3 完整演练未执行、不标 M3 完整通过/完成。

## 离线检查

```sh
bash scripts/m3-offline-check.sh
```

纯离线：构建模块、运行 M1/M2/M3 host 自检、M3 静态检查、`udevadm verify`、
modinfo 校验；不加载模块、不访问 EC/ACPI、不调用旧服务和系统配置。
`scripts/m1-offline-check.sh`/`scripts/m2-offline-check.sh` 委托该统一检查并保留历史输出说明。
