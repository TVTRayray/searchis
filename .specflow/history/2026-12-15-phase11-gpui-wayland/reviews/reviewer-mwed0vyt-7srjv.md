# QA Report: reviewer-mwed0vyt-7srjv (settings-onboarding / G6)

## Verdict

`repair`（category: `implementation_defect`；两条 Finding，均为低成本文案/格式修改，无架构或需求冲突）

## Spec Coverage

- 设置视图 S1（八个入口：返回片段 + 七分节，全部设置项读写 core 并即时生效）
  - Evidence: settings.rs；嵌套 KWin `settings` 会话 64 PASS（本次复测）、`settingskga` 17 PASS（真实 KGlobalAccel，快捷键更换/冲突保留原值）；tests/settings_onboarding.rs 5 项；截图 evidence/settings-onboarding/（26 张）。
  - Result: pass
- 修改结果数场景（20→50，重启后仍为 50）
  - Evidence: settings 会话 “下一次检索窗口 shown=50、重启后仍 50”。 Result: pass
- 文件与导出（portal 目录选择、恢复默认、校验、模板目录只读+xdg-open、明文说明）
  - Evidence: settings 会话 export-dir-* / templates-open 各项 PASS。 Result: pass
- 备份与重置（敏感确认、估算、进度、导入校验/预览/Key 冲突、失败回滚文案、重置确认；后台线程）
  - Evidence: settings 会话 86 帧持续渲染、冲突取消/覆盖、AC-36 往返；core 回滚由 searchis-core 测试覆盖。 Result: pass（导出文件名见 F2）
- 关于并入设置；托盘 `--about/--settings` 定位分节
  - Evidence: settings 会话托盘命令定位项 PASS。 Result: pass
- 快捷键速查对话框（按类型分组、与绑定一致、Esc 关闭、“显示 / 隐藏”）
  - Evidence: shortcuts.rs 单元测试（SHORTCUTS 每项恰属一组）；settings 会话速查 7 组 39 项。键位取自 keys.rs `SHORTCUTS`，符合 proposal 决策“管理窗口快捷键（2026-11-13 人工确认）”。 Result: pass
- 6 步向导（FR-ONB-01～03，环境检查显示实测值、断点续接、完成/跳过才写完成时间）
  - Evidence: `onboarding` 会话 40 PASS（本次复测）；env_rows 单元测试覆盖 fake_input 不可用文案。 Result: pass
- AC-15 设置持久化、AC-36 往返、AC-37 恶意备份包
  - Evidence: settings 会话（逐条指纹 + 模板字节哈希；无效备份被拒）。 Result: pass

## Findings

- Severity: low
  - Category: `implementation_defect`
  - Expected: 人决定（proposal 决策节最新条目，2026-11-13）敏感正文文案统一为“隐藏”：详情按钮“隐蔽”→“隐藏”、遮挡面板“已安全隐蔽”→“已安全隐藏”。
  - Actual: 速查已改为“显示 / 隐藏”，但仍有：`detail_text.rs:154` 按钮“隐蔽”、`detail_text.rs:177` 与 `detail.rs:221` “敏感文本正文默认已安全隐蔽”、`detail.rs:219` aria_label “敏感文本正文已隐蔽”、`editing.rs:809` 注释“隐蔽”。
  - Reproduction / evidence: `grep -rn 隐蔽 crates/searchis-app tools/acceptance`；tools/acceptance 内无对应断言，仅 `shortcuts.rs:199` 单元测试断言速查不含“隐蔽”（可扩展为全 manager 目录文案常量）。
  - Required repair or decision: 上述四处文案改为“隐藏/已安全隐藏/已隐藏”（含 aria_label 与注释），补/改单元测试断言；如 G5b 单元测试或验收场景有字符串断言一并更新。

