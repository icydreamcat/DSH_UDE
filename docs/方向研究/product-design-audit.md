# 产品定位、管线规划与设计工作流审计（方向稿）[Gemini]

> **status: PLANNED / AUDIT（2026-12-10）**
> **标记：`[Gemini]`**
> 本文是基于仓库现状与既有方向稿交叉核对后的外部审视与建议稿，不代表现状，不自动进入 active；立项需经单独需求单。
> 关联：[current-state.md](../current-state.md)、[architecture.md](../architecture.md)、[code-quality-audit-current.md](../code-quality-audit-current.md)、[render-pipeline.md](../render-pipeline.md)、[design-modes.md](../design-modes.md)、[dsh-plugin-panel.md](../dsh-plugin-panel.md)、[skill-allocation-direction.md](skill-allocation-direction.md)、[generation-flow.md](generation-flow.md)、[mcp-optimization.md](mcp-optimization.md)、[repo-cleanup-direction.md](repo-cleanup-direction.md)。

## 0. 一句话结论

**UDE 的“Document-first + 审美与渲染分离 + Review/Final 双阶段门禁”底层理念非常成立；当前最大的张力不在缺功能，而在“战线过宽、人机缺轻量审阅指代面、流程偏重收敛而缺发散比稿”。下一步最有价值的是聚焦 2D 不可替代场景，补齐设计工作流闭环，并先将渲染与 CI 主干收口到可发布状态。**

---

## 1. 审计基准与过滤说明

本稿核对时间点为 `v0.8.462`（2026-12-10 快照），**已过滤掉已被近期重构解决的历史账**，不与现有文档重复：

- **已确认落地（不按旧缺陷记）**：`E-10` 模块拆分已完成，`ude-mcp/src/lib.rs` 已收口为索引层，`EngineService` 已迁入 `ude-service`，`check-architecture.ps1` 门禁已建立；[code-quality-audit-current.md](../code-quality-audit-current.md) 记录的 `H1` autosave/cache 静默吞错已修复（见近期提交）。
- **本稿增量聚焦**：产品定位聚焦、设计工作流体验、MCP 工具面与管线收敛优先级、以及尚未补齐的 CI 与文档漂移问题。

---

## 2. 产品定位与设计工作流建议（核心）

### 2.1 定位收口：锁定 1~2 个不可替代的“沙滩头场景”

- **现状张力**：[README.md](../../README.md) 与方向稿同时覆盖 2D 排版合成、视频/音频、3D（wgpu raster/raytrace/pathtrace + Vulkan 后端）、自研矢量化/抠图、录屏器与 AIGC。能力广度很大，但对外缺少一眼击穿用户心智的**杀手级默认场景**。
- **建议**：把“通用设计引擎”的叙事收敛到传统工具与生图大模型都痛的 **2 个核心主场**：
  1. **强规范、可返修的平面/品牌物料延展**（海报、社媒图、活动主视觉、多尺寸/多语言批量改版）：直接发挥 UDE **稳定图层 ID + 原生系统字体 + Style Contract** 的优势，解决生图模型改字难、局部微调难、品牌规范漂移的问题。
  2. **文档驱动的可复用动态图文 / 短片**：同一份 `Document` 改文案或配色即可重渲视频，免去传统剪辑软件重复劳动。
- **取舍**：3D 光追、矢量化、录屏定位为服务上述场景的**视觉增强配角**，不再作为并列的一级产品卖点分散用户预期。

### 2.2 工作流补全：在 `rules` 流程前段加入“Explore 多方案发散”

- **现状问题**：[design-modes.md](../design-modes.md) 定义的 `rules` 模式（PM → Design Lead → Block Designer → Executor，经 10 种产物交接）在**需求明确后的严谨交付**上非常稳固，但真实设计前半段高度依赖**模糊探索与横向比对**。如果首轮必须走完三层交接才能出第一张图，用户体感会偏慢、偏重，且缺乏“A/B/C 多方向同时挑选”的决策机制。
- **建议**：在 `rules` 前段引入一个轻量的 **Explore（发散比稿）** 阶段：
  - 由同一份 `ProjectBrief` 先走低成本 `RenderStage::Review` 路径，快速生成 **2~3 套构图与配色对比明显的草稿拼版（Contact Sheet）**；
  - 人类或评审代理选定其中 1 套方向后，再进入正式的 `Block Designer` 精修与 `DesignManifest` 锁定，兼顾“前期发散效率”与“后期工程可控”。

### 2.3 人机协同：不做重型 Studio，但需补“轻量审阅投影层”

