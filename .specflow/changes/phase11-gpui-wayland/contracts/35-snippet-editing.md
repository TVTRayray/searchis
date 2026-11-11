# G5b 片段编辑器、文件模板详情与对话框

## 基本信息

- Spec ID：`G5b`；SpecFlow spec：`snippet-editing`
- 关联 PRD：FR-SNP、FR-MGT（编辑）、FR-GRP（分组对话框）、FR-TPL（导入、新建、详情、打开）、FR-EXP（管理窗口导出）、E-09、E-12、AC-23
- 同时负责：`specs/groups-language.md` MODIFIED「文本片段语言与高亮」
- 前置：G5a
- 建议模型：Opus 5.5
- 允许修改范围：`crates/searchis-app/**`、`tools/acceptance/**`、根 `Cargo.toml`、`Cargo.lock`（仅限 gpui-kit tree-sitter 特性）、`artifacts/phase11/**`
- 禁止修改范围：`crates/searchis-core/**`、`crates/searchis-platform/**`、`src/`、`src-tauri/`、规划工件

## 背景与目标

交互参考：Tauri 版 `ui/CodeEditor.tsx`（换行保真逻辑）、`ui/FileTemplateDetail.tsx`、`ui/GroupDialog.tsx`、`ui/NewTemplateDialog.tsx`、`ui/SelectField.tsx` 与 `ManagerWindow.tsx` 的表单部分。

## 成功标准

- [ ] 文本片段表单：全部字段、校验错误码展示、`revision` 冲突处理、未保存离开确认、敏感片段未展示时不加载正文。
- [ ] 编辑器：gpui-kit `EditorState`（代码编辑模式）按语言切换高亮；`ini`/`plain` 纯文本；换行与空白按字节保真（原型 `editor-check` 的 7 组样例纳入测试）；中文输入法、撤销/重做、粘贴、Tab 正常；100 KB 正文可编辑。
- [ ] 文件模板详情：元数据表单、文件信息卡片、打开、打开方式（列出 `.desktop` 候选并记忆）、导出、带格式复制、放入回收站；标题与文件名双向联动与 ` (2)` 后缀。
- [ ] 导入：系统文件选择（gpui `prompt_for_paths`，经 xdg-desktop-portal）、多文件、拖入导入（gpui 外部路径拖放）；新建空白 md/xlsx 对话框。
- [ ] 对话框：分组新建/重命名/删除预览、删除与清空确认、Key 冲突选择、敏感导出确认；焦点循环、Esc 取消、单一主按钮。
- [ ] 对等映射表全部有证据。

## 对等映射表

| 来源 | 条目 | 验证方式 |
|---|---|---|
| groups-language | 文本片段语言与高亮（v0.5 修改）、分组树管理（对话框部分）、Schema v4 语义（只调用 core） | UI 测试 + 字节往返测试 |
| file-templates | 导入与新建文件模板、文件模板详情与外部打开、标题文件名联动 | UI 测试 + 嵌套 KWin（打开动作用替身） |
| formatted-copy-export | 管理窗口“导出”“带格式复制”按钮 | 嵌套 KWin 读回 |
| PRD | FR-SNP 字段与校验、E-09 revision、E-12 磁盘满保留表单 | UI 测试 |

## 安全与隐私

- 正文、文件名不进入日志；外部打开以参数数组启动。

## 测试点

- UI/单元：表单校验、revision 冲突、换行字节往返、语言切换高亮、标题文件名联动、对话框焦点循环。
- 集成（嵌套 KWin）：导入（portal 在嵌套环境不可用时以替身或直接路径输入验证）、拖入导入、导出与带格式复制。
- 手动（`pending_human`）：KDE 文件选择对话框、WPS/LibreOffice 打开方式、实机中文输入、浅/深截图。
