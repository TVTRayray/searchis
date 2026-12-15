# QA Report: reviewer-mweabzqv-yfz3u

## Verdict

`repair`（唯一必须修复项：CRLF 保存归一化，见 Findings #1；其余通过）

## Spec Coverage

- 文本片段编辑表单（字段、错误码、revision 冲突、未保存确认、敏感未加载）
  - Evidence: snippet_editing 集成测试 6 项（真实 core）；嵌套 KWin `--only editing` 80/80（revision-*、create-*、big-*、unsaved、editor-bytes=0）
  - Result: 通过
- 正文按字节保真（7 组样例）
  - Evidence: eol-*、crlf-clipboard（读回 cmp 一致）、line_endings 往返；空正文样例由 core 拒绝，单测覆盖
  - Result: 未修改内容通过；**CRLF 正文中键入换行不通过**（Finding #1）
- 文件模板详情/导入/拖入/新建空白
  - Evidence: file-*、import-*、drop-*（GTK4 拖放源）、blank-*、open-with-*（替身）、template_title_rename 集成测试
  - Result: 通过（真实 KDE 文件对话框/WPS 为 pending_human）
- 对话框（分组、删除预览、焦点循环、Esc、单一主按钮）
  - Evidence: group-*（5 次 Tab 回到名称、3+1 与 (2)、F2）
  - Result: 通过；Key 冲突/敏感导出对话框仅组件+文案单测，调用点属 G6
- groups-language（AC-23 bash 高亮、ini 纯文本）
  - Evidence: bash-highlight、ini-plain、language-switch、syntax 单测
  - Result: 通过

## Findings

- Severity: medium
  - Category: `implementation_defect`
  - Expected: 人工决策（proposal 2026-11-13）：保存时若原正文为纯 CRLF，把裸 `\n` 统一为 `\r\n`；原正文为 LF 或已混用时不改写；单元测试覆盖。
  - Actual: 未实现。gpui-kit 编辑器在 CRLF 正文中按 Enter 插入 `\n`，保存后正文变成 CRLF 与 LF 混用（form.rs 无任何 EOL 归一化；测试只覆盖未修改往返）。Tauri 版 CodeMirror（lineSeparator=`\r\n`）无此问题，属对等回退。影响：用 Enter 编辑 CRLF 片段（如 Windows 风格 SQL/脚本）后复制/粘贴的内容含混合换行；未修改内容不受影响。
  - Reproduction / evidence: implementer unresolved_issues 第 2 条；`grep` form.rs / editing.rs 无 `\r\n` 归一化逻辑。
  - Required repair or decision: 在保存路径（构造 core 输入处，纯逻辑放 form.rs）加入：原正文（加载时快照）非空且仅含 `\r\n` 换行（无裸 `\n`、无裸 `\r`）时，把当前正文中的裸 `\n` 替换为 `\r\n`（已是 `\r\n` 的不重复转换）；原正文为 LF、混用或新建片段时不改写。补单元测试：纯 CRLF+Enter、LF 不变、混用不变、新建不变、已有 `\r\n` 不变成 `\r\r\n`；保持现有 7 组往返不变。

- Severity: low（记录，不要求修复）
  - Category: `missing_test`
  - 空正文样例（core 拒绝，仅单测）、E-12（嵌套环境无法制造磁盘满，仅 save_error 单测，文案含错误码且表单保留）、关闭窗口未保存确认（on_window_should_close 无头部指针，仅代码审阅）：可接受。切换条目/视图、Ctrl+N、Esc 的未保存确认已有端到端证据；E-12 属错误路径文案，空正文是产品规则。关闭窗口确认建议并入 6.7 实机项。

## Tests Reviewed

- `cargo test --workspace`：全部通过（core 219/1 ignored、compat 4、platform 42+4+1、app 78 单元 + manager_library 4 + snippet_editing 6 + visual_foundation 3）
- `cd src-tauri && cargo test`：11 passed
- `tools/acceptance/run.sh --only editing`（隔离嵌套 KWin，本次复跑）：80 passed / 0 failed / 0 notes（含 host/ime-data-untouched 通过）
- 未重跑 eshots/manager/app/quick/ime，采信 implementer evidence 文本（snippet-editing-acceptance.txt）；浅色截图与 artifacts/phase11/reference/manager-text-snippet-light.png 人工对照一致

## Implementer unresolved_issues 判断

1. ButtonTier::Primary 改动：接受。查 gpui-component 0.9.1 源码：Custom 变体底色 `mix_oklab(transparent,0.2)` 导致实心按钮变浅；内置 Primary 使用 `tokens.button_primary`，theme/mod.rs 已把 `button_primary*` 映射到 `button-primary-bg/fg/hover` token。Primary 使用点（对话框确认、manager 按钮、quick-search-create）都应是实心主按钮，改动使其与基准一致；app/quick 回归通过。Secondary 仍用 Custom，不受影响。
2. 界面差异（打开方式对话框、回收站只读表单）：不违反对等表。契约对等表条目是“列出 .desktop 候选并记忆”，未规定弹出菜单形态，且与 Delta Spec「对话框」一致（↑/↓/Enter、标“上次使用”）；回收站只读更贴合 PRD（回收站条目不可编辑）。建议在归档前由人确认并记入 test_report。
3. 仅单测覆盖项：见 Finding #2，可接受。
4. CRLF：事实与影响见 Finding #1；人已决定须修复，故判 repair。
5. host/ime-data-untouched：确认是宿主 fcitx5。宿主 `/usr/bin/fcitx5` 正在运行（pid 1009），变动文件 `~/.local/share/fcitx5/rime/rime_ice.userdb/*` 为 Rime 用户库，LOG/MANIFEST 此刻仍在被宿主写；嵌套会话使用私有 XDG_DATA_HOME，应用不触碰该路径；不启动 fcitx5 的运行通过，本次复跑 editing 同样通过，属时序相关的宿主噪声而非应用行为。

## Design Conformance

- [x] 通过：右栏标题区（仅复制/快速粘贴/回收站）、基本信息/文本内容/元信息分节、保存栏与基准截图同构（浅色已逐张对照）
- [x] 通过：文件模板卡片与四个动作按钮、对话框单一主按钮、焦点循环、Esc 取消
- [x] 通过：主按钮为 button-primary token 实心，浅/深各 4 张截图已产出（evidence/snippet-editing/）
- [x] token 合规：语法高亮只取 syntax-keyword/string/comment/number token（theme/syntax.rs），组件无新增硬编码颜色
- [x] 通过：用户数据一律纯文本元素渲染，敏感正文未展示时不进入编辑器（editor-bytes=0）
- pending_human：深色截图逐张人工对照、KDE 文件选择对话框、WPS/LibreOffice 打开方式、实机中文输入、真实指针拖放、关闭窗口未保存确认（任务 6.7）

## Next Step

- `repair` → 仅返回 Finding #1 给 Implementer（CRLF 保存归一化 + 单元测试）；修复后重新验证 `cargo test -p searchis-app` 与 `--only editing`。
