# 矢量化研究：函数化表示与 ABCD 融合（方向稿）

> **status: PLANNED / DRAFT（2026-11-19）**
> 本文是研究地图与架构草案，不是实现承诺；当前实现以 [current-state.md](../current-state.md) 与 [vectorize-crate.md](../vectorize-crate.md) 为准。
> 关联：[graphics-research-map.md](graphics-research-map.md)（论文驱动工作流）、[repo-cleanup-direction.md](repo-cleanup-direction.md)（文档边界）。
> **核心判断：VTracer 路线是"像素边界→拟合曲线"，上限在表示层；要实现平滑、无损放大、可编辑，必须换成连续函数表示，并把 A/B/C/D 四类方法按依赖顺序融合。**

## 0. 一句话

**位图 → 连续表示：B 定几何（曲线网络）、A 定颜色（扩散曲线/渐变网格）、C 补残差（隐式场）、D 做联合优化（可微光栅化）；融合的关键是接口与损失，不是再找一个算法。**

## 1. 背景：为什么现有路线不够

`ude-vectorize` 当前管线：

```text
保边平滑 → 量化 → 聚类 → mosaic graph → shared contour cubic → 三层导出
```

本质是"先决定像素归属，再拟合边界"。问题不在参数：

| 问题 | 原因 |
|---|---|
| 放大后仍有锯齿/断层 | 几何来自像素边界，不是连续函数 |
| 渐变有 banding | 颜色是平涂/分层量化，不是连续场 |
| 细节要么丢、要么变成大量碎路径 | 表示层没有"残差"位置 |
| 调参依赖强 | 分割与拟合耦合，无法端到端优化 |

目标：**平滑（G1/G2 连续）、无损放大（求值而非插值）、可编辑（图层/控制点可拆）**。

## 2. 四类表示及其原理

### 2.1 A 连续颜色场：Diffusion Curves

原理：在曲线（边界）上指定颜色，将其作为边界条件，求解 **Laplace / Poisson 方程**：

```text
Δu = 0   （区域内部）
u|∂Ω = 曲线上的颜色   （边界条件）
```

解 u 是全图连续的颜色场，因此渐变、光晕、无边界色块都能平滑表达；曲线之外的颜色自然扩散，不需要"分层平涂"。

- 论文：Diffusion Curves（ACM TOG / SIGGRAPH 2008；CACM 2013 版本）
- 链接：<https://dl.acm.org/doi/abs/10.1145/1360612.1360691>
- 项目页：<https://maverick.inria.fr/Publications/2008/OBWBTS08/index.php>

### 2.2 B 曲线网络：样条拟合与连续约束

原理：把区域边界表示为样条（Bezier/NURBS），并对相邻曲线施加 **G1 连续**（切线方向一致），共享边界避免缝隙。

```text
区域边界 → 采样点 → 分段拟合 → 全局优化（曲率/切线约束）
```

- 论文（主动轮廓 + Bezier 轮廓）：<http://export.arxiv.org/pdf/2505.05132>（预印本，需核实）
- 拓扑保持的渐变网格：<https://dl.acm.org/doi/10.1145/1531326.1531391>

### 2.3 C 隐式函数：SDF / 残差场

原理：用有符号距离场 `f(x,y)` 表示形状，放大是求值，天然无损；也可作为"残差"补偿 A/B 表达不了的高频细节。

```text
形状 = { (x,y) | f(x,y) = 0 }
```

- 局限：SDF 本身不是可编辑矢量，需要轮廓提取（marching squares）才能导出 SVG；
- 因此 C 在融合中更适合做"残差"，而不是主表示。

### 2.4 D 可微优化：可微光栅化

原理：把"矢量 → 光栅"做成可微操作，于是可以：

```text
参数（控制点/颜色）→ 光栅化 → 与目标图比较 → 梯度 → 更新参数
```

这解决"调参"问题的本质：不是人调，是优化器调。

- 论文（DiffVG）：<https://dl.acm.org/doi/10.1145/3414685.3417871>
- 工程参考（SVGRender 统一框架）：<https://github.com/ximinng/PyTorch-SVGRender>

## 3. 论文与实现参考

