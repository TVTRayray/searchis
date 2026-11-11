# Delta Spec: formatted-copy-export

> Change: `phase11-gpui-wayland`
> Status: `draft`
> 既有 domain 修改：剪贴板持有由 `wayland-platform`（G2）实现，`quick-search`（G4）与 `snippet-editing`（G5b）接线。契约：[`contracts/31-wayland-platform.md`](../contracts/31-wayland-platform.md)、[`contracts/33-quick-search.md`](../contracts/33-quick-search.md)。
> 原因：运行环境改为 KDE Wayland（A-01、FR-FMT-01 v0.5、D-21）。其余带格式复制规则（Markdown、xlsx、其他文件、计数、导出）不变。

## ADDED Requirements

### Requirement: Searchis 持有 Wayland 剪贴板

带格式复制必须（MUST）由 Searchis 通过 `ext_data_control_v1` 持有剪贴板：一次提供该文件类型的全部 MIME 格式（Markdown：`text/html` 与纯文本；xlsx：`XML Spreadsheet`、`text/html` 与 TSV 纯文本；其他文件：`text/uri-list`、`x-special/gnome-copied-files` 与纯文本）；在合成器确认选区后才返回成功；按请求的 MIME 类型经管道提供数据，不受单次传输大小限制；被其他程序接管后释放数据。协议不可用或写入失败时返回 `FORMAT_COPY_FAILED` 且不计数。文本片段的复制同样经该持有者写入纯文本格式。Searchis 退出后富文本丢失属已接受限制。

#### Scenario: 其他程序接管剪贴板

- **GIVEN** Searchis 正持有带格式复制的数据
- **WHEN** 其他程序写入剪贴板
- **THEN** Searchis 收到取消事件并释放数据

#### Scenario: xlsx 格式集合

- **GIVEN** 一个 5,000 单元格以内的 xlsx 模板
- **WHEN** 用户在检索窗口对它按 Enter
- **THEN** 另一客户端可列出 `XML Spreadsheet`、`text/html` 与纯文本格式，且使用次数增加 1

## REMOVED Requirements

### Requirement: Searchis 持有 X11 剪贴板选区

移除原因与兼容/迁移策略：v0.5 不再支持 X11 会话（A-01、D-19），X11 CLIPBOARD 选区持有（TARGETS、TIMESTAMP、INCR、SelectionClear）随 `src-tauri` 一并删除，由上方“Searchis 持有 Wayland 剪贴板”取代；无数据迁移。
