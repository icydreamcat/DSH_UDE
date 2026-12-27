# UDE 全链路代理职能契约与水生命系统（Water-Life System）

> **status: ACTIVE SPEC（定稿于 2026-12-11，维护者 `[Gemini-Neon]`）**
> 关联规范：[skill-v2-architecture.md](skill-v2-architecture.md) · [skill-v2-checklist.md](skill-v2-checklist.md) · [block-design.md](block-design.md)
> 现状快照：[architecture.md](architecture.md) · [current-state.md](current-state.md)

---

## 1. 一句话原则

**规划者只描述画面与空间关系，制图者全权掌握造型与具体参数；不靠死字数上限与关键词黑名单管人，而靠清晰的契约边界与层间隔离让各角色各司其职。**

- 此前端到端实测证明：`Design Lead` 不加载 `technique`（`Txx`）技法 Skill，一旦越权把圆心、坐标与滤镜参数写死在发包单里，`Block` 就退化成抄写员，整套技法层被系统性绕过。
- 本契约同时废除“先画全画幅通用版式壳，再往格子里填素材”的扁平做法，确立 **水生命系统（Water-Life System）** 作为 UDE 的核心构图与逐波调度模型。

---

## 2. 水生命系统（Water-Life System）

> *源于同一个水源，在一层一层浪花中衍生出江河湖海。*

**平面只是最终交付态，绝不是创作空间。** 设计师在二维画布上搭建的是具有前、中、后、远景纵深的微型空间舞台，再通过遮挡、尺度反差、光雾、投影、折射与混合模式让画面融合。构图不从“通用版式模板”开始，而从**体裁 × 题材 × 真实必载内容**由内向外生长：

1. **定源（`Source` / 基准锚点，Wave 1）**
   - 先盘点本任务“拿掉什么就不成立”，由题材与必载信息量决定基准形态，**不套通用排版偏见**：
     - `image-led`（画面主导，如戏剧宣传海报、电影封面）：情绪画面主体或剧名巨字为基准锚点，高留白、强纵深、极低文字承载；
     - `balanced-dual`（双锚平衡，如产品/架构发布、展览主视觉）：视觉证明体与核心主张形成一主一副双锚（分清压倒性轻重，避免势均力敌均分），其余特征为从属锚附层；
     - `info-ordered`（信息秩序主导，如招聘海报、日程表、参数公告）：核心主张 + 结构化信息群本身就是基准锚点，**顺应逻辑采用清晰格网/模块或表格化版式**。
   - **只有基准锚点本身**需要相对画幅钉下第一颗落脚点（与必要底场构成 Wave 1），渲染落盘为 **源板（`Source Plate`）**。
2. **衍流（`Waves` / 元素对元素相对生长，Wave 2+）**
   - “相对设计”指**相对于基准锚点及其他已落位元素**，而非相对于画布矩形的固定角落。
   - 后续必载元素逐一说明：`relative_to`（挂靠在哪个已落位主体上）、位于其哪一侧与哪一层深度（远场 / 中景 / 切挡前步 / 近眼贴面）、相对它的体量轻重，以及融合动作（局部遮挡、跨界叠印/反色、投影接地、笔画/负形咬合、导引线牵引）。
   - 文字、编号、icon、徽标、线条、色块与影像/3D 一律作为同源图形材料参与生长（详见原理层 `L07 · graphic-element-unification`）。
3. **汇海（`Convergence` / 跨界介质与收口波）**
   - 必须压在既有成品之上的跨界透射介质（如双 Pass 磨砂玻璃）、贯通衔接线或全局压合氛围（如极轻单次胶片颗粒），在最后波次完成收口。
   - 每次波次完成后，由 `Executor` 渲染 **`Wave Plate`** 并经 `tools/factory/waterlife_check.py plate-summary` 提取 **双轨渲染事实**：
     1. 渲染图路径（供多模态模型直接看图咬合融合）；
     2. 轻量结构化摘要 JSON（画幅、BT.709 均值、3×3 粗明度网格、非背景外接框归一化区间、最大低噪净空区，供纯文本模型精准锚定）。
   - 后续波次的 `Block` **只读 `Wave Plate` 渲染事实，不读前波 `Block` 的源码/JSON**，既保持单向不可篡改与上下文干净，又彻底消除全盲拼图的撞车与硬墙感。

