# 复杂效果：统一 DesignGraph（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 交接对象：Windows 侧开发会话。落地前请先读 §10 的交接任务清单。
> 关联：[skill-allocation-direction.md](skill-allocation-direction.md)（风格契约引用效果模板）。
> **注意：水墨、柔光玻璃等复杂效果属于图形学前沿问题，本文只定架构与工作流，具体算法需以论文为输入（见 §7）。**

## 0. 一句话

**把材质、程序化纹理、图像算子放进同一张 DesignGraph，用统一的执行与融合策略落地；预设是数据，算法来自论文。**

## 1. 问题与目标

### 1.1 现状不满足需求

| 需求 | 现有实现 | 差距 |
|---|---|---|
| 柔光玻璃（高级） | 单 pass `glass`（blur + tint + rim + sheen） | 缺磨砂噪声、折射、色散 |
| 水墨 | 无专用实现 | 缺笔触纹理、扩散、飞白、纸张 |
| 组合能力 | `effects[]` / `filters[]` 是线性栈 | 无法表达"材质 + 噪声 + 位移 + 合成" |
| 程序化 | `hash_noise` 等是 `effects.rs` 内部函数 | 不可组合、不可复用 |
| 材质参与 2D | `MaterialGraph` 是 3D 表面语义，GPU 不采样 | 2D 效果用不上 |

结论：仓库现在有**成品预设**和**内部原子函数**，缺中间那层"可组合、可执行"的表示。

### 1.2 目标

```text
能力：能表达"材质 + 程序化 + 算子 + 合成"的组合效果
迁移：效果是数据（图模板 + 参数），可被风格契约引用
性能：多 pass 必须融合，否则比单 shader 预设更慢
可验证：中间结果可 dump，节点可单独校验
论文驱动：复杂算法以论文为输入，不直接搬开源实现
```

## 2. 现状盘点

| 层 | 现状 | 位置 |
|---|---|---|
| 算子（隐式） | `hash_noise`、`gradient_image`、`pattern_image`、box blur、dilate/erode、bevel/satin | `engine/crates/ude-gpu/src/effects.rs` |
| 效果/滤镜 | 10 layer effects + 13 canvas filters；GPU 8 条，其余 CPU oracle；有 scope 一律 CPU | `engine/crates/ude-gpu/src/frame_graph.rs`、`effects.rs` |
| 复杂效果 | 仅 `glass` 专用 WGSL（单 pass 9×9 高斯 + tint + rim + sheen） | `engine/crates/ude-gpu/src/glass.wgsl` |
| 材质图 | `MaterialGraph` 10 节点（Color/Scalar/Uv/Texture/Mix/Multiply/NormalMap/BumpHeight/Bsdf/Output），CPU evaluator + 2D bake | `engine/crates/ude-scene3d/src/material_graph.rs` |
| 预设 | `effect_template` 保存/应用命名效果栈 | `engine/crates/ude-mcp` |
| 旧引擎参考 | palette 算子图：pointwise + spatial kernel + mix + noise source | `docs/effects.md` |
| 缺口记录 | "GPU effect graph" 标记为 missing | `docs/completeness-audit.md` |

## 3. 方案对比

### 3.1 方案 A：预制大库

```text
柔光玻璃 v1/v2、水墨 v1/v2、烫金、磨砂……每个一份专用 WGSL + 参数
```

- 优点：单效果质量高、实现直接；
- 缺点：组合爆炸、维护线性增长、不可迁移、用户只能在库里选（与"上限最大化"冲突）。

### 3.2 方案 B：基础算子 + 效果图

- 优点：正交、可组合、覆盖长尾；预设是数据；
- 缺点：需要图执行器与多 pass 调度；调试复杂；性能需融合。

### 3.3 方案 C：材质化 / 程序化

把效果当表面材质，图 → shader codegen。

- 优点：最参数化、理论上单 pass 融合最好；
- 缺点：现有 MaterialGraph 是 3D 语义；codegen 未做；复杂度高。

### 3.4 推荐：B + C 融合（统一 DesignGraph）

**不是两个方案拼接，而是共享同一个 IR 与执行后端**：

