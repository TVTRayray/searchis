# Tauri 版视觉基准（G3 app-shell / tasks 3.1）

后续 gpui slice 与 QA 的视觉对照基准。文件名：`<窗口>-<状态>-<主题>.png`，主题 `light` = 浅色“植物”，`dark` = 深色“暖炭”。

| 文件 | 内容 |
|---|---|
| `manager-text-snippet-*` | 管理窗口，选中文本片段“重载 Nginx 配置”（bash） |
| `manager-file-template-*` | 管理窗口，选中文件模板“周报模板”（md） |
| `settings-*` | 设置视图（左栏底部齿轮按钮进入） |
| `quick-search-*` | 检索窗口，空查询（固定片段 + 全部结果） |

## 采集方式

- 采集日期：2026-11-12；源码：分支 `gpui` 的 `src/`（与 `main` 一致）+ `src-tauri/`，release 构建并内嵌前端（`tauri/custom-protocol`）。
- 环境：`tools/acceptance/reference-shots.sh <tauri-binary>`：Xvfb 私有显示（1440×960）+ 私有 D-Bus + `kwin_x11` + 私有 `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_RUNTIME_DIR`，不接触真实桌面。数据由 `searchis-accept-seed sample` 写入（含一条敏感片段与一个 md 模板），跳过首次向导。
- 管理窗口为 1100×760 客户区（不含 KWin 装饰）；检索窗口为 830×550 透明窗口，透明区域在 Xvfb 下呈黑色/桌面底，只对照内容表面。
- 限制：Xvfb 无合成器，WebKit 透明检索窗口在键盘输入后不再重绘，因此没有“输入查询词”的截图；字体渲染与实机 GPU 下可能略有差异，实机对照属 tasks 3.9（pending_human）。
