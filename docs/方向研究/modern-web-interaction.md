# 现代 Web 与交互演出：写法变化、MWG 对接与组件清单（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；现有实现以 [current-state.md](../current-state.md) 与 [interaction-specialty.md](interaction-specialty.md) 为准。
> 关联：[interaction-specialty.md](interaction-specialty.md)（交互专项）、[mcp-optimization.md](mcp-optimization.md)（工具面）、[token-context-economy.md](token-context-economy.md)（token 成本）、[generation-flow.md](generation-flow.md)（生成任务）。
> 交接对象：Windows 侧开发会话。落地前先读 §9。

## 0. 一句话

**交互专项的演出层要建立在"现代 web 写法"上：旧写法换成新写法只是替换，真正的价值是"新能力 → 新演出形式"；技术面（兼容/降级/安全）转接 Modern Web Guidance，我们自己只维护"演出形式 + 验收"。**

## 1. 背景与目标

```text
交互专项的产物是网页/交互作品：
  画面、动效、交互、状态、可达性
现代 web 平台已经提供了大量原生能力：
  dialog/popover、View Transitions、scroll-driven、container queries、
  anchor positioning、:has()、oklch、@starting-style …
旧写法（JS polyfill、div 弹层、transform 动画、媒体查询）不是"错"，
但在演出能力、性能、可访问性、代码量上全面落后。
```

目标：

```text
1. 用现代写法替代旧写法（技术面）
2. 用新能力设计新演出（形式层）
3. 技术面转接 MWG（不自己维护）
4. 组件化：交互演出需要的组件清单
```

## 2. 旧写法 vs 现代写法：变化与优势

| 场景 | 旧写法 | 现代写法 | 优势 |
|---|---|---|---|
| 弹窗/抽屉/菜单 | div + JS 切 class + 手写 Escape/焦点 | `<dialog>` / `popover` / `::backdrop` | 顶层、焦点管理、Escape、inert 由浏览器处理 |
| 页面/元素过渡 | JS 动画库/手动 transform | **View Transitions**（`startViewTransition`、跨文档） | 连续感、可中断、少 JS |
| 滚动叙事 | scroll 监听 + rAF | **scroll-driven animations**（`animation-timeline: scroll/view`） | 跟手、可中断、主线程不忙 |
| 响应式 | 媒体查询 + 断点 | **container queries** / subgrid / intrinsic sizing | 组件级自适应 |
| 浮层定位 | 手算坐标 + 监听 | **anchor positioning** / `position-anchor` | 跟随锚点、少 JS |
| 状态样式 | JS 加 class | `:has()` / `:is()` / `:where()` / `@scope` | 纯 CSS 驱动 |
| 色彩 | 手写 hex / 随机色 | `oklch` / `color-mix` / `light-dark` | 可计算、统一色系 |
| 入场动画 | JS 首帧设置 | `@starting-style` + `allow-discrete` | 声明式入场 |
| 隐藏/降级 | 媒体查询/JS 判断 | `@supports` / `prefers-reduced-motion` | 渐进增强 |

共同变化：**从"JS 驱动"转向"平台驱动"**——浏览器负责动画/过渡/焦点/布局，JS 只做业务逻辑。

## 3. Modern Web Guidance（MWG）是什么

```text
GoogleChrome/modern-web-guidance（Chrome/Edge/Firefox/MDN 维护）
├── skills/modern-web-guidance/SKILL.md（触发词 + 工作流）
├── guides/<category>/<id>.md（204 个用例；262 个特性）
└── CLI：search / retrieve / legacy-scan
```

内容：现代 web 写法、兼容性（Baseline）、降级代码、坑位说明。

**它的定位**：技术面底座——写法细节、兼容、降级、安全建议。

**它不是**：设计指南、演出形式、验收标准。

## 4. 对接方式：转接，不复制

```text
我们的 guide（演出形式）
  └── 需要技术细节时 → 调用 MWG（search/retrieve）
  └── 兼容/降级 → 引用 Baseline + @supports
  └── 检查旧写法 → 转接 legacy-scan

不复制 MWG 的 204 条：
  体积大、更新快、大量内容（PWA/安全/WebAuthn）交互专项用不到
```

接口：

```yaml
web_patterns:
  search: "我们的演出形式索引（少而精）"
  retrieve: "我们的 guide 正文"
  external: "MWG provider（search/retrieve/legacy-scan）"
  capability: "@supports + Baseline → 降级"
```

原则：**我们的 guide 写"演什么、怎么验收"，技术细节写"见外部 provider"。**

## 5. 交互演出需要的组件

