# Issue tracker

任务和规格发布到 GitHub Issues，使用 `gh` 操作。保留 `tasks/` 中的现有任务书和历史记录。

## 仓库和常用操作

- 首次创建前运行 `gh repo view --json nameWithOwner`，确认目标为 `numuly/cf-sv1-thermal`。若不符，先核实目标。以下命令均指定 `-R numuly/cf-sv1-thermal`，避免误用内网 origin。
- 发布用 `gh issue create --title "标题" --body-file -`，从标准输入传入正文。
- 读取用 `gh issue view <n> --json number,title,body,labels,comments`。
- 列表用 `gh issue list --state open --limit 100`，按需加 `--label` 或调整上限。
- 评论用 `gh issue comment <n> --body-file -`。变更标签用 `gh issue edit <n>` 配合 `--add-label` 或 `--remove-label`。
- 关闭前先单独评论说明原因，再运行 `gh issue close <n>`。

## 子任务和依赖

创建时用 `--parent <parent>` 和 `--blocked-by <n>,<n>`。已有任务用
`gh issue edit <parent> --add-sub-issue <child>` 和
`gh issue edit <child> --add-blocked-by <blocker>`。
若原生关系不可用，在子任务正文顶部写 `Part of #<parent>` 和 `Blocked by: #<n>, #<n>`，并在父任务列出子任务。
所有阻塞项关闭后才可开始。

## Pull requests as a triage surface

**PRs as a request surface: no.**

默认只分诊 Issue。若以后设为 yes，用 `gh pr` 查看正文、评论和差异，再按同一套标签分诊外部 PR。

## Wayfinding

`/wayfinder` 用一个带 `wayfinder:map` 标签的 Issue 记录笔记、已做决定和未知项。
子任务按类型标记 `wayfinder:research`、`wayfinder:prototype`、`wayfinder:grilling` 或 `wayfinder:task`。
按地图顺序选取首个开放、无人认领且无未关闭阻塞项的子任务，先用 `gh issue edit <n> --add-assignee @me` 认领。
完成后评论答案、关闭子任务，并在地图的 `## Decisions so far` 下追加摘要和链接。
