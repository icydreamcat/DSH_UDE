# Skill 分配、校验与风格契约（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 交接对象：Windows 侧开发会话。落地前请先读 §9 的交接任务清单。
> 依据：2026-11-19 的设计讨论 + 最小循环对照实验（§6）。

## 0. 一句话

**基础需求 100% 准确，在硬约束内把上限做到最大；可判定的交给算法，语义判断交给 LLM，PM 只做"补全 + 排除"；风格则固化成"交给代理的契约"，而不是"代理产出的执行"。**

## 1. 问题与目标

### 1.1 现状

```text
PM 出需求
  → 轻量 LLM 调用 skill 分配器
  → 按短路由图给各代理分配 skill
  → 设计代理 → block 代理 → 执行代理
```

### 1.2 已观察到的四个问题

| 编号 | 问题 | 表现 |
|---|---|---|
| P-1 | 单次 LLM 局部最优 | 只做关键词命中，不补 `requires` 依赖；同需求两次分配结果漂移（实验 A 组） |
| P-2 | skill 常驻注入是漂移源 | 每轮都带着，token 线性增长、注意力被稀释；复杂任务三四轮开始漂移 |
| P-3 | 统一上限压制上限 | "每代理 ≤2"让核心块（hero）没有空间放增强项，上限被人为压低 |
| P-4 | 最小集目标错误 | 把"可选增强"当作过度分配扣分，牺牲了设计丰富度 |

### 1.3 目标（分层，不可混淆）

```text
硬目标（不可妥协）：基础需求 100% 满足
  = brief 明确要求 + requires 闭包 + 排除 excludes + 不超预算

软目标（硬目标不破时才最大化）：有价值的增强项尽量用上
  = 有 brief 依据 / 图上有 enhances 关系
  = 在剩余容量内、不制造矛盾
```

**这两个目标是两级，不是加权平均。基础需求失败 = 直接拒绝；增强未发挥 = 提示但可通过。**

## 2. 核心原则

| 原则 | 内容 | 反例（必须避免） |
|---|---|---|
| **P1 分层目标** | 硬目标优先于软目标 | 把"多选了增强"与"漏了必需"同等扣分 |
| **P2 机械保底** | 可判定逻辑（覆盖、闭包、互斥、预算）交给算法，不交给 LLM | 让 LLM 自己检查依赖闭包 |
| **P3 角色分层** | 元层 / 技法层 / 工具层分开，不同角色拿不同层 | 设计代理加载 glass 的参数 |
| **P4 按 block 定预算** | 预算按 block 类型分配，核心块多给增强空间 | 全局"每代理 ≤2" |
| **P5 校验只做两件事** | PM 只做"补全"和"排除"（+ 让位），不做重分配 | PM 凭审美换掉一个增强项 |
| **P6 固化契约而非执行** | 风格码只封"PM 交给代理的授权与约束"，不封 block 的执行结果 | 把图层参数、工具序列写进风格码 |

## 3. 设计（分配与校验）

### 3.1 角色 × skill 层级矩阵

| 角色 | skill 类别 | 数量预算 | 该拿 | 不该拿 |
|---|---|---|---|---|
| PM | 流程 / 验收 | 1–2 | 路由规则、验收清单、翻译规则 | 任何设计/技法 |
| Design Lead（设计代理） | **元层** | 2–3 | 全局架构、节奏/构图、风格系统、层级与色彩体系 | glass/grain 等具体技法 |
| Block：核心（hero） | 技法层（核心） | 3（2 必需 + 1 增强） | 与 hero 相关的技法 | 兄弟块技法、全局架构 |
| Block：氛围（background） | 技法层（轻） | 2（2 必需 + 0 增强） | grain/noise/vignette | 核心块技法 |
| Block：文字（body） | 排版层 | 2（1 必需 + 1 增强） | 字阶/字重/行宽相关 | 图像技法 |
| Block：装饰（decor） | 技法层（轻） | 1（1 必需 + 0 增强） | 单一装饰技法 | 任何多技法组合 |
| Executor | 工具层 | 0 设计 skill | 工具用法、校验清单 | 一切设计判断 |

**理由**：设计代理要做全局一致性 review，技法细节会把它拉进局部讨论（上下文漂移）；block 代理需要足够的技法自由，但必须在锚定范围内。

### 3.2 block 类型预算表

