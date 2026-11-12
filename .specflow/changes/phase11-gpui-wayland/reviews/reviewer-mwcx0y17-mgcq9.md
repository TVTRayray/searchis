# QA Report: reviewer-mwcx0y17-mgcq9

## Verdict

`pass`

## Spec Coverage

- 单进程常驻生命周期：`QuitMode::Explicit`（app.rs:219）；验收 app 会话：xdg close 后进程存活、`--toggle` 仍可唤起、`--quit` 退出码 0。通过。
- 应用命令接线：`AppCommand` 统一经 UI 线程；`--show-manager` 二次调用走 `activate_window`（app.rs:388），manager-opened 仅 1 次。通过。
- 主题首帧与跟随系统：ThemeTokens 与 design-tokens.md 逐行比对单测；门户替身验收（首帧深色、实时切换、无窗口期间切换）。通过。
- 唤起延迟：本次复跑 release + 嵌套 KWin，首次 349.7 ms（≤500），其后 20 次 p95 36.0 ms、最大 36.4 ms（≤100）。通过。
- Tauri 版视觉基准：`artifacts/phase11/reference/` 浅/深各 4 张 + README。通过。
- 契约 32 边界场景：数据库打不开（管理窗口 DB_OPEN_FAILED 错误页、检索窗口同一错误、进程存活、日志无正文）、托盘不可用（Watcher 缺失正常启动）、系统外观切换，均有验收 PASS。通过。
- 契约未涉及对等映射表（32 无该表，对等表在 34/35）；本 slice 按成功标准逐条核对，结果见 Design Conformance。

## Findings

- Severity: low
  - Category: `architecture_decision`
  - Expected: AGENT.md §3.2 平台能力封装在 platform 层；契约 32 禁止本 slice 修改 searchis-platform。
  - Actual: `theme::system`（crates/searchis-app/src/theme/system.rs）在 app 层用 zbus 只读一次 portal `color-scheme`，仅用于判断冷启动应等待的外观，真实外观仍以 gpui `window_appearance` 为准；未新增依赖（zbus 与 platform 同版本同特性）。
  - 判断：不违反契约 32（未改 platform，需求为“首帧主题正确”，无其他实现路径）；对 §3.2 为轻度偏离（只读、无副作用、不写业务）。不阻止 pass。
  - Required repair or decision：后续 slice（建议 G6 或 G7）把该读取迁入 searchis-platform（capability/appearance 模块），由人在归档前确认。
- Severity: low
  - Category: `architecture_decision`
  - Actual: searchis-app 使用 `edition = "2024"`，workspace/core 为 2021，platform 继承 workspace。宪法与契约均未规定 edition；可编译、测试全过。判断：不违反。建议归档前统一 edition 或在 design.md 记录。
- Severity: low
  - Category: `design_conformance`
  - Actual: 检索窗口阴影改用 gpui `shadow_lg`（以 shadow token 着色，落在 24px 透明留白内），与 Tauri `--shadow-window` 数值不同。判断：契约 32 只要求透明背景用于圆角与阴影，颜色经 token，未规定阴影数值；原值会被窗口边界裁切，理由成立。不违反。视觉差异纳入 3.9 实机对照。
- Severity: info
  - 基准截图限制（Xvfb 无合成器，WebKit 透明检索窗口输入后不重绘，无“输入查询词”截图）：契约要求的是检索窗口、管理窗口两态、设置视图的浅/深截图，均已提供；不违反。
- Severity: info
  - 启动后门户应答前经 IPC 到达的开窗命令可能先浅色渲染一帧并由观察者纠正：成功标准“首帧主题正确”针对启动与重启，已覆盖；该窗口期极短，记录为已知限制，不阻止 pass。
- Severity: info (harness)
  - `tools/acceptance/run.sh` 的 `ime_listing`（G2 既有代码，本 slice 未改动）在 `set -euo pipefail` 下，若真实会话 fcitx5 目录在 find 期间变动，脚本在 after 列表处静默 exit 1、无 summary。本次 4 次运行中 2 次出现（其余 96 passed / 0 failed）。属验收脚本既有脆弱点，非 G3 缺陷；建议后续在 `ime_listing` 末尾加 `|| true`。

## Tests Reviewed

- `cargo test --workspace`：pass（app 21 + visual_foundation 3；core 207 passed / 1 ignored + compat 4；platform 42 + 4 + 1）。
- `tools/acceptance/run.sh`（复跑，release）：`96 passed, 0 failed, 2 notes`，exit 0（NOTE 为 G2 已提交的 unauthorized/* 平台事实）；另有 2 次因上述 harness 脆弱点 exit 1 且无 FAIL 行。
- `cd src-tauri && cargo test`：未重跑（`git status` 显示 src/、src-tauri/、searchis-core、searchis-platform、docs/ 均无改动；implementer 报告 11 passed）。
- 机械 grep `Blurred|background_effect|blur|glass|Figtree|HeaderBar` over crates/searchis-app/src：无结果；`tests/visual_foundation.rs` 持续检查颜色字面量。

## Design Conformance

- [x] 通过：机械 grep（Blurred/background_effect/blur/glass/Figtree/HeaderBar）零命中，含注释。
- [x] 通过：token 合规：业务窗口（windows/*.rs、style.rs）只经 `t.<token>.hsla()` 取色，无 `rgb(`/`#hex` 字面量；集成测试 `visual_foundation` 3 passed。
- [x] 通过：浅“植物”/深“暖炭” token 与 `docs/design/design-tokens.md` 逐行比对单测通过。
- [x] 通过：形状 token（窗口 26 / 卡片 18 / 行 14 / 胶囊）单测通过。
- [x] 通过：字体 Playfair Display / Source Sans 3 / JetBrains Mono 以 `include_bytes!` 注册，中文回退 Noto CJK，随包 OFL 许可。
- [x] 通过：纸张颗粒层（grain.png，不参与命中测试）、焦点光环、按钮层级、图标描边 1.5 组件化于 style.rs。
- [x] 通过：左栏底部三按钮，无独立顶部按钮栏；键盘 Tab×2 + Space 触发主题按钮，保存 theme=dark。
- [x] 通过：主题切换仅改颜色，跟随系统实时切换；首帧无浅色闪（重启与冷启动门户替身验收）。
- [x] 通过：`AnimationDurationFactor=0` 关闭非必要动画（motion.rs 解析单测）。
- [x] 通过：所有表面不透明，检索窗口透明背景仅用于圆角与阴影；无 Blurred。
- [x] 通过：错误页/日志不含正文（`app/log-no-content`）。
- [x] 通过：Tauri 基准截图浅/深各 4 张存在。
- pending_human：实机浅/深截图与基准对照（含 shadow_lg 阴影视觉差异）。
- pending_human：对比度 ≥4.5:1 实测与明/暗关键面实机观感。
- pending_human：真实托盘菜单（含“新建片段”点击）。
- pending_human：真实 GPU 下内存与唤起延迟；KWin 合成器开启时 26px 圆角显示。
- pending_human：检索窗口 Esc/焦点交还在真实会话行为。

## Next Step

- `pass` → mark app-shell QA passed；tasks 3.9 保持未勾选，由人在归档前于 `test_report.md` 记录实机项。
