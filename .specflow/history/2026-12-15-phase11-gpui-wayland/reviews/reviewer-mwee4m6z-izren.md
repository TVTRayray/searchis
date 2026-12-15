# QA Report: reviewer-mwee4m6z-izren (settings-onboarding / G6，复审 repair #1 之后)

## Verdict

`pass`（上一轮两条 Finding 均已修复；观察项中的 run.sh 退出清理与 kwin 异常记 FAIL 也已处理；无新增行为变化）。

## 复审核对（本轮重点）

1. 敏感文案统一为“隐藏”：`grep -rn 隐蔽 crates tools` 仅剩 `shortcuts.rs:199/202` 的反向断言，无残留文案；detail.rs aria_label “敏感文本正文已隐藏”、面板“已安全隐藏”，detail_text.rs 按钮“隐藏”/面板，editing.rs 与 keys.rs 注释，速查“显示 / 隐藏敏感正文”均已改；单元测试 `reveal_shortcut_says_hide_not_conceal` 扫描三份源码并断言新文案。Result: pass
2. 导出默认名：`settings_text.rs:73` `backup_file_name(NaiveDateTime)` → `searchis-backup-%Y%m%d-%H%M%S.zip`，`settings/backup.rs:148` 以 `chrono::Local::now().naive_local()` 调用（本地时间）；单元测试 `backup_name_uses_local_time_with_seconds` 覆盖两个固定时刻。符合 PRD FR-DAT-01。新增依赖 `chrono = "0.4"` 仅在 searchis-app，Cargo.lock 仅多一条依赖引用（chrono 已在 workspace lock 中），未改 core/platform。Result: pass
3. run.sh：`trap 'rm -rf "$work"' EXIT` + INT/TERM 转 exit，失败也清理，`--keep-tmp`/`--keep` 保留。实测：TMPDIR=/dev/shm 子目录跑 `--only settings` 后目录数 0；kwin 崩溃场景（TMPDIR 指 /home 下，kwin exit 139）输出 `FAIL app/kwin-crashed ... summary: 1 passed, 1 failed`、退出码 1，且清理后目录数 0；对 `--only onboarding` 中途发 SIGTERM 后 /dev/shm 子目录数 0、无残留私有 kwin。空结果记 `FAIL <s>/no-results` 的逻辑见 run.sh `run_session`（比对 results 行数）。Result: pass
4. 修复轮无额外行为变化：对照 git diff 与 implementer-mwedxnzq-yetqs.result.yaml 的 changed_files（Cargo.toml、detail.rs、detail_text.rs、editing.rs、shortcuts.rs、settings_text.rs、settings/backup.rs、run.sh、README）——代码侧改动仅为上述文案/文件名/依赖，run.sh 仅 trap/FAIL 记录与 --keep-tmp 别名；未触及 searchis-core / searchis-platform / src / src-tauri（git status 无改动）。Result: pass

## Spec Coverage（沿用上一轮结论，完整列出）

- 设置视图 S1（返回片段 + 七分节，全部设置项读写 core 并即时生效）：settings.rs；嵌套 KWin `settings` 本轮复测 64 PASS 0 FAIL；`settingskga` 上一轮 17 PASS（真实 KGlobalAccel，更换/冲突保留原值）；tests/settings_onboarding.rs 5 项。pass
- 修改结果数（20→50，重启后仍 50）：settings 会话 PASS。pass
- 文件与导出（portal 目录选择、恢复默认、校验、模板目录只读 + xdg-open、明文说明）：settings 会话 PASS。pass
- 备份与重置（敏感确认、估算、进度、导入校验/预览/Key 冲突、失败回滚文案、重置确认、后台线程）：settings 会话 86 帧持续渲染、冲突取消/覆盖、AC-36 往返；导出默认名已修（见上）。pass
- 关于并入设置；托盘 `--about/--settings` 定位分节：settings 会话 PASS。pass
- 快捷键速查（7 组、与 keys::SHORTCUTS 一致、Esc 关闭、“显示 / 隐藏”）：shortcuts.rs 单元测试 + settings 会话。pass
- 6 步向导（FR-ONB-01～03，环境检查实测值、断点续接、完成/跳过才写完成时间）：`onboarding` 会话上一轮 40 PASS，本轮修复未触及向导代码；env_rows 单元测试。pass
- AC-15 / AC-36 / AC-37：settings 会话本轮复测（逐条指纹 + 模板字节哈希、无效备份被拒）。pass

