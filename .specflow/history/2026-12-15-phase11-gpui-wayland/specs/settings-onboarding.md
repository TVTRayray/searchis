# Delta Spec: settings-onboarding

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G6。详细契约：[`contracts/36-settings-onboarding.md`](../contracts/36-settings-onboarding.md)，实现与 QA 必读。另负责落实 [`specs/settings-backup.md`](settings-backup.md) 的 MODIFIED 需求。功能对等范围：System Spec `settings-backup`（设置视图 S1、文件与导出、zip 备份导出与导入、重置、备份日志隐私）、`visual-foundation`（主题展示名）、PRD FR-SET、FR-DAT、FR-ONB-01～03（v0.5）、A-04、A-13。

## ADDED Requirements

### Requirement: 设置视图对等

设置视图必须（MUST）以 gpui-kit 实现 S1 的八个分节（返回片段、快捷键与启动、粘贴行为、外观主题、文件与导出、检索与数据、备份与重置、关于），全部设置项读写 core 设置并即时生效；开机启动以 XDG Autostart 实际状态回填；快捷键更换失败保留原值。

#### Scenario: 修改结果数

- **GIVEN** 结果数为 20
- **WHEN** 用户在“检索与数据”改为 50 并重新唤起检索窗口
- **THEN** 检索窗口最多显示 50 条，重启应用后仍为 50

### Requirement: 首次使用向导（Wayland）

首次启动且无 `onboardingCompletedAt` 时必须（MUST）显示 6 步向导：产品说明、全局快捷键、Arch Linux/KDE/Wayland 环境检查（显示平台层检测的实际值，含 fake_input 授权状态）、创建首条片段、检索演练、完成；只有完成第 6 步或跳过才写入完成状态，异常退出后回到上次步骤。

#### Scenario: 未授权 fake_input

- **GIVEN** 平台检测 fake_input 不可用
- **WHEN** 用户进入环境检查步骤
- **THEN** 显示实际检测值与“自动粘贴将退化为仅复制”的说明，不显示固定“可用”

### Requirement: 快捷键速查

快捷键速查必须（MUST）按条目类型分组列出检索窗口与管理窗口快捷键，内容与实际绑定一致，Esc 关闭。

#### Scenario: 打开速查

- **GIVEN** 管理窗口打开
- **WHEN** 用户点击左栏底部快捷键按钮
- **THEN** 速查以对话框显示，文本片段与文件模板的按键分组列出

## Non-goals and Risks

- 非目标：新的设置项；备份加密。
- 风险与待决事项：目录与文件选择依赖 xdg-desktop-portal，KDE 实际对话框显示为 `pending_human`。
