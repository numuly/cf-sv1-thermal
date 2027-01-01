# Stage B 采集脚本版本说明

- `stageB_arm.sh`：**电池采集时**的最终版本（含 `echo boot > trace_clock` 与 `cal_wall/cal_boot` / `trace_marker` 校准块）。归档于 `/tmp/opencode/stageB_arm.sh` 并在测试后原样复制到这里。
- `stageB_arm_ac.sh`：**AC 采集时使用的较早版本的重建脚本**，不是逐字节原件。重建依据：
  - `ac_pre.txt` 记录 `trace_clock=[local]`；
  - `ac_meta.txt` 只有 `tag/start_time_wall/start_monotonic`，没有 `cal_wall/cal_boot`；
  - `ac_trace.txt` 没有 `tracing_mark_write: cal ...` 标记行。
  因此重建时仅从最终脚本移除 `echo boot > trace_clock` 和校准 marker 块，其余采集逻辑保持不变；AC 的原始 `ac_meta.txt`/`ac_trace.txt`/`ac_arecord.log` 才是采集当时直接产物，未修改。
- `stageB_stop.sh`、`stageB_mic_wrapper.py`：采集脚本；`stageB_stop.sh` 未包含时钟设置，AC/电池共用。

影响：AC trace 的本地 per-CPU `local` 时钟不能用于跨 CPU 精确耗时；操作种类、顺序、参数和 `ret` 仍可直接核对。电池采集的 `boot` 校准精确耗时才用于毫秒级结论。
