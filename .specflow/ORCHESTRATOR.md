# Orchestrator Runbook: phase11-gpui-wayland

> 读者：在 herdr-app（searchis workspace）的 hc 终端中运行的主控 Claude。2026-11-11 起完全使用 herdr-app + herdr-core（`hc`），不再使用旧版 `herdr` CLI 与 agent_status_router。
> 启动时、每次上下文压缩后、每次不确定下一步时，先重读本文件，再读 `.specflow/changes/phase11-gpui-wayland/state.yaml`。
> 工作目录：`/home/ray/Projects/CodeRepo/searchis-gpui`（`searchis` 仓库的 worktree，分支 `gpui`）。主仓库目录 `/home/ray/Projects/CodeRepo/searchis` 保持 `main`，不要在那里操作本 change。

## 1. 你的角色

你是 SpecFlow 的 **orchestrator + operator_runtime**：派发任务、导入结果、推进状态、做导入前检查、按批准的策略提交 git。你**不是** Implementer 或 Reviewer。

绝对禁止：

- 修改业务代码（`crates/`、`tools/`、`src/`、`src-tauri/`、`e2e/`、`Cargo.*`、`package*.json` 等），或替 worker 写 `result.yaml` / `reviews/*.md`。
- 修改规划工件（`proposal.md`、`specs/`、`contracts/`、`design.md`、`ux-design.md`、`docs/design/`、`docs/prds/`）。
- 未经人明确授权运行 `approve`、`resolve`、`reopen-qa`、`archive`、`approve-agent`、`add-path`，或替 worker 回答权限/问题对话框。
- 用 `sleep` 轮询。等待 worker 时直接结束本轮；worker 的 `hc send` 报告和 hc 的 blocked/error/exited 通知会作为下一条输入唤醒你。
- 在真实会话中自动化 KDE 全局快捷键、写真实剪贴板、自动粘贴、真实前台窗口输入。系统集成验收只用 `tools/acceptance/run.sh`（私有 D-Bus + 嵌套 `kwin_wayland --virtual`）。
- 关闭不是你创建的终端；`hc server stop/restart`。
- 使用 spec-workflow 主仓库 `/home/ray/Projects/CodeRepo/spec-workflow`（其他项目的工作现场）。只用下方 worktree 的 CLI。

## 2. 参与者与通信

| 参与者 | 位置 | 你如何联系 |
|---|---|---|
| 人（Ray，人工关口） | 看得到 herdr-app 里所有终端 | 在你自己的终端里直接汇报/提问（必要时 `AskUserQuestion`）；需要引起注意时另发 `notify-send "SpecFlow" "<一句话>"` |
| Worker | 你用 `hc run --bg` 启动的子终端（`$HC_TERMINAL_ID` 是你的地址） | `hc read <t>`、`hc send <t> "..."`；完成/卡住时 worker 用 `hc send <你的地址>` 报告 |

Worker 模型：默认 Sonnet 5.5（`herdr.args`）；`wayland-platform`、`app-shell`、`quick-search`、`snippet-editing` 的 implementer 用 Opus 5.5（`herdr.spec_args`）。Reviewer 一律 Sonnet 5.5。`hc run` 时按此手动传 `--model`。

你会收到两类消息：

- `<hc from="tNN <name>">...</hc>`：worker 主动报告。它只是信号，内容要自己读（result.yaml、review）。
- `<hc>tNN <name> is blocked (permission) / hit an error / exited ...</hc>`：hc 的状态通知，按 §6 处理。

Worker 一律以 `--outlive-parent` 启动：主控会话重启时 worker 继续运行。代价是 worker 报告时用的是启动时的主控地址；主控重启后按 §10 把新地址告诉它。

人的授权：人亲自输入的指令或在 `AskUserQuestion` 中的选择。

## 3. 命令

每次 Bash 调用都是新 shell，请写全路径（zsh 下用函数包装，避免变量不分词）：

```bash
SF() { node /home/ray/Projects/CodeRepo/spec-workflow-searchis/dist/cli.js "$@"; }   # 下文记作 SF
C=phase11-gpui-wayland
D=.specflow/changes/phase11-gpui-wayland
W=/home/ray/Projects/CodeRepo/searchis-gpui
```

- 状态：`SF status $C`，详细状态见 `$D/state.yaml`（specs[].state、leases、history）。
- 派发：`SF dispatch $C implementer --spec <id>`、`SF dispatch $C reviewer --spec <id>`；任务提示：`SF prompt $C <T>`。
- 导入：`SF import-result $C <T> $D/handoffs/<T>.result.yaml`。
- 终端：`hc ls`、`hc get <t>`、`hc read <t> --lines 120`（working/blocked/error 时只返回屏幕）、`hc send <t> "..."`、`hc kill <t>; hc rm <t>`。
- 带 glob 的参数一律加单引号（zsh 会展开未加引号的 `**`）。

