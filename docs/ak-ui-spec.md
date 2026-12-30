# AK/UI 本地视觉与动效设计规范

## 1. 文档元信息、覆盖范围与再次沉淀规则

- **来源站点**：`https://ak-ui.yyj.moe/`（`@yunyoujun/ak-ui`，v1.0.0 稳定 CSS Core / v1.1.0 文档与 `/site` 控制器，MIT 许可）
- **源码仓库**：`https://github.com/YunYouJun/ak-ui`
- **样式表源**：`/assets/style.Yhd6W1Oq.css`（276,852 字符，含 188 个 `--ak-*` 变量、434 个总自定义属性、32 条 `@font-face`、45 组 `@keyframes`）
- **沉淀日期**：`2026-12-30`
- **适用项目**：`agy-notif-bar`（Windows 11 原生 Win32 + Direct2D + DirectWrite 常驻通知侧边栏）

### 1.1 已完整沉淀范围

| 类别 | 已收录页面 / 模块 |
| --- | --- |
| 设计指南 | `/guide/design-language`、`/guide/quality`、`/guide/ai-skill`、`/guide/tokens` |
| 主题变量 | 核心 `:root` `--ak-*` 全部 Token、浅色 `.ak-home` / 文档 Chrome 变量、暗色 `.dark` / `.dark .ak-home` 变量 |
| 排版与字阶 | 字体栈（Google Fonts / 本地 Inter / 官方站风格参考字体）、字号/字重/行高/字距/数值对齐 |
| 动效系统 | 全部 45 组 `@keyframes` 原文、时长 Token、贝塞尔曲线、错峰节奏、`prefers-reduced-motion` 降级契约 |
| 核心组件 CSS | `.ak-notice`、`.ak-button`、`.ak-command`、`.ak-action`、`.ak-entry-card`、`.ak-module-card`、`.ak-tag`、`.ak-status`、`.ak-tabs`、`.ak-segmented`、`.ak-dialog`、`.ak-popover`、`.ak-tooltip`、`.ak-progress`、`.ak-divider`、`.ak-screen`、`.ak-card`、`.ak-field`/`.ak-choice`/`.ak-slider`、`.ak-nav`/`.ak-news-list`、`.ak-gauge`、`.ak-loading*`、滚动条规则 |
| 几何与纹理 | 单/双切角公式、斜切边、三角角标、八/六边形、硬/柔阴影、斜纹、技术网格、刻度尺、准星括号、扫描线、扫光、快门遮罩 |

### 1.2 尚未展开沉淀的边缘范围

以下模块目前仅记录概览或部分变量，未完整导出全部细粒度 CSS 与 JS 控制器：

- `/components/ak-site`：官网 6 段式滚动控制器与全屏导航布局细节
- `/components/ak-object`：3D 立方体（`.ak-cube` / `.ak-face`）完整面样式
- `/components/ak-media`：拍立得画册（`.ak-media--album` / `--layered`）完整布局
- `/components/ak-level` 与 `/components/ak-san`：全部细分变体与状态 CSS
- `/components/ak-slot` 与 `/components/ak-item`：完整卡片 CSS（当前仅记录核心结构与交互态）
- `/showcase/website`：粒子场 JS 控制器参数

### 1.3 使用与再次沉淀协议

1. **优先读本地**：后续每次调整本仓库 UI 外观或动效时，先读取本文档（`docs/ak-ui-spec.md`），**不要主动打开浏览器**重复查阅 `https://ak-ui.yyj.moe/`。
2. **不足先通知**：若新需求涉及上述「尚未展开沉淀的边缘范围」、需要核查原站新增组件/版本变更，或本地规范缺少精确数值，必须先向用户明确说明：**「本地规范信息不够（指出具体缺失项），需要打开浏览器再次沉淀」**。
3. **获准后回写**：经用户确认后再打开浏览器抓取缺失项，并将新规则同步补充回写到本文档（更新覆盖范围与沉淀日期）。

---

## 2. 设计契约、风格强度与反模式

> 来源：`/guide/design-language`、`/guide/quality`、`/guide/ai-skill`

### 2.1 三档风格强度（与亮/暗主题正交）

| 强度 | 适用场景 | 核心特征与边界 |
| --- | --- | --- |
| `accent` | 博客、品牌站、已有成熟设计系统 | 保留宿主布局与品牌身份；只加入 Token、语义信号、醒目操作标题、可见焦点与克制元信息；每个组件最多一种切角或线条处理 |
| `system`（默认） | 后台、工具、Web/桌面应用 | 完整应用表面层级、非对称强调、切角几何、密集但清晰的元信息、功能信号与明确交互反馈 |
| `terminal` | 专题页、沉浸式终端、展示项目 | 重组构图并引入指令平面、运行数据、透视、视差或分阶段动效；窄屏需重新组织，不可直接缩小控制室 |

- **本项目定位**：主体采用 **`system`** 强度（纸面浅色表面 + 语义色条 + 切角卡片 + 紧凑等宽元信息）；顶栏石墨计数舱（`#242A31`）与收起/展开、新通知入场等局部动效克制借用 **`terminal`** 语义。

### 2.2 六大核心设计原则

1. **先建立层级，再添加装饰**
   - 每个区域明确唯一主操作或主数值、支撑上下文和低调元信息。
   - 先用尺寸、字重、对比度、对齐和留白建立层级，再考虑边框或辉光。
   - 短标签、标识符、计数、时间戳、进度和状态文字必须传达**真实信息**，禁止为营造氛围添加无意义编号。
2. **使用有目的的非对称几何**
   - 优先使用矩形模块、切角、错位线条、阶梯边缘或单一倾斜轴。
   - 即使可见形状被切角/裁切，**点击命中区仍保持矩形且足够大**。
   - 圆角卡片、统一胶囊形状、柔和悬浮阴影、等间距通用仪表盘方块不应占主导（必要控件允许 `2px` 小圆角）。
3. **让颜色表达功能**
   - 大面积使用纸面色、石墨色、黑、白和低饱和灰。
   - 语义分配：青/蓝 = 信息，黄 = 操作或警告，橙 = 局部强调，绿 = 成功，红 = 危险。
   - **非颜色冗余**：颜色变化必须同时配合标签文字、图标、图案（如星级/代号）或几何变化。
   - 辉光仅用于局部反馈（激活/聚焦），不作永久背景效果。
4. **用排版承载结构**
   - 主中文操作标题在条件允许时可使用粗衬线或高字重展示字体；正文与控件使用中性无衬线；标识符、运行数据和对齐数值使用等宽字体。
   - 官网风格的导航/内容展示优先使用窄体无衬线主标签 + 较小的补充标签，**不要**把粗衬线规则推广到所有标题。
   - 操作标签简短，数字清晰（`tabular-nums`），元信息适当加字距；**避免每一行都使用大写、斜体、等宽或加字距**。
5. **通过表面建立层次，避免堆叠装饰**
   - 可组合纸面亮色表面与石墨暗色表面，用醒目分隔线、小幅错位和受控阴影建立层次。
   - **不要在同一元素上同时叠加多重边框、渐变、噪点、辉光与浮雕**。
6. **让交互反馈明确**
   - 悬停、按压、选中、加载、焦点状态应**至少改变信号、位置、填充、线条或标签中的两项**。
   - 过渡快速利落；键盘焦点必须可见且不被裁切隐藏。
   - 将**控件反馈**、**区块入场**、**环境动效**三类时长与机制分开处理，并尊重减弱动效（`prefers-reduced-motion` / 系统动效开关）。

### 2.3 布局、无障碍与原创性边界

- 相关数据对齐到稳定网格，仅为主要操作或焦点对象打破网格。
- 即使布局密集，可点击/触控目标应尽可能靠近 `44 × 44` CSS px 参考标准（桌面极紧凑辅助按钮至少保留清晰矩形外扩命中区）。
- 浮层应位于带变换的祖先层之上，避免裁切。
- 缩放/高 DPI 下文字与控件保持清晰可读；检查空内容、长内容、加载、错误、禁用、选中、悬停、按压等状态。
- **原创性边界**：不复制或抓取游戏 Logo、角色立绘、界面纹理、截图、音频或拆包素材；不逐像素复刻具名游戏界面；移除样式后仍应能识别为本项目自身产品。

