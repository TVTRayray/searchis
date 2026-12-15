# G6 设置视图、备份恢复、快捷键速查与首次向导

## 基本信息

- Spec ID：`G6`；SpecFlow spec：`settings-onboarding`
- 关联 PRD：FR-SET、FR-DAT-01～03、FR-ONB-01～03（v0.5）、A-04、A-13、AC-15、AC-36、AC-37
- 同时负责：`specs/settings-backup.md` MODIFIED「关于并入设置」
- 前置：G5b
- 建议模型：Sonnet 5.5
- 允许修改范围：`crates/searchis-app/**`、`tools/acceptance/**`、`artifacts/phase11/**`
- 禁止修改范围：`crates/searchis-core/**`、`crates/searchis-platform/**`、`src/`、`src-tauri/`、规划工件

## 背景与目标

交互参考：Tauri 版 `SettingsView.tsx`、`KeyboardShortcutsModal.tsx`、`App.tsx` 中的向导流程。

## 成功标准

- [ ] 设置视图 S1 八个分节，全部设置项（全局快捷键、开机启动、自动粘贴、主题、最大结果数、回收站自动清理、导出目录）读写并即时生效；主题展示名“浅色 植物 / 深色 暖炭 / 跟随系统”。
- [ ] 文件与导出：导出目录选择（portal）、恢复默认、校验；模板目录只读路径与打开；明文说明。
- [ ] 备份与重置：zip 导出（敏感确认、估算大小、进度）、导入（校验、预览、冲突选择、进度、失败回滚提示）、重置示例数据确认；界面不冻结（耗时操作在后台执行）。
- [ ] 关于分节；托盘“关于”与“设置”命令定位到对应分节。
- [ ] 快捷键速查对话框按类型分组，内容与实际绑定一致。
- [ ] 6 步向导（Wayland 环境检查显示平台层实际检测值，含 fake_input 授权与托盘可用性）；完成状态写入规则与断点续接。
- [ ] 对等映射表全部有证据。

## 对等映射表

| 来源 | 条目 | 验证方式 |
|---|---|---|
| settings-backup | 设置视图 S1、文件与导出设置、关于并入设置（v0.5）、zip 备份导出、zip 备份导入与校验、重置示例数据清理模板、备份日志隐私 | UI 测试 + core 测试 + 嵌套 KWin |
| visual-foundation | 主题展示名 | UI 测试 |
| PRD | FR-ONB-01～03、AC-15、AC-36、AC-37 | UI 测试 + 嵌套 KWin |

## 测试点

- UI/单元：每个设置项读写与回填、快捷键更换失败保留原值、向导步骤与续接、速查内容与绑定一致。
- 集成（嵌套 KWin）：AC-36 往返（导出 → 重置 → 导入，哈希一致）、托盘命令定位分节（以 IPC 命令触发）。
- 手动（`pending_human`）：KDE 目录/文件对话框、真实开机启动、浅/深截图。
