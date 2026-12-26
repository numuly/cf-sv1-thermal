# 部署、升级与回滚（DESIGN.md §6）

本文面向外部使用者与运维者，说明 **SV 2.1.3** 当前怎么安装、升级、切换控制权、
回滚与核对。当前部署只有两条路：发行包（DEB / RPM / Arch）或源码树的
`sudo scripts/deploy.sh --build` / `sudo scripts/rollback.sh`。档位与 auto 行为以
`README.md`（`sv tier`）和代码为准；`docs/ROADMAP.md` 是历史记录，本文不描述策略层。

## 安装与升级（SV 2.1.3：DEB / RPM / Arch）

### 预检与依赖（`acpi_call` / Secure Boot）

三个包共用同一份**只读预检** `scripts/sv-acpi-preflight.sh`，安装后分别位于：

- DEB：`/usr/libexec/sv/sv-acpi-preflight.sh`（`postinst` 的 configure 阶段调用）
- RPM：`%{_libexecdir}/sv/sv-acpi-preflight.sh`（`%post` 调用）
- Arch：`/usr/lib/sv/sv-acpi-preflight.sh`（`post_install` / `post_upgrade` 调用）

它只检查并打印，`apt`/`dnf`/`pacman`/`dkms`/`modprobe` 一个都不调用，始终 exit 0，
所以包管理器不会因为缺少模块、headers 或 MOK 而失败。检查项与提示：

- `/proc/acpi/call` 缺失 → 按发行版给出模块安装命令（Debian `acpi-call-dkms`、Fedora
  `dnf copr enable rhea/acpi_call` 后 `acpi_call-dkms`、Arch `acpi_call-dkms`），再查
  `dkms status` 是否已为当前内核构建；
- `/lib/modules/$(uname -r)/build` 缺失 → 对应内核 headers 命令（Debian
  `linux-headers-$(uname -r)`、Fedora `kernel-devel-$(uname -r)`、Arch 按内核 flavour 选
  `linux-headers` / `linux-lts-headers` 等）；
- Secure Boot 开启 → 一次性 MOK 登记：
  `sudo dkms generate_mok && sudo mokutil --import /var/lib/dkms/mok.pub`，重启后在
  MOK 屏登记密钥。

`sv doctor` 的 `executor` 一项也附带同一段提示（缺模块/headers 时该项变 warn，不新增
只读自检项）。

### 发行包与安装命令

三个包都从标签 `v2.1.3` 构建，发布在 GitHub `numuly/cf-sv1-thermal` 的
Releases（`v2.1.3`），校验和资产为 **`SV-2.1.3-SHA256SUMS`**：

| 平台 | 资产 | 构建方式 |
|---|---|---|
| Debian | `sv_2.1.3-1_amd64.deb` | Debian 13，`dpkg-buildpackage -b -uc -us -d` |
| Fedora | `sv-2.1.3-1.fc45.x86_64.rpm` | Debian 13 构建机 + Fedora 45 宏 + 完整 `rpmbuild -ba`（离线 vendored） |
| Arch | `sv-2.1.3-1-x86_64.pkg.tar.zst` | Arch 环境 `makepkg`（源码 tarball 自引用，该项校验和 `SKIP`） |

**Debian**

```sh
sudo apt install ./sv_2.1.3-1_amd64.deb   # Depends: acpi-call-dkms, dkms；Recommends: linux-headers-amd64, mokutil
sv doctor                                 # 16/0/0（2.1.3 包 = 16 项；master（2.2.0-dev）= 17 项）
```

- 升级 sv 会重启栈（风扇/PL 短暂交还固件、soak 窗口作废），但不会重装或重建
  `acpi-call-dkms`；`apt-get -s install ./sv*.deb` 只应出现 sv。
- 预检在模块、headers、Secure Boot 条件都满足时静默；条件不满足时会打印对应命令。

**Fedora**

