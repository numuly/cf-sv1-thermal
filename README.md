# CF-SV1 Thermal

<p align="center"><a href="README.md">简体中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a></p>

面向 Panasonic CF-SV1 的 **Linux 散热与性能管理工具**：逆向 SV1 的全部风扇与功耗 EC 参数，通过 out-of-tree `panasonic_ec` hwmon 内核模块在 Linux 下完整控制该机型的风扇与功耗设置。

支持根据温度和系统负载自动调节，也支持手动调整风扇、CPU 性能和功耗，让电脑在安静、低温、高性能和省电之间灵活切换。

当前 2.x 主线采用 out-of-tree `panasonic_ec` hwmon 内核模块 + 单一 std-only Rust `sv` 二进制（daemon + CLI）+ systemd/udev 集成；不再依赖 `acpi_call`、`sv-hw`、sentinel/timer、`sv-acpi-guard`、`sv-tray`，用户态只通过 sysfs 控制模块。历史旧版源码与文档保留在 `CF-SV1 Thermal old/`（仅归档，不参与当前构建和发行）。

## 平台支持

- **只支持 `CFSV1*`**：EC 寄存器、命令字节、温度表与 sysfs ABI 均为 CF-SV1 常量；配置只选择策略与风扇档名，不能新增机型，见 `docs/contract.md` / `docs/abi.md`。
- 只读/观测命令可在非目标机上按实际可见 sysfs 运行；接管控制依赖 `panasonic_ec` 模块与对应硬件 ABI。

## 安装

```sh
sudo apt install ./sv_*.deb
sudo dnf install ./sv-*.rpm
sudo pacman -U sv-*.pkg.tar.zst
```

依赖 `systemd` 与 `dkms`（内核 headers、`mokutil` 为推荐项），不再需要安装 `acpi_call`。首次安装在受支持硬件上会启用 `sv.service` 并提示重启；重启后由 `modules-load.d` 加载模块、`sv.service` 启动。依赖、离线预检与 Secure Boot/MOK 细节见 `packaging/README.md`；升级 sv 会按需重建 `panasonic_ec` 并在安全条件下短暂交还固件。

## 常用命令

细节以 `sv --help` / `sv help <command>` 为准；选项以实际输出为准。

```sh
sv status                  # 配置/遥测/守护状态摘要
sv sensors                 # 温度/功耗/风扇/PL/错误等只读传感器
sv policy --kv             # 当前生效策略/意图/期望 lever（支持 --json/--kv）
sv doctor [--all|--json]   # 只读健康检查；不健康时 exit 1
sv tier [auto|power-saver|balanced|performance]  # auto：AC 全核忙 10 s 进 performance，不再全核忙 60 s 回 balanced；电池或电源状态未知时强制 power-saver
sv turbo [auto|on|off]     # 睿频策略；受温度/故障/电池 guard 约束
sv firmware [on|off]       # on 把风扇/PL/EPP 交还固件，off 回到闭环 sv
sv pl [auto|N [M]|--reset|--clear]  # 设置 PL（每个 3..=20 W）或恢复自动
sv fan-profile [quiet|cool|list]  # 查看/切换风扇档位
sv restore                 # 重置配置与意图到默认（交还固件）；不停服务、不改 autostart
sv off / sv on             # 停/起 sv.service（off 不改 turbo；autostart 不动）
sv menu                    # 交互菜单（TTY 富菜单；管道/TERM=dumb 线性模式）
```

`sv mode` / `sv intent` 只是**兼容别名**，不是主入口；`--dry-run` 全局只计划不写入；安全相关写操作（`firmware`/`restore`/`off`/`on`/`autostart` 等）需要 root 权限。

## 机器可读与退出码

- 成功时 `--json` 输出 `{"schema_version":1,"ok":true,"command":"…","data":{…}}`；失败时 stdout 恰好一个 `{"schema_version":1,"ok":false,"command":"…","error":{"code":"…","message":"…"}}`。
- `--kv` 输出平坦 `key=value` 行；`--json` 与 `--kv` 同时出现为用法错误（exit 2）。
- 退出码：`0` 成功、`1` `sv doctor` 不健康、`2` 用法/配置错误、`3` IO/服务失败或传感器降级。

## 安全 / fail-safe

基线 cool，任何组件崩溃后机器不会比 cool 更热：`panasonic_ec` 内核模块是唯一 EC/ACPI 执行器，只接受白名单方法与值域；`sv` 守护进程以非特权 `sv:sv` 运行（systemd 硬化，无 CAP），只通过 hwmon sysfs 控制，不直接访问 EC/ACPI。不再需要 `acpi_call`、`sv-hw`、独立哨兵/timer 或 `sv-acpi-guard`。

内核侧独立保护：心跳超时 watchdog 与临界温度 thermal trip（任何 ownership 下强制 cool/交还固件）；挂起/恢复/重启/ACPI 失败均保持或回到 firmware handback，不自动越权恢复控制。用户态配置严格解析、fail-closed：启动/重载时配置非法、错误计数非零、温度不安全或传感器缺失都会保持/回到 firmware 交还，需要显式 `sv firmware off`（或修复后 `systemctl reload sv`）才重新接管。控制权意图 `/etc/sv/mode` 仅 root 可写（`0644 root:root`）；`sv-ctl` 组仅按既有权限写 `/var/lib/sv/{tier,turbo}` 与手动风扇 marker。

## 上线 / 回滚

新装、升级与回滚都通过发行包完成；升级保留 `/etc/sv/config.toml`、意图与 `/etc/default/sv`，按需重建 DKMS 模块并在安全条件下重启服务。

回滚时重新安装上一版本发行包，然后运行 `sv doctor` 核对。安装/升级/卸载脚本、DKMS 自动重建、MOK 与回滚细节见 `packaging/README.md`。

## 测试

```sh
cd userspace
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
cd ..
bash scripts/check-versions.sh
bash scripts/m4-offline-check.sh   # 含 m3 内核构建/自检、用户态测试与打包离线检查
```

`scripts/m4-offline-check.sh` 最后一行应为 `M4 OFFLINE CHECK: OK`；离线门禁不加载模块、不写 EC、不改系统。真机/部署/热行为证据按契约记录在 `ec/evidence/`；README 不宣称未验证项已通过。

## 文档

- 打包/升级/回滚：[packaging/README.md](packaging/README.md)
- 设计基线：[design.md](design.md)
- 契约/ABI：[docs/contract.md](docs/contract.md)、[docs/abi.md](docs/abi.md)
- daemon/CLI：[docs/daemon.md](docs/daemon.md)、[docs/cli.md](docs/cli.md)
- 门禁/测试报告：[docs/gates.md](docs/gates.md)、[docs/test-report.md](docs/test-report.md)
- 重构与决策记录：[docs/refactor-plan.md](docs/refactor-plan.md)、`docs/decisions/`
- 开发/操作规则：[AGENTS.md](AGENTS.md)

许可证：MIT，见 [LICENSE](LICENSE)；代码仓库 `numuly/cf-sv1-thermal`。
