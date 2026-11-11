# G3 gpui-kit 应用外壳、主题与常驻生命周期

## 基本信息

- Spec ID：`G3`；SpecFlow spec：`app-shell`
- 关联 PRD：A-17、A-18、FR-TRAY-01、FR-VIS-01/02、NFR 11.4、AC-16、AC-38、D-17、D-19、D-20
- 同时负责：`specs/visual-foundation.md` 全部 MODIFIED 需求
- 前置：G2
- 建议模型：Opus 5.5
- 允许修改范围：`crates/searchis-app/**`（含 `assets/` 字体与纹理）、`tools/acceptance/**`（新增本 slice 场景）、根 `Cargo.toml`、`Cargo.lock`、`artifacts/phase11/**`（基准截图）
- 禁止修改范围：`crates/searchis-core/**`、`crates/searchis-platform/**`（缺口写 `needs_decision`）、`src/`、`src-tauri/`、`docs/design/**`、规划工件

## 背景与目标

建立 gpui 应用骨架：启动、主题、字体、窗口生命周期、平台事件接入与命令接线；检索窗口与管理窗口在本 slice 只放占位视图，供后续 slice 填充。

## 成功标准

- [ ] `searchis` 二进制：解析命令行（`--toggle`、`--show-manager`、`--quit` 等）；已有实例时经 IPC 转发后退出；否则启动常驻进程（`QuitMode::Explicit`）。
- [ ] 启动顺序：日志 → core service（打开数据库；失败进入只读错误页，沿用 Tauri 版错误页语义）→ 平台层（注入设备、剪贴板持有者、KGlobalAccel、托盘、IPC）→ gpui 初始化与主题 → 预热检索窗口资源；能力不可用不阻止启动。
- [ ] 应用命令通道：平台事件与 UI 命令经同一枚举在主线程执行；显示管理窗口时激活已有窗口（`activate_window`）而非新建。
- [ ] 主题模块：从 `docs/design/design-tokens.md` 手工映射为 Rust 常量（浅色 植物 / 深色 暖炭），附单元测试解析该 Markdown 颜色表并逐项比对；据此配置 gpui-kit `Theme`；`system` 跟随 `window_appearance` 并实时切换；首帧主题正确。
- [ ] 字体：Playfair Display、Source Sans 3 子集（从 Tauri 版 `src/` 资源复制）与 JetBrains Mono 以 `include_bytes!` 注册；中文回退 Noto CJK。
- [ ] 纸张颗粒层、焦点光环、按钮层级、图标描边等通用样式组件化，供后续 slice 复用；减少动效读取 `kdeglobals` `AnimationDurationFactor`。
- [ ] 管理窗口占位视图（三栏空壳 + 左栏底部三按钮：速查占位、主题切换可用、设置占位）；检索窗口占位（LayerShell 覆盖层 + 输入框，Esc 关闭）。
- [ ] 唤起延迟：嵌套 KWin、release 构建，首次唤起不超过 500 ms，其后 20 次 p95 不超过 100 ms；数据写入 result。
- [ ] 基准截图：在隔离显示环境（可沿用 `.specflow/bin/e2e-isolated.sh` 的 Xvfb + 私有 D-Bus + KWin 方式启动 Tauri 版）采集浅/深两套主题下检索窗口、管理窗口（文本片段选中、文件模板选中）、设置视图截图，存入 `artifacts/phase11/reference/`。不得在真实桌面截图。
- [ ] `visual-foundation` Delta：机械 grep 无模糊/玻璃/Figtree/HeaderBar；token 一致性测试通过。

## 非目标

- 检索结果、复制粘贴（G4）；管理窗口内容（G5a/G5b）；设置内容（G6）。

## 接口与契约

- `AppCommand`：`ToggleQuickSearch`、`ShowManager`、`NewSnippet`、`OpenSettings(section)`、`OpenAbout`、`Quit`。
- 主题 API：`ThemeTokens::{botanical_light, ember_dark}`、`apply_theme(cx, mode)`；组件通过语义 token 取色。

## 平台行为

- 检索窗口：`WindowKind::LayerShell`（Overlay、Exclusive、无锚点）；管理窗口：普通 toplevel，`app_id = io.searchis.desktop`（与 `.desktop` 文件名对应）。

## 安全与隐私

- 错误页、日志、托盘提示不含正文与查询词。

## 边界与失败场景

| 场景 | 预期 |
|---|---|
| 数据库打不开 | 管理窗口显示错误页，检索窗口提示同一错误，进程不退出 |
| 托盘不可用 | 正常启动，管理窗口可经命令行显示 |
| 系统外观切换 | 所有已开窗口实时切换主题 |

## 实施要求

1. 使用 gpui-kit 组件（Root、Button、Input 等），不自建通用 UI 框架。
2. 颜色只经主题 token；新增 token 需求写 `needs_decision`。

## 测试点

- 单元：token 一致性、命令行解析、主题模式解析。
- 集成（嵌套 KWin）：启动、`--toggle` 打开/关闭检索窗口、管理窗口关闭后进程存活、`--quit`、唤起延迟统计、数据库错误页。
- 手动（`pending_human`）：实机浅/深截图与基准对照、真实托盘菜单、真实 GPU 下内存与延迟。
