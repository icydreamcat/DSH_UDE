# 文档清点（2026-11-25）

> 目的：分清“当前状态源”“架构/格式规范”“历史证据”“待复核旧页”。
> 规则：当前状态以 `current-state.md` 为准；当前架构以 `architecture.md` 为准；历史/旧审计不得当现状。

## A. 权威状态源

| 文档 | 作用 | 状态 |
|---|---|---|
| [current-state.md](current-state.md) | AI/人恢复上下文的入口快照 | 当前 |
| [architecture.md](architecture.md) | 当前架构：只描述现在 | 当前 |
| [architecture-history.md](architecture-history.md) | 历史架构、旧决策、版本日志 | 历史 |
| [master-backlog.md](master-backlog.md) | 任务/欠账台账 | 当前 |
| [document.schema.md](document.schema.md) | Document / PathSpec schema | v4 当前 |
| [project-format.md](project-format.md) | `.udep` 工程容器 | v0.1 + vector snapshot |
| [vector-data-v2.md](vector-data-v2.md) | VectorSubpath / 三层迁移清单 | core/GPU/MCP/export 完成 |
| [vectorize-crate.md](vectorize-crate.md) | 独立矢量化组件现状 | 当前 |
| [edge-matte.md](edge-matte.md) | EdgeField / AlphaMatte 边界基座 | 当前 |
| [selection-architecture.md](selection-architecture.md) | Selection/Mask 架构契约 | 当前 |
| [matte-acceptance.md](matte-acceptance.md) | 原理验收协议（可证伪） | 当前 |

## B. 矢量专题：当前 / 历史

| 文档 | 定位 | 说明 |
|---|---|---|
| [vectorize-checklist.md](vectorize-checklist.md) | F1-F8 历史验收链 | 顶部有当前基线；F1-F8 表只作历史 |
| [vectorize-ab.md](vectorize-ab.md) | A/B 记录 | PSNR 基线是历史数据，不是当前质量结论 |
| [vectorize-baseline.md](vectorize-baseline.md) | VTracer/Potrace 对照 | 历史基线 |
| [vtracer-internals.md](vtracer-internals.md) | VTracer 源码研究 | 参考实现，不是 UDE 现状 |
| [vtracer-mosaic.md](vtracer-mosaic.md) | mosaic 拆解 | 历史研究 |
| [rejected.md](rejected.md) | 失败方案登记 | 必须保留，防止重做 |
| [reference-trace.md](reference-trace.md) | trace 工作流 | 旧 trace 流程，非当前矢量导出主线 |
| [vector-reconstruction.md](vector-reconstruction.md) | 矢量重建方向 | 方向文档，需与当前实现对齐 |
| [hand-drawn.md](hand-drawn.md) | 手绘流程 | 已退役 |

## C. UDE 全栈文档