| 论文 | 类型 | 实现参考 | 链接 |
|---|---|---|---|
| A Survey of Smooth Vector Graphics | 综述 | 无代码 | <https://dl.acm.org/doi/10.1109/TVCG.2022.3220575> |
| Diffusion Curves | A | 算法流程 + 第三方实现 | <https://dl.acm.org/doi/abs/10.1145/1360612.1360691> |
| Gradient Mesh（拓扑保持） | A/B | 研究代码 | <https://dl.acm.org/doi/10.1145/1531326.1531391> |
| Deep Vectorization of Technical Drawings | D | 官方仓库 | <https://dlnext.acm.org/doi/10.1007/978-3-030-58601-0_35>、<https://github.com/Vahe1994/Deep-Vectorization-of-Technical-Drawings> |
| Im2Vec | D | 官方仓库 | <https://www.openaccess.thecvf.com/content/CVPR2021/html/Reddy_Im2Vec_Synthesizing_Vector_Graphics_Without_Vector_Supervision_CVPR_2021_paper.html>、<https://github.com/preddy5/Im2Vec> |
| DiffVG | D | 官方/镜像仓库 | <https://dl.acm.org/doi/10.1145/3414685.3417871>、<https://github.com/ximinng/PyTorch-SVGRender> |
| LayerPeeler | 分层 | 预印本，代码待核实 | <https://export.arxiv.org/abs/2505.23740v1> |
| Easy-editable Image Vectorization | 可编辑 | CVPR 2025 开源页 | <https://openaccess.thecvf.com//content/CVPR2025/html/Chen_Easy-editable_Image_Vectorization_with_Multi-layer_Multi-scale_Distributed_Visual_Feature_Embedding_CVPR_2025_paper.html> |
| NDC: Neural Diffusion Curves | A+D | 预印本 | <https://dev.europepmc.org/article/PPR/PPR1236563> |

其他可参考仓库：

- Diffusion Curves 第三方渲染器：<https://github.com/berkbavas/DiffusionCurveRenderer>
- SVGRender（DiffVG/DiffSketcher 等统一封装）：<https://github.com/ximinng/PyTorch-SVGRender>

> 链接与仓库信息来自公开检索，落实现前请按 DOI/仓库 README 再核实；预印本不保证可复现。

## 4. 融合架构（核心）

### 4.1 依赖顺序，不是并列

```text
B 定几何（曲线网络，G1 连续）
  → A 在边界内求颜色场（扩散曲线/渐变网格）
    → C 补残差（SDF/高频场）
      → D 联合优化全部参数
```

顺序错了会互相打架：先颜色后几何，A 的边界随 B 变而失效；C 先上，会把本应由 A/B 表达的平滑部分吞掉。

### 4.2 统一可微表示

```text
Hybrid Vector Scene
├── geometry : 曲线网络（控制点、切线、共享边界、层级）
├── color    : 扩散曲线控制点 / 渐变网格（以 geometry 为边界）
├── residual : 残差场（SDF 或频域残差，稀疏）
└── params   : 全部可微，进入 D 优化
```

### 4.3 初始化（分阶段，不从零联合）

```text
1) 区域分割（复用 ude-vectorize 的 segment/contour）
2) 曲线网络拟合（B）：G1 连续 + 共享边界
3) 颜色场求解（A）：以 B 为边界条件
4) 残差估计（C）：A/B 渲染与目标图的差
```

**叠加规则**：C 的残差是**像素域高频补偿**，叠加在 A 的渲染结果上，**不参与 A 的边界条件与 Laplace 求解**——否则会污染颜色场的平滑性。残差只补 A/B 表达不了的高频细节（笔触边缘、纹理），不重新定义整体颜色。

### 4.4 联合优化（D）

```text
目标图 → 可微光栅化 → 渲染 → 损失
损失 = L_color（L2 + 感知）
     + L_geo（曲率连续、控制点少、自交惩罚）
     + L_res（残差稀疏，只补偿必要处）
     + L_edit（图层/语义可拆，可选）

交替优化：
  固定几何 → 优化颜色
  固定颜色 → 优化几何
  联合微调（小学习率）
```

### 4.5 分层

按 LayerPeeler 式"从最上层剥离"：每层跑一次 §4.3–4.4 的闭环，最后合成。分层是"可编辑性"的来源，也是与 VTracer 的最大差异。

## 5. 最小闭环（先验证，不一次全上）

```text
第 1 步：B + D        曲线网络 + 可微拟合（只优化几何）
第 2 步：A + B + D    加颜色场（几何/颜色交替优化）
第 3 步：C             残差（与 A 分离，只补高频）
第 4 步：分层          多图层剥离
第 5 步：评价与对照    与 VTracer/Potrace 对比
```

每一步的**优化目标不同**：B+D 阶段没有 A/C，D 只能优化几何；加入 A 后重新联合优化（几何/颜色交替）；加入 C 后残差与 A 分离，只补高频。阶段之间需要重新拟合，不是一次性联合。

每一步都要和"现有 VTracer 输出"对照，否则不知道融合是否真的赢。

## 6. 评价集（先于算法）

