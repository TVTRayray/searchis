# Delta Spec: snippet-editing

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G5b。详细契约：[`contracts/35-snippet-editing.md`](../contracts/35-snippet-editing.md)，实现与 QA 必读。另负责落实 [`specs/groups-language.md`](groups-language.md) 的 MODIFIED 需求。功能对等范围：System Spec `file-templates`（导入与新建、详情与外部打开、标题与文件名联动）、`formatted-copy-export`（管理窗口“导出”“带格式复制”按钮）、`groups-language`（分组对话框校验）、PRD FR-SNP、FR-MGT、E-09、E-12。

## ADDED Requirements

### Requirement: 文本片段编辑表单

右栏必须（MUST）提供文本片段新建与编辑表单（标题、Key、别名、标签、分组、语言、置顶、敏感、正文），保存时校验并显示 PRD 错误码；以 `revision` 处理并发修改并提示；未保存离开时确认；敏感片段未展示时编辑器不加载正文。

#### Scenario: revision 冲突

- **GIVEN** 同一片段在另一处已被保存
- **WHEN** 用户在当前表单保存旧版本
- **THEN** 显示 `REVISION_CONFLICT`，当前表单内容保留，数据库不被覆盖

### Requirement: 正文按字节保真

编辑器必须（MUST）保持正文换行符（`\r\n`、`\r`、`\n`）、制表符与尾随空白按字节不变；保存、复制与粘贴结果与原正文逐字节一致。

#### Scenario: CRLF 往返

- **GIVEN** 片段正文为 `SELECT 1;\r\nSELECT 2;\r\n`
- **WHEN** 用户打开片段、不修改并保存，然后在检索窗口复制它
- **THEN** 数据库与剪贴板中的字节与原正文完全一致

### Requirement: 文件模板详情与导入界面

文件模板详情必须（MUST）显示元数据表单与文件信息卡片，提供“打开”“打开方式…”“导出”“带格式复制”“放入回收站”；导入支持系统文件选择对话框（xdg-desktop-portal）与拖入文件；新建空白 md/xlsx；标题与文件名双向联动，重名加 ` (2)`。

#### Scenario: 拖入导入

- **GIVEN** 管理窗口打开且当前分组为 `报表`
- **WHEN** 用户把一个 `周报.xlsx` 拖入窗口
- **THEN** 文件复制到对应分组目录，列表出现该模板，Key 自动生成并标记“自动导入”

### Requirement: 对话框

分组新建/重命名/删除预览、新建文件模板、删除与清空确认、Key 冲突选择、敏感导出确认必须（MUST）以 gpui-kit 对话框实现，焦点在对话框内循环，Esc 取消，确认按钮为唯一主按钮。

#### Scenario: 删除非空分组

- **GIVEN** 分组 `运维` 内有 3 个条目与 1 个子分组
- **WHEN** 用户删除 `运维`
- **THEN** 对话框预览上移结果与同名 ` (2)` 后缀，确认后在单事务中完成

## Non-goals and Risks

- 非目标：内置富文本或 Markdown 渲染与文件预览；新的语言。
- 风险与待决事项：gpui-kit 编辑器在 100 KB 正文与 IME 下的表现需测；`ini` 无 tree-sitter 语法，按纯文本显示（已在 groups-language Delta 中写明）。