- Severity: low
  - Category: `implementation_defect`
  - Expected: PRD FR-DAT-01：导出文件名格式 `searchis-backup-YYYYMMDD-HHmmss.zip`（Tauri 版 src-tauri/src/commands.rs:724 使用本地时间 `%Y%m%d-%H%M%S`）。
  - Actual: `settings_text.rs:72-75` `backup_file_name` 生成 `searchis-backup-YYYY-MM-DD.zip`（UTC 日期，无时分秒），格式与时区均偏离 PRD；`settings/backup.rs:149` 使用该函数，单元测试 `backup_name_uses_the_utc_date` 固化了该偏离。
  - Reproduction / evidence: 读 settings_text.rs / PRD §7.8 FR-DAT-01；同日多次导出默认名相同（依赖不覆盖保护）。
  - Required repair or decision: 改为本地时间 `YYYYMMDD-HHmmss`（如需避免 chrono 依赖，可由平台/标准库取本地时区偏移；不得改动 searchis-core/platform 则在 app 内实现），同步更新单元测试。此项不涉及需求歧义（PRD 原文明确）。

- 观察项（不阻塞，不构成 repair 要求）
  - 复测环境：`/tmp` 为 tmpfs（7.7G，已用 6.1G，含约 70 个历史遗留的 `/tmp/searchis-accept.*` 目录），在此目录下 `settings` 会话的备份导出报 `EXPORT_FAILED`（`Disk quota exceeded`），连带 10 项失败并触发 300s 超时；改用 `TMPDIR=/dev/shm/...` 后 64/64 通过。属环境空间问题，不是代码缺陷。建议人清理遗留目录。
  - 验收脚手架：把 `TMPDIR` 指到 /home 文件系统时，嵌套 `kwin_wayland` 在 ~170 ms 内 SIGSEGV（exit 139），`run.sh` 对这类会话只打印 `kwin exit 139` 并以 `1 passed, 0 failed` 退出 0，没有 FAIL。建议后续让 run.sh 在会话 kwin 异常退出或结果为空时记 FAIL（当前只在 settings 超时场景记了 timeout）。本 slice 的 allowed_paths 包含 tools/acceptance，可在修复轮顺带处理，也可另案。
  - 文案范围：已无 G6 范围外的“隐蔽”文案残留（除上面 Finding）。

## 对 implementer unresolved_issues 的核对

1. 行为选择 (a)～(d)（人已在 proposal 决策节确认，不再待决；以下仅记事实与影响）：
   - (a) 向导仅默认入口：PRD FR-ONB-01 写“首次启动且本地不存在 onboardingCompletedAt 时应展示”，未区分入口；Tauri 版 `src/` 只有 `onboardingCompletedAt: null` 配置字段，无向导 UI 可对照。影响：`--background` 开机启动首次不弹窗，用户首次手动打开管理窗口时才见向导。
   - (b) core 默认 `launchAtLogin=true`（searchis-core/src/model.rs:256，Tauri `src/App.tsx:41` 同），PRD FR-SET-02 只要求以实际文件状态回填、切换失败恢复；未要求首次运行自动创建条目。影响：默认值 true 与开关实际显示 false 并存，用户需手动打开。
   - (c) PRD AC-36 要求“分组、条目元数据与模板文件（含回收站）全部恢复，文件 SHA-256 与导出前一致”，未要求恢复后库与导出时整体相等；core 导入为合并语义。影响：验收口径与 AC-36 文字一致，示例数据残留不违反该条。
   - (d) PRD FR-SET-01/FR-SET-02 未规定快捷键输入框的提交时机；Tauri `SettingsView.tsx:352` 为每次 onChange 提交。影响：行为差异仅在交互（Enter/按钮提交），避免逐字符注册；已在 settingskga 会话验证提交与冲突保留原值。
2. 导出默认文件名：UTC `YYYY-MM-DD` 不符合 PRD FR-DAT-01（应为本地 `YYYYMMDD-HHmmss`）→ 见 Finding 2。
3. searchis-platform ipc 偶发失败复测：`cargo test --workspace` 连续 9 次（含 1 次完整输出）全部通过；`cargo test -p searchis-platform --lib ipc` 15 次 + 在满核 CPU 空转负载下（`--test-threads=16`）25 次，共 40 次全部通过，复现率 0/49。代码审读：两个失败测试用各自 `tempfile::tempdir()`，不读写 `XDG_RUNTIME_DIR`/环境变量，因此“共用环境变量”的猜测不成立；`serve()` 在线程中 accept，`send_to` 读写超时 2 s（`IO_TIMEOUT`），首轮失败发生在刚完成大规模编译之后，疑为该时刻系统高负载/`/tmp` 压力（与上面 tmpfs 配额问题同窗）导致 2 s 超时或 tempdir 创建失败，属环境性偶发，本 slice 未改 searchis-platform（`git status` 无改动）。未复现故无法确认，建议保留观察。
4. `host/ime-data-untouched` FAIL：宿主有常驻 `/usr/bin/fcitx5`（pid 1009）；变动路径为 `~/.config/fcitx5`、`conf/notifications.conf`、`profile`、`~/.local/share/fcitx5/rime/rime_ice.userdb`，均为宿主 fcitx5 进程自身的运行期写入，其余会话均只读其拷贝。结论：确为宿主 fcitx5，与 G3～G5b 记录一致，非本 slice 行为。