```sh
sudo dnf copr enable rhea/acpi_call && sudo dnf install acpi_call-dkms
sudo dnf install ./sv-2.1.3-1.fc45.x86_64.rpm   # acpi_call-dkms 是 Recommends，不是硬依赖
```

`%post` 调用预检给出 COPR/MOK 命令；spec 不硬依赖 COPR 包。若 COPR 没有对应 Fedora
版本的构建，安装 `kernel-devel-$(uname -r)` 与 `dkms` 后自行构建 `acpi_call`，预检会给出
提示。RPM 用 Fedora 45 的 `cargo-rpm-macros` / `systemd-rpm-macros` /
`redhat-rpm-config`，在 Debian 13 构建机上跑完整离线 `rpmbuild -ba`；不要求 Fedora
主机，但不得伪造宏。

**Arch**

```sh
sudo pacman -S acpi_call-dkms dkms linux-headers   # headers 按内核 flavour 选
sudo pacman -U sv-2.1.3-1-x86_64.pkg.tar.zst
```

`post_install` / `post_upgrade` 调用预检；`PKGBUILD` 的依赖是
`acpi_call-dkms` 与 `dkms`。实际构建在 Arch 环境完成；`makepkg --printsrcinfo` 可做
静态校验。

**安装后的首次启动（mode / `sv firmware`）**

- 在受支持的 `CFSV1*` 硬件上，三个包默认允许首次安装启用闭环：预置开关
  `AUTO_ENABLE_CLOSED_LOOP=yes` 位于 `/etc/default/sv`（DEB、Arch）或
  `/etc/sysconfig/sv`（RPM）。首次安装且 `/var/lib/sv/mode` 不存在时，会写入
  `sv` 并启动单元栈；已有 mode 文件不会被覆盖，conffile 里的选择在包升级后保留。
  把开关设为 `no` 可让安装后保持固件控制、治理器休眠。
- 手动切换控制权的正式入口是 `sv firmware`：

  ```sh
  sv firmware          # 打印当前状态：on=固件接管 / off=闭环控制
  sudo sv firmware off # 切到闭环控制（哨兵随之武装）
  sudo sv firmware on  # 交还固件控制（哨兵不武装）
  ```

  `sv mode system|sv` 只是隐藏兼容别名（`system` = on，`sv` = off），不要在新脚本里用。
  这两个命令只写策略文件 `/var/lib/sv/mode`，不会直接给执行器发命令。

### 从源码部署（`deploy.sh` / `rollback.sh`）

```sh
sudo scripts/deploy.sh --build --dry-run  # 构建并安装，但不重启旧单元
sudo scripts/deploy.sh --build            # 构建并安装，随后 daemon-reload/restart
sudo scripts/rollback.sh --check          # 只预检上一代 release，零改动
sudo scripts/rollback.sh                  # 默认 --v2：恢复上一代完整 v2 release
```

- `deploy.sh` 安装前把当前完整 v2 栈快照到 `$SV_BACKUP/releases/<UTC>/`（默认
  `~/sv-v2-backup/releases/<UTC>/`，保留最近 3 代）：二进制、单元、drop-in、脚本、
  tmpfiles、udev 规则、配置与 manifest。
- `deploy.sh` 会写 `/usr/local/lib/sv/manifest.sha256`（0644，三个二进制 `sv` /
  `sv-hw` / `sv-tray` 的 sha256 + 版本）并安装、启用完整单元栈：`sv.service`、
  `sv-hw.service`、`sv-sentinel.{service,timer}`、`sv-epp.{service,timer,path}`、
  `sv-soak.{service,timer}`、`sv-acpi-guard.service` 等。
- `deploy.sh` **不会**替你切换控制模式：`/var/lib/sv/mode` 缺省是 `system`
  （治理器休眠、不写 EC、哨兵不武装），所以全新源码部署后即使单元全 active 也还没在
  治理。脚本结束时会提示，确认后执行 `sudo sv firmware off` 打开闭环。
