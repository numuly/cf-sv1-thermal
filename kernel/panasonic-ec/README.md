# panasonic-ec (M1 read-only + M2 controlled-write offline build)

离线构建目录；**不自动加载模块、不安装、不调用任何 ACPI/EC 方法**。M2 真机
写 EC 已由用户长期预先授权（见 `docs/authorization.md`），M2-4A 真机写 EC
步骤 0–6 已于 2026-12-22 执行并通过（证据 `ec/evidence/m2/real-write-*.txt`）；
M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受
`4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3/
未执行；观察项见 `docs/gates.md` M2-4A–C），不标 M2 全量通过；M3–M5 未执行。

## 离线编译

```sh
make -C /lib/modules/$(uname -r)/build M="$PWD/kernel/panasonic-ec" modules
```

或在 `kernel/panasonic-ec` 目录：`make KDIR=/lib/modules/$(uname -r)/build`。
默认 `KDIR ?= /lib/modules/$(shell uname -r)/build`；`modules` 只生成
`panasonic-ec.ko` 等构建产物，不执行安装或加载。构建产物由本地
`.gitignore` 忽略。

## 模式与 ABI

- 默认 `allow_writes=0`：M1 只读兼容；只暴露 5 路温度/5 label、ownership
  0444 恒 `firmware`、CEFM/EPLE/PEN1/PEN2/errors 0444；**无写属性、无写路径**；
  写入口拒绝 `-EPERM`；exit 不调用任何 ACPI 写/评估。
- 显式 `allow_writes=1`：解锁 M2 受控写 ABI（见 `docs/abi.md`）：
  `panasonic_ownership`、`pwm1_enable`、`pwm1`(0–100%)、`power1_cap`
  ([3,20] 整数 W，EPLT=10)、`power1_cap_min/max`、`panasonic_curve`(cool/quiet)；
  写属性 0664，只读属性 0444；所有 ACPI 调用同一 mutex 串行化，失败即标记
  FIRMWARE 并尝试一次 best-effort 交还；不实现 M3 心跳/看门狗/临界保护/
  suspend-resume。
- 仅 `allow_writes` 一个模块参数，无任何放宽 DMI/PL/曲线/安全上限的参数。
- M1 真机只读验收已完成；M2 真机写 EC 步骤 0–6 已按长期授权执行并通过（见 `docs/gates.md` M2-4A–C 与 `ec/evidence/m2/real-write-*.txt`），M2-4A 真机步骤 0–6 与 M2-4B/4C 文档收口已由独立 verifier 最终复核 PASS（接受 `4bcd49e`）；M2 完整门禁仍未全关（旧栈恢复演练未执行、suspend/resume 归 M3；观察项），不标 M2 全量通过/完成；M3 心跳/看门狗/临界保护/suspend-resume 不实现，udev 规则下发/组权限待 M4。

## 离线检查

```sh
bash scripts/m2-offline-check.sh
```

纯离线：构建模块、运行 M1/M2 host 自检、静态检查、`udevadm verify`、modinfo
校验；不加载模块、不访问 EC/ACPI、不调用旧服务和系统配置。