### 2.4 反模式清单（Anti-patterns）

- 只用黑底 + 青边 + 满屏永久辉光冒充工业风。
- 每个元素都切角、倾斜、编号，或全部行都用大写 + 等宽字体。
- 装饰性运行数据抢占真实通知内容的注意力。
- 用“游戏式高密度”为过小的文字和难以点击的控件辩解。
- 直接覆盖品牌或语义色（危险/警告/成功/焦点）导致含义或对比度丢失。
- 把桌面控制室布局直接等比缩小到窄侧边栏导致溢出或不可读。
- 堆叠边框 + 渐变 + 噪点 + 永久辉光。
- 动效无降级开关，或所有动效混用同一种慢速曲线。

### 2.5 双语微文案规范

- **双层标签**：英文等宽大写 Eyebrow / Code 负责定位通道与类型（如 `PRTS // NOTIF`、`RI // 已完成`、`CAUTION // 待审批`、`READ // 已完成`、`PREVIEW / BUTTON/BASE`），中文粗体负责可读主标题。
- **动词优先短标签**：操作按钮保持简短明确（如 `自动跳转`、`清空`、`开始行动`、`部署完成`、`已读` / `未读`）。
- **语义前缀**：`RI / INFO`（信息）、`CAUTION`（警告/待审批）、`PRTS / ERR`（错误/危险）、`STANDBY`（待机/全部已读）、`UNREAD`（未读）。

---

## 3. 完整色彩与双主题 Token 体系

### 3.1 核心 `:root` Token（基础色板、语义、稀有度、职业、终端）

#### 原始色板（`--ak-color-*`）
| Token | 值 | 说明 |
| --- | --- | --- |
| `--ak-color-white` | `white` (`#FFFFFF`) | 纯白 |
| `--ak-color-black` | `black` (`#000000`) | 纯黑 |
| `--ak-color-low` | `#9c9c9c` | 1 星 / 禁用灰 |
| `--ak-color-basic` | `#d8dd5a` | 2 星黄绿 |
| `--ak-color-primary` | `#4aabea` | 3 星 / 默认信息蓝 |
| `--ak-color-secondary` | `#cfc2d1` | 4 星淡紫灰 |
| `--ak-color-advanced` | `#f1c644` | 5 星 / 操作与警告金黄 |
| `--ak-color-accent` | `#f6540e` | 6 星 / 局部强调橙 |
| `--ak-color-blue` | `#2bf` (`#22BBFF`) | 高亮青蓝 |
| `--ak-color-yellow` | `#ffd802` | 高对比警告黄 |
| `--ak-color-dark-blue` | `#0075a8` | 深海蓝（浅底高对比文字/开关） |
| `--ak-color-light-blue` | `#3ff7ff` | 极亮青 |
| `--ak-color-gray` | `#313131` | 深灰 |
| `--ak-color-dark` | `#222` (`#222222`) | 炭黑 |

#### 语义表面与文字（`--ak-surface-*` / `--ak-text-*`）
| Token | 值 | 说明 |
| --- | --- | --- |
| `--ak-surface-canvas` | `#111315` | Core 默认画布（深石墨） |
| `--ak-surface-panel` | `#fdfdfbe6` | 亮纸面面板（90% 不透明） |
| `--ak-surface-muted` | `#ebecebe6` | 弱化灰纸面（90% 不透明） |
| `--ak-surface-raised` | `#424242eb` | 抬升深灰面板（92% 不透明） |
| `--ak-surface-inverse` | `#17191b` | 深色反向表面 |
| `--ak-text-primary` | `#f8f8f5` | 深底主文字 |
| `--ak-text-secondary` | `#f8f8f5ad` | 深底次文字（68% 不透明） |
| `--ak-text-inverse` | `#1b1d1f` | 亮底主文字 |

#### 语义信号色（`--ak-signal-*`）
| Token | 引用 / 值 | 含义 |
| --- | --- | --- |
| `--ak-signal-info` | `var(--ak-color-primary)` (`#4aabea`) | 信息 / 已完成 |
| `--ak-signal-action` | `var(--ak-color-advanced)` (`#f1c644`) | 操作 / 警告 / 待审批 |
| `--ak-signal-accent` | `var(--ak-color-accent)` (`#f6540e`) | 局部强调 / 校验错误 |
| `--ak-signal-success` | `#46c47c` | 成功 / 同步正常 |
| `--ak-signal-danger` | `#e33b3b` | 危险 / 错误 |
| `--ak-signal-disabled` | `var(--ak-color-low)` (`#9c9c9c`) | 禁用 / 离线 / 已读弱化 |

#### 终端四表面与强调色（`--ak-terminal-*`）
| Token | 值 |
| --- | --- |
| `--ak-terminal-paper` | `var(--ak-surface-panel)` (`#fdfdfbe6`) |
| `--ak-terminal-muted` | `var(--ak-surface-muted)` (`#ebecebe6`) |
| `--ak-terminal-dark` | `#424242e6` |
| `--ak-terminal-cyan` | `#05a7dce6` |
| `--ak-terminal-accent` | `#ff5e19` |

#### 稀有度（`--ak-rarity-1..6`）与八职业代表色（`--ak-role-*`）
- 稀有度：`1=#9c9c9c`、`2=#d8dd5a`、`3=#4aabea`、`4=#cfc2d1`、`5=#f1c644`、`6=#f6540e`（复用基础色板，必须配合星级/文字）。
- 职业色：先锋 `vanguard=#f5bd38`、近卫 `guard=#ed5265`、重装 `defender=#528cff`、狙击 `sniper=#a1b760`、术师 `caster=#b58aff`、医疗 `medic=#68d5ba`、辅助 `supporter=#ed91bd`、特种 `specialist=#ff9445`。

### 3.2 浅色纸面主题完整 Token（`.ak-home` 浅色 + 文档 `:root`）

> 本项目当前浅色模式（方案 C1）核心依据。

#### `.ak-home` 浅色变量
| Token | 值 | 用途 |
| --- | --- | --- |
| `--home-bg` | `#e9ebe7` | 主画布纸面灰白底 |
| `--home-paper` | `#f3f4ef` | 亮纸面块 / 反色字 |
| `--home-ink` | `#111315` | 最深墨黑 / 黄底文字 / 页脚底 |
| `--home-panel` | `#202428` | 深石墨展示面板底 |
| `--home-text` | `#171a1d` | 主文字 |
| `--home-lead` | `#30363a` | 导语文字 |
| `--home-copy` | `#454d52` | 正文段落 |
| `--home-muted` | `#596167` | 次要元信息 / 标签 |
| `--home-subtle` | `#626a70` | 辅助说明 |
| `--home-border` | `#aeb4af` | 主结构分隔线与描边 |
| `--home-grid-line` | `#11131517` | 技术网格线（~9% 黑） |
| `--home-blue` | `#007aa8` | 浅底高对比青蓝信号 |
| `--home-yellow` | `#ffd802` | 高对比警告黄 / 主按钮底 |
| `--home-accent-text` | `#806c00` | 浅底可读暗金黄文字 |
| `--home-orange` | `#c33e05` | 浅底高对比橙强调 |
| `--home-action-hover-bg` | `#111315` | 按钮悬停反转底 |
| `--home-action-hover-text` | `#f3f4ef` | 按钮悬停反转字 |
| `--home-footer-bg` | `#111315` | 页脚背景 |
| `--home-footer-text` | `#f3f4ef` | 页脚文字 |

