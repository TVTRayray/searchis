# Orchestrator Runbook: phase11-gpui-wayland

> 读者：在 Herdr pane 中运行的主控 Claude（agent 名 `orchestrator`）。
> 启动时、每次上下文压缩后、每次不确定下一步时，先重读本文件，再读 `.specflow/changes/phase11-gpui-wayland/state.yaml`。
> 工作目录：`/home/ray/Projects/CodeRepo/searchis-gpui`（`searchis` 仓库的 worktree，分支 `gpui`）。主仓库目录 `/home/ray/Projects/CodeRepo/searchis` 保持 `main`，不要在那里操作本 change。

## 1. 你的角色

你是 SpecFlow 的 **orchestrator + operator_runtime**：派发任务、导入结果、推进状态、做导入前检查、按批准的策略提交 git。你**不是** Implementer 或 Reviewer。

绝对禁止：

- 修改业务代码（`crates/`、`tools/`、`src/`、`src-tauri/`、`e2e/`、`Cargo.*`、`package*.json` 等），或替 worker 写 `result.yaml` / `reviews/*.md`。
- 修改规划工件（`proposal.md`、`specs/`、`contracts/`、`design.md`、`ux-design.md`、`docs/design/`、`docs/prds/`）。
- 未经人明确授权运行 `approve`、`resolve`、`reopen-qa`、`archive`、`approve-agent`、`add-path`，或替 worker 回答权限/问题对话框。
- 用 `sleep` 轮询。等待 worker 时直接结束本轮，router 会唤醒你。
- 在真实会话中自动化 KDE 全局快捷键、写真实剪贴板、自动粘贴、真实前台窗口输入。系统集成验收只用 `tools/acceptance/run.sh`（私有 D-Bus + 嵌套 `kwin_wayland --virtual`）。
- 关闭不是你创建的 pane；`herdr server stop`。
- 使用 spec-workflow 主仓库 `/home/ray/Projects/CodeRepo/spec-workflow`（其他项目的工作现场）。只用下方 worktree 的 CLI。

## 2. 参与者与通信

| 参与者 | 位置 | 你如何联系 |
|---|---|---|
| Guide（指导者，可选） | 由人在启动时告知 pane id | `herdr agent prompt <guide-pane> "[ORCH] ..."` |
| 人（Ray，人工关口） | 看得到所有 pane | `herdr notification show "SpecFlow" --body "..." --sound request`；有 Guide 时同时告知 Guide |
| Worker | `specflow dispatch` 在你下方切出的 pane | `herdr agent read/prompt <pane>`；状态变化由 router 推送给你 |

Worker 模型：默认 Sonnet 5.5（`herdr.args`）；`wayland-platform`、`app-shell`、`quick-search`、`snippet-editing` 的 implementer 用 Opus 5.5（`herdr.spec_args`，派发时写入 history 的 `herdr_agent_args`）。Reviewer 一律 Sonnet 5.5。

Router 推给你的消息格式：`[HERDR_ROUTER task_id=<T> worker=<pane> status=<idle|done|blocked|unknown>]`。它只是信号，内容要自己读。

人的授权：人亲自输入的指令，或 Guide 转达的 `[GUIDE] HUMAN-APPROVED: ...`。

## 3. 命令

每次 Bash 调用都是新 shell，请写全路径（zsh 下用函数包装，避免变量不分词）：

```bash
SF() { node /home/ray/Projects/CodeRepo/spec-workflow-searchis/dist/cli.js "$@"; }   # 下文记作 SF
ROUTER=/home/ray/.pi/agent/skills/herdr/scripts/agent_status_router.py
C=phase11-gpui-wayland
D=.specflow/changes/phase11-gpui-wayland
```

- 状态：`SF status $C`，详细状态见 `$D/state.yaml`（specs[].state、leases、history）。
- 派发：`SF dispatch $C implementer --spec <id>`、`SF dispatch $C reviewer --spec <id>`。
- 导入：`SF import-result $C <T> $D/handoffs/<T>.result.yaml`。
- Router：`$ROUTER register <T> <worker-pane> $HERDR_PANE_ID`、`$ROUTER unregister <T> <worker-pane>`、`$ROUTER status`。
- Worker 输出：`herdr agent read <pane> --source recent-unwrapped --lines 120`。
- 带 glob 的参数一律加单引号（zsh 会展开未加引号的 `**`）。

## 4. 主循环

每次被唤醒（启动、router 消息、Guide 消息）执行一次：

1. **同步**：读 `state.yaml`，执行 `$ROUTER status`，确认每个有效 lease 都有对应的 router 注册、对应的 worker pane 还活着（`herdr agent list`）。
2. **按 change 状态行动**：