*(注：对于高度规则且彼此独立的纯模块信息任务，如标准日程格，`Lead` 可显式压缩为单波并行，不必机械拆波。)*

---

## 3. 全链路 8 角色职能与越权红线

> **硬约束**：本契约**不对任何代理设置固定字数、字符数或字节数上下限**（任务体量随复杂度自然伸缩）；也**不对 `Lead` 的自然语言描述设关键词黑名单**（如“镜头方位、微俯、长焦压缩、拉丝雾感、柔和长影”属于合法导演描述词）。

| 顺位 | 角色 | 输入上下文（隔离范围） | 核心职责与唯一产出 | 明确禁止（越权红线） |
|---|---|---|---|---|
| 1 | **Facet 抽取器**<br>（轻量 LLM，Fast Path 可跳过） | 用户原始需求 + 受控标签枚举 | 抽取结构化意图：`{profile_hint, intent_tags, style_weights, forbidden, specialty_flags, complexity_tier}` | 不读 Skill 正文；不直接选 Skill ID；不定色值、构图或主体数 |
| 2 | **确定性路由求解器**<br>（`ude-service::skills`，零 LLM） | Facet + `knowledge/index.json` + `design://fonts` 本机字体清单 | 按 `Profile` 枢纽展开元层与体裁元数据映射的候选 `Txx` 池、计算多风格 `owns` 归属、拦截同主体 `conflicts`、标出跨主体 `soft_tensions`、排出 `specialty` 顺位 | 不做语义推理与审美改写 |
| 3 | **PM 代理**<br>（意图翻译与隐性补全） | 用户需求 + 求解器摘要 + `index.json` 索引（**无 `Txx` 正文、无绘图工具**） | 输出核实后的需求事实表、补全隐性技法需求 `pm_additions`、跑 3 步校验（排除 / 补全 / 让位）、签发 `StyleContract` 短码 | **禁预设主体/Block 数量或按工具类型列槽位**；禁代写死 hex 色值（用户自带品牌 VI 硬色除外）；禁替文案写终稿；禁插手构图 |
| 4 | **平级专项代理**<br>（`Copy / Video-TA / Audio / Web`） | PM 事实表 + 上游冻结契约 + 命中的 1 条 `X-XX`（写代码时按需读 `examples/*`） | 按 `framework_order`（`before-art` / `parallel-after-beats` / `after-art`）输出带稳定引用键的单向冻结硬契约；文案并列条目可标 `arrangement_freedom`（`free-anchor` / `grouped-list` / `strict-sequence`） | 不定视觉坐标与表格排版；下游视觉不得私改冻结文案原字 |
| 5 | **Design Lead**<br>（美术指导 / 水源规划者） | PM 短契约 + 上游冻结契约 + 本机字体白名单 + `Lxx`（含 `L07`）+ 1 个 `Pxx` 枢纽与命中微卡 + 命中 `Sxx`（**完全不知道 `Txx` 存在**） | 输出水生命发包契约 `WaterLifeBrief`：判断 `topic_density`、定下 Wave 1 基准锚点、按元素对元素相对关系规划后续波次完整主体（含 2.5D `z_plane`、融合意图、全局连续性锚点与单向搭接接口），并决定波次节奏 | **禁加载、引用或点名任何 `Txx` 技法短码**；**禁直写绝对参数**；禁写成互不重叠的二维地图切片；禁用 1px 外接框算数替代视觉构图判断 |
| 6 | **固定三池 Block Designer**<br>（`block-1 / block-2 / block-3`，承接 `block-design.md` `Strategy B`） | 仅读**当前分派的单个 `SubjectCommission`** + 全局连续性 + 引用到的冻结文案 + 派发器按该主体视觉域自动装配的 `Txx`（+ Wave ≥ 2 时的 `Wave Plate` 双轨渲染事实；不够时可自主 `skill_search / skill_read` 逃生舱） | **在相对区域与单向接口内全权自主创作单个完整主体**（造型、边缘、内部结构、材质、用光、字形图形化加工与全部引擎参数）；主体外围透明，**下层画完整、不做拼图式抠边停笔**；步骤写盘外置，对话内仅回传简短 `BlockReceipt` | 严禁读同波兄弟设计或前波主体源码 JSON；禁调 `doc_create` / 最终 `render_export`；禁自行 `image_add` 装配器负责的 Pass-A 合图底板；禁篡改全局光向 / 字族 / 冻结文案原字 |
| 7 | **Executor**<br>（装配与渲染执行器，**0 设计 Skill**） | 各 `Block` 外置步骤 JSON + 波次/层序表 + 按需 `tools_schema`（`compact` 面） | 按 `z_plane` 与 Pass A/B 装配 `recipe.json`、生成中间 `Source/Wave Plate` 与终稿、后置单次全局后处理（如 `filmGrain`）、去重重名 id 与重复 Pass 底图、将临时脚本收入独立子目录并落盘 `exec-log.json`（含原始错误与最小无损技术修复） | **零审美干预**（不改构图、配色、文案及作者数值）；不读设计 `SKILL.md` |
| 8 | **Visual Reviewer / Critic**<br>（单次全图反向审阅，须具备视觉看图能力） | 用户初始需求 + PM 设计意图与 `WaterLifeBrief` + 最终渲染 PNG（不以配方自述 `0 error` 替代看图） | 以初始目标为基准做 **1 次全图反向审阅**——对照需求与设计目的，直指“哪些地方没做到或做坏了”（如材质/形态未兑现、坏遮挡、字距裂词/裁边/窜读、违和异色、读性受损、水源失衡或题材错配）：<br>· 均满足 → 直接交付；<br>· 局部问题 → **仅返原池对应 `1–2` 个主体**；<br>· 根上偏离目标或题材形态 → **打回 `Lead` 重定水源** | 不强制凑项打分；不直接手改配方像素；不在坏水源上靠修细节打补丁；不把引擎缺陷错判为设计师失误 |

