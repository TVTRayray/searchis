# Searchis → Rust + gpui-kit 迁移计划（待批准）

- 状态：草案，等待人工批准（第 0 步涉及修改宪法和 PRD 的硬约束）
- 前置依据：[01-spike-report.md](01-spike-report.md)
- 范围：本机 Arch Linux + KDE Plasma 6 **Wayland**；不考虑跨平台；**舍弃 KDE 全局菜单**

## 1. 目标与非目标

**目标**

- 用 gpui-kit 0.9.x 重写全部 UI。删除 Tauri、WebKit 和 Node 前端工具链。
- 现有 Rust 业务层（存储、检索、模板、备份、格式转换）尽量原样迁入新的 workspace，`cargo test` 保持全绿。
- 功能和交互对齐现有 5 份系统规格（`file-templates`、`formatted-copy-export`、`groups-language`、`settings-backup`、`visual-foundation`），以及 PRD 中其他仍然有效的需求。
- 平台层改为 Wayland 原生实现：
  - LayerShell 快搜弹窗。
  - `fake_input` 自动粘贴。
  - `ext-data-control` 带格式复制。
  - KGlobalAccel（改用 zbus 调用）。
  - SNI 托盘（`ksni`）。

**非目标**

- X11 会话、其他桌面环境、macOS 和 Windows。
- KDE 全局菜单（FR-KDE-01 / A-08 删除）。
- 新功能。迁移期间不加任何新需求。数据库 Schema 不变，可以直接读取现有数据库。

## 2. 第 0 步：需要人工批准的决策变更

这些条目属于宪法 `.agent/AGENT.md` 或 PRD 的硬约束，必须先由人工批准才能修改：

| 条目 | 现状 | 改为 |
|---|---|---|
| 宪法 §3.1 / PRD | 桌面运行时为 Tauri 2 | Rust + gpui-kit（锁定确切版本） |
| PRD A-01 / 宪法 §5 末条 | 只支持 KDE Plasma 6 + X11；Wayland 不在兼容范围 | 只支持 KDE Plasma 6 + **Wayland**；X11 不在兼容范围 |
| PRD A-08 / FR-KDE-01 / 宪法 §2.8、§5 | KDE 全局菜单五组菜单 | 删除。菜单项改由窗口内菜单、命令面板和托盘菜单承接 |
| 宪法 §5 自动粘贴 | 记录并验证呼出前的 X11 目标窗口 | 弹窗关闭后由 KWin 把焦点还给原窗口，再通过 `fake_input` 发送 Ctrl+V。`fake_input` 不可用时退化为仅复制，且不得报告粘贴成功。不再做目标窗口校验（如需保留，可选用 `org_kde_plasma_window_management`） |
| 宪法 §5 带格式复制 | 自己持有 X11 CLIPBOARD 选区，支持 `TARGETS` 和 INCR | 通过 `ext_data_control_v1` 自己持有剪贴板，按 MIME 类型提供数据（Wayland 用管道传输，不需要 INCR） |
| 宪法 §3.2 平台适配层 | KGlobalAccel、X11、D-Bus AppMenu | KGlobalAccel、Wayland（LayerShell、fake_input、data-control）、SNI 托盘 |
| PRD FR-ONB-01 向导第 3 步 | Arch/KDE/X11 环境检查 | Arch/KDE/Wayland 环境检查，增加 `fake_input` 授权检测 |
| 质量门槛 `.specflow/config.yaml` | `npm run build` 加 WDIO E2E（Xvfb + kwin_x11） | `cargo test --workspace`，加上嵌套 `kwin_wayland --virtual` 的验收脚本 |

## 3. 目标架构

在仓库根目录新建 Cargo workspace，采用"绞杀者模式"：`src-tauri/` 继续保留，直到新版达到功能对等后再删除。

```text
Cargo.toml                 workspace
crates/
  searchis-core/           迁自 src-tauri：model、storage、search_index、service、templates、
                           backup、format_copy、validation、error、logging（不依赖 UI 和平台）
  searchis-platform/       Wayland 平台适配：paster(fake_input)、clipboard(data-control)、
                           kglobalaccel(zbus)、tray(ksni)、single_instance(socket)、
                           files(xdg-open / .desktop)、autostart、capability 检测
  searchis-app/            gpui-kit 应用：theme(由 design-tokens 生成)、quick_search(LayerShell)、
                           manager(侧栏/列表/详情/编辑器)、settings、onboarding、dialogs、actions
tools/acceptance/          嵌套 KWin 验收运行器（由原型脚本演进，替代 WDIO E2E）
```

**分层规则保持不变。** UI 层只调用 `searchis-core` 的 service API，原来 55 个 Tauri 命令就对应这套 API。平台能力只通过 `searchis-platform` 的 trait 访问，测试时可以注入替身。

## 4. 切片（vertical slices）

每个切片都是一个 SpecFlow spec，按顺序执行。每一片都要求测试全绿，并由 Reviewer 的 QA 通过后才能进入下一片。

