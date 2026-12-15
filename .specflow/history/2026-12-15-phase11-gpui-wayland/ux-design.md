# UX Design: phase11-gpui-wayland

> 产品设计工件。本 change 为实现载体迁移：设计宪章、token 取值、布局与交互均不变，目标是“看起来、用起来与现版本一致”，差异只来自平台（Wayland）与已批准的 v0.5 修订。

## Design Impact

- 档位：`visual`
- 关联宪章条目：`docs/design/design-charter.md` 全部原则；`docs/design/design-tokens.md` 颜色、形状、字体、动效 token；`docs/design/visual-qa-checklist.md`；System Spec `visual-foundation`。

## 视觉意图

- 本次变更要达成的视觉/体验目标（一句话）：在 gpui-kit 上逐项还原浅色“植物”、深色“暖炭”两套不透明主题与现有三栏布局，使用户感知不到运行时更换，只感到唤起更快。
- 与现状的差异：
  - 检索窗口由普通透明窗口改为 Wayland 覆盖层（layer-shell），位置居中、无任务栏项，外观（26px 圆角、阴影、结果行 Q-A、底栏）不变。
  - 不再有 KDE 全局菜单；托盘菜单提供显示检索窗口、显示管理窗口、新建片段、设置、关于、退出。
  - 文本编辑区由 CodeMirror 改为 gpui-kit 代码编辑器：语法高亮色仍取语法高亮 token；`ini` 无 tree-sitter 语法，按纯文本显示。
  - 图标沿用 lucide 图标集（gpui-kit 自带），描边 1.5。
  - 减少动态效果改为读取 KDE 的动画速度设置（为 0 时关闭非必要动画）。

## 受影响表面

- 窗口/组件/状态列表：检索窗口（输入框、结果行、徽标、高亮、底栏、无结果、错误提示）；管理窗口（左栏：全部/置顶/最近使用、分组树、标签、回收站、底部三按钮；中栏：类型筛选、列表行；右栏：文本片段编辑表单与编辑器、文件模板详情卡片）；设置视图 S1（八个分节）；首次使用向导六步；快捷键速查；分组、新建模板、确认、冲突、敏感确认等对话框；托盘菜单。
- 是否动 tokens：否。token 取值以 `docs/design/design-tokens.md` 为唯一来源，只改变落地方式。

## Before / After

- 参考 mockup 路径 / 截图路径：`docs/prds/file-templates-ui-theme-preview.html`（定版预览，浅色与深色两段）；`docs/design/design-tokens.md`；Before 基准截图由 `app-shell` 在实现前于隔离显示环境中采集 Tauri 版界面，保存到 `artifacts/phase11/reference/`，供后续 slice 与 QA 对照。
- 关键状态是否覆盖：是。loading（扫描、导入导出进度）、empty（无结果、空分组、空回收站）、error（数据库错误页、平台能力不可用提示、剪贴板失败）、选中与悬停、敏感正文遮挡，在各 slice 的 contract 测试点中逐项列出。

## 与宪章的符合性

- 不透明表面、无玻璃：管理窗口与对话框不透明；检索窗口仅为圆角使用透明背景，不使用模糊或背景效果协议。
- 语义 token：组件只引用语义 token，不新增硬编码颜色；对比度沿用已复核数值（深色主按钮 4.57 比 1 等）。
- 每个界面最多一个主按钮；输入框填充底、无边框、焦点时 2px 强调色光环带偏移。
- 动效：检索窗口选中与悬停过渡不超过 150 ms、弹出不超过 200 ms；管理窗口悬停不超过 300 ms ease-out；列表不做卡片上浮。
- 键盘可达与输入法组合态保护保持现状。
- 无需人审批的违反项：无。

## 验收提示（给 QA）

- 本变更在 visual-qa-checklist.md 中应重点检查的条目：两套主题的颜色 token 对照、圆角层级（窗口 26、卡片与代码块 18、列表行 14、胶囊控件）、字体（标题 Playfair Display 仅 18px 以上且中文不斜体、正文 Source Sans 3、等宽 JetBrains Mono）、焦点光环、主按钮数量、纸张颗粒层不拦截输入、检索窗口圆角与阴影、减少动态效果。
- 视觉对照以 Before 基准截图与定版预览为准；实机浅/深截图为 `pending_human`。
