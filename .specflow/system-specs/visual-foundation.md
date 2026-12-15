# System Spec: visual-foundation

## Requirements

### Requirement: 不透明主题，无玻璃效果

所有窗口与表面必须（MUST）不透明，不得使用任何模糊或背景效果（gpui `WindowBackgroundAppearance::Blurred`、`ext-background-effect`、KDE blur 协议）；管理窗口与对话框背景不透明；检索窗口（layer-shell 覆盖层）使用透明窗口背景仅用于显示 26px 圆角与阴影，内容表面不透明。

#### Scenario: 机械检查无玻璃残留

- **GIVEN** 本 change 的 UI slice 实现完成
- **WHEN** 执行 `grep -rnE "Blurred|background_effect|blur|glass|Figtree|HeaderBar" crates/searchis-app/src`
- **THEN** 无任何结果（含注释）

### Requirement: 植物 / 暖炭双主题 token

`crates/searchis-app` 的主题模块中，浅色“植物”与深色“暖炭”的 token 取值必须（MUST）与 `docs/design/design-tokens.md` 颜色表逐项一致，并包含高亮色、文件类型色、语法高亮色、形状、字体与颗粒不透明度 token；gpui-kit 主题由这些 token 配置；业务组件不得出现硬编码颜色。

#### Scenario: 切换主题仅改变颜色

- **GIVEN** 管理窗口已打开
- **WHEN** 用户在“浅色 植物”“深色 暖炭”“跟随系统”之间切换
- **THEN** 颜色按 token 表变化，圆角、字体、布局不变，且无白闪

#### Scenario: 首帧主题正确

- **GIVEN** 上次主题为“深色 暖炭”
- **WHEN** 应用重启
- **THEN** 首帧即按深色渲染，不闪烁到浅色

#### Scenario: token 一致性测试

- **GIVEN** `docs/design/design-tokens.md` 颜色表
- **WHEN** 运行主题模块的单元测试
- **THEN** 两套主题的每个颜色 token 与文档取值逐项相等

### Requirement: 共享形状、字体与纹理

两套主题必须（MUST）共用：窗口 26px、卡片与代码块 18px、列表行 14px、输入框/按钮/快捷键标签/徽标胶囊形；标题字体 Playfair Display（仅 18px 及以上标题，中文不加斜体），正文 Source Sans 3，等宽 JetBrains Mono；字体文件随可执行文件发货并在启动时注册，中文回退系统 Noto CJK；窗口背景有不参与命中测试的纸张颗粒层。

#### Scenario: 字体真实加载

- **GIVEN** 目标机未额外安装 Playfair Display、Source Sans 3
- **WHEN** 打开管理窗口详情区
- **THEN** 标题与正文使用随包字体渲染，中文回退到系统 Noto CJK

### Requirement: 控件与动效规范

输入框必须（MUST）为填充底、无边框、焦点时 2px 强调色光环带偏移；主按钮实心、次要按钮描边、每个界面最多一个主按钮；图标使用 lucide 图标集、描边 1.5。检索窗口选中/悬停过渡不超过 150 ms、弹出不超过 200 ms；管理窗口悬停不超过 300 ms ease-out；列表不做卡片上浮；KDE 动画速度设置为 0（`kdeglobals` 的 `AnimationDurationFactor=0`）时关闭非必要动画。

#### Scenario: 减少动态效果

- **GIVEN** KDE 动画速度设置为 0
- **WHEN** 用户在检索窗口上下移动选中项
- **THEN** 选中态即时切换，无过渡动画

### Requirement: HeaderBar 按钮迁移到左栏底部

管理窗口不得（MUST NOT）有独立的顶部按钮栏；快捷键速查、主题切换、设置三个按钮横向排列于管理窗口左栏底部，行为与 Tauri 版一致；左栏标题旁不出现重复的设置按钮。

#### Scenario: 左栏底部按钮可用

- **GIVEN** 管理窗口已打开
- **WHEN** 用户依次点击左栏底部三个按钮
- **THEN** 分别打开快捷键速查、切换主题、打开设置

### Requirement: 主题展示名

设置中的主题名称必须（MUST）显示为“浅色 植物”“深色 暖炭”“跟随系统”；存储值仍为 `light`/`dark`/`system`，不迁移数据。

#### Scenario: 旧设置保持有效

- **GIVEN** 升级前设置 `theme=dark`
- **WHEN** 升级后打开设置
- **THEN** 选中项显示“深色 暖炭”，存储值仍为 `dark`

### Requirement: 主题对比度达标

浅色与深色下正文、muted 文字、选中态文字、主按钮文字的对比度必须（MUST）满足 WCAG AA（正文 ≥ 4.5:1），复核数值写入 result 证据。

#### Scenario: 对比度复核

- **GIVEN** 两套主题 token 已落地
- **WHEN** 用工具测量上述四类文字与其背景
- **THEN** 全部 ≥ 4.5:1，数值记录在实现 result 中