#### 文档 Chrome 浅色变量（`:root`）
| Token | 值 |
| --- | --- |
| `--vp-c-brand-1` / `-2` / `-3` | `#006d8f` / `#007fa3` / `#0083a8` |
| `--vp-c-brand-soft` | `#0083a81f` |
| `--vp-c-bg` / `-alt` / `-elv` / `-soft` | `#e9ebe7` / `#e1e4df` / `#f5f6f2` / `#dce0da` |
| `--vp-c-text-1` / `-2` / `-3` | `#171a1d` / `#4c5459` / `#6d757a` |
| `--vp-c-divider` / `--vp-c-gutter` | `#c3c8c3` / `#d7dbd6` |
| `--vp-c-default-1` / `-2` / `-3` / `-soft` | `#24282b` / `#51585d` / `#727a7f` / `#11131512` |
| `--ak-doc-yellow` / `--ak-doc-highlight` | `#806c00` / `#ffd802` |
| `--ak-doc-blue` / `--ak-doc-orange` | `#006d8f` / `#c33e05` |
| `--ak-doc-ink` / `--ak-doc-paper` | `#111315` / `#f3f4ef` |
| `::selection` | `color: #111315; background: #ffd802` |

### 3.3 暗色石墨主题完整 Token（`.dark` + `.dark .ak-home`）

| 角色 | 浅色值 | 暗色值（`.dark`） |
| --- | --- | --- |
| `--home-bg` / `--vp-c-bg` | `#e9ebe7` | `#111315` |
| `--vp-c-bg-alt` / `-elv` / `-soft` | `#e1e4df` / `#f5f6f2` / `#dce0da` | `#171a1d` / `#202428` / `#1a1e21` |
| `--home-text` / `--vp-c-text-1` | `#171a1d` | `#f3f4ef` |
| `--home-lead` / `--home-copy` | `#30363a` / `#454d52` | `#d7dadd` / `#b8bdc1` |
| `--home-muted` / `--home-subtle` | `#596167` / `#626a70` | `#aeb4b9` / `#949ba0` |
| `--vp-c-text-2` / `-3` | `#4c5459` / `#6d757a` | `#b5bbc0` / `#838a90` |
| `--home-border` / `--vp-c-divider` | `#aeb4af` / `#c3c8c3` | `#41474c` / `#3b4146` |
| `--vp-c-gutter` | `#d7dbd6` | `#24292d` |
| `--home-grid-line` | `#11131517` | `#ffffff1a` |
| `--home-blue` / `--ak-doc-blue` | `#007aa8` / `#006d8f` | `#2bf` / `#65d8f5` |
| `--vp-c-brand-1` / `-2` / `-3` | `#006d8f` / `#007fa3` / `#0083a8` | `#65d8f5` / `#38c7eb` / `#0099be` |
| `--home-accent-text` / `--ak-doc-yellow` | `#806c00` | `#ffd802` |
| `--home-orange` / `--ak-doc-orange` | `#c33e05` | `#f6540e` |
| `--home-action-hover-bg` / `-text` | `#111315` / `#f3f4ef` | `#f3f4ef` / `#111315` |
| `--home-footer-bg` / `-text` | `#111315` / `#f3f4ef` | `#f3f4ef` / `#111315` |

### 3.4 Token 使用约束

- 重复的视觉决策引用语义 Token，避免随处散落硬编码色值。
- 不要篡改公开 `--ak-*` Token 的语义角色（如警告/危险/焦点）。
- 单个模块定制优先使用局部作用域覆盖，不要修改全局根 Token。

---

## 4. 排版、字阶与间距体系

### 4.1 字体栈与 Windows 原生映射

| 角色 | AK/UI Web 字体栈 | Windows DirectWrite 回退 |
| --- | --- | --- |
| `--ak-font-sans`（正文 / 控件） | `Noto Sans SC, Roboto, Arial, sans-serif` | `Microsoft YaHei UI`（若本机已装 `Noto Sans SC` 可选用） |
| `--ak-font-serif` / `--ak-font-command`（主操作标题） | `Noto Serif SC, serif`（仅用于命令/卡片主标题） | `Source Han Serif SC` / `Microsoft YaHei UI Bold` |
| `--ak-font-mono`（代号 / 元信息 / 时间 / 计数） | `SFMono-Regular, Menlo, Monaco, Consolas, monospace` | `Consolas` |
| 展示大字 / 统计数字 | `Syncopate, Arial Black, sans-serif` | `Arial Black` / `Consolas Bold` |
| 文档基座（`--vp-font-family-base`） | `"Noto Sans SC", Inter, ui-sans-serif, system-ui, sans-serif` | `Microsoft YaHei UI` |

> 官网风格参考（`/guide/official-site-study`）：导航英文 `Oswald-Medium` (`1.375rem`) + 中文 `SourceHanSans-Medium` (`.875rem`)，日期 `Bender-Regular` (`letter-spacing: 1px`)，当前导航 `#19d1ff`，新闻分类 `#18d1ff`，新闻正文 `#d2d2d2`，分隔线 `1px solid hsla(0,0%,100%,.3)`。

### 4.2 文本角色参数表

| 文本角色 | 字号 | 字重 | 行高 | 字距 | 大小写 / 特性 |
| --- | --- | --- | --- | --- | --- |
| Hero 展示标题（`.ak-hero h1`） | `clamp(72px, 10vw, 152px)` | `700`+ | `0.78` | `-0.1em` | `uppercase` |
| Hero 统计数字（`.ak-hero__stats dd`） | `26px` | `900` | `1.0` | 默认 | `Syncopate` |
| 核心指令标题（`.ak-command__label`） | `clamp(1.1rem, 2.7cqw, 2.85rem)` | `900` | `1.0` | `-0.08em` | `Noto Serif SC` |
| 卡片标题（`.ak-card__title`） | `1.25rem` (`20px`) | `900` | 默认 | 默认 | `Noto Serif SC` |
| 通知标题（`.ak-notice__title`） | `1rem` (`16px`) | `900` | `1.25` | 默认 | Sans |
| 通知正文（`.ak-notice__message`） | `0.75rem` (`12px`) | `400` | `1.55` | 默认 | Sans |
| 文档 H1 / H2 | `clamp(34px,5vw,52px)` / `24px` | `800` | `1.2` / `32px` | `-0.045em` / `-0.025em` | H2 带 `3px` 蓝左条 |
| Kicker / Eyebrow（`.ak-kicker`） | `11px` | `400` (`span` `900`) | 默认 | `0.14em` | `uppercase`, Mono |
| 组件代码标签（`.ak-notice__code` / `.ak-status__label`） | `0.625rem` (`10px`) | `800` | `1.1–1.3` | `0.12em` | `uppercase`, Mono |
| Tag 标签（`.ak-tag`） | `0.6875rem` (`11px`) | `800` | `1.0` | `0.08em` | `uppercase`, Mono |
| 屏幕 Eyebrow（`.ak-screen__eyebrow`） | `clamp(.55rem,.7cqw,.68rem)` | `800` | 默认 | `0.18em` | `uppercase`, Mono |
| 表单标签（`.ak-label`） | `0.72rem` | `700` | 默认 | `0.08em` | `uppercase` |
| 统计计数器（`.ak-count-up`） | 继承 | 继承 | 继承 | 继承 | `font-variant-numeric: tabular-nums` |
| Gauge 数值（`.ak-gauge__value`） | `2.25rem` | `800` | `1.0` | 默认 | Mono |

> **约束**：不要把粗衬线（`Noto Serif SC`）和大写等宽（`uppercase` + `monospace` + 宽字距）推广到正文或所有行。

### 4.3 间距、线宽、尺寸与焦点 Token

| Token | 值 | 等效 px（16px 根） |
| --- | --- | --- |
| `--ak-space-1` | `0.25rem` | `4px` |
| `--ak-space-2` | `0.5rem` | `8px` |
| `--ak-space-3` | `0.75rem` | `12px` |
| `--ak-space-4` | `1rem` | `16px` |
| `--ak-space-5` | `1.5rem` | `24px` |
| `--ak-space-6` | `2rem` | `32px` |
| `--ak-density-control-height` | `2.75rem` | `44px` |
| `--ak-density-panel-padding` | `var(--ak-space-5)` | `24px` |
| `--ak-line-hairline` | `1px` | `1px` |
| `--ak-line-strong` | `4px` | `4px` |
| `--ak-radius-subtle` | `2px` | `2px` |
| `--ak-depth-perspective` | `30em` | `480px` |
| `--ak-focus-color` | `var(--ak-signal-action)` (`#f1c644`) | — |
| `--ak-focus-width` / `-offset` | `3px` / `3px` | `3px` / `3px` |
| `--ak-type-tight` / `--ak-type-wide` | `-0.04em` / `0.12em` | — |

