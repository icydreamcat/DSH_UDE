# VTracer Mosaic：源码结论与本项目清单

> 只读参考，不复制代码。VTracer 是 Rust 工程，但 UDE 需要原生接入自己的
> Document / Layer / 工具链，不能直接 vendoring。

参考：

- [vtracer](https://github.com/visioncortex/vtracer)
- [mosaic.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic.rs)
- [graph.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/graph.rs)
- [face.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/face.rs)
- [compose.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/compose.rs)

## 源码事实

`compose.rs` 有两种 compositing：

```text
Stacked  每个 layer 独立闭合轮廓，按画家顺序叠
Mosaic   seam-free tessellation，共享边界几何
```

`mosaic.rs` 的管线：

```text
LabelMap
→ BoundaryGraph
→ faces
→ fit each shared segment once
→ compose
```

关键约束：

```text
每条 boundary curve 只存在一次
相邻两个 region 引用同一拟合几何
一个正向、一个反向，反转是精确的
```

`LabelMap`：

```text
每个像素一个 region id
OUTSIDE 哨兵表示图片外/透明
先 merge_similar（颜色相近的相邻 region union-find 合并）
再建 boundary graph
```

`graph.rs`：

```text
像素角点晶格 0..=W × 0..=H
单元边只在 label 不同处存在
degree>=3 的角点是 node
node 之间是 maximal segment
segment 带 left/right label
```

`face.rs`：

```text
沿“region 保持在左侧”的 successor 走
outer/hole winding 自动相反
用 nonzero 填充，不额外做 containment
同一个 region 的 disjoint island 分成不同 face
```

## 我们的失败原型

尝试过：

```text
每个 island 的像素边界 loop
+ 全部晶格顶点全局 Laplacian 平滑
```

结果：

```text
objects 2529
paths   3207
大量白块/碎片
```

失败原因：

```text
没有真正的 boundary graph
没有 junction node / maximal chain
没有 left-region successor face
把 loop 当 face，holes/nesting 仍然错
```

已撤出主线，不保留坏默认。


## 重读源码后的实际运行细节

之前只记了工序，漏了这些运行规则：

```text
1. 边界不是按像素右/下边生成
   是在像素角点 (0..=W, 0..=H) 上看四邻域 label
   edge_mask: N/E/S/W 由 nw/ne/sw/se 差异决定

2. 每条有向边的 left/right 来自 side_pixels
   N=(nw,ne) E=(ne,se) S=(se,sw) W=(sw,nw)

3. 只有 degree>=3 的角点才是 node
   degree-2 不是 junction，只是链上的点

4. segment 是 node 到 node 的 maximal chain
   walk 在 degree-2 只走“不是 reverse 的那条唯一边”

5. face 的 successor 只在 node 上调用
   顺序是 turn_right → straight → turn_left
   选择满足 edge_present 且 left_pixel_at == region 的方向

6. ring 是没有任何 node 的闭合边界
```

## 为什么我还是失败

我实现的是“每个单位 half-edge 都调用 successor”，把 degree-2 也当 junction 处理；
结果 face 在普通边界上被切碎：

```text
1200 objects
3792 paths
青色乱线
```

正确做法必须是 **segment graph**：

```text
corner edge_mask
→ nodes(degree>=3)
→ maximal segments(node→node)
→ at node successor
→ face contours
→ shared segment geometry
```

下一步不再上整图，先做 4×4 单测：

```text
两色 2x2
单区域 4x4
带 hole
对角接触
断言 edge 数、segment 数、face 数、shared 坐标
```

## Segment graph 核心（已通过单测）

新增独立模块 `mosaic_graph.rs`：

```text
corner edge_mask
→ degree>=3 node
→ node→node maximal segment
→ node successor（right/straight/left）
→ face contours
```

单测：

```text
single_region_has_a_closed_positive_contour
vertical_split_has_two_regions
hole_has_outer_and_inner_region
diagonal_split_8x8_has_closed_faces
checkerboard_8x8_faces_are_closed
```

6 passed（含原有 vectorize 测试）。

关键修正：一个 face 有 outer + 多个 holes，测试必须逐 contour 验证闭合，
不能把 outer 和 holes 拼成一个点列，否则会误报“face 不闭合”。
当前只做拓扑核心，尚未接生产 vectorizer。

生产接入现状（实验模式）：

```text
64×64 三色块：4 objects / 7 paths，正确
scarf：1200 objects / 3033 paths
青色乱线消失（good_min_area 30 / merge_diff 30）
黑底仍有细黑缝
```

8×8 对角/棋盘几何测试已通过；之前“face 不闭合”是测试把 outer+holes
拼在一起导致的误报，不是 graph 错。

已补 `(region, island)` 分组（对应 VT 的 Face key），并接上
shared segment fit once：

```text
每条 node→node segment 只平滑/RDP 一次
两个 face 引用同一几何，一侧反向
```

scarf 输出：

```text
objects 2029
paths   2084
```

误判 holes 已消除；黑底仍有少量暗线。

已加 layered underlay：solid silhouette 先铺底，再画带 holes 的细节层。
黑底测试背景色缝消失；对象数翻倍（underlay + detail），后续可只对带 holes 的
face 生成 underlay。

cubic shared fit 尝试失败，未合并：

```text
盲目 Catmull-Rom → 矩形直角被磨圆
去掉 pre-smooth → 64×64 直接 0 objects
```

原因：当前 contour 点和 segment curve 序列不是同一套，曲线组装会跳变。
下一步必须先统一 contour/curve 数据结构，再做 corner-aware cubic。

## 原生 half-edge 尝试结果（未合并）

试过两版：

```text
第一版 unit half-edge：1200 objects / 1214 paths，白线仍在
第二版 模块化 half-edge：1200 objects / 3792 paths，青色乱线
```

第二版失败在 face 走向/边界闭合：successor 选择和 border half-edge 不完整，
同一 label 被切成大量错误 loops。已全部撤出，`ude-vectorize` 当前没有
可用的 mosaic 模式。

## 原生实现清单

```text
[ ] dense LabelMap + OUTSIDE
[ ] 像素角点 unit boundary half-edge
[x] left-region successor 追 face(单测)
[ ] 每个 face 的 outer + holes
[ ] 全局晶格顶点平滑（两侧共享坐标）
[ ] 颜色相近邻接 region 完整 union-find 合并
[x] degree>=3 junction / maximal chain
[ ] 近白抗锯齿 region 完全归并
[ ] 黑色背景零透缝
[ ] 相邻 face 共享边坐标逐点相等测试
```

在清单完成前：

```text
不使用 stacked 冒充无缝
不使用 bleed/同色 stroke 补缝
不把 pixel loop 叫 mosaic
```