| ID | 切片 | 主要内容 | 验收要点 | 建议模型 | 估时 |
|---|---|---|---|---|---|
| G0 | 宪法/PRD/配置修订 | 落实第 2 节；更新 `.specflow/config.yaml` 的 test_commands | 人工批准 | 本会话（主控） | 0.5 天 |
| G1 | workspace 与 core 抽取 | 业务模块搬入 `searchis-core`，去掉 Tauri 依赖；原有测试迁入 | `cargo test -p searchis-core` 全绿，现有数据库可以直接打开 | Sonnet | 2～3 天 |
| G2 | 平台层 | 把原型的 paster、clipboard 产品化；KGlobalAccel 改用 zbus；接入 ksni 托盘、单实例和能力检测 | 平台层单元测试；嵌套 KWin 下粘贴和剪贴板验收 | Opus | 3～4 天 |
| G3 | 应用外壳与主题 | gpui-kit 初始化；把 design-tokens 转成两套主题（浅色"植物"、深色"暖炭"）；窗口生命周期；托盘菜单；快捷键唤起弹窗 | 冷启动预热后首次唤起 ≤100ms；主题对比度达标 | Opus | 3 天 |
| G4 | 快搜窗口 | Q-A 结果行；按条目类型的按键语义（FR-PCK）；复制、自动粘贴、带格式复制；`autoPaste` 设置；无结果状态 | 嵌套 KWin 端到端验收，含输入法场景 | Opus | 4～5 天 |
| G5a | 管理窗口骨架 | 左栏分组树和底部按钮；类型筛选；列表；回收站视图 | gpui 无界面测试，加嵌套 KWin 冒烟测试 | Sonnet | 4 天 |
| G5b | 编辑与详情 | 代码编辑器（语言切换、换行原样保留）、片段增删改查、文件模板详情和外部打开、分组和新建模板对话框 | 换行往返测试；规格中的增删改查验收 | Opus | 5 天 |
| G6 | 设置、备份与向导 | 设置视图 S1、zip 备份导入导出、快捷键说明、6 步向导（Wayland 环境检查） | `settings-backup` 规格逐条验收 | Sonnet | 4 天 |
| G7 | 切换与清理 | 删除 `src-tauri/`、`src/`、`e2e/`、npm 依赖；打包（含 `fake_input` 声明的 `.desktop` 和开机自启）；README | 全量测试、验收脚本、人工实机验收清单 | Sonnet | 2 天 |
| G8 | 人工实机验收 | 全局快捷键、实机中文输入、粘贴到真实应用、托盘、视觉走查 | `pending_human` | 你本人 | 0.5～1 天 |

**合计：** 1 人全职约 6 周。按计划用 agent 并行时，主要受限于 SpecFlow 的 `sequential_specs`，预计 4～5 周。

**Fable 5.2 的使用时机：** 默认不使用。以下两种情况启用：某个切片两次自动修复后仍失败，或者遇到 gpui 内部问题需要读上游源码定位（例如焦点、输入法、LayerShell 的边界行为）。

## 5. 测试策略

- **业务层：** 沿用现有的 `cargo test`，整体迁入 `searchis-core`。
- **UI 层：** 优先用 gpui-kit 的无界面 UI 测试（headless window + AccessKit 断言）。目前受镜像同步影响暂时无法启用 test-support，在那之前，G1 里给项目单独配置官方源作为过渡。
- **系统集成：** 用 `tools/acceptance` 跑嵌套 `kwin_wayland --virtual`，覆盖弹窗、粘贴、剪贴板、输入法和窗口激活。完全隔离 D-Bus、XDG 目录和 Wayland socket，不触碰真实桌面。
- **实机项**（`pending_human`）：真实全局快捷键、粘贴到第三方应用、托盘，以及在真实 GPU 上测量性能。

## 6. 执行方式

**建议继续使用 SpecFlow**，新建一个 change（暂定名 `phase11-gpui-wayland`），把 G1～G8 作为它下面的 spec。理由如下：

- `state.yaml` 是权威状态源。
- Reviewer QA 和 import-before-close 这些现有约束可以直接复用。
- 迁移需要对 5 份系统规格逐条核对功能对等，SpecFlow 的合同和审查记录正好用来追踪这件事。

**agent 编排：**

- 本会话担任 Orchestrator：负责派发任务、导入结果、提交代码。
- 每个切片配一个 Implementer agent，模型按上表选择。
- Reviewer 固定用 Sonnet，审查时对照规格。

如果要通过 herdr 调度，需要在 herdr 管理的面板里启动 Claude Code，让 `HERDR_ENV=1` 生效。当前会话不在 herdr 内，所以无法从外部控制 herdr 会话。

## 7. 主要风险

| 风险 | 缓解措施 |
|---|---|
| gpui-pre 和 gpui-kit 的 API 变动 | 锁定确切版本，升级单独成一个切片 |
| 镜像源同步滞后 | 项目级 `.cargo/config.toml` 指定官方源，或改用 vendored 依赖 |
| 视觉还原度（设计规范、两套主题） | G3 先产出主题 token 映射，再按现有的视觉 QA 清单逐项走查 |
| 实机和嵌套环境的差异（GPU、真实 fcitx5、托盘） | G2、G3 完成后各安排一次短时间的实机冒烟测试 |
| 应用退出后丢失富文本剪贴板 | 和现有的 E-26 限制一致，接受 |
