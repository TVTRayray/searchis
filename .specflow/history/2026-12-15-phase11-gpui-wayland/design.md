# Design: phase11-gpui-wayland

## Context and Constraints

- 现有架构：`src-tauri/`（Rust，约 1.9 万行：storage/SQLCipher、search_index、service、templates、backup、format_copy、platform/X11）+ `src/`（React，约 6300 行）+ `e2e/`（WDIO）。业务逻辑集中在 `service`，`commands.rs` 只做 Tauri 转发；平台能力以 trait 参数注入 service（`ClipboardWriter`、`WindowManager`、`FormatClipboard`、`xdg_open`）。
- 必须遵守的约束：宪法 v0.5（§3 分层、§4 数据安全、§5 KDE/Wayland 规则）；PRD v0.5；五个既有 System Spec；数据库 Schema、密钥文件、模板目录、设置路径不变；gpui 与 gpui-kit 锁定确切版本；不得搭建通用框架、插件系统或跨平台兼容层。

## Chosen Approach

### Workspace 与依赖方向

```text
Cargo.toml  (workspace, resolver 2, edition 2024 for new crates)
crates/searchis-core      无 gpui、无 wayland、无 zbus 依赖
crates/searchis-platform  依赖 core（只为实现 core::ports 的 trait）
crates/searchis-app       依赖 core + platform + gpui-kit；二进制 searchis
tools/acceptance          嵌套 KWin 验收脚本与测试驱动二进制
src-tauri                 迁移期依赖 core，保留自身 X11/Tauri 适配，G7 删除
```

- `searchis-core::ports` 定义平台端口：`TextClipboard`（纯文本写入）、`FormatClipboard`（多 MIME 持有）、`PasteInjector`（发送固定 Ctrl+V，带可用性查询）、`FileOpener`（xdg-open / desktop 条目）、`Autostart`、`ShortcutRegistrar`。迁移期为 `src-tauri` 保留原 `WindowManager` 语义的适配层，新流程只使用 `PasteInjector`（G4 以新增方式加入 core，不修改旧路径，G7 删除旧路径）。
- service 层 API 即原 58 个 Tauri 命令背后的方法；UI 只调用 service，不拼 SQL、不直接调用平台命令。

### 线程与事件模型

- gpui 主线程持有 `AppState`（`Arc` service + 平台句柄 + UI 实体）。
- 平台常驻线程：`paster`（单个 fake_input 连接，启动时以零位移 pointer_motion 预热）、`clipboard-owner`（独立 Wayland 连接，ext_data_control_v1 源，按请求写管道）、`kglobalaccel`（zbus 信号）、`tray`（ksni 服务）、`ipc`（Unix socket 单实例）。
- 平台线程到 UI：统一的 `AppCommand` 枚举经 `async_channel` 发送，gpui 侧 `cx.spawn` 循环接收并在主线程执行（toggle、show-manager、new-snippet、settings、about、quit）。UI 到平台：同步调用端口方法或经通道请求，结果回传。
- 耗时 service 调用（扫描、导入导出、格式转换）在 `background_executor` 执行，完成后回主线程更新实体。

### 窗口模型

- 管理窗口：普通 xdg-toplevel，不透明；关闭窗口只销毁窗口，进程常驻（`QuitMode::Explicit`）；再次显示时重建或激活（`activate_window`，gpui-pre 0.3.12 使用最近输入 serial 申请 xdg-activation）。
- 检索窗口：`WindowKind::LayerShell`（Overlay、`KeyboardInteractivity::Exclusive`、无锚点居中），背景 Transparent 仅用于 26px 圆角；每次唤起新建、关闭销毁；启动时预热（主题、字体、搜索索引）使非首次唤起在 release 下约 40 ms。
- 自动粘贴时序：写剪贴板 → 销毁检索窗口 → 等待焦点交还（固定短延迟，默认 250 ms，可配置常量）→ `PasteInjector::inject_ctrl_v` → 计数一次。注入失败退化为仅复制并提示，错误码 `X11_AUTOMATION_UNAVAILABLE`。

### 主题与视觉

- `docs/design/design-tokens.md` 的颜色、形状、字体、动效 token 逐项映射为 `searchis-app` 内的 `ThemeTokens`（浅色 植物 / 深色 暖炭），并据此配置 gpui-kit `Theme`；组件只引用语义 token。
- 字体（Playfair Display、Source Sans 3 子集，JetBrains Mono）以 `include_bytes!` 随二进制注册；中文回退系统 Noto CJK。
- 跟随系统：读取 gpui `window_appearance`，监听变化；减少动效：读取 kdeglobals `AnimationDurationFactor`（0 视为减少动态效果）。
- 纸张颗粒层：随包的平铺纹理图像，按 `grain-opacity` 绘制在窗口背景之上、内容之下，不参与命中测试。

### 测试设施

- 单元/集成：`cargo test --workspace`；core 沿用原测试；platform 以协议无关的状态机测试 + 嵌套 KWin 集成测试。
- UI：gpui-kit 无界面测试（`test-support`）；若镜像问题未解决，以 `searchis --acceptance-probe` 之类的运行模式在嵌套 KWin 中输出可断言日志（原型已验证该模式）。
- 系统集成：`tools/acceptance/run.sh` 起私有 D-Bus + `kwin_wayland --virtual`，隔离 `XDG_CONFIG_HOME`、`XDG_DATA_HOME`、Wayland socket，写临时 `.desktop` 授予 fake_input；常驻 fake_input 驱动进程模拟物理键盘；可选 fcitx5 场景复制用户 fcitx5/Rime 数据到临时目录（`cp -a`）。

## Alternatives Considered

- 方案：保留 Tauri，仅把平台层改为 Wayland（fake_input、data-control、layer-shell）。
  - 未选择原因：WebKitGTK 窗口无法成为 layer-shell 表面，检索窗口焦点与置顶仍受限；多进程内存占用不变；人已批准运行时更换。
- 方案：直接使用上游 gpui-component 或其他 Rust GUI（iced、slint、egui）。
  - 未选择原因：gpui-kit 已集成 gpui-component 并提供无界面 UI 测试、AccessKit、tree-sitter 编辑器与锁定的 gpui 快照；其他框架缺少可用的中文输入法与编辑器组合，未经原型验证。
- 方案：检索窗口用普通无边框 toplevel。
  - 未选择原因：Wayland 下无法保证置顶与抢焦点；原型证明 layer-shell 独占键盘可稳定获得焦点且输入法正常。

## Data / API / Migration Impact

- 数据：无 Schema 变更；数据库文件、`0600` 密钥文件、`templates/` 与设置的路径沿用 Tauri 版的 XDG 解析结果（`app-architecture` 必须以测试锁定路径一致性）。
- API：service 方法签名在 G1 只做搬迁；新增端口与新粘贴编排为新增 API，旧 API 保留到 G7。
- 错误码：沿用现有编码；`DBUS_APPMENU_REGISTRATION_FAILED` 废弃但保留常量直至 G7。

## Risks and Rollback

- gpui/gpui-kit API 变动：锁定 `=` 版本与 Cargo.lock；升级另开 change。
- 嵌套 KWin 与实机差异（GPU、真实 fcitx5、托盘）：每个涉及平台或视觉的 slice 都列出 `pending_human` 实机项；G2、G3 完成后各安排一次实机冒烟。
- `fake_input` 授权方式随 KWin 版本变化：能力检测必须实测注入是否生效，失败时退化为仅复制。
- 回滚：G7 之前 Tauri 版始终可构建、可运行；`gpui` 分支独立，未合入 `main` 前不影响现有使用。
