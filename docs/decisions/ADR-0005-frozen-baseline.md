# ADR-0005：冻结已完成基线，变更需理由

- 状态：Accepted
- 日期：2026-11-13
- 决策者：项目所有者 + UDE agent
- 关系：约束后续所有实现；不替代 ADR-0001..0004 的布局/许可证决策

## 背景

项目已经形成多条可工作的基线：冻结矢量化、GPU filter/effect、EngineService 边界、
wand/sample 归属。此前没有一份统一清单，后续修改容易：

- 把技术验证路径当成生产路径；
- 把 deferred submit 误当成 CPU 规划；
- 在 renderer 内部继续加 pass，绕开 FrameGraph；
- 改动已冻结的矢量化语义而没有记录理由。

## 决策

### 1. 冻结是行为契约，不是“代码不能碰”

被冻结的条目，修改时必须同时提供：

```text
Freeze-Impact:
  - 触发了哪条冻结项
  - 为什么必须改
  - 旧行为/新行为的可复现证据
  - 回归测试或对比图
  - 回滚方式
```

没有以上内容，不合并。

### 2. 冻结清单

| id | 冻结结论 | 证据 | 允许的扩展 |
|---|---|---|---|
| FZ-1 | 矢量化生产路径 = `ude-service::vector`：4× nearest、256 色上限、wand、median flatten | `docs/vector-feature.md`；`ude vector-flatten` 实测 | 只能新增独立实验入口，不得改生产语义 |
| FZ-2 | `ude-vectorize` / `ude-pipeline` 是技术验证，不是生产入口 | Cargo workspace；service 已不依赖 pipeline | 可自由实验，但不得被 adapter 调用 |
| FZ-3 | `ude-service` 是 adapter 与 renderer 之间的唯一边界；adapter 不构造 `GpuRenderer` | `ude-service/src/lib.rs`；adapter 测试 | 新增服务方法可以，绕过 facade 不行 |
| FZ-4 | wand/sample 唯一归属 `ude-matte`；`ude-pipeline` 只 re-export | `ude-matte::{magic_wand,wand_multi,sample}` | 优化算法必须保持 `magic_wand` 语义 |
| FZ-5 | CPU 先完成 `RenderPlan` + `FrameGraph`，再分配/清理 GPU 资源；pass 的 backend 由 CPU 规划 | `FrameGraph::from_plan` + `PassBackend`；plan 在 `clear_view` 之前 | GPU executor 可以替换，规划顺序不能倒置 |
| FZ-6 | GPU filter/effect 已覆盖的集合必须保持 `submit_count == 1`；CPU 回退必须显式 | GPU 测试断言；scoped filter 回退测试 | 新 effect 先接 FrameGraph pass，再进 renderer |
| FZ-8 | CPU filter 是 FrameGraph 内的显式 pass：readback → CPU → upload，不得攒到最后 | `scoped_filter_falls_back_to_cpu_mask` + barrier 断言 | 只能优化 barrier，不能改顺序语义 |
| FZ-9 | FrameExecutor 拥有 pending 队列与 submit 计数 | `FrameExecutor` 字段/方法；demo submit=1 | 设备 submit 可留在 renderer，队列所有权不能回退 |
| FZ-7 | 一个 GPU-only 帧只允许一次 queue submit；CPU 断点必须如实报告为额外提交 | demo `submit=1`；R10 仍为 PARTIAL 直到 executor 完成 | 允许显式 CPU barrier，不允许“假装一次” |

### 3. 当前不冻结

```text
FrameGraph executor 实现
CPU filter 在 pass 顺序中的位置
3D 多后端统一接口
job 运行中恢复
EngineService 内部 handler 的 &mut Session 收口
```

这些仍是欠账，不能被写成 DONE。

全项目（文档/skill/工作流/面板/引擎）的资产清单见
[../frozen-project.md](../frozen-project.md)。

## 全项目核查快照

| 区域 | 结论 | 证据/测试 | 已知欠账 |
|---|---|---|---|
| `ude-core` | 文档/图层/filter/effect schema 稳定，作为规划输入 | workspace tests | 无版本化 schema 迁移策略 |
| `ude-matte` | wand/sample 生产归属 | `sample`/`wand_multi` 测试；service 依赖 | 边界 matte 仍偏研究 |
| `ude-gpu` | GPU filter/effect 可工作；FrameGraph 有 backend 标注 | 16 个 GPU 测试；submit=1 断言 | 不是 executor；CPU filter 仍 post-readback |
| `ude-service` | 生产 facade；vector/benchmark/recorder | CLI/benchmark 实测 | 部分 handler 仍直接 render |
| `ude-mcp` | 工具/session/job 边界 | session/job 测试 | handler 仍 `&mut Session` |
| `ude-cli` | 只调 service | `ude vector-flatten` 实测 | 无 |
| `ude-project` | `.udep` 项目读写 | project tests | asset relink 仍需人工 |
| `ude-encode` | 导出/编码 | workspace tests | 长片 QA 未系统化 |
| `ude-scene3d` | CPU/wgpu/Vulkan 三路 | material compare | 未统一 ScenePort |
| `ude-vectorize` | 技术验证 | workspace tests | 不得接生产 |
| `ude-pipeline` | 技术验证；原语 re-export | pipeline test | 不得接生产 |

## 后果

- 后续任何改动先对照本表；触及 FZ-1..FZ-7 必须先写 `Freeze-Impact`。
- 新完成的能力，先补证据和回归测试，再加入冻结清单；不能先写 DONE 再补。
- 技术验证 crate 可以继续存在，但不得被生产 adapter 引用。

## 当前修复记录

本次同时修复：

1. `FrameGraph` 在 `clear_view` / GPU 资源分配之前构建。
2. `FramePass` 增加 `PassBackend::{Gpu,Cpu}`，由 CPU 规划；renderer 不再自行判断 scoped filter。
3. R10 从 DONE 改回 PARTIAL：deferred submit 不是 CPU planner。
4. CPU filter 改为 pass 位置的显式 readback→CPU→upload。
5. pending 队列与 submit 计数迁入 `FrameExecutor`。
6. 新增 `ScenePort`：CPU 与 Vulkan 共用请求/结果接口；wgpu 尚未接入。
