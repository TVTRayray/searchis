# Delta Spec: app-shell

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G3。详细契约：[`contracts/32-app-shell.md`](../contracts/32-app-shell.md)，实现与 QA 必读。另负责落实 [`specs/visual-foundation.md`](visual-foundation.md) 的全部 MODIFIED 需求。
> PRD：A-17、A-18、FR-TRAY-01、FR-VIS-01/02、NFR 11.4、AC-16、AC-38、D-17、D-19、D-20；设计源：`docs/design/`、`docs/prds/file-templates-ui-theme-preview.html`。

## ADDED Requirements

### Requirement: 单进程常驻生命周期

应用必须（MUST）以单个 `searchis` 进程常驻：关闭管理窗口或检索窗口只销毁窗口，进程继续运行并响应全局快捷键、托盘与命令行；只有托盘“退出”、`searchis --quit` 或管理窗口内的退出命令结束进程；退出时释放剪贴板持有者与注入设备。

#### Scenario: 关闭管理窗口后仍可唤起

- **GIVEN** 管理窗口已打开
- **WHEN** 用户关闭管理窗口，然后执行 `searchis --toggle`
- **THEN** 进程仍在运行，检索窗口出现

### Requirement: 应用命令接线

托盘菜单、命令行与全局快捷键产生的命令（切换检索窗口、显示管理窗口、新建片段、打开设置、打开关于、退出）必须（MUST）经同一个应用命令通道在 UI 线程执行，复用应用内同一业务命令；显示管理窗口时已有窗口被激活而不是新建第二个。

#### Scenario: 托盘“新建片段”

- **GIVEN** 管理窗口未打开
- **WHEN** 用户点击托盘菜单“新建片段”
- **THEN** 管理窗口打开并进入新建文本片段表单，与应用内“新建”入口行为一致

### Requirement: 主题首帧与跟随系统

应用必须（MUST）在创建任何窗口前按已保存的主题（light、dark、system）解析出浅色“植物”或深色“暖炭”，首帧即以该主题渲染；`system` 时跟随系统外观并在系统切换时实时更新所有窗口。

#### Scenario: 跟随系统切换

- **GIVEN** 主题设置为 `system`，系统为浅色
- **WHEN** 系统外观切换为深色
- **THEN** 已打开的窗口切换为深色“暖炭”，布局、圆角、字体不变

### Requirement: 检索窗口唤起延迟

应用必须（MUST）在启动后预热检索窗口所需的主题、字体与检索服务，使非首次唤起时从收到切换命令到检索窗口首帧的时间在 release 构建、嵌套 KWin 中 p95 不超过 100 ms；首次唤起不超过 500 ms。

#### Scenario: 连续唤起

- **GIVEN** release 构建在嵌套 KWin 中运行且已完成启动
- **WHEN** 连续 20 次切换打开检索窗口
- **THEN** 记录每次延迟，首次不超过 500 ms，其余 p95 不超过 100 ms

### Requirement: Tauri 版视觉基准

在实现界面前，必须（MUST）在隔离显示环境中采集 Tauri 版浅色与深色下检索窗口、管理窗口（文本片段与文件模板选中态）、设置视图的截图，存入 `artifacts/phase11/reference/`，作为后续 slice 与 QA 的视觉对照基准。

#### Scenario: 基准截图存在

- **GIVEN** 本 slice 完成
- **WHEN** 查看 `artifacts/phase11/reference/`
- **THEN** 两套主题各至少 4 张截图，文件名注明窗口与主题

## Non-goals and Risks

- 非目标：检索窗口内容与交互（`quick-search`）；管理窗口三栏内容（`manager-window`、`snippet-editing`）；设置内容（`settings-onboarding`）。本 slice 只交付外壳、主题、窗口生命周期与空白占位视图。
- 风险与待决事项：gpui-kit 主题结构为 `non_exhaustive`，token 映射需用构造后赋值；纸张颗粒层的实现方式（平铺图像）若影响滚动性能，需记录并提出替代。
