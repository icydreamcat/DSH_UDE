# 矢量化功能清单（按 VT 分层）

> 规则：一次只做一个功能，过验收才进下一个。
> 不再把 F1-F8 混在一起修改。
>
> **当前基线（2026-11-12）**：默认原图分辨率；`--preset lineart` /
> `--preset sketch`；线条层全原图提取；输出 `.udep` 三层（无 children）
> 和 PSD 三层。F1-F8 表保留为历史验收链，当前状态见文末。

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
| L1 | ClusterTree（parent/children/level/cut） | `frontend/color_cluster.rs` | PASS | parent/children/cut；深度优化 O(nodes) |
| L2 | LayerMask hierarchy（offset/parent） | `ir/region.rs` | PASS | cut 0/1000 层数/覆盖测试 |
| L3 | TreeLabelMap（labels/colors/provenance） | `mosaic.rs` | PASS | 每像素 labels/colors/provenance |
| L4/L5 | Graph/Face 用 TreeLabelMap 接入 | `mosaic/graph.rs` | PASS | 4×2 两色 graph/faces 测试 |
| L6 | FittedSegment cache | `mosaic/fit.rs` | PASS | endpoints pinned、reverse exact、closed ring 保留；已接生产 |
| F2 | Segmentation bottom-to-top | `ir/region.rs` | PASS | 面积排序 + flatten；scarf 244 layers，coverage 100% |
| F3 | LabelMap flatten + merge_similar | `mosaic.rs` | PASS | flatten/union-find 单测；黑底 underlay 无透缝 |
| F4 | BoundaryGraph | `mosaic/graph.rs` | PASS | node/segment/ring；8×8 棋盘/对角 |
| F5 | Face assembly | `mosaic/face.rs` | PASS | `(region,island)`；contour 闭合 |
| F6 | Segment fit | `mosaic/fit.rs` | PASS | 端点 pinned/cubic/nonzero；VT 精确 spline 未逐位复刻 |
| F7 | SVG compose | `mosaic/compose.rs` | PASS | cubic + nonzero 测试；嵌套/scarf 正常 |
| F8 | UDE 扩展：gradient / line detail | 无（VT 只有 solid） | PARTIAL | 组件级连续色场已验；线层待整合 |

## 层级接入状态

```text
生产 --frontend hierarchical：旧 hierarchical 聚类
L1-L7 数据层：保留、单测通过
L1-L7 整链接生产：已回退（area absorb 牺牲细节）
```

当前生产不依赖 L1-L7 的 cut/area absorb。
矢量输出重点是：原图分辨率 + preset + 线层 + v4 三层导出，
不是继续追 VT 的层级树。

closed ring bug：L6 的开放 RDP 会把首尾同点的 ring 压成 1 点；已修。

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

F1a / F1b / F2 已 PASS。F1b 已通过 `--frontend hierarchical` 接主流程：
scarf 241 layers，coverage 100%，objects 从 2500+ 降到 482。

F1/F2/F3 已过，可以进 F4/F5 复验。

## P0 预处理

```text
bilateral：失败，暗边/halo，默认关闭
guided：A/B +0.32 dB，视觉更干净，已设为默认
```

## P1-P3 A/B

```text
P1 关 merge：25.73，退步 → merge 保留
P2 boundary lines：25.93，略升 → 可选
P3 关 underlay：25.57，退步 → underlay 保留
```

P1 gradient-aware merge：
  合并判据是平面残差，不是均值色差；单测通过
  A/B 25.66 < baseline 26.09，退步
  → `--gradient-merge` 实验，默认关闭

P2 boundary chain：
  全 face 描边：失败（填色书）
  强色差 segment + endpoint 链合并：PSNR 25.67 < baseline
  → `--boundary-chains` 实验，默认关闭

P3：
  underlay coverage 已验证（关掉明显退步）
  supersampling 仍未实现；SVG 用 geometricPrecision

