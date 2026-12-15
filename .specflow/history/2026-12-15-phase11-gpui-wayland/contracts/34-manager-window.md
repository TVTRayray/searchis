# G5a 管理窗口骨架：左栏、筛选、列表与回收站

## 基本信息

- Spec ID：`G5a`；SpecFlow spec：`manager-window`
- 关联 PRD：FR-MGT、FR-TRS、FR-GRP（左栏与分组树）、E-09、E-10、NFR-PERF-02
- 前置：G4
- 建议模型：Sonnet 5.5
- 允许修改范围：`crates/searchis-app/**`、`tools/acceptance/**`、`artifacts/phase11/**`
- 禁止修改范围：`crates/searchis-core/**`、`crates/searchis-platform/**`、`src/`、`src-tauri/`、规划工件

## 背景与目标

以 Tauri 版 `src/components/ManagerWindow.tsx`、`ui/GroupTree.tsx`、`ui/PlusMenu.tsx`、`ui/FileTypeIcon.tsx` 为交互参考，实现管理窗口的导航与浏览部分；右栏编辑留给 G5b。

## 成功标准

- [ ] 左栏：全部、置顶、最近使用；分组树（最多 3 层、折叠、新建入口、未分组、计数）；标签区可折叠；回收站；底部三按钮（复用 G3）。
- [ ] 中栏：搜索框、类型筛选（全部/文本/文件）、列表行（类型图标、标题、Key、语言或扩展名徽标）、空状态；10,000 条时使用虚拟列表。
- [ ] 回收站视图：列表、恢复、彻底删除、清空（确认对话框可先用 gpui-kit 标准确认，G5b 统一样式）、Key 冲突拒绝恢复。
- [ ] 键盘：与 Tauri 版快捷键速查一致的管理窗口快捷键；输入法组合态守卫。
- [ ] 敏感遮挡：列表与无障碍名称无正文。
- [ ] 对等映射表全部有证据。

## 对等映射表

| 来源 | 条目 | 验证方式 |
|---|---|---|
| groups-language | 左栏结构、分组树管理（显示与选择部分）、类型筛选与列表行、分组名隐私 | UI 测试 + 截图对照 |
| file-templates | 文件模板回收站生命周期（界面部分）、模板目录扫描（“重新扫描”入口） | UI 测试 + core 测试 |
| visual-foundation | HeaderBar 按钮迁移到左栏底部 | UI 测试 |
| PRD | FR-MGT 列表与筛选、FR-TRS、E-10 | UI 测试 |

## 测试点

- 单元/UI：分组筛选、类型筛选、回收站恢复冲突、键盘导航、敏感行无正文。
- 性能：10,000 条片段 + 100 个分组的列表滚动与筛选，复测 NFR-PERF-02 并记录。
- 手动（`pending_human`）：实机浅/深截图与基准对照。
