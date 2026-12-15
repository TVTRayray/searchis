# Delta Spec: app-architecture

> Change: `phase11-gpui-wayland`
> Status: `draft`
> G1。详细契约：[`contracts/30-app-architecture.md`](../contracts/30-app-architecture.md)，实现与 QA 必读。
> PRD：A-18、D-19；宪法 §3（v0.5）。

## ADDED Requirements

### Requirement: 三层 Cargo workspace

仓库根目录必须（MUST）是一个 Cargo workspace，包含 `crates/searchis-core`（领域、存储、检索、模板、备份、格式转换、校验、错误、日志）、`crates/searchis-platform`、`crates/searchis-app`；`searchis-core` 不得依赖 gpui、gpui-kit、wayland 协议或 zbus 等 UI/平台库；依赖方向只能是 app → platform → core 与 app → core。

#### Scenario: core 不含 UI 与平台依赖

- **GIVEN** workspace 已建立
- **WHEN** 执行 `cargo tree -p searchis-core -e normal`
- **THEN** 输出中不出现 `gpui`、`gpui-kit`、`wayland-client`、`zbus`、`tauri`

### Requirement: 平台能力以端口注入业务层

业务层使用的全部平台能力（纯文本剪贴板写入、多格式剪贴板持有、自动粘贴注入、外部打开文件、开机启动、全局快捷键注册）必须（MUST）以 `searchis_core::ports` 中的 trait 表达；业务层测试使用替身实现，不访问真实桌面。

#### Scenario: 替身驱动业务测试

- **GIVEN** 粘贴注入端口的替身返回“不可用”
- **WHEN** 业务层执行一次请求自动粘贴的复制
- **THEN** 结果为仅复制（degraded），使用次数只增加 1，且测试不需要显示服务器

### Requirement: 既有数据零迁移

新架构必须（MUST）以与 Tauri 版相同的路径解析规则定位数据库、`0600` 密钥文件、`templates/` 目录、设置与日志，并直接打开 Tauri 版创建的数据；不得修改 Schema，不得要求用户迁移或导出再导入。

#### Scenario: 打开 Tauri 版数据

- **GIVEN** 一份由迁移前代码创建的数据目录（含分组、文本片段、文件模板、设置）
- **WHEN** `searchis-core` 以相同的 XDG 环境打开它
- **THEN** 条目数、分组树、设置与模板文件哈希与创建时一致，且没有发生 Schema 迁移

### Requirement: 依赖版本锁定

gpui-kit 与其 gpui 快照必须（MUST）以确切版本（`=`）声明，`Cargo.lock` 纳入版本控制；依赖源的特殊处理（如镜像同步滞后）必须以项目级 `.cargo/config.toml` 记录并说明原因。

#### Scenario: 锁定检查

- **GIVEN** workspace `Cargo.toml`
- **WHEN** 检查 gpui-kit 依赖声明
- **THEN** 版本要求以 `=` 开头，且 `Cargo.lock` 中只有一个对应版本

### Requirement: 迁移期回归对照

在 `tauri-retirement` 完成前，`src-tauri/` 必须（MUST）改为依赖 `searchis-core` 并保持 `cd src-tauri && cargo test` 全部通过，Tauri 版运行行为不变。

#### Scenario: Tauri 版测试仍通过

- **GIVEN** 业务模块已迁入 `searchis-core`
- **WHEN** 执行 `cd src-tauri && cargo test` 与 `cargo test -p searchis-core`
- **THEN** 两者全部通过，迁移前后的测试用例数量不减少

## Non-goals and Risks

- 非目标：不改变任何业务行为与 service API 语义；不实现任何 UI 或 Wayland 能力。
- 风险与待决事项：rsproxy 镜像缺少 gpui-fast 0.1.14 导致 `test-support` 无法解析，需在本 slice 以项目级配置解决或记录替代方案。