线层：
  原图（平滑前）→ local contrast mask → skeleton → EDT
  → junction 端点链合并 → width profile → 可变宽 outline cubic
  → <g id="lines">

  召回补完后精度不足：色块边界被当线，出现虚线噪声
  线谷判据：0 线 + 650 崩溃，已回退

  最终判据：
    中心比两侧都暗
    且两侧颜色相似（side_diff <= 42）
    → 线；色块台阶因两侧颜色不同被排除

  结果：53 条线，但脸部阴影也中招
  说明判据本质仍是颜色容差，不是原图线稿
  Hessian/black-hat 实验：0 线或崩溃，已回退
  → 默认关闭，`--line-layer` 仅实验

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

## 逐层 A/B

见 [vectorize-ab.md](vectorize-ab.md)。整链 L1-L7 替换 PSNR 26.24→23.38，已拒绝；
edges 单独验收。

## UDE 三层导出的前置

严格三层 + 多色需要 PathSpec v4（逐 subpath paint），
当前 242 子 path 只是过渡。全局同步清单见
[vector-data-v2.md](vector-data-v2.md)。

## UDE 三层导出

```text
--ude-out
background / subject / lines 三个 Group
PathSpec points/curves/holes/fill_rule/width_profile
```

v4 严格三层：3 个顶层 PathSpec，无 children；
红线稿 231/443/1999 subpaths，约 3.5 MB。
动态精度：全局预算 + 像素误差 RDP，非固定点数；
`--ude-point-budget` 可配，默认 120000。GPU 多 subpath paint 测试通过。
当前 core 校验 schema=4 layers=3 children=0。
UDE project_checkout + Vulkan render 已实际验证三层。
PSD 导出：3 层 / 3.2MB；PIL 解析层名/bbox 正确。

## 多图回归

```text
line-black  preset lineart  很好
line-pony   浅线稿，palette4 丢失 → preset sketch 恢复
color-sea/book/photo  彩色图形正常
line-soft    skeleton 闭环修复后正常：88 objects / 548 lines
```

SVG 增加白色背景 rect，避免透明背景查看器显示黑底。

## 线稿预设

```text
--preset lineart
palette 4 / good 300 / merge 100 / guided 8,400
line layer on
红线稿 562 objects + 854 lines；头发平滑，脸部五官保留
```

## 全分辨率

```text
默认不再缩到 768/900
红线稿 1672×2508 全尺寸分割
硬边缘、白色排线、脸部细节保住
```

## 色块空洞/杂色修复

```text
max_objects 截断：丢弃 label 用 BFS 回填最近保留区域
--palette-colors N：k-means 量化
红线稿：2254 → 476 objects；PSNR 17.18 → 16.97（视觉更干净）
```

## 测试清单（43 passed）

```text
cargo test --offline -p ude-vectorize
43 passed
```

覆盖：聚类/cut/label map、graph/faces/closed ring、
线层三组/可变宽 outline、v4 PathSpec、.udep round-trip。
PSD writer 测试在 ude-encode（9 passed）。

## 当前稳定基线

```text
原图（默认不缩放）
→ guided + 可选 palette
→ hierarchical / regions
→ mosaic graph/faces
→ cubic + nonzero
→ background/subject/lines 三层

红线稿 1672×2508:
  objects 560
  strokes 2000
  .udep  约 1.1 MB

scarf 650×500:
  objects 452
  strokes 53
  coverage 325000/325000
```

## F1-F8 状态

```text
F1a/F1b/F2/F3/F4/F5/F6/F7  PASS
F8                         PARTIAL（gradient/线层仍有质量项）
G1 geometric primitive fit PASS（lineart/color；outer、line outline、小图形椭圆先验）
```

残余：色块边缘像素台阶、复杂头发线密度、SVG importer 未确认。
VT 的精确 spline 未逐位复刻，但不再作为当前主线。