```text
block 类型       基础预算  增强预算  总上限   理由
hero-title         2         1         3      视觉核心，允许一个增强
body-text          2         0         2      排版为主，增强空间小
background         2         0         2      氛围，少而精
decor              1         0         1      装饰，多了就乱
```

规则：

- 预算表是**有限词汇表**，新增 block 类型必须走审批（见 §3.9）；
- brief 可以"调整"预算（"克制" −1，"丰富/高端" +1），但必须经 PM 确认，不能由 LLM 自行放宽；
- 预算表版本化，与 skill 路由图一起管理。

### 3.3 skill 元数据（frontmatter）

每个 skill 文件头部必须可机械解析：

```yaml
id: glass
stage: [block]                 # architecture | block | execute
category: technique            # meta | technique | tool
block_types: [hero-title, card]
trigger: [玻璃, 毛玻璃, 磨砂]
cost: 320                      # 估算 token
requires: [blur]
excludes: [bevel, duotone]
enhances: [gradient]
```

原则：**常驻上下文只注入 id + 一句话 + stage/category 索引；正文按需 `skill_read` 读取，用完即弃。**

### 3.4 短路由图

边类型（必须显式，不能是"相关度"）：

| 边 | 语义 | 求解规则 |
|---|---|---|
| `requires` | 选 A 必须带 B | 依赖闭包（硬） |
| `excludes` | A 与 B 互斥 | 冲突检测（硬） |
| `alternative` | A 可替代 B | 同槽位二选一 |
| `enhances` | A 搭配 B 更好 | 可选加分，不强制 |
| `stage` | 只在某阶段可用 | 阶段过滤 |

**理由**：没有边类型的"相关度网"无法做约束满足，只能靠 LLM 猜。

### 3.5 分配流程（两层匹配 + 图求解）

```text
第一层（角色过滤）：
  PM        → 流程类索引
  Design Lead → 元层类索引
  Executor  → 工具类索引（不选设计 skill）
  Block     → 进入第二层

第二层（block 匹配）：
  block.type → 候选技法池（只含 block_types 匹配的节点）
  目标：基础需求覆盖 + 剩余容量填增强

求解（确定性，可在脚本中实现）：
  1) 从 brief 机械提取标签（关键词 + 排除词）
  2) 命中 → 入口节点
  3) 必需集 = 直接命中(必需) + requires 闭包，排除 excludes
  4) 若必需集超预算 → 返回「预算不足」，PM 打回轻量 LLM 分配器重新分配（PM 不重分配；艺术设计代理是 skill 使用方，不参与分配）
  5) 剩余容量 = 总预算 − |必需集|
  6) 增强候选 = brief 提到但非必需的直接命中 + enhances 指向
  7) 按价值排序（brief 明确指向 > enhances 关系 > 其它），填满剩余容量
  8) 输出：必需集 + 增强集 + 每项理由
```

LLM 的职责只在这里：

```text
- 需求 → 标签/入口的语义映射（含歧义消解）
- 判断"什么是有用的增强"（价值，不是约束）
- 标签缺失时的补全（输出仍交给算法求解）
```

LLM **不负责**：闭包、互斥、预算、最终集合。

### 3.6 PM 校验协议（补全 + 排除 + 让位）

输入：LLM/算法给出的分配、brief 标签、路由图、预算表。

```text
顺序不可颠倒：

1) 排除（exclusion）
   依据：excludes 边、brief 的"不要"、全局架构冲突、重复项
   动作：删掉矛盾项，释放容量
   禁止：因"不喜欢/不够好"删除

2) 补全（completion）
   依据：brief 明确要求、requires 闭包、全局架构硬约束
   动作：补齐缺失项
   禁止：补增强项（那是设计判断，不是 PM 的事）

3) 让位（yield）
   若补全后超预算：
     保留优先级 = brief 明确要求 > requires 闭包 > enhances 增强 > 无依据凑数
     同级按 brief 出现顺序
     必需项永远不为增强项让位
   若必需项放不下 → 置 needs_reassign=true，打回轻量 LLM 分配器重新分配（PM 不硬删必需，也不自行改分配）

4) 输出
   corrected_assignment
   changes[]        # 每条含 added/removed + 依据（brief 行 / 图边 / 预算表）
   needs_reassign   # 只有"必需放不下"时为 true
```

