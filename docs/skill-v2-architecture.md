# Skill v2 架构、路由与低 Token 协作规范

> **status: ACTIVE SPEC（更新于 2026-12-11，已同步 `v2.2` 按层规范与 `Water-Life` 水生命系统，维护者 `[Gemini-Neon]`）**
> 权威代理职能与水生命系统契约：[agent-role-contract.md](agent-role-contract.md)。
> 工作守则与推进状态见 [skill-v2-checklist.md](skill-v2-checklist.md)。
> 继承并升级：[skill-allocation-direction.md](方向研究/skill-allocation-direction.md)、[skill-schema.md](skill-schema.md)、[token-context-economy.md](方向研究/token-context-economy.md)、[block-design.md](block-design.md)、[block-region-method.md](方向研究/block-region-method.md)。
> 现状快照与完成度以 [current-state.md](current-state.md) 与 [architecture.md](architecture.md) 为准。

## 1. 一句话定位

**以 `Profile`（体裁）为结构枢纽、以“四层通用设计树 + 平级独立专项包”组织高维专业设计知识；可判定逻辑交给确定性求解器，语义判断与隐性特质补全交给 LLM/PM；底线封死、上限开放；代理间只传稳定短码索引、结构化短契约与引擎外置指针。**

## 2. 仓库物理结构

```text
knowledge/
  index.json                  # 轻量总索引（常驻上下文仅读此文件，含语义短码与路由边）
  categories.json             # 四层 + 平级 specialty 的受控分类表（schemaVersion 2）
  skills/                     # 通用设计四层（跨领域共享）
    logic/<id>/               # L01+ 通用设计心理学、视觉公理与光学修正
    profiles/<id>/            # P01+ 体裁枢纽（SKILL.md 轻枢纽 + cards/*.md 6–8 张按需微卡）
    styles/<id>/              # S01+ 风格语法与八大视觉原语转译字典（含块级技法路由）
    techniques/<id>/          # T01+ Adobe/达芬奇/3D 级实操 SOP（recipe.yaml + preview.png）
  specialties/<id>/           # X-XX01+ 与四层平级的独立专项包（SKILL.md + examples/* 完整契约/代码）
  references/                 # 冷参考与目录清单（不进 index.json，运行态 Agent 不可检索）
    legacy-code-anim-taxonomy.md  # 历史 193 条代码动画转译草稿的纯名称目录（仅作覆盖参考）
```

> 既有 `<repo>/knowledge/skills/logic/` 下的系统操作与流程守则（如 `plan-before-mutate`）继续保留；外部 `<workspace>/research/` 仅存放待人工评审的 Skill 草案包，通过 Skill Studio 人工批准后方可发布进 `knowledge/`。

## 3. 语义短码与 Manifest v2 字段

在保持 `yaml_lite`（单行 JSON flow 映射）与既有 `schemas/skill.schema.json` 向后兼容的前提下，Skill v2 新增以下字段：

| 字段 | 适用层 | 语义 |
|---|---|---|
| `schema_version` | 全部 | 固定为整数 `2` |
| `section_schema` | 全部 | `v2.2` 默认 `"layer-native"`；`v2.3` 水生命试点体裁 `profile` 使用 `"water-life"`（废除全画幅盒线槽位与死坐标模板；旧草案省略时回退五段模板） |
| `code` | 全部 | 语义短码：`^(L\|P\|S\|T)[0-9]{2,3}$` 或 `^X-[A-Z]{2}[0-9]{2,3}$` |
| `code_label` | 全部 | 短码 + 中文标签（如 `T03·合成接地投影与环境光包裹`），用于索引与界面展示 |
| `name_zh` | 全部 | 中文名称 |
| `stage` | 全部 | 适用角色阶段：`["pm" \| "lead" \| "block" \| "execute" \| "specialty"]` |
| `block_types` | 主要 `technique` | 适用块类型白名单（`hero`/`subject`/`background`/`body`/`caption`/`decor`/`frame`/`ui-control`/`scene3d`/`audio-bus`/`timeline`） |
| `enhances` | 全部 | 软协同边（剩余预算内优先补足的增强项） |
| `soft_tensions` | 全部 | 跨 Block 允许的张力边（允许风格对撞；`conflicts` 仅作同 Block 硬互斥） |
| `alternatives` | 全部 | 同槽位替代边 |
| `profile_hub` | `profile` | `{medium, reading_distance, dwell_time, aspect_defaults, info_density, domains[], default_blocks[], default_logic[], default_specialties[], safe_area}` |
| `style_contract` | `style` | 扩展 `{owns_default[], start_from[], principles[], routes[], boundaries[], cliches_banned[], blend_guidance, gates[]}` |
| `technique_spec` | `technique` | `{craft_origin, relative_params{}, engine_primitives[]}`（严禁死像素模板） |
| `specialty_contract` | `specialty` | `{domain, framework_order, upstream_input[], contract_output[], handoff_boundary}` |