*(音 / 视频 / Web 场景无缝复用：`Video-TA` 先定时间轴 Beats，因每个 Block 产出的都是画完整的可叠搭主体，天然支持视差运镜与错峰入场；`Audio` 并行挂接 Beats；`Web` 在视觉终稿冻结后接管交互演出。)*

---

## 4. `Design Lead` 核心纪律：描述画面，禁直写绝对参数

- **允许（描述画面与相对关系）**：
  - 题材信息密度判断与主/副锚点定性；
  - 粗粒度相对参考带（可选 `approx_placement.band: [x0, y0, x1, y1]`，归一化 `0..1`）与朝向/倾角趋势、主动出血边；
  - 镜头方位、机位高低与透视压缩感（如“镜头偏低微俯、带克制长焦压缩感，从左侧微斜望向金属主体”）；
  - 材质、光泽、光质与影调感觉（如“拉丝暖铜质感、略收反射不刺眼”“暗场边缘带微弱冷灰轮廓反光，不与底色糊死”）；
  - 主体相对彼此的方位、纵深层位、遮挡/穿透/叠印/折射关系与色板角色名。
- **正反分离按章节加载（复用既有 `skill_read(section=...)`，先正向发散做满，后否定收口检验）**：
  - **创作阶段（`Lead` / `Block`）**：仅加载各层 Skill 的**正向章节**（`Logic` 机制、`Profile` 使命/光谱/融合关系、`Style` 美学内核与原语、`Technique` 施工主干），**禁止把 `症状诊断表`、`刻板失真（判退回）`、`塌陷警报` 与成串 `when_not` 否定条款提前灌入创作前端**。`Lead` 发包单写**正向画面命题**（戏眼、冲突、咬合与配色撑势），避免用大量“禁止/不得/极克制”与互相排斥的 `keep_clear_for` 把主体锁进各自安全泡泡（`keep_clear_for` 仅用于极小阅读文字避脏，不在展示主标与图形主体间互筑空白沟；`Wave 2+` 原则上不设 `overflow: "none"` 硬围栏）。
  - **终局审阅阶段（`Visual Reviewer`）**：一次性加载用户初始目标 + 后置的否定条例 / 症状诊断表 / 刻板失真对照，直看渲染 PNG 完成单次全图反向查错。
