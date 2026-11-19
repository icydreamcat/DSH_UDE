# Block 的区域、元素与手法：从节点声明到设计翻译（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；现有实现以 [block-design.md](../block-design.md) 为准。
> 关联：[video-specialty.md](video-specialty.md)（框架内设计）、[interaction-specialty.md](interaction-specialty.md)（单向流程）、[complex-effects.md](complex-effects.md)（手法与效果图）。
> 交接对象：Windows 侧开发会话。落地前先读 §11。
> **本文只定义扩展，不修改现有文档；落地时以独立需求单进入。**

## 0. 一句话

**BlockBrief 停留在"节点声明"是不够的：Lead 要划分区域，BlockBrief 要定义每区域塞什么，BlockDesign 要声明用什么手法——否则执行层只能自己猜"怎么做"。**

## 1. 问题（以"画一个苹果"为例）

现有 `block-design.md`：

```text
BlockBrief: intent / bounds / required elements / density / maxDepth / childrenAllowed / acceptance
BlockDesign: 声明 nodes[]（稳定 id 的图层）
Executor:    只能创建声明过的层，做微调
```

缺失：

| 缺什么 | 后果 |
|---|---|
| **区域划分** | Lead 只给 bounds，没有"画面 → N 个区域"的显式划分 |
| **每区域塞几个东西** | `required elements` 与区域没有绑定，执行自己判断密度 |
| **手法（怎么做）** | BlockDesign 只声明"有哪些节点"，不声明"每个元素用什么手法" |

以苹果为例：

```text
意图：完整红苹果，食欲感，克制高级
现有产出：nodes[] = [body, highlight, stem, leaf]
缺：body 用径向渐变还是 3D？高光是模糊层还是硬白？
    叶子用矢量还是纹理？这些"怎么做"没人定义
```

结果：执行层自由发挥，或照抄别人的参数——"抽象概念"没有翻译成"执行内容"。

## 2. 三层翻译链

```text
意图（Lead）
  → 区域 / 元素（BlockBrief）
    → 手法（BlockDesign）
      → 实现（Executor）
```

| 层 | 角色 | 产出 | 不做什么 |
|---|---|---|---|
| 意图 | Design Lead | 全局架构、区域划分、BlockBrief[] | 不写手法/参数 |
| 区域/元素 | Lead → BlockBrief | bounds、required elements、density | 不写实现 |
| 手法 | Block Designer | elements + method[]（每个元素怎么做） | 不写参数/代码 |
| 实现 | Executor | layer/pass/参数/证据 | 不改方案 |

## 3. BlockBrief 扩展（功能约束）

```yaml
# 新增/明确的字段
region: {id, bounds, role}          # 区域：id/边界/角色（hero/背景/装饰）
elements:                            # 每区域塞什么（数量与类型）
  - {id, kind: shape|text|image|effect, required: true}
density: {min, max, unit: "elements/region"}   # 密度（几个）
methodHints: []                      # 可选：Lead 给的手法方向（不是规定）
```

约束：

- `elements` 必须能映射到 BlockDesign 的节点（硬校验：每个 element 有对应节点）；
- `density` 与 `elements` 数量一致（硬校验）；
- `methodHints` 只是方向，Block 可以不用（避免 Lead 越界写手法）。

## 4. BlockDesign 扩展（功能约束）

```yaml
nodes: []                            # 现有：稳定 id 的图层
elements:                            # 新增：元素 → 节点映射
  - {elementId, nodeId}
methods:                             # 新增：每个元素的手法
  - {elementId, method: gradient|shadow|blur|mask|vector|3d|generated,
     reason, fallbacks: []}
constraints:                         # 继承：预算/风格码
  {maxLayers, styleCode, perfBudget}
```

约束：

- 每个 `element` 必须有 `method`（硬校验：无 method 的 element 拒绝）；
- `method` 必须是白名单值（渐变/阴影/模糊/遮罩/矢量/3D/生成）；
- `nodes[]` 数量 ≤ `maxLayers`；
- `method` 与 effect 图/手法库对应（可映射到 DesignGraph 节点或现有 effect）。

## 5. 功能约束（工具面与硬门）

| 环 | 约束 |
|---|---|
| `design_block`（写 brief） | 必填 region/elements/density；elements 与 region 绑定 |
| `design_block`（写 design） | 必填 elements/methods；method 白名单；无 method 拒绝 |
| `design_apply` | 只能创建 nodes[] 声明的图层（现有） |
| `execution_recipe` | 按 methods 编译（渐变/阴影/… → 对应实现） |
| 硬门 | element↔node 映射完整；method 非空；layer 数 ≤ 预算；无跨块 |
| 权限 | Lead 写 region/elements/density；Block 写 elements/methods；Executor 不写设计 |

