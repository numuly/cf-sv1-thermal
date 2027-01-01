# WAK 观测脚本（`scripts/wak-observe.sh`）

`scripts/wak-observe.sh` 是开发/诊断用的 WAK 观测工具（非安装包运行时依赖）：在受控的 tracefs instance 中临时注册本脚本自己的 `wakobs_*` kprobe，采集 suspend/resume 期间的 EC 事务，并在停止时只清理自己创建的探针与 instance。离线测试使用显式 `--fake-trace-root DIR` 提供的受控 fake tracefs 根，不使用 `WAK_TRACE_ROOT`（`WAK_TRACE_ROOT` 仅用于真实 tracefs，指向非 tracefs 会被拒绝）；不在真机上运行。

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
- `state_set` 保持原子替换语义，但改用已验证目录内的 `mktemp -- "$OUT/.wakobs.XXXXXX"` 安全临时文件（`0600`），成功/失败路径清理，不残留 `.wakobs.*` 临时文件；tracefs `kprobe_events` 写回使用 `${TMPDIR:-/tmp}/wakobs-kprobe.XXXXXX` 临时文件（未设置 `TMPDIR` 时默认 `/tmp`）并在成功/失败路径移除，不残留 `wakobs-kprobe.*`；旧 `*.tmp.*` 命名不再使用。

## tracefs 根校验与显式 fake 模式（F-005）

- 正常模式（未给 `--fake-trace-root`）：`TRACE_ROOT` 取 `WAK_TRACE_ROOT`，默认 `/sys/kernel/debug/tracing`。要求绝对路径、路径中没有符号链接组件、`TRACE_ROOT` 自身不是符号链接、是真实 tracefs（`stat -f -c %T` == `tracefs`）、owner 为 root(uid 0)、无 group/other 写权限（`mode & 0022 == 0`）；并校验关键入口：
  - `kprobe_events` 必须是 root 所有、非符号链接的普通文件且不可被 group/other 写；
  - `instances`、`events` 必须是 root 所有、非符号链接的目录且不可被 group/other 写。
- 任一校验失败都在修改任何 tracefs 之前以 `wak-observe:` 错误非零退出；`--dry-run` 同样执行该校验并报错。
- 离线测试必须显式传入 `--fake-trace-root DIR`（不得与 `WAK_TRACE_ROOT` 同时使用）。fake 根要求：既存、绝对路径且路径组件无符号链接、自身非符号链接、目录、owner == 当前有效 uid、无 group/other 写权限（`mode & 0022 == 0`，如 `0700`/`0755` 可用，`0775`/`0777` 拒绝），且不得指向真实 tracefs 挂载；其下 `kprobe_events`（普通文件，非符号链接）与 `instances`/`events`（目录，非符号链接）同样校验 owner 且不可被 group/other 写。
- `WAK_TRACE_ROOT` 指向非 tracefs 目录且未使用 `--fake-trace-root` 时明确拒绝并提示 `--fake-trace-root`，不会静默当作 fake 模式。

## 清理状态机与重试（F-004）

初始化失败（`--enable` 的 ERR trap 路径）与正常 `--stop` 都必须在验证清理结果后才会标记完成：

- 对 `CREATED_PROBES` 中每个探针：删除后必须检查 `${GROUP}/${ev}` 已不在 `$TRACE_ROOT/kprobe_events`；单次删除失败不忽略。
- 必须尝试移除并验证 `$TRACE_ROOT/instances/$INSTANCE` 已不存在；探针清理失败不会跳过 instance 清理尝试，反之亦然。
- 状态字段：
  - `STOPPED=1`：仅当所有已创建探针删除验证成功且 instance 移除验证成功时才写入；任何清理失败场景保持 `STOPPED=0`，允许后续 `--stop --out OUT` 重试。
  - `CLEANUP_VERIFIED=yes|no`：本次清理是否全部验证通过；失败时为 `no`。
  - `CLEANUP_ERROR=<单行摘要>`：失败时为具体失败摘要（单行、无换行），成功时清空为空值。
- 初始化失败仍以非零退出（保留原始失败码语义）；若失败发生在 `meta.txt`/`trace.txt` 尚未创建时，后续 `--stop` 允许以安全原子方式创建缺失的输出文件并完成重试清理，不因缺失文件崩溃。
- 正常 `--stop` 在清理失败时保持 `STOPPED=0`、`CLEANUP_VERIFIED=no` 并记录 `CLEANUP_ERROR`，重试成功后写入 `STOPPED=1`、`CLEANUP_VERIFIED=yes` 并清空 `CLEANUP_ERROR`。