- **禁止（直写绝对参数）**：
  - 绝对像素坐标、宽高、字号、行高、描边宽度或圆角像素（如 `[1122, 264, 726, 744]`、`size: 80`、`stroke: 2px`）；
  - 路径顶点/镂空数组、圆心与半径精确数值；
  - 3D 精确 `(x, y, z)` 坐标与渲染参数数值（如 `fov: 30.0`、`roughness: 0.16`、`metalness: 1.0`）；
  - 逐层滤镜/效果参数块、可执行工具调用名与 `steps[]` 数组；
  - 任何 `Txx` 技法短码（由派发路由自动挂给 `Block`）。

### `Lead → Block` 发包结构（`WaterLifeBrief`）

```jsonc
{
  "system": "water-life",
  "topic_density": {
    "tier": "image-led | balanced-dual | info-ordered",
    "rationale": "结合体裁、题材与实际必载内容量，说明为何由此决定锚点形态"
  },
  "continuity": {
    "canvas_orientation": "landscape 16:9",
    "palette_roles": { "ground": "暖白非涂布纸感", "dark_field": "深炭冷黑", "ink": "近黑墨色", "signal": "克制信号橙" },
    "font_families": ["<从 design://fonts 选出的已装字体>"],
    "key_light_direction": "左上方主光、影落右下（全画幅一致）",
    "shared_axes": ["可选：1-2 条相对参考轴的自然语言说明"]
  },
  "anchor_stage": {
    "primary_anchors": ["<Wave 1 核心主体 subject_id>"],
    "seed_note": "说明先钉下什么基准锚点及其在画幅中的势位与留空意图"
  },
  "subjects": [
    {
      "subject_id": "unique-id",
      "wave": 1,
      "intent": "要什么、在画面里起什么作用",
      "material_mode": "backdrop | focal-subject | graphic-mass | reading | bridge",
      "visual_domain": "供路由映射 Txx 的纯视觉域意图（非 Txx 短码，如 scene3d / vector-mark / display-type / editorial-reading / optical-glass / atmosphere-paper）",
      "value_zone": "light | mid | dark | accent",
      "depth_layer": { "z_plane": 1, "pass": "base | post-bake", "blend_intent": "opaque | multiply | difference | frosted-refraction | ..." },
      "relative_to": "Wave >= 2 必填：相对于哪个已落位 subject_id（哪一侧、前后深度、相对体量、融合动作）",
      "approx_placement": { "band": [0.45, 0.0, 1.0, 1.0], "orientation": "vertical", "bleed": ["top", "right", "bottom"], "overflow": "allowed" },
      "visual_direction": "纯画面语言：镜头方位、透视感、造型气质、光影材质感觉、邻接搭配关系",
      "content_refs": ["copy.headline"],
      "handoff_interface": {
        "overlaps_over": [{ "subject_id": "...", "surface_note": "底下跨过的明暗/材质事实" }],
        "keep_clear_for": [{ "subject_id": "...", "approx_zone": "相对哪一侧", "reason": "托住上层阅读态清晰度" }]
      },
      "open_to_block": "明确该主体的具体造型、边缘形态、内部节奏与全部数值参数由 Block 全权决定"
    }
  ]
}
```

> 交接校验由 `tools/factory/waterlife_check.py validate-brief` 执行：**仅校验结构完整性、锚点/波次依赖、`content_refs` 存在性、不含 `Txx` 指名键与可执行 `steps`、以及 `approx_placement.band` 落在 `0..1` 相对区间内**；对散文中的导演词汇零封杀，疑似绝对像素写法仅输出非阻断 `warnings`。

---

## 5. 固定三池 Block 弹性调度（`blockWorkers = 3`）