- **现状分析**：[dsh-plugin-panel.md](../dsh-plugin-panel.md) 明确将 Live Studio 标为 `DEFERRED`，专注 Headless 引擎是非常明智的克制。但仅靠“聊天 + 静态 PNG”时，用户看着图提局部修改（如“右下角那块往左移、标题小两号”）仍需 Agent 反复猜测对应图层。
- **建议**：在不做交互式画布的前提下，增加一个极轻量的 **Review Overlay / 审阅索引卡** 能力：
  - 每次 `Review` 阶段除原图外，可按需输出一张带**图层包围盒与简短编号（`#L1`、`#L2`…）**的索引叠加图（或只读 HTML 审阅卡）；
  - 让人类或审查模型可以直接“点名改图”（如修改 `#L3` 的位置或 `#L5` 的字号），把模糊的自然语言指代转化为确定的 ID 操作。

### 2.4 把内部契约产品化为用户可沉淀的“Brand Kit（视觉母版）”

- **现状分析**：[skill-allocation-direction.md](skill-allocation-direction.md) 提出的“硬目标 100% 满足 + 软目标按 block 预算增强 + 风格码只封授权约束”设计非常扎实。但目前 `23 个风格库 / 186 个变体` 仍偏内部预设字典。
- **建议**：把 `Style Contract` 包装为面向用户/团队的 **Brand Kit（项目/品牌视觉母版）**——允许沉淀主副色板、字体配对、留白尺度与禁用样式为可版本化资产包。这样同一品牌的海报、卡片与视频片头能共享同一套视觉语法，形成真正的用户留存壁垒。

### 2.5 AIGC 混合工作流：确立“生成管像素素材，UDE 管结构与文字”的分工

- **现状对齐**：[generation-flow.md](generation-flow.md) 将生图/生视频作为异步 `task.generate` 节点接入同一张 Graph，避免再造第二套引擎，方向正确。
- **深化建议**：在默认创作链路中明确分工红线——**外部生成模型只产无文字底图或带前景主体素材**，随后自动经过边缘/抠图处理（`ude-matte`）、系统真实字体排版、对比度保底与光影合成，不在生成阶段强求文字和复杂版式。这是 UDE 相对纯端到端生图模型的核心差异化。

### 2.6 前台心智降噪：用“设计意图语言”替换引擎调试参数

- **现状问题**：[dsh-plugin-panel.md](../dsh-plugin-panel.md) 中直接暴露了 `planLock`、`designMode (rules/free/tool)`、`RT intensity`、`SPP`、`GPU 内存预算`、`vulkanDll` 等高度偏底层渲染/协议的术语。
- **建议**：明确拆封两套心智入口：
  - **面向创作者（默认面板）**：使用设计语言——质量档位抽象为「草图预览 / 标准出图 / 4K 精修」；模式抽象为「严谨多角色审核 / 自由快做」；将 `planLock`、`SPP`、`Vulkan` 等全部折叠至开发者高级选项。
  - **面向集成方（`tool` mode）**：保持纯粹的可编程设计内核语义，不混入 Agent 编排概念。

---

## 3. 工具面、Skill 与管线收敛建议

### 3.1 工具面：语义瘦身 + 彻底剥离残留算法 + 打通 `tool` mode 外部入口

1. **工具去重与降维（配合 [mcp-optimization.md](mcp-optimization.md)）**：`mcp-optimization.md` 已规划了“L1 索引常驻 + L2 schema 按需 + 大返回落盘”来降低 token 开销。在此基础上，建议同步对 **116 个工具（`schemas.rs` 82.5 KB）做语义合并**：将大量细粒度增删改查工具向声明式 patch / `engine_batch` 收敛，把常态核心工具压到 **30~45 个**左右，降低模型选错工具的概率。
2. **清理 `ude-mcp` 内残留的算法实现**：虽然 `EngineService` 已下沉，但 `ude-mcp/src/` 下仍保留 `lineart.rs`、`color_seed.rs`、`region_fill.rs`、`soft_edges.rs`、`pool.rs` 与 `tools/trace.rs`（60 KB），且 `ude-mcp/src/lib.rs` 仍带 `#![recursion_limit = "512"]`。应按 move-only 纪律将这些图像/拟合算法迁入 `ude-service` 或 `ude-vectorize`，让 `ude-mcp` 真正只剩协议与参数映射。
3. **优先落地 `R11-4`（`tool` mode 的 HTTP/SDK 形态）**：相比重型新算法研发，把已验证的 `tool` mode 延伸到 HTTP JSON-RPC / SDK 能最快放大外部集成生态价值。

