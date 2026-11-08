# 仿生边缘：soft mask → SDF → iso-contour

> 已推翻的路线、原因和替代方案见 [rejected.md](rejected.md)。不要在没有新证据时重新引入。

The previous pixel-edge/seed experiments are removed. Human vision and Photoshop
do not vectorise hard pixel labels; they work with continuous, anti-aliased
edge evidence.

## 仿生链路

```text
reference
→ edge probability (luminance + chroma gradients, no hard binarisation)
→ soft mask / alpha
→ signed distance field (SDF)
→ iso-contour at 0.5 (marching squares, bilinear)
→ B-spline with G1 continuity
→ native path
```

## 为什么

```text
人眼：边缘概率 + 形状先验 + 亚像素定位
PS：soft mask + refine edge + feather，不是逐像素 path
旧实现：硬颜色标签 → 4 邻域像素边 → 楼梯 → 事后拟合
```

硬标签一旦生成，边缘就被钉在像素格上；后面的 RDP/Bezier 只能修饰，
不能恢复亚像素位置。

## 已跑通：soft edge field

Fresh trace `bio-original-001` on the original 2886×1453 sky image, no crop and no
old seed:

```text
tool        trace_soft_edges
size        2886 × 1453
mean        0.0816
p95         0.2708
output      projects/default/artifacts/design/trace/bio-original-001/soft-edges.png
```

The field is continuous (0..1 edge probability), not a thresholded mask. Character
contour, hair strands, bottle and ground texture are visible; background texture
is still noisy. This is the input to the next SDF/iso-contour stage, not line art.

## 当前保留

```text
seed 抽稀 / component 标记 / data 分页
region fill
trace_pool
```

这些是数据与执行基础设施；几何提取改走 soft mask / SDF。

## 已撤销

```text
trace_draw           坐标手绘实验
trace_curve_fit      逐线 cubic 拟合实验
```

原因：前者让模型凭印象画，后者把已有曲线采样成点再独立拟合，都会产生
短折线和不连续切线。