- `rollback.sh` 默认是 `--v2`：先校验 release 的文件、哈希与
  `ExecStart=/usr/local/bin/sv`，再恢复上一代完整 v2 栈；支持 `--check`、`--dry-run`、
  `--release NAME`。`--python` 只在有已验证 `sv.py` 快照且快照单元确实启动 python 时可用；
  否则直接拒绝且零改动。`deploy.sh --uninstall` 同样先要求可通过的 Python 快照检查，
  否则拒绝且什么都不改。

## `/etc/sv.conf` 的 `vendor_perf` 差异

`deploy.sh` 只在 `/etc/sv.conf` 不存在时安装 `systemd/sv.conf.example`，所以源码树
example 与“部署机上的配置”可能不同；安装包则会在把 example 安装为 `/etc/sv.conf` 后，
把两行改成 active：

```ini
vendor_perf = true
vendor_vr_fallback_c = 55
```

- 源码树的 `systemd/sv.conf.example` 保持 `vendor_perf = false`（注释基线）——它是
  sv-sim 的 characterization 基线，**不要改**。
- `vendor_perf = true` 允许 performance 档位走固件的 `0xFF` 策略（约 28–37 W、风扇
  100 %），但必须同时 `pl_per_tier = true`（否则 `validate()` 拒绝启动）。依据是一次
  真机短测：一次 ≤8 min、n=1 的进/出 `0xFF` 记录（负载下 36–39 W、VR 峰值 49.4 ℃、
  skin 峰值 29.6 ℃、die 峰值 85 ℃，全程在硬线内）；原件在
  `本地历史归档（不随本仓库发布）` 的 `ec/evidence/`。**这不是长期稳定性结论**：
  只有一次 8 分钟、n=1 的测量。要退出该路径，把 `vendor_perf` 设为 `false` 并重启。
- **拔电是立即折返**：有效档位、PL、EPP 在**最迟一个 tick（5 s，通常同一 tick）**内
  切到电池策略（power-saver / ≤10 W / no vendor `0xFF`）。60 秒只作用于 AC 档位退出
  时的防抖（auto 从 performance 回 balanced 的 `AUTO_MIN_DOWN`），不是拔电后的等待。

## 加固核对

```sh
systemd-analyze security sv.service   # 与旧单元同加固项，未削弱
systemd-analyze verify systemd/sv.service
```

`systemd-analyze verify` 需要已安装 man page（`deploy.sh` 会安装
`/usr/local/share/man/man1/sv.1`），否则会提示找不到 `sv(1)`。沙箱收紧不是“只许放宽”：
`scripts/check-sandbox-write.sh` 会在门禁里回放单元沙箱写入路径，收紧导致写失败同样会
被拦住。

## 运维细节

### manifest 与 `sv doctor deploy` 的参照拓扑

`sv doctor` 的 `deploy` 项按安装拓扑选择比对参照：

| 拓扑 | 安装位置 / manifest | 参照 | 不一致时 |
|---|---|---|---|
| `deploy.sh`（源码部署） | `/usr/local/bin` + `/usr/local/lib/sv/manifest.sha256` | checkout 的 `target/release`（强参照） | `installed != built` → **fail** |
| DEB / RPM / Arch 包 | `/usr/bin` + `/usr/share/sv/manifest.sha256` | 包内 manifest | `installed != manifest` → **fail**；checkout 里的另一份构建**不参与判定** |

包构建在编译前会改写嵌入路径（`/usr/local/...` → `/usr/bin`、`/usr/share/sv/...` 等），
所以包二进制与干净源码树的 dev 构建**不可能逐字节相同**；包安装下拿 checkout 当参照会
产生假 fail。没有 manifest 又读不到 checkout 时会报 `warn`，不会谎报 `ok`；开发部署下
若 manifest 与 checkout 不一致但已安装文件匹配构建，则给 `warn` 提示重新运行
`deploy.sh`。

### 写权限：`sv-ctl` 只读 vs root / `sv` 服务账号