| 文档 | 作用 | 状态 |
|---|---|---|
| [technical-explainer.md](technical-explainer.md) | why / trade-off 叙事 | 可能落后于 v4，待复核 |
| [skill-v2-architecture.md](skill-v2-architecture.md) | Skill v2 路由/短码/五段正文/Studio 规范 | ACTIVE SPEC |
| [jiangtun-protocol.md](jiangtun-protocol.md) | JIANGTUN v1 观察协议、L0–L3 状态与合成评测规范 | ACTIVE SPEC |
| [skill-v2-checklist.md](skill-v2-checklist.md) | Skill v2.2 核心工作守则、引擎已标定硬事实与 40 条主干推进清单 | ACTIVE TRACKER |
| [legacy-code-anim-taxonomy.md](../knowledge/references/legacy-code-anim-taxonomy.md) | 193 条旧代码动画草稿纯目录 | 历史归档 |
| [mcp-tools.md](mcp-tools.md) | MCP 工具面 | 工具数/参数需复核 |
| [tool-inventory.md](tool-inventory.md) | 工具清单 | 生成物，需重跑 |
| [render-pipeline.md](render-pipeline.md) | 渲染链 | 当前主链参考 |
| [render-graph.md](render-graph.md) | render graph | 当前主链参考 |
| [formats.md](formats.md) | 格式 | 需补 `.udep` / v4 关系 |
| [mask-system.md](mask-system.md) | mask | 当前能力参考 |
| [effects.md](effects.md) | effects | 当前能力参考 |
| [3d-renderer-flow.md](3d-renderer-flow.md) | 3D 渲染 | 快照 v0.8.47，待复核 |
| [material-system.md](material-system.md) | 材质 | 当前能力参考 |
| [recording.md](recording.md) | 录制 | 当前能力参考 |
| [dsh-plugin-panel.md](dsh-plugin-panel.md) | Settings 面板 | 当前产品面参考 |
| [skill-allocation-direction.md](方向研究/skill-allocation-direction.md) | Skill 分配、校验与风格契约方向稿（角色分层 / block 预算 / PM 补全+排除 / 风格码） | PLANNED，未实现 |
| [complex-effects.md](方向研究/complex-effects.md) | 复杂效果统一 DesignGraph 方向稿（算子/材质/程序化，论文驱动） | PLANNED，未实现 |
| [graphics-research-map.md](方向研究/graphics-research-map.md) | 三维/时间维度复杂效果研究地图（仿真/渲染两层、五类底座、成本与资料） | PLANNED，未实现 |
| [vectorization-research.md](方向研究/vectorization-research.md) | 矢量化研究（连续表示、ABCD 融合、论文与仓库参考） | PLANNED，未实现 |
| [engine-kernel-boundary.md](方向研究/engine-kernel-boundary.md) | 引擎内核与能力模块边界（Scene IR 五维度、四层架构、管线预估） | PLANNED，未实现 |
| [interaction-specialty.md](方向研究/interaction-specialty.md) | 交互专项（技术策划型代理、单向流程、沙箱验证、游戏边界） | PLANNED，未实现 |
| [audio-direction.md](方向研究/audio-direction.md) | 音频方向（分析、Wwise 式工作台、VST3 离线宿主、SV 式语音） | PLANNED，未实现 |
| [generation-flow.md](方向研究/generation-flow.md) | 生成式 AI 流程（任务节点、生成 skill、局部子图、质量验收） | PLANNED，未实现 |
| [settings-capability-panel.md](方向研究/settings-capability-panel.md) | 配置面板与运行时能力识别（硬件探测、预算推荐、生成三件套测试） | PLANNED，未实现 |
| [token-context-economy.md](方向研究/token-context-economy.md) | 上下文经济学（token 输入、缓存命中、假设清单，未验证） | PLANNED，待实验 |
| [video-specialty.md](方向研究/video-specialty.md) | 视频专项（文案节奏契约、艺术 beat 内设计、音频 studio、三维度验收） | PLANNED，未实现 |
| [block-region-method.md](方向研究/block-region-method.md) | Block 区域/元素/手法扩展（功能约束、硬门、不可验证项评审） | PLANNED，未实现 |
| [platform-adaptation.md](方向研究/platform-adaptation.md) | 平台适配（三端打包、适配层、功能迁移、测试策略） | PLANNED，未实现 |
| [mcp-optimization.md](方向研究/mcp-optimization.md) | MCP 优化（索引常驻、schema 按需、工具粒度路由、大返回落盘） | PLANNED，未实现 |
| [modern-web-interaction.md](方向研究/modern-web-interaction.md) | 现代 Web 与交互演出（新旧写法对比、MWG 对接、组件清单） | PLANNED，未实现 |
| [copywriting-logic.md](方向研究/copywriting-logic.md) | 文案逻辑（PM 任务翻译、重心链、修辞功能、收尾纪律） | PLANNED，未实现 |
| [code-quality-audit.md](方向研究/code-quality-audit.md) | 代码质量审查（分层落地、结构债、顽固习惯、三步改造） | PLANNED，未实现 |
| [repo-cleanup-direction.md](方向研究/repo-cleanup-direction.md) | 仓库整理清点（矛盾/多余/未登记/重叠，分步执行） | PLANNED，清点稿 |
| [product-design-audit.md](方向研究/product-design-audit.md) | 产品定位、管线规划与设计工作流审计（[Gemini]：沙滩头场景 / Explore 发散 / Brand Kit / 门禁） | PLANNED，审计稿 |
| [deep-source-audit-gemini-neon.md](方向研究/deep-source-audit-gemini-neon.md) | 源码级深度审查、管线评估与产品收口建议（[Gemini-Neon]：9 项实证缺陷 / MCP 门禁与 toolset 漏洞 / 管线反驳与分阶段路线） | PLANNED，审计稿 |
| [overall-direction-gpt-6-3-astra.md](方向研究/overall-direction-gpt-6-3-astra.md) | 代理通信、场景编程与原生渲染方向稿（`[GPT-6.3Astra]`） | PLANNED，草案 |
| [heterogeneous-orchestration.md](方向研究/heterogeneous-orchestration.md) | 异构编排方向稿（全局决策集中化、ComfyUI 局部迭代、功能拓扑前置） | PLANNED，未实现 |
| [perception-mountain-jiangtun.md](方向研究/perception-mountain-jiangtun.md) | 感知与观察方向稿（山脉、水生命与江豚轻量感知、L0–L3 增量缓存、稀疏物理骨架） | PLANNED，待实验 |
| [code-refactor-plan.md](code-refactor-plan.md) | 代码结构 move-only 重构计划与迁移队列 | 进行中 |
| [duplication-review.md](duplication-review.md) | 重复块逐类研判与可提取边界 | DONE |
| [font-catalog.md](font-catalog.md) | 本机字体目录、样张与 AI 标注接口 | PARTIAL |
| [session-visibility.md](session-visibility.md) | Session 字段封装/直写边界研判 | DONE |
| [font-review-subagent.md](font-review-subagent.md) | 独立字体校验子代理的 preset、packet 与导入闭环 | DONE |

