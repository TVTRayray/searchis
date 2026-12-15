# Proposal: phase11-gpui-wayland

## Intent

Searchis 现由 Tauri 2 + React（WebKitGTK）实现，平台集成按 X11 设计；但实际运行环境已是 KDE Plasma 6 Wayland，现有 xdotool/wmctrl 自动粘贴与抢焦点在原生 Wayland 应用上无效，且常驻 4 个进程约 270 MB。本 change 把整个应用重写为 Rust + gpui-kit 单进程程序，平台层改为 KDE Wayland 原生能力（wlr-layer-shell 检索窗口、KWin `fake_input` 自动粘贴、`ext_data_control_v1` 带格式剪贴板、KGlobalAccel、SNI 托盘），删除 KDE 全局菜单。功能、交互与视觉保持与现有 System Spec 和 PRD 对等，不新增产品功能。

可行性已由原型验证（`docs/gpui-migration/01-spike-report.md`，2026-11-11）：7 项风险中 6 项在隔离环境端到端通过，第 7 项（KGlobalAccel）沿用现有已在 Wayland 验收的方案。宪法、PRD v0.5 与本计划方向已于 2026-11-11 由人批准（“批准宪法修订，按 SpecFlow 推进，从 G0 开始”）。

## Scope

- 包含（按依赖串行，详见 `tasks.md` 与 `contracts/30～37-*.md`）：
  1. `app-architecture`（G1）：根 Cargo workspace；业务模块迁入 `searchis-core`，平台能力改为端口；`src-tauri/` 改为依赖 core 并保持测试通过。
  2. `wayland-platform`（G2）：`searchis-platform`（fake_input 粘贴设备、data-control 剪贴板、KGlobalAccel/zbus、SNI 托盘、单实例、能力检测）；`tools/acceptance/` 嵌套 KWin 验收运行器。
  3. `app-shell`（G3）：`searchis-app` 外壳、两套主题 token、字体随包、常驻生命周期、托盘与 CLI 接线、检索窗口预热。
  4. `quick-search`（G4）：LayerShell 检索窗口、结果行、按键语义、复制/带格式复制/导出/自动粘贴、输入法组合态保护。
  5. `manager-window`（G5a）：左栏（分组树、标签、回收站、底部按钮）、类型筛选、列表、回收站视图、键盘操作。
  6. `snippet-editing`（G5b）：文本片段编辑（gpui-kit 代码编辑器）、文件模板详情与导入、分组/新建模板/确认对话框。
  7. `settings-onboarding`（G6）：设置视图 S1、zip 备份导入导出与重置、快捷键速查、6 步首次向导（Wayland 环境检查）。
  8. `tauri-retirement`（G7）：删除 `src/`、`src-tauri/`、`e2e/` 与 Node 工具链；打包（含 `fake_input` 授权的 `.desktop`、XDG Autostart）；验收体系切换。
- G0（本规划阶段，已完成）：PRD v0.5、宪法 `.agent/AGENT.md`、`.specflow/config.yaml`、`CLAUDE.md`/`AGENTS.md` 修订。
- 不包含：新产品功能；数据库 Schema 变更；X11 会话与其他平台；KDE 全局菜单；gpui-kit 版本升级（单独成 change）；性能指标以外的新优化。

## Affected Domains

- 新增 System Spec domain（归档后生成）：`app-architecture`、`wayland-platform`、`app-shell`、`quick-search`、`manager-window`、`snippet-editing`、`settings-onboarding`、`tauri-retirement`。
- 修改既有 domain（Delta 文件与负责 slice）：
  - `visual-foundation`：MODIFIED 5 条（去玻璃、token 来源、字体与纹理、控件与动效、HeaderBar 按钮表述）→ `app-shell` 负责落实。
  - `formatted-copy-export`：REMOVED「Searchis 持有 X11 剪贴板选区」，ADDED「Searchis 持有 Wayland 剪贴板」→ `wayland-platform` 实现、`quick-search` 接线。
  - `groups-language`：MODIFIED「文本片段语言与高亮」（编辑器改为 gpui-kit）→ `snippet-editing` 负责。
  - `settings-backup`：MODIFIED「关于并入设置」（入口由全局菜单改为托盘菜单）→ `settings-onboarding` 负责。
- 代码/数据/外部系统影响：新增根 workspace 与 `crates/`、`tools/acceptance/`；删除 `src/`、`src-tauri/`、`e2e/`、`package*.json`；新增依赖 gpui-kit（=0.9.1，gpui-pre =0.3.12）、wayland-client/protocols、zbus、ksni；数据库、密钥文件、模板目录、设置均沿用现有路径与格式，用户无需迁移数据。

## Design Impact

- 档位：visual
- 影响面（窗口/组件/状态）：检索窗口（改为 LayerShell 覆盖层，外观对等）、管理窗口三栏、设置视图、向导、快捷键速查、全部对话框；token 取值与设计宪章不变，只更换实现载体（CSS 变量 → gpui 主题）。
- 证据路径：docs/prds/file-templates-ui-theme-preview.html；docs/design/design-tokens.md；docs/design/design-charter.md；docs/design/visual-qa-checklist.md

## Success Criteria

