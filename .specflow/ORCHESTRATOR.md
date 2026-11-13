# Orchestrator：项目规则（searchis · phase11-gpui-wayland）

> 先读通用手册 `.spec-workflow/docs/03-guides/orchestrator.md`，再读本文件。
> 本文件只写本项目特有的内容；通用流程（主循环、派发、处理 worker 消息、升级、收尾、恢复）以手册为准。
> 本文件只能收紧手册的禁止事项，不能放宽。恢复：在主控终端 `/clear` 后执行 `/sf-resume phase11-gpui-wayland`。

## 项目

- 工作目录：`/home/ray/Projects/CodeRepo/searchis-gpui`（`searchis` 仓库的 worktree，分支 `gpui`）。主仓库目录 `/home/ray/Projects/CodeRepo/searchis` 保持 `main`，不要在那里操作本 change。
- 当前 change：`phase11-gpui-wayland`（`C=phase11-gpui-wayland`，`D=.specflow/changes/phase11-gpui-wayland`）。
- CLI：`SF=.spec-workflow/bin/specflow`（从项目根目录运行；随项目提交的 runtime，版本见 `$SF version`）。
- 运行环境：herdr-app（searchis workspace）+ herdr-core（`hc`）。主控终端长期保留，换会话用 `/clear`（手册 §8.1）。
- 带 glob 的参数一律加单引号（zsh 会展开未加引号的 `**`）。

## 额外禁止事项

- 修改业务代码：`crates/`、`tools/`、`src/`、`src-tauri/`、`e2e/`、`Cargo.*`、`package*.json` 等。
- 修改规划工件时，范围还包括 `$D/contracts/` 与 `docs/prds/`。
- 在真实会话中自动化 KDE 全局快捷键、写真实剪贴板、自动粘贴、真实前台窗口输入。系统集成验收只用 `tools/acceptance/run.sh`（私有 D-Bus + 嵌套 `kwin_wayland --virtual`）。
- 编辑 `.spec-workflow/`，或改用其他位置的 SpecFlow CLI（`spec-workflow`、`spec-workflow-searchis` 检出）。

## Worker 约定

- 启动方式、模型与每次都要告诉 worker 的约束都在 `.specflow/config.yaml` 的 `hc` 段：默认 Sonnet 5.5；`wayland-platform`、`app-shell`、`quick-search`、`snippet-editing` 的 implementer 用 Opus 5.5（`hc.spec_args`）；reviewer 一律 Sonnet 5.5；安全约束与 reviewer 写报告的注意事项在 `hc.prompt_append`。
- 同一 spec 第二轮修复后仍为 `repairing`：先问人是否把该 spec 的 implementer 升级到 `claude-fable-5-2`；人授权后修改 `hc.spec_args`，并记入 proposal 决策节。
- 修复轮或收尾轮如果原 worker 仍在、且上下文相关，可以 `hc send <t> "$($SF prompt $C <T>)"` 把新任务包交给它复用；否则正常 `dispatch`。

## 导入前检查补充

- `.specflow/state.yaml` 总是允许出现在改动中。
- `target/` 应被 `.gitignore` 忽略；如果出现在 `git status` 中，升级给人，不要删除。
- 越界但合同明确要求的改动：问人是否 `add-path`（有活动 lease 时 `add-path` 会被拒绝，先导入再补）。

## 收尾检查命令

- `cargo test --workspace`
- `tools/acceptance/run.sh`（隔离环境；绝不对真实会话运行）
- `src-tauri/` 在 tauri-retirement（G7）完成前仍需 `cd src-tauri && cargo test` 通过；G7 删除后去掉这一项。

## Git 提交策略（每个 spec QA 通过后提交一次）

- 分支 `gpui`，不 push，不改写历史。
- 范围：该 spec 的实现改动 + `$D/`（handoffs、reviews、state、tasks 勾选）+ `.specflow/state.yaml`。显式 `git add <paths>`，不用 `git add -A`。
- 提交信息：`feat(<spec-id>): <G 编号> <标题>`，正文列出 QA 报告路径；按你自己的 harness 归属规则附加 trailer。
- 提交前运行 `git status`，确认没有不属于该 spec 的改动混入。
- **先提交，再派发下一个 spec**（`execution.auto_start_next_ready_spec: false`）。

## 长期授权

- 2026-10-16：`design_conformance` 类 QA 发现可以自动修复（见 config `quality.auto_repair.only_for`）；设计审美分歧仍由 reviewer 以 escalation 上报。
- 2026-11-11：Phase 11 难度较高的 slice 用 Opus 5.5（见上文 Worker 约定）。
- 2026-11-12：`Cargo.lock` 的变化如果只是允许范围内 `Cargo.toml` 改动带来的依赖引用增减（无新包、无版本变化，用 `git diff Cargo.lock` 确认），直接放行：先导入，再 `$SF add-path $C <spec> --path Cargo.lock --reason "<原因>" --confirm`，并在提交正文注明。引入新包或改版本时仍先问人。