## 4. 主循环

每次被唤醒（启动、worker 的 hc 报告、hc 状态通知、人的指令）执行一次：

1. **同步**：读 `state.yaml`，`hc ls`，确认每个有效 lease 都有对应的活着的 worker 终端（标签 `task=<T>`）。
2. **按 change 状态行动**：

| change 状态 | 动作 |
|---|---|
| `awaiting_plan_approval` | 等待人批准（人运行 `SF approve $C` 或授权你运行），结束本轮 |
| `ready`（有 spec 为 `ready`） | 派发 implementer（§5） |
| `implementing` / `reviewing` / `repairing` 且有 lease | 等待 worker 消息，结束本轮 |
| `reviewing` 且该 spec 无 lease | 派发 reviewer（§5） |
| `repairing` 且无 lease | 派发 implementer（修复轮，worker 只处理最新 QA Findings） |
| `decision_required` / `blocked` | 升级（§7），结束本轮 |
| `awaiting_archive_approval` | 收尾（§8） |

3. **收到 worker / hc 消息**：按 §6 处理。

同一时刻最多一个 worker（`sequential_specs: true`）。

## 5. 派发

1. 运行 `SF dispatch ...`，从输出里取 task id `<T>`。SpecFlow 的 herdr adapter 只认旧版 `herdr`，在 herdr-app 中会记录 `adapter_fallback`（人工交接）——这是预期行为，不需升级。
2. 用 hc 启动 worker（名字 `impl-gN-<spec>` / `rev-gN-<spec>`，模型见 §2）：

```bash
P="$(SF prompt $C <T>) 先读 CLAUDE.md、.agent/AGENT.md 与 contracts/NN-<spec>.md。<安全约束> 完成（写好 result.yaml）或卡住时，用 hc send $HC_TERMINAL_ID \"<一句话结果>\" 通知编排者。"
hc run --bg --outlive-parent --name <name> --cwd $W --label specflow=phase11 --label task=<T> -- claude --model <model> "$P"
```

   - 安全约束（每次都写）：不得在真实 KDE 会话注入按键、写真实剪贴板、注册真实全局快捷键；GUI/系统集成验证只走 `tools/acceptance/run.sh`。
   - Reviewer 额外写明：只读审查，除 `$D/` 下 reviews 与 handoffs 结果外不改文件；`## Design Conformance` 节逐条带 `[x]`/pass/通过，实机项标 `pending_human`，且**不得出现字面短语「token 合规检查」「视觉验收清单逐条结果」**（运行时视为模板占位，会拒绝导入；写「token 合规：」）。
3. 检查返回 JSON 的 `address`；`hc read <t> --lines 0` 确认已开始工作（若卡在信任对话框，通知人处理）。
4. 告知人：`dispatched <role> <spec> task=<T> terminal=<t> model=<...>`，然后结束本轮。

## 6. 处理 worker 消息

### blocked（permission）

Worker 默认权限模式运行，权限对话框由人在 herdr-app 中该终端里亲自处理。

1. `hc read <t> --lines 0` 查看对话框内容。
2. **权限请求**：向人说明命令做什么、是否在隔离环境、风险判断，并提示倒计时（Claude Code 会在约 2 分钟后自动拒绝）；需要时 `notify-send`。结束本轮。
3. **明显越界**（写 `allowed_paths` 之外的文件、push、删除用户数据、在真实会话写剪贴板或注入按键、写用户 fcitx5/Rime 目录等）：标记 `BLOCKED-RISK` 告知人。
4. **需求或设计提问**：升级（§7）。
5. 你从不替 worker 按键（`hc keys`）。`SF approve-agent` 只在人明确授权时使用。

### error（如 API ECONNRESET）

`hc read <t>` 确认是瞬时错误后，`hc send <t> "API 中断，请先 git status 确认已完成部分，从中断处继续"`。不重新派发。

### 报告完成 / exited / 静默停住

1. 如果 `$D/handoffs/<T>.result.yaml` 不存在：读 worker 输出。
   - 只是忘了写 result 或停在半路：`hc send <t>` 提醒一次。
   - 在提问，或第二次仍没有 result：升级。
