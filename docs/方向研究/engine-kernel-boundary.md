# 引擎内核与能力模块边界（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是方向稿，不是现状；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 关联：[complex-effects.md](complex-effects.md)（2D DesignGraph）、[graphics-research-map.md](graphics-research-map.md)（3D 仿真/渲染）、[vectorization-research.md](vectorization-research.md)、[repo-cleanup-direction.md](repo-cleanup-direction.md)。
> 交接对象：Windows 侧开发会话。落地前先读 §12。

## 0. 一句话

**一个进程、一份 Scene IR、一条执行链；能力按模块挂在内核上，不拆成独立子系统；跨媒介共享的进内核，单一媒介的进模块，设备相关的进后端。**

## 1. 问题：不是缺功能，是缺界定

现状是几套东西各自为政：

| 东西 | 现在的身份 | 代价 |
|---|---|---|
| Document（2D + 时间） | 主模型 | 3D 只是一个 layer 字段 |
| Scene3d | 独立结构 + 独立 toolset | objects 平铺、无父子层级、未完全走 EngineService |
| DesignGraph（计划） | 2D 效果图 | 第三套模型，未进 Document |
| 仿真/渲染两层（计划） | 新子系统 | 与 FrameGraph 的关系未界定 |
| 音频/视频 | 散在 mcp + encode | 无统一时间/资产生命周期 |
| 网页 | 不存在 | 未来还要再来一套 |

结果不是"代码多"，是**重复**：多套调度、多套 readback、多套状态、多套工具语义。AI 要在几套模型之间翻译，人看到几个不一致的"状态"。

## 2. 缺的六件事

| 支点 | 现状 | 缺什么 |
|---|---|---|
| **数据** | Document / Scene3d / DesignGraph | 一份 Scene IR |
| **执行** | FrameGraph 只管 2D + 部分 3D | 一条统一执行链 |
| **时间** | timeline + frame + simulation history 分散 | 一个时间源 |
| **资产** | AssetSource 覆盖 image/video | 统一资产（字体/材质/音频/网页资源） |
| **命令** | EngineService 是事务边界 | 所有能力走同一命令路径 |
| **能力** | tool-manifest 只声明工具 | 统一能力声明（媒介/后端/质量/设备） |

## 3. Scene IR：五维度

任何媒介都能拆成这五样，这是真正的通用语言：

| 维度 | 2D | 视频 | 3D | 网页 |
|---|---|---|---|---|
| **结构** | Layer 树 | Layer 树 | objects（缺层级） | DOM 树 |
| **表现** | fill/stroke/effect/filter | 同 2D | MaterialSpec/MaterialGraph | CSS |
| **空间** | transform（2D） | 同 2D | camera + 3D transform | 布局 + transform |
| **时间** | keyframes/timing | fps + 帧 | camera keyframes | 动画/交互/响应式 |
| **约束** | mask/scope/预算 | 帧率/时长 | 渲染设置/质量 | 视口/断点/可访问性 |

IR 草案：

```text
Scene
├── nodes[]        结构：id / parent / type / children
│   type: group | rect | path | text | image | video | mesh | light | camera | dom
├── style          表现：fill/stroke/effect/material（按 type 解释）
├── transform      空间：统一 4×4 矩阵（2D 用平面子集）
├── layout         布局：2D 约束 / 3D 无 / web 的 flow-flex-grid
├── timeline       时间：属性轨道、相机轨道、样式轨道
├── constraints    约束：mask/scope/预算/视口/断点
└── capabilities   能力声明：支持哪些媒介特性
```

> 4×4 矩阵是统一数学形式：2D 的 perspective 用齐次矩阵子集表达。落地前需验证现有 `perspective_x/y` 与该矩阵的映射（投影 = 矩阵变换，但现有实现是否可直接等价需确认）。

Document 保留为 **Scene IR 的 2D 投影**（兼容现有 schema），不做推翻式迁移。

## 4. 四层架构

```text
Kernel（内核，一个进程、一份状态）
  数据：Scene IR
  时间：timeline + state + checkpoint
  执行：统一图（RenderGraph/SimGraph 编译到同一调度）
  资产：AssetSource
  命令：EngineService（唯一 writer）
  能力：capability manifest

Capability Modules（能力模块，代码边界，不是运行时边界）
  2D / 3D / 音频 / 视频 / 网页 / 仿真 / 效果

Backends（后端）
  wgpu（DX12/Vulkan）/ Vulkan / CPU oracle

Workspaces（前端，六工作台）
  2D / 3D / 时间 / 音频 / 交互 / 流程
```

**关键：模块化 ≠ 拆分。** 一个进程、一份数据、一条执行链；模块只是"代码归属 + 能力开关"，通过 trait/接口界定，不通过进程/服务界定。

