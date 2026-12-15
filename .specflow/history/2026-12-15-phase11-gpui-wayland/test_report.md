# Test Report

> Runtime 必须在归档前确认本文件包含本次 change 的实际测试命令和结果。
> 收尾检查由主控于 2026-11-13 在提交 11570cb（分支 gpui）上运行；以下为实际输出摘录。

## Commands

- `cargo test --workspace`
- `tools/acceptance/run.sh`（私有 D-Bus + 嵌套 `kwin_wayland --virtual`，全部默认场景）
- `cd src-tauri && cargo test`：不再适用，src-tauri/ 已由 tauri-retirement（G7）删除，测试命令已从 config.yaml 移除

## Results

### cargo test --workspace（exit 0；合计 380 passed, 0 failed, 1 ignored）

```
HEAD 11570cb
$ cargo test --workspace
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 98 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.81s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 213 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 16.42s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.16s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.36s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
exit 0
```

### tools/acceptance/run.sh（exit 1；450 passed, 1 failed, 2 notes）

```
NOTE unauthorized/kwin-does-not-gate - KWin 6.8.1 offers fake_input without a .desktop grant (expected platform fact; degrade path covered by paster unit tests)
NOTE unauthorized/injection-accepted - ungranted executable: PASTE ok / PASTER_STATUS Ready
FAIL host/ime-data-untouched - user fcitx5/Rime files changed during the run: /home/ray/.local/share/fcitx5/rime/rime_ice.userdb/010566.log 
===== summary: 450 passed, 1 failed, 2 notes, total 255978 ms
run.sh exit 1
```

唯一 FAIL `host/ime-data-untouched`：宿主真实会话的 fcitx5/Rime 用户词库（`rime_ice.userdb`）在运行期间被宿主自身的 fcitx5 写入，与 G3～G7 各轮记录一致，非嵌套会话或本 change 所致；`--only packaging` 等单场景中该项为 PASS。是否接受由人在验收时确认。

## Pending human（实机，未自动化）

- 汇总自各 QA 报告的 `pending_human` 项，见 READY FOR HUMAN ACCEPTANCE 汇报；tasks 8.5：真实会话安装后验证 Alt+O、托盘、自动粘贴。
