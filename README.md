# CF-SV1 Thermal

面向 Panasonic CF-SV1 的 **Linux 散热与性能管理工具**：逆向 SV1 的全部风扇 EC 参数，解决 Linux 下无法完整控制该机型风扇与功耗设置的问题。

支持根据温度和系统负载自动调节，也支持手动调整风扇、CPU 性能和功耗，让电脑在安静、低温、高性能和省电之间灵活切换。

> 本文按 `master` 描述；最新发行包 **2.1.3** 的 `sv doctor` 为 **16 项**，不含
> `kernel_profile`/`ec_policy`/`ppd_backend` 等只读观测。

## 平台与前提

- **只支持 `CFSV1*`**：AML 路径、命令字节、寄存器与温度表均为 CF-SV1 常量；配置只选风扇档名，不能新增机型，见 `docs/PLATFORMS.md`。
- **Secure Boot**：开启时首次安装需要一次性 MOK 登记；缺模块/headers/MOK 时只读预检会打印确切命令，见 `DEPLOYMENT.md`。
- **与上游 Python `panafanpwrd` 的关系**：借鉴其 EC 接口认知、独立实现，不依赖、不反哺；该 Python 执行器已退役。
- **发行包**：DEB / RPM / Arch 与校验和文件 `SV-2.1.3-SHA256SUMS` 见 GitHub `numuly/cf-sv1-thermal` 的 Releases 页面。

## 安装

```sh
sudo apt install ./sv_*.deb
sudo dnf copr enable rhea/acpi_call && sudo dnf install ./sv-*.rpm
sudo pacman -U sv-*.pkg.tar.zst
```

依赖、只读预检与 Secure Boot/MOK 细节见 `DEPLOYMENT.md`；升级 sv 会重启栈（风扇/PL 短暂交还固件），但不会重装/重建 `acpi_call`。

## 常用命令

细节以 `man sv` / `sv help --all` 为准；选项以 `sv help` 的实际输出为准。

```sh
sv status                  # 治理器/执行器/风扇/PL/电源/PPD/档位/温度摘要
sv policy --kv             # 策略文件唯一读取入口（含实际值）
sv tier [auto|...]         # auto：AC 上全核忙 10 s 进、空闲 60 s 出；电池强制省电
sv turbo [auto|on|off]     # 睿频策略；自动档/非法文件/电源未知下写入被拒绝
sv firmware [on|off]       # on 把风扇/PL/EPP 交还固件/PPD，off 回到闭环 sv
sv restore                 # 真跑交还；不停服务、不改 autostart、不删配置
sv off / sv on             # 停/起整套（off 不改 turbo；autostart 不动）
sv doctor [--all|--json]   # 17 项只读自检（master 17 项；2.1.3 包 16 项）；默认只报异常
```

功率上限（PL 包络）为 10/17/20 W 三档，按温度与负载下压。

`sv mode` / `sv intent` 只是**隐藏兼容别名**，不是主入口；`sv --dry-run --once` 影子跑一拍（只决策、不写 EC）。

## 机器可读与退出码

- 成功时 `--json` 输出原 envelope；失败时 stdout 恰好一个 `{"ok":false,"error":"…"}`。
- `sv status --json` 的 `ppd`/`ppd_error` 是执行器遗留字段，恒为 `null`（wire 形状保留）；当前真值看 `ppd_local`/`ppd_local_error`，`ppd_source` 给出 `local|error|unknown`。
- 退出码：`0` 成功、`1` 运行失败、`2` 用法错误、`3` 执行器没有可用答复、`4` 执行器明确拒绝。
- 按字面读 `ppd` 的脚本会永远拿到 `null`。

## 安全 / fail-safe

基线 cool，任何组件崩溃后机器不会比 cool 更热；`sv-hw` 是 **SV 内部唯一**的 EC 执行器，`sv-ctl` 组只有读权限，EC 写请求只接受 root 或 `sv` 服务账号。
独立热哨兵（`sentinel/` + timer）在温度持续过高、执行器 `failed` 或心跳超时时执行 `sv fan-profile cool` 并停 `sv.service`。
`sv-acpi-guard.service` 排在 `sv-hw` 之前修复并加载 `acpi_call`；安装/升级预检会点名缺模块/headers/MOK 的确切命令。

## 上线 / 回滚

```sh
sudo scripts/deploy.sh --build
sudo scripts/deploy.sh --build --dry-run
sudo scripts/rollback.sh
sudo scripts/rollback.sh --check
```

命令语义、备份与回滚细节见 `DEPLOYMENT.md`。

## 测试

`scripts/run-all-tests.sh` 跑全量门禁（最后一行必须为 `ALL GATES PASSED`）；私有 oracle 缺失会硬 FAIL，可设 `PY_ORACLE_DIR` 指向自己的副本；只跑 Rust 用 `cargo test --offline --locked --all-features -- --test-threads=1`。行为基线为 13 个场景（见 `crates/sv-sim/traces/`）。

## 文档

- 部署/升级/回滚：[DEPLOYMENT.md](DEPLOYMENT.md)
- 文档索引与时效：[docs/README.md](docs/README.md)
- 门禁与验收判据：[docs/GATES.md](docs/GATES.md)
- 术语表：[docs/GLOSSARY.md](docs/GLOSSARY.md)
- 平台支持说明：[docs/PLATFORMS.md](docs/PLATFORMS.md)
- 开发/操作规则：[AGENTS.md](AGENTS.md)

**当前状态**：2.1.3 已包含两进程（`sv` + `sv-hw`）/哨兵/guard；`Fact`/`Belief`/`WriteOnly`/`Event`/`Ledger.last_write_ok` 等预留类型已删除（见 `DESIGN.md` §7.0）。

许可证：MIT，见 `LICENSE`；代码仓库 `numuly/cf-sv1-thermal`。
