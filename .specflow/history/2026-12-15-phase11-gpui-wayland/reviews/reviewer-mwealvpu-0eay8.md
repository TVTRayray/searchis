# QA Report: reviewer-mwealvpu-0eay8

## Verdict

`pass`（复审：上一轮 Finding #1 CRLF 已按人工决策修复；修复轮未引入其他行为变化）

## Spec Coverage

- 文本片段编辑表单（字段、错误码、revision 冲突、未保存确认、敏感未加载）
  - Evidence: snippet_editing 集成测试 6 项；嵌套 KWin `--only editing` 83/83
  - Result: 通过
- 正文按字节保真（7 组样例 + CRLF 决策）
  - Evidence: `form.rs` `is_pure_crlf` / `match_line_endings`；单测 crlf_body_normalizes_inserted_newlines、lf_mixed_and_new_bodies_are_not_rewritten、unchanged_bodies_stay_byte_identical_after_normalization；原 unchanged_values_round_trip_content_bytes 仍通过；验收 crlf-enter-saved / crlf-enter-clean / crlf-enter-bytes / crlf-clipboard
  - Result: 通过
- 文件模板详情/导入/拖入/新建空白
  - Evidence: 沿用上一轮（file-*、import-*、drop-*、blank-*、open-with-*）；本轮 editing 复跑同样通过
  - Result: 通过（真实 KDE 文件对话框/WPS 为 pending_human）
- 对话框（分组、删除预览、焦点循环、Esc、单一主按钮）
  - Evidence: group-* 复跑通过
  - Result: 通过
- groups-language（bash 高亮、ini 纯文本）
  - Evidence: bash-highlight、ini-plain、language-switch 复跑通过
  - Result: 通过

## Findings

- Severity: none（无阻塞项）

CRLF 修复核对（proposal「CRLF 换行保真（2026-11-13 人工决策）」）：
- 原正文纯 CRLF（非空、无裸 `\n`、无裸 `\r`）→ 当前正文裸 `\n` 补为 `\r\n`，已有 `\r\n` 不变成 `\r\r\n`（prev 字符判断）：符合。
- 原正文为 LF、混用、含裸 `\r`、空/新建 → 原样返回：符合（单测覆盖 6 种原文）。
- 调用点 `SnippetForm::values()`（editing.rs:170-176）以加载/最近保存的 baseline.content 为原文；保存（646/744）与未保存判定（409/420）共用同一份字节；保存后 baseline 取 saved_values（normalized），编辑器内仍是裸 `\n` 但不判为未保存（crlf-enter-clean 验证）。敏感未载入正文路径（stored_content）不变。
- 上一轮后被改动的文件仅 form.rs、editing.rs、tools/acceptance/scenarios/snippet-editing.sh（`find -newer` 核对，其余 crates/tools/src-tauri 无变化）；变更限于 EOL 函数、values() 一处调用与 3 项新增验收检查，无其他行为变化。

- Severity: low（记录，不要求修复）
  - Category: `missing_test`
  - 沿用上一轮：空正文样例（仅单测）、E-12 磁盘满（仅 save_error 单测）、关闭窗口未保存确认（仅代码审阅）；建议并入 6.7 实机项。
  - 新增记录：字符数显示随规范化计入新增的 `\r`（与已载入 CRLF 正文的计数一致），不影响保存，可接受。

## Tests Reviewed

- `cargo test -p searchis-app`：81 单元 + manager_library 4 + snippet_editing 6 + visual_foundation 3，全部通过
- `cargo test --workspace`：全部通过（core 219/1 ignored、compat 4、platform 42+4+1、app 同上）
- `cd src-tauri && cargo test`：11 passed
- `tools/acceptance/run.sh --only editing`（隔离嵌套 KWin，本次复跑）：83 passed / 0 failed / 0 notes，含 crlf-enter-* 与 host/ime-data-untouched
- 未重跑 eshots/manager/app/quick/ime，采信上一轮结论（本轮未触及相关文件）

## Implementer unresolved_issues 判断（沿用上一轮，完整列出）

1. ButtonTier::Primary 改动：接受（使用 button-primary token 实心主按钮；Secondary 不受影响）。
2. 打开方式对话框、回收站只读表单：不违反对等表，建议归档前由人确认并记入 test_report。
3. 仅单测覆盖项：可接受（见 Findings low）。
4. CRLF：本轮已修复并核对通过。
5. host/ime-data-untouched：宿主 fcitx5/Rime 时序噪声，本次复跑通过。
6. 字符数含新增 `\r`：可接受。

## Design Conformance

- [x] 通过：右栏标题区（仅复制/快速粘贴/回收站）、基本信息/文本内容/元信息分节、保存栏与基准截图同构（本轮未改 UI，沿用上一轮逐张对照）
- [x] 通过：文件模板卡片与四个动作按钮、对话框单一主按钮、焦点循环、Esc 取消
- [x] 通过：主按钮为 button-primary token 实心，浅/深各 4 张截图已产出（evidence/snippet-editing/）
- [x] token 合规：语法高亮只取 syntax-keyword/string/comment/number token（theme/syntax.rs），本轮改动文件（form.rs、editing.rs）无新增颜色或圆角硬编码
- [x] 通过：用户数据一律纯文本元素渲染，敏感正文未展示时不进入编辑器（editor-bytes=0）
- pending_human：深色截图逐张人工对照、KDE 文件选择对话框、WPS/LibreOffice 打开方式、实机中文输入、真实指针拖放、关闭窗口未保存确认（任务 6.7）

## Next Step

- `pass` → 可标记 snippet-editing QA 通过；pending_human 项留待任务 6.7 实机验收。