| 组件 | 能力 | 演出用途 |
|---|---|---|
| **点阵磁力场** | 点阵目标 + 1/(1+d)² 引力 + 归位插值 | 图形随手指流动/聚散 |
| **粒子拖拽** | 拖拽带动 + 局部衰减 + 回位 | 拖出尾迹、拨开光点 |
| **滚动叙事** | scroll-driven / sticky | 滚动即时间轴 |
| **过渡编排** | View Transitions | 页面/元素转场 |
| **覆盖层** | dialog / popover / backdrop | 抽屉/弹层/菜单 |
| **锚定浮层** | anchor positioning | tooltip/菜单跟随 |
| **状态驱动视觉** | :has() / container queries / @scope | 界面随内容/状态变化 |
| **3D 透视** | transform/perspective | 卡片旋转、景深 |
| **路径动画** | offset-path / SVG | 沿路径运动 |
| **色彩系统** | oklch / color-mix / light-dark | 统一样式 |
| **降级** | @supports / reduced-motion | 渐进增强 |

## 6. 实现路径（已收敛的公式）

点阵磁力场（参考 Three.js 点精灵实现）：

```text
粒子目标：点阵采样（文字/图形/图标）
归位：p += (target - p) / speed        # speed 20~30
引力：p += pull × (pointer - p) / (1+d)²   # pull 40~55
指针离开：只归位，无引力
```

关键结论：**不需要弹簧/阻尼/限速，"平方衰减"本身就是稳定器**——近处跟随、远处不动、拖走归位。

其他组件同理：先确认"平台原生能力"，再决定是否需要 JS 辅助；JS 只做平台做不到的部分。

## 7. 验收

```text
1. 跟手：拖拽/滚动无延迟感，动画可中断
2. 归位：离开后回到目标，不漂移
3. 性能：目标设备（移动 Chrome）帧率可接受
4. 可达性：焦点/键盘/reduced-motion
5. 降级：@supports 回退路径存在
6. 旧写法检查：legacy 模式不出现（或有意保留并说明）
```

## 8. 理由与舍弃

| 设计 | 理由 |
|---|---|
| 现代写法优先 | 平台负责动画/焦点/布局，JS 更少、更稳 |
| 演出形式自建 | MWG 不提供演出/设计，只提供技术面 |
| 技术面转接 | 不维护 204 条兼容细节；随官方更新 |
| 平方衰减引力 | 天然局部，不崩，不需要额外限速 |
| 组件化 | 演出形式可组合、可复用 |

舍弃：

| 方案 | 理由 |
|---|---|
| 直接接入 MWG 全量 | 体积大、更新快、大量内容用不到 |
| 自己维护现代 web 兼容库 | 成本高、易过时 |
| 旧写法 + polyfill | 演出能力/性能/可达性落后 |
| 复杂物理（弹簧/阻尼/限速） | 平方衰减已够；复杂物理引入调参成本 |

## 9. 交接任务（Windows 开发会话）

### 9.1 必读

1. 本文档 §2–§6；
2. [interaction-specialty.md](interaction-specialty.md)（交互专项流程）；
3. [token-context-economy.md](token-context-economy.md)（按需检索）；
4. MWG 仓库（`GoogleChrome/modern-web-guidance`）的 SKILL.md。

### 9.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 写 SKILL.md + 演出形式索引 | 索引小、可检索 |
| 2 | 首批 6–8 条 guide（点阵磁力场/粒子拖拽/滚动叙事/过渡/覆盖层/锚定浮层/3D/色彩） | 每条含演示/参数/验收 |
| 3 | MWG 对接（search/retrieve/legacy-scan） | 技术细节可查、旧写法可扫 |
| 4 | 目标设备验证（移动 Chrome） | 跟手/归位/帧率 |
| 5 | 降级与可达性 | @supports/reduced-motion 生效 |

### 9.3 不做（out of scope）

- 不复制 MWG 全量内容；
- 不做通用 web 框架/组件库；
- 不追求所有浏览器兼容（目标：现代 Chrome/移动 Chrome）；
- 不把技术面写进我们的 guide（转接）。

### 9.4 交接边界

- 本文是方向稿，落地走交互专项的需求单；
- 依赖 MWG 的外部检索（网络/版本）；
- 演出形式与 [video-specialty.md](video-specialty.md) 的音频/文案角色解耦。

## 10. 待确认问题

1. MWG 的版本锁定与更新频率？
2. 我们的 guide 语言（中文为主 + 代码英文）？
3. 组件清单是否进交互专项的技能包？
4. 目标浏览器范围（移动 Chrome 最低版本）？
5. legacy-scan 是否进验收门（作为检查项）？
