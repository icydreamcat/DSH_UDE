# Skill v2 架构、路由与低 Token 协作规范

> **status: ACTIVE SPEC（2026-12-10，由 `[Gemini-Neon]` 起草）**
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
    logic/<id>/               # L01+ 通用设计心理学、视觉公理与系统流程纪律
    profiles/<id>/            # P01+ 体裁枢纽（观看距离、停留时间、视觉域、默认 Block 槽位）
    styles/<id>/              # S01+ 风格授权契约（构成逻辑、域归属、技法区间、禁用陈词滥调）
    techniques/<id>/          # T01+ Adobe/达芬奇/3D 级复合手法（相对比例 + recipe.yaml）
  specialties/<id>/           # X-XX01+ 与四层平级的独立专项包（copywriting/video-ta/audio/web-interaction）
  references/                 # 冷参考与目录清单（不进 index.json，运行态 Agent 不可检索）
    legacy-code-anim-taxonomy.md  # 历史 193 条代码动画转译草稿的纯名称目录（仅作覆盖参考）
```

> 既有 `<repo>/knowledge/skills/logic/` 下的系统操作与流程守则（如 `plan-before-mutate`）继续保留；外部 `<workspace>/research/` 仅存放待人工评审的 Skill 草案包，通过 Skill Studio 人工批准后方可发布进 `knowledge/`。

## 3. 语义短码与 Manifest v2 字段

在保持 `yaml_lite`（单行 JSON flow 映射）与既有 `schemas/skill.schema.json` 向后兼容的前提下，Skill v2 新增以下字段：

| 字段 | 适用层 | 语义 |
|---|---|---|
| `schema_version` | 全部 | 固定为整数 `2` |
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

## 4. `SKILL.md` v2 五段强制结构

所有 v2 设计/专项 Skill 正文必须以简洁高密度中文为主、专业术语保留英文，且包含以下 5 个固定二级标题（Skill Studio 机械校验完整性）：

1. `## 决策提问` — 动手前必须向 brief 确认的 3–5 个关键判断，防盲目套模板。
2. `## 核心判断与原理` — 设计心理学、光学/摄影/排版力学与底层因果，禁止空泛口号。
3. `## 技法与相对比例配方` — 相对画布/字高的比例关系、图层/通道堆叠、域归属或单向契约，禁写死绝对 `px`。
4. `## 反偷懒黑名单` — 针对 GRPO/AI 常见廉价捷径的具体症状、失败原因与替代做法。
5. `## 视觉自检清单` — 可证伪的二元验收条目（如黑白缩略图、明度分离、边界呼吸、安全区）。

质量与证据约定：
- 禁止用低维前端/代码动画样本正文充当 UDE 视觉 Skill 母本；
- 人工策展的 v2 标杆包使用 `source.kind = "curated-v2"`，必须如实登记经典理论/行业标准参考条目，不得伪造外部链接；`validate` 对 `curated-v2` 风格的不足 3 条 HTTP 链接仅输出 warning 而不阻断人工评审发布。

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

- **前缀稳定与按角色裁剪**：常驻仅放语义短码索引；`PM` 不见技法正文与绘图工具；`Design Lead` 仅见 `L/P/S` 元层；`Block Designer` 隔离至单块 `BlockBrief` 与分配的 `Txx`；`Executor` 默认 `UDE_MCP_TOOL_SURFACE=compact`（按需查 `tools_index`/`tools_schema`），0 设计 Skill。
- **三层短契约替代散文**：`PM → Lead` 传 `RequirementSpec + SkillAssignment + StyleContract 短码`；`Lead → Block` 传 `BlockBrief(region, elements, density, tokens, methodHints)`；`Block → Lead/Executor` 传 `BlockDesign(nodes, elements↔nodes, methods)` 与极简 `BlockSummary`。
- **Summary-first 评审**：Lead 默认只看 `BlockSummary`，仅在密度/token/QA 标红时按 `blockId` 拉完整详情。
- **状态外置与视觉锚点**：文档用 `doc_get(mode=summary|file)`；图像用 `inline_image=false` 落盘传路径；多方案对比用 `review_contact_sheet`；修改意见启用 `render_preview(overlay=true)` 直接引用 `#L1/#L2`。
- **StyleContract 跨任务复用**：跑顺的“PM 五件套”内容寻址编码为短码（`ST-XXXX-XXXX`），只固化“宪法”不固化图层参数与像素。

## 7. 阶段一标杆主干目录（40 条 = 6L + 8P + 10S + 12T + 4X）

本批旨在先打通全领域视觉与音画交互主干（后续扩增均沿用本规范）：

- **`logic`（6）**：`L01·视觉动线与格式塔分组`、`L02·明度架构与黑白缩略图检验`、`L03·负空间、视线留白与认知减法`、`L04·色彩心理学、色温关系与明度锚定`、`L05·比例系统、韵律节奏与视觉力学平衡`、`L06·媒介物理约束与反 GRPO 偷懒底线`。
- **`profile`（8）**：`P01·平面海报与印刷视觉`、`P02·品牌标识与视觉识别系统`、`P03·商业静物与多图层合成`、`P04·电影宽银幕与叙事分镜帧`、`P05·动态图形与片头标题帧`、`P06·编辑部版面与高密信息图`、`P07·数字产品与交互空间首屏`、`P08·3D 空间场景与材质陈列`。
- **`style`（10）**：`S01·瑞士国际主义与功能网格`、`S02·东方留白与侘寂意境`、`S03·古典编辑部与人文静奢`、`S04·暗调电影感与戏剧布光`、`S05·精密未来与光学科技`、`S06·粗野主义与先锋实验拼贴`、`S07·高饱和波普与复古孔版印刷`、`S08·有机自然与手工触感`、`S09·赛博霓虹与高反差夜景`、`S10·包豪斯与几何构成主义`。
- **`technique`（12）**：`T01·数学栅格与非对称光学对齐`、`T02·多级字阶、光学字距与中西混排`、`T03·合成接地投影与环境光包裹`、`T04·多通道磨砂玻璃与光学内描边`、`T05·电影纵深三层构图与大气透视`、`T06·明暗分区调色与保护性胶片颗粒`、`T07·多半径光学辉光与三点/轮廓布光`、`T08·矢量负形穿透与专色/半调叠印`、`T09·有机纸感、墨韵边缘与自然肌理叠印`、`T10·Bento 模块容器与界面层级分离`、`T11·动态模糊、速度动势与节奏残影`、`T12·3D 材质光影映射与 2D/3D 混合融合`。
- **`specialty`（4）**：`X-CP01·文案逻辑、重心链与信息层级`、`X-VD01·电影分镜节奏与时间轴 Beats 契约`、`X-AU01·声场设计、Wwise 式音频图与节拍对齐`、`X-WB01·现代 Google Web 交互与状态演出`。
