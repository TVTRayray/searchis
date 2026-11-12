# QA Report: reviewer-mwcyvnrn-txy99 (G4 quick-search)

## Verdict

`pass`（4.7 实机项为 `pending_human`，不阻止 pass）

## Spec Coverage

- LayerShell 检索窗口 / 唤起即可输入 / Esc 归还焦点：quick 会话（首字符 query 1→2→3 不丢；Esc 后目标窗口只收到之后的字符）。通过。
- 输入法组合态保护：keys.rs 单测 + ime/qs-enter-composing、qs-enter-after-commit 本次复跑 PASS。通过。
- 自动粘贴时序 / AC-03 / AC-04 / AC-35：core paste_flow 12 项单测（clipboard → close → ctrl-v 顺序、注入不可用不关窗、剪贴板失败不注入不计数、operationId 幂等）；quick/ac03-*、ac04-*、ac35-* 复跑全部 PASS。通过。
- 功能对等（对等映射表 7 行）：逐条见 Design Conformance。通过。
- 契约边界：core 仅新增 `PasteInjector` trait 与 `service/paste_flow.rs`，旧 `paste` / `template_format_copy` 未改（`template_actions.rs` 仅放宽两个函数可见性为 `pub(super)`，无行为变化）；未触碰 `searchis-platform`、`src/`、`src-tauri/`、规划工件（tasks.md 勾选除外，属 implementer 职责）。通过。

## Findings

- Severity: info（不阻塞）
  - Category: `architecture_decision`（已判定为可接受，无需人工决策）
  - Expected: 产品二进制不含破坏宪法的行为开关。
  - Actual: `SEARCHIS_ACCEPTANCE_NO_INJECTOR=1` 仅在 `SEARCHIS_ACCEPTANCE_PROBE=1` 时生效（`paste.rs::injector_disabled_for_acceptance`，`app.rs:103` 唯一使用点）。
  - 结论（unresolved_issues #1）：不违反宪法/合同。该接缝只能让注入端口“不可用”（退化为仅复制），不能发送任何按键，故不触及 §4「自动粘贴只允许发送固定 Ctrl+V」；§5 要求“fake_input 不可用时退化为仅复制”恰是该路径；允许范围 `crates/searchis-app/**` 内；proposal 决策节 A 已确认 KWin 6.8.1 不限制 fake_input，无法从外部制造不可用，退化路径另有 core 单测。风险极低：需同时设置两个环境变量，且探针输出不含正文/查询词/文件名（quick/probe-no-content 通过）。建议（非必须）：G7 打包 slice 评估是否 `#[cfg]` 收紧；若人工希望发布二进制零接缝，可改为选项 B。
- Severity: info
  - Category: `ambiguous_requirement`（已判定为可接受）
  - 结论（unresolved_issues #2）：关窗后注入失败/计数失败改为下次唤起时横幅，符合规格。规格要求“任一步失败时不得报告粘贴成功”，该路径不报告成功、记录错误码到日志（`logger.failure`），并以错误横幅带出（`mod.rs:900-907`，下次 `open` 时 `take_quick_search_notice` 一次性消费）；窗口仍在时（AC-04，能力检测失败）在窗内提示后再关闭，已验证。契约未规定关窗后的提示位置，Tauri 版此情况静默退化，新行为更严格。小注意：横幅可能在较晚的下次唤起时才出现，属已知取舍，已在 result 披露。
- Severity: info
  - 结论（unresolved_issues #3）：run.sh 唯一 FAIL `host/ime-data-untouched` 确为宿主噪声。本次复跑再次出现（200 PASS / 1 FAIL / 2 NOTE，与 implementer 一致），变化路径为 `~/.local/share/fcitx5/rime/rime_ice.userdb/009819.log`（mtime 11:14:16，处于运行窗口内；上次为 `009810.log`，LevelDB 日志文件随轮转改名）。`/proc/1009/fd` 显示真实会话 fcitx5（pid 1009，WAYLAND_DISPLAY=wayland-1）以写模式打开该 userdb 的 LOG、009819.log 与 MANIFEST；嵌套 fcitx5 使用私有 XDG_DATA_HOME 下的 `cp -a` 副本。守卫按 mtime/大小列目录，无法区分写入者，故会被真实会话输入触发；与 G4 无关。建议（非阻塞）后续可让守卫排除 `*.userdb/`（该目录由运行中的真实 fcitx5 持有），或仅比较 Rime 配置文件。Cargo.lock 2 行变化（searchis-acceptance 增加 umya-spreadsheet、searchis-app 增加 uuid，无新包）已获人工授权，核对 diff 一致。
