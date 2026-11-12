# Searchis 嵌套 KWin 验收

```bash
tools/acceptance/run.sh            # main + kglobalaccel 会话（约 15 秒）
tools/acceptance/run.sh --ime      # 另加 fcitx5/Rime 预热场景（约 25 秒）
tools/acceptance/run.sh --only main|ime|kglobalaccel|app|quick|perf|shots [--no-build] [--keep]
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
| app | `--no-global-shortcuts` | G3 外壳：常驻生命周期、命令接线、主题首帧、数据库错误页、唤起延迟 |
| quick | `--no-global-shortcuts` | G4 检索窗口（真实 `searchis` release）：首字符、Esc 归还焦点、按键语义（文本/文件）、AC-03、Ctrl+数字、AC-35、md/xlsx/其他文件带格式复制读回、`FORMAT_COPY_TOO_LARGE`、导出副本、Ctrl+O（`xdg-open` 替身）、Ctrl+E/Ctrl+N、无结果、AC-04（`SEARCHIS_ACCEPTANCE_NO_INJECTOR=1`）、日志与探针无正文 |
| perf | `--no-global-shortcuts`（上限 420 s） | NFR-PERF-01（切换 → 键盘焦点）与 NFR-PERF-06（1 MB md / 5,000 单元格 xlsx 带格式复制），各 100 个样本，输出 p50/p95/p99 |
| shots | `--no-global-shortcuts`（仅 `--only shots`） | 检索窗口浅/深截图（spectacle 经 KWin ScreenShot2），`SHOTS_DIR` 指定输出目录 |

`--ime` 时 ime 会话还会用真实 `searchis` 验证检索窗口在 Rime 组字中按 Enter 不触发结果动作、上屏后再按 Enter 才复制。

测试二进制（`cargo build -p searchis-acceptance`，不进入发布产物）：

- `searchis-accept-driver`：常驻 fake_input 键盘，从 FIFO 读 `type`/`enter`/`space`/`up`/`down`/`ctrl-v`/`chord`（含 `ctrl+enter`、`shift+enter`）/`tap-shift`。
- `searchis-accept-seed`：在私有 XDG 目录写设置与夹具（`sample`、`quick`、`perf`、`setting`、`snippet`、`usage`）。
- `searchis-accept-probe`：用 `searchis-platform` 生产实现组装的被测进程（`app`/`send`/`caps`/`fallback`/`shortcut`）。

输出：每项一行 `PASS`/`FAIL`/`NOTE`（`NOTE` 为需要人决定的平台事实，不计失败），
末尾汇总与耗时；任一 `FAIL` 时退出码 1 并保留工作目录。