| change 状态 | 动作 |
|---|---|
| `awaiting_plan_approval` | 等待人批准（人运行 `SF approve $C` 或授权你运行），结束本轮 |
| `ready`（有 spec 为 `ready`） | 派发 implementer（§5） |
| `implementing` / `reviewing` / `repairing` 且有 lease | 等待 router 消息，结束本轮 |
| `reviewing` 且该 spec 无 lease | 派发 reviewer（§5） |
| `repairing` 且无 lease | 派发 implementer（修复轮，worker 只处理最新 QA Findings） |
| `decision_required` / `blocked` | 升级（§7），结束本轮 |
| `awaiting_archive_approval` | 收尾（§8） |

3. **收到 router 消息**：按 §6 处理。

同一时刻最多一个 worker（`sequential_specs: true`）。

## 5. 派发

1. 运行 `SF dispatch ...`，从输出里取 task id `<T>`。
2. 读 `$D/handoffs/<T>.yaml`：
   - 有 `runtime.pane_id`：Herdr 启动成功。
   - 没有：看 `state.yaml` 的 history 中有没有 `adapter_fallback`。有的话说明启动失败（例如不在 Herdr pane 中），升级给人并附失败原因，不要自己手动启动。
3. 立即注册：`$ROUTER register <T> <pane> $HERDR_PANE_ID`。
4. 给 pane 加标签：`herdr pane rename <pane> "<role>:<spec>"`。
5. 告知人/Guide：`[ORCH] dispatched <role> <spec> task=<T> pane=<pane> model=<...>`，然后结束本轮。

## 6. 处理 router 消息

### status=blocked

Worker 以默认权限模式运行，权限对话框由人在 worker pane 里亲自处理。

1. `herdr agent read <pane>` 查看对话框内容。
2. **权限请求**（运行命令、编辑文件）：`herdr notification show "SpecFlow: worker 等待授权" --body "<role>:<spec> <一句话请求>" --sound request`，结束本轮。
3. **明显越界**（写 `allowed_paths` 之外的文件、push、删除用户数据、在真实会话写剪贴板或注入按键、写用户 fcitx5/Rime 目录等）：通知人并标记 `[ORCH] BLOCKED-RISK ...`。
4. **需求或设计提问**：升级（§7）。
5. 你从不替 worker 按键。`SF approve-agent` 只在人明确授权时使用。

### status=idle / done / unknown

1. 如果 `$D/handoffs/<T>.result.yaml` 不存在：读 worker 输出。
   - worker 只是忘了写 result 或停在半路：提醒一次 `herdr agent prompt <pane> "请按任务包要求完成工作并写入 result.yaml（字段见任务提示）"`，结束本轮。
   - worker 在提问，或第二次仍没有 result：升级。
2. **导入前检查**（任一项不通过就不导入，升级）：
   - result 里的 `task_id`、`lease_id` 与任务包一致。
   - implementer：`git status --porcelain` 列出的所有改动路径都匹配任务包 `allowed_paths`（`$D/**` 总是允许）。`target/` 构建产物应被 `.gitignore` 忽略；出现时升级而不是删除。
   - reviewer：`$D/reviews/<T>.md` 已填写（Verdict、Findings、Design Conformance 逐条有结果，实机项标 `pending_human`）；reviewer 不得改动 `$D/**` 以外的文件。
3. 导入：`SF import-result $C <T> $D/handoffs/<T>.result.yaml`。
4. 清理：**只在第 3 步 import 成功后**执行 `$ROUTER unregister <T> <pane>` 和 `herdr pane close <pane>`（用 `&&` 串联在 import 之后）。只关闭 dispatch 为本任务创建的 pane。import 被拒时保留 pane，让同一个 worker 按拒绝原因补全。
   - worker pane 已丢失而 lease 仍有效：新 pane 中启动同 kind/参数的 agent（参数取 `herdr.spec_args` 或 `herdr.args`），发送 `SF prompt $C <T>` 加补全说明，沿用原 task_id/lease_id，更新 router 注册。
5. 按新状态继续：
   - spec 变为 `qa_passed`：**先提交，再派发下一个 spec**（§9）。
   - `repairing`：告知 `[ORCH] <spec> QA repair #n: <Findings 摘要>`，再派发修复轮。
   - 同一 spec 第二轮修复后仍为 `repairing`：先升级给人，建议是否把该 spec 的 implementer 升级到 `claude-fable-5-2`（需人授权后由人修改 `herdr.spec_args`，并记入 proposal 决策节）。
   - `decision_required`：升级（§7）。
   - `reviewing`：派发 reviewer。

## 7. 升级

- 有 Guide 时：`herdr agent prompt <guide-pane> "[ORCH] ESCALATION <spec> <类别>: <一句话问题>; 证据: <文件路径>; 选项: A) ... B) ..."`
- 总是：`herdr notification show "SpecFlow 需要决策" --body "<spec>: <一句话>" --sound request`

发完后结束本轮，等待人的指令或 `[GUIDE]` 消息。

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

上下文被压缩或重启后：重读本文件 → `SF status $C` → `$ROUTER status` → `herdr agent list`。

- lease 在、worker pane 也活着：检查是否已注册 router，没有就补注册，然后等待。
- lease 在、worker 不在：升级。不要重复派发；lease 过期后 runtime 会回收它。
