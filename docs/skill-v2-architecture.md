# Skill v2 知识组织、检索与角色分配规范

本规范定义知识包的分类、引用、按需读取与角色分配。任务分解及实验条件见[分波构图规范](agent-role-contract.md)，文件结构与发布条件见[知识包数据模式](skill-schema.md)。

## 1. 适用范围

`Profile` 描述具体体裁的观看条件和信息组织要求。知识体系由四类通用知识与独立专项组成。规则求解负责显式依赖、冲突和预算，需求中的语义歧义由编排方处理。

[Rust 实现](../engine/crates/ude-service/src/skills.rs)提供索引检索、文件与章节读取、候选分配及分配校验。按体裁展开全部候选项、跨风格归属和专项调度属于本规范的设计要求。具体部署可用的知识包由[发布索引](../knowledge/index.json)决定。

## 2. 目录约定

```text
knowledge/
  index.json                  # 标识符、摘要、版本、状态和依赖
  categories.json             # 分类与显示名称
  skills/
    logic/<id>/               # L：通用原理和流程规则
    profiles/<id>/            # P：体裁说明，可附 cards/*.md
    styles/<id>/              # S：风格特征及技法选择规则
    techniques/<id>/          # T：操作步骤、配方和预览
  specialties/<id>/           # X：专项约束与 examples/* 示例
  references/                 # 参考资料目录
```

目录结构表示允许的组织方式。工作区 `research/` 下的待审草稿与发布索引分开管理。

## 3. 语义短码与 Manifest v2 字段

清单采用 `yaml_lite` 可解析的单行 JSON 值。下表列出 v2 字段的适用范围与含义。

| 字段 | 适用层 | 语义 |
|---|---|---|
| `schema_version` | 全部 | 固定为整数 `2` |
| `section_schema` | 全部 | `v2.2` 默认 `"layer-native"`；`v2.3` 分波构图试点体裁 `profile` 使用 `"water-life"`（使用相对空间关系，旧草案省略时使用五段结构） |
| `code` | 全部 | 语义短码：`^(L\|P\|S\|T)[0-9]{2,3}$` 或 `^X-[A-Z]{2}[0-9]{2,3}$` |
| `code_label` | 全部 | 短码 + 中文标签（如 `T03·合成接地投影与环境光包裹`），用于索引与界面展示 |
| `name_zh` | 全部 | 中文名称 |
| `stage` | 全部 | 适用角色阶段：`["pm" \| "lead" \| "block" \| "execute" \| "specialty"]` |
| `block_types` | 主要 `technique` | 适用块类型白名单（`hero`/`subject`/`background`/`body`/`caption`/`decor`/`frame`/`ui-control`/`scene3d`/`audio-bus`/`timeline`） |
| `enhances` | 全部 | 在剩余预算内优先选择的关联项 |
| `soft_tensions` | 全部 | 跨主体的潜在冲突提示 |
| `alternatives` | 全部 | 可替代同一功能的候选项 |
| `profile_hub` | `profile` | `{medium, reading_distance, dwell_time, aspect_defaults, info_density, domains[], default_blocks[], default_logic[], default_specialties[], safe_area}` |
| `style_contract` | `style` | 扩展 `{owns_default[], start_from[], principles[], routes[], boundaries[], cliches_banned[], blend_guidance, gates[]}` |
| `technique_spec` | `technique` | `{craft_origin, relative_params{}, engine_primitives[]}`（以相对量描述参数） |
| `specialty_contract` | `specialty` | `{domain, framework_order, upstream_input[], contract_output[], handoff_boundary}` |

## 4. `SKILL.md` v2.2 分类结构与篇幅建议

`section_schema` 控制必填章节。`layer-native` 使用分类专属的二级标题，`water-life` 为体裁类提供另一组标题。未指定时使用兼容的五段结构。下表原样保留[校验器](../tools/factory/skill_factory/validate.py)识别的标题，字符数为编写建议。文件长度限制另见[数据模式](skill-schema.md)。