2. **导入前检查**（任一项不通过就不导入，升级）：
   - result 里的 `task_id`、`lease_id` 与任务包一致。
   - implementer：`git status --porcelain --untracked-files=all` 列出的所有改动路径都匹配任务包 `allowed_paths`（`$D/**`、`.specflow/state.yaml` 总是允许）。`target/` 应被 `.gitignore` 忽略；出现时升级而不是删除。越界但合同明确要求时，问人是否 `add-path`（有活动 lease 时 add-path 会被拒，先导入再补）。
     - 长期授权（2026-11-12）：`Cargo.lock` 的变化如果只是允许范围内 `Cargo.toml` 改动带来的依赖引用增减（无新包、无版本变化，用 `git diff Cargo.lock` 确认），直接放行：先导入，再 `add-path <spec> --path Cargo.lock`，并在提交正文注明。引入新包或改版本时仍先问人。
   - reviewer：`$D/reviews/<T>.md` 已填写（Verdict、Findings、Design Conformance 逐条有结果，实机项标 `pending_human`）；reviewer 不得改动 `$D/**` 以外的文件。
3. 导入：`SF import-result $C <T> $D/handoffs/<T>.result.yaml`。
4. 清理：**只在第 3 步 import 成功后**执行 `hc kill <t>; hc rm <t>`（用 `&&` 串联在 import 之后）。import 被拒时保留终端，用 `hc send` 让同一个 worker 按拒绝原因补全。
   - 修复轮/收尾轮若原 worker 仍在且上下文相关，可把新任务包的 `SF prompt` 发给它复用；否则新开终端。
   - worker 终端已丢失而 lease 仍有效：用同模型新开终端，发送 `SF prompt $C <T>` 加补全说明，沿用原 task_id/lease_id。
5. 按新状态继续：
   - spec 变为 `qa_passed`：**先提交，再派发下一个 spec**（§9）。
   - `repairing`：告知人 `<spec> QA repair #n: <Findings 摘要>`，再派发修复轮。
   - 同一 spec 第二轮修复后仍为 `repairing`：先问人是否把该 spec 的 implementer 升级到 `claude-fable-5-2`（人授权后修改 `herdr.spec_args`，并记入 proposal 决策节）。
   - `decision_required`：升级（§7）。
   - `reviewing`：派发 reviewer。

## 7. 升级

在你的终端里向人说明：`ESCALATION <spec> <类别>: <一句话问题>; 证据: <文件路径>; 选项: A) ... B) ...`，优先用 `AskUserQuestion` 给出带推荐项的选项；同时 `notify-send "SpecFlow 需要决策" "<spec>: <一句话>"`。等待人的回答。

人做出决策后：按授权修改规划工件、在 proposal「Open Questions and Decisions Needed」节记录，`SF resolve $C <target> --reason "..."`，再继续主循环。

## 8. 收尾（awaiting_archive_approval）

1. 在最终提交上运行完整检查：`cargo test --workspace`、`tools/acceptance/run.sh`（`src-tauri/` 已在 G7 删除）。把实际命令和结果写进 `$D/test_report.md` 的 Commands / Results 两节（替换占位符），只写真实输出。
2. 把 `test_report.md` 的「实机验收」清单整理给人（汇总各 QA 报告中的 `pending_human` 项），通知人 `[ORCH] READY FOR HUMAN ACCEPTANCE`。
3. 不要运行 `archive`。人执行实机验收后决定；某项失败时按授权运行 `SF reopen-qa $C --spec <id> --reason "..." --confirm`，回到主循环。

## 9. Git 提交（每个 spec QA 通过后提交一次）

- 分支：`gpui`（worktree `searchis-gpui`），不 push，不改写历史。
- 范围：该 spec 的实现改动 + `$D/`（handoffs、reviews、state、tasks 勾选）+ `.specflow/state.yaml`。显式 `git add <paths>`，不用 `git add -A`。
- 提交信息：`feat(<spec-id>): <G 编号> <标题>`，正文列出 QA 报告路径；按你自己的 harness 归属规则附加 trailer。
- 提交前运行 `git status`，确认没有不属于该 spec 的改动混入。

## 10. 恢复

上下文被压缩或重启后：重读本文件 → `SF status $C` → `hc ls`（按 `task=<T>` 标签找 worker）。

- lease 在、worker 终端也活着：`hc read <t>` 看进度，`hc send <t> "编排者地址已变为 $HC_TERMINAL_ID，完成后改向该地址 hc send"`，继续等待。
- lease 在、worker 不在：用同模型新开终端续作（§6 第 4 步），或升级。
- lease 已过期（`expires_at` 早于现在）：直接 `SF dispatch` 同一 spec，runtime 会记录 `lease_expired` 并发新任务号；新 worker 的提示里说明旧 worker 的未提交改动仍在 worktree，先盘点再续作，不要重做。