---

## 5. 几何切角、阴影层次与工业纹理图案

### 5.1 切角与非对称几何公式表

| 形状类别 | 组件 / Token | 公式 / 尺寸 |
| --- | --- | --- |
| 切角 Token 阶梯 | `--ak-cut-sm` / `-md` / `-lg` | `0.375rem` (`6px`) / `0.75rem` (`12px`) / `1.5rem` (`24px`) |
| 单角右上 45° 切角（标准模板） | 通用 | `polygon(0 0, calc(100% - <cut>) 0, 100% <cut>, 100% 100%, 0 100%)` |
| ↳ `.ak-tag` | 标签 | `cut = 0.55rem` (`8.8px`) |
| ↳ `.ak-san-container--compact` | 紧凑状态条 | `cut = 0.75rem` (`12px`) |
| ↳ `.ak-action` | 浅色切角按钮 | `cut = 13px` |
| ↳ `.ak-popover` | 弹层 | `cut = 0.9rem` (`14.4px`) |
| ↳ `.ak-notice` | 通知卡片 | `cut = 1rem` (`16px`) |
| ↳ `.ak-demo-preview` | 演示预览框 | `cut = 18px` |
| ↳ `.ak-dialog` | 对话框 | `cut = 1.25rem` (`20px`) |
| ↳ `.ak-fidelity-note` | 大说明面板 | `cut = 28px` |
| 双对角切角 | `.ak-hero__terminal` | `polygon(0 0, calc(100% - 36px) 0, 100% 36px, 100% 100%, 22px 100%, 0 calc(100% - 22px))` |
| 右侧斜切标签/返回键 | `.ak-screen__back` | `polygon(0 0, 100% 0, calc(100% - .9rem) 100%, 0 100%)` |
| 右侧斜切结果横幅 | `.op-result__title` | `polygon(0 0, 100% 0, calc(100% - 16px) 100%, 0 100%)` |
| 底边斜切小标签 | `.ak-dashboard__voice > .ak-dashboard__eyebrow` | `polygon(0 0, 100% 0, 100% 80%, 0 100%)` |
| 右上三角角标 | `.ak-entry-card:after` (`30×30px`) | `polygon(100% 0, 100% 100%, 0 0)` |
| 八边形仪表盘 | `.ak-gauge` (`8.5rem`) | `polygon(16% 0, 84% 0, 100% 16%, 100% 84%, 84% 100%, 16% 100%, 0 84%, 0 16%)` |
| 六边形前缀图标 | `.ak-level__prefix-icon--hexagon` | `polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%)` |

### 5.2 阴影与焦点环层次

| 类型 | 公式 | 适用场景 |
| --- | --- | --- |
| 硬边 0 模糊偏移阴影 | `10px 12px #00000024` / `18px 20px #0000002e` / `24px 28px #00000047` / `5px 3px #0006` | 平面工业卡、预览框、Hero 终端、SAN 徽标 |
| 受控柔影（浮层/面板） | `--ak-shadow-panel: 0 1rem 2rem #00000052`、`0 1.5rem 5rem #0000008c` (dialog)、`0 1rem 3rem #0006` (popover/tooltip)、`0 1cqw 2cqw #0000004d` (command) | 模态/浮层与深底终端层次 |
| 信号光晕（局部激活） | `--ak-shadow-signal: 0 0 1rem color-mix(in srgb, var(--ak-signal-info) 62%, transparent)` | 进度条/状态指示灯 |
| 选中环（金黄） | `0 0 0 2px #f1c644, 0 0 1.2rem #f1c6444d` (`.ak-slot`) / `0 2px 20px #f1c64473` (`.ak-level`) | 选中态反馈 |
| 输入焦点环 | `0 0 0 3px color-mix(in srgb, #0098dc 20%, transparent)` | 输入框/选项焦点 |
| 无效校验内条 | `inset 4px 0 #f6540e` | 无效输入提示 |
| 对话框背景遮罩 | `background: #050708c2; backdrop-filter: blur(3px)` | 模态背景 |

### 5.3 工业纹理与视觉构件配方（Verbatim CSS）

- **黄黑警戒斜纹（4px/4px，角标 42×42px）**：
  `repeating-linear-gradient(-45deg, var(--home-yellow) 0 4px, var(--home-ink) 4px 8px)`
- **宽警戒斜纹（8px/8px，部署横条 14px 高）**：
  `repeating-linear-gradient(-45deg, var(--op-yellow) 0 8px, var(--op-ink) 8px 16px)`
- **信号色透明斜纹（入口卡右上 30×30px 角标）**：
  `repeating-linear-gradient(-45deg, var(--ak-entry-signal) 0 4px, transparent 4px 8px)`
- **可滚动条纹背景（`.ak-card--stripe`，`background-size: 20px 20px`）**：
  `repeating-linear-gradient(-45deg, #0000, #0000 4.714px, #fff 9.428px 14.142px)`
- **浅色纸面大技术网格（64×64px，向下渐隐）**：
  `background-image: linear-gradient(var(--home-grid-line) 1px, transparent 1px), linear-gradient(90deg, var(--home-grid-line) 1px, transparent 1px); background-size: 64px 64px; mask-image: linear-gradient(#000, #0000 76%); opacity: .2`
- **双色作战网格（24×24px）**：
  `repeating-linear-gradient(0deg, #22bbff12 0 1px, #0000 1px 24px), repeating-linear-gradient(90deg, #ffd8020d 0 1px, #0000 1px 24px)`
- **终端微网（4cqw × 4cqw）**：
  `linear-gradient(#ffffff06 1px, #0000 1px), linear-gradient(90deg, #ffffff05 1px, #0000 1px)`
- **对角战术分割 + 竖向标线网格（`.ak-screen`）**：
  `linear-gradient(115deg, #ffffff0d 0 34%, transparent 34%), repeating-linear-gradient(90deg, #ffffff06 0 1px, transparent 1px 4rem), var(--ak-screen-surface)`
- **刻度尺（1px 每 16px 重复，`.ak-home__ruler:before/:after`）**：
  `repeating-linear-gradient(90deg, var(--home-ink) 0 1px, transparent 1px 16px)`
- **分段进度条遮罩（`.ak-progress__track:after`）**：
  `repeating-linear-gradient(90deg, #0000 0 1.4rem, #1113158c 1.4rem 1.5rem)`
- **11-Tick 滑块刻度（`.ak-slider`）**：
  11 段 `linear-gradient(#75808b, #75808b)` 尺寸 `1px 4px`，沿底部 `0%..100%` 均布。
- **悬停四角准星括号（`.ak-module-card:after`）**：
  8 段 `linear-gradient(currentColor, currentColor)`，水平段 `14px 2px`、垂直段 `2px 14px`，定位在 `inset: 6px` 的四个角；默认 `opacity: 0; transform: scale(.94)`，悬停/聚焦时 `opacity: 1; transform: scale(1)`（`transform .26s cubic-bezier(.2,.8,.2,1), opacity .16s ease`）。
- **终端单次扫描线（`.ak-hero__terminal:after`）**：
  `background: linear-gradient(#0000 calc(100% - 96px), #22bbff24 calc(100% - 18px), #22bbff80 calc(100% - 2px), #0000)`
- **按钮 105° 高光扫光（`.ak-button`）**：
  `background-image: linear-gradient(105deg, #0000 42%, #ffffff3d 50%, #0000 58%); background-size: 250% 100%; background-position: 150% 0` → Hover 时在 `0.42s` 内扫至 `-50% 0`（离开时 `0s linear .2s` 复位）。
- **倾斜快门遮罩**：
  - `.ak-screen:before`：`width: 52%; border-right: .25rem solid var(--ak-screen-signal); background: linear-gradient(90deg, transparent, var(--ak-screen-bar) 35%); transform: skew(-16deg)`
  - `.op__shutter`：`width: 46%; border-right: 3px solid var(--op-yellow); background: linear-gradient(90deg, #0d0f1100, #0d0f11f5 30%); transform: skew(-18deg)`

