# Sync Report

## app-architecture
- ADDED 三层 Cargo workspace
- ADDED 平台能力以端口注入业务层
- ADDED 既有数据零迁移
- ADDED 依赖版本锁定
- ADDED 迁移期回归对照

## app-shell
- ADDED 单进程常驻生命周期
- ADDED 应用命令接线
- ADDED 主题首帧与跟随系统
- ADDED 检索窗口唤起延迟
- ADDED Tauri 版视觉基准

## formatted-copy-export
- ADDED Searchis 持有 Wayland 剪贴板
- REMOVED Searchis 持有 X11 剪贴板选区

## groups-language
- MODIFIED 文本片段语言与高亮

## manager-window
- ADDED 管理窗口三栏骨架
- ADDED 回收站视图
- ADDED 管理窗口键盘操作
- ADDED 敏感正文遮挡

## quick-search
- ADDED LayerShell 检索窗口
- ADDED 输入法组合态保护
- ADDED 自动粘贴时序
- ADDED 检索窗口功能对等

## settings-backup
- MODIFIED 关于并入设置

## settings-onboarding
- ADDED 设置视图对等
- ADDED 首次使用向导（Wayland）
- ADDED 快捷键速查

## snippet-editing
- ADDED 文本片段编辑表单
- ADDED 正文按字节保真
- ADDED 文件模板详情与导入界面
- ADDED 对话框

## tauri-retirement
- ADDED 单一 Rust 构建
- ADDED 发布产物
- ADDED 验收体系切换

## visual-foundation
- MODIFIED 不透明主题，无玻璃效果
- MODIFIED 植物 / 暖炭双主题 token
- MODIFIED 共享形状、字体与纹理
- MODIFIED 控件与动效规范
- MODIFIED HeaderBar 按钮迁移到左栏底部

## wayland-platform
- ADDED 常驻自动粘贴设备
- ADDED Wayland 剪贴板持有者
- ADDED KGlobalAccel 全局快捷键（进程内 D-Bus）
- ADDED 系统托盘
- ADDED 单实例与命令行控制
- ADDED 运行环境能力检测
- ADDED 隔离验收运行器