**理由**：补全和排除的依据全部外部化（brief/图/预算表），PM 无需审美判断，因此可机械执行、可回归。

### 3.7 双向握手

```text
分配器（算法 + LLM 标签）→ PM
{
  assignment,
  reason: "玻璃→glass→requires blur；噪点→grain→requires noise",
  conflicts: [],
  confidence: 0.82
}

PM → 分配器
  fast path: 断言全过 → accept（零 LLM 调用）
  revise:    补全/排除/让位 → 返回 changes，算法重算
  reject:    需求本身矛盾 → 回到 brief
```

**fast path 不产生 LLM 调用**；slow path 只在标签缺失、冲突无解、预算不足时触发。

**终止条件**：`revise` 最多 2 轮；每轮算法重算保证必需集单调（不新增未决项）；2 轮后仍冲突 → PM 裁决或退回需求，不再循环握手。

### 3.8 分配记录（artifact）

```json
{
  "blockId": "hero",
  "blockType": "hero-title",
  "budget": {"base": 2, "enhance": 1},
  "required": ["glass", "blur"],
  "enhanced": ["gradient"],
  "removed": [{"skill": "bevel", "reason": "glass excludes bevel"}],
  "source": "algorithm+llm-tags",
  "confidence": 0.82,
  "handshake": "accept"
}
```

这个 artifact 随 BlockDesign 一起走，供 review 与回归使用。

### 3.9 词汇表治理

- block 类型表固定（hero/body/background/decor/caption…），新增需审批；
- skill 的 `block_types` 只能从该表取值；
- 类型表与预算表版本化，变更记录随文档走。

## 4. 理由汇总

| 设计 | 理由 |
|---|---|
| 分层目标（硬/软） | 基础需求是"准"的问题，增强是"上限"的问题；混在一起会导致用"多选"补偿"漏选" |
| 算法保底 | 依赖闭包、互斥、预算都是可判定问题；实验 A 组证明 LLM 会漏闭包 |
| LLM 只做语义 | 语义映射与价值判断是 LLM 优势，闭包推理不是 |
| 角色分层 | 设计代理的上下文必须留给全局判断；技法细节会引发漂移（P-2） |
| 按 block 定预算 | 上限应集中在影响观感的核心块（P-3/P-4） |
| PM 只做补全/排除 | 职责最小化，依据外部化，可机械执行（P-5） |
| 锚定冻结 | 设计代理的长会话也会漂移，锚必须是产物而不是记忆（见 block-design.md 的 Strategy A 风险） |
| skill 索引化 | 常驻只注入索引与契约，正文按需检索，降低漂移源（P-2） |
| 固化 PM 契约 | 风格一致性来自"同样的授权与约束"，不是"照抄执行"（P-6） |

## 5. 舍弃的方案（不要再绕回去）

| 方案 | 做法 | 舍弃理由 |
|---|---|---|
| **纯自然语言 brief** | 只用一段话描述需求 | 有损、不可检查、跨 block 不一致；无法验收 |
| **轻量 LLM 直接分配（无图）** | LLM 看 skill 目录直接选 | 实验 A 组：两次漂移、漏 2 处依赖闭包；不可回归 |
| **LLM 按图直接出最终结果（无 PM）** | LLM 按图一次给出最终分配 | 小图可行，大图/多解时仍可能选次优且无法保证闭包；PM 是兜底 |
| **统一上限「每代理 ≤2」** | 所有角色同一上限 | 压制核心块增强空间，违反"上限最大化"（P-3） |
| **全局最小集** | 只求覆盖，不要增强 | 牺牲设计丰富度；实验 C/B 组的"正确解"其实上限未发挥（P-4） |
| **PM 直接分配 skill** | PM 自己选 skill | PM 上下文膨胀、职责漂移成"第二个设计代理" |
| **全量 skill 常驻注入** | 所有 skill 进 system prompt | 每轮线性占注意力，是最大漂移源（P-2） |
| **设计代理加载技法 skill** | 设计代理也看 glass/grain 参数 | 把全局 review 拉进局部讨论，上下文漂移 |
| **block 类型无限扩张** | 每个任务造新类型 | 预算表失控、无法机械校验 |
| **纯向量检索替代路由图** | 用相似度找 skill | 丢失 requires/excludes 语义，无法做约束满足 |
| **每次握手都走两轮 LLM** | 分配器 + PM 各跑一次 LLM | 成本翻倍且 PM 判断不稳定；改为断言 fast path |
| **把增强当"过度分配"扣分** | 评分只奖励最小集 | 与"上限最大化"目标冲突（P-4） |
| **固化 block 的执行结果** | 把图层参数、工具序列、最终像素写进风格码 | block 失去自由发挥；换任务/尺寸即失效（P-6） |
| **用自增编号/数据库 id 当风格码** | 每个风格分配一个序号 | 不可校验、可篡改、不可去重、无法内容寻址 |
| **跨设备要求 bit-exact** | 解码后要求像素完全一致 | 字体/后端/GPU 差异不可控；应声明容差与降级 |