### 3.2 管线优先级：先收口 [render-pipeline.md](../render-pipeline.md) `R1~R6`，再放行 `R11` 实验

- **主干收口优先**：在推进 [roadmap-r11.md](../roadmap-r11.md) 的矢量函数化、音频合成、风格化着色论文线之前，优先完成：
  - `R1 / R3`：所有出图收口至 `EngineService::render(RenderRequest)`，彻底禁止非渲染工具触发隐式局部渲染；
  - `R2 / R6`：将 CPU `scene3d_add`、wgpu `scene3d_layer_add` 与 Vulkan `scene3d_vulkan_add` 统一收编进同一套 `RenderGraph`，Vulkan 仅作后端选择；
  - `E-01` 局部化扩展：把带 `effect/mask` 的图层也纳入 layer-local AABB 局部纹理策略，直接改善高分辨率多图层合成的显存峰值与帧率；
  - `R5`：建立从 `EngineService` 到 PNG/MP4 输出的端到端延迟与显存基准，作为后续优化的唯一量化标尺。
- **物理隔离策略**：将 `2D 核心闭环 + 稳定导出` 锁定为可发布版本（如 `v0.9 / v1.0`）的唯一硬门；3D、Vulkan、`ude-vectorize` 与 R11 实验线通过 feature/独立包隔离，不阻塞主干发版。

### 3.3 Skill 库存：从“草稿堆积”转向“精选闭环”

- 当前 `output/research` 已有 **192 份 draft**（177 pending），而仓库正式发布的仅 `1` 份（`plan-before-mutate`）。建议暂停批量生产草稿，先挑选 **10~15 个最高频的平面/排版/色彩 skill** 跑通 `S-01`（Rust skill runtime）与成图质量 A/B 验收，形成正反馈后再扩容。

---

## 4. 工程门禁与文档卫生补充（增量）

1. **补齐 CI 自动化测试门禁**：目前 `.github/workflows/hygiene.yml` 只执行 `check-repo-hygiene.ps1` 与 `cargo check --workspace --locked`，缺少测试与静态检查保护。建议在 CI 补齐：
   - `cargo test --workspace --locked`（硬件依赖强的 GPU 测试可按特征/标签分组执行）；
   - `cargo clippy --workspace --all-targets`；
   - Python (`tools/factory/tests`) 与 Node (`agent/guard/test-plan-guard.mjs`) 单元测试。
2. **消除跨文档数字漂移（落实 [repo-cleanup-direction.md](repo-cleanup-direction.md)）**：例如 `README.md` 仍写 `112 tools`，而 `current-state.md` 为 `116 tools`。建议由脚本生成工具数/测试数到单一事实源，其余文档只引用不手抄，并将历史审计归档。
3. **补齐环境自检（`R11-5`）**：针对 OS 字体缺失、FFmpeg 路径异常或 Vulkan 动态库不可用等常见环境问题，优先提供 `ude doctor` 式的明确诊断与引导，显著降低终端用户首用失败率。

---

## 5. 建议推进顺序（供立项参考）

| 优先级 | 主题 | 预期收益 |
|---|---|---|
| **P0** | 补齐 CI `cargo test` + 统一 `EngineService::render` (`R1/R3`) + 工具数单一事实源 | 锁住回归底线，消除多条渲染旁路与文档口径漂移 |
| **P0** | 确定 2D 核心闭环发版范围 + 将 `ude-mcp` 残留 trace/lineart 算法迁出 | 让引擎具备可发布的稳定基座，彻底落实分层边界 |
| **P1** | `rules` 前置 Explore 多方案拼版 + 轻量 Review 编号索引覆盖图 | 显著改善人机设计交互体验，解决局部改图指代痛点 |
| **P1** | MCP 工具语义合并瘦身（配合按需 schema）+ `Brand Kit` 风格契约产品化 | 降低 LLM 选工具错误率与 token 成本，建立用户视觉资产沉淀 |
| **P2** | `tool` mode HTTP/SDK 开放（`R11-4`）+ `ude doctor` 依赖自检（`R11-5`）+ 精选 10~15 个 Skill 跑通闭环 | 拓展外部工作流集成能力与开箱体验 |
| **P3** | `R11-1/2/3` 论文驱动算法与 3D/Vulkan 深度统一（隔离在实验特性下推进） | 在不拖慢主干发布的前提下持续抬高视觉与能力上限 |