---

## 6. 动效系统、贝塞尔曲线与全部 45 组关键帧库

### 6.1 时长 Token 与分级节奏

| 类别 | Token / 常用值 | 典型场景 |
| --- | --- | --- |
| 按下瞬时反馈 | `90ms` | `.ak-command:active` |
| 快速控件反馈 | `--ak-motion-fast: 120ms` | 悬停位移、Tag/分段器切换、Tooltip 进入(`100ms`)、按钮按压缩放 |
| 基础状态过渡 | `--ak-motion-base: 200ms` | 颜色/阴影/边框过渡、`.ak-action` 箭头(`200ms`)、进度宽(`240ms`) |
| 弹层进入/退出 | `220ms–320ms` | Popover(`240ms`)、Dialog(`300ms`)、Screen 离场(`220ms`)、模块卡黄底擦入(`320ms`) |
| 慢速/强调展开 | `--ak-motion-slow: 420ms` | 通知滑入(`420ms`)、按钮扫光(`420ms`)、Tab 底线展开(`420ms`)、标题线展开(`420ms`) |
| 区块与快门 | `520ms–720ms` | `.op__shutter`(`520ms`)、`.ak-screen:before`(`600ms`)、Hero 标题(`640ms`)、终端卡入场(`700ms`) |
| 扫描与启动 | `900ms–1300ms` | 标尺擦入(`900ms`)、终端单次扫描线(`1100ms`, 延迟 `820ms`)、启动标志(`1300ms`) |
| 环境/循环状态 | `700ms–5000ms` | `.ak-radio` 脉冲(`700ms`)、条纹滚动(`900ms`)、状态呼吸灯(`1800ms`)、加载轨道(`5000ms`) |

**错峰（Stagger）节奏**：
- 装备/阵容槽位 `.op-squad__slots li`：`60ms` / 项
- 结算奖励行 `.op-result__rewards li`：`70ms` / 项
- 干员卡揭晓 `.ak-slot--reveal`：`80ms` / 项
- 地图节点 `.op-node`：`110ms` / 项
- 结算星级 `.op-result__stars i`：`140ms` / 项
- Hero 统计列 `.ak-hero__stats div`：`70ms` 间隔（`0.6s / 0.67s / 0.74s`）

### 6.2 缓动曲线库

| 名称 | 控制点 | 适用场景 |
| --- | --- | --- |
| `--ak-ease-standard` | `cubic-bezier(0.2, 0, 0, 1)` | 常规颜色、位移、导航指示线、屏幕淡入淡出 |
| `--ak-ease-emphasized` | `cubic-bezier(0.2, 0.8, 0.2, 1)` | 扫光、准星括号、黄底擦入、Tab 信号条、标尺展开 |
| 通知/浮层缓出 | `cubic-bezier(0.22, 1, 0.36, 1)` | 通知入场、Dialog、Popover、Command 位移、画册弧线 |
| `--op-ease`（极速到位） | `cubic-bezier(0.16, 1, 0.3, 1)` | 战术面板滑入、锁定框、章节标题、终端启动线 |
| 快门曲线 | `cubic-bezier(0.7, 0, 0.3, 1)` | 倾斜快门遮罩横扫（`.ak-screen:before` / `.op__shutter`） |
| 终端入场曲线 | `cubic-bezier(0.2, 0.75, 0.2, 1)` | `.ak-hero__terminal` 滑入微倾回正 |
| 弹性节点/星级 | `cubic-bezier(0.3, 1.5, 0.5, 1)` / `(0.3, 1.6, 0.5, 1)` | 节点弹出与星级盖章（克制使用，不用于高频列表） |

### 6.3 全部 45 组 `@keyframes` 分类速查与原文

#### A. 通知、列表与视图切换（入场 / 退场）
```css
@keyframes ak-notice-enter{0%{opacity:0;transform:translate(32px)}to{opacity:1;transform:translate(0)}}
@keyframes ak-slot-reveal{0%{opacity:0;filter:brightness(3);translate:0 1rem}60%{opacity:1;filter:brightness(1.6)}to{opacity:1;filter:none;translate:0}}
@keyframes op-row-in-3e066660{0%{opacity:0;translate:16px}to{opacity:1;translate:0}}
@keyframes op-slot-in-3e066660{0%{opacity:0;translate:0 18px}to{opacity:1;translate:0}}
@keyframes op-slide-in-3e066660{0%{opacity:0;translate:32px}to{opacity:1;translate:0}}
```
*(Vue transition 补充：`op-swap-enter-from` 为 `opacity: 0; translate: 24px` → `0.22s ease / 0.32s var(--op-ease)`；`op-swap-leave-to` 为 `opacity: 0; translate: -16px` → `0.14s`。)*

#### B. 擦除、信号线与横幅展开
```css
@keyframes ak-doc-rule-enter-cf41bf0c{0%{transform:scaleX(0)}to{transform:scaleX(1)}}
@keyframes ak-tabs-signal-in{0%{transform:scaleX(0)}to{transform:scaleX(1)}}
@keyframes ak-screen-signal{0%{transform:scaleX(0)}to{transform:scaleX(1)}}
@keyframes ak-terminal-line{0%{transform:scaleX(0)}to{transform:scaleX(1)}}
@keyframes ak-home-wipe-150fde39{0%{clip-path:inset(0 100% 0 0)}to{clip-path:inset(0)}}
@keyframes op-wipe-3e066660{0%{clip-path:inset(0 100% 0 0)}to{clip-path:inset(0)}}
@keyframes op-hazard-3e066660{0%{clip-path:inset(0 100% 0 0)}to{clip-path:inset(0)}}
@keyframes op-banner-in-3e066660{0%{clip-path:polygon(0 0,0 0,0 100%,0 100%)}to{clip-path:polygon(0 0,100% 0,calc(100% - 16px) 100%,0 100%)}}
```

#### C. 弹层、锁定框与标题入场
```css
@keyframes ak-doc-label-enter-cf41bf0c{0%{opacity:0;transform:translateY(8px)}to{opacity:1;transform:translateY(0)}}
@keyframes ak-dialog-enter{0%{opacity:0;transform:translateY(.75rem)scale(.98)}to{opacity:1;transform:translateY(0)scale(1)}}
@keyframes ak-popover-enter{0%{opacity:0;transform:translateY(-.35rem)}to{opacity:1;transform:translateY(0)}}
@keyframes ak-home-rise-150fde39{0%{opacity:0;translate:0 28px}to{opacity:1;translate:0}}
@keyframes ak-home-slash-150fde39{0%{opacity:0;transform:scaleY(0)skew(-18deg)}to{opacity:1;transform:scaleY(1)skew(0)}}
@keyframes ak-terminal-scan-150fde39{0%{opacity:1;translate:0 -100%}88%{opacity:1}to{opacity:0;translate:0 96px}}
@keyframes terminal-enter-150fde39{0%{opacity:0;transform:translate(36px,18px)skewY(1deg)}to{opacity:1;transform:translate(0,0)skewY(0)}}
@keyframes op-lock-3e066660{0%{opacity:0;transform:scale(1.3)}to{opacity:1;transform:scale(1)}}
@keyframes op-chapter-in-3e066660{0%{opacity:0;translate:-40px}to{opacity:1;translate:0}}
@keyframes op-title-in-3e066660{0%{opacity:0;translate:-40px}to{opacity:1;translate:0}}
@keyframes op-node-in-3e066660{0%{opacity:0;scale:.6}to{opacity:1;scale:1}}
@keyframes op-launch-in-3e066660{0%{opacity:0;transform:rotate(-45deg)scale(.4)}to{opacity:1;transform:rotate(45deg)scale(1)}}
@keyframes op-star-3e066660{0%{opacity:0;transform:scale(2.4)rotate(-30deg)}to{opacity:1;transform:scale(1)rotate(0)}}
```