## 4. `SKILL.md` v2.2 按层原生结构与倒金字塔预算

为避免统一五段模板造成的跨层权重失真与体裁枢纽膨胀，`v2.2`（`section_schema: "layer-native"`）按五层职责定义专属必填二级标题，并将子材料外置到 `cards/*.md` 与 `examples/*`，运行期经 `skill_read(id, file=..., section=...)` 按需单文件读取（确保单次读取满足 `profile 枢纽 < technique 施工单`）：

| 层级 | 必填二级标题（`validate.py::LAYER_V2_SECTIONS` 机械校验） | 主文件 `SKILL.md` 预算 | 按需子文件 / 实跑产物 |
|---|---|---|---|
| `logic` | `感知与物理机制` / `可执行检验方法` / `症状诊断表` / `跨媒介表现对照` | `~2.0–3.2k` 字符 | 无 |
| `profile`（`water-life` 试点） | `体裁使命与观看特性` / `题材密度与基准锚点光谱` / `空间手法倾向与融合选卡` | 精悍无水话（不设死字数限） | `cards/*.md`（可组合的元素相对挂靠与空间融合卡 + 可选物理规格冷查卡；零盒线图、零小数坐标） |
| `profile`（`layer-native` 待迁移） | `物理边界与硬指标` / `视觉域与槽位词典` / `结构原型小库` / `选型决策表` / `体裁专属参考子库` / `下游 BlockBrief 模板` | `~1.8–4.0k` 字符 | 待试点验真后批量迁入 `water-life` |
| `style` | `美学内核与谱系` / `八大视觉原语转译表` / `真风骨与刻板模仿对照` / `技法路由授权区间` / `混血权重让渡规则` | `~2.2–3.5k` 字符 | 无（`w >= 0.30` 时覆盖 `Profile.style_tokens`，冲突按 Block 作用域声明） |
| `technique` | `输入前提与前置条件` / `图层树与通道拓扑` / `分步施工流程` / `强度档位参数表` / `渲染排错表` / `引擎能力边界与降级` | `~3.0–7.0k` 字符 | 全真实 MCP 字段 `recipe.yaml`（零 `note` 占位）+ 引擎实跑 `preview.png` |
| `specialty` | `管线顺位与硬契约` / `专业操作方法库` / `差稿与成稿对照` / `交接与验收门` | `~2.4–3.9k` 字符 | `examples/*`（完整 YAML 契约或可运行 HTML/CSS/JS 蓝图） |

