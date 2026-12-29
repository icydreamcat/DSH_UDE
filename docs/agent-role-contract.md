# 多智能体分波构图与角色规范

本文定义 Water-Life 分波构图方法的任务单位、角色权限、数据交换与对照实验条件。它描述编排方应遵守的规范。引擎提供文档、渲染、观察和知识检索接口，不能据此推定所有角色均由引擎自动创建，或该方法已经取得可推广的性能优势。

相关定义见 [Skill v2](skill-v2-architecture.md)、[主体分配策略](block-design.md)与[观察协议](jiangtun-protocol.md)。

## 1. 决策范围

`Design Lead` 负责描述相对空间关系，`Block Designer` 负责确定主体形态和数值参数。若规划阶段直接给出路径顶点、圆心、滤镜或材质参数，执行结果将同时受到规划者与制图者的参数选择影响，难以单独评估技法分配的作用。

**主体**指具有独立视觉功能、可作为整体装配的元素集合，例如产品及其投影。一个主体可以包含多层。**波次**指依赖条件已满足、可以并行处理的一组主体。波次顺序决定何时获得参考图，`z_plane` 决定合成深度。两者需要分别记录。

## 2. 基准主体与波次依赖

### 2.1 第一波

根据题材、媒介和必需信息选择一个或多个基准主体（`Source`）。`topic_density.tier` 是任务分类，由 `rationale` 说明选择依据。

| 取值 | 基准主体 | 适用示例 |
|---|---|---|
| `image-led` | 主要图像或承担视觉中心功能的标题 | 电影封面、戏剧海报 |
| `balanced-dual` | 具有明确主次关系的图像与文字主张 | 产品发布、展览主视觉 |
| `info-ordered` | 核心信息及有固定阅读顺序的信息组 | 日程、招聘说明、参数表 |

第一波确定基准主体相对画幅的位置和必要的背景。其渲染结果称为 `Source Plate`。彼此独立且具有明确网格约束的任务可以采用单波并行。

### 2.2 后续波次

第二波及以后的非背景主体通过 `relative_to` 引用先前主体，并说明相对方向、尺度、深度、遮挡或对齐关系。文字、符号、线条、图像与三维场景均可作为主体。二维包围框允许重叠。下层主体保留被遮挡部分的几何形态，以便后续调整位置或制作视差运动。

依赖合成结果的折射、跨主体连接线及全局颗粒等操作安排在其输入可用后执行。若采用两阶段合成，第一阶段生成底图，第二阶段使用该底图处理依赖背景采样的效果。底图由 `Executor` 插入一次。

### 2.3 波次观察

每波的 `Wave Plate` 包含预览图路径和 [plate-summary](../tools/factory/waterlife_check.py) 生成的 JSON。后续主体读取这两项结果，不读取此前主体的可编辑绘制步骤。预览提供形状与遮挡信息，摘要提供可比较的空间统计量。

| 字段 | 计算方法与解释 |
|---|---|
| `bt709_mean` | 对 RGB 字节计算 `0.2126 R + 0.7152 G + 0.0722 B` 后取全图均值。它是编码值的加权统计量，不能解释为实测光度。 |
| `luminance_grid_3x3` | 将图像分为九个区域，分别计算明暗统计量。 |
| `non_bg_coverage`、`non_bg_bbox_norm` | 将与指定背景的 RGB 绝对差之和大于 24 的像素计作非背景，统计覆盖率和归一化外接框。 |
| `quiet_zones_norm` | 根据局部变化与背景差异估计可用区域。该结果不能单独证明文字可读。 |

比较多次输出时应使用相同的背景参数和渲染尺寸。`plate-summary` 需要 Pillow。

## 3. 角色与数据访问范围

规范包含八个职能单元。路由求解属于规则计算，其余单元可由宿主按任务配置。表中职责与 [Rust 服务层实际实现](../engine/crates/ude-service/src/skills.rs)需分别理解。

