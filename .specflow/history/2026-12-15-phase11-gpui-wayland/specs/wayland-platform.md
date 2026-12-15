# Delta Spec: wayland-platform

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G2。详细契约：[`contracts/31-wayland-platform.md`](../contracts/31-wayland-platform.md)，实现与 QA 必读。另负责落实 [`specs/formatted-copy-export.md`](formatted-copy-export.md) 中的剪贴板持有需求。
> PRD：A-01、FR-ONB-02、FR-PCK-03、FR-TRAY-01、FR-FMT-01、AC-03、AC-04、AC-16、E-14、E-20、11.6、D-21；宪法 §5（v0.5）；原型报告“实现约束”1～6 条。

## ADDED Requirements

### Requirement: 常驻自动粘贴设备

平台层必须（MUST）在应用启动时建立唯一一个 KWin `org_kde_kwin_fake_input` 连接并在进程生命周期内复用；建立后先以零位移 `pointer_motion` 预热，不得用任何按键预热；粘贴只发送固定 `Ctrl + V`（按下 Ctrl、按下并释放 V、释放 Ctrl）。协议不存在、被合成器限制（未授权）、设备失效或注入失败时，端口必须报告不可用（`X11_AUTOMATION_UNAVAILABLE`），不得报告成功。

#### Scenario: 粘贴到获得焦点的窗口

- **GIVEN** 嵌套 KWin 中一个获得焦点的文本输入窗口，应用已启动且 fake_input 已授权
- **WHEN** 平台层执行一次粘贴注入，剪贴板内容为 `hello1`
- **THEN** 目标窗口收到一次带 Ctrl 修饰的 `v`，其输入内容变为 `hello1`

#### Scenario: 预热不切换输入法

- **GIVEN** 嵌套 KWin 以 fcitx5 + Rime 为输入法，焦点窗口的输入法处于中文模式
- **WHEN** 应用启动并完成注入设备预热
- **THEN** 焦点窗口随后输入 `nihao` 加空格仍上屏“你好”

#### Scenario: fake_input 不可用时退化

- **GIVEN** 合成器未公开 `org_kde_kwin_fake_input`、连接失败，或常驻设备已失效且重建失败
- **WHEN** 能力检测或注入执行
- **THEN** 端口报告不可用（`X11_AUTOMATION_UNAVAILABLE`），从不报告成功，下一次请求重新检测；上层退化为仅复制

### Requirement: Wayland 剪贴板持有者

平台层必须（MUST）通过 `ext_data_control_v1` 在独立 Wayland 连接与线程上持有剪贴板：一次写入可同时提供多个 MIME 类型；在合成器确认选区后才向调用方返回成功；按请求的 MIME 类型把数据写入管道；被其他程序接管后释放数据。纯文本写入（文本片段复制）与多格式写入（文件模板带格式复制）使用同一实现。

#### Scenario: 多格式读回

- **GIVEN** 平台层写入 `text/html` 与 `text/plain;charset=utf-8` 两种格式
- **WHEN** 另一客户端用 `wl-paste --list-types` 与 `wl-paste -t text/html` 读取
- **THEN** 列出两种格式，HTML 内容与写入字节一致

#### Scenario: 被接管后释放

- **GIVEN** 平台层正持有剪贴板
- **WHEN** 另一客户端写入新的剪贴板内容
- **THEN** 平台层收到取消事件并释放数据，后续不再响应旧内容的请求

### Requirement: KGlobalAccel 全局快捷键（进程内 D-Bus）

全局快捷键必须（MUST）通过 zbus 在进程内调用 KGlobalAccel 注册、查询与更换，不再调用 `gdbus` 命令行；更换失败时保留原有效快捷键并返回 `SHORTCUT_CONFLICT` 或 `KGLOBALACCEL_UNAVAILABLE`；快捷键信号转为“切换检索窗口”命令送达应用。

#### Scenario: 更换冲突快捷键

- **GIVEN** 当前有效快捷键为 `Alt+O`
- **WHEN** 用户把快捷键改为被其他组件占用的组合
- **THEN** 返回 `SHORTCUT_CONFLICT`，`Alt+O` 仍有效

### Requirement: 系统托盘

平台层必须（MUST）通过 StatusNotifierItem 注册托盘图标与 FR-TRAY-01 菜单（显示检索窗口、显示管理窗口、新建片段、设置、关于、退出），菜单项与左键点击转为应用命令；StatusNotifierWatcher 不存在时不阻止启动，出现或重启后重新注册且不产生重复图标。

#### Scenario: 托盘服务不可用

- **GIVEN** 会话中没有 StatusNotifierWatcher
- **WHEN** 应用启动
- **THEN** 应用正常运行，其他入口可用；Watcher 出现后托盘图标注册一次

### Requirement: 单实例与命令行控制

同一用户只能运行一个 Searchis 实例；第二次启动或 `searchis --toggle`、`--show-manager`、`--quit` 必须（MUST）通过本地 socket 把命令交给已运行实例并以退出码表明是否送达；socket 只允许当前用户访问。

#### Scenario: 第二次启动

- **GIVEN** Searchis 已在运行
- **WHEN** 用户再次执行 `searchis --toggle`
- **THEN** 已运行实例切换检索窗口，第二个进程以成功退出码退出，不创建第二个实例

### Requirement: 运行环境能力检测

平台层必须（MUST）检测并返回实际值：发行版、KDE Plasma 版本、会话类型（Wayland）、KGlobalAccel、`ext_data_control_v1`、`zwlr_layer_shell_v1`、`fake_input` 是否可用（含授权）、托盘 Watcher；不得使用固定“可用”文案。

#### Scenario: 嵌套 KWin 中的检测

- **GIVEN** 隔离的嵌套 KWin，`.desktop` 已授权 fake_input
- **WHEN** 调用能力检测
- **THEN** 会话类型为 Wayland，layer-shell、data-control、fake_input 均为可用

### Requirement: 隔离验收运行器

`tools/acceptance/run.sh` 必须（MUST）在私有 D-Bus 与无头嵌套 `kwin_wayland --virtual` 中运行系统集成场景，隔离 `XDG_CONFIG_HOME`、`XDG_DATA_HOME` 与 Wayland socket，以临时 `.desktop` 授权 fake_input，以常驻驱动进程模拟物理键盘；输入法场景只使用复制到临时目录的 fcitx5/Rime 数据；运行器不得连接真实会话。

#### Scenario: 运行器不触碰真实会话

- **GIVEN** 开发者在真实 KDE Wayland 会话中执行 `tools/acceptance/run.sh`
- **WHEN** 运行结束
- **THEN** 真实会话的剪贴板、焦点窗口与输入法状态不变，用户的 fcitx5 与 Rime 目录没有文件被修改

## Non-goals and Risks

- 非目标：任何 gpui 界面；检索窗口本身（由 `quick-search` 实现，平台层只提供能力）；目标窗口记录与校验（v0.5 删除）。
- 风险与待决事项：KWin 6.8.1 实测不再按 `.desktop` 的 `X-KDE-Wayland-Interfaces` 限制 fake_input（2026-11-11 人工决策 A）；`.desktop` 仍保留该声明以兼容会限制的 KWin，退化路径以 paster 单元测试为证据，验收中未授权结果记为 NOTE；托盘在嵌套 KWin 中无 Plasma 面板，托盘场景以 D-Bus 层面的注册检查为准，显示效果为 `pending_human`。
