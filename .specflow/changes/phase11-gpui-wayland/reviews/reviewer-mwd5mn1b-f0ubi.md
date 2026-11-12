# QA Report: reviewer-mwd5mn1b-f0ubi

## Verdict

`pass`

## Spec Coverage

- 管理窗口三栏骨架（分组筛选）：model 测试 + manager.sh library-loaded/group-filter + 截图。Result: pass
- 回收站视图（恢复/彻底删除/清空/冲突）：manager_library trash_lifecycle、trash_outcome 单测、manager.sh restore/purge/move/empty。Result: pass（冲突端到端见 Finding 2）
- 管理窗口键盘操作（含 IME 守卫、键盘新建焦点在首个输入框）：keys 单测 7 项、manager.sh new-form-focus 等。Result: pass
- 敏感正文遮挡：manager.sh probe-no-content / log-no-content；行无障碍名称只含“标题，Key …，敏感内容”。Result: pass
- NFR-PERF-02（10,000 条 + 100 分组）：mperf 本次复跑 p95=5.75 ms / p99=7.73 ms（≤50/≤100）；虚拟列表仅渲染 11 行。Result: pass

## Findings

- Severity: low（不阻塞）
  - Category: `ambiguous_requirement`（仅记录，非升级）
  - Expected: PRD NFR-PERF-04「空闲后台进程常驻内存 ≤ 150 MB」；NFR-PERF-05 要求 10,000 条 + 2,000 回收站下仍满足以上指标。
  - Actual: 343 MB（复跑 338 MB）是“管理窗口已打开、10,000 条×约 2 KB 全量载入、软件渲染”下的 VmRSS，只记录未断言。它不是 NFR-PERF-04 的度量口径（空闲后台进程 = 管理窗口关闭）。spike 报告已记录 gpui 软件渲染下约 148 MB 且“偏高、需实机复测”。
  - Required decision/下一步：本 slice 不判缺陷。但 10,000 条下“窗口关闭的空闲进程”RSS 尚无证据，须在 G6/G7 之后的收尾（tasks 3.9/5.6/8.5 实机项）补测并记入 test_report：(a) 10,000 条种子、仅后台进程；(b) 管理窗口关闭后管理库副本是否释放。建议 Planner 把该项显式列入实机/收尾验收。
- Severity: low
  - Category: `missing_test`（可接受，不要求修复）
  - Expected: E-10 Key 冲突恢复有端到端证据。
  - Actual: core 的 normalizedKey 唯一索引包含软删除记录，真实库中回收站条目与正常条目不可能同 Key，场景在真实数据库上无法构造，端到端不可行。由 core 恢复冲突检查 + trash_outcome 单测（KEY_CONFLICT 文案含 Key 与指引，界面只重载不改记录）覆盖。
  - 结论：接受仅单测覆盖。
- Severity: info
  - Category: `ambiguous_requirement`
  - 键位冲突判断：新增键位（Ctrl+F/T/R/[ ]/1～4、Delete、Ctrl+Shift+Delete、F1、Ctrl+/）与 PRD FR-SCH 快搜键位（Ctrl+1～9 仅快搜窗口）、Alt+O 全局键、宪法 §2/§5/§6 无冲突：作用域是管理窗口，Ctrl+N/Ctrl+E/↑↓/Ctrl+J/K/Esc/Alt+O 语义与 PRD 一致；输入法组合态不拦截，Delete 仅在无文字输入焦点时触发。Ctrl+1～4 与快搜 Ctrl+1～9 同键不同窗口、含义不同，建议 G6 速查表分窗口展示。键位最终由人确认。
- Severity: low
  - Category: `ambiguous_requirement`（仅记录）
  - 对话框关闭 250 ms 内焦点被 gpui-base 退出动画抢回：框架行为，仅在确认后 250 ms 内立即按 Ctrl+N 才触发；不丢数据、不影响正确性，不构成本 slice 缺陷。建议 G5b 任务 6.5（统一对话框）在对话框关闭回调里显式恢复焦点，并加验收（去掉 0.8 s 等待）。