## 5. 界定规则

| 内容 | 归属 | 判定 |
|---|---|---|
| 节点/样式/变换/时间/约束 | 内核 | 所有媒介共享 |
| 命令/事务/undo/版本 | 内核 | 所有写操作共享 |
| 资产加载/缓存/哈希 | 内核 | 所有媒介共享 |
| 执行图编译/调度/资源池 | 内核 | 所有 pass 共享 |
| 3D 几何/相机/光照 | 模块 | 只有 3D 需要 |
| 网页布局/交互 | 模块 | 只有网页需要 |
| 音频混音/波形 | 模块 | 只有音频需要 |
| NPR 笔触/水墨 | 模块 | 特定效果需要 |
| wgpu/Vulkan/CPU 实现 | 后端 | 设备相关 |

判定口诀：**跨媒介共享 → 内核；单一媒介 → 模块；设备相关 → 后端；展示 → 工作台。**

## 6. 整合原则（六条）

1. **一份数据**：Scene IR；Document 作为 2D 投影兼容；
2. **一条执行链**：2D/3D/仿真/效果编译到同一张图，共享 pass 调度、history、denoise、buffer pool；
3. **一个时间**：帧、关键帧、仿真步、checkpoint 共用一条时间线；
4. **一套资产**：所有媒介资源走 AssetSource；
5. **一套命令**：EngineService 是唯一写入口；
6. **一套能力**：manifest 声明媒介/后端/质量，UI 与 AI 都按它决定"能做什么"。

## 7. 管线架构预估

### 7.1 编译流程

```text
Scene IR
  → 校验（结构/引用/约束）
  → 能力解析（本项目需要哪些模块）
  → 时间求值（frame → 属性/相机/仿真状态）
  → 图编译（RenderGraph：pass 列表 + 依赖 + 后端选择）
  → 资源规划（纹理/缓冲/分辨率/池）
  → 提交（一次或分块）
```

### 7.2 一帧的三段并行（计算 / 渲染规划 / GPU 渲染）

参考终末地对 Unity 核心调度的改造：Unity 大多数情况只有 main 线程在跑，计算与渲染规划串行，容易出现"一核有难、多核围观"。做法是把 CPU 侧拆成两条**并行**路径，再加 GPU 渲染：

```text
CPU 计算管线（线程/核心 A）
  1. 时间求值（关键帧/相机）
  2. 仿真 step（可选，Volume/Fluid/Ink → SimState）
  3. 场景求值（变换/可见性/逻辑）

        │ 状态快照（双缓冲）

CPU 渲染规划管线（线程/核心 B，与 A 并行）
  4. 消费快照，生成渲染需求（pass 列表 + 资源需求）

        │ 渲染需求

GPU 渲染管线（沿需求执行，单队列）
  5. pass 执行（2D / 3D / 效果图 / 合成 / 滤镜）
  6. 输出（tonemap / readback / 编码）
```

关键：计算与渲染规划**并行**，通过帧快照/双缓冲解耦——规划不等待计算完成，计算不阻塞规划；GPU 只执行规划结果。线程划分让计算与规划各占一个核心，避免单 main 线程串行。

### 7.3 pass 预算（目标，量级）

| 阶段 | pass 数（目标） | 说明 |
|---|---|---|
| 仿真 | 1–2 / step | 体积/流体，GPU compute |
| 2D 图层 | 1 / 层（可合并） | 同层无 effect 时合并 |
| 3D raster | 1–2 | 主 pass + 可选深度/法线 |
| 3D ray | 1 + denoise + temporal | 软件光追 |
| 效果图 | 按图深度（可融合） | pointwise 合并，单 pass 多采样 |
| 合成/滤镜 | 1–3 | A/B 纹理 + 滤镜链 |
| 输出 | 1 | tonemap/readback |

### 7.4 显存与性能量级（预估，需 benchmark 验证）

```text
全画布 RGBA8：1080p ≈ 8.3 MB，4K ≈ 33 MB
体积 1/4 分辨率：1080p ≈ 0.5 MB/通道
history 纹理：每类效果 1–2 张
```

| 路径（1080p） | 每帧量级 | 备注 |
|---|---|---|
| CPU 规划 | < 10 ms | 与图层数相关 |
| 2D 合成 | 1–5 ms | GPU，层多则升 |
| 3D raster | 5–20 ms | 简单场景 |
| 3D 软件光追 | 200 ms–2 s | 1 bounce + 降噪 |
| 体积雾（1/2 + 8–32 步） | 5–20 ms | 半分辨率 |
| 效果图（5 节点） | 5–15 ms | 未融合时更高 |
| readback | 3–10 ms | 1080p 约 8 MB |