#### D. 整屏快门与转场
```css
@keyframes ak-screen-in{0%{opacity:0}to{opacity:1}}
@keyframes ak-screen-out{0%{opacity:1;translate:0}to{opacity:0;translate:3%}}
@keyframes ak-screen-shutter{0%{translate:-140%}to{translate:260%}}
@keyframes ak-screen-body-in{0%{opacity:0;translate:2rem}to{opacity:1;translate:0}}
@keyframes op-shutter-3e066660{0%{translate:-140%}to{translate:260%}}
@keyframes ak-terminal-overlay{0%,40%{opacity:1}70%,to{opacity:0;visibility:hidden}}
@keyframes ak-terminal-mark{0%{opacity:0;transform:perspective(600px)rotateY(45deg)rotate(-25deg)scale(.7)}45%{opacity:1}to{opacity:1;transform:perspective(600px)rotateY(0)rotate(0)scale(1)}}
@keyframes ak-terminal-focus{0%{filter:blur(10px);scale:1.08}to{filter:blur();scale:1}}
```

#### E. 循环状态信号、微粒与特效
```css
@keyframes ak-status-pulse{0%,to{opacity:.48}50%{opacity:1}}
@keyframes ak-radio{0%{opacity:1;width:38px;height:38px}to{opacity:0;width:90px;height:90px}}
@keyframes op-pulse-3e066660{0%{opacity:1;transform:scale(1)}to{opacity:0;transform:scale(1.3)}}
@keyframes ak-card-stripe-scroll{0%{background-position:0 0}to{background-position:20px 0}}
@keyframes ak-glow{0%{box-shadow:0 0 0 var(--ak-fx-glow-color,#ffffff4d)}to{box-shadow:0 0 20px var(--ak-fx-glow-color,#ffffff4d)}}
@keyframes ak-outline-fade{0%{outline:.35rem solid var(--ak-outline-color,gray);outline-width:.35rem}to{outline-offset:1.5rem;outline:.2rem solid #0000}}
@keyframes ak-dashboard-dust{0%{opacity:0;transform:translate(8cqw,9cqh)}15%,75%{opacity:.55}to{opacity:0;transform:translate(-10cqw,-12cqh)}}
@keyframes ak-loading-track-move{0%{left:0}50%{width:clamp(6.25rem,10.417cqw,9.375rem);height:clamp(6.25rem,10.417cqw,9.375rem);left:100%;transform:translate(-50%,-50%)rotate(450deg)}75%{width:clamp(6.25rem,10.417cqw,9.375rem);height:clamp(6.25rem,10.417cqw,9.375rem);left:100%;transform:translate(-50%,-50%)rotate(450deg)}to{left:0}}
@keyframes local-search-loading-bb22e399{to{transform:rotate(360deg)}}
```

#### F. 媒体画册弧线入场
```css
@keyframes ak-media-album-enter{0%{opacity:0;transform:translateY(24px)rotate(-14deg)scale(.94)}to{opacity:1;transform:rotate(2deg)}}
@keyframes ak-media-front-arc{0%{opacity:0;transform:translate(-40px,48px)rotate(-24deg)scale(.94)}65%{opacity:1;transform:translate(5px,-7px)rotate(5deg)scale(1)}to{opacity:1;transform:translate(0)rotate(2deg)scale(1)}}
@keyframes ak-media-back-arc{0%{opacity:0;transform:translate(42px,34px)rotate(22deg)scale(.96)}65%{opacity:1;transform:translate(-6px,-5px)rotate(-8deg)scale(1)}to{opacity:1;transform:translate(0)rotate(-5deg)scale(1)}}
```

### 6.4 减弱动效（Reduced-Motion）降级契约

启用减弱动效时必须执行：
- 所有入场/退场动画设 `animation: none`、状态过渡设 `transition: none`。
- 所有无限循环停止（`.ak-status__signal`、`.ak-button--start:after`、`.ak-loading:after`、`.ak-loading-track__runner`、`.ak-card--stripe:hover`、`.ak-fx--glow`、`.ak-fx--outline`）。
- 快门遮罩直接隐藏（`.ak-screen:before` / `.op__shutter` → `display: none`）。
- 按钮扫光关闭（`background-image: none`），按下不再缩放位移。
- 环境微粒静止保持低透明度（`.ak-dashboard__mote` → `opacity: .16; animation: none`）。
- 滚动容器关闭吸附（`scroll-snap-type: none`）。

### 6.5 实站动效编排与常见误区补遗（2026-12-30）

对照 `https://ak-ui.yyj.moe/` 实站样式与运行时脚本（`style.Yhd6W1Oq.css` / `theme.wnxQVgXY.js`）复核后补充以下关键编排规则：

- **快门刀片与尾流时序（禁止满屏半透遮罩撞内容）**：`.ak-screen:before` 与 `.op__shutter` 为 `46%–52%` 宽的窄倾斜刀片（`skew(-16deg)` / `skew(-18deg)`），前缘为 `3–4px` 实色刀刃，暗核由实色渐隐至透明拖尾，`opacity` 全程保持 `1`；以 `cubic-bezier(0.7, 0, 0.3, 1)` 在 `520–600ms` 内从 `-140%` 扫至 `260%`。主体内容延迟 `+180ms` 在尾流中进入，顶部信号底线延迟 `+260ms` 以 `scaleX(0 → 1)` 擦出，避免与快门正面碰撞。
- **`clip-path` 擦除取代 `width` 拉伸**：斜纹、标尺、斜切横幅必须使用 `clip-path: inset(0 100% 0 0) → inset(0)` 或 `polygon(...)` 擦除（`op-hazard` / `op-banner-in` / `ak-home-wipe`），禁止缩放 `width` 挤压斜纹与切角几何。
- **锁定框稳态驻留（`op-lock`）**：锁定外框从 `scale(1.3) → scale(1)`（`cubic-bezier(0.16, 1, 0.3, 1)`）锐利锁紧后保持稳定驻留，不做廉价呼吸闪烁。
- **无回退扫光重置**：按钮/卡片 `105°` 高光扫光悬停时在 `420ms`（`cubic-bezier(0.2, 0.8, 0.2, 1)`）内扫过，移开时使用 `transition: background-position 0s linear .2s` 静默复位，防止倒放。
- **过曝闪现与干脆退场**：新卡片揭晓叠加光学过曝闪现（`ak-slot-reveal`: `brightness(3) → 1.6 → 1` 或轻量变体 + 位移）；退场保持快而干脆（`op-swap-leave` `140ms` / `ak-screen-out` `220ms`），且停靠壳体始终贴合屏幕边缘、不整块闪烁淡出。

### 6.6 脉冲外框与加载指示器完整 CSS（2026-12-30 再次沉淀）

> 来源：`https://ak-ui.yyj.moe/components/ak-loading`（`PREVIEW / LOADING/BASIC`，暗色预览画布 `.ak-demo-preview.is-dark .ak-demo-preview__canvas` 为 `#101214`，第 3 个演示使用 `--ak-loading-color: var(--ak-color-advanced)` 即 `#f1c644`）及 `https://ak-ui.yyj.moe/assets/style.Yhd6W1Oq.css`。

**运动特征实测**：单圈连续向外扩散脉冲（**非多圈错峰、波间无停顿**）。内层空心菱形（`38×38px`，`border: 5px`，`box-sizing: border-box`，`transform: rotate(-45deg)`）静止锐利；单个 `::after` 外框从 `38×38px` / `opacity: 1` 以 `0.7s ease-out infinite` 持续扩至 `90×90px` / `opacity: 0`（描边保持 `5px` 等宽），结束后立即复位进入下一周期。