## Tests Reviewed

- `cargo test --workspace`：连续 9 次通过（searchis-core 219 passed/1 ignored、platform 42+4+1、app 98+4+5+6+3）。
- `cd src-tauri && cargo test`：11 passed。
- `tools/acceptance/run.sh --ime`（默认 /tmp）：首次因 `/tmp` 配额 `Disk quota exceeded` 中止；改 `TMPDIR` 到 /home 后 kwin 崩溃的三个会话无结果；其余会话（main/ime/app/quick/perf/manager/editing）全部 PASS，唯一 FAIL 为 host/ime-data-untouched（见上）。
- 单会话复跑（均 `--no-build`，release 二进制）：`onboarding` 40 passed（/tmp）、`settingskga` 17 passed、`kglobalaccel` 12 passed、`settings` 64 passed（`TMPDIR=/dev/shm`，/tmp 下因空间不足失败，见观察项）。
- 未执行：未在真实会话注入按键、写剪贴板、注册快捷键或写 Autostart。

## Design Conformance

基准：artifacts/phase11/reference/settings-{light,dark}.png、evidence/settings-onboarding/（浅/深各 13 张）、docs/design/visual-qa-checklist.md、design-tokens.md。

- [x] pass 设置视图分节结构与基准截图一致（返回片段 + 七分节，左栏导航、右侧滚动卡片）
- [x] pass 外观主题三张选项卡展示名“浅色 植物 / 深色 暖炭 / 跟随系统”（settings_text.rs 单元测试）
- [x] pass 浅/深两套主题下各分节、向导六步、速查对话框截图均已生成并对照基准（evidence/settings-onboarding/）
- [x] pass 备份与重置分节的危险操作（重置示例数据）使用危险按钮并有确认对话框
- [x] pass 速查对话框按“检索窗口 通用/文本片段/文件模板、管理窗口 导航/文本片段/文件模板/分组”七组列出，Esc 关闭
- [x] pass 不使用毛玻璃/backdrop；表面不透明（与既有 style.rs/theme.rs 一致）
- [x] pass token 合规：新增 G6 文件取色经 `active_tokens(cx)`，未发现业务组件内的硬编码颜色/圆角（settings.rs、onboarding.rs、shortcuts.rs 以 `t.*`、`style::` 取值）
- [x] pass 可访问性：设置项带 aria_label/Role；Tab 可达主题卡片，Enter/Space 选择；敏感内容不进入可见/无障碍文本（G6 范围）
- [x] pass 键盘：Esc 返回、Ctrl+/、F1 打开速查、下拉 Enter 展开 + ↑/↓ + Enter
- [ ] repair 敏感正文文案统一为“隐藏”（Finding 1，G5b 遗留文案）
- [ ] repair 导出默认文件名格式（Finding 2，PRD FR-DAT-01）
- pending_human 实机：浅/深实机截图对照、KDE 真实目录/文件对话框（portal 在嵌套会话用替身）、真实开机启动（写真实 Autostart）、真实 fcitx5 在设置/向导输入框的组字、全局快捷键实机更换（tasks 7.7）

## Next Step

- `repair` → 仅处理上面 Finding 1、Finding 2（观察项可选），修复后重跑 `cargo test -p searchis-app`、`cargo test --workspace` 与 `tools/acceptance/run.sh --only settings`（建议 `TMPDIR=/dev/shm/...`）
- 无需人类决策；pending_human 项在归档审批前由人完成并记入 test_report.md
