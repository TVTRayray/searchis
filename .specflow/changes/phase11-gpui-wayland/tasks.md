# Tasks: phase11-gpui-wayland

> 串行执行：app-architecture → wayland-platform → app-shell → quick-search → manager-window → snippet-editing → settings-onboarding → tauri-retirement。
> 每个 spec 的允许修改路径由任务包 `allowed_paths` 给出（来自 contracts 的“允许修改范围”）；更细的“仅限”约束以 `contracts/30～37-*.md` 为准。
> 交互参考：迁移完成前的 Tauri 版 `src/`、`src-tauri/`、`e2e/`；原型参考：`spike/gpui-wayland/`、`docs/gpui-migration/01-spike-report.md`。
> Implementer 完成后勾选本 spec 条目；“实机”条目由人在归档审批前完成，Implementer/Reviewer 不勾选。

## app-architecture: G1 Cargo workspace 与 searchis-core 抽取

- [x] 1.1 根 workspace：`crates/searchis-core`、`searchis-platform`（占位）、`searchis-app`（占位）；`[workspace.dependencies]` 锁定 `gpui-kit = "=0.9.1"`
- [x] 1.2 业务模块迁入 core（`git mv`），平台能力抽为 `ports`；`platform/files.rs` 纯函数迁入 core
- [x] 1.3 `src-tauri` 改为依赖 core，保留 Tauri/X11 适配实现端口；行为不变
- [x] 1.4 路径解析一致性测试；Tauri 版数据夹具打开一致性测试
- [x] 1.5 处理 rsproxy 缺 gpui-fast 0.1.14 的 `test-support` 解析问题（项目级 `.cargo/config.toml` 或记录替代方案）
- [x] 1.6 `cargo test -p searchis-core`、`cd src-tauri && cargo test` 通过；记录迁移前后测试数量；`cargo tree` 证明 core 无 UI/平台依赖

## wayland-platform: G2 KDE Wayland 平台适配层与隔离验收

- [x] 2.1 `paster`：常驻 fake_input、非按键预热、固定 Ctrl+V、可用性与授权检测
- [x] 2.2 `clipboard`：ext-data-control 持有者，`TextClipboard`/`FormatClipboard`，MIME 补全规则
- [x] 2.3 `kglobalaccel`（zbus，组件名与动作 ID 沿用）、`tray`（ksni，FR-TRAY-01）、`ipc`（单实例与命令）
- [x] 2.4 `files`（xdg-open、desktop 启动）、`autostart`、`capability` 检测
- [x] 2.5 平台事件/应用命令通道
- [x] 2.6 `tools/acceptance/`：run.sh、常驻键盘驱动、可选输入法场景（只读复制 fcitx5/Rime 数据）、PASS/FAIL 汇总
- [x] 2.7 单元测试 + 隔离验收场景全部通过
- [ ] 2.8 实机：真实会话托盘显示与菜单、`Alt+O` 信号送达、粘贴到真实应用

## app-shell: G3 gpui-kit 应用外壳、主题与常驻生命周期

- [x] 3.1 在隔离显示环境采集 Tauri 版浅/深基准截图到 `artifacts/phase11/reference/`
- [x] 3.2 `searchis` 二进制：命令行、IPC 转发、启动顺序、常驻生命周期、数据库错误页
- [x] 3.3 应用命令通道接入托盘/IPC/快捷键；管理窗口激活而非重复创建
- [x] 3.4 主题模块（token 映射 + 一致性测试）、跟随系统、首帧主题、减少动效
- [x] 3.5 字体随包注册、纸张颗粒层、通用样式组件
- [x] 3.6 管理窗口与检索窗口占位视图（LayerShell 覆盖层）
- [x] 3.7 唤起延迟测量（release、嵌套 KWin，首次 ≤ 500 ms、p95 ≤ 100 ms）
- [x] 3.8 `visual-foundation` Delta 机械检查与 token 测试
- [ ] 3.9 实机：浅/深截图与基准对照、真实托盘菜单、真实 GPU 下内存与延迟

