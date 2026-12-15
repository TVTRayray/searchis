# QA Report: reviewer-mwerwyl6-82lpp (tauri-retirement / G7)

## Verdict

`pass`（无阻塞 Finding；两处非阻塞观察项与 tools 范围偏差已确认接受）。

## Spec Coverage

- 单一 Rust 构建（删除 src/、src-tauri/、e2e/、public/、scripts/、spike/、package.json 等）：逐项 `[ -e path ]` 检查，全部不存在；Cargo.toml 去掉 `exclude`，core 去掉 `e2e-webdriver` 特性。`cargo test --workspace` 本轮复跑 380 passed / 0 failed。Result: pass
- 无 Node 工具链：仓库根无 package.json；implementer 以 `git ls-files -co` 干净副本 `cargo build --release` 通过（证据取自其 result，未重跑 5 分钟构建）。Result: pass
- 发布产物：packaging/ 含 `io.searchis.desktop`（Exec 占位 + 说明、`X-KDE-Wayland-Interfaces=org_kde_kwin_fake_input`、Icon）、`io.searchis.autostart.desktop`、`io.searchis.svg`、`install.sh`（按 --prefix 改写 Exec）、`release.sh`（release 构建、strip、SHA256SUMS、DEPENDENCIES.txt、RUN.txt）；无 PKGBUILD/安装包/自动更新。Result: pass
- 授权文件生效（嵌套 KWin 安装到临时前缀后 fake_input 可用）：`tools/acceptance/run.sh --no-build --only packaging`（TMPDIR=/dev/shm/rv-g7）16 passed / 0 failed，含 desktop-exec、desktop-fake-input、fake-input、app-starts、app-quits、host/ime-data-untouched。Result: pass
- core 只保留新端口：WindowManager/WindowHandle、旧 `paste`、旧 `template_format_copy` 已删，`DBUS_APPMENU_REGISTRATION_FAILED` 在 crates 中无引用（grep 确认）；相关测试迁到 `*_with_injector`，workspace 全绿。Result: pass
- README：构建/运行/安装 .desktop 授权 fake_input/发布目录/隔离验收均有说明。Result: pass
- 验收体系切换与文档一致：`grep -rniE 'npm run|tauri|e2e-isolated'`（排除 target/.git/history/docs/.agent/.specflow）仅剩 CLAUDE.md、AGENTS.md 第 3–4 行（合同规定由 Orchestrator 在 QA 通过后更新）与 `artifacts/phase11/reference/README.md`（历史基准说明）。`.specflow/config.yaml:45` 仍含 `cd src-tauri && cargo test`，同属 Orchestrator 更新项，implementer 已在 result 给出 diff。Result: pass（待 Orchestrator 落地文档差异）
- 实机（真实会话安装并验证 Alt+O、托盘、自动粘贴）：pending_human。

## Findings

无阻塞 Finding。

- 观察项 1（非阻塞，建议 Orchestrator 后续顺手清理）：`crates/searchis-platform/src/clipboard.rs:13` 注释仍指向已删除的 `spike/gpui-wayland/src/wl.rs`；合同的「搜索」条款只针对 npm run/tauri/e2e-isolated，故不构成违反，但是悬空路径。
- 观察项 2（合同范围偏差，已确认接受）：合同对 `tools/**` 仅允许「移除对 spike 的引用」，implementer 另 (a) 新增 `tools/acceptance/scenarios/packaging.sh` 并接入 run.sh/README，用以满足合同测试点「嵌套 KWin 中按 packaging/ 安装后检测 fake_input」；(b) 删除 `reference-shots*.sh`（只服务已删除的 Tauri 二进制，无法再运行）。两者均有合同依据的必要性、未触及禁止路径，且 implementer 已在 result 中披露，评审接受。
- 观察项 3：packaging 场景的 fake_input 能力由验收探针以安装路径布局测得，KWin 6.8.1 本就不按 .desktop 限制，故不能证明「未授权即不可用」；降级路径由 paster 单元测试覆盖（既有结论）。
- 观察项 4：全量 run.sh 中 `host/ime-data-untouched` FAIL 为宿主 fcitx5 自身写 Rime userdb，与既往 G3～G6 一致，非本 slice 引入；本轮 `--only packaging` 该项 PASS。

## Tests Reviewed

- `cargo test --workspace`：380 passed, 0 failed。
- `cd src-tauri && cargo test`：不再适用（src-tauri 已按合同删除）。
- `tools/acceptance/run.sh --no-build --only packaging`：16 passed, 0 failed；结束后 /dev/shm/rv-g7 下无残留目录。
- 未重跑：全量 run.sh（implementer 报告 450 passed / 1 已知宿主 FAIL）、干净副本 release 构建。
- 未执行：真实会话按键注入、写真实剪贴板、注册真实快捷键、写真实 Autostart。

## Design Conformance

本 slice 为删除与打包，无 UI 变化（Design Impact: none）；仅核对不回归既有视觉约束。

- [x] pass 无 UI 代码行为改动：app 内改动仅为注释与测试名（"Tauri 版"→"迁移前版本"，`tauri_*`→`legacy_*`），workspace 测试全绿
- [x] pass token 合规：本 slice 未新增或修改业务组件取色/圆角
- [x] pass 删除 `reference-shots*.sh` 不影响基准截图，`artifacts/phase11/reference/` 保留
- [x] pass `.desktop` 图标 `io.searchis.svg` 随 install.sh 安装到 hicolor scalable
- pending_human 实机：真实会话安装后托盘图标显示、Alt+O、自动粘贴

## Next Step

- `pass` → mark spec QA passed；Orchestrator 按 implementer result 的 doc_updates_for_orchestrator 更新 `.specflow/config.yaml`、CLAUDE.md、AGENTS.md、`.agent/AGENT.md`、`.specflow/ORCHESTRATOR.md`；tasks 8.5 实机保持 pending_human。
