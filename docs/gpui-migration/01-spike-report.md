# GPUI 迁移原型验证报告

- 日期：2026-11-11
- 分支：`gpui`
- 原型代码：`spike/gpui-wayland/`
- 目标环境：本机 Arch Linux，KDE Plasma 6.8.1 Wayland，fcitx5 + Rime（雾凇拼音）
- 依赖：gpui-kit 0.9.1（gpui-pre 0.3.12）

## 结论

在本机 KDE Wayland 上，用 gpui-kit 重写 Searchis 的技术路径可行。这次计划验证的 7 项风险全部有了可用方案，其中 6 项已经在隔离环境里端到端通过。剩下 1 项（全局快捷键唤起）沿用现有的 KGlobalAccel 方案，等实机人工确认。

## 验证方法

所有自动化验证都在隔离环境里进行，不会触碰真实桌面：

- 私有的 `dbus-run-session`，加上无头的嵌套 `kwin_wayland --virtual`。
- 独立的 Wayland socket，以及独立的 `XDG_CONFIG_HOME` 和 `XDG_DATA_HOME`。
- fcitx5 和 Rime 的数据是复制到临时目录后使用的（`cp -a`），用户的真实输入法状态不会被写入。
- 键盘输入由一个常驻的 `fake_input` 驱动进程模拟，它在任何窗口打开之前就已创建，行为上相当于一块物理键盘。

| 脚本 | 场景 |
|---|---|
| `run-isolated.sh [N]` | 目标窗口 → LayerShell 弹窗 → 输入 → 回车 → 剪贴板（HTML 和纯文本）→ 弹窗关闭 → Ctrl+V 粘贴到目标窗口，循环 N 轮 |
| `run-ime.sh` | 在 fcitx5 + Rime 下，焦点从已启用输入法的窗口切到弹窗后输入中文，并检查组字过程中按回车的行为 |
| `run-activate.sh` | 从弹窗把后台的管理窗口拉到前台 |
| `searchis-gpui-spike editor-check` | 编辑器换行往返测试和语言高亮检查 |

## 逐项结果

| # | 风险项 | 结果 | 依据 |
|---|---|---|---|
| 1 | LayerShell 快搜弹窗：独占键盘、置顶、可反复唤起 | ✅ | 3 轮全部拿到焦点。release 构建重新打开 34～38ms，冷启动首次 389ms |
| 2 | 关闭弹窗后焦点回到原窗口 | ✅ | 每轮弹窗关闭后，目标窗口都重新获得焦点 |
| 3 | 自动粘贴（替代 xdotool） | ✅ | 用 `org_kde_kwin_fake_input` 发送 Ctrl+V，3 轮都粘贴成功 |
| 4 | 带格式复制（替代 X11 选区持有） | ✅ | 用 `ext_data_control_v1` 同时提供 `text/html`、`text/plain;charset=utf-8`、`text/plain`、`UTF8_STRING` 四种格式，`wl-paste` 能读回 |
| 5 | fcitx5 + Rime 中文输入（text-input-v3） | ✅ | `nihao`+空格上屏"你好"。组字过程中按回车只上屏原文、不触发提交，再按一次回车才提交。从已启用输入法的窗口切到弹窗时也正常 |
| 6 | 从弹窗拉起后台的管理窗口 | ✅ | 请求后 13ms 获得焦点，KWin 没有因防抢焦点而拒绝 |
| 7 | 代码编辑器 | ✅ | CRLF、CR、LF 混合及中文样例 7/7 按字节原样往返。bash、sql、yaml、json、toml 有 tree-sitter 高亮；ini 没有对应语法，退回纯文本 |
| 8 | KGlobalAccel 全局快捷键 | ⏳ 沿用 | D-Bus 方案与显示协议无关，现有实现已经在本机 Wayland 上通过验收。按项目规则不自动化，留作实机人工验收 |

## 原型中发现、正式实现必须遵守的约束

1. **`fake_input` 必须使用常驻连接。** 每新建一个连接，KWin 就会增加一个虚拟设备并广播 seat 能力变更，gpui 收到后会重建键盘和输入法对象，正在进行的输入会被打乱。所以应用启动时就要建立一个连接，之后一直复用。
2. **新设备的第一个事件会被 KWin 丢弃，需要预热，而且预热不能用按键。** 单击 Shift 会切换 Rime 的中英文模式，单击 Ctrl 等按键也可能触发输入法快捷键。原型的做法是发送一次零位移的 `pointer_motion(0, 0)`。
3. **`fake_input` 需要 KWin 授权。** 应用的 `.desktop` 文件里要声明 `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`，并且 `Exec` 必须指向实际运行的可执行文件。打包时必须带上这个文件。
4. **剪贴板持有者是常驻的独立线程。** 它使用独立的 Wayland 连接，不依赖窗口焦点，直到其他程序写入新的剪贴板内容为止。应用退出后剪贴板内容会丢失，这一点和现有的 E-26 限制相同。
5. **输入法只会附着在输入法就绪之后才打开的窗口上。** 快搜弹窗每次唤起都会重新创建，所以只有登录时启动先后这一种情况会受影响。
6. **嵌套 KWin 必须同时隔离 `XDG_CONFIG_HOME`。** 否则它会读取真实的 `kwinrc`，并按里面的配置拉起用户的 fcitx5。

## 资源对比（参考值）

| 项目 | Tauri 版（实机运行中） | gpui 原型（嵌套 KWin，软件渲染） |
|---|---|---|
| 进程数 | 4（主进程 + 3 个 WebKit 子进程） | 1 |
| 常驻内存 | 约 270 MB | 约 148 MB（软件渲染下偏高，需实机复测） |
| 快搜唤起 | — | 34～38 ms（release，非首次） |

## gpui-kit 0.9.1 与本地 0.7.1 的差异要点

- gpui-pre 升到 0.3.12。窗口激活改用最近一次键盘或鼠标输入的 serial，所以从弹窗拉起管理窗口能成功。另外新增了 `ext-background-effect` 和按圆角设置模糊区域的能力。
- 托盘、全局快捷键、富文本剪贴板、隐藏单个窗口，新版依然不提供，需要自己实现。
- 镜像源 rsproxy 暂时没有同步 gpui-fast 0.1.14。这会导致无法开启 gpui-kit 的 `test-support` 特性（它会让 Cargo 去解析这个可选依赖），需要等镜像同步，或者给项目单独配置官方源。
