# Delta Spec: manager-window

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G5a。详细契约：[`contracts/34-manager-window.md`](../contracts/34-manager-window.md)，实现与 QA 必读。功能对等范围：System Spec `groups-language`（分组树管理、左栏结构、类型筛选与列表行、分组名隐私）、`file-templates`（回收站生命周期、模板目录扫描入口）、`visual-foundation`（左栏底部按钮）、PRD FR-MGT、FR-TRS、E-09、E-10。

## ADDED Requirements

### Requirement: 管理窗口三栏骨架

管理窗口必须（MUST）以 gpui-kit 实现三栏布局：左栏（全部、置顶、最近使用；分组树含折叠、新建、未分组、计数；标签区可折叠；回收站；底部快捷键速查、主题切换、设置三按钮），中栏（类型筛选 全部/文本/文件，列表行含类型图标、标题、Key、语言或扩展名徽标，空状态），右栏（选中条目的详情占位，由 `snippet-editing` 填充）。布局与尺寸以 Tauri 版基准截图与定版预览为准。

#### Scenario: 分组筛选

- **GIVEN** 存在两层分组 `运维/nginx` 且其中有 2 个条目
- **WHEN** 用户在左栏点击 `nginx`
- **THEN** 中栏只列出这 2 个条目，分组计数显示 2

### Requirement: 回收站视图

回收站视图必须（MUST）列出软删除条目，支持恢复、彻底删除与清空（含二次确认），Key 冲突时拒绝恢复且两条记录不变；文件模板的文件随状态移动，删除失败显示 `TRASH_PURGE_FAILED`。

#### Scenario: 恢复冲突

- **GIVEN** 回收站中的 `hello` 与正常列表中的新 `hello` Key 冲突
- **WHEN** 用户恢复回收站中的 `hello`
- **THEN** 显示 `KEY_CONFLICT`，两条记录都不变

### Requirement: 管理窗口键盘操作

管理窗口的核心操作（搜索框聚焦、列表上下移动、打开详情、新建、删除到回收站、切换视图、打开快捷键速查）必须（MUST）可只用键盘完成，快捷键与 Tauri 版快捷键速查列出的一致，并处理输入法组合态。

#### Scenario: 键盘新建

- **GIVEN** 管理窗口获得焦点
- **WHEN** 用户按新建快捷键
- **THEN** 右栏进入新建文本片段表单，焦点在第一个输入框

### Requirement: 敏感正文遮挡

列表行、详情占位与无障碍标签中不得（MUST NOT）出现敏感片段正文或查询词。

#### Scenario: 敏感片段列表行

- **GIVEN** 片段 `pw` 标记为敏感
- **WHEN** 它出现在列表中并被屏幕阅读器读取
- **THEN** 行内只显示标题与 Key，无障碍名称不含正文

## Non-goals and Risks

- 非目标：编辑表单与编辑器、文件模板详情、对话框内容（`snippet-editing`）；设置视图（`settings-onboarding`）。
- 风险与待决事项：10,000 条数据时列表滚动性能需用 gpui-kit 虚拟列表，并复测 NFR-PERF-02。
