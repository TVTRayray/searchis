# Delta Spec: settings-backup

> Change: `phase11-gpui-wayland`
> Status: `draft`
> 既有 domain 修改，由 `settings-onboarding`（G6）落实。契约：[`contracts/36-settings-onboarding.md`](../contracts/36-settings-onboarding.md)。
> 原因：KDE 全局菜单删除，“关于”入口改为系统托盘菜单（A-08 v0.5、FR-TRAY-01、D-20）。

## MODIFIED Requirements

### Requirement: 关于并入设置

“关于”必须（MUST）成为设置视图的一个分节，内容与 Tauri 版 AboutModal 一致（应用名、版本、数据与日志目录说明、许可信息）；不存在独立的关于对话框；系统托盘菜单的“关于”打开管理窗口的设置视图并定位到该分节。

#### Scenario: 从托盘菜单打开关于

- **GIVEN** 系统托盘可用
- **WHEN** 用户点击 Searchis 托盘菜单中的“关于”
- **THEN** 管理窗口打开设置视图并定位到“关于”分节
