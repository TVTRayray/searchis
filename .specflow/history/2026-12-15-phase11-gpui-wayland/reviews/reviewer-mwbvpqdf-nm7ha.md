# QA Report: reviewer-mwbvpqdf-nm7ha

## Verdict

`pass`

## Spec Coverage

- Requirement: 常驻自动粘贴设备（paster）
  - Evidence: `paster.rs` 常驻设备、零位移 `pointer_motion` 预热、固定序列 LEFTCTRL↓ → V↓↑ → LEFTCTRL↑（`ctrl_v_sequence_is_fixed_and_device_is_reused`）；`cargo test -p searchis-platform` 42 单元通过；验收 `paster-ready`、`paste/inject`、`paste/target-value` PASS，`--ime` 场景预热不切换输入法 PASS。
  - Result: 通过
- Scenario: fake_input 不可用时退化（proposal 2026-11-11 方案 A）
  - Evidence: paster 单元测试覆盖协议缺失（`not_offered_reports_unavailable_and_never_succeeds`）、连接失败（`unavailable_at_start_is_rechecked_on_next_paste`、`real_connect_without_wayland_session_reports_unavailable`）、设备失效且重建失败（`device_lost_and_rebuild_failed_stays_unavailable_until_recheck_succeeds`）、注入中途失效（`device_lost_mid_sequence_releases_ctrl_and_reconnects_next_time`）；均断言 `X11_AUTOMATION_UNAVAILABLE`、不成功、下一次请求重检。验收中“未授权”段按方案 A 记为 NOTE（KWin 6.8.1 不限制），不计 FAIL，符合 spec 风险节。
  - Result: 通过
- Requirement: Wayland 剪贴板持有者（clipboard）
  - Evidence: 验收 `formats/*`（多 MIME 读回、12 MiB 管道完整写出）、`takeover/*`（被接管释放）PASS；MIME 补全与无 Wayland 错误码有单元测试。
  - Result: 通过
- Requirement: kglobalaccel / tray / ipc / files / autostart / capability / 事件通道
  - Evidence: `kglobalaccel_bus` 4、`tray_bus` 1 集成测试通过；验收 kglobalaccel 会话（私有 XDG_CONFIG_HOME 持久化）、capability 检测、单实例转发 PASS。
  - Result: 通过
- Requirement: `tools/acceptance/` 隔离运行器
  - Evidence: `run.sh` 使用 `env -u …`、私有 `dbus-run-session`、`kwin_wayland --virtual --no-lockscreen --no-kactivities`、临时 XDG 目录与 `.desktop` 授权；`--ime` 以 `cp -a` 复制 fcitx5/Rime，运行前后比对用户数据（`host/ime-data-untouched` PASS）。驱动支持 `ctrl-v` 指令。
  - Result: 通过
- 安全/隐私：平台 `src` 无日志/打印宏（grep 无命中），不记录剪贴板内容；注入 API 仅 `inject_ctrl_v`，测试驱动位于 `tools/acceptance`。
  - Result: 通过
- 范围：未改动 `crates/searchis-core`、`crates/searchis-app`、`src/`、`src-tauri/`、`spike/`（git status 确认）。
  - Result: 通过

## Findings

- Severity: low
  - Category: `implementation_defect`
  - Expected: `run.sh` 的 IME 数据前后比对在用户真实 fcitx5/Rime 目录于运行期间变化时输出 FAIL 并汇总。
  - Actual: 本轮第一次 `run.sh --ime`（含构建）三个会话均完成后以退出码 1 结束，且没有打印 `===== results`/汇总；紧接着 `--no-build --ime` 复跑为 59 PASS / 0 FAIL / 2 NOTE、退出码 0。第一次未能复现根因；推测是 `set -euo pipefail`（run.sh:16）下对用户实际目录执行 `find … | sort`（`ime_listing`）在文件于遍历中被真实 fcitx5 改动时返回非零，使脚本提前退出。该推测未验证。
  - Reproduction / evidence: 非必现；真实会话中 fcitx5 正在写 Rime 用户词库时可能触发。
  - Required repair or decision: 非阻塞。建议后续给 `ime_listing` 加 `|| true`，使竞态走已有的 FAIL+变更路径列表分支。

## Tests Reviewed

- `cargo test -p searchis-platform`：42 单元 + kglobalaccel_bus 4 + tray_bus 1，全部通过。
- `cargo test --workspace`：core 207 passed / 1 ignored，compat 4，platform 如上，全部通过。
- `cd src-tauri && cargo test`：11 passed。
- `tools/acceptance/run.sh --ime`：第一次退出码 1（见 Findings，无结果输出）；`--no-build --ime` 复跑退出码 0，59 PASS / 0 FAIL / 2 NOTE，main 约 9 s、ime 约 26 s、kglobalaccel 约 2.5 s，总计约 37 s。
- 未在真实会话注入按键、写剪贴板或注册快捷键；验收均在嵌套 KWin 与私有 D-Bus 中。

## Design Conformance

本 change Design Impact 为 visual；本 slice（wayland-platform）无 UI。

- [x] 视觉验收：本 slice 无 UI，不适用——通过
- [x] 布局/信息架构：本 slice 无 UI，不适用——通过
- [x] 主题/深浅色：本 slice 无 UI，不适用——通过
- [x] 键盘与输入法组合态：UI 层不在本 slice；平台侧预热不切换输入法已由 `--ime` 验收证明——通过
- [x] 无障碍标签与敏感内容遮挡：本 slice 无 UI，不适用——通过
- [x] token 合规：本 slice 不含组件/样式，无硬编码颜色或圆角可检——通过
- 托盘显示与菜单的实机视觉效果：pending_human（tasks 2.8）
- 实机截图：pending_human

## Next Step

- `pass` → mark spec QA passed。pending_human（tasks 2.8）：真实会话托盘显示与菜单、`Alt+O` 信号送达、粘贴到真实应用，由人在归档审批前执行。