## Findings

无阻塞 Finding。

- 观察项（不阻塞）
  - `cargo test --workspace` 本轮首次整体运行 `searchis-platform ipc::tests::second_instance_forwards_command_and_first_receives_it` 失败一次（与上一轮同类偶发）；随后 `cargo test -p searchis-platform --lib ipc` 连续 5 次全过、`cargo test --workspace` 再跑一次全过。searchis-platform 本 slice 未改，疑为负载相关偶发（IPC 2 s 读写超时），建议继续观察，另案处理。
  - 复审开始时 `/tmp` 仍有 tmpfs 空间压力（6.1G/7.7G）；本轮验收均用 `TMPDIR=/dev/shm/rv-g6-2`。审查结束时 `/tmp/searchis-accept.*` 已不存在（非本次审查所删——本轮未执行任何删除 /tmp 的命令，可能是 implementer 修复轮或人已清理）。
  - 未复跑全部会话与 `--ime`：host/ime-data-untouched 在上一轮因宿主常驻 fcitx5 写自身 Rime userdb 而 FAIL（已知，与 G3～G5b 一致）；本轮 settings 会话中该项 PASS。

## Tests Reviewed

- `cargo test -p searchis-app`：98 单元 + 4 + 5 + 6 + 3 全部通过。
- `cargo test --workspace`：第一次 platform ipc 1 项偶发失败（见观察项），第二次全部通过（core 219 passed/1 ignored、compat 4、platform 42+…、app 如上）。
- `cd src-tauri && cargo test`：11 passed。
- `tools/acceptance/run.sh --no-build --only settings`（TMPDIR=/dev/shm/rv-g6-2）：64 passed, 0 failed, 0 notes；结束后临时目录已自动清除。
- run.sh 失败/中断路径：kwin 崩溃 → FAIL app/kwin-crashed、退出 1、目录清理；SIGTERM 中断 → 目录清理。
- 未执行：真实会话按键注入、写真实剪贴板、注册真实快捷键、写真实 Autostart；未删除 /tmp 下任何目录。

## Design Conformance

基准：artifacts/phase11/reference/settings-{light,dark}.png、evidence/settings-onboarding/（浅/深各 13 张）、docs/design/visual-qa-checklist.md、design-tokens.md。修复轮仅改文案文本与文件名，不影响布局/取色，沿用上一轮截图结论。

- [x] pass 设置视图分节结构与基准截图一致（返回片段 + 七分节，左栏导航、右侧滚动卡片）
- [x] pass 外观主题三张选项卡展示名“浅色 植物 / 深色 暖炭 / 跟随系统”（settings_text.rs 单元测试）
- [x] pass 浅/深两套主题下各分节、向导六步、速查对话框截图均已生成并对照基准（evidence/settings-onboarding/）
- [x] pass 备份与重置分节的危险操作（重置示例数据）使用危险按钮并有确认对话框
- [x] pass 速查对话框按“检索窗口 通用/文本片段/文件模板、管理窗口 导航/文本片段/文件模板/分组”七组列出，Esc 关闭
- [x] pass 不使用毛玻璃/backdrop；表面不透明（与既有 style.rs/theme.rs 一致）
- [x] pass token 合规：G6 文件取色经 `active_tokens(cx)`，无业务组件内硬编码颜色/圆角（本轮改动仅文本）
- [x] pass 可访问性：设置项带 aria_label/Role；Tab 可达主题卡片，Enter/Space 选择；敏感内容不进入可见/无障碍文本；敏感正文无障碍标签已统一为“已隐藏”
- [x] pass 键盘：Esc 返回、Ctrl+/、F1 打开速查、下拉 Enter 展开 + ↑/↓ + Enter
- [x] pass 敏感正文文案统一为“隐藏”（上一轮 Finding 1 已修复，grep 无“隐蔽”残留）
- [x] pass 导出默认文件名 `searchis-backup-YYYYMMDD-HHmmss.zip` 本地时间（上一轮 Finding 2 已修复）
- pending_human 实机：浅/深实机截图对照、KDE 真实目录/文件对话框（portal 在嵌套会话用替身）、真实开机启动（写真实 Autostart）、真实 fcitx5 在设置/向导输入框的组字、全局快捷键实机更换（tasks 7.7）

## Next Step

- `pass`；pending_human 项在归档审批前由人完成并记入 test_report.md。
