# Searchis 嵌套 KWin 验收

```bash
tools/acceptance/run.sh            # main + kglobalaccel 会话（约 15 秒）
tools/acceptance/run.sh --ime      # 另加 fcitx5/Rime 预热场景（约 25 秒）
tools/acceptance/run.sh --only main|ime|kglobalaccel [--no-build] [--keep]
```

每个会话都运行在私有 D-Bus（`dbus-run-session`）与无头 `kwin_wayland --virtual` 中，
拥有自己的 Wayland socket、`XDG_RUNTIME_DIR`、`XDG_CONFIG_HOME`、`XDG_DATA_HOME`；
启动前移除 `WAYLAND_DISPLAY`、`DISPLAY`、输入法变量与 `SESSION_MANAGER`。
每个会话先执行 `isolation-*` 检查，确认客户端只能连到嵌套合成器与私有总线。
`--ime` 用 `cp -a` 复制 `~/.config/fcitx5` 与 `~/.local/share/fcitx5/rime`，
运行结束后比对原目录指纹（`host/ime-data-untouched`）。

| 会话 | KWin 参数 | 场景 |
|---|---|---|
| main | `--no-global-shortcuts` | 能力检测、粘贴注入（kdialog 目标窗口）、多格式读回、12 MiB 读回、被接管释放、单实例转发/残留 socket、未授权可执行文件观测（NOTE；退化路径由 paster 单元测试覆盖） |
| ime | `--no-global-shortcuts --inputmethod fcitx5` | 应用启动预热后 `nihao`+空格仍上屏“你好”；Shift 反向对照 |
| kglobalaccel | 保留全局快捷键（KGlobalAccel 在 KWin 内） | 注册 Alt+O、冲突保留原值、按键与 `invokeShortcut` 信号送达 |

测试二进制（`cargo build -p searchis-acceptance`，不进入发布产物）：

- `searchis-accept-driver`：常驻 fake_input 键盘，从 FIFO 读 `type`/`enter`/`space`/`ctrl-v`/`chord`/`tap-shift`。
- `searchis-accept-probe`：用 `searchis-platform` 生产实现组装的被测进程（`app`/`send`/`caps`/`fallback`/`shortcut`）。

输出：每项一行 `PASS`/`FAIL`/`NOTE`（`NOTE` 为需要人决定的平台事实，不计失败），
末尾汇总与耗时；任一 `FAIL` 时退出码 1 并保留工作目录。
