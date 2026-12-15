# Delta Spec: quick-search

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G4。详细契约：[`contracts/33-quick-search.md`](../contracts/33-quick-search.md)，实现与 QA 必读。功能对等范围：System Spec `formatted-copy-export`（按键语义、结果行显示文件模板、autoPaste、带格式复制、计数、导出副本）、`groups-language`（快搜结果行 Q-A）、PRD FR-SCH-01～04、FR-PCK-01～03、E-15、E-16。
> PRD：A-01、A-04、FR-PCK-03（v0.5）、AC-03、AC-04、D-18、D-21。

## ADDED Requirements

### Requirement: LayerShell 检索窗口

检索窗口必须（MUST）是 wlr-layer-shell 覆盖层表面：Overlay 层、独占键盘、居中、不出现在任务栏；打开即聚焦输入框；Esc、失焦后的关闭命令或完成复制后销毁窗口；外观保持 26px 圆角、阴影、透明背景仅用于圆角。

#### Scenario: 唤起即可输入

- **GIVEN** 另一个应用的文本框持有焦点
- **WHEN** 用户触发切换检索窗口并立即输入 `ngx`
- **THEN** 检索窗口获得键盘焦点，输入框内容为 `ngx`，不丢首字符

#### Scenario: Esc 关闭并归还焦点

- **GIVEN** 检索窗口已打开
- **WHEN** 用户按 Esc
- **THEN** 检索窗口销毁，原应用重新获得焦点，使用数据不变

### Requirement: 输入法组合态保护

检索窗口在输入法组合态时必须（MUST）把 Enter、Ctrl+Enter、上下移动与数字选择交给输入法，不执行结果操作；组合提交后才恢复结果操作。

#### Scenario: 组合中按 Enter

- **GIVEN** fcitx5 + Rime 中文模式下，用户输入 `shijie` 处于组合态
- **WHEN** 用户按 Enter
- **THEN** 输入框上屏原文 `shijie`，不复制、不关闭窗口；再次按 Enter 才执行当前结果的 Enter 动作

### Requirement: 自动粘贴时序

带自动粘贴的复制必须（MUST）按以下顺序执行：写入剪贴板并确认成功 → 销毁检索窗口 → 等待焦点交还 → 通过平台注入设备发送一次 `Ctrl + V` → 使用次数原子加 1；任一步失败时不得报告粘贴成功，剪贴板写入失败时不计数。新流程不记录、不校验目标窗口（v0.5）。

#### Scenario: Ctrl+Enter 粘贴到原窗口（AC-03）

- **GIVEN** 嵌套 KWin 中目标窗口输入框持有焦点，`autoPaste=true`，片段正文为 `hello`
- **WHEN** 用户唤起检索窗口，选中该片段并按 Ctrl+Enter
- **THEN** 剪贴板为 `hello`，目标窗口输入框得到 `hello`，`usageCount` 只增加 1，检索窗口已关闭

#### Scenario: 注入不可用（AC-04）

- **GIVEN** `autoPaste=true` 但注入端口不可用
- **WHEN** 用户按 Ctrl+Enter
- **THEN** 正文写入剪贴板，不发送 `Ctrl+V`，显示环境能力提示，`usageCount` 增加 1

### Requirement: 检索窗口功能对等

除本 Delta 修改的部分外，检索窗口必须（MUST）满足 System Spec `formatted-copy-export` 的“快搜窗口按条目类型的按键语义”“快搜结果行显示文件模板”“autoPaste 设置生效”“带格式复制计数”“导出副本”，`groups-language` 的“快搜结果行 Q-A”，以及 PRD FR-SCH-01～04 的检索字段、排序、结果数量与无结果状态。

#### Scenario: 对等清单验收

- **GIVEN** contract 33 中的对等映射表
- **WHEN** Reviewer 在嵌套 KWin 验收与无界面测试中逐条核对
- **THEN** 每一条都有自动化证据或标注为 `pending_human` 的实机项

## Non-goals and Risks

- 非目标：管理窗口；新的检索算法（沿用 core 检索）；新的按键。
- 风险与待决事项：焦点交还延迟受合成器影响，默认 250 ms 需在嵌套环境与实机分别验证；真实应用（WPS、浏览器、终端）的粘贴为 `pending_human`。