| 图类型 | 考察 |
|---|---|
| 渐变背景 | 颜色连续性、banding |
| 线稿/文字 | 边缘平滑、G1 连续 |
| 照片/插画 | 细节保留、路径数量 |
| 半透明/光晕 | A 类表示能力 |
| 多图层叠加 | 分层与可编辑性 |

指标：

```text
放大对比（4x/8x，人工 + 边缘连续性）
颜色误差（Lab ΔE，仅作辅助）
路径/控制点数量（简洁性）
人工评分（结构、平滑、可编辑）
与基线对照（VTracer / Potrace / 仅 DiffVG）
```

## 7. 与现有 ude-vectorize 的差距

| 现有 | 目标 | 差距 |
|---|---|---|
| contour + cubic fit | 曲线网络 + G1 | 需要全局约束与共享边界 |
| 平涂/量化颜色 | 连续颜色场 | 缺 A 类表示 |
| 无残差层 | 残差 SDF | 缺 C 层 |
| 一次性拟合 | 可微联合优化 | 缺 D 层 |
| 三层导出 | 分层可编辑 | 需要 LayerPeeler 思路 |

## 8. 理由汇总

| 设计 | 理由 |
|---|---|
| 连续表示 | 解决放大与平滑的根因，不是调参 |
| B→A→C→D 顺序 | 颜色依赖几何、残差依赖前两者、优化依赖全部 |
| C 只做残差 | SDF 不宜作主表示（导出困难） |
| D 做联合优化 | 把"调参"变成"优化目标+损失" |
| 分层 | 可编辑性的来源，也是产品差异点 |
| 评价集先行 | 没有 ground-truth 矢量，必须自建标准 |

## 9. 舍弃的方案

| 方案 | 舍弃理由 |
|---|---|
| 继续改进 VTracer 管线 | 表示层上限，调参解决不了 |
| 只用可微渲染（DiffVG） | 得到的是"可微图像"，不是可编辑矢量 |
| 只用 SDF | 放大好，但导出/编辑困难 |
| 一开始四层全上 | 调试爆炸，无法定位问题 |
| 照搬开源项目 | 用户已试过，效果不好；论文是输入，代码只作参考 |
| 以 PSNR 为唯一目标 | PSNR 偏向"像素像"，与结构/平滑目标冲突 |

## 10. 风险与开放问题

1. **逆问题不适定**：一张位图对应无数矢量解，没有唯一正确答案；
2. **论文复现**：A/C 类实现参差，D 类相对可靠；预印本不保证；
3. **优化稳定性**：可微光栅化的梯度、控制点初始化、局部最优；
4. **可编辑性 vs 自动化**：最容易得到的是"好看的图"，不是"可拆的矢量场景"；
5. **评价主观**：需要人工评分 + 对照基线，不能只看指标；
6. **性能**：DiffVG 类优化是离线/GPU 密集，需明确是"生产工具"还是"批量预处理"。

## 11. 交接任务（Windows 开发会话）

### 11.1 必读

1. 本文档 §2–§4；
2. `docs/vectorize-crate.md`、`docs/vector-reconstruction.md`、`docs/vtracer-internals.md`；
3. `docs/vector-data-v2.md`（矢量数据 schema）；
4. `docs/architecture.md` §12（active 边界）。

### 11.2 实现顺序与验收

| 步骤 | 做什么 | 验收 |
|---|---|---|
| 1 | 评价集 + 基线（VTracer/Potrace 输出） | 5–10 张图，指标与人工评分可重复 |
| 2 | B + D 最小闭环 | 几何平滑度、控制点数、与基线对照 |
| 3 | A 接入（扩散曲线/渐变网格） | 渐变无 banding；颜色误差有对照 |
| 4 | C 残差 | 高频细节保留；残差稀疏 |
| 5 | 分层 | 图层可拆、可编辑 id 稳定 |
| 6 | 导出 SVG/.udep | 放大 4x/8x 人工验收 |

### 11.3 不做（out of scope）

- 不直接改 `ude-vectorize` 生产路径（先做独立原型）；
- 不承诺"完全自动、零人工"；
- 不以 PSNR 作为唯一验收；
- 不把"可微渲染结果"当成可编辑矢量交付。

### 11.4 交接边界

- 本文是方向稿，落地需单独立项，不进 `architecture.md` §12；
- 依赖 `graphics-research-map.md` 的论文工作流（paper matrix、评价集）；
- 先做原型，验证后再考虑接入 `ude-vectorize` 的冻结路径。

## 12. 待核实清单

```text
[ ] DiffVG 官方仓库地址与许可
[ ] LayerPeeler / NDC 是否有公开代码
[ ] Gradient mesh 论文的研究代码可得性
[ ] Diffusion Curves 第三方实现的数值可靠性
[ ] 各论文的评价集与数据集是否公开
```
