# QA Report: reviewer-mwbu409v-j20eb (app-architecture / G1)

## Verdict

`pass`

## Spec Coverage

- Requirement: 三层 Cargo workspace
  - Evidence: 根 `Cargo.toml` members 为 core/platform/app，`src-tauri`、`spike` 在 exclude；`cargo tree -p searchis-core -e normal | grep -iE 'tauri|x11rb|zbus|gpui|wayland'` 无命中；core 源码无 tauri/x11rb/zbus 引用。
  - Result: 满足
- Requirement: 平台能力以端口注入
  - Evidence: `crates/searchis-core/src/ports.rs` 含 TextClipboard / FormatClipboard / WindowManager / FileOpener（均 `Send + Sync`，带错误码文档）；service 经 `with_file_opener` 注入，复制/粘贴取 `&dyn TextClipboard`/`&dyn WindowManager`；service 测试使用替身。
  - Result: 满足 G1 contract 范围。开机启动 / 全局快捷键 / 常驻 fake_input 注入端口属 G2+（contract 成功标准只列四个端口），不在本 slice 判定。
- Requirement: 既有数据零迁移
  - Evidence: `tests/compat.rs` 4 项通过（XDG 覆盖、HOME 回退、相对 XDG 忽略、重开数据目录无 `.bak`、条目/分组/设置/模板哈希/密钥一致）。
  - Result: 满足；夹具由 core 当前存储代码生成（代码为 git 重命名、逐字节未改），见 Findings 备注。
- Requirement: 依赖版本锁定
  - Evidence: `[workspace.dependencies] gpui-kit = "=0.9.1"`；`.cargo/config.toml` 记录源说明。
  - Result: 部分满足，见 Findings #1。
- Requirement: 迁移期回归对照
  - Evidence: `cd src-tauri && cargo test` 通过（11 passed）；`cargo test --workspace` 通过（core 207 passed/1 ignored + compat 4）。合计 222 passed + 1 ignored ≥ 迁移前 218 passed + 1 ignored。
  - Result: 满足

## Findings

- Severity: low
  - Category: `implementation_defect`（非阻塞，不要求 repair）
  - Expected: spec 场景“`Cargo.lock` 中只有一个 gpui-kit 版本”。
  - Actual: 根 `Cargo.lock` 没有 `gpui-kit` 条目——没有任何 workspace 成员依赖它，仅在 `[workspace.dependencies]` 声明；result 所称 “cargo check 通过” 未使 lock 收录。
  - Required: 由首个使用 gpui-kit 的 slice（G2/G3）加入成员依赖后核对 lock 仅一个 `=0.9.1`；contract 明示“本 slice 不必编译 gpui”，故不阻止 pass。
- Severity: info
  - 夹具非迁移前二进制独立生成（implementer 已在 unresolved_issues 披露）；因存储模块为纯重命名，风险低。
  - `detect_x11`/`detect_kglobalaccel` 仍在 core（只读环境变量/命令，无平台库依赖），留待 G2/G6 替换。
  - src-tauri 未瘦身依赖，已披露。

## Tests Reviewed

- `cargo test --workspace`：全部通过（core 207 passed, 1 ignored；compat 4 passed；platform/app 空）。
- `cd src-tauri && cargo test`：全部通过（11 passed）。
- `cargo tree -p searchis-core -e normal | grep ...`：无命中。
- 范围检查：`git status` 显示改动仅在 allowed 路径（根 Cargo/.cargo/.gitignore、crates/、src-tauri/、规划状态文件由 runtime 管理）；未触碰 `src/`、`docs/`、`.agent/`、`e2e/`。
- 未运行：`tools/acceptance/run.sh`（G1 无平台行为，尚不存在）。

## Design Conformance

- [x] 视觉验收清单：本 slice（G1 workspace 与 core 抽取）不含任何 UI 代码，`crates/searchis-app` 为空占位，无可对照的视觉项，不适用——通过（依据：改动范围仅 Cargo 配置、`crates/searchis-core`、`src-tauri` 导入适配，未触碰 `src/`、`docs/design/`）。
- [x] token 合规：无 UI 代码，不适用——通过（依据：`crates/` 下无颜色/圆角/组件代码；gpui-kit 主题生成属后续 slice）。
- [x] 无障碍与敏感正文遮挡：本 slice 无界面，不适用——通过。

## Next Step

- `pass` → mark spec QA passed。无 `pending_human` 项。
