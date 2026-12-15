# G1 Cargo workspace 与 searchis-core 抽取

## 基本信息

- Spec ID：`G1`；SpecFlow spec：`app-architecture`（状态以 `../state.yaml` 为准）
- 关联 PRD：A-18、D-19；宪法 §3（v0.5）
- 前置：无（G0 规划修订已完成）
- 建议模型：Sonnet 5.5
- 允许修改范围：
  - 根 `Cargo.toml`、`Cargo.lock`、`.cargo/**`、`.gitignore`
  - `crates/searchis-core/**`（新建）
  - `src-tauri/**`（仅限：改为依赖 `searchis-core`、删除已搬走的模块文件、为 core 端口编写 Tauri/X11 适配实现、更新 import 路径；不得改变 Tauri 版行为）
- 禁止修改范围：`src/`、`e2e/`、`docs/`、`.agent/`、`.specflow/system-specs/`、本 change 规划工件；不得创建 `crates/searchis-platform`、`crates/searchis-app` 的实现代码（可建空 crate 占位以组成 workspace）。

## 背景与目标

后续所有 slice 都要在 gpui 应用中调用现有业务逻辑。本 slice 把 `src-tauri/src` 中与 UI/平台无关的模块原样迁入 `searchis-core`，平台能力改为端口 trait，`src-tauri` 改为依赖 core，使 Tauri 版在整个迁移期继续可用并作为回归对照。

## 成功标准

- [ ] 根 workspace 成员：`crates/searchis-core`、`crates/searchis-platform`（空占位，`lib.rs` 只含模块说明）、`crates/searchis-app`（空占位）；`src-tauri` 不加入 workspace（保留其独立 `Cargo.lock`，避免 Tauri 依赖污染 workspace 锁文件），以路径依赖引用 core。
- [ ] 迁入 core 的模块：`model`、`error`、`validation`、`logging`、`storage`（含 `backup`、`files`）、`search_index`、`service`（含 `backup`、`templates`、`template_actions`）、`templates/*`、`backup/*`、`format_copy/*`；测试随模块迁移。
- [ ] `searchis_core::ports`：`TextClipboard`（原 `ClipboardWriter`）、`FormatClipboard`、`WindowManager`（迁移期保留，供 Tauri 适配）、`FileOpener`（替代 service 中对 `platform::files::xdg_open` 的直接调用）；业务层只通过这些 trait 访问平台。`platform/files.rs` 中与平台无关的纯函数（`.desktop` 解析、MIME 判定、Exec 字段码替换）迁入 core，调用 `xdg-open`/`xdg-mime` 的部分留在适配层。
- [ ] core 不依赖 `tauri*`、`x11rb`、`zbus`、`gpui*`；`cargo tree -p searchis-core -e normal` 可证明。
- [ ] 数据路径一致：编写测试锁定数据库、密钥文件、`templates/`、设置、日志的路径解析与 Tauri 版相同（同一组 `XDG_*`/`HOME` 环境输入得到相同路径）。
- [ ] 以迁移前代码生成数据目录夹具（脚本或测试内生成均可），core 打开后条目、分组、设置、模板哈希一致，未触发 Schema 迁移。
- [ ] 版本锁定：在 `[workspace.dependencies]` 声明 `gpui-kit = "=0.9.1"`（含 `tree-sitter-bash/sql/yaml/toml` 特性）供后续 slice 使用；本 slice 不必编译 gpui。
- [ ] 依赖源：调查并处理 rsproxy 缺少 `gpui-fast 0.1.14` 导致 `gpui-kit` `test-support` 无法解析的问题。可选方案：项目级 `.cargo/config.toml` 让本项目使用官方 sparse 索引；或记录替代方案（嵌套 KWin 运行模式测试 UI）。结论写入 result 的 `unresolved_issues` 或 `.cargo/config.toml` 注释，并在 result 中说明对后续 slice 的影响。
- [ ] `cargo test -p searchis-core` 与 `cd src-tauri && cargo test` 全部通过；迁移前后测试用例数量不减少（在 result 中给出前后计数）。

## 非目标

- 任何行为、API 语义、错误码、日志格式变化。
- Wayland 能力、gpui 界面。

## 接口与契约

- 端口 trait 放在 `crates/searchis-core/src/ports.rs`（或 `ports/` 模块），每个 trait 带文档注释说明线程要求（`Send + Sync`）与错误码。
- service 公共方法签名除端口类型路径外保持不变；Tauri `commands.rs` 只更新导入路径与适配类型。

## 数据与状态变化

- 无 Schema 变更；无数据迁移；路径解析逻辑若原在 `commands.rs`（如 `config_home`）需迁入 core 并由 Tauri 版调用同一函数。

## 平台行为

- `not_applicable`（本 slice 不新增平台能力）。

## 安全与隐私

- 迁移不得改变密钥文件 `0600` 检查、参数化查询、日志隐私规则；相关测试必须随模块迁入并通过。

## 边界与失败场景

| 场景 | 预期 |
|---|---|
| 某模块同时依赖 Tauri 与业务逻辑 | 拆分：业务部分进 core，Tauri 部分留在 `src-tauri` 并经端口调用 |
| 测试依赖真实 X11/剪贴板 | 保留在 `src-tauri` 中，不迁入 core |
| 发现必须修改行为才能拆分 | 写 `needs_decision` 并停止 |

## 实施要求

1. 优先 `git mv` 保留历史；模块内 `crate::` 路径按需改写。
2. 不得复制粘贴形成两份业务代码；Tauri 版只能调用 core。
3. 每一步迁移后运行最小相关测试。

## 测试点

- 单元：core 全部既有测试；路径解析一致性；夹具数据打开一致性；端口替身驱动的复制/粘贴退化路径。
- 集成：`cd src-tauri && cargo test`；`cargo tree` 依赖检查（记录命令输出摘要）。
- 手动：无。