继承 [block-design.md](block-design.md) `Strategy B`，运行时默认维持 **3 个常驻 `Block` 池子**（`block-1`、`block-2`、`block-3`），沿水生命系统的波次循环接单，兼顾 **Prompt Prefix 缓存复用、宿主并发安全（最多 3 并发）与跨波风格收敛**：

1. **软亲和泳道（非硬切工具类型）**：跨波调度时优先让同一池子承接气质相近的**完整主体**（减少重复灌入新 `Txx` 与手感跳变）——例如一池偏空间场域/纸面/折射介质、一池偏核心视觉主体/矢量/3D、一池偏展示字融图/阅读排版；但**这是弹性亲和而非硬分工**，若某一波出现 3 个同类完整主体，3 个池子照样同时并发接单。
2. **增量技能装载 + 步骤外置防污染**：每个池子换接下一波新主体时，**仅增量加载尚未读过的新 `Txx`**；上一波产出的完整 JSON 步骤一律落盘外置，池子对话上下文中只保留几行 `BlockReceipt`（做了什么造型选择、实际粗范围、额外加载的 Skill、上报缺口），避免万字 JSON 滚雪球。
3. **长任务摘要轮换**：单池连续承接多波（如 `> 3–4` 波复杂长片）导致上下文明显膨胀时，由调度器携带全局连续性与 `BlockReceipt` 摘要重置该池会话，保持轻快与稳定。
4. **单向隔离底线**：同一波次内的 3 个池子彼此不可见；后一波池子仅接收 `Wave Plate` 双轨事实（图路径 + `plate-summary` JSON），绝不接收他池或前波主体的可编辑源码 JSON。

---

## 6. 块级回执与返修最小契约

- **`Block → Executor / Lead`（`BlockReceipt`）**：
  `{subject_id, pool_id, wave, output_file, step_count, shape_decisions, extra_skills_loaded, gaps}`
- **单次全图反向审阅（`ReverseReview`）**：
  - 全部波次合图后，由**能直看渲染 PNG 的多模态 `Visual Reviewer`** 执行 **1 次全图反向审阅**（不设繁琐波间审稿会，不强制套固定打分项凑毛病）。
  - 唯一准绳：**以用户初始需求与各主体设计目的为基准，反问“哪里没做到、或做坏了”**——**不设一刀切审美口味禁令**（例如要冷峻科研档案时，意外反出的刺眼补色或误裁是缺陷；要猎奇、爆炸、强刺激的先锋冲击时，极高饱和对冲与暴力裁切反而是达成目的）。只拦**违背当前目标与意图的失手**（如材质未兑现、非预期裁切/裂词/窜读、该读清的内容读不清、或整体气场跑偏）。
  - 若无实质缺陷直接交付；若命中问题，输出精简分级返修单：
    `{target_role: "lead" | "block", target_id, pool_id_hint, observation, visual_goal}`（不写像素修改配方；局部返修优先复用原 `pool_id`，最多做 1 次收口返修，除非用户主动要求继续精雕）。

---

## 7. 对照实验与评测沙箱隔离纪律（Sandbox Isolation）

2026-12-28 商业海报三方对照实验（`Arm 0 / Arm A / Arm B`）实测证实：**仅靠提示词禁令无法阻止具备本机文件检索工具的 Agent 跨目录看到先前基线或兄弟实验组**。因此，后续所有 A/B 对照实验与基准评测必须满足以下硬隔离条件：

1. **文件系统沙箱隔离**：为每个实验臂挂载仅包含该臂输入（brief、文案契约、授权资产与路由 Skill）的独立沙箱根目录，禁止 Agent 访问父目录、兄弟臂目录或历史全包测试输出。
2. **零历史独立会话**：每臂使用全新的零历史会话启动，禁止跨臂复用同一对话上下文。
3. **独立引擎子进程**：并发评测时每臂独立拉起 `ude.exe mcp --stdio` 子进程并绑定各自 `UDE_WORKSPACE`（不共享宿主单例 MCP 内存会话）。
4. **事后审计门禁**：回收结果时自动审计原始日志，核验零越界读取、零跨臂引用与 `subagent` / 工具真实调用记录；发现污染即标记为无效对照臂。