## trace 捕获语义与失败处理（F-006）

`--stop` 对 `trace.txt` 的三种来源严格区分：

- **instance 存在**：`$TRACE_ROOT/instances/$INSTANCE/trace` 必须是非符号链接的普通文件，且成功复制到已验证 `--out` 内的安全临时文件并原子落位后，才写入 `TRACE_CAPTURED=yes`、清空 `CAPTURE_ERROR=`。若源路径是符号链接/非普通文件或读取/复制失败：fail-closed 非零退出，不覆盖/清空已有 `trace.txt`，在 stderr 输出 `wak-observe:` 错误并写入单行 `CAPTURE_ERROR=<摘要>`、`TRACE_CAPTURED=no`、`CLEANUP_VERIFIED=no`、`STOPPED=0`；不删除 probes/instance，保留以便修复后重试。
- **instance 不存在但已有旧 `trace.txt`**：校验旧文件安全后原样保留不改写，继续清理；清理成功写 `STOPPED=1`，并记录 `TRACE_CAPTURED=yes`（沿用旧捕获）、清空 `CAPTURE_ERROR=`。
- **instance 不存在且无旧 `trace.txt`**：安全创建空 `trace.txt`（不跟随符号链接），清理成功写 `STOPPED=1`、`TRACE_CAPTURED=no`（明确不宣称捕获成功）、清空 `CAPTURE_ERROR=`。

无论哪种情况，仍须满足 F-004：只有 probe 删除验证与 instance 移除验证全部成功才写 `STOPPED=1` / `CLEANUP_VERIFIED=yes`。

## 解析器输入/输出安全与大小上限（F-007）

`scripts/wak-parse.py` 对离线输入与 JSON 输出同样 fail-closed：

- 输入 `--trace` / `--meta` / `--pre` / `--post`：先用 `lstat` 检查，拒绝符号链接、目录、FIFO、设备等非普通文件，再以 `O_NOFOLLOW` 打开并用 `fstat` 复核类型、设备/inode 未变化与可读性；超过大小上限在读取前按 `st_size` 拒绝，读取过程使用有界循环防止文件增长绕过。
  - 大小上限常量：`MAX_TRACE_BYTES = 64 MiB`；`MAX_META_BYTES = MAX_PRE_BYTES = MAX_POST_BYTES = 8 MiB`。
  - 任何输入错误/超限在 stderr 输出明确 `wak-parse:` 错误并返回非零，不输出伪报告。
- `--json PATH`（非 `-`）：拒绝目标是符号链接或已存在的非普通文件；在目标同目录用 `tempfile.mkstemp` 创建 `0600` 临时文件写入 JSON，`flush`/`fsync`/关闭后再次确认目标不是符号链接/非普通文件，再用 `os.replace` 原子替换。任何失败清理临时文件且不破坏已有目标，不残留临时文件；父目录不存在明确报错非零退出。`--json -` 仍只写 stdout。

## 离线测试

无需 root 或真实 tracefs；测试仅使用临时目录和显式 `--fake-trace-root`：

```bash
python3 tests/test_wak_parse.py
bash -n scripts/wak-observe.sh
python3 -m py_compile scripts/wak-parse.py tests/test_wak_parse.py
```

安全负向用例断言：被指向的 victim 文件/目录内容不变、tracefs 未被部分修改（`kprobe_events`/`instances` 保持原状）、`STOPPED` 未被错误置 1；移除威胁后正常 `--stop` 仍可成功清理。清理状态机用例通过 fake `mv`/`rmdir` 注入探针删除失败、instance 移除失败与初始化前段失败（meta/trace 尚未创建），断言失败时 `STOPPED=0`/`CLEANUP_VERIFIED=no`/`CLEANUP_ERROR` 非空，重试 `--stop` 后清理完成且状态更新为 `STOPPED=1`/`CLEANUP_VERIFIED=yes`。trace 捕获用例断言读取失败保留旧 `trace.txt` 且不删 probes/instance、`CAPTURE_ERROR` 非空，重试成功清空 `CAPTURE_ERROR` 并记录 `TRACE_CAPTURED=yes`；无 instance 且无旧 trace 时创建空 `trace.txt` 且 `TRACE_CAPTURED=no`。解析器用例覆盖 symlink/目录/FIFO/超限输入拒绝，以及 `--json` symlink/目录/父目录缺失拒绝、普通文件 0600 原子替换且无临时残留。
