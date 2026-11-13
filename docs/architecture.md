# UDE 当前架构

> 快照：2026-11-14，`v0.8.423`。  
> 本文只回答“现在是什么”。不写版本历史、不写任务状态、不写已经废弃的方案。  
> 历史见 [architecture-history.md](architecture-history.md)；当前状态见 [current-state.md](current-state.md)；
> 工作项见 [master-backlog.md](master-backlog.md)；冻结边界见 [frozen-project.md](frozen-project.md)。

## 1. 一句话

```text
用户/Agent
  → MCP / CLI / Settings 面板
  → EngineService（Session + Document + revision）
  → CPU RenderPlanner / FrameGraph
  → FrameExecutor（命令队列）
  → GPU passes → readback
  → UDE_WORKSPACE
```

核心约束：

```text
Agent 规划，Engine 执行
CPU 规划，GPU 执行
工具不直接构造 renderer
CPU 参考路径只作为显式回退/对账
```

## 2. 分层

```text
接口层
  MCP stdio tools
  ude CLI
  DSH Settings → UDE 面板
  agent preset / skills

服务层
  EngineService       Session、Document、revision、工具边界
  RenderService       RenderRequest → RenderOutput
  SceneService        3D 场景入口
  VulkanBridge        lazy Vulkan 3D 后端
  RecorderService     录制
  ProjectService      .udep
  JobQueue            任务

规划层（CPU）
  Document schema
  RenderPlanner → RenderPlan
  FrameGraph → FramePass + PassBackend
  ScenePort（3D 后端接口）

执行层（GPU/CPU）
  FrameExecutor       命令队列、提交计数
  GpuRenderer         2D/3D/composite/filter/effect passes
  GPU filters         8 类
  GPU effects         6 类
  CPU oracle          filter/effect 回退

资产/输出层
  UDE_WORKSPACE
  projects / cache / renders / recordings
```

## 3. crate 边界

| crate | 角色 | 不该做什么 |
|---|---|---|
| `ude-core` | Document / layer / filter / effect schema；`RenderPlanner` | 不构造 GPU，不读 workspace |
| `ude-gpu` | wgpu renderer、FrameGraph、FrameExecutor、GPU passes | 不读项目文件，不做 agent 编排 |
| `ude-service` | adapter 与 renderer 的唯一边界；vector/benchmark/recorder/Vulkan | 不暴露 renderer 给 adapter |
| `ude-mcp` | MCP tools、Session、jobs、manifest | 不绕过 EngineService 直接渲染 |
| `ude-cli` | 命令行入口 | 不复制 service 逻辑 |
| `ude-project` | `.udep` 项目读写 | 不拥有渲染器 |
| `ude-encode` | 图片/视频编码 | 不规划场景 |
| `ude-scene3d` | CPU 3D、材质、ScenePort | 不直接写 Document |
| `ude-matte` | wand / sample / alpha / edge 基座 | 不做矢量生产编排 |
| `ude-pipeline` | 技术验证 | 不被生产 adapter 调用 |
| `ude-vectorize` | 技术验证 | 不被生产 adapter 调用 |

## 4. 请求与数据流

### 4.1 编辑

```text
MCP tool
  → EngineService::handle_message
  → Session / Document transaction
  → revision + dirty state
```

规则：

- 主代理是唯一 writer/accepter。
- 子代理只能写 project artifacts，不能改 live document。
- `design_manifest accept` 绑定版本/hash；未接受不进入执行。
- 工具数量与分类见 [tool-inventory.md](tool-inventory.md)。

### 4.2 渲染

```text
RenderService.render_document
  → 计算 width/height/scale
  → RenderPlanner::plan(document)        CPU，唯一规划源
  → FrameGraph::from_plan(...)           pass + backend
  → FrameExecutor::begin
  → clear / 分配 transient
  → layer passes
  → effect passes
  → filter passes
       Gpu  → GPU pass
       Cpu  → readback → CPU → upload（显式 barrier）
  → final readback
  → FrameExecutor::end
```

当前语义：

```text
GPU-only 帧：一次 queue submit
含 CPU pass：每次 CPU pass 是一次显式 barrier，如实增加 submit
```

