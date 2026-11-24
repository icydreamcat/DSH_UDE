# 三维与时间维度的复杂效果：研究地图（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是研究地图，不是实现承诺；当前实现以 [current-state.md](../current-state.md) 与 [architecture.md](../architecture.md) 为准。
> 关联：[complex-effects.md](complex-effects.md)（2D 统一 DesignGraph）、[skill-allocation-direction.md](skill-allocation-direction.md)（风格契约引用效果预设）。
> 交接对象：Windows 侧开发会话。落地前先读 §12。
> **前置说明：本文列出的效果属于图形学研究前沿；具体算法以论文为输入，本文只定架构、方案、成本与资料方向。**

## 0. 一句话

**五类底座（参与介质 / 散射 / 折射焦散 / 流体 / NPR 笔触）+ 两层架构（仿真 / 渲染）+ 效果数据化 + 论文驱动 + 分级推进；时间连贯是横切能力，不是某个效果的特性。**

## 1. 背景与目标

### 1.1 现状

| 能力 | 现状 |
|---|---|
| 3D 场景 | plane / box / sphere、透视相机、directional light、camera keyframes |
| 光追 | raster / raytrace / pathtrace，1 bounce GI 原型；software path only，`hardwareRayQuery: false` |
| 时间 | `scene3d_history` 跨帧纹理 + temporal accumulation + denoise |
| 材质 | roughness / metalness / emissive + ior / transmission **PARTIAL**（单面折射，alpha/吸收未完成） |
| 特殊效果 | 体积雾 / 水体 / 焦散 / SSS / 风格化 / 流动水墨：**均无实现** |

### 1.2 目标

```text
架构：仿真层与渲染层分离，接口稳定，模块可替换
能力：体积、散射、折射、流体、NPR 五类底座可组合
时间：效果在视频里连贯（不闪烁、不抖动、可续渲）
性能：降采样 + 时域累积 + 去噪，1080p 可接受
评价：每类效果先定义"怎么算对"
资料：论文驱动，建立 paper matrix 与复现记录
```

## 2. 架构

### 2.1 两层分离 + 双管线调度

参考终末地对 Unity 核心调度的改造：Unity 大多数情况只有 main 线程在跑（计算与渲染规划串行，易"一核有难、多核围观"）。拆成三段并行：**CPU 计算管线**（仿真/场景求值）、**CPU 渲染规划管线**（消费快照，生成渲染需求）、**GPU 渲染管线**（沿需求执行）。计算与规划通过快照双缓冲并行，不串行等待；规划不阻塞计算，计算不阻塞 GPU。

以下为两层的数据契约：

```text
Simulation Layer（仿真层，独立 crate）
  modules: Volume / Fluid / Ink / Particle…
  state:   GPU textures + buffers（跨帧）
  step(dt) → state'
  checkpoint() / restore()

        │ 只通过「状态纹理 / 缓冲」通信

Render Layer（渲染层，挂在现有管线）
  modules: Volumetric / SSS / Caustics / Water / Stylized / InkRender
  consume(state, scene) → render targets

        │
        ▼
FrameGraph → Composite → Tonemap → readback
```

**核心约束：两层不共享对象，只共享状态。** 仿真层不知道 wgpu 之外的东西；渲染层不知道流体方程。任何一层都能被替换。

### 2.2 接口契约（草案）

```rust
pub trait SimModule {
    fn id(&self) -> &str;
    fn capability(&self) -> SimCapability;      // 精度、显存、依赖
    fn step(&mut self, ctx: &SimContext, dt: f32) -> Result<()>;
    fn state(&self) -> SimStateRef;             // 纹理/缓冲句柄
    fn checkpoint(&self) -> Result<Vec<u8>>;    // 跨帧/续渲
    fn restore(&mut self, bytes: &[u8]) -> Result<()>;
    fn reset(&mut self) -> Result<()>;
}

pub trait RenderModule {
    fn id(&self) -> &str;
    fn requires(&self) -> &[SimRequirement];    // 依赖哪些状态
    fn prepare(&mut self, ctx: &RenderContext, sim: &SimStateRef) -> Result<()>;
    fn encode(&self, encoder: &mut CommandEncoder) -> Result<()>;
}
```

配套上下文：

```text
SimContext    : dt、分辨率、seed、quality（draft/preview/hero）、设备能力
RenderContext : FrameGraph pass 句柄、history、denoise、temporal
SimStateRef   : 按名字取状态纹理（density / velocity / height / ink …）
```

### 2.3 状态管理与确定性

- 状态纹理分辨率与画布解耦（体积常用 1/2 或 1/4）；
- 固定 `dt` + 显式 `seed`；不使用墙钟随机；
- `checkpoint()` 序列化所有跨帧状态，供断点续渲与 `.udep` 保存；
- 跨设备只承诺容差（浮点差异），不承诺 bit-exact。