```css
/* .ak-loading 与 ::after（ak-loading 演示页面第 3 项即黄框双层空心菱形） */
.ak-loading{border:5px solid var(--ak-loading-color,white);background-color:#0000;width:38px;height:38px;margin:66px;display:inline-block;transform:rotate(-45deg)}
.ak-loading:after{content:"";border:5px solid var(--ak-loading-color,white);background-color:#0000;width:38px;height:38px;animation-name:ak-radio;animation-duration:.7s;animation-timing-function:ease-out;animation-iteration-count:infinite;display:inline-block;position:relative;top:50%;left:50%;transform:translate(-50%,-50%)}

/* .ak-button--start 与 ::after（同样复用 ak-radio） */
.ak-button--start{color:#ffd802;width:38px;height:38px;transition:transform var(--ak-motion-fast,.12s) var(--ak-ease-standard,ease);text-shadow:0 0 20px #0000004d;cursor:pointer;background-color:#0000;background-image:none;border:5px solid #ffd802;margin:10px;font-size:xx-small;font-style:italic;font-weight:700;display:inline-block;transform:rotate(-45deg);box-shadow:0 0 20px #0000004d,inset 0 0 50px #0000004d}
.ak-button--start:after{content:"";border:5px solid var(--ak-loading-color,#ffd802);background-color:#0000;width:38px;height:38px;animation-name:ak-radio;animation-duration:.7s;animation-timing-function:ease-out;animation-iteration-count:infinite;display:inline-block;position:absolute;top:50%;left:50%;transform:translate(-50%,-50%)}

/* .ak-fx--outline / .ak-fx--glow */
.ak-fx--glow{animation-name:ak-glow;animation-duration:1.5s;animation-timing-function:ease-out;animation-iteration-count:infinite;animation-direction:alternate}
.ak-fx--outline{animation-name:ak-outline-fade;animation-duration:.7s;animation-timing-function:ease-out;animation-iteration-count:infinite}

/* .op-launch:hover:after（外框扩散脉冲） */
.op-launch[data-v-3e066660]:after{content:"";border:2px solid var(--op-orange);opacity:0;pointer-events:none;position:absolute;inset:-6px}
.op-launch[data-v-3e066660]:hover:after{animation:.9s ease-out infinite op-pulse-3e066660}

/* 减弱动效降级 */
@media (prefers-reduced-motion:reduce){
  .ak-loading-track__runner,.ak-loading:after{animation:none}
  .ak-button--start:after{opacity:0;animation:none}
  .ak-fx--glow,.ak-fx--outline{animation:none}
}
```

> 关键帧原文见上文 6.3 节 E 组：`ak-radio`（`0%{opacity:1;width:38px;height:38px}to{opacity:0;width:90px;height:90px}`）、`ak-outline-fade`（`outline:.35rem solid var(--ak-outline-color,gray)` → `outline-offset:1.5rem;outline:.2rem solid #0000`）、`ak-glow`（`box-shadow:0 0 0` → `0 0 20px`）、`op-pulse-3e066660`（`opacity:1;transform:scale(1)` → `opacity:0;transform:scale(1.3)`）。

---

## 7. 核心组件解剖与交互态矩阵

| 组件 | 结构与尺寸关键值 | Rest（常态） | Hover（悬停） | Active（按下）/ Selected（选中） | Disabled / 特殊变体 |
| --- | --- | --- | --- | --- | --- |
| **通知卡** `.ak-notice` | 双列 `6.5rem 1fr`（`<=32rem` 转单列），最小高 `5.5rem`，右上切角 `1rem`，左 `0.35rem` 信号条，内分割线 `1px solid #11131533` | 底 `#f3f4eff0`，边 `1px solid #1113153d`，字 `#171a1d`，正文 `#111315ad` | —（可结合卡面提亮/微移） | 入场 `.ak-notice--enter`：`translate(32px)->0` + `opacity 0->1`，`0.42s cubic-bezier(.22,1,.36,1)` | 默认 `#4aabea`；`--warning` `#f1c644`；`--danger` `#e33b3b`；`--success` `#46c47c` |
| **浅色入口卡** `.ak-entry-card` | 左上 `5×58px` 信号竖条，右上 `30×30px` `-45deg` 斜纹三角角标，右/下 `1px` 分隔线 | 半透抬升底 `62%` | 实底 `--vp-c-bg-elv` + `translateY(-3px)` + 内底阴影 `inset 0 -3px 0 var(--ak-entry-signal)`（`0.16s`） | `focus-visible`: `3px` 信号色内轮廓 `offset: -3px` | `--ai` 黄 / `--core` 亮黄 / `--vue` 蓝 |
| **模块卡** `.ak-module-card` | 最小高 `190px`，内边距 `24px`，等宽 code + 主标题 + 说明 + 右下箭头 | 透明底，`1px` 细格线，code 蓝 | 黄底 `:before` `scaleX(0->1)`（`0.32s`）+ 四角准星括号 `:after` `scale(.94->1), opacity 0->1`（`0.26s`）+ code 转橙 + 箭头斜移 `(4px,-4px)` | 同 Hover 保持高对比墨黑字 | — |
| **浅色切角按钮** `.ak-action` | 最小宽 `154px`，内边距 `14px 18px`，右上切角 `13px`，`1px` 边框 | 透明底，`--home-text` 字 | 反转为 `#111315` 底 `#f3f4ef` 字 + `translateY(-2px)` + 内部箭头右移 `4px`（`0.16s` / `0.2s`） | `focus-visible`: `2px` 蓝框 `offset: 3px` | `--primary`: 黄底 `#ffd802` 墨字 |
| **通用按钮** `.ak-button` | 默认 `150×50px`，`700` 字重，含 `105deg` 扫光层与 `:after` 暗遮罩 | `#808080f2` 底，白字 | 提亮 `1.08` + `translateY(-2px)` + `0.42s` 斜向扫光 | `translateY(0) scale(.98)` + `:after` 叠加 `#0000001a` | `grayscale(.6) opacity:.55`；变体 `--action`(`#2bf`)、`--advanced`(`#ffd802d9`)、`--light`(`#eeeeeed9` 墨字)、`--outline`、`--fab`、`--card`、`--start`(旋转 `-45deg` + `0.7s` 扩散波) |
| **指令瓷砖** `.ak-command` | 内缩 `1px solid #ffffff2e` 框，旋转 `-5deg` 水印(`opacity:.17`)，右上角徽标 | 四种终端表面 + `165deg` 微高光 | `brightness(1.08)` + `translateY(-0.18cqw)`（`0.22s/0.28s`） | 按下 `90ms`：`brightness(.95)` + `translateY(0.08cqw)`；选中 `[aria-pressed=true]`：底部信号条 `scaleX(0->1)` | `--paper` / `--muted` / `--dark` / `--cyan` / `--operation` |
| **标签** `.ak-tag` | 最小高 `1.875rem`，右上切角 `0.55rem`，左 `0.3rem` 色条，等宽大写 `11px` | `#111315e0` 底，`55%` 信号边 | `button.ak-tag`：`#25282beb` 底（`0.12s`） | `[aria-pressed=true]`：实心信号底 + `#111315` 墨字 | `--advanced` 黄 / `--danger` 红 / `--neutral` 灰 |
| **状态块** `.ak-status` | 左侧 `0.55rem` 方块灯 + 上下双行标签/详情，底 `#111315d1` | 灯带 `0.75rem` 光晕并 `1.8s` 呼吸闪烁 | — | — | `--warning` 黄 / `--critical` 红 / `--offline` 灰（**熄灭光晕并停止动画**） |
| **标签页** `.ak-tabs` | 等宽均分列，最小高 `3rem`，深底 `#111315e6` | 字 `#f3f4ef9e` | 字变白 + 底 `#f3f4ef14`（`0.2s`） | `[aria-selected=true]`：反转为 `#f3f4ef` 白底 `#111315` 墨字 + 底部 `0.25rem` 信号条 `0.42s` 从左展开 | 窄幅 `<=32rem` 改为纵向堆叠 |
| **分段器** `.ak-segmented` | `#111315e6` 槽，`0.25rem` 内边距，项高 `2.25rem` | 字 `#f3f4ef9e` | 字 `#f3f4ef`（`0.12s`） | `[aria-pressed=true]`：实心 `--ak-segmented-signal` (`#f1c644`) 底 + `#111315` 墨字 | 窄幅均分铺满 |
| **对话框** `.ak-dialog` | `1px #626a70` 边，左 `5px` 信号条，右上切角 `1.25rem`，底 `#171a1d` | — | — | `[open]`：`translateY(.75rem) scale(.98) -> 0/1`（`0.3s`），背景 `blur(3px)` | 支持 `allow-discrete` 淡入淡出 |
| **弹层 / 提示** `.ak-popover` / `.ak-tooltip` | Popover 顶 `4px` 黄条 + `0.9rem` 切角；Tooltip `1px` 青边 + 等宽 `0.7rem` | — | — | `:popover-open`：Popover `0.24s` 下落淡入；Tooltip `0.1s` 进入 | 原生 Popover API |
| **进度条** `.ak-progress` | `#111315db` 框，`0.75rem` 轨道，分段遮罩 `1.4rem/1.5rem` | 填充带信号光晕 | — | 宽度 `transition: width .24s ease-out` | `--warning` / `--danger` |
| **分隔线** `.ak-divider` | `15%` 左线(`3px #fffc`) + `35%` 居中标签 + `50%` 右线 | 居中标签带 `drop-shadow(2px 2px 1px #0000004d)` | — | — | — |
| **屏幕覆盖层** `.ak-screen` | 顶栏斜切返回键 + 底部 `0.2rem` 信号条 + 大水印 | 对角亮面 + `4rem` 竖格 | 返回键底变深（`0.12s`） | 入场快门横扫 `0.6s` + 内容右滑 `0.52s`(延迟 `0.18s`) + 信号条 `scaleX` `0.52s`(延迟 `0.26s`)；离场 `.is-leaving` `0.22s` | `--paper` / `--muted` / `--dark` / `--cyan` |
| **开关与滑块** `.ak-choice` / `.ak-slider` | 开关 `2.8rem` 轨道，滑块 `6px` 暗槽 + `14×22px` 锐角方块头 + 11 刻度 | 开关关 `#b9bfbc` | — | 开关开 `#0075a8`，圆钮 `left: .22rem -> 1.42rem`（`0.14s`） | 无效态 `inset 4px 0 #f6540e` |
| **滚动条** | `.ak-site__viewport` 使用 `scrollbar-width: thin`；侧边导航隐藏滚动条 | — | — | — | 本项目无自定 webkit-thumb，保持极细克制风格 |
| **加载 / 外框脉冲** `.ak-loading` / `.ak-fx--outline` | `.ak-loading`: `38×38px`, `border: 5px`, `rotate(-45deg)`; `.ak-fx--outline`: 外扩 `outline-offset: 1.5rem` | 静止锐利内框，`:after` 执行 `0.7s ease-out infinite` 单圈外扩淡出 | —（`.op-launch:hover:after` 为 `0.9s ease-out infinite`） | — | 减弱动效时停止 `.ak-loading:after` / `.ak-fx--outline` / `.ak-fx--glow` 动画，`.ak-button--start:after` 设 `opacity: 0; animation: none` |

