# Delta Spec: tauri-retirement

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G7。详细契约：[`contracts/37-tauri-retirement.md`](../contracts/37-tauri-retirement.md)，实现与 QA 必读。
> PRD：A-10、A-18、11.6、14.1、D-06、D-19；宪法 §1、§3、§7（v0.5）。

## ADDED Requirements

### Requirement: 单一 Rust 构建

仓库必须（MUST）只通过根 workspace 的 `cargo build --release` 产出 `searchis` 可执行文件；`src/`、`src-tauri/`、`e2e/`、`public/`、`package.json`、`package-lock.json`、`index.html`、`vite.config.ts`、`tsconfig.json`、`wdio.conf.ts` 与原型目录 `spike/` 已删除，代码与文档中不再引用 Tauri、npm 构建或 WDIO。

#### Scenario: 无 Node 工具链

- **GIVEN** 一个干净克隆
- **WHEN** 只安装 Rust 工具链并执行 `cargo build --release` 与 `cargo test --workspace`
- **THEN** 两者成功，仓库中不存在 `package.json`

### Requirement: 发布产物

发布目录必须（MUST）包含 `searchis` 可执行文件、SHA-256 校验值、运行依赖列表、启动命令说明，以及声明 `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input` 的 `.desktop` 文件（`Exec` 指向安装后的可执行文件路径）与 XDG Autostart 模板；不提供 PKGBUILD、安装包或自动更新（A-10）。

#### Scenario: 授权文件生效

- **GIVEN** 按发布说明安装 `.desktop` 与可执行文件
- **WHEN** 在嵌套 KWin 中以该路径启动并做能力检测
- **THEN** fake_input 检测为可用

### Requirement: 验收体系切换

`.specflow/config.yaml` 的 `quality.test_commands` 必须（MUST）只包含 `cargo test` 与 `tools/acceptance/run.sh`；`.specflow/bin/e2e-isolated.sh` 删除；宪法、`CLAUDE.md`、`AGENTS.md`、README 中的构建与测试说明与之一致。

#### Scenario: 文档一致

- **GIVEN** 本 slice 完成
- **WHEN** 在仓库中搜索 `npm run`、`tauri`、`e2e-isolated`
- **THEN** 只在 `.specflow/history/`、`docs/` 历史文档与本 change 记录中出现

## Non-goals and Risks

- 非目标：PKGBUILD、安装器、自动更新。
- 风险与待决事项：删除前需由 Reviewer 确认前序 slice 的对等映射全部 `pass`；`.agent/` 历史 spec 与 `.specflow/history/` 保留不动。