质量与证据约定：
- **零元话术**：面向运行时代理加载的 Skill 正文、`id`、`thesis`、`summary` 与微卡内，严禁出现后训练策略、模型缺陷或系统控制意图等元话术；一律使用设计心理学、光学、摄影、排印、音频与 Web 平台本行语言。
- **先查证后落笔**：外部行业标准与引擎参数须核对一手资料及 Rust/WGSL 源码；对尚未接线的外部/规划能力（如外部 MWG CLI/MCP 端点、R11-2 AudioGraph 合成与离线 VST3 宿主）须在契约头如实声明现状。
- 禁止用低维前端/代码动画样本正文充当 UDE 视觉 Skill 母本；
- 人工策展的 v2 标杆包使用 `source.kind = "curated-v2"`，必须如实登记经典理论/行业标准参考条目，不得伪造外部链接；`validate` 对 `curated-v2` 风格的不足 3 条 HTTP 链接仅输出 warning 而不阻断人工评审发布。
- **单任务 × 单角色隔离盲测**：消费端验证严禁把多层或同层全量 Skill 一次性灌进同一上下文，须按真实单任务切分每个角色命中的极小包体。

## 5. 以 `Profile` 为枢纽的路由执行（Hub-and-Spoke）

1. **轻量 LLM 抽取 Facet（不直接选 Skill ID）**：输出 `{profile_hint, intent_tags, style_weights, forbidden, specialty_flags, complexity_tier}`。
2. **`Profile` 枢纽锚定**：锁定 `Pxx` 体裁，展开默认视觉域（`domains`）、初始 Block 槽位与预算、`safe_area`，并挂载匹配观看距离与停留时间的 `Lxx` 底层公理。
3. **Rust 确定性求解（`ude-service::skills`）**：
   - 多风格按权重认领视觉域（`owns`，如 `S01` 占 `layout/typography`，`S05` 占 `material/lighting`）；
   - 必需集 = 直接命中 + `requires` 依赖闭包；
   - 互斥分级：同 Block 内 `conflicts` 硬拦截；跨 Block 仅标 `soft_tensions` 允许对撞；
   - 剩余预算按“brief 明确要求 > `enhances`”填充增强池；
   - 平级 `specialty` 按 `framework_order`（`before-art` / `parallel-after-beats` / `after-art`）遵循“谁定框架谁先走、下游在框架内发挥”。
4. **PM 隐性补全与 3 步硬校验**：PM 仅做隐性特质 `pm_additions`（如“苹果发布会”隐含 `T04·磨砂玻璃`、`T10·Bento 容器`）与机械 3 步校验（排除 → 补全 → 让位），不做审美重分配；fast path 零 LLM 调用；高复杂度任务可经 PM 签字开启 `budget_boost`。
5. **底线封死、上限开放**：执行期允许按需 `skill_search` / `skill_read` 临时拉取；无现成 Skill 匹配时走逃生舱（依据 `Lxx` 第一性原理原生创作，并通过录制/提炼反哺）。

## 6. 代理间快捷低 Token 通信协议

- **前缀稳定与按角色裁剪**：常驻仅放语义短码索引；`PM` 不见技法正文与绘图工具，且不预设 Block 数或死 hex；`Design Lead` 仅见 `L/P/S` 元层，**完全不知晓、亦不点名 `Txx` 技法短码**，只描述画面与相对空间关系，禁直写绝对参数（不对任何代理设死字数上下限，亦不对自然语言设关键词黑名单）；`Txx` 由派发路由按 `style_weights + pm_additions + subject.visual_domain` 自动装配给 `Block`；`Executor` 默认 `UDE_MCP_TOOL_SURFACE=compact`（按需查 `tools_index`/`tools_schema`），0 设计 Skill。完整边界见 [agent-role-contract.md](agent-role-contract.md)。
- **水生命系统（Water-Life）与 2.5D 完整主体叠搭**：平面只是最终交付态而非创作空间。`Design Lead` 先按“体裁 × 题材 × 必载内容量”判断信息密度（`image-led / balanced-dual / info-ordered`），钉下 **Wave 1 基准锚点（水源）**，再让后续完整主体按**元素对元素的相对关系**（`relative_to`）在 2.5D 纵深中逐波生长、允许并鼓励 2D 包围盒自然重叠搭接（下层画完整、不做拼图式抠边停笔）。每波完成后由 `Executor` 产出 **`Wave Plate` 双轨渲染事实**（图路径 + `tools/factory/waterlife_check.py plate-summary` 摘要）供后波参考，后波**不读前波源码 JSON**。
- **固定三池 Block 弹性调度（`blockWorkers = 3`）**：承接 [block-design.md](block-design.md) `Strategy B`，维持 3 个常驻池子（`block-1/2/3`）沿波次循环接单；按主体气质做**软亲和派单**（非硬切工具类型），换波仅增量加载未读 `Txx`，完整步骤 JSON 外置落盘、对话仅留简短 `BlockReceipt`，长任务按需带摘要轮换。
- **分层复审与状态外置**：文档用 `doc_get(mode=summary|file)`；图像用 `inline_image=false` 落盘传路径；多方案对比用 `review_contact_sheet`；`Visual Reviewer` 借助 `render_preview(overlay=true)`（`#L1/#L2`）做分级返修（局部缺陷返原池对应 `Block`，宏观水源失衡返 `Lead` 重定锚点）。
- **StyleContract 跨任务复用**：跑顺的“PM 五件套”内容寻址编码为短码（`ST-XXXX-XXXX`），只固化“宪法”不固化图层参数与像素。