`FrameExecutor` 拥有 pending 队列和 submit 计数；  
设备 `queue.submit` 仍由持有 device/queue 的 renderer 执行。

### 4.3 Review / Final

```text
RenderStage::Review   scale ≤ 0.5，看结构/构图/遮挡
RenderStage::Final    同一条路径，全分辨率
```

Review 不是交付物；Final 必须经过审阅门。

## 5. 2D 执行

```text
layer pass
  → solid / image / video / text / path / particle / group / precomp / scene3d
  → layer effects
  → mask
  → blend
```

GPU filter（8）：

```text
Blur / Posterize / Levels / HueSaturation /
Vignette / Duotone / Curves / Glass
```

GPU effect（6）：

```text
ColorOverlay / Stroke / DropShadow /
OuterGlow / InnerShadow / InnerGlow
```

其余 filter/effect 走 CPU oracle。  
CPU 不等于“临时补丁”：它是冻结的对账路径，但必须在 plan 里显式标成 `PassBackend::Cpu`。

## 6. 3D 执行

当前有三条执行路径：

```text
CPU raster/ray     ude-scene3d
wgpu scene3d layer GpuRenderer::scene3d_layer
Vulkan             ude-service::VulkanBridge
```

已统一的接口：

```text
ScenePort { backend(), render_scene(SceneRequest) }
  CpuScenePort
  VulkanBridge
```

尚未接入：

```text
wgpu scene3d_layer
```

3D 仍是多后端；ScenePort 是收口方向，不是“已经统一”。

## 7. Agent 编排

### rules

```text
PM
  → Design Lead
       GlobalArchitecture / BlockBrief
  → Block Designer（每 block）
       BlockDesign
  → Design Review
  → DesignManifest merge / accept
  → Executor
       ExecutionRecipe
       live document 写入
```

### free

```text
一个模型会话
  自己写架构
  按 region 加载 skill/tool
  直接调用工具
```

两种模式都受：

```text
designMode
planLock
hard workflows
manifest acceptance
execution_recipe allowlist/budget
```

约束。skills 只提供判断，硬门在 tools/engine。

## 8. 文档与事实源

| 文档 | 唯一职责 |
|---|---|
| `architecture.md` | 当前架构；只描述现在 |
| `architecture-history.md` | 历史架构/旧决策/版本日志 |
| `current-state.md` | 当前能力与安装状态 |
| `master-backlog.md` | 工作项状态 |
| `render-pipeline.md` | CPU planner / GPU executor 的目标与差距 |
| `frozen-project.md` | 冻结项与变更规则 |
| `decisions/` | ADR |
| `tool-inventory.md` | 工具数量/分类 |
| `dsh-plugin-panel.md` | 面板规格 |
| `hard-workflows.md` | 硬流程 |

规则：

```text
一个事实一个家
状态只进 current-state / master-backlog
历史只进 architecture-history
决策只进 decisions/
冻结变更必须写 Freeze-Impact
```

## 9. 当前边界（不要误读）

```text
已成立：
  CPU RenderPlan 先于 GPU 资源
  FrameGraph 带 backend
  FrameExecutor 拥有 pending 队列
  CPU filter 是显式 pass
  GPU-only 帧一次 submit

未完成：
  one command encoder
  RenderGraph / FrameGraph 类型合一
  wgpu 接入 ScenePort
  CPU effect 全量 GPU 化
  job 运行中恢复
  EngineService handler 收口 &mut Session
```

未完成项不得写成 DONE；见 [frozen-project.md](frozen-project.md) 的“未冻结”。

## 10. 修改规则

改本文档只在发生以下变化时：

```text
分层/组件边界变化
数据流变化
crate 职责变化
执行模型变化
```

以下内容不写进本文：

```text
版本日志        → architecture-history.md
功能完成状态    → current-state.md / master-backlog.md
单次实验结果    → experiments-archive.md
冻结项变更理由  → Freeze-Impact + ADR
```

目标不是“文档更多”，而是：

```text
任何时候打开 architecture.md
看到的都是当前系统
不用先读 2000 行历史才能判断现在
```