> 这些是**量级预估**，不是承诺；落地前必须用最小 benchmark（纯色/文字/玻璃/体积）校准。

### 7.5 与现有 FrameGraph 的关系

- 现有 `FrameGraph` 的 pass/backend 概念保留，扩展为统一图；
- 仿真 step 作为统一图的前置 stage（由内核调度）；仿真模块只提供 `step/state`，不拥有执行图；
- 效果图编译为 pass 分组，不新增执行器；
- 一次提交/分块提交由资源预算决定（沿用现有纹理预算机制）。

## 8. 理由汇总

| 设计 | 理由 |
|---|---|
| 内核 + 模块 | 跨媒介共享的放内核避免重复；单媒介的放模块避免单体 |
| 一份 Scene IR | 五套模型会让 AI 和人都在翻译，且状态不一致 |
| 一条执行链 | 多套 renderer 会重复 readback/上传/调度，性能更差 |
| 一个时间源 | 视频、仿真、关键帧、checkpoint 必须对齐 |
| 统一命令 | 人改和 AI 改走同一条路径，undo/版本/验收才一致 |
| 能力声明 | 按设备/项目启用模块，避免全量加载 |
| 不拆进程 | 共享状态/纹理/调度，进程隔离只会增加拷贝 |

## 9. 舍弃的方案

| 方案 | 舍弃理由 |
|---|---|
| 拆成多个独立子系统/进程 | 共享状态与纹理多，跨进程拷贝抵消收益 |
| 保留 Document + Scene3d + DesignGraph 三套模型 | 重复、状态不一致、AI 翻译成本 |
| 一次性重写为 Scene IR | 风险大；用"2D 投影兼容"渐进迁移 |
| 每个媒介一个渲染器 | 重复实现、性能差 |
| 把 UI 放进内核 | 体积膨胀、头重脚轻 |
| 提前统一网页 | 布局/交互是独立大工程，最后做 |

## 10. 风险与开放问题

1. **Scene IR 抽象过度**：五维度如果定义太泛，反而难以落地；应先以 2D+3D 验证；
2. **3D 场景图改造**：objects 平铺 → 父子层级 + 统一变换，是实质性重构；
3. **执行图复杂度**：统一图可能比现有 FrameGraph 难调试，需要中间结果 dump；
4. **性能预估偏差**：量级估计需 benchmark 校准，尤其是软件光追与体积；
5. **网页布局引擎**：独立工程，不能塞进本期；
6. **兼容成本**：Document 投影层要长期维护，需明确弃用时间。

## 11. 交接任务（Windows 开发会话）

### 11.1 必读

1. 本文档 §3–§7；
2. `docs/architecture.md` §3–§6（分层、数据流、2D/3D 执行）；
3. `docs/document.schema.md`（现有 Document schema v4）；
4. `docs/technical-explainer.md` §6（GPU 渲染原理）；
5. `docs/render-pipeline.md`（当前渲染链与缺口）。

### 11.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | Scene IR 草案 + 校验器（五维度） | 2D 文档可无损映射到 IR 并回写 |
| 2 | 3D 场景图（父子层级 + 统一变换） | 嵌套节点可渲染，变换正确 |
| 3 | 统一执行图（2D + 3D + 仿真 + 效果编译到一张图） | 一帧 pass 列表可导出；中间结果可 dump |
| 4 | 统一时间/资产/命令/能力声明 | 仿真 step 与关键帧同一时间源；所有写操作走 EngineService |
| 5 | 最小 benchmark（纯色/文字/玻璃/体积） | 每帧耗时/显存/pass 数有基线 |
| 6 | 能力模块化（2D/3D/音频/视频/网页/仿真） | 模块可独立开关、独立测试 |

### 11.3 不做（out of scope）

- 不重写 Document（用投影兼容）；
- 不一次统一网页（独立立项）；
- 不把 UI 纳入内核；
- 不拆多进程；
- 不在没有 benchmark 的情况下承诺性能。

### 11.4 交接边界

- 本文是方向稿，落地需单独立项，不进 `architecture.md` §12；
- 依赖 [complex-effects.md](complex-effects.md) 与 [graphics-research-map.md](graphics-research-map.md) 的图/仿真设计；
- 先做步骤 1–3，验证后再推进 4–6。

## 12. 待确认问题

1. Scene IR 是"五维度全量"还是"先 2D+3D 两维"？
2. Document 投影层的弃用时间表？
3. 3D 场景图改造是否与现有 `scene3d_*` 工具面兼容？
4. 统一执行图与 `FrameGraph` 是替换还是包一层？
5. 网页布局引擎是否单独立项（大概率是）？
6. 能力模块的代码边界：crate 级还是模块级？
