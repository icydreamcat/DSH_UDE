# VTracer 内部流程逐层拆解

> 读的是当前 `visioncortex/vtracer` 源码，不是 README。
> 只做架构研究，不复制代码。UDE 需要原生实现。

参考：

- [pipeline.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/pipeline.rs)
- [frontend/color_cluster.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/frontend/color_cluster.rs)
- [ir.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/ir.rs)
- [mosaic.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic.rs)
- [mosaic/graph.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/graph.rs)
- [mosaic/face.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/face.rs)
- [mosaic/fit.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/fit.rs)
- [mosaic/compose.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/compose.rs)

## 总览

```text
Config
→ Frontend::segment
   color clustering / binary / watershed
→ Segmentation
   layers bottom-to-top, each with mask + paint
→ ColorFitter
→ Compositing
   Stacked: per-layer independent contours
   Mosaic: flatten layers → LabelMap → graph → faces → fit → compose
→ Optimizer
→ SvgWriter
```

两阶段 API：

```text
Pipeline::segment(img) -> Segmentation
Pipeline::finish(&Segmentation) -> VectorDoc
```

聚类只做一次，后面的 fit/optimize 参数可以反复调。

## Layer 1：Frontend

`ColorClusterFrontend` 的配置不是“颜色数”，而是：

```text
color_precision_loss
  比较像素时丢多少 bit

layer_difference / deepen_diff
  梯度分层的颜色差

good_min_area
  多小的 patch 在聚类阶段被吸收进邻居
```

关键：`good_min_area` 在 **clustering 内部**生效，不是后处理过滤。  
小 patch 会被并入邻近 cluster，颜色参与平均；不是简单删掉。

透明度 keying：

```text
需要时找一个未使用颜色作为 key
KeyingAction::Discard
```

## Layer 2：Segmentation

`segmentation_from_clusters`：

```text
clusters_output 是 top-to-bottom
→ rev() 变成 bottom-to-top 的 painter layers
```

每个 layer：

```rust
Layer {
    paint: Solid(color),
    mask: RegionMask { image, offset },
}
```

重要：

```rust
cluster.to_image_with_hole(width, false)
```

`false` 表示 **mask 不挖洞**。  
stacked 依靠 painter 顺序覆盖；挖洞会露出下层，形成 hairline seam。

## Layer 3：Stacked

`compose_stacked`：

```text
for layer in bottom-to-top:
    fit_region(layer.mask)
    push shape
```

每个 layer 独立闭合轮廓。  
这是画家算法，不是共享边界。

## Layer 4：Mosaic 的 LabelMap

`LabelMap::from_segmentation`：

```text
labels 初始全 OUTSIDE
for layer in bottom-to-top:
    layer.mask 覆盖 labels
```

所以：

```text
每个像素取最上层覆盖它的 layer
OUTSIDE 是图片外/透明哨兵
```

然后：

```text
LabelMap::merge_similar(merge_diff)
```

按相邻 label 的颜色差做 union-find：

```text
颜色差 = |ΔR| + |ΔG| + |ΔB|
颜色差 <= merge_diff 就合并
合并后的颜色是面积加权平均
```

`merge_diff` 来自：

```text
color clustering: layer_difference
watershed: 由 detail 估算
```

这一步把 stacked 分层为了渐变而拆出的“几乎同色”相邻层重新合并。

## Layer 5：BoundaryGraph

`graph.rs` 的边界不在像素中心，在**像素角点晶格**：

```text
角点范围 0..=W × 0..=H
像素 (x,y) 占据 (x,y)..(x+1,y+1)
```

每个角点看四个相邻像素：

```text
nw = label(x-1, y-1)
ne = label(x,   y-1)
sw = label(x-1, y  )
se = label(x,   y  )
```

`edge_mask`：

```text
N: nw != ne
E: ne != se
S: sw != se
W: nw != sw
```

每条有向边的左右 region：

```text
N: (nw, ne)
E: (ne, se)
S: (se, sw)
W: (sw, nw)
```

节点：

```text
degree >= 3 才是 node
degree == 2 只是链上的点
degree == 0 忽略
```

segment：

```text
从 node 出发，沿 unit edge 走
遇到 degree-2：只走“不是 reverse”的那条唯一边
遇到 node：停止
没有 node 的闭合边界：ring
```

