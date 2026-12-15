# G2 KDE Wayland 平台适配层与隔离验收

## 基本信息

- Spec ID：`G2`；SpecFlow spec：`wayland-platform`
- 关联 PRD：A-01、FR-ONB-02、FR-PCK-03、FR-TRAY-01、FR-FMT-01、AC-03、AC-04、AC-16、E-14、E-20、11.6、D-21；宪法 §5（v0.5）
- 同时负责：`specs/formatted-copy-export.md`「Searchis 持有 Wayland 剪贴板」的平台部分
- 前置：G1
- 建议模型：Opus 5.5
- 允许修改范围：`crates/searchis-platform/**`、`tools/acceptance/**`、根 `Cargo.toml`、`Cargo.lock`
- 禁止修改范围：`crates/searchis-core/**`（端口不足时写 `needs_decision`）、`crates/searchis-app/**`、`src/`、`src-tauri/`、`spike/`（只读参考）、规划工件

## 背景与目标

原型 `spike/gpui-wayland/`（`src/wl.rs`、`run-*.sh`）已验证全部能力。本 slice 把它产品化为 `searchis-platform`，实现 core 端口，并交付可复用的隔离验收运行器。

## 成功标准

- [ ] `paster`：常驻 `org_kde_kwin_fake_input` 连接（绑定 v4..=5），`authenticate` 后以零位移 `pointer_motion` 预热；`inject_ctrl_v` 发送 LEFTCTRL 按下 → V 按下/释放 → LEFTCTRL 释放，每步 roundtrip；连接在后台线程，经通道接收请求并回传结果；实现 core 的注入端口与可用性查询。
- [ ] `clipboard`：`ext_data_control_v1` 持有者线程（独立连接），实现 `TextClipboard` 与 `FormatClipboard`：合成器 roundtrip 确认后返回成功；`Send` 事件按 MIME 写管道；`Cancelled` 释放；新写入替换旧源；纯文本写入时同时提供 `text/plain;charset=utf-8`、`text/plain`、`UTF8_STRING`、`TEXT`；格式转换产物中有 `text/plain` 时自动补 `text/plain;charset=utf-8`。
- [ ] `kglobalaccel`：zbus 实现注册、查询、更换（失败保留旧值）、信号监听；替代 Tauri 版的 `gdbus` 命令行；组件名与动作 ID 与 Tauri 版一致，保证用户已有快捷键设置继续生效。
- [ ] `tray`：`ksni` 实现 SNI 图标与 FR-TRAY-01 菜单；左键激活 → 显示管理窗口；菜单 → 应用命令；Watcher 不存在不失败，出现后注册且不重复。
- [ ] `ipc`：Unix socket 单实例（权限仅当前用户），命令 `toggle`、`show-manager`、`new-snippet`、`settings`、`about`、`quit`；第二实例转发后退出码 0，无实例时由调用方启动新实例。
- [ ] `files`：xdg-open、xdg-mime、`.desktop` 启动的适配实现（参数数组，不经 shell），实现 core 的 `FileOpener`；`autostart`：XDG Autostart 条目读写，回填真实状态。
- [ ] `capability`：检测发行版、Plasma 版本、会话类型、KGlobalAccel、data-control、layer-shell、fake_input（含授权：实测注入是否被 KWin 接受，方法与依据写入 result）、托盘 Watcher。
- [ ] 平台事件统一转换为 `PlatformEvent`/应用命令枚举，通过 `async_channel`（或等价）对外提供，供 G3 接入 gpui。
- [ ] `tools/acceptance/`：`run.sh`（隔离环境：`env -u WAYLAND_DISPLAY -u DISPLAY -u GTK_IM_MODULE -u QT_IM_MODULE -u XMODIFIERS`、私有 `dbus-run-session`、`kwin_wayland --virtual --no-lockscreen --no-global-shortcuts --no-kactivities`、临时 `XDG_CONFIG_HOME`/`XDG_DATA_HOME`、临时 `.desktop` 授权）；测试驱动二进制（常驻 fake_input 键盘，从 FIFO 读取 `type`/`enter`/`space`/`ctrl-v` 指令）；可选 `--ime` 场景复制 `~/.config/fcitx5` 与 `~/.local/share/fcitx5/rime` 到临时目录（`cp -a`）并以 `--inputmethod` 启动；场景输出可断言的日志与汇总 PASS/FAIL。
- [ ] 本 slice 的验收场景：粘贴注入、预热不切换输入法、fake_input 不可用退化（以 paster 单元测试为证据，见 spec 风险节）、多格式读回、被接管释放、单实例转发、能力检测；全部在 `tools/acceptance/run.sh` 中自动通过。

## 非目标

- gpui 界面与检索窗口（G3/G4）；目标窗口记录与校验（v0.5 删除）。

## 接口与契约

| 端口 / 接口 | 行为 | 错误码 |
|---|---|---|
| `TextClipboard::write_text` | 合成器确认后成功 | `CLIPBOARD_WRITE_FAILED` |
| `FormatClipboard::write_formats` | 多 MIME，确认后成功 | `FORMAT_COPY_FAILED` |
| 注入端口 `inject_ctrl_v` / `available` | 常驻设备；不可用不注入 | `X11_AUTOMATION_UNAVAILABLE` |
| `ShortcutRegistrar` | zbus KGlobalAccel | `SHORTCUT_CONFLICT`、`KGLOBALACCEL_UNAVAILABLE` |
| `FileOpener` | xdg-open / desktop 启动 | `TEMPLATE_OPEN_FAILED` |
| IPC 命令 | 转发到已运行实例 | 退出码 |

## 平台行为

- 只支持 KDE Plasma 6 Wayland；`WAYLAND_DISPLAY` 缺失时各能力报告不可用，不 panic。

## 安全与隐私

- 日志不得记录剪贴板内容、片段正文、文件名；只记录 MIME 类型、字节数、错误码。
- 注入只允许固定 `Ctrl + V`；不得暴露任意按键注入 API（测试驱动属 `tools/acceptance`，不进入发布二进制）。
- 验收运行器不得连接真实会话，不得写用户 fcitx5/Rime 目录（只读复制）。

## 边界与失败场景

| 场景 | 预期 | 错误码 |
|---|---|---|
| KWin 限制（未授权）或不提供 fake_input、设备失效 | 报告不可用，退化仅复制 | `X11_AUTOMATION_UNAVAILABLE` |
| data-control 协议不存在 | 剪贴板写入失败 | `CLIPBOARD_WRITE_FAILED` / `FORMAT_COPY_FAILED` |
| 托盘 Watcher 重启 | 重新注册一次 | — |
| socket 文件残留 | 检测连接失败后清理并重建 | — |
| 大于 10 MB 的格式数据 | 经管道完整写出 | — |

## 实施要求

1. 原型代码可参考，但须补齐错误处理、线程退出、文档注释与单元测试。
2. 已在原型中证实的约束（常驻连接、非按键预热、`.desktop` 授权、隔离 `XDG_CONFIG_HOME`）必须保留并在代码注释中引用原型报告。
3. 第三方依赖（`ksni`、`zbus`、`wayland-*`、`async-channel`）选当前稳定版并在 result 中列出。

## 测试点

- 单元：命令解析、MIME 补全规则、能力检测结果组装、IPC 协议编解码。
- 集成（`tools/acceptance/run.sh`）：成功标准中列出的全部场景；记录运行时长。
- 手动（`pending_human`）：真实会话中托盘显示与菜单、真实快捷键 `Alt+O` 唤起、真实应用粘贴。
