# G4 LayerShell 检索窗口与复制/自动粘贴

## 基本信息

- Spec ID：`G4`；SpecFlow spec：`quick-search`
- 关联 PRD：A-04、FR-SCH-01～04、FR-PCK-01～03（v0.5）、FR-FMT、FR-EXP、AC-03、AC-04、E-15、E-16、D-18、D-21
- 同时负责：`specs/formatted-copy-export.md`「Searchis 持有 Wayland 剪贴板」的接线部分
- 前置：G3
- 建议模型：Opus 5.5
- 允许修改范围：`crates/searchis-app/**`、`tools/acceptance/**`、`crates/searchis-core/src/**`（仅限：新增使用 `PasteInjector` 端口的粘贴编排方法与其测试；不得修改或删除既有方法与行为）
- 禁止修改范围：`crates/searchis-platform/**`、`src/`、`src-tauri/`、规划工件

## 背景与目标

实现用户最常用的路径：唤起 → 输入 Key → 选择 → 复制/带格式复制/导出/自动粘贴 → 关闭。交互以 Tauri 版 `src/components/QuickSearchWindow.tsx` 与 System Spec 为准。

## 成功标准

- [ ] 检索窗口：LayerShell 覆盖层，打开即聚焦，首字符不丢（不在打开时清空已输入的查询，参见 `docs/feedback/searchis-first-character-fix-guide.md` 的结论）；关闭时清空查询；Esc 关闭。
- [ ] 结果行 Q-A：标题、Key、匹配高亮、语言徽标或文件类型图标与大写扩展名徽标、分组名；敏感片段不显示正文；结果数遵守设置。
- [ ] 按键语义按条目类型与 System Spec 一致：Enter、Ctrl+Enter、Ctrl+数字、Shift+Enter（导出）、Ctrl+O（打开）、上下与 J/K 选择、底栏切换；`autoPaste=false` 时退化并提示。
- [ ] 输入法组合态：组合中 Enter/Ctrl+Enter/上下/数字交给输入法；嵌套 KWin + fcitx5 场景自动验证（原型 `run-ime.sh` 方案）。
- [ ] core 新增粘贴编排：写剪贴板（确认）→ 通知 UI 销毁窗口 → 等待焦点交还（常量，默认 250 ms）→ `inject_ctrl_v` → 原子计数；失败退化；剪贴板失败不计数；返回结果供 UI 提示。旧的 `WindowManager` 路径保持不变（供 Tauri 版）。
- [ ] 带格式复制与导出接线到 core `template_format_copy`、`template_export` 与平台 `FormatClipboard`。
- [ ] 无结果、错误提示文案与 Tauri 版一致。
- [ ] 对等映射表中每一项都有证据（见下表）。

## 对等映射表

| 来源 | 条目 | 验证方式 |
|---|---|---|
| formatted-copy-export | 快搜窗口按条目类型的按键语义 | 嵌套 KWin 场景 + UI 测试 |
| formatted-copy-export | 快搜结果行显示文件模板 | UI 测试 / 截图对照 |
| formatted-copy-export | autoPaste 设置生效（AC-35） | 嵌套 KWin 场景 |
| formatted-copy-export | Markdown / xlsx / 其他文件带格式复制 | 嵌套 KWin：`wl-paste` 读回格式集合 |
| formatted-copy-export | 带格式复制计数、导出副本 | core 测试 + 嵌套 KWin |
| groups-language | 快搜结果行 Q-A | UI 测试 / 截图对照 |
| PRD | FR-SCH-01～04、E-15、E-16、AC-03、AC-04 | 嵌套 KWin 场景 |

## 非目标

- 新检索算法；管理窗口。

## 平台行为

- 自动粘贴依赖 G2 注入端口；剪贴板依赖 G2 持有者；焦点交还由 KWin 完成。

## 安全与隐私

- 查询词与正文不进入日志与无障碍名称；敏感正文不进入结果行文本。

## 边界与失败场景

| 场景 | 预期 | 错误码 |
|---|---|---|
| 注入不可用 | 仅复制并提示 | `X11_AUTOMATION_UNAVAILABLE` |
| 剪贴板写入失败 | 不计数，窗口保留并提示 | `CLIPBOARD_WRITE_FAILED` |
| 带格式复制超限 | 提示导出 | `FORMAT_COPY_TOO_LARGE` |
| 检索窗口打开时数据库错误 | 显示错误，不崩溃 | `DB_OPEN_FAILED` |

## 测试点

- 单元：按键到动作的映射、组合态守卫、粘贴编排（端口替身）。
- 集成（嵌套 KWin）：AC-03、AC-04、AC-35、三类带格式复制读回、首字符不丢、Esc 归还焦点、输入法组合态。
- 性能：NFR-PERF-01/06 在 release 下记录 p95。
- 手动（`pending_human`）：真实 `Alt+O`、粘贴到 WPS/浏览器/终端、真实 fcitx5。