## Tests Reviewed

- `cargo test --workspace`：首次一次 platform `ipc::tests::stale_socket_is_replaced` 失败（并行文件/ socket 竞争，platform 未改动）；单独连跑 3 次及 `--no-fail-fast` 全量复跑均通过（app 57+4+3，core 219/1 ignored，platform 42 等）。判为既有偶发，非本 slice 引入。
- `cd src-tauri && cargo test`：11 passed。
- `tools/acceptance/run.sh --only manager`：47 passed / 1 failed；失败仅 `host/ime-data-untouched`（宿主机真实 fcitx5 自己写 rime userdb，G4 已记录的同类现象），应用相关 48 项中 47 项全部通过（其余 manager 项均 PASS）。
- `tools/acceptance/run.sh --only mperf --no-build`：17 passed / 1 failed（同一宿主 fcitx5 项）；filter p95 5.75 ms、p99 7.73 ms；rss 338336 kB。
- 截图对照 `evidence/manager-window/manager-text-snippet-light.png` 与 `artifacts/phase11/reference/manager-text-snippet-light.png`：左栏结构（全部/固定/最近、分组、未分组、标签、回收站、底部三按钮）、中栏工具栏/类型芯片/扫描摘要/行布局一致；右栏表单属 G5b。

## Design Conformance

对等映射表（契约 34）逐条：

- [x] groups-language：左栏结构 — pass（截图 + manager.sh library-loaded / view-*）
- [x] groups-language：分组树管理（显示与选择）— pass（model group_tree_flattens…、group_filter、sidebar；新建/重命名/删除对话框属 G5b，入口已提供）
- [x] groups-language：类型筛选与列表行 — pass（model type_filter_stacks…、manager.sh type-text/type-file、截图）
- [x] groups-language：分组名隐私 — pass（manager.sh probe-no-content / log-no-content）
- [x] file-templates：回收站生命周期（界面部分）— 通过（manager_library trash_lifecycle_is_reflected_in_the_library + restore/purge/move/empty）
- [x] file-templates：模板目录扫描“重新扫描”入口 — 通过（scan-on-open、按钮同一 rescan 路径、截图可见）
- [x] visual-foundation：HeaderBar 按钮迁移到左栏底部 — pass（截图左下三按钮；app-shell theme-toggle）
- [x] PRD FR-MGT 列表与筛选 — pass（model 测试：视图叠加类型筛选、检索字段范围、排序以 Key 稳定）
- [x] PRD FR-TRS / E-10 — pass（单测覆盖；端到端不可构造，已接受，见 Findings）
- [x] NFR-PERF-02 复测 — pass（p95 5.75 / p99 7.73 ms；仅度量筛选+排序，渲染为虚拟列表 11 行）
- [x] 敏感遮挡 / 无障碍名称无正文 — pass
- [x] 键盘语义与 IME 守卫 — pass（键位待人确认）
- [x] token 合规：组件内无硬编码颜色，颜色均取 `t.*.hsla()` 主题 token — pass（grep manager/*.rs 无 rgb/hsl 字面量/0x 色值）
- [x] 无 backdrop-filter、纸张颗粒层不拦截点击（截图纹理可见）— pass
- [ ] 浅/深截图与基准逐像素对照 — pending_human（tasks 5.6）
- [ ] 真实指针点击（左栏、列表行、芯片、按钮、悬停“+”）— pending_human
- [ ] 真实 GPU 下滚动与内存 — pending_human
- [ ] 动效时长/焦点光环/对比度实机复核 — pending_human

## Next Step

- `pass` → mark spec QA passed；5.6 实机项由人在归档前执行并写入 test_report.md；
- 提请 Planner/人：把“10,000 条下管理窗口关闭后的空闲后台 RSS ≤ 150 MB”（NFR-PERF-04/05）列入收尾实机验收；G5b 6.5 修复对话框关闭焦点恢复；G6 速查表分窗口并由人确认管理窗口键位。