| 层级 | 必填二级标题（`validate.py::LAYER_V2_SECTIONS` 校验） | 主文件 `SKILL.md` 预算 | 按需子文件 / 验证材料 |
|---|---|---|---|
| `logic` | `感知与物理机制` / `可执行检验方法` / `症状诊断表` / `跨媒介表现对照` | `~2.0–3.2k` 字符 | 无 |
| `profile`（`water-life` 试点） | `体裁使命与观看特性` / `题材密度与基准锚点光谱` / `空间手法倾向与融合选卡` | 按内容需要确定 | `cards/*.md`（相对关系、组合方法与可选物理规格，避免固定坐标） |
| `profile`（`layer-native` 待迁移） | `物理边界与硬指标` / `视觉域与槽位词典` / `结构原型小库` / `选型决策表` / `体裁专属参考子库` / `下游 BlockBrief 模板` | `~1.8–4.0k` 字符 | 完成评估后再决定是否迁入 `water-life` |
| `style` | `美学内核与谱系` / `八大视觉原语转译表` / `真风骨与刻板模仿对照` / `技法路由授权区间` / `混血权重让渡规则` | `~2.2–3.5k` 字符 | 无（`w >= 0.30` 时覆盖 `Profile.style_tokens`，冲突按 Block 作用域声明） |
| `technique` | `输入前提与前置条件` / `图层树与通道拓扑` / `分步施工流程` / `强度档位参数表` / `渲染排错表` / `引擎能力边界与降级` | `~3.0–7.0k` 字符 | `recipe.yaml` 使用 MCP 参数，`preview.png` 由引擎生成 |
| `specialty` | `管线顺位与硬契约` / `专业操作方法库` / `差稿与成稿对照` / `交接与验收门` | `~2.4–3.9k` 字符 | `examples/*`（完整 YAML 契约或可运行 HTML/CSS/JS 蓝图） |

### 证据要求与内容范围

- 正文、索引摘要和附属文件使用所属专业领域的术语，描述方法、适用条件、输入和可观察结果。模型训练策略及编排控制说明应单独记录。
- 标准与外部方法需给出可核实的来源。引擎参数与 Rust 或 WGSL 实现对应。涉及外部工具或尚未实现的功能时应标注依赖和可用范围。
- 代码动画范例可作为参考资料。将其中的方法转为视觉技法前，应独立验证其适用性和引擎实现。
- 人工整理的 `curated-v2` 包需登记实际来源。风格包有参考条目但 HTTP 引用少于三条时，校验器对该类包发出警告。人工审核仍需核查来源是否独立，是否支持对应结论。
- 在独立会话中按单个任务和角色验证读取范围，避免额外材料影响测试。

## 5. 体裁驱动的分配规则

以下流程定义编排方的目标行为。应分别记录规则计算结果、模型补充内容和人工决定。

1. **提取任务特征。** `Facet` 包含 `profile_hint`、`intent_tags`、`style_weights`、`forbidden`、`specialty_flags` 和 `complexity_tier`。特征提取阶段不直接指定知识包标识符。
2. **确定体裁。** 根据 `Pxx` 读取 `domains`、`default_blocks`、`safe_area`、观看距离与停留时间。默认主体类型用于估算预算，最终主体划分由 `Design Lead` 决定。
3. **计算候选项。** 以直接匹配项和 `requires` 的传递依赖构成必需集合。`owns` 标记各风格负责的视觉属性。同一主体内的 `conflicts` 禁止并用，跨主体的 `soft_tensions` 供审阅参考。满足明确要求后，再按剩余预算选择 `enhances`。专项顺序由 `framework_order` 约束。
4. **复核与调整。** `PM` 记录有依据的补充项 `pm_additions`。校验依次排除不相容项、补全依赖、移除超出预算的非必需项。需要扩大预算时记录 `budget_boost` 和批准依据。
5. **执行期检索。** 需要补充材料时使用 `skill_search` 和 `skill_read`。缺少匹配技法时记录所用原理、操作和结果，后续可提交独立草稿评审。