### 2.4 与现有管线对接

| 现有 | 接法 |
|---|---|
| `FrameGraph`（pass 调度） | 仿真 step 作为前置 stage；渲染模块注册为 pass |
| `scene3d_history` | 升级为通用 `SimState` 存储（跨帧纹理池） |
| quality presets（draft/preview/hero） | 映射到仿真分辨率/步长/采样数 |
| `job` / `frame cache` | 增加 `SimCheckpoint`，续渲时恢复状态 |
| `.udep` | 可选：把仿真初始状态（水位、墨种、seed）序列化进工程 |
| `MaterialGraph` | `Subsurface` / `NPR` 作为材质节点分支，复用 CPU evaluator 做参考 |

### 2.5 模块注册与降级

- 模块通过注册表声明 `id + capability + requires`；
- 缺状态、缺能力时直接报错，不静默降级；
- 预设降级链（如体积雾 → 屏幕空间），在 report 中写明；
- 每个模块必须能独立测试、独立关闭、独立替换。

## 3. 五类底座

### 3.1 A 参与介质（体积）

- 数学核心：辐射传输方程、单/多次散射、吸收；
- 输出：density / temperature volume texture；
- 实现要点：ray marching、半分辨率、时域累积、denoise；
- 风险：步进成本、多次散射、边界条件。

### 3.2 B 次表面散射

- 数学核心：BSSRDF、diffusion approximation、随机游走；
- 输出：无（屏幕空间后处理）或材质参数；
- 实现要点：屏幕空间扩散、translucency、wrap lighting；
- 风险：厚度信息缺失、能量守恒、主观评价。

### 3.3 C 折射 / 透射 / 焦散

- 数学核心：Fresnel、粗糙折射（微表面）、光子映射；
- 输出：折射/焦散贴图或路径追踪结果；
- 实现要点：单面折射（已有雏形）、屏幕空间折射、投影焦散贴图；
- 风险：真实焦散需光子映射/硬件 RT，软件光追 1 bounce 不够。

### 3.4 D 流体

- 数学核心：Navier-Stokes（网格/SPH/FLIP）、advection、表面张力；
- 输出：height / velocity / ink field；
- 实现要点：固定步长、子步、稳定边界；GPU compute；
- 风险：稳定性（CFL）、性能、状态持久化；视觉近似可先于物理。

### 3.5 E NPR / 笔触

- 数学核心：stroke-based rendering、纹理合成、色调映射；
- 输出：笔触层 / 风格化图像；
- 实现要点：笔触纹理、方向场、时间连贯；
- 风险：主观评价、笔触动画的时间连贯是研究级问题。

### 3.6 F 程序化纹理（辅助）

- 噪声（Perlin/Worley/Gabor）、纸张/布纹/做旧；
- 作为 A/B/E 的输入源。

### 3.7 G 风格化着色（辅助）

- toon / hatching / 描边 / 色块化；
- 作为材质节点分支，实现成本低。

### 3.8 H 时间连贯（横切）

- 时域累积、重投影、光流、状态插值；
- 所有效果在视频里都必须过这一关；
- 单独作为能力建设，不塞进单个效果。

## 4. 效果族与难度分级

| 课题 | 原理 | 论文成熟度 | 实现成本 | 性能风险 | 评价难度 | 分级 |
|---|---|---|---|---|---|---|
| Toon / hatching / 描边 | G | 高 | 低 | 低 | 低 | L1 可做 |
| 程序化纸张/做旧 | F | 高 | 低 | 低 | 低 | L1 可做 |
| 玻璃单面折射（已有部分） | C | 高 | 低 | 低 | 低 | L1 可做 |
| 体积光 / 单次散射雾 | A | 高 | 中 | 高 | 低 | L1 可做 |
| 视觉水面（法线/FFT） | D | 高 | 中 | 中 | 低 | L1 可做 |
| 屏幕空间 SSS | B | 高 | 中 | 中 | 低 | L1 可做 |
| 焦散投影近似 | C | 高 | 低 | 低 | 中 | L1 可做 |
| 云 / 烟多次散射 | A | 中 | 高 | 高 | 中 | L2 研究 |
| 真实 BSSRDF | B | 中 | 高 | 高 | 中 | L2 研究 |
| 真实流体（NS/SPH） | D | 高 | 高 | 高 | 中 | L2 研究 |
| 水墨 / 水彩（静态） | E | 中 | 中高 | 中 | 高 | L2 研究 |
| 流动水墨（时间连贯） | E+H | 低 | 高 | 中 | 高 | L3 前沿 |
| 真实焦散（光子映射） | C | 中 | 高 | 很高 | 中 | L3 远期（需硬件 RT） |
| 全物理正确组合 | A+B+C | 中 | 极高 | 极高 | 高 | L4 不建议近期 |