- [ ] 八个 slice 的 Delta 场景全部有证据，Reviewer 结论均为 `pass`。
- [ ] 既有五个 System Spec domain 的全部 Requirement 在 gpui 版中成立（按 contracts 中的对等映射表逐条验收；文本因 v0.5 修改的以本 change Delta 为准）。
- [ ] `cargo test --workspace` 与 `tools/acceptance/run.sh` 在最终提交上通过；`src/`、`src-tauri/`、Node 工具链已删除。
- [ ] 实机项（全局快捷键、真实 fcitx5 中文输入、粘贴到真实应用、托盘、浅/深截图、真实 GPU 下的唤起延迟与内存）由人在归档审批前完成并记录于 `test_report.md`。
- [ ] 现有用户数据库与模板目录被 gpui 版直接打开，条目、分组、设置一致。

## Open Questions and Decisions Needed

- [x] 宪法/PRD 修订（2026-11-11 人工批准）：运行时 gpui-kit、Wayland、删除全局菜单、`fake_input` 自动粘贴、`ext_data_control_v1` 带格式复制。
- [x] 流程：按 SpecFlow 推进（2026-11-11 人工指定）。CLI 使用 spec-workflow 的 worktree（分支 `searchis-gpui`），新增 `herdr.spec_args` 以便按 slice 选择模型。
- [x] 实机验收约定（沿用 phase10）：Reviewer 只对可自动化证据下结论；全局快捷键、真实剪贴板、粘贴到真实应用、托盘显示、真实输入法、实机截图列为 `pending_human`，不阻止 `pass`；人在归档审批前执行，失败用 `specflow reopen-qa` 退回。
- [x] 模型分配（2026-11-11 人工授权 Opus/Sonnet，难题可用 Fable 5.2）：`wayland-platform`、`app-shell`、`quick-search`、`snippet-editing` 用 Opus 5.5，其余 Sonnet 5.5；Reviewer 用 Sonnet 5.5。某 slice 两轮修复仍失败或需定位 gpui 内部问题时，Orchestrator 可升级到 `claude-fable-5-2`，并在此处记录。
- [x] Worker 调度（2026-11-11 人工指定）：在 herdr-app 的 searchis workspace 中，Orchestrator 以 `hc run --bg` 拉起 worker（内容为 `specflow prompt` 生成的任务提示）；SpecFlow 记录为 `adapter_fallback`（人工交接），派发/导入流程不变。
- [x] gpui-kit `test-support` 镜像滞后：G1 实测 rsproxy 已同步 gpui-fast 0.1.14，未覆盖源，问题关闭。
- [x] fake_input 授权（2026-11-11 人工决策 A）：KWin 6.8.1 实测不按 `.desktop` 的 `X-KDE-Wayland-Interfaces` 限制 fake_input。`wayland-platform` 场景改为“fake_input 不可用时退化”（协议缺失/连接失败/设备失效，以 paster 单元测试为证据），`.desktop` 保留声明以兼容会限制的 KWin；宪法 §5、PRD D-21 同步改述。无产品代码改动。
- [x] CRLF 换行保真（2026-11-13 人工决策）：gpui-kit 编辑器在 CRLF 正文中按 Enter 插入 `\n`。保存时若原正文为纯 CRLF，则把正文中的裸 `\n` 统一为 `\r\n`；原正文为 LF 或已混用时不改写。由 `snippet-editing` 修复轮实现并以单元测试覆盖。
- [x] 管理窗口快捷键（2026-11-13 人工确认）：采用 G5a/G5b 定义的 `crates/searchis-app/src/windows/manager/keys.rs` `SHORTCUTS` 全部键位（Ctrl+F/J/K/N/E/S/R/T/O/I、Ctrl+1～4、Ctrl+[ ]、Ctrl+/ 或 F1、Ctrl+Shift+C/H/O/E/M/X/N/Delete、Delete、Shift+Delete、F2、Esc→Tab）；`settings-onboarding` 速查对话框以此为准，并把文案「显示 / 隐蔽」改为「显示 / 隐藏」。
- [x] settings-onboarding 行为选择（2026-11-13 人工确认）：(a) 首次向导只在默认入口（ShowManager / 无参启动）显示，`--background` 与托盘显式入口不被拦截；(b) 开机启动开关显示 XDG Autostart 实际状态，首次运行不自动创建自启条目；(c) 备份导入沿用 core 合并语义，不删除现有条目；(d) 全局快捷键改为 Enter/按钮提交。
- [x] 敏感正文文案（2026-11-13 人工决策）：统一使用「隐藏」——速查表「显示 / 隐藏」、详情按钮「隐藏」、遮挡面板「已安全隐藏」。

## Source Requirements

- PRD / issue / discussion：`docs/prds/prd.md` v0.5（A-01、A-08、A-13、A-18、FR-ONB-01/02、FR-PCK-03、FR-TRAY-01、FR-FMT-01、AC-03/04/16/17、11.6、E-14/19/20、D-19～D-21）及其余仍有效的 v0.4 需求；`docs/gpui-migration/01-spike-report.md`、`02-migration-plan.md`；`.agent/AGENT.md` v0.5 修订。
- 详细契约：`contracts/30～37-*.md`。
- 交互参考：迁移完成前的 React 版 `src/`、`src-tauri/` 与 `e2e/` 用例（行为对照清单）。

## Input PRDs

- docs/prds/prd.md
- docs/gpui-migration/01-spike-report.md
- docs/gpui-migration/02-migration-plan.md
