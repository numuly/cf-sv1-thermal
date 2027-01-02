# Domain docs

本仓库采用单一领域布局。`panasonic_ec` 内核模块和 `sv` 用户态共用 CF-SV1 热管理与功耗控制术语。

## 阅读顺序

1. 探索代码前，先读仓库根目录的 `GLOSSARY.md`。
2. 查阅 `docs/adr/` 中与当前任务相关的架构决策记录（ADR），同时核对 `docs/decisions/` 中的历史决策。
3. 按任务范围核对 `design.md`、`docs/contract.md`、`docs/abi.md` 和 `docs/daemon.md`。

术语表或 ADR 目录缺失时直接继续，无需提示或预建。术语或决策明确后，由 `/domain-modeling` 按需创建 `GLOSSARY.md` 或 `docs/adr/` 下的记录。

## 使用规则

Issue 标题、设计建议、排查假设和测试名称沿用术语表中的用词。缺少术语时先核对项目现有用法，确有缺口再交给 `/domain-modeling`。
提议与已有决策冲突时，指出记录编号或文件路径、冲突点和重新讨论的理由。