分级定义：

```text
L1 可做    论文成熟、实现路径清晰，工程问题为主
L2 研究    论文多但复现细节多，需要实验与对照
L3 前沿    论文不成熟或依赖硬件，需长期研究
L4 不建议  依赖硬件能力或整体复杂度超出维护预算
```

## 5. 成本研究

### 5.1 成本维度

| 维度 | 内容 |
|---|---|
| 实现成本 | 代码量、算法实现、调试、参考实现对照 |
| 性能成本 | 每帧耗时、显存峰值、pass 数、分辨率 |
| 工程成本 | 接口、状态、续渲、测试、降级 |
| 评价成本 | 参考集、评分协议、用户研究 |
| 风险成本 | 论文复现失败、性能不达标、评价争议 |

### 5.2 相对量级（仅量级，不构成承诺）

| 分级 | 实现 | 性能预算参考 | 工程 |
|---|---|---|---|
| L1 | 1–5 人日/模块 | 体积 1/2 分辨率、8–32 步进；SSS 1/2 后处理 | 低 |
| L2 | 2–6 周/课题 | 体积 1/4 + 时域累积；流体 GPU compute | 中 |
| L3 | 2–6 月/课题 | 需降采样 + 多帧累积 + 降噪 | 高 |
| L4 | 不建议排期 | — | — |

### 5.3 性能预算（原则）

```text
分辨率：体积/SSS 默认 1/2 或 1/4，不跟画布等大
步进：体积 8–32 步；多次散射不默认开启
累积：依赖 temporal + denoise，单帧质量让位于时域
降级：draft/preview/hero 三档，各自有明确预算
```

### 5.4 风险成本

- 论文复现失败：参数缺失、硬件依赖、作者实现差异 → 预留对照实验时间；
- 性能不达标：先做基准再进管线，避免"能出图但跑不动"；
- 评价争议：静态效果看参考图，动态效果必须看序列（单帧截图会骗人）。

## 6. 资料可能来源

### 6.1 会议与期刊

```text
SIGGRAPH / SIGGRAPH Asia
EGSR（Eurographics Symposium on Rendering）
HPG（High-Performance Graphics）
I3D（Interactive 3D Graphics and Games）
CVPR / ICCV / ECCV（NPR / 风格化 / 可微渲染交叉）
ACM TOG、IEEE TVCG、Computer Graphics Forum
```

### 6.2 开源参考（只作原理与对照，不直接搬实现）

```text
PBRT             渲染方程与路径追踪的参考实现
Mitsuba          渲染器与材质参考
Blender（Cycles/EEVEE）  体积/SSS/焦散的工程实现参考
Filament         实时 PBR 与材质工程参考
three.js / Shadertoy    shader 级效果参考
OpenVDB          体积数据与操作
Mantaflow / Taichi      流体仿真参考
```

### 6.3 书籍

```text
Physically Based Rendering（PBRT 书）
Real-Time Rendering
GPU Gems 系列
Ray Tracing Gems 系列
```

### 6.4 数据集与基准

- 图形学没有统一"效果基准"，需要自建参考集：
  - 静态：参考图 + 参数网格 + 人工评分；
  - 动态：序列对比（闪烁、抖动、连贯性）+ 用户研究；
- 可借鉴图像质量指标（SSIM/LPIPS）作辅助，不作唯一标准。

### 6.5 引用与复现规范

```text
1) 只引公开论文/技术报告，写明来源与许可
2) 不直接搬开源实现（与 rejected.md 的立场一致）
3) 进 paper matrix：题目/年份/数学表示/硬件依赖/可复现性/评价方法
4) 先做最小可复现实验（低分辨率/CPU 参考），再进管线
5) 记录失败：哪些论文复现不了、卡在哪，进 rejected.md
```

### 6.6 Paper matrix 模板

| 课题 | 论文/方向 | 数学表示 | 硬件依赖 | 可复现性 | 评价方法 | 状态 |
|---|---|---|---|---|---|---|
| 体积雾 | 待填 | 辐射传输/单次散射 | 无 | 高 | 参考图 | 待调研 |
| 粗糙折射 | 待填 | 微表面 | 无 | 中 | 参考图 | 待调研 |
| 流动水墨 | 待填 | 笔触/流体 | 无 | 低 | 序列+用户研究 | 待调研 |

> 表格只留结构，具体文献在调研时逐条登记；不在此处预填未经核实的引用。

## 7. 方案对比（架构层面）

