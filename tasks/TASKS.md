# sv-next 任务账本（TODO）

## Baseline
- `sv-next 2.1.4` (commit fb585f6) is deployed on real CFSV1-2 (doctor 25/25 healthy); vendor-off Core Release 0.2.0-12 historical freeze remains as project record (do not rewrite history elsewhere).

## Pending TODOs

### 真机现场类（需用户在场与明确条件）
- [ ] RTC 自唤醒 + suspend/resume（M6-4 waiver）
- [ ] 多周期 suspend/resume soak（本轮仅做了 1 次 auto-wake suspend，未做多周期）
- [ ] 真正电池冷启动策略
- [ ] AC↔电池实时边沿
- [ ] 30–60 分钟满载 soak（M6-3 waiver）
- [ ] 更长时间负载 soak（本轮仅做了短时 vendor engage，未做长时间 soak）
- [ ] 真实 thermal trip/ACPI 失败注入
- [ ] 真机 vendor 0xFF/staging 8 核触发

### 真机发行版运行态
- [ ] RPM/Arch 在 CFSV1 真机上的 EC/风扇/温控运行路径验证（目前只在 Q35 Fedora/Arch VM 验证了真实构建、原生安装、DKMS、卸载停服）

### 安全/迁移
- [ ] Secure Boot 开启下的实际 MOK 签名/enrollment 流程（当前宿主 Secure Boot disabled/SetupMode=1，条件不满足）
- [ ] 真实 `/etc/sv.conf` 在线迁移（当前系统无该文件，仅临时 fixture 与 vfat/exFAT 限制实测）
- [ ] 失败回滚/恢复演练

### 明确暂缓/不做
- [ ] `sv-tray`（defer）
- [ ] 上游 patch 提交
- [ ] `cli.rs`/`daemon.rs` 拆分
- [ ] 旧栈恢复演练（`/root/sv1` 只读保留）