## quick-search: G4 LayerShell 检索窗口与复制/自动粘贴

- [x] 4.1 检索窗口视图：输入、结果行 Q-A、徽标与图标、高亮、底栏、无结果与错误状态
- [x] 4.2 按键语义（文本片段 / 文件模板）与 autoPaste 设置；输入法组合态守卫
- [x] 4.3 core 新增粘贴编排（端口 `PasteInjector`）与测试；旧路径不变
- [x] 4.4 带格式复制、导出、打开接线
- [x] 4.5 嵌套 KWin 场景：AC-03、AC-04、AC-35、三类带格式复制读回、首字符不丢、Esc 归还焦点、输入法组合态
- [x] 4.6 性能：NFR-PERF-01、NFR-PERF-06 p95 记录
- [ ] 4.7 实机：真实 `Alt+O`、粘贴到 WPS/浏览器/终端、真实 fcitx5 输入

## manager-window: G5a 管理窗口骨架：左栏、筛选、列表与回收站

- [x] 5.1 左栏：全部/置顶/最近使用、分组树、标签区、回收站入口、底部按钮
- [x] 5.2 中栏：搜索、类型筛选、虚拟列表行、空状态
- [x] 5.3 回收站视图：恢复、彻底删除、清空、冲突处理
- [x] 5.4 键盘操作与输入法守卫；敏感遮挡
- [x] 5.5 UI 测试与对等映射证据；10,000 条性能复测
- [ ] 5.6 实机：浅/深截图与基准对照

## snippet-editing: G5b 片段编辑器、文件模板详情与对话框

- [x] 6.1 文本片段表单：字段、校验、revision 冲突、未保存确认、敏感正文延迟加载
- [x] 6.2 编辑器：语言高亮、ini/plain 纯文本、换行字节保真（含原型 7 组样例）、IME/撤销/粘贴/Tab、100 KB
- [x] 6.3 文件模板详情：打开、打开方式、导出、带格式复制、回收站、标题文件名联动
- [x] 6.4 导入：portal 文件选择、多文件、拖入；新建空白 md/xlsx
- [x] 6.5 对话框：分组、确认、Key 冲突、敏感导出
- [x] 6.6 UI 测试与嵌套 KWin 场景；对等映射证据
- [ ] 6.7 实机：KDE 文件对话框、打开方式列出 WPS/LibreOffice、实机中文输入、浅/深截图

## settings-onboarding: G6 设置视图、备份恢复、快捷键速查与首次向导

- [x] 7.1 设置视图 S1 八个分节与全部设置项
- [x] 7.2 文件与导出、备份导入导出（进度、确认、冲突）、重置
- [x] 7.3 关于分节与托盘命令定位
- [x] 7.4 快捷键速查
- [x] 7.5 6 步向导（Wayland 环境检查、续接）
- [x] 7.6 UI 测试与 AC-36 往返；对等映射证据
- [ ] 7.7 实机：KDE 目录/文件对话框、真实开机启动、浅/深截图

## tauri-retirement: G7 下线 Tauri/Node 工具链与发布打包

- [x] 8.1 删除 `src/`、`src-tauri/`、`e2e/`、Node 配置、`spike/`、`.specflow/bin/e2e-isolated.sh`；清理 core 兼容代码
- [x] 8.2 `packaging/`：`.desktop`（fake_input 授权）、Autostart 模板、`release.sh`（strip、SHA-256、依赖列表）
- [x] 8.3 README 与命令一致性；在 result 中给出 `config.yaml`/宪法/`CLAUDE.md` 的命令更新差异
- [x] 8.4 干净克隆构建、全部测试、嵌套 KWin 安装后能力检测
- [ ] 8.5 实机：按 README 安装并验证 `Alt+O`、托盘、自动粘贴

## Completion Notes

仅记录可复现证据的链接或路径；QA 结论写入 `reviews/`；实机结果写入 `test_report.md`。