| 方案 | 做法 | 结论 |
|---|---|---|
| 硬编码效果库 | 每个效果一个专用实现 | 舍弃：组合爆炸、不可迁移（与 2D 方案 A 同因） |
| 五底座 + 模块注册表（推荐） | 五类物理底座 + 效果预设 | 采纳：接口稳定、边际成本低 |
| 全物理统一（一个通用求解器） | 所有效果走同一物理模型 | 舍弃：复杂度失控、性能不可控 |
| 先做效果后做底座 | 直接实现水墨/玻璃 | 舍弃：每个效果一次性，无法复用 |
| 仿真与渲染混合 | 在渲染 pass 里改物理参数 | 舍弃：耦合、不可复现、难降级 |

## 8. 分阶段路线

```text
阶段 0  接口骨架：trait + registry + SimState + checkpoint（只写框架）
阶段 1  RenderModule：Stylized（无仿真依赖）→ 验证管道
阶段 2  A 底座：Volume 仿真 + Volumetric 渲染（半分辨率 + temporal）
阶段 3  D 底座：Water/Fluid（视觉优先）+ WaterSurface
阶段 4  B/C 底座：SSS 近似、Caustics 近似（复用基础设施）
阶段 5  E 底座：NPR/笔触（静态），再论文驱动做时间连贯
阶段 6  H 横切：时域连贯、光流、状态插值
```

每个阶段结束都应能出一个可看视频帧，而不是等全部完成。

## 9. 与现有组件映射

| 现有 | 位置 |
|---|---|
| `ude-scene3d` | 场景/材质/相机；未来挂 Simulation 与 Render 模块 |
| `ude-gpu` | FrameGraph、history、denoise、temporal、composite |
| `MaterialGraph` | 材质节点；SSS/NPR 作为分支 |
| `scene3d_history` | 升级为 SimState 存储 |
| quality presets | 映射到仿真/渲染预算 |
| `job` / frame cache | 增加 SimCheckpoint，支持续渲 |
| `.udep` | 可选：仿真初始状态序列化 |

**TA（技术美术）**：材质/shader/光追效果的成本与实现审查——按需唤醒 TA（见 [interaction-specialty.md](interaction-specialty.md) §2.2），只处理需要 TA 的局部。

## 10. 理由汇总

| 设计 | 理由 |
|---|---|
| 两层分离 | 物理与视觉解耦，任一可替换 |
| 五底座 | 效果共享原理，边际成本低 |
| 状态契约 | 跨帧/续渲/多场景都依赖它 |
| 时间连贯独立 | 它是所有效果的横切问题，塞进单个效果会重复造轮子 |
| 分级推进 | 避免"巨型系统"一次性失败 |
| 论文驱动 | 前沿效果的正确性不能靠调参猜 |
| 资料只作参考 | 不直接搬实现，保证许可与可维护 |

## 11. 风险与开放问题

1. 仿真稳定性（CFL、边界条件）需要固定步长 + 子步；
2. 状态 checkpoint 不完整会导致续渲不一致；
3. 体积/SSS/焦散的性能必须靠降采样 + 时域累积；
4. 模块依赖链（Fluid → Water → Caustics）需要"可选依赖"表达；
5. 跨设备确定性只能承诺容差；
6. 论文复现率低，需预留失败时间；
7. 动态效果评价主观，需建立序列评分协议；
8. "巨型系统"范围膨胀，必须有模块准入标准（可独立测试/降级/替换）。

## 12. 交接任务（Windows 开发会话）

### 12.1 必读

1. 本文档 §2–§8；
2. `docs/technical-explainer.md` §6（GPU 渲染原理）；
3. `docs/material-system.md`（材质边界）；
4. `docs/render-pipeline.md`、`docs/render-graph.md`（执行链）；
5. `docs/architecture.md` §12（active 边界）。

### 12.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | SimModule / RenderModule trait + registry + SimState | 空模块可注册、可禁用、可替换 |
| 2 | checkpoint/restore + 确定性（seed、固定 dt） | 同输入两次运行结果一致（容差内） |
| 3 | Stylized 渲染模块 | 独立 pass 出图，可开关 |
| 4 | Volume 仿真 + Volumetric 渲染 | 半分辨率出图；draft/preview/hero 三档可切 |
| 5 | 与 FrameGraph/scene3d_history/quality presets 对接 | 复用现有调度，不新造执行器 |
| 6 | 续渲：SimCheckpoint 进 job/frame cache | 中断后恢复状态，序列一致 |
| 7 | 论文矩阵与评价集（每类底座） | 每课题有 paper matrix 条目与评价方法 |

### 12.3 不做（out of scope）

- 不一次做全五类底座；
- 不在第一步做真实焦散/真实流体；
- 不承诺视觉质量时间表（论文驱动）；
- 不把仿真参数暴露给渲染 pass 直接修改。

### 12.4 交接边界

- 本文是方向稿，落地需单独立项，不进 `architecture.md` §12；
- 依赖 [complex-effects.md](complex-effects.md) 的 2D DesignGraph（共享 FrameGraph 与时域基础设施）；
- 每类底座实现前必须先有 paper matrix 与评价方法。