| 职能 | 输入与输出 | 约束 |
|---|---|---|
| 特征提取器（`Facet`，简化流程可省略） | 从需求提取 `profile_hint`、`intent_tags`、`style_weights`、`forbidden`、`specialty_flags`、`complexity_tier` | 只使用受控标签，不指定知识包、颜色、主体数或构图。 |
| 路由求解器 | 根据特征与索引解析依赖、预算、冲突及候选技法。目标规则包括按体裁展开候选集、按视觉属性分配风格与排列专项顺序。 | 根据显式规则计算，语义歧义交由 `PM` 处理。 |
| `PM` | 核实需求，提出 `pm_additions`，检查排除、补全和预算调整，提供 `StyleContract` | 不读取技法正文或调用绘图工具。除指定品牌色外，不预设色值、主体数量、版式或最终文案。 |
| 专项角色 | `Copy`、`Video-TA`、`Audio`、`Web` 按 `framework_order` 提供稳定的内容引用与时序约束 | 不指定视觉坐标。下游保留经确认的原文与顺序约束。 |
| `Design Lead` | 读取需求、专项输出、可用字体及原理、体裁和风格说明，生成 `WaterLifeBrief` | 不加载或指定 `Txx`，不直接写入可执行几何、材质参数或工具调用。 |
| `Block Designer` | 读取单个 `SubjectCommission`、共享约束、相关内容与技法，以及已有的波次观察。输出外部步骤文件与 `BlockReceipt` | 不读取同波其他主体或前波源码，不创建主文档、不执行最终导出、不重复装入底图。 |
| `Executor` | 按层序与合成阶段装配 `recipe.json`，生成预览和最终图像，在 `exec-log.json` 中记录错误与技术修正 | 仅处理执行问题，如标识符重复和重复底图。不得自行修改设计参数、文案、配色或构图。 |
| `Visual Reviewer` | 对照原始需求、设计意图和最终 PNG，完成一次整体审阅，输出 `ReverseReview` | 需要图像观察能力。区分引擎缺陷、主体局部问题和整体结构问题，不直接改写配方。 |

`framework_order` 的取值为 `before-art`、`parallel-after-beats` 或 `after-art`。例如，视频专项先确定时间节点，音频专项据此并行处理，交互专项在视觉方案确认后接入。文案中的 `arrangement_freedom` 可为 `free-anchor`、`grouped-list` 或 `strict-sequence`。

## 4. 构图任务与校验范围

`Design Lead` 可描述相机方向、透视趋势、材质特征、光照方向、色彩角色、相对体量和允许出血的边缘。可选的 `approx_placement.band` 为归一化参考区域。绝对坐标、尺寸、字号、行高、描边、路径顶点、三维坐标、滤镜参数和具体技法由 `Block` 确定。角色之间不设置统一字数上限或自然语言关键词禁用表。

创作阶段通过 `skill_read(section=...)` 读取机制与步骤，诊断条目留给终稿审阅。`keep_clear_for` 用于保护小字号等有明确阅读要求的内容。后续主体原则上允许跨出参考区域。

以下 `WaterLifeBrief` 描述一个两波任务。其中 `relative_to` 保存主体标识，`visual_direction` 说明相对关系。保存为 UTF-8 编码的 `brief.json` 即可进行结构校验。

```json
{
  "system": "water-life",
  "topic_density": {
    "tier": "image-led",
    "rationale": "展览海报以器物为主要观察对象，标题用于识别展览。"
  },
  "continuity": {
    "canvas_orientation": "portrait",
    "palette_roles": { "ground": "暖白", "ink": "深灰" },
    "typography": "使用本机已安装且覆盖标题字符的同一字体族",
    "light": "主光来自左上方",
    "shared_axes": ["器物的纵向中轴"]
  },
  "anchor_stage": {
    "primary_anchors": ["vessel"],
    "seed_note": "器物位于画幅中部，右侧保留标题空间。"
  },
  "subjects": [
    {
      "subject_id": "vessel",
      "wave": 1,
      "intent": "呈现器物轮廓与表面反射",
      "material_mode": "focal-subject",
      "visual_domain": "scene3d",
      "value_zone": "mid",
      "depth_layer": { "z_plane": 1, "pass": "base", "blend_intent": "opaque" },
      "approx_placement": { "band": [0.1, 0.1, 0.75, 0.9], "overflow": "allowed" },
      "visual_direction": "从略高于器口的位置观察，保留右侧轮廓。",
      "handoff_interface": { "keep_clear_for": [] },
      "open_to_block": "确定器物几何、表面材质和相机参数。"
    },
    {
      "subject_id": "title",
      "wave": 2,
      "relative_to": "vessel",
      "intent": "标示展览名称",
      "material_mode": "reading",
      "visual_domain": "display-type",
      "value_zone": "dark",
      "depth_layer": { "z_plane": 2, "pass": "base", "blend_intent": "opaque" },
      "visual_direction": "标题位于器物右侧，首行与器口上缘对齐。",
      "content_refs": ["headline"],
      "handoff_interface": { "overlaps_over": [] },
      "open_to_block": "确定字号、间距和换行位置。"
    }
  ]
}
```

