# 矢量化功能清单（按 VT 分层）

> 规则：一次只做一个功能，过验收才进下一个。
> 不再把 F1-F8 混在一起修改。

## 状态图例

```text
TODO      未开始
ACTIVE    当前唯一在做的功能
PASS      已通过验收
PARTIAL   有实现，但未过验收
BLOCKED   被前置功能阻塞
REJECTED  已证明错误，不要再做
```

## 功能队列

| ID | 功能 | VT 对应 | 状态 | 验收 |
|---|---|---|---|---|
| F1a | Layered masks + topmost flatten | `ir/region.rs` | PASS | scarf coverage 325000/325000，uncovered 0 |
| F1b | Hierarchical color clustering | `frontend/color_cluster.rs` | PASS | 3 单测；scarf 243 clusters，coverage 100% |
| F2 | Segmentation bottom-to-top | `ir/region.rs` | PASS | 面积排序 + flatten；scarf 244 layers，coverage 100% |
| F3 | LabelMap flatten + merge_similar | `mosaic.rs` | PASS | flatten/union-find 单测；黑底 underlay 无透缝 |
| F4 | BoundaryGraph | `mosaic/graph.rs` | PASS | node/segment/ring；8×8 棋盘/对角 |
| F5 | Face assembly | `mosaic/face.rs` | PASS | `(region,island)`；contour 闭合 |
| F6 | Segment fit | `mosaic/fit.rs` | PARTIAL | 端点 pinned 测试过；contour cubic；VT spline 未做 |
| F7 | SVG compose | `mosaic/compose.rs` | PARTIAL | SVG cubic 输出测试过；nonzero 未切 |
| F8 | UDE 扩展：gradient / line detail | 无（VT 只有 solid） | PARTIAL | gradient/stroke 单测过；视觉未验收 |

## F1 当前定义

```text
输入：image
输出：LayeredSegmentation
  layers: solid masks，no holes
  paint: solid color
  bottom-to-top
  flatten(): topmost LabelMap
```

验收：

```text
[x] 64×64 三色块：layers 覆盖完整（单测）
[x] 64×64 嵌套：中心色正确（单测）
[x] scarf：topmost LabelMap 与原图色块一致（coverage 100%）
[x] 黑底渲染无背景缝（underlay）
[x] 层数/面积/覆盖率可查：layers=1706，coverage=325000，uncovered=0
```

已新增独立 `layers.rs`：

```text
Layer { label, color, solid mask, bbox, area }
LayeredSegmentation { layers bottom-to-top }
flatten() -> topmost LabelMap
coverage()
```

单测 2 个；总计 8 passed。

F1a / F1b / F2 已 PASS。F2 用 `LayeredSegmentation::from_layers` 统一层序，
`merge_similar` 后 scarf 244 layers，flatten coverage 100%。

F1/F2/F3 已过，可以进 F4/F5 复验。

## 做错清单（不要再犯）

| 错误 | 后果 | 处理 |
|---|---|---|
| 手绘坐标/模型画线 | 凭印象，不可控 | 已删 |
| unit half-edge 每个顶点调 successor | 3792 paths/青线 | 撤，改 segment graph |
| pixel-loop 伪 Mosaic | 2529 objects/白块 | 撤 |
| hole-only underlay | 衣服大面积崩溃 | 撤，全量 underlay |
| 盲目 Catmull-Rom | 直角磨圆/0 objects | 撤，corner-aware 且从最终 contour 生成 |
| 逐 segment curve 直接拼 contour | 端点跳变 | 撤 |
| 用 bleed/同色 stroke 补缝 | 遮问题 | 禁止 |
| 同时改颜色/缝/线描 | 无法定位 | 按本清单串行 |

## 测试清单（18 passed）

```text
F1a layers/flatten          2
F1b hierarchical clusters   3
F2 layer order              1
F3 flatten/merge            2
F4/F5 graph/faces           6
F6 endpoint pinned          1
F7 SVG cubic                1
F8 gradient/stroke          2
```

## 当前稳定基线

```text
mosaic + underlay + absorb-thin + contour cubic
objects 约 2500
tests 6 passed
```

## 下一步

只有 F1：

```text
1. 独立 layers 模块
2. 64×64 测试
3. scarf 覆盖检查
4. PASS 后进 F2
```