## 6. 角色间的信息传递

| 角色 | 使用的信息 |
|---|---|
| `PM` | 需求、索引摘要和分配结果。除指定品牌色外不确定数值配色，不预设主体数量。 |
| `Design Lead` | 原理、体裁、风格及专项输出。用 `relative_to` 表明空间依赖，不读取或指定具体 `Txx`。 |
| `Block` | 单个主体说明、共享约束、相关技法与已有波次的预览和摘要。技法分配考虑 `style_weights`、`pm_additions` 和 `subject.visual_domain`。 |
| `Executor` | 绘制步骤文件、层序、工具参数和执行回执。可通过 `tools_schema` 读取定义。 |
| `Reviewer` | 原始需求、最终图像与诊断章节。`review_contact_sheet` 可用于并列比较，`render_preview(overlay=true)` 可用于定位图层。 |

`blockWorkers = 3` 是分波构图的工作实例配置。步骤文件与会话摘要分别保存。跨任务复用的 `StyleContract` 可通过 `ST-XXXX-XXXX` 引用，复用范围为风格原则和约束，不包含项目专用的像素参数。上下文用量和缓存命中率需通过实际调用记录评估。

## 7. 知识包短码示例

以下为规范中的分类示例，包含试验性扩展 `L07` 和 `T13`。它们不构成已发布包的数量统计。

- **`logic`（7）**：`L01`–`L06`（`L01·视觉动线与格式塔分组`、`L02·明度架构与亮度诊断`、`L03·负空间、视线留白与认知减法`、`L04·色彩心理学、色温关系与明度锚定`、`L05·比例系统、韵律节奏与视觉力学平衡`、`L06·媒介物理约束与光学修正`），新增 **`L07·要素图形化与场域整合`**（`graphic-element-unification`，`v2.3`）。
- **`profile`（8）**：`P01·平面海报与印刷视觉枢纽`、`P02·品牌标识与视觉识别系统枢纽`、`P03·商业静物与多图层合成枢纽`、`P04·电影宽银幕构图枢纽`、`P05·动态图形与片头标题帧枢纽`、`P06·编辑部版面与高密信息图枢纽`、`P07·数字产品与交互空间首屏枢纽`、`P08·3D 空间场景与材质陈列枢纽`。
- **`style`（10）**：`S01·瑞士国际主义与功能网格`、`S02·东方留白与侘寂意境`、`S03·古典编辑部与人文静奢`、`S04·暗调电影感与戏剧布光`、`S05·精密未来与光学科技`、`S06·粗野主义与先锋实验拼贴`、`S07·高饱和波普与复古孔版印刷`、`S08·有机自然与手工触感`、`S09·赛博霓虹与高反差夜景`、`S10·包豪斯与几何构成主义`。
- **`technique`（13）**：`T01·数学栅格与非对称光学对齐`、`T02·多级字阶、光学字距与中西混排`、`T03·合成接地投影与环境光包裹`、`T04·磨砂玻璃与定向内描边`、`T05·电影纵深三层构图与大气透视`、`T06·明暗分区调色与保护性胶片颗粒`、`T07·多半径光学辉光与白热灯芯`、`T08·矢量负形穿透与专色/半调叠印`、`T09·有机纸感、活版凹印与斑驳树影`、`T10·Bento 模块容器与界面层级分离`、`T11·动态模糊、速度动势与抽帧残影`、`T12·3D 材质光影映射与 2D/3D 混合融合`、**`T13·展示字、符号与导引线的图形化融图`**（`v2.3`，配方与预览按第 4 节要求提供）。
- **`specialty`（4）**：`X-CP01·文案逻辑、重心链与信息层级`、`X-VD01·电影分镜节奏与时间轴 Beats 契约`、`X-AU01·声场设计、Wwise 式音频图与节拍对齐`、`X-WB01·现代 Web 交互演出与平台转接手册`。
