# panasonic-ec (M1 read-only + M2 controlled-write + M3 safety hardening)

离线构建目录；**不自动加载模块、不安装、不调用任何 ACPI/EC 方法**。

- M1 真机只读验收已完成（`docs/gates.md` M1-8）。
- M2 历史：M2-1/M2-2/M2-3 verifier 快速 PASS；M2-4A 真机写 EC 步骤 0–6 通过；M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；观察项见 `docs/gates.md` M2-4A–C），不标 M2 全量通过。
- **M3 离线实现/自检完成（2026-12-23；M3 真机演练未执行，不标 M3 通过/完成）**：证据 `ec/evidence/m3/m3-offline-*.txt`；M3 真机演练方案见 `docs/gates.md` M3；M2 carry-over 未验证项保留；M4–M5 未执行。

## 离线编译

```sh
make -C /lib/modules/$(uname -r)/build M="$PWD/kernel/panasonic-ec" modules
```

或在 `kernel/panasonic-ec` 目录：`make KDIR=/lib/modules/$(uname -r)/build`。
默认 `KDIR ?= /lib/modules/$(shell uname -r)/build`；`modules` 只生成
`panasonic-ec.ko` 等构建产物，不执行安装或加载。构建产物由本地
`.gitignore` 忽略。

## 模式与 ABI（M3）

- 默认加载即暴露 M2 写属性（0664）与只读属性（0444）；归属仍默认 `FIRMWARE`，未显式写 `panasonic_ownership=managed` 前不写 EC。M2 的 `allow_writes` 解锁参数已移除（M1/M2 历史证据保留）。
- 唯一模块参数：`heartbeat_timeout`（int 0444，默认 15，允许 5–30 秒；init 对越界/0/负值返回 `-EINVAL`）；无放宽 DMI/PL/曲线/安全上限/关闭保护的参数。
- M2 写 ABI：`panasonic_ownership`、`pwm1_enable`(1/2/3)、`pwm1`(0–100%)、`power1_cap`([3,20] 整数 W，EPLT=10)、`power1_cap_min/max`(0444)、`panasonic_curve`(cool/quiet)；写属性 0664，只读属性 0444；所有 ACPI 调用同一 mutex 串行化，失败即标记 FIRMWARE 并尝试一次 best-effort 交还；白名单仅 `EC50`/`CEFM`/`EPLE`/`PEN1`/`PEN2`/`SEFM`/`SEPL`/`EC88`/`TFN1._FSL`；禁止裸端口/任意 AML/`acpi_call`/PL 0x00/0xFF。
- M3 新增行为（详见 `docs/abi.md`）：
  - `panasonic_heartbeat`（0664）读 1/0；写仅 `1`（可带单个换行）且需 `MANAGED`，非法 `-EINVAL`、未 `MANAGED` `-EPERM`、零 EC 写；接管/刷新启动截止；独立 watchdog delayed work 每 1 s，超时交还固件、`watchdog_timeouts++`、原因 `watchdog`。
  - 独立 thermal delayed work 每 1 s：skin = skin1/skin2 有效最大、VR = vr、die = thermal zone `x86_pkg_temp`/`TCPU` 有效最大；阈值 skin≥43000/VR≥52000/die≥90000 m°C、连续 3 次触发；die 缺失降级仅 EC skin+VR 并报告 `die_source=degraded`；触发即使 FIRMWARE 也强制 cool+firmware 交还、`thermal_trips++`、原因 `thermal`。
  - suspend 前交还并取消 work；resume 后保持 `FIRMWARE`（不自动 `MANAGED`）、清心跳/streak、原因 `resume`、重排 work；reboot 关机/重启交还（原因 `reboot`）；exit 取消 work、注销 notifier/设备后若 `MANAGED` 交还（原因 `exit`）。
  - `panasonic_errors` 保留前两行 `acpi_errors=`/`invalid_temp=`，追加 `watchdog_timeouts=`/`thermal_trips=`/`die_source=`/`last_reason=none|watchdog|thermal|suspend|resume|acpi_fail|reboot|exit`；AML 写失败置 `last_reason=acpi_fail`、不重试原操作。
- M1/M2 只读属性、温度映射、可见性与 `panasonic_errors` 前两行兼容保留；不实现 M4 daemon/CLI/IPC/打包；udev 规则仅 `chgrp -R sv /sys%p`，`sv` 组与规则安装待 M4；M3 真机演练未执行、不标 M3 通过/完成。

## 离线检查

```sh
bash scripts/m3-offline-check.sh
```

纯离线：构建模块、运行 M1/M2/M3 host 自检、M3 静态检查、`udevadm verify`、
modinfo 校验；不加载模块、不访问 EC/ACPI、不调用旧服务和系统配置。
`scripts/m1-offline-check.sh`/`scripts/m2-offline-check.sh` 委托该统一检查并保留历史输出说明。
