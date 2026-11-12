# 文档清点（2026-11-12）

> 目的：分清“当前状态源”“架构/格式规范”“历史证据”“待复核旧页”。
> 规则：状态以 `current-state.md` + `architecture.md` 为准；旧实验页不能当现状。

## A. 权威状态源

| 文档 | 作用 | 状态 |
|---|---|---|
| [current-state.md](current-state.md) | AI/人恢复上下文的入口快照 | 当前 |
| [architecture.md](architecture.md) | 架构基线、决策、变更记录 | 当前 |
| [master-backlog.md](master-backlog.md) | 任务/欠账台账 | 当前 |
| [document.schema.md](document.schema.md) | Document / PathSpec schema | v4 当前 |
| [project-format.md](project-format.md) | `.udep` 工程容器 | v0.1 + vector snapshot |
| [vector-data-v2.md](vector-data-v2.md) | VectorSubpath / 三层迁移清单 | core/GPU/MCP/export 完成 |
| [vectorize-crate.md](vectorize-crate.md) | 独立矢量化组件现状 | 当前 |
| [edge-matte.md](edge-matte.md) | EdgeField / AlphaMatte 边界基座 | 当前 |
| [selection-architecture.md](selection-architecture.md) | Selection/Mask 架构契约 | 当前 |
| [matte-acceptance.md](matte-acceptance.md) | 原理验收协议（可证伪） | 当前 |
| [development-discipline.md](development-discipline.md) | 开发纪律：视觉优先 | 当前 |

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
architecture.md 标题 v0.8.71 → v0.8.236
architecture.md 最后更新 → 2026-11-12
architecture.md 当前状态摘要 → v4 三层/.udep/PSD
current-state.md 快照日期 → 2026-11-12
vectorize-crate.md 从 SDF 旧文重写为当前管线
vectorize-checklist.md 测试 20 → 43；移除矛盾的 L1-L7 生产说法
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