## 6. 实验证据（2026-11-19 最小循环）

### 6.1 设计

- 需求：科技感海报，hero 要玻璃/渐变/投影，background 要细噪点，禁用 bevel/duotone；
- 图：`glass requires blur`、`grain requires noise`、`shadow requires blur`、`glass excludes bevel`、`gradient excludes duotone`、每代理 ≤2；
- A 组：子代理自由分配（无图）；C 组：子代理按图分配；B 组：确定性求解脚本；
- LLM 组各跑两次独立分配；PM 侧用断言脚本模拟校验。

### 6.2 结果

| 组 | hero | background | 闭包 | 两次一致 | PM |
|---|---|---|---|---|---|
| A run1 | glass, shadow | grain | ❌ 缺 blur×2、noise | — | revise |
| A run2 | glass, gradient | grain, noise | ❌ 缺 blur | 与 run1 不同 | revise |
| C run1/2 | glass, blur | grain, noise | ✅ | 一致 | accept |
| B 算法 | glass, blur | grain, noise | ✅ | 确定性 | accept |

### 6.3 结论

1. 短路由图显著收敛方差（A 摆动，C 稳定）；
2. A 组的错误是"漏闭包"而非"选错"——单次 LLM 做关键词命中，不做依赖传播；
3. B/C 组只给必需集，**按"上限最大化"原则其实未发挥**（上限被统一 ≤2 压住）；
4. 在小图单解场景，LLM 按图可与算法同解；大图多解仍有风险。

### 6.4 局限

样本量小（n=2）、图仅 9 节点单解、未控制温度、未测 token/延迟；结论是"方向成立"，不是统计显著。

### 6.5 复现

最小实验资产（brief、skill 目录、路由图、`solver.py`、`pm_check.py`）保留在本地实验目录（未入库）；复现求解逻辑见 §3.5，校验逻辑见 §3.6。

## 7. 风格契约（StyleContract）

### 7.1 固化的对象：PM 五件套

block 是自由发挥的，所以风格码**不能固化 block 的执行**。要固化的是 PM 交给下游的东西：

| PM 产出 | 内容 | 进码 |
|---|---|---|
| `RequirementSpec` | 需求标签、意图、优先级 | ✅ |
| `GlobalArchitecture` | token 系统、节奏、层级、留白 | ✅ |
| `SkillAssignment` | 角色 × skill 类别 × block 预算 | ✅ |
| `BlockBrief[]` | 锚、意图、约束、验收（模板，非最终值） | ✅ |
| `Guardrails` | 补全/排除/让位规则、路由图、断言 | ✅ |
| `Acceptance` | 验收标准与容差 | ✅ |
| Document / layer 参数 / 工具序列 / 最终像素 | block 的执行结果 | ❌ |

一句话：**码固化的是"宪法"，不是"判例"。**

### 7.2 不进码的清单

- 图层坐标、尺寸、effect/filter 参数、渐变停靠点；
- 工具调用序列（`execution_recipe` 的 steps）；
- 最终像素、渲染产物、PSD/视频；
- 具体文案、图片、字体文件。

这些由 block 在新任务里根据自己的判断重新决定——这正是"自由发挥"的来源。

### 7.3 StyleContract 结构