控制 socket `/run/sv/control.sock` 的权限是 `0660 root:sv-ctl`：

- `sv-ctl` 组成员可以**读**：`sv status`、`sv sensors`、`sv pl`（无参数）、
  `sv policy`、`sv doctor` 等。
- **写**请求（`sv fan-profile <curve>`、`sv fan-speed`、`sv pl <n>` / `--reset` /
  `--clear`，以及 `sv restore` 里的 EC 部分）只有 **root** 或 **`sv` 服务账号**
  （打包时动态分配，不要写死 uid）能发。
- `sv-hw` 在 `plan()/run()` 之前拒绝其他 peer，返回 `Refused` 并带原因；被拒绝的请求
  不产生任何 ACPI 动作，也不改 claim/limits。
- `sv-ctl` 不是写授权：没有新组、没有 polkit，也不是第二个 EC 写者；`sv-hw` 仍是
  SV 内部唯一 EC 执行器，单写者锁不变。调试需要写时用 `sudo`，不要把用户加进
  `sv-ctl` 当授权。

### Fedora：升级 `acpi_call-dkms` 后刷新修复缓存

Fedora 上 `sv-acpi-guard.service` 排在 `sv-hw.service` 之前，只能从本地副本
`/var/lib/sv/packages/acpi_call-dkms.rpm` 恢复被升级脚本删掉的 dkms 源码；这个文件
不由任何包管理器维护。`deploy.sh` 结束时会检查它是否存在、版本是否与已安装包一致，
缺失或过期打 `WARN`（不会联网替你下载）。升级 `acpi_call-dkms` 后刷新：

```sh
sudo dnf download --destdir /tmp acpi_call-dkms
sudo install -D -m0644 /tmp/acpi_call-dkms-*.rpm /var/lib/sv/packages/acpi_call-dkms.rpm
```

不做刷新时平时运行没问题；但下次升级再把 `/usr/src/acpi_call-*` 删掉时，自愈单元只能
报错，不能重建，`sv-hw` 会因绑定 `/proc/acpi/call` 失败而反复重启。

**Debian 不需要这个缓存。** Debian 包名是 `acpi-call-dkms`，内核安装时
`/etc/kernel/postinst.d/dkms` 会自动重建；guard 只负责 `modprobe` 和补
`/etc/modules-load.d/acpi_call.conf`，源码目录两种拼写都认
（`/usr/src/acpi_call-*` 与 `/usr/src/acpi-call-*`）。

### 回滚演练

```sh
sudo scripts/deploy.sh --build            # 安装/更新 v2（先 snapshot 当前完整集）
sudo scripts/rollback.sh --check          # 只预检上一代 release：文件/哈希/单元
sudo scripts/rollback.sh                  # 默认 --v2：恢复上一代 v2 release
systemctl is-active sv sv-hw sv-sentinel.timer sv-epp.timer
journalctl -u sv.service -n 3
```

回滚应在 60 秒内完成，且 `sv.service` 主进程哈希 == 恢复后的 `/usr/local/bin/sv`。
沙箱演练用 `scripts/rollback-drill.sh`：它在临时前缀和假 `systemctl` 下验证
“无 release 时拒绝、`--check`/`--dry-run` 零改动、恢复后的文件哈希与 release 一致、
`sv-hw` 先于 `sv` 启动、非 Python 单元被 `--python` 在改动前拒绝”，不碰生产服务。

`--python` 回滚同理：`rollback.sh` 先检查快照里是否真有 `/usr/local/bin/sv.py`，以及
单元 `ExecStart` 是否真的启动 `python`；缺任何一个就**直接拒绝、什么都不改**。默认
`--v2` 则检查 release 的文件/哈希与单元 `ExecStart=/usr/local/bin/sv`。

### 热哨兵生命周期

