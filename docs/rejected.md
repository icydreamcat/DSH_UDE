# 已推翻 / 废弃方案（Rejected Designs）

> **硬规则（每次实验前先读）**
>
> 禁止写死 `N` / `tolerance` / `min_area` / `max_delta` / `sigma`
> 作为模型参数。所有尺度、阈值、控制点数必须由局部证据动态推导：
> 两侧 coverage 误差、局部噪声/方差、边界支持度、区域尺度。
>
> 采样已干净时，两个色域的 interface 由双侧约束求唯一解；
> 不允许用全局常数或手调预算替代它。
>
> 实验纪律：冻结基线，只改一个动态机制；禁止单图/单指标结论。


> 目的：记住“为什么不做”，避免下一轮又绕回同一方案。
> 规则：没有新的测量证据，不重新引入；如果重新引入，必须先写清楚旧问题如何被解决。

状态：

```text
REMOVED    已从代码/工具面删除
REVERTED   实现过，因回归/失败回退
REJECTED   方案被否决，不再作为主路径
```

## 清单

| 方案 | 状态 | 推翻原因 | 替代 |
|---|---|---|---|
| DrawAI Node sidecar | REMOVED | 外部依赖、能力浅，不能承担 UDE 的向量/质量门 | 原生 Rust trace |
| `trace_line_candidates` + 64px tile 组 | REMOVED | 眼睛被切成多块；PM 变成逐格选线，不是语义交接 | ComponentMap + seed data |
| PM 逐 tile / 逐 stroke 选线 | REJECTED | 中间沟通过重，PM 干执行层的活，落不了地 | PM 只给 component；Executor 做线级操作 |
| 固定 24 色调色板 | REMOVED | 稀有但大面积的颜色被频率淘汰，围巾色桶排名 51–100 | 容差 region growing，不设色数上限 |
| seed 120 条上限 | REMOVED | 围巾黑条等边界排到上限之外，整块线消失 | seed 无上限，分页/数据化 |
| `trace_color` 独立上色阶段 | REMOVED | base trace 已带颜色，重复跑一次是冗余工序 | 颜色来自 base / region fill |
| 全局 edge walk 去重 | REVERTED | 把闭环拆成开放链，flood fill 漏成 1 个区域 | 保留 per-region loop；planar face 未完成 |
| 朴素 planar merge 作为产品路径 | REJECTED | 共享边/面提取复杂，短时间实现会破坏闭合 | 先 seed data + LLM 图操作 |
| OKLab k-means + 面积最大主导色 | REVERTED | 饱和度 0.305→0.286，PSNR 19.59→19.22，视觉更闷 | 回退到 RGB palette + threshold 22 |
| `trace_draw` 局部坐标手绘 | REMOVED | 模型凭坐标画线，位置/比例不可靠，仍像印象作画 | 撤销；不作为主路径 |
| `trace_curve_fit` 逐 seed 线 cubic 拟合 | REMOVED | 把已有曲线采样成点再独立拟合，1126 段短 cubic、切线不连续，视觉像折线 | 软边缘/SDF，后续在 chain/loop 级拟合 |
| 2× trace 后降回 1× 当成品 | REJECTED | PSNR 升但细节被抹平，眼睛高光/蕾丝丢失 | 高分辨率保留到最终输出 |
| 原图二值化后做 seed | REJECTED | 线数从 344→269，但亮度相同、色相不同的边界消失 | L + chroma 双通道；不硬二值化 |
| 机械 lineart 直接当最终线稿 | REJECTED | 只抓高对比暗边，银发/肤色/软轮廓丢失 | anchor 只做脚手架，必须 refine |
| 把 crop 图/contact sheet 作为 Executor 几何输入 | REJECTED | 模型会把图当画看，凭印象；图只给 PM 做语义 | 带 componentId 的 seed line data |
| Executor 手写逐点坐标 | REJECTED | 584–668 点/线，context 爆炸且不可编辑 | 函数/控制点表示，先做数据压缩 |
| 手绘流程（完整线稿→refine→color） | REJECTED | 线稿提取、refine、模型画线都无法稳定达到可交付；投入产出比低 | 矢量重建：区域→SDF→原生 path |
| 独立 region contour + bleed/同色 stroke 补缝 | REJECTED | 每块独立平滑/吸附，边界不共享；白缝是拓扑错误，overlap 只是遮住 | 共享 boundary graph |
| pixel-loop 伪 Mosaic + 全局顶点平滑 | REJECTED | 没有 boundary graph/face successor；2529 objects、3207 paths、白块碎片，已撤出 | 真 boundary graph + faces |
| 像素单元 exact 同色 union → mosaic 拟合 | REVERTED | exact RGB 版本 anti-alias 形成颜色带，洞/碎片独立；PSNR 21.7。palette+大容差版本视觉更整但偏色，保留为实验前端 | 保留 label/mosaic；pixel 前端仅实验，不进 preset |
| segment 级图元曲线拼装 | REVERTED | 反向曲线/背景面拼装错误，lineart PSNR 13、book 1.5；已回退，未提交 | face 级拟合保留；共享边界需在 graph 层重做 |

## 仍然保留的基础设施

这些不是被推翻的方案：

```text
ComponentMap
tagged seed data（lineId/componentId/points/bbox/length）
trace_pool 分页（内部数据页，不是 PM 选线工具）
trace_region_fill 线稿约束填色
trace_soft_edges 原图连续边缘场
```

## 当前方向

```text
原图
→ L + chroma soft edge field     已跑通
→ soft mask / SDF                进行中
→ 0.5 iso-contour
→ B-spline（G1）
→ path
```

原则：

```text
图只给 PM 做“是什么”
Executor 只读带 componentId 的数据
几何必须来自原图的连续场，不来自 crop/旧 seed
```