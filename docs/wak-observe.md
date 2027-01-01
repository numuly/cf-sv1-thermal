# WAK 观测脚本（`scripts/wak-observe.sh`）

`scripts/wak-observe.sh` 是开发/诊断用的 WAK 观测工具（非安装包运行时依赖）：在受控的 tracefs instance 中临时注册本脚本自己的 `wakobs_*` kprobe，采集 suspend/resume 期间的 EC 事务，并在停止时只清理自己创建的探针与 instance。离线测试使用 fake `WAK_TRACE_ROOT`，不在真机上运行。

## 模式

- `--dry-run [--out DIR] [--tag TAG]`：静态只读检查（不创建输出目录、不改 tracefs）。
- `--probe-self-test [--tag TAG]`：临时注册并校验本脚本自己的探针格式后清理；不启用 tracing、不触发 suspend。
- `--enable --out DIR [--tag TAG]`：创建/校验输出目录，加入 `wakobs_*` 探针与隔离 instance，进入 armed 状态。
- `--stop --out DIR`：停止并抓取 trace，删除只属于本次运行的探针与 instance，校验清理结果。

## 输出目录安全契约（F-003）

`--out` 目录与所有输出文件均按 fail-closed 处理；任何不安全条件都会以明确 `wak-observe:` 错误非零退出，且不给后续 tracefs 写入或覆盖 victim 文件的机会：

- `--out` 解析为绝对路径；拒绝 `..`、路径中的换行以及文件系统根目录。
- 路径中任何已存在的组件（包括 `--out` 本身与父目录）都不得是符号链接；`--out` 必须解析为真实目录。
- 已存在的 `--out` 必须属于当前有效 uid，且权限严格为 `0700`（不允许 group/other 任何位）。
- `--enable` 在 `--out` 不存在时以 `umask 077` + `mkdir -m 0700` 安全创建，创建后再按上述规则校验；`--stop` 只接受已存在的合规目录，绝不创建目录。
- `--dry-run` 保持只读：不创建 `--out`；若 `--out` 或路径组件为符号链接/不安全目录则明确报错（FAILED）。
- `--enable` 要求新 `--out` 下的输出文件（`wakobs_state.env`、`pre.txt`、`meta.txt`、`trace.txt`、`post.txt`）全部不存在，包括 dangling symlink；目录与目标校验在任何 tracefs 修改之前完成，且不得覆盖已存在文件/链接。
- 所有输出文件（上述文件以及临时文件）的读写/追加/替换均拒绝符号链接目标。已存在文件必须是普通文件、owner 为当前有效 uid、无 group/other 权限位（脚本创建为 `0600`），且 `nlink == 1`（拒绝硬链接）。
- 禁止用 shell `>`/`>>` 直接重定向到最终输出文件；内容先写入在已验证 `--out` 内由 `mktemp` 创建的 `0600` 临时文件，再原子 `mv` 落位/替换；失败清理临时文件，不残留临时文件。
- `--stop` 在修改 tracefs/状态前先校验 `--out`、state 文件以及将被触达的 `meta.txt`/`trace.txt`/`post.txt` 目标（存在的必须合规）；不满足则拒绝且不改 victim、不删除探针、不改 `STOPPED`。
- state 文件 `wakobs_state.env` 在 `--stop` 加载时必须是普通文件、非符号链接、owner 为当前有效 uid、权限 `0600`、`nlink == 1`。
- state 中的 `OUT_DIR` 必须与本次 `--stop --out` 解析后的目录完全一致（防止状态重定向）；`INSTANCE`/`GROUP` 必须匹配 `^wakobs_[A-Za-z0-9_]+$`；`CREATED_PROBES` 的 token 必须在已知事件白名单（`ec_space`、`ec_space_ret`、`exec_op`、`exec_op_ret`、`pm_notify`）内。
- `state_set` 保持原子替换语义，但改用已验证目录内的安全临时文件，不残留 `*.tmp.*` 临时文件。

## 离线测试

无需 root 或真实 tracefs；测试仅使用临时目录和 fake `WAK_TRACE_ROOT`：

```bash
python3 tests/test_wak_parse.py
bash -n scripts/wak-observe.sh
python3 -m py_compile scripts/wak-parse.py tests/test_wak_parse.py
```

安全负向用例断言：被指向的 victim 文件/目录内容不变、tracefs 未被部分修改（`kprobe_events`/`instances` 保持原状）、`STOPPED` 未被错误置 1；移除威胁后正常 `--stop` 仍可成功清理。