```powershell
python tools/factory/waterlife_check.py validate-brief "$env:UDE_WORKSPACE/brief.json"
python tools/factory/waterlife_check.py plate-summary "$env:UDE_WORKSPACE/frame-0.png" --bg "#F2F2EC" --out-json "$env:UDE_WORKSPACE/plate.json"
```

第一条命令检查字段、主体标识、锚点、波次依赖、归一化范围及特定的技法和执行字段。提供 `--copy` 文件后还可检查内容引用。正文中的疑似绝对像素描述只产生警告。第二条命令使用[单帧示例](../engine/README.md#单帧渲染与重复测量)的图像演示统计过程，它与上述器物任务相互独立。

## 5. 工作实例调度

本规范采用 [Strategy B](block-design.md) 的一种配置，`blockWorkers = 3`。`block-1`、`block-2`、`block-3` 是可复用的三个工作实例。实例数量限制同时处理的主体数，不限制任务的主体总数。

1. 优先将具有相似技法需求的完整主体分配给同一实例。同一波的同类主体可以并发分配给不同实例。
2. 只加载当前主体尚未获得的技法说明。必要时可通过 `skill_search` 和 `skill_read` 补充材料。完整步骤写入独立文件，对话保留回执。
3. 长任务可根据上下文占用重建会话，保留全局约束与回执摘要。记录会话重建次数，以便解释缓存与耗时差异。
4. 同波实例之间隔离绘制步骤。跨波共享限于预览、统计摘要及必要的全局约束。

## 6. 回执与返修

`BlockReceipt` 包含 `subject_id`、`pool_id`、`wave`、`output_file`、`step_count`、`shape_decisions`、`extra_skills_loaded` 和 `gaps`。回执应区分已执行的操作、尚未解决的问题和缺失的能力。

`Reviewer` 在所有波次完成后检查一次合成图，依据任务目标判断内容完整性、遮挡、裁切、文字可读性及材质表现。无实质缺陷时结束审阅。局部问题返回原实例负责的 1 至 2 个主体，整体构图偏离目标时由 `Lead` 重新确定基准主体。除非用户要求继续调整，默认最多进行一次返修。

返修记录包含 `target_role`（`lead` 或 `block`）、`target_id`、`pool_id_hint`、`observation` 与 `visual_goal`。观察结果需指向具体区域与受影响的要求，数值修正由原责任角色决定。

## 7. 对照实验的隔离与有效性

各实验组应具有相同的授权输入与可比较的运行条件。仅在提示词中要求隔离，无法排除文件检索引入的跨组信息。实验设计需满足以下条件。

1. 每组使用独立的文件系统沙箱，只提供本组需求、文案、授权素材和分配的知识包。禁止读取父目录、其他组和历史结果。
2. 每组从无历史消息的新会话启动，禁止跨组复用对话。
3. 并发测量时每组使用独立的 `ude mcp --stdio` 进程与 `UDE_WORKSPACE`。
4. 归档前审计原始工具和子智能体调用记录。发现越界读取或引用其他组结果时，将该组标为无效并报告原因。

评估方案应预先声明自变量、评价指标、重复次数和无效样本处理方法。未满足隔离条件的结果不用于推断分波构图或上下文分配产生的因果效应。

## 8. 内置控制平面协同协议（`/api/coord/*`）

> 边界说明：本节定义 `ude serve` 内置协同协议的接口语义与已验证的单场景实验记录。协议校验属于运行时状态机与 Schema 约束，不能据此推断该多智能体编排已在任意题材上优于单会话执行。

### 8.1 双轨交接（`waterlife-handoff/v1`）

跨角色交接同时携带两部分内容：自然语言 `letter` 与固定版本的工程 `card`。`card` 内每个字段标注正交的两个维度：

| 维度 | 取值 | 约束 |
|---|---|---|
| `authority` | `open_question < design_promise < hard_bound` | 仅授权角色可提升权限等级，禁止未经授权的升权。 |
| `evidence` | `unverified \| derived \| measured \| observed` | `observed` 与 `measured` 必须附带 `evidence_ref`；缺乏新引用时禁止将 `unverified` 升级为 `observed`。 |

### 8.2 三态工作回执（`waterlife-receipt/v1`）

| 回执状态 | 处理语义 |
|---|---|
| `done_my_part` | 当前角色已完成本职范围并提交产物。 |
| `needs_decision` | 自动开启 `ConsultThread(max_rounds=2)`，保留原话引用（verbatim quote）与当前 `project_rev` 对应的固定 `card`。 |
| `unverified_handoff` | 接口返回 `200 OK` 接收入队至 `review_queue`，供后续审阅确认，不阻断当轮投递。 |

### 8.3 PM 居中磋商线程（`waterlife-consult/v1`）

磋商经由 `PM` 路由，原话引用原样透传。支持两种动作：`say`（发言并消耗一轮额度）与 `pass`（放弃本轮发言，**不**消耗轮次）。磋商期间不阻塞无依赖的同级并行任务执行。

### 8.4 跨 Harness 派发与持久化（`coord-state.json`）

> 边界说明：本节描述内置控制平面与 MCP 协同工具的接口语义。实际并发吞吐与跨宿主稳定性取决于目标 Harness CLI 与模型服务可用性。

- **机械打包派发**：`agent_dispatch` 与 `agent_dispatch_batch` 将任务上下文（交接卡、引用路径、角色预设与目标 Harness）机械打包为派发记录，避免编排侧重复手工拼接提示词。
- **零内容唤醒（Zero-content wakeup）**：派发完成后向目标 worker 发送不含正文载荷的唤醒信号，由 worker 通过 `coord_inbox` / `coord_query` 按需拉取，降低消息通道与上下文重复传输成本。
- **状态持久化**：协同状态（派发队列、回执、交接卡与磋商线程）写入 `coord-state.json`，在 `ude serve` 重启后保持可查询与可恢复。
- **跨 Harness 并发配置**：角色路由、模型覆盖与预设由 `agentProfiles` 描述；并发上限与自动拉起开关由 `concurrency`（`maxParallelWorkers`、`autoSpawnOnDispatch`）控制。

### 8.5 实验证据与适用边界（Exp 4–7）

以下数据均来自单场景测试，仅支持对应测试范围内的陈述，不作为跨题材通用性能结论。

| 实验 | 运行标识 | 关键观测（原值） | 证据范围 |
|---|---|---|---|
| Exp 4 | `exp4-4arm-final` | 4/4 组（`agy`/`dsh` × `blind`/`visual`）均正常完成。 | 验证四臂运行链路可完成，不单独判定视觉优劣。 |
| Exp 6-v2 | `exp6-block-ab-v2` / `exp6-block-ab-v2-fixed` | `Split`（`Arm A`）中 `Designer` 占 `18.7%`（`1.19M` tokens），`Executor` 占 `81.3%`（`5.17M` tokens）。`Combined`（`Arm B`）快 `4.84×`（`140.4s` vs `679.0s`，`0.87M` tokens）。修复 `ude-gpu` 预乘 alpha / `source_alpha` 缺陷并重渲后，两臂成对显著性相关 `saliency_cc = 0.9744`（`centroid_dist = 0.0142`）。 | 单场景 A/B 对比；表明当前 `Split` 成本主要集中在 `Executor` 侧，而非创作端本身。 |
| Exp 7 | `exp7-coord-smoke` | `ok: true`、`clean_isolation: true`、`45.24s`、`180,019` tokens、`23` steps。 | 基础冒烟测试，确认非阻塞并行、原话引用保留及 `unverified_handoff` 入队行为。 |
