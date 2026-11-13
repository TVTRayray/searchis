# Searchis

Arch Linux + KDE Plasma 6 **Wayland** 上的本机文本片段与文件模板检索、复制、自动粘贴与导出工具。
Rust + gpui-kit，数据保存在本机（SQLite + SQLCipher），不提供账户、云同步或自动更新。
需求见 `docs/prds/prd.md`，项目规则见 `.agent/AGENT.md`。

## 构建与测试

只需要 Rust 工具链（无 Node）：

```bash
cargo build --release                # 产出 target/release/searchis
cargo test --workspace               # core / platform / app
```

## 运行

```bash
target/release/searchis              # 常驻进程，打开管理窗口
target/release/searchis --background # 只常驻（开机启动用）
target/release/searchis --toggle     # 向运行中的实例发命令；更多选项见 --help
```

默认全局快捷键 `Alt+O`（KGlobalAccel，可在设置中修改）。

## 安装并授权 fake_input

自动粘贴通过 KWin `org_kde_kwin_fake_input` 发送固定 `Ctrl+V`。KWin 按可执行文件路径授权，
所以 `.desktop` 的 `Exec=` 必须是实际运行的绝对路径。用安装脚本（会按 `--prefix` 改写 `Exec`）：

```bash
packaging/install.sh --prefix ~/.local                # ~/.local/bin/searchis + ~/.local/share/applications/io.searchis.desktop + 图标
packaging/install.sh --prefix ~/.local --autostart    # 另装 XDG Autostart 条目
~/.local/bin/searchis
```

仍提示自动粘贴不可用时，注销再登录。未授权或接口不可用时只复制，不会报告粘贴成功。

## 发布目录

```bash
packaging/release.sh                 # dist/searchis-<版本>/
```

内容：strip 后的 `searchis`、`SHA256SUMS`、`DEPENDENCIES.txt`（运行依赖）、`RUN.txt`（启动说明）、
`.desktop`、Autostart 模板、图标与 `install.sh`。不提供 PKGBUILD、安装包或自动更新。

## 隔离验收

系统集成验收只在私有 D-Bus + 嵌套无头 `kwin_wayland --virtual` 中运行（独立的 `XDG_CONFIG_HOME`、
`XDG_DATA_HOME` 与 Wayland socket），不会触碰当前桌面会话：

```bash
tools/acceptance/run.sh                    # 默认场景
tools/acceptance/run.sh --only packaging   # 安装到临时前缀并检测 fake_input
```

场景列表与选项见 `tools/acceptance/README.md`。