---

## 8. 本项目（Win32 + Direct2D + DirectWrite）落地映射与现状差距

### 8.1 已对标落地的视觉元素（对照 `src/ui.rs`）

- 无边框硬角窗体：`WS_POPUP | WS_CLIPCHILDREN` + `DWMWCP_DONOTROUND` + `DWMWA_BORDER_COLOR = NONE`，无系统非客户区白边。
- 浅色纸面主调：画布 `#E9EBE7` + `24px` 细技术网格（`#171A1D @ 3.2%`），Band 1 顶栏 `#F3F4EF`（待审批收起态 `#FFFBEB`），分隔线 `#C5CAC5`。
- 顶栏结构：左侧 `4px` 语义色条（仅限 Band 1）+ `6×6` 状态点 + `PRTS // NOTIF` 等宽标签；右侧 `#242A31` 斜切计数舱 + `24×24` `/` 方向黄黑斜纹角标 + 固定折叠/展开切角按钮。
- 工具栏与底栏：Band 2 `#E4E7E1` 嵌入式工具条（`自动跳转`、`顶`、`清空` 切角按钮）；底栏 `#E1E4DF` + `14px` 间隔刻度尺 + `WPN // LIVE` / `SYNC OK` + `2.5 DIP` 底部语义边线。
- 通知卡片：45° 右上切角（`12 DIP`）+ `0.5 DIP` 内缩描边保证 96 DPI 锐利 + `5px` 语义左色条 + 三段式顶行 + `LOG` 微刻度尺底栏 + 无框 `[ ✓ 已读 ]` / `[ ↺ 未读 ]` 操作位。
- 收起态三态语义条：`CAUTION`（待审批）、`UNREAD`（新完成）、`STANDBY`（待机全部已读）。

### 8.2 当前主要差距（后续优化优先级参考）

1. **缺乏动效驱动**：当前 `src/ui.rs` 仅在事件触发时瞬时 `InvalidateRect` 重绘，无任何帧插值循环（无新通知入场滑入、无展开/收起过渡、无悬停/按压插值、无已读态渐变）。
2. **交互态反馈偏单一**：目前 Hover 主要仅改变背景色/边框色，缺少按下态（`WM_LBUTTONDOWN` → `press_t` 回弹）以及“至少两项属性联动”（如位移 + 填色 / 底线展开 / 准星括号 / 扫光）。
3. **滚轮无平滑惯性**：`WM_MOUSEWHEEL` 直接跳转 `scroll_y`，缺乏目标值阻尼插值。
4. **语义与装饰微动效缺失**：待审批（`CAUTION`）状态灯与顶栏信号条缺少克制的呼吸脉冲；按钮与卡片缺少 `105°` 扫光或四角准星括号反馈；展开/收起无信号条擦入或列表错峰入场。

### 8.3 Win32 + Direct2D 动效与效果落地映射

| AK/UI 概念 | Win32 / Direct2D 推荐实现方式 |
| --- | --- |
| **按需帧循环（静止零占用）** | 仅当存在未收敛动画状态或需要呼吸脉冲时启动 ~16ms `WM_TIMER`（`TIMER_ANIM`）；所有 `t` 到达目标值后立即 `KillTimer`，保持常驻低 CPU 占用 |
| **减弱动效适配** | 查询 `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, ...)`，关闭时直接将所有状态跳变至目标值并停用循环脉冲 |
| **贝塞尔曲线求值** | 在 Rust 中实现轻量三次贝塞尔采样（牛顿法或查表法），复用本文档 6.2 节的 `(0.2, 0, 0, 1)`、`(0.2, 0.8, 0.2, 1)`、`(0.22, 1, 0.36, 1)`、`(0.16, 1, 0.3, 1)` |
| **单张卡片动画状态** | 为每条通知维护：`enter_t`（入场滑入 `translate(32 -> 0)` + `opacity`）、`y_anim`（列表重排平滑插值）、`hover_t`、`press_t`、`read_t`（未读↔已读色值与对比度平滑过渡） |
| **105° 倾斜高光扫光** | 使用 `ID2D1LinearGradientBrush` 配合 `PushLayer` / 切角几何裁剪，按 `sweep_t` 平移渐变起点与终点，耗时 `0.42s` |
| **四角准星括号** | 在 Hover 时于卡片或按钮 `inset 4–6 DIP` 处用 `FillRectangle` 画 8 条 `1–1.5 DIP` 短线段，联动 `hover_t` 同步缩放边距与透明度 |
| **底线 / 信号条 `scaleX` 展开** | 计算 `rect.l` 到 `rect.l + width * ease(t)` 直接绘制矩形，成本极低且锐利 |
| **硬边阴影** | 使用偏移矩形 `FillRectangle`（0 模糊），避免昂贵的 Direct2D 高斯模糊特效 |
| **物理像素锐利对齐** | 沿用 `px1 = 96.0 / eff_dpi.max(96.0)`；`1px` 细线与 `0.5 DIP` 内缩描边对齐物理像素，防止 96 DPI 副屏发虚 |
| **收起/展开防闪烁** | 避免高频逐帧 `SetWindowPos` 引发 DWM 背景闪烁；可优先用 Band 2 / 列表内容淡出滑移 + 信号条动画配合干脆的窗口尺寸切换，或仅在单屏测试无闪烁后再启用逐帧高度插值 |
| **文字排印** | 标题可按需检测本机是否安装 `Noto Serif SC` / `Noto Sans SC`，未安装时稳妥回退 `Microsoft YaHei UI`；计数舱/时间戳/代号保持 `Consolas` 等宽 |