## 7. 阶段一标杆主干目录（40 条 = 6L + 8P + 10S + 12T + 4X）

本批旨在先打通全领域视觉与音画交互主干（后续扩增均沿用本规范）：

- **`logic`（7）**：`L01`–`L06` 同上（`L01·视觉动线与格式塔分组`、`L02·明度架构与亮度诊断`、`L03·负空间、视线留白与认知减法`、`L04·色彩心理学、色温关系与明度锚定`、`L05·比例系统、韵律节奏与视觉力学平衡`、`L06·媒介物理约束与光学修正`），新增 **`L07·要素图形化与场域整合`**（`graphic-element-unification`，`v2.3` Step-0 统一材料观）。
- **`profile`（8）**：`P01·平面海报与印刷视觉枢纽`、`P02·品牌标识与视觉识别系统枢纽`、`P03·商业静物与多图层合成枢纽`、`P04·电影宽银幕构图枢纽`、`P05·动态图形与片头标题帧枢纽`、`P06·编辑部版面与高密信息图枢纽`、`P07·数字产品与交互空间首屏枢纽`、`P08·3D 空间场景与材质陈列枢纽`（每座均含 `cards/` 下 7 张按需微卡）。
- **`style`（10）**：`S01·瑞士国际主义与功能网格`、`S02·东方留白与侘寂意境`、`S03·古典编辑部与人文静奢`、`S04·暗调电影感与戏剧布光`、`S05·精密未来与光学科技`、`S06·粗野主义与先锋实验拼贴`、`S07·高饱和波普与复古孔版印刷`、`S08·有机自然与手工触感`、`S09·赛博霓虹与高反差夜景`、`S10·包豪斯与几何构成主义`。
- **`technique`（13）**：`T01·数学栅格与非对称光学对齐`、`T02·多级字阶、光学字距与中西混排`、`T03·合成接地投影与环境光包裹`、`T04·磨砂玻璃与定向内描边`、`T05·电影纵深三层构图与大气透视`、`T06·明暗分区调色与保护性胶片颗粒`、`T07·多半径光学辉光与白热灯芯`、`T08·矢量负形穿透与专色/半调叠印`、`T09·有机纸感、活版凹印与斑驳树影`、`T10·Bento 模块容器与界面层级分离`、`T11·动态模糊、速度动势与抽帧残影`、`T12·3D 材质光影映射与 2D/3D 混合融合`、**`T13·展示字、符号与导引线的图形化融图`**（`v2.3`，均附实跑通过的 `recipe.yaml` v3 与 `preview.png`）。
- **`specialty`（4）**：`X-CP01·文案逻辑、重心链与信息层级`、`X-VD01·电影分镜节奏与时间轴 Beats 契约`、`X-AU01·声场设计、Wwise 式音频图与节拍对齐`、`X-WB01·现代 Web 交互演出与平台转接手册`（均附 `examples/` 完整外置示例）。
