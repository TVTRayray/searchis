# Delta Spec: groups-language

> Change: `phase11-gpui-wayland`
> Status: `draft`
> 既有 domain 修改，由 `snippet-editing`（G5b）落实。契约：[`contracts/35-snippet-editing.md`](../contracts/35-snippet-editing.md)。
> 原因：编辑器由 CodeMirror 6 改为 gpui-kit 代码编辑器（A-18、D-19）。原型已验证 7 组换行样例按字节往返、bash/sql/yaml/json/toml 有 tree-sitter 高亮、ini 无语法。

## MODIFIED Requirements

### Requirement: 文本片段语言与高亮

文本片段必须（MUST）支持 `language ∈ {plain, bash, sql, yaml, json, toml, ini}`，未知值以 `VALIDATION_FAILED` 拒绝；编辑区为 gpui-kit 代码编辑器，`bash`、`sql`、`yaml`、`json`、`toml` 按 tree-sitter 高亮并使用语法高亮 token，`ini` 与 `plain` 按纯文本显示；中文输入法、撤销与重做、粘贴、Tab 行为正常；编辑器保持换行符与空白按字节不变；语言只影响显示，复制/粘贴结果与正文逐字节一致；敏感片段未展示时编辑器不加载正文。

#### Scenario: 语言标记与高亮（AC-23）

- **GIVEN** 文本片段 `ngxr` 的语言为 `bash`
- **WHEN** 用户在管理窗口打开它，并在快搜窗口搜索 `ngxr`
- **THEN** 编辑区按 bash 高亮；两处列表均显示 `BASH` 徽标；复制结果与正文逐字节一致

#### Scenario: ini 按纯文本显示

- **GIVEN** 文本片段语言为 `ini`
- **WHEN** 用户在管理窗口打开它
- **THEN** 编辑区以纯文本显示，列表显示 `INI` 徽标，保存后正文字节不变
