# CF-SV1 Thermal

面向 Panasonic CF-SV1（`CFSV1*`）的 Linux 热/功耗治理主线（2.x 重写）：out-of-tree `panasonic_ec` hwmon 内核模块 + 单一 Rust `sv` 二进制（daemon + CLI）+ systemd/udev 集成 + Debian/RPM/Arch 打包骨架。

本仓库继承原 `CF-SV1 Thermal` / `sv-next` 主仓库名；2.1.3 及更早版本的历史源码与发行资料保留在 `CF-SV1 Thermal old/`（仅归档，仅供追溯，不参与当前 2.x 主线的构建和发行）。为保持 0.2.0-12 → 2.1.4 升级兼容，包名/二进制/服务名/配置路径仍为 `sv` / `sv.service` / `/usr/bin/sv` / `/etc/sv` / DKMS `panasonic-ec`（不做破坏升级的全量改名）。

当前主线不是旧 `sv` 的换壳：没有 `acpi_call`、没有 `sv-hw` 独立 EC 执行器、没有 sentinel/timer、没有 `sv-acpi-guard`、没有 `sv-tray`。EC/风扇/PL 边界由内核模块暴露并约束，用户态 `sv` 守护进程只通过模块 sysfs 做策略控制。

## 平台支持

- 目标机型：Panasonic CF-SV1（DMI `CFSV1*`）。
- 只读/观测命令可在非目标机上按实际可见 sysfs 运行；接管控制依赖 `panasonic_ec` 模块与对应硬件 ABI。

## 组成

- `kernel/panasonic-ec/`：out-of-tree hwmon 模块（`panasonic_ec`），提供受控 ABI。
- `userspace/`：单个 std-only Rust crate，产出 `sv`（`sv daemon` + CLI）。
- `systemd/`：`sv.service`、sysusers/tmpfiles/modules-load/udev 规则与默认配置。
- `packaging/`：Debian/RPM/Arch 打包骨架与 DKMS 配置。
- `docs/`：ABI/契约/daemon/CLI/门禁等文档；`tests/`、`scripts/` 为离线测试与证据脚本。

## 安装

仓库内提供离线 Debian 打包脚本与 RPM/Arch 骨架；实际构建/安装细节见 `packaging/README.md`。

```sh
# Debian（离线构建示例，需本机工具链/依赖）
bash packaging/deb/build-deb.sh
sudo apt install ./ec/evidence/p6/menu-sv_<version>_amd64.deb
```

默认配置安装到 `/etc/sv/config.toml`（包 conffile，默认内容见 `systemd/config.toml`）。systemd 单元为 `sv.service`；运行时状态在 `/run/sv/`。显式 mode 意图为 root-only `/etc/sv/mode`（`0644 root:root`，`/etc/sv` 为 `0755 root:root`）；`/var/lib/sv/{tier,turbo}`（目录 `2775 sv:sv-ctl`）由 `sv-ctl` 组用户按既有权限写入；legacy `/var/lib/sv/mode` 不再读取（包升级/首次安装按信任策略迁移可信内容并移除旧文件；不可信旧内容不提升，由受信 `firmware_handback` 配置决定）。

## 常用命令

命令以 `sv --help` / `docs/cli.md` 为准；以下为常用入口：

```sh
sv status                  # 守护/配置/遥测/状态摘要
sv sensors                 # 温度/功耗/风扇/PL/错误等传感器读数
sv doctor                  # 只读自检（文本/--json/--kv）
sv overview                # 人类摘要；--follow 周期刷新
sv policy                  # 当前有效策略/意图/来源

sv tier [auto|power-saver|balanced|performance]
sv turbo [auto|on|off]
sv fan-profile [quiet|cool|list]
sv pl [auto|<w>|<pl1> <pl2>|--reset|--clear]
sv firmware [on|off|status] # 或 sv mode ...
sv preset [quiet|cool|max]

sv config                  # 查看生效配置
sv config migrate --from /etc/sv.conf --to /etc/sv/config.toml --dry-run
sv menu                    # 交互菜单（TTY 富菜单；非 TTY/TERM=dumb 线性模式）
```

说明：

- `sv restore` 写入默认 handback 配置与默认意图并 reload；不停止服务、不改 autostart。
- `sv off` / `sv on` / `sv autostart ...` 为 systemd 服务控制命令；危险操作在菜单中需要显式确认。
- `--dry-run` 用于预览写操作；`--json` / `--kv` 提供机器可读输出（具体字段以实际输出为准）。

## 安全与 fail-safe

- `panasonic_ec` 内核模块负责 EC/风扇/PL ABI 暴露与边界检查；用户态不直接做 ACPI/EC 原始写。
- `sv daemon` 以非特权 `sv:sv` 运行（systemd 硬化，见 `systemd/sv.service`），通过 sysfs 控制已发现的 `panasonic_ec` hwmon。
- 配置严格解析、fail-closed：非法/未知配置不会覆盖为“看似正常”的状态。
- 启动与运行中存在安全门禁：不满足接管条件、配置非法、显式 handback、或热/看门狗/错误等安全路径下，会按设计保持/回到 firmware handback 状态，不自动越权恢复控制；具体语义以 `docs/contract.md` / `docs/daemon.md` 为准。
- mode 权限边界（security 批次 2）：`sv firmware/mode` 仅 root 可写（config-first 后写 `/etc/sv/mode` `0644 root:root`）；`sv-ctl` 组不可写/替换/删除 `/etc/sv/mode`，只能按既有权限写 `/var/lib/sv/{tier,turbo}` 与 `/run/sv-sentinel/manual-fan`。`/etc/sv/mode` 缺失/非法/symlink/非普通/超大/不可读时保守交还固件（`System`）；daemon 在 `ProtectSystem=strict` 下只读 `/etc/sv/mode`。详见 `docs/decisions/2027-01-02-security-batch2.md`。

## 测试与证据

- Rust 用户态测试：`cd userspace && cargo test --offline --locked`
- 离线门禁/打包检查：`scripts/m3-offline-check.sh`、`scripts/m4-offline-check.sh`、`scripts/check-versions.sh` 等（按需运行）。
- 真机/部署/热行为证据按契约记录在 `ec/evidence/`；README 不宣称未验证项已通过。

## 文档

- 设计基线：`design.md`
- 契约/ABI：`docs/contract.md`、`docs/abi.md`
- daemon/CLI：`docs/daemon.md`、`docs/cli.md`
- 门禁/测试报告：`docs/gates.md`、`docs/test-report.md`
- 打包/升级说明：`packaging/README.md`

## 状态

- 当前源码/打包版本源：`packaging/version.env`（`VERSION=2.2.1`，`REVISION=1`）；当前包版本 `2.2.1`（未发布候选）。
- 项目仍在持续收口中；是否可在某台机器上部署、升级或执行现场验证，以对应契约、证据与安全门禁为准。

许可证：MIT（见 `LICENSE`）。