`sv-sentinel.{service,timer}` 由 `deploy.sh` 安装并 enable；脚本装到
`/usr/local/lib/sv/sv-sentinel.sh`；`sv.service` 带
`--heartbeat /run/sv-sentinel/heartbeat`，治理器每 tick 写入当前 `CLOCK_BOOTTIME` 秒。
哨兵读取心跳并与自己的 BOOTTIME 比较，包含 resume 宽限（默认 90 s）与 stale 阈值
（默认 150 s）：若两次运行间隔超过宽限，判定为刚 resume/被饿死，本轮跳过心跳检查，
避免长挂起唤醒后误杀治理器。

- **安装/回滚语义**：`deploy.sh` 安装并启用哨兵。默认 `rollback.sh --v2` 在恢复期间停
  sentinel/epp/soak，恢复成功后重新 enable（v2 单元都用心跳）。只有 `--python` 与
  `deploy.sh --uninstall` 会 disable 哨兵并清理 `/run/sv-sentinel`——哨兵只对写心跳的
  Rust 治理器有意义，否则 stale 后会误杀恢复的 Python 治理器。手动恢复 Python 时也必须
  同时 `systemctl disable --now sv-sentinel.timer`；手敲命令不会自动处理。
- **三条触发路径**：温度 ≥ 90 ℃ 持续 N 次（`SV_SENTINEL_CEIL_C` / `SV_SENTINEL_STREAK`）、
  单元 `failed`、心跳超时（治理器 hung-but-alive）。触发动作是
  `sv fan-profile cool` + `systemctl stop sv.service`；停执行器维护前先停
  `sv-sentinel.timer` 或切 `mode=system`，否则哨兵会把 `sv-hw` 拉起来。
- **执行器存活与卡死**：`mode=sv` 且治理器 active 时，若 `sv-hw.service` 不是 active，
  哨兵会（默认 60 s 冷却）`systemctl start sv-hw.service`；若单元 active 但探针连续失败，
  会先告警、`reset-failed` 再执行一次有界 restart。执行器是唯一 EC 写者；只有哨兵在
  **确认执行器已停止**后，才允许作为最后兜底直写：先释放 `_FSL 0`，再钉 `cool` 曲线
  （`0x79 0x00`）；直写失败会记住 pending 并在后续 tick 重试。这是 `sv-hw` 唯一写者
  规则的唯一例外，CLI/托盘/脚本都不得直写。
- **隔离演练**：`sentinel/drill.sh` 用 stub `sv`/`systemctl` 逐条断言（用例数以 drill
  自己打印的为准），覆盖过热 / failed / hung-alive / healthy / 心跳新鲜 / resume 宽限 /
  冷却抑制 / 执行器死了去拉起 / 拉起冷却 / crash loop 算死 / 缺 acpi_call 点名 /
  执行器活着时拒绝直写 `_FSL` / streak 文件损坏不崩 / symlink 不跟随 / 直写兜底先释放
  再钉 cool / 慢 stop（6 s）仍落地 / 停不掉就放弃、不直写 / 直写失败跨 tick 重试，
  **不碰生产服务**。真实过热到 90 ℃ 的重度破坏性演练未做（风险不划算）；温度阈值路径
  与 hung-alive 路径共用同一 `trip()`。

## 历史

Python 治理器（`sv.py` / oracle / `shadow_*`）已退役，当前实现是两进程 Rust 栈
（非特权 `sv` + 唯一 EC 执行器 `sv-hw`）；迁移记录与旧设计/验收文档见
`docs/archive/`。当前影子模式是前台 `sv --dry-run`（只决策、不写寄存器，观察
`would apply ... (cause=...)`），历史影子脚手架 `shadow-soak.sh` / `shadow_python.py` /
`shadow_compare.py` / `sv replay` 已删除；迁移过程的原始证据在
`本地历史归档（不随本仓库发布）` 的 `ec/evidence/`。回滚默认走 `rollback.sh --v2`，
`--python` 只保留给有已验证快照的场景，缺快照时拒绝且零改动。