```json
{
  "schema": "ude.style-contract/v1",
  "architecture": {
    "tokens": {
      "palette": {"ink": "#1A1A1A", "accent": "#8CA33C"},
      "scale": {"display": "2.4em", "body": "1em"},
      "space": {"unit": "8px"},
      "radius": "0.5u"
    },
    "rhythm": {"block_ratio": [0.5, 0.3, 0.2], "density": "medium"},
    "hierarchy": {"levels": 3, "emphasis": "contrast"}
  },
  "allocation": {
    "roles": [{"role": "design-lead", "skill_class": "meta", "budget": 3}],
    "block_types": {"hero-title": {"base": 2, "enhance": 1}}
  },
  "briefs": [
    {
      "block_type": "hero-title",
      "intent": "视觉锚点，克制",
      "anchor": {"position": "top-left", "inset": "0.08"},
      "constraints": ["measure <= 0.55", "palette_size <= 3"],
      "acceptance": ["within(block)", "contrast >= 4.5"]
    }
  ],
  "guardrails": {
    "routing": {"requires": {}, "excludes": {}, "enhances": {}},
    "checks": ["coverage", "closure", "budget"]
  },
  "acceptance": {"tests": ["coverage", "closure"], "tolerance": {"psnr": 32}},
  "compatibility": {
    "engine": "0.8.x",
    "font_fallback": ["sans-serif", "noto-sans-cjk"],
    "backend": ["wgpu-dx12", "wgpu-vulkan"]
  },
  "provenance": {"source": "internal", "license": "MIT OR Apache-2.0"}
}
```

要点：

- `tokens` 用相对单位（em/u/%），不用绝对 px，保证跨尺寸迁移；
- `briefs` 是**模板**，只给 intent/anchor/constraints/acceptance，不给实现；
- `guardrails` 与 `acceptance` 就是 §3.6 的校验规则的固化；
- `compatibility` 声明设备差异与降级策略。

### 7.4 编码：内容寻址

```text
canonical_json(contract)     # 字段排序、数值归一化、去空白
  → SHA-256
  → 短码：ST-7K3F-9Q2X（Base32 Crockford，取前 10~12 位）
```

性质：

- **不可变**：内容变 → 码变；同一个码永远指同一份契约；
- **可校验**：解码时重算 hash 验真；
- **可去重**：相同契约在不同任务里码相同；
- **可追溯**：码与契约版本、skill 版本绑定。

### 7.5 解码与迁移

```text
code → registry 查 contract → 适配器
  1) 尺寸归一化：相对单位 → 目标画布；比例保持，绝对像素不迁
  2) 字体 fallback：按 compatibility 声明替换（引擎无内置字体）
  3) 参数槽填充：内容、主题色、画布尺寸由新任务提供
  4) 能力降级：设备缺技法 → 按降级表替换或提示（不静默移除）
  5) 生成 PM 五件套：架构 + 分配 + block 卡
  → block 自由执行
  → 用同一套 acceptance 校验
```

**关键**：迁移的不是像素，是"同样的授权与约束"；block 在新环境里重新发挥。

### 7.6 为什么"风格一致 + block 自由"

| 一致性来源 | 自由度来源 |
|---|---|
| 同一 `architecture.tokens`（色/字/间距/节奏） | `briefs` 只给模板，不给实现 |
| 同一 `guardrails`（互斥/闭包/预算） | 具体技法由 block 在候选池内自选 |
| 同一 `acceptance`（断言与容差） | 位置/尺寸微调由 block 决定 |
| 同一 `allocation`（角色与预算） | 增强项由 block 在有依据时发挥 |

### 7.7 变体与组合

- **overlays**：`ST-base` + `ST-overlay-accent`，局部覆盖而不复制整份契约；
- **deviations**：允许同一码族内的微调（沿用 `style-decision.schema.json` 的 deviations 字段）；
- **权重**：技法带 `weight`，同一契约下可调强弱，避免风格僵化。

### 7.8 治理

- registry：本地目录 `styles/<code>.json`，先不做服务；
- 审批：复用 `skill_approval` 的 `id + version + hash` 模型，码进入可用集合前需审批；
- 来源：`provenance` 必填，禁止无来源契约；
- 版本：契约不可变，变更生成新码；旧码保留，不原地修改。

## 8. 与现有组件的映射