```text
2D 效果图 = source + operator + composite
3D 材质图 = source + material + composite
统一后   = 同一张图，material 节点消费 backdrop(Texture)，输出 Surface
```

理由：

- 代码流程一致（拓扑排序 → pass 分组 → GPU 执行）；
- 材质、程序化、算子可以互相组合（玻璃 + 噪声 + 位移 + 合成）；
- 预设是图模板（数据），可被风格契约引用；
- 融合执行（pass 合并 / 单 pass 多采样 / 远期 codegen）才能拿到性能收益。

## 4. 统一 DesignGraph

### 4.1 值类型

```text
Color     常量颜色
Scalar    常量数值
Vector    方向/偏移
Field     区域场（可逐像素求值：噪声、遮罩、梯度）
Texture   图像纹理（图层、素材、中间结果）
Surface   表面描述（材质节点输出，须 raster 后才能参与 2D 合成）
```

所有节点只在这几种类型之间转换，图的合法性可静态校验。

### 4.2 节点分类

| 类别 | 例子 | 输入 → 输出 |
|---|---|---|
| `source` | solid / gradient / noise(fbm/worley) / paper / brush / image | — → Color/Field/Texture |
| `operator` | blur / edge / displace / dilate-erode / threshold / levels / curves / duotone | Field/Texture → Field/Texture |
| `material` | glass / ink / metal / BSDF / normal-map | Texture/Field → Surface |
| `composite` | blend / mask / scope / over | Texture/Surface → Texture |

规则：`Surface` 不能直接进入 `composite.over`，必须先经 `raster` 节点（显式、可检查）。

### 4.3 IR 草案

```json
{
  "schema": "ude.design-graph/v1",
  "nodes": [
    {"id": "bg", "type": "source.gradient",
     "params": {"stops": ["#1A1A1A", "#2E2E2E"], "angle": 90}},
    {"id": "frost", "type": "source.noise",
     "params": {"kind": "fbm", "scale": 0.8, "octaves": 4, "seed": 7}},
    {"id": "blur", "type": "operator.blur",
     "inputs": {"src": "bg"}, "params": {"kind": "gaussian", "radius": "0.02"}},
    {"id": "warp", "type": "operator.displace",
     "inputs": {"src": "blur", "field": "frost"}, "params": {"amount": "0.004"}},
    {"id": "tint", "type": "operator.tint",
     "inputs": {"src": "warp"}, "params": {"color": "#FFFFFF", "fill": 0.12}},
    {"id": "out", "type": "composite.over",
     "inputs": {"base": "bg", "top": "tint"},
     "params": {"blend": "normal", "opacity": 1.0}}
  ]
}
```

规则：

- 参数用相对单位（`0.02` = 画布宽 2%）或 token 引用，不写死 px；
- `seed` 必填（程序化可复现）；
- 每个节点有稳定 id，供 review 与 diff；
- 图默认无环，拓扑排序失败即拒绝。

### 4.4 执行与融合

```text
1) 拓扑排序
2) pass 分组：
   - 同输入的 pointwise 算子合并
   - 同 kernel 的 blur/noise 复用
   - 可融合的邻接节点进同一 pass（单 pass 多采样）
3) 执行：
   - layer-local 优先，避免全画布纹理
   - tile 分块控制峰值显存
   - 中间结果可 dump（调试）
4) 输出：
   - Texture 回合成；Surface 先 raster
```

**关键**：只把图拆成"每节点一个 pass"，性能会比现在的单 shader 预设更差；融合是方案成立的前提。

**前提**：现有 `FrameGraph` 只做"pass 列表 + backend 选择"，不直接支持"同深度合并 / 单 pass 多采样"。落地前需扩展它的 pass 分组能力（或在 DesignGraph 编译层做分组，FrameGraph 只接收已分组的 pass）。这是执行前必须确认的依赖，不是零改动复用。

### 4.5 与 Document 集成

```text
Layer
  effects:  [EffectEntry]     # 保留（兼容旧文档）
  filters:  [FilterEntry]     # 保留
  graph:    DesignGraph       # 新增，优先于 effects/filters
```