- Severity: info
  - 平台边界：KWin 交出键盘焦点之前按下的键由合成器发给原应用，应用无法拦截（implementer 已披露）；列为 4.7 实机确认。

## Tests Reviewed

- `cargo test --workspace`（本次执行）：通过 — app 36 + 3；core 219 passed / 1 ignored、compat 4；platform 42 + 4 + 1。
- `cd src-tauri && cargo test`：通过（11 passed）。
- `tools/acceptance/run.sh --ime`（私有 D-Bus + 嵌套 KWin，本次执行）：exit 1，200 PASS / 1 FAIL（host/ime-data-untouched，宿主噪声，见上）/ 2 NOTE（unauthorized/*，G2 已提交的平台事实）。main/ime/kglobalaccel/app/quick/perf 全部检查 PASS；perf 复跑 PERF-06 xlsx p95 21.5 ms（≤ 500）。
- 未在真实会话注入按键、写真实剪贴板或注册快捷键。

## Design Conformance

Design Impact：visual。基准截图 `artifacts/phase11/reference/quick-search-{light,dark}.png`，证据 `evidence/quick-search/*.png`。

- [x] 输入行（搜索图标、占位文案、Esc 胶囊、焦点光环）与基准一致 — 通过
- [x] 分组标题“固定片段 · N / 全部结果 · M” — 通过
- [x] 结果行 Q-A：图标（语言/文件类别）、标题、Key · 分组 · N 次、语言/扩展名大写徽标、敏感徽标、Ctrl+N 序号 — 通过
- [x] 选中行样式、固定星标、匹配高亮（t.highlight） — 通过
- [x] 底栏“Searchis · 展示 N / 总数 M”+ 管理界面按钮 + 随条目类型切换的提示 — 通过
- [x] 无结果状态与“以该查询词为 Key 新建片段”、错误/提示横幅（danger / selected_bg token） — 通过
- [x] 浅色与深色截图各 2 张（文本、文件模板） — 通过
- [x] token 合规：`quick_search/` 目录内 grep 无 `Color::`、`rgb(`、`#xxxxxx` 硬编码，均经 `active_tokens` 语义 token — 通过
- [x] 不透明表面、无模糊效果、26px 圆角与阴影 — 通过（嵌套截图四周阴影留白呈不透明色带，是 --virtual 后端的透明合成表现，G3 起即如此，不计入缺陷）
- [x] 用户数据仅以纯文本元素渲染；敏感片段不显示正文 — 通过
- [ ] 实机浅/深截图对照 — pending_human（tasks 3.9 / 4.7）

### 对等映射表（contract 33）逐条

- [x] 快搜窗口按条目类型的按键语义（含底栏切换、组合态不触发）— pass（keys.rs 7 单测；quick enter-copy/ac03/ctrl-digit/format-*/export/open/edit/text-no-export-open/kind-switch；ime 组合态）
- [x] 快搜结果行显示文件模板 — pass（row.rs 单测 + 截图 *-file.png）
- [x] autoPaste 设置生效（AC-35）— pass（core 单测 + quick/ac35-*）
- [x] Markdown / xlsx / 其他文件带格式复制 — pass（quick/format-*，wl-paste 读回格式集合）
- [x] 带格式复制计数、失败不计数、导出副本 — pass（core 模板用例 + quick/format-*-counted、too-large-*、export-* 含 “ (2)” 不覆盖）
- [x] groups-language 快搜结果行 Q-A — pass（row.rs 单测 + 截图）
- [x] PRD FR-SCH-01～04、E-15、E-16、AC-03、AC-04 — pass（empty-state、new-from-query、probe-no-content、ime/qs-enter-composing、ac03-*、ac04-*）
- [x] NFR-PERF-01 / 06 p95 已记录（release：切换→键盘焦点 p95 65.2 ms；Enter→剪贴板确认 p95 ≤ 26.5 ms）— pass
- [ ] 真实 Alt+O、粘贴到 WPS/浏览器/终端、真实 fcitx5 组字、焦点交还 250 ms 是否足够 — pending_human

## Next Step

- `pass` → mark spec QA passed；人在归档审批前执行 tasks 4.7 实机项并记录到 `test_report.md`。