## 6. 可验证 vs 不可验证（苹果流程）

```text
Lead：意图 + 区域 + 元素 + 密度（可验证）
Block：elements + methods（手法可检查；"像不像"不可验证）
Executor：按 methods 实现（层/参数/证据）
评审：参考 + 候选 + 二元结论 + 可命名缺陷（"高光太硬"）
```

- 可验证：区域/元素数/手法白名单/层数/性能/验收锚点；
- 不可验证：像不像、食欲感、高级感 → 参考图 + 评审，不靠字段。

## 7. 与现有文档映射

| 现有 | 扩展 |
|---|---|
| `block-design.md` 的 BlockBrief 字段 | 加 region/elements/density |
| `block-design.md` 的 BlockDesign.nodes[] | 加 elements/methods |
| `design_block` 工具 | 新字段必填 + 硬校验 |
| `execution_recipe` | 按 methods 编译 |
| 风格契约/预算 | methods 受 maxLayers/styleCode 约束 |
| `video-specialty` 框架内设计 | Block 在 beat/区域内工作 |
| `interaction-specialty` 单向流程 | 手法由 Block 定，不回设计代理 |

## 8. 理由

| 设计 | 理由 |
|---|---|
| 区域划分归 Lead | 它是全局架构，知道画面怎么切 |
| 元素/密度在 BlockBrief | 设计意图需要落到"塞什么/几个" |
| 手法归 Block | 设计层不写实现，执行层不做设计判断；block 是技术策划 |
| method 白名单 | 防止执行层随意选型；也便于映射到 effect/DesignGraph |
| element↔node 硬校验 | 防止"声明一套、实现另一套" |
| 不可验证走评审 | 参考+候选+二元结论，不用字段硬凑 |

## 9. 舍弃方案

| 方案 | 理由 |
|---|---|
| Lead 直接写手法/参数 | 越界，且执行失去优化空间 |
| 只给 nodes 不定义手法 | 执行自由发挥，一致性差 |
| 用自由文本描述手法 | 不可校验，无法映射到实现 |
| 用 AI 视觉评分判"像不像" | 不稳定，容易被凑分 |
| 改现有 `block-design.md` 结构 | 破坏既有契约；用扩展+独立需求单 |

## 10. 风险

1. **字段膨胀**：region/elements/density/methods 太多 → 先做最小集，观察使用率；
2. **Lead 越界**：手写 method → 用 `methodHints` 冒烟，不强制；
3. **method 白名单不全**：新效果无法表达 → 白名单可扩展，需决策记录；
4. **校验过严**：小任务也强制 region/methods → 提供 `minimal` 模式；
5. **评审缺失**："像不像"无人判 → 参考集 + 评审人（或艺术代理）。

## 11. 交接任务（Windows 开发会话）

### 11.1 必读

1. 本文档 §3–§5；
2. `docs/block-design.md`（现有 BlockBrief/BlockDesign/硬门）；
3. `docs/architecture.md` §7（角色与写权限）；
4. [complex-effects.md](complex-effects.md)（手法对应的效果图）。

### 11.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | BlockBrief schema 扩展（region/elements/density） | 校验通过；元素与区域绑定 |
| 2 | BlockDesign schema 扩展（elements/methods） | method 白名单；无 method 拒绝 |
| 3 | element↔node 硬门 | 不完整则拒绝 |
| 4 | execution_recipe 按 methods 编译 | 手法可映射到实现 |
| 5 | 权限与越界检查 | Lead/Block/Executor 写权限正确 |
| 6 | 评审闭环（参考/候选/二元结论） | 不可验证项有评审记录 |

### 11.3 不做（out of scope）

- 不修改现有 `block-design.md` 的既有契约；
- 不让 Lead 写 method/参数；
- 不用视觉评分代替评审；
- 不一次性做全 region/method 体系（先最小集）。

### 11.4 交接边界

- 本文是扩展方向稿，落地走独立需求单；
- 依赖现有 `design_block`/`design_apply`/`execution_recipe`；
- 与视频/交互专项的"框架内设计"对齐。

## 12. 待确认问题

1. region 是否直接映射 document 的 group 层级？
2. elements 的 kind 枚举（shape/text/image/effect）够不够？
3. method 白名单的初始集合？
4. `minimal` 模式是否允许省略 region/methods？
5. element↔node 校验放在 design_apply 还是 execution 前？
6. 不可验证项的评审记录存哪里（artifact/design 目录）？