- 有 `graph` 时，`effects[]`/`filters[]` 作为 deprecated 路径保留；
- `effect_template` 升级为 `graph_template`（命名图 + 参数槽）；
- `.udep` 存储图（CBOR section），跨设备可复现。

### 4.6 与 MaterialGraph / FrameGraph 的关系

| 现有 | 新架构中的位置 |
|---|---|
| `MaterialGraph` | 作为 `material` 类节点的一个子图；复用其 CPU evaluator 做参考路径 |
| `FrameGraph` | 复用其 pass/backend 调度；DesignGraph 编译到 FrameGraph |
| `effects.rs` 内部函数 | 提升为 `operator` 节点实现（GPU 优先，CPU 作 oracle） |
| `glass.wgsl` | 保留为单 pass 快捷路径；图模式下改写为 material 节点 |

### 4.7 确定性与调试

- 程序化节点只用 seed，不用墙钟随机；
- 中间结果 dump 到工作区缓存（不入库）；
- 节点级校验：输出类型、参数范围、scope 合法性；
- 图与渲染报告绑定（哪个节点产生哪张中间图）。

## 5. 两个 Walkthrough

### 5.1 柔光玻璃

```text
source.gradient(背景)
  → operator.blur(gaussian, 0.02)
  → operator.displace(field=noise, amount=0.004)   # 背景折射
  → operator.tint(#FFFFFF, fill=0.12)              # 磨砂白化
  → operator.chromatic(offset=0.001)               # 色散（可选）
  → material.rim(radius, sheen)                    # 边缘高光
  → raster                                         # Surface → Texture（规则见 §4.1）
  → composite.over(base)
```

现有 `glass` 已覆盖 blur/tint/rim/sheen；缺 noise、displace、chromatic。用图组合后，同一个 `glass` 节点可以参数化出"亚克力/磨砂/厚玻璃"。

### 5.2 水墨

水墨不是纯像素滤镜，是**几何层 + 像素层**：

```text
几何层：path/stroke（已有 trace_brush）+ brush 纹理（缺）
像素层：墨色 levels/duotone（已有）
       扩散 dilate/erode + noise 位移（缺）
       飞白 threshold + mask（部分有）
       纸张 paper noise + 光照（缺）
```

参考图：

```text
source.brush(strokes, texture)
  → operator.levels(ink curve)
  → operator.dilate(1~2px) + operator.displace(paper noise)
  → operator.threshold(飞白)
  → composite.over(paper)
```

这份图只能表达"结构"，像不像由算法与参数决定——所以必须走论文（§7）。

## 6. 论文驱动的工作流（重点）

复杂效果是图形学前沿问题，**不能靠工程直觉硬做**。约定：

```text
paper matrix
  → 选择可实现的数学表示（不复制开源实现）
  → 独立实现（GPU 优先）
  → 评价集 + benchmark
  → 与冻结基线对照
  → 通过后再进图模板/预设
```

评价维度：

| 维度 | 方法 |
|---|---|
| 视觉相似度 | 用户研究 / 参考图对比；PSNR/SSIM 只作辅助 |
| 物理合理性 | 能量守恒、扩散稳定性、无色偏 |
| 性能 | 单帧耗时、显存峰值、pass 数 |
| 可控性 | 参数单调性（调大更模糊/更浓）、可复现（seed） |

论文引用规范：

- 只引用公开论文/技术报告，写明来源与许可；
- 不直接搬开源实现（与 `rejected.md` 的立场一致）；
- 引用的论文进 `docs/` 的参考列表或 `knowledge/references/`（URL-only）；
- 实现前先写"数学表示 + 约束 + 失败边界"。

### 6.1 待调研方向（示意，不是承诺）

| 方向 | 为什么相关 |
|---|---|
| 非真实感渲染（NPR）/ 笔触式渲染 | 水墨的笔触结构、风格化 |
| 水彩/墨水模拟（扩散、沉积、飞白） | 水墨的像素层 |
| 粗糙表面的折射与透射 | 柔光玻璃的物理近似 |
| 程序化噪声（Perlin/Worley/Gabor） | 磨砂、纸张、飞白纹理 |
| 可微渲染 / 风格迁移 | 参数与评价的自动化（远期） |

