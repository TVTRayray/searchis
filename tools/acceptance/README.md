# Searchis 嵌套 KWin 验收

```bash
tools/acceptance/run.sh            # main + kglobalaccel 会话（约 15 秒）
tools/acceptance/run.sh --ime      # 另加 fcitx5/Rime 预热场景（约 25 秒）
tools/acceptance/run.sh --only main|ime|kglobalaccel|app|quick|manager|editing|settings|settingskga|onboarding|packaging|mperf|mshots|eshots|sshots|perf|shots [--no-build] [--keep-tmp]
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
| manager | `--no-global-shortcuts` | G5a 管理窗口（真实 `searchis` release）：左栏视图（全部/固定/最近/分组/未分组/标签/回收站）、类型筛选、管理检索（含敏感片段正文命中）、键盘（上下、Ctrl+F/N/T/[ ]/1～4/R、Delete、Ctrl+Shift+Delete、Alt+O、Esc、Ctrl+/）、回收站生命周期（移入、恢复、确认后彻底删除、确认后清空）、新建表单焦点、检索窗口 Ctrl+E 跳转、探针与日志无正文/分组名 |
| editing | `--no-global-shortcuts`（上限 300 s） | G5b 片段编辑（真实 `searchis` release）：bash 高亮与 ini 纯文本（AC-23）、原型 editor-check 6 组非空换行样例在编辑器中逐字节一致且原样保存、CRLF 复制读回、Enter/Tab 焦点顺序、编辑器输入 / Ctrl+Z / Tab 缩进 / Ctrl+V、Esc 后 Tab 移出编辑器、未保存离开确认（保留 / 放弃）、REVISION_CONFLICT 保留表单与数据库、新建（校验失败 / KEY_CONFLICT / 成功）、敏感正文未展示不载入、100 KB 上限、语言下拉切换、文件模板（Ctrl+O 与打开方式经替身启动、按扩展名记忆、导出、带格式复制读回、改标题重名加 ` (2)`）、FileChooser 门户替身导入与取消、GTK 4 拖放源拖入导入、新建空白 md/xlsx（Key 冲突）、分组新建 / 重名 / 焦点循环 / Esc / 删除预览与 ` (2)` / F2 重命名 |
| settings | `--no-global-shortcuts`（上限 300 s） | G6 设置视图（真实 `searchis` release，FileChooser / `xdg-open` 替身）：托盘命令（`--about` / `--settings`）定位分节、Esc 返回、快捷键速查对话框（7 组）、全局快捷键更换与非法值保留原值、开机启动（私有 `XDG_CONFIG_HOME/autostart` 的真实条目与回填）、自动粘贴、三个主题展示名与即时生效、导出目录（门户目录选择、非目录被拒、恢复默认、键入路径）、模板目录经 `xdg-open` 打开、最大结果数（下一次检索窗口按 50 条、重启后仍为 50）、回收站自动清理；备份：敏感确认与取消、保存对话框（门户 SaveFile 替身）、导出进度期间界面持续渲染（4×19 MB 模板）、zip 结构、重置确认与取消、无效备份被拒、Key 冲突选择（取消丢弃暂存 / 覆盖后一个事务提交）、AC-36 往返（逐条指纹与模板字节一致）、探针与日志无正文 / Key / 文件名 |
| settingskga | 保留全局快捷键（上限 180 s） | G6 设置视图对真实 KGlobalAccel：更换为 Ctrl+Alt+K 后按键送达、与另一组件冲突得 `SHORTCUT_CONFLICT` 且旧快捷键仍生效、KGlobalAccel 记录只写私有 `XDG_CONFIG_HOME` |
| onboarding | `--no-global-shortcuts`（上限 240 s） | G6 首次向导（真实 `searchis` release，全新私有数据目录）：未完成时默认入口显示向导、6 步、每步写 `step:N`、非法快捷键保留原值、环境检查的实测值与同会话独立测量一致（发行版 / 会话 / 托盘 / KGlobalAccel / fake_input）、创建首条片段、检索演练（错误与正确 Key）、SIGKILL 后回到上次步骤、完成与跳过才写完成时间、重启后不再出现 |
| packaging | `--no-global-shortcuts` | G7 发布打包：`packaging/install.sh` 安装到临时前缀（私有 XDG 目录），`.desktop` 的 Exec 为安装路径且声明 `X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`、图标与自启动条目；从安装路径启动的可执行文件 fake_input 检测为可用；已安装的 release `searchis` 启动后完成平台启动并经 `--quit` 退出 |
| sshots | `--no-global-shortcuts`（仅 `--only sshots`，上限 240 s） | G6 浅/深截图：向导六步、设置各分节、快捷键速查对话框，`SHOTS_DIR` 指定输出目录 |
| eshots | `--no-global-shortcuts`（仅 `--only eshots`） | 右栏浅/深截图（bash 片段表单、敏感遮挡、文件模板详情、新建分组对话框），`SHOTS_DIR` 指定输出目录 |
| mperf | `--no-global-shortcuts`（仅 `--only mperf`，上限 300 s） | NFR-PERF-02 管理列表：10,000 条（约 2 KB 正文）+ 100 个分组，逐键筛选 p50/p95/p99、虚拟列表只渲染可见行、200 次选择移动、常驻内存 |
| mshots | `--no-global-shortcuts`（仅 `--only mshots`） | 管理窗口浅/深截图（敏感片段、文件模板、文本片段选中），`SHOTS_DIR` 指定输出目录 |
| perf | `--no-global-shortcuts`（上限 420 s） | NFR-PERF-01（切换 → 键盘焦点）与 NFR-PERF-06（1 MB md / 5,000 单元格 xlsx 带格式复制），各 100 个样本，输出 p50/p95/p99 |
| shots | `--no-global-shortcuts`（仅 `--only shots`） | 检索窗口浅/深截图（spectacle 经 KWin ScreenShot2），`SHOTS_DIR` 指定输出目录 |

`--ime` 时 ime 会话还会用真实 `searchis` 验证检索窗口在 Rime 组字中按 Enter 不触发结果动作、上屏后再按 Enter 才复制。

测试二进制（`cargo build -p searchis-acceptance`，不进入发布产物）：

- `searchis-accept-driver`：常驻 fake_input 键盘与指针，从 FIFO 读 `type`（含 `-`、`.`）/`enter`/`space`/`up`/`down`/`ctrl-v`/`chord`（含 `ctrl+enter`、`shift+enter`、`ctrl+slash`、`ctrl+rbracket`、`ctrl+shift+delete`、`ctrl+end`）/`delete`/`f1`/`f2`/`home`/`end`/`tap-shift`/`pointer <x> <y>`/`click <x> <y>`/`pointer-drag <x1> <y1> <x2> <y2>`；`type` 还支持大写字母、`+`、`_`、`/`（经 Shift）。
- `searchis-accept-seed`：在私有 XDG 目录写设置与夹具（`sample`、`quick`、`perf`、`manager`、`manager-perf`、`editing`、`setting`、`snippet`、`usage`），以及 G6 的 `many <n>`（批量文本片段）、`nested-groups`、`trash <key>`、`show-settings`（只打印设置值），以及 `bump <key>`（应用外修改，制造 revision 冲突）、`dump <key>`（只打印 revision、字节数与 FNV 哈希）、`groups`（分组层级与 ` (2)` 后缀）。
- `searchis-accept-portal`：私有总线上的 `org.freedesktop.portal.Desktop` 替身——Settings（外观）与 FileChooser `OpenFile`（`PORTAL_PICK_LIST` 文件中的路径即“用户所选”，`directory=true` 时作为目录返回，空文件表示取消）与 `SaveFile`（`PORTAL_SAVE_LIST` 第一行即“用户所选保存路径”，空文件表示取消）。
- `backup-fingerprint.py`：AC-36 辅助，读 zip 备份，逐条输出（Key + 用户可见字段哈希）与模板文件字节哈希，不含正文。
- `drag-source.py` / `place-windows.js`：嵌套会话里的 GTK 4 拖放源与 KWin 摆放脚本（拖入导入场景）。
- `searchis-accept-probe`：用 `searchis-platform` 生产实现组装的被测进程（`app`/`send`/`caps`/`fallback`/`shortcut`/`hold-shortcut <组合键>`，后者以另一个组件占用全局快捷键）。

输出：每项一行 `PASS`/`FAIL`/`NOTE`（`NOTE` 为需要人决定的平台事实，不计失败），
末尾汇总与耗时；任一 `FAIL` 时退出码 1 并保留工作目录。

`run.sh` removes its `searchis-accept.*` work dir on exit (also after failures and Ctrl-C/TERM); pass `--keep-tmp`
(alias `--keep`) to keep it. A session whose kwin dies from a signal or records no PASS/FAIL is a FAIL. If `/tmp` is
short on space, point `TMPDIR` at a directory under `/dev/shm` (a `/home` TMPDIR crashes the nested kwin).