`Node.out[4]` 保存每个方向离开的 `SegRef`：

```rust
SegRef { seg, forward }
```

## Layer 6：Face 组装

`face.rs`：

```text
每个 region 可能有多个 disjoint island
island 用 8-connectivity 分组
face 的 key 是 (region, island)
```

每个 segment 的两个方向：

```text
forward  : left region
backward : right region
```

从 `SegRef` 开始，沿左侧 region 保持不变：

```text
到 node 后，incoming 方向 d_in
依次尝试：
  right(d_in)
  straight(d_in)
  left(d_in)
选择 edge_present 且 left_pixel_at == region 的方向
通过 Node.out[d_next] 找下一段
直到回到起点
```

`successor` 只在 **node** 上调用；degree-2 不调用。

外轮廓和 hole 的 winding 自动相反，  
所以一个 region 用 `nonzero` 填充即可，不需要 containment 计算。

## Layer 7：Fit

`mosaic/fit.rs`：

```text
每条 segment 只 fit 一次
结果缓存为 FittedSegment
两个相邻 face 引用同一个 FittedSegment
```

`fit_open`：

```text
limit_penalties 去 staircase
find_corners
open 4-point subdivision
splice
per-slice cubic fit
```

端点必须钉住：

```rust
beziers.first[0] = seg.points[0]
beziers.last[3]  = seg.points[last]
```

`fit_ring` 没有 pinned endpoint，走 closed spline。

`PolygonSegmentFitter` / `PixelSegmentFitter` 用于测试/精确 tessellation。

## Layer 8：Compose

`mosaic/compose.rs`：

```text
for face:
    for contour:
        for segment:
            emit_segment(geom, forward, first)
        close
```

关键：

```text
每个 segment 的第一个点跳过
因为和上一段最后一个点完全相同
反向时 cubic 控制点完全反转：
[p0,p1,p2,p3] -> [p3,p2,p1,p0]
```

所以两侧坐标 **bitwise identical**，没有缝。

## 当前仓库的命名陷阱

`config.rs` 里：

```rust
Hierarchical::Stacked => Compositing::Stacked
Hierarchical::Cutout  => Compositing::Mosaic
```

也就是说，当前源码的 **cutout 实际走 Mosaic 共享边界**，不是旧版独立 cutout。  
旧 README 的 “cutout has seams” 已经过时。

## 我们之前错在哪

```text
1. 把 flat labels 当 Segmentation
   没有 stacked layers / mask / topmost flatten

2. 没有 good_min_area 吸收
   近白抗锯齿小 region 被保留成白色细线

3. 用 unit half-edge 在每个顶点调用 successor
   VT 只在 node 调用；degree-2 只走唯一边

4. 没做 segment 级共享 fit
   每块自己平滑，边界不可能 bitwise 一致

5. 单测只断言 region 存在
   没断言 contour 闭合、面积、shared 坐标
```

## 已落地：good_min_area 吸收

`ude-vectorize` 已加 label 级小 patch 吸收：

```text
统计每个 label 面积
area < good_min_area
→ 找 4 邻接出现最多的 label
→ 整块并入
→ rebuild components
```

650×500 围巾实测：

```text
good_min_area 12
objects 1200
paths   1200
```

之前 paths 1214 / 近白细线明显；吸收后细线基本消失。

## 已落地：merge_similar

`ude-vectorize` 已加相邻 label 的 union-find 合并：

```text
颜色差 = |ΔR|+|ΔG|+|ΔB|
<= merge_diff 就合并
合并色 = 面积加权平均
```

围巾实测 `merge_diff 12` 后对象数仍是 1200，说明主要收益已经在
`good_min_area` 吸收；merge_similar 保留为后续梯度层展平的必需步骤。

## 下一步实现顺序

```text
1. Frontend 输出 layered masks（或至少 topmost LabelMap）
2. good_min_area 吸收近白小 patch
3. dense LabelMap + merge_similar
4. BoundaryGraph：node/segment/ring，单测 edge 数/degree/left-right
5. Face：successor 只在 node，单测 contour 闭合/面积
6. shared segment fit：每条一次，端点 pinned，反向 bitwise
7. compose：subpath 跳过首点，nonzero
8. 黑底/逐点坐标相等测试
```

在 4×4/8×8 几何测试全过之前，不接 scarf。