| 现有 | 新规范中的位置 |
|---|---|
| `BlockBrief`（intent/required/forbidden/acceptance） | 升级为 block card：加 `blockType`、预算、锚（全局约束切片） |
| `BlockDesign` / `design_apply` | 不变；分配 artifact 随 BlockDesign 走 |
| `design_plan`（canvas/shots/elements） | 语言外壳（L1 结构） |
| `execution_recipe` | 不变（L3 执行层）；**不进入风格码** |
| `design_qa` | 扩展为消费断言（覆盖/闭包/互斥/预算） |
| `style-decision.schema.json` | 扩展为 `StyleContract` 的 `architecture` + `deviations` |
| `effect_template` | 单技法复用的最小单位，可被契约引用 |
| `skill_approval`（id+version+hash） | 风格契约审批复用同一模型 |
| `.udep` | 打包载体；`styles/` 可作为工程内资源 |
| skill 四层（logic/profile/style/technique） | 技法层来源；frontmatter 加 `block_types` |
| S-01 skill runtime（OPEN） | 索引 + `skill_read` 的落地点 |
| `agent/preset/ude`、`agent/policy` | 角色 skill 可见性（按 §3.1 矩阵裁剪） |

## 9. 交接任务（Windows 开发会话）

### 9.1 必读

1. 本文档 §1–§5（原则与设计）；
2. `docs/architecture.md` §7（Agent 编排）与 §12（active 边界）；
3. `docs/block-design.md`（角色、隔离契约、Strategy A/B）；
4. `docs/skill-schema.md`（skill 合同）；
5. `docs/current-state.md`（现状与 S-01 缺口）。

### 9.2 实现顺序与验收

| 步骤 | 做什么 | 验收（可机械检查） |
|---|---|---|
| 1 | skill frontmatter 补齐（id/stage/category/block_types/trigger/requires/excludes/enhances/cost） | 所有已发布 skill 可被解析；缺失字段报错 |
| 2 | 路由图 schema + 校验器（边类型、无环、无冲突） | 给定图可校验；非法边被拒绝 |
| 3 | block 类型预算表（版本化） | 表可读；未知类型报错 |
| 4 | 分配器（两层匹配 + 必需集 + 增强填充） | 同一输入两次输出一致（确定性）；A 类错误（漏闭包）为 0 |
| 5 | PM 校验器（排除→补全→让位） | 实验 A 组输入被判 revise 且 changes 可解释；C 组输入 accept |
| 6 | 风格契约 schema + 规范化 + 短码（内容寻址） | 同契约两次编码同码；改一个字段码必变 |
| 7 | 契约提取器（从 PM 五件套生成 contract） | 给定 artifact 可生成 contract；不含 layer/工具序列 |
| 8 | 解码适配器（归一化/字体 fallback/槽位/降级） | 同码应用到不同尺寸内容，tokens 与断言不漂移 |
| 9 | 接入 MCP / preset（skill 索引常驻、正文按需；契约可存取） | 正文不常驻 system prompt；契约可存取且可校验 |

### 9.3 不做（out of scope）

- 不改渲染管线、不碰 wgpu/编码；
- 不在 fast path 增加 LLM 调用；
- 不引入新的 block 类型而不走审批；
- 不把增强项的价值判断交给 PM；
- 不把 block 的执行结果（图层参数、工具序列、像素）写进风格契约。

### 9.4 交接边界

- 本文是方向稿，落地实现需在 `architecture.md` §12 之外单独立项；
- 实现前先补 S-01 的最小切片（索引 + read），否则分配器没有数据源；
- 风格契约依赖 §3 的分配与校验先落地，顺序不要颠倒。

## 10. 开放问题与风险

1. **多解场景**：图更大、多解时，LLM 按图是否稳定，需要 n≥10 的对照实验；
2. **增强价值排序**：当前靠"brief 明确指向 > enhances"，是否足够，需要用真实 brief 校准；
3. **预算表与 brief 的耦合**："克制/丰富"如何机械映射到预算加减，尚无数据；
4. **skill 成本估算**：`cost` 字段需要实测 token，否则预算无法验证；
5. **设计代理的锚定冻结**：需要和 `block-design.md` 的 Strategy A 一起改，否则锚仍然只在会话里；
6. **跨会话连续性**：分配 artifact 是否足够让执行代理"接住"意图，需在真实任务上验证；
7. **契约粒度**：一份契约覆盖整张图，还是按 block 类型分包，需用真实项目校准；
8. **提取器准确性**：从历史 artifact 反推 contract 可能有损，需要人工复核样本；
9. **跨设备容差**：字体 fallback 与后端差异下的可接受 PSNR 阈值，需要实测；
10. **契约僵化**：同一码复用多次是否趋同，需要长期 A/B 观察 deviations 的效果。