## D. 旧审计/规划页（不能当现状）

| 文档 | 问题 |
|---|---|
| [completeness-audit.md](completeness-audit.md) | 旧完整度审计 |
| [gap-audit.md](gap-audit.md) | 旧 gap 清单 |
| [adobe-feature-audit.md](adobe-feature-audit.md) | 旧对标审计 |
| [feature-inventory.md](feature-inventory.md) | 功能库存，需重生成 |
| [roadmap.md](roadmap.md) | 旧路线图 |
| [tool-capability-map.md](tool-capability-map.md) | 工具能力映射，需复核 |
| [tool-gaps.md](tool-gaps.md) | 工具缺口，需复核 |
| [tool-usage-audit.md](tool-usage-audit.md) | 使用审计，历史 |

## E. 本轮已修正

```text
architecture.md 拆分为当前架构 + architecture-history.md
current-state.md 快照 → v0.8.422 / 2026-11-14
tool-inventory / mcp-tools / completeness-audit 数字与面板状态对齐
plan-before-mutate SKILL.md → published
```

## F. 仍需复核

```text
technical-explainer.md
mcp-tools.md / tool-inventory.md
formats.md
3d-renderer-flow.md
vector-reconstruction.md 与当前实现对齐
```

后续只允许把 A 类文档当状态源；B/C/D 类引用时必须标注“历史/参考”。

- [versioning.md](versioning.md) — 版本号/发布/tag 策略

- [build-stability.md](build-stability.md) — 主机随机 rustc 崩溃与构建约定

- [roadmap-r11.md](roadmap-r11.md) — R11 规划：矢量函数化/音频/图形学/工具模式

- [archive/master-backlog-2026-11-12.md](archive/master-backlog-2026-11-12.md) — 旧 backlog，仅历史

- [master-backlog.md](master-backlog.md) — active 清单索引；状态以 architecture.md §12 为准

- [render-extension.md](render-extension.md) — AssetSource / FrameExtension 原生接口

- [color-pipeline-contract.md](color-pipeline-contract.md) — P0 提案：统一 2D 色彩/Alpha 契约。
