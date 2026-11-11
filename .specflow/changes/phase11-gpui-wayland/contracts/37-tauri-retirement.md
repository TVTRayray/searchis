# G7 下线 Tauri/Node 工具链与发布打包

## 基本信息

- Spec ID：`G7`；SpecFlow spec：`tauri-retirement`
- 关联 PRD：A-10、A-18、11.6、14.1、D-06、D-19
- 前置：G6（且 G1～G6 的 QA 均为 `pass`）
- 建议模型：Sonnet 5.5
- 允许修改范围：删除 `src/`、`src-tauri/`、`e2e/`、`public/`、`scripts/`、`spike/`、`package.json`、`package-lock.json`、`index.html`、`vite.config.ts`、`tsconfig.json`、`wdio.conf.ts`、`.specflow/bin/e2e-isolated.sh`；修改 `README.md`、`.gitignore`、根 `Cargo.toml`、`Cargo.lock`；新建 `packaging/**`；`crates/**`（仅限删除只为 Tauri 版保留的兼容代码，如旧 `WindowManager` 端口与旧粘贴路径）；`tools/**`（仅限移除对 `spike/` 的引用）
- 禁止修改范围：`.specflow/history/**`、`.agent/specs/**`、`.agent/master_plan.md`（历史归档）、`docs/prds/**`、`docs/design/**`、规划工件；`.specflow/config.yaml`、`.agent/AGENT.md`、`CLAUDE.md`、`AGENTS.md` 中的命令更新由 Orchestrator 在本 slice QA 通过后按 result 中的建议执行（Implementer 在 result 中给出差异）

## 成功标准

- [ ] 上述文件与目录已删除；`cargo build --release`、`cargo test --workspace`、`tools/acceptance/run.sh` 在干净克隆上通过。
- [ ] 兼容代码清理后 core 只保留新端口；`DBUS_APPMENU_REGISTRATION_FAILED` 等废弃常量删除（若无引用）。
- [ ] `packaging/`：`io.searchis.desktop`（`Exec` 为安装路径占位说明、`X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`、图标）、XDG Autostart 模板、`release.sh`（构建 release、strip、计算 SHA-256、生成运行依赖列表与启动说明）。
- [ ] README：构建、运行、安装 `.desktop` 以授权 fake_input、隔离验收的说明。
- [ ] 搜索 `npm run`、`tauri`、`e2e-isolated` 只出现在历史文档与 `.specflow/` 记录中（result 中附检索命令与结果）。

## 测试点

- 集成：干净克隆构建与全部测试；嵌套 KWin 中按 `packaging/` 安装到临时前缀后能力检测 fake_input 可用。
- 手动（`pending_human`）：按 README 在真实会话安装并验证 `Alt+O`、托盘、自动粘贴。