## 7. 理由汇总

| 设计 | 理由 |
|---|---|
| 统一 IR | 材质、程序化、算子同图，才能组合出复杂效果 |
| 值类型约束 | 防止"材质当滤镜用"，保证图可校验 |
| 融合执行 | 多 pass 不融合会比现状更慢；融合才有性能收益 |
| 预设数据化 | 加预设不加代码，与风格契约天然衔接 |
| 论文驱动 | 复杂效果的正确性不能靠调参猜 |
| 保留旧路径 | `effects[]`/`filters[]` 兼容，避免一次性重构 |

## 8. 舍弃的方案

| 方案 | 舍弃理由 |
|---|---|
| 每个复杂效果一个专用 shader（方案 A） | 组合爆炸、不可迁移、上限被库锁死 |
| 只做算子图不做融合 | 多 pass 性能反噬，比现状更差 |
| 把 MaterialGraph 直接当 2D 效果图 | 3D 表面语义与图像语义混淆，边界失控 |
| 图里允许任意节点互连 | 类型不合法、不可校验、调试困难 |
| 用 CPU 参考路径当生产 | 性能不可接受，只作 oracle |
| 直接移植旧引擎 JS 实现 | 数值/性能未验证；应重写并对照 |
| 先做 UI/预设库再做图 | 没有图，预设只能堆 shader，回到方案 A |

## 9. 风险与开放问题

1. **图爆炸**：节点多后调试困难 → 中间结果可视化 + 节点级校验；
2. **性能反噬**：融合策略不达标时，图模式可能慢于现状 → 先做基准再推广；
3. **语义边界**：Surface 与 Texture 的转换规则要严格；
4. **跨设备**：GPU 后端差异导致图结果不一致 → 容差 + 降级；
5. **论文落地周期**：水墨/玻璃的算法可能需要多轮实验，不能承诺时间；
6. **兼容成本**：`graph` 与 `effects[]`/`filters[]` 双路径并存期，测试要覆盖两者；
7. **评价主观性**：水墨"像不像"难以量化，需要建立参考集与评分协议。

## 10. 交接任务（Windows 开发会话）

### 10.1 必读

1. 本文档 §1–§6；
2. `docs/effects.md`（现有能力与旧引擎算子图）；
3. `docs/material-system.md`（MaterialGraph 语义与边界）；
4. `docs/render-pipeline.md`、`docs/render-graph.md`（执行链）；
5. `docs/architecture.md` §12（active 边界）。

### 10.2 实现顺序与验收

| 步骤 | 做什么 | 验收（可机械检查） |
|---|---|---|
| 1 | IR schema + 类型校验（值类型、无环、参数范围） | 非法图被拒绝；合法图可序列化 |
| 2 | 算子层第一批：blur / noise / displace / levels / tint / threshold | 每个算子有单测与确定性（seed） |
| 3 | 图执行器 + pass 分组（复用 FrameGraph） | 3 节点图可出图；中间结果可 dump |
| 4 | 柔光玻璃 walkthrough（§5.1） | 参数单调性测试；与 `glass` 单 pass 对照 |
| 5 | 图模板 + 预设（`graph_template`） | 同模板两种画布尺寸结果一致 |
| 6 | 水墨专项（论文先行，§6） | 先交 paper matrix 与数学表示，再实现 |
| 7 | 融合优化（pointwise 合并/单 pass 多采样） | 图模式不比现状慢（同画布同效果） |

### 10.3 不做（out of scope）

- 不在第一步就做 codegen；
- 不把 3D 材质编辑器塞进本期；
- 不承诺水墨/玻璃的视觉质量时间表（论文驱动）；
- 不破坏 `effects[]`/`filters[]` 兼容路径。

### 10.4 交接边界

- 本文是方向稿，落地需单独立项，不进 `architecture.md` §12；
- 依赖前两篇方向稿的成果：skill 分配（技法模板）与风格契约（预设引用）；
- 复杂算法实现前必须先有 §6 的论文矩阵与评价集。
