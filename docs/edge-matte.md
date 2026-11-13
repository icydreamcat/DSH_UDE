# Edge / Matte 边界基座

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


> 定位：**引擎能力，不是 vectorize 私有功能**。  
> 所有需要“边界”的工具消费同一套连续边缘/alpha，而不是各写一套像素规则。

## 为什么

当前问题不是某个阈值不对，而是边界表示不统一：

```text
矢量化：label → 像素边 → 拟合
抠图：mask → 硬边/羽化
AI 设计：selection → bbox/硬 mask
图形优化：path → 重新贴边
```

每个工具各自决定“边在哪”，结果互相不一致。

## 统一表示

```text
EdgeField   0..1 连续边缘概率
AlphaMatte  0..1 软 alpha + confidence
Boundary    亚像素等值线 + 共享 segment
```

## Crate

```text
engine/crates/ude-matte
```

当前 API：

```rust
EdgeField::from_image(&RgbaImage) -> EdgeField

alpha_from_trimap(
    &RgbaImage,
    &[TrimapValue],   // Background / Foreground / Unknown
    MatteOptions,
) -> AlphaMatte
```

`AlphaMatte` 带 `confidence`；低置信度不能当硬几何边界。

S1/S2 最小对象：

```rust
Selection {
    id, alpha: AlphaPlane, confidence,
    vector: Option<VectorBoundary>,
    provenance, revision,
}

MatteService::select(...) -> Selection
MatteService::refine(&Selection, RefineSpec) -> Selection
```

`refine` 会递增 revision 并清空 `vector` 缓存。

## 消费者

| 消费者 | 用法 |
|---|---|
| `ude-vectorize` | 边界带 matte → 0.5 iso-contour → 图元拟合 |
| 抠图 / mask | 直接输出 alpha；mask feather 来自同一场 |
| AI 设计操作 | 选区/替换/擦除/生成填充共用 alpha 边界 |
| 图形优化 | 已有 path 贴回 alpha 等值线 |
| 合成 | 边缘去污/羽化/半透明一致 |

## 最小共享边界循环

```text
alpha
→ iso_segments
→ SharedSegment（每条只存一次）
→ BoundaryLoop（只存 segment 引用，forward/backward）
→ SVG
```

`BoundaryGraph` 当前字段：

```text
segments          共享 segment
loops             segment 引用环
dropped_segments  未进入任何 loop 的碎片
```

`color-sea3` example：

```text
raw/ shared segments 6749
refs 1516
loops 18
dropped 5233
```

干净 fixture：

```text
圆            1 loop，dropped 0
环            2 loops（外/内），dropped 0
细长矩形      1 loop，宽度误差 <1.2px
凹形 C        1 loop，dropped 0
```

说明：共享 graph 的拓扑在干净 alpha 上成立。
真实 color-sea3 的 dropped 5233 来自 trimap/alpha 噪声，不是 graph 本身。

## Adobe 式 trimap：selection → 窄 unknown 带

新增：

```rust
trimap_from_mask(&[bool], width, height, band) -> Vec<TrimapValue>
```

```text
erode(selection)       → foreground
dilate(selection) 外   → background
中间 band              → unknown
```

不是大块 F seed，而是围绕初始 selection 边界的窄带。

`color-photo` 用粗初始 selection（未手工精修）+ band 8：

```text
raw/shared segments 6448
refs                6432
loops               55
dropped             16
mean confidence     0.988
```

叠加图：轮廓贴住人物剪影，不再跟着 seed 多边形。

## 多区域划分验收台

新增 `examples/partition_validation`：

```text
checkerboard / concentric rings / four blocks / 2px thin gap
每个 region 单独建 alpha → BoundaryGraph
统计 loops / dropped / 到真实 label 边界的距离
```

首轮：

```text
checker   loops 28  dropped 224
rings     loops 26  dropped 10
blocks    loops 4   dropped 127
thin_gap  loops 4   dropped 0
```

结构发现：

```text
image-border 边界是开放链
之前只保留闭合 loop → loops=0
现已保留 BoundaryLoop.closed=false
```

注意：这些 fixture 的 contour 点本来就在像素边界上，Chamfer=0
不代表几何质量；真正要看的是 dropped、共享边和 coverage。
共享 edge graph 已接入 `region_graph`，但视觉验收发现 face 仍不完整：

```text
checker  140 segments / 37 faces（应 64 个方块）
rings     29 / 14
blocks     8 / 4
thin       6 / 3
over_referenced = 0
```

checker 渲染出现：

```text
缺块
灰/粉叠色
贴图像边界的 face 缺失
```

所以 R2 只能记 **PARTIAL**：
segment 共享成立，face 闭合/边界 face 还没补齐。
`region_graph` 仍是点段，尚未接 PathFunction。

### 像素采样矢量化作为降噪中台

思路：先让 `ude-vectorize` 做**激进像素采样**，得到干净区域图，
再喂给分区/函数拟合；它不是最终输出，而是 mid-level 表示。

安洁莉娜图参数：

```text
tolerance 30
min_area 120
merge_diff 40
palette_colors 8
smooth guided, sigma 20
```

输出：

```text
objects=76 paths=76 regions=299
coverage=1048576 uncovered=0
```

![pixelvector](<workspace>/output/reference-analysis/observation-benchmark/pixelvector-clean.png)

双对照差分（原图 vs 矢量采样）：

```text
mean diff 5.06 / 255
高差异 tile 326 / 4096
```

高差异主要在边缘带，不是大面积色彩泄露；
可作为 detail mask，只在丢失区回补。

再把干净图喂给 `all_regions`（k=8, min_area=24）：

```text
faces 88
segments 242
```

但视觉对照发现：

```text
直接采样：干净
再过 all_regions：出现黑边和区域泄露
两者 mean diff 8.9 / 255
```

![compare](<workspace>/output/reference-analysis/observation-benchmark/pixelvector-vs-regions.png)

更正结论：

```text
干净的是像素采样矢量化本身
all_regions 的二次全局 k-means 会破坏干净输入
不能把干净栅格再喂回全局量化
```

正确接法：

```text
ude-vectorize 的 region graph
→ 直接做 detail mask / 区域合并 / 函数拟合
不再经过 all_regions 的全局 k-means
```

## 细节回补（保留干净底图）

底图：`pixelvector-clean.png`（最干净版本，保留）。
细节层：同图低容差矢量化。

```text
tolerance 6, min_area 8, merge_diff 10
palette 12, smooth sigma 4
objects 377 / regions 817
```

detail mask：原图 vs 底图的高差异 tile。

mask 内合成细节层：

| 版本 | 全图 mean diff | mask 内 mean diff |
|---|---:|---:|
| 干净底图 | 5.06 | 27.68 |
| 回补 | 4.62 | 22.26 |
| 精细层单独 | 3.80 | 22.26 |

结论：

```text
细节回补有效，mask 内误差下降
但精细层会带粗糙/碎片
底图仍保留为最好版本
细节层暂不并入正式输出
```

下一步只需优化：

```text
detail mask 收紧到“直线/曲线细节”
而不是整条边界带
```

## 安洁莉娜图：色彩清理实验

输入 `color-photo.png`，边缘保持双边滤波：

```text
radius 2
sigma_space 2
sigma_color 22
```

对照（同一 all_regions，k=10，min_area=24）：

| 版本 | faces | segments | merged |
|---|---:|---:|---:|
| 原图 | 195 | 552 | 5353 |
| 清理 | 145 | 399 | 3597 |

视觉：

```text
散点/色彩泄露明显减少
但眼睛/描边仍有黑区
这些是真实暗部，不是散点泄露
```

结论：

```text
输入清理是有效的预处理
但不能消除真实暗部/结构
清理后仍需局部颜色区域模型
```

## 更准确的根因：交界混合像素

放大看，黑区不是真实黑色物体，而是分辨率压缩/缩放后
在色块交界产生的混合像素：

```text
A 色 + B 色 + 压缩 ringing
→ 低亮/低饱和混合色
→ 被硬 label 当成独立颜色
→ 再被全局 palette 吸到黑色/邻区
→ 色彩泄露继续扩散
```

所以：

```text
黑区、色彩泄露、边缘毛躁
是同一个问题的不同表现
根因是 boundary pixel 被当成纯色区域像素
```

正确模型：

```text
core pixels（腐蚀后的区域内部）→ 估计区域颜色
boundary band（混合像素）→ unknown，不参与硬分类
interface curve → 用两侧 core 的 coverage 交叉验证
```

不是：

```text
全图像素一视同仁 → 全局 palette
```

双边滤波只是压症状；必须把 boundary band 从区域颜色估计中排除。

### core / boundary 分离实验

```text
梯度 > 14 → band（膨胀 2）
其余 → core
core 88.6%，band 11.4%
```

band 只用 5×5 中值填充，core 不动：

```text
结果：黑色描边被中值扩散进头发
黑带更严重
faces 171 / segments 496
```

结论：

```text
core/band 分离方向成立
但“band 单侧中值填充”失败
band 里包含真实暗部，不能用一个中值替代
必须用两侧区域颜色模型 + coverage，不是图像修补
```

标记 NEGATIVE。

### 局部 blur + unsharp 实验

只在梯度 band 内做：

```text
GaussianBlur sigma 1.0
unsharp amount 0.7
band mask 羽化
core 不动
```

结果：

```text
faces 195 → 251
segments 552 → 730
黑区更严重
```

原因：

```text
锐化把压缩黑边/ringing 一起放大
不是连续色调照片的反锐化场景
```

标记 NEGATIVE：局部 unsharp 不适用于这类硬边/压缩线稿。

### 2× 超分 + 降噪 + 局部 unsharp

流程：

```text
Lanczos 2×
→ 低梯度区中值降噪
→ 高梯度难区窄带 unsharp（band 2.0%）
→ all_regions k=10, min_area=96
```

结果：

```text
faces 124
segments 217
视觉：大面积头发被并成黑色
```

结论：

```text
SR 让边界更平滑，但解决不了区域颜色归并
全局 palette 在 2× 图上仍错误合并
SR 不能替代 region colour model
```

标记 NEGATIVE / PARTIAL。

### 直接对 2× 图全局 unsharp

```text
UnsharpMask radius 2.0
amount 120%
threshold 2
```

结果：

```text
局部脸更清楚
全图 faces 124 → 198
头发仍被并成黑色
```

结论：

```text
锐化改善观感，不改善区域颜色归并
反而增加碎片
```

标记 NEGATIVE。

![clean](<workspace>/output/reference-analysis/observation-benchmark/clean-regions.png)

## 同等复杂度组合图：纯色 vs 散点失真

同一张 6 区域组合图（背景/矩形/圆/三角/细条/小圆盘），
只改变渲染失真：

```text
pure：纯色
speckle：30% 像素色度噪声 + 4% 盐椒 + 0.4px blur
```

两套算法：

```text
A 全局 k-means (k=6)
B 中值滤波 → 8×8 超像素 → 邻接颜色合并 → 小分量合并
```

数字：

| 图 | 算法 | 区域数 | 色彩泄露率 |
|---|---|---:|---:|
| pure | global | 4 | 0.000 |
| pure | local | 8 | 0.001 |
| speckle | global | 6 | 0.095 |
| speckle | local | 10 | 0.007 |

视觉：

```text
pure global：把蓝圆/绿三角并成同色（6→4）
speckle global：小圆盘/细条被邻区吞并，泄露明显
local：区域保留，但过分割
```

![compare](<workspace>/output/reference-analysis/observation-benchmark/combo-compare.png)

结论：

```text
散点失真下，全局 palette 的色彩泄露是结构性的
局部超像素/RAG 能显著降低泄露
但当前 local 仍是固定阈值、会过分割，不是最终模型
```

## 局部色域 vs 全局量化实验

合成 128×128：

```text
A 大红块 x<48
B 小红条 48<=x<72   (只比 A 深一点)
C 大蓝块 x>=72
```

全局 2 色 palette：

```text
A、B 都被分到 label 0
B 被 A 吞掉
边界落在 B/C 之间
```

局部分割（4 邻接 + 颜色距离 <= 8）：

```text
A label 0
B label 1
C label 2
B 保留
```

图像：

```text
local-source.png
local-global.png
local-local.png
```

结论：

```text
全局量化会把“小色差区域”并进大色差邻居
局部决策能保留
```

限制：这个局部实验用的是固定距离阈值 8，
只能证明问题存在和方向可行，**不是尺度自适应 RAG**。
R6 记 PARTIAL。

## 全图所有区域实验

`all_regions`：整图 k-means → LabelMap → shared graph → 所有 face。

```text
color-photo k=10
  2551 faces / 12340 segments
  视觉：面部/身体区域错位、边缘毛躁

lineart k=4
  47384 faces / 192838 segments
  视觉：接近线稿，但严重过分割
```

全图 face 接 `fit_pen` 后：

```text
faces 仍为 2551
视觉比 raw segment 平滑
但区域块状、孔洞/错位仍在
```

结论：

```text
函数拟合只能平滑单个 face
不能消除拓扑碎片
必须同时有：
  曲线容差（<=0.5px）
  拓扑容差（最小面积/edge support）
```

EdgeChain 实验（degree-2 节点合并）：

```text
color-photo k=10
segments 12,340
chains   12,340
```

没有减少。原因：region_graph 只在 degree>=3 建 node，
Segment 已经是 maximal，degree-2 合并是空操作。
毛边不在 chain 层，在 face 级重复拟合。

共享 edge 已函数化：

```text
Segment.function: Option<PathFunction>
fit_graph_edges(&mut Graph, tol)
```

- 每条 segment 只 fit 一次
- 开放边用 fit_pen_open，不补 closing 段
- face 只引用 segment，不重复拟合

全图函数化后 faces 仍 2551：
剩下的是拓扑合并，不是曲线拟合。

尝试把 Segment.function 直接组装进 face fill：
视觉失败，出现大片黑色区域/穿线。
第二次修正 contour M/Z 后仍有黑色三角/斜带。
说明 face contour 的 SegRef 顺序/方向还没对齐。
该接法已回退，不作为成果。

同时确认：组装错误之外，原分割的噪点仍然存在。
噪点来自 region/topology，不是 face 渲染。

## FaceLoop 拓扑层

新增：

```text
FaceLoop { edges, closed }
Face::loops(graph)
face_loop_paths(graph, face)
contour_is_closed(graph, contour)
```

- 闭合 loop 只从 Segment.function 组装
- 开放 border loop 不再用 Z 硬闭合
- face 组装不做任何 fit

验收结果：

```text
1. FaceLoop/闭合检查：通过（10 tests）
2. shared-edge face fill：仍失败
   大片黑区，loop 方向/孔洞未完全正确
```

单段闭合修正：

```text
孔的边界可能是一个 Segment（start=None）
但 points 首尾相同
→ contour_is_closed 必须按 points 判断，不能按段数
```

修正后：

```text
blocks  4 faces / 4 loops，全闭合
rings  14 faces / 19 loops，全闭合
color-photo 193 faces
```

face fill 已改为：

```text
Segment.function → face_loop_paths → 每 face 一个 evenodd path
不再 per-face fit
```

1–2 gate 通过；剩余边缘粗糙属于 coverage 拟合（未做）。

## Tube fit（死区最小二乘）

新增：

```rust
fit_pen_tube(points, tolerance, epsilon)
fit_pen_tube_open(points, tolerance, epsilon)
```

目标：

```text
管内：dist <= epsilon → weight 0
管外：才计入最小二乘
每段迭代重加权 6 次
```

性质：

```text
不是强制穿过每个像素中心
管内不惩罚，曲线可选择更平滑的解
epsilon 由调用方给（后续接 confidence/edge）
```

测试：

```text
64 点圆 + 交替 0.35px 噪声
epsilon 0.6 → max_error <= 1.5
通过
```

默认 `fit_pen` 未改；tube 仍是独立 API。

接入 shared edge（局部 epsilon = 尺度空间残差）实测：

```text
边缘更顺
但躯干出现黑色缺口
cubic 自交 / evenodd 反转
```

结论：tube 方向成立，但缺 coverage/自交约束；当前不能接默认。
F5 记 PARTIAL，负结果保留。

加入 `PathFunction::is_self_intersecting()` + 单段自交回退后：

```text
躯干黑带仍在
faces 193 → 194
```

说明黑带不是单段 cubic 自交，而是跨 edge 的 face loop/孔洞问题。
tube edge 仍不接默认。

进一步实验：closed segment 禁用 tube（孔洞/边界保持点拟合），
只让开放 edge 走 tube：

```text
躯干黑带明显缩小
但仍有残留黑区
```

说明 closed 孔洞是主要原因之一，不是全部；
开放 edge 仍可能跨 loop 自交。tube 仍为实验，不接默认。

隔离实验（同图、同 k=10、同 min_area=24）：

```text
左：fit_graph_edges（点拟合）
右：fit_graph_edges_tube（closed 禁 tube）
```

结果：两边都有黑区，位置/形状不同。
→ 黑区不是 tube 独有，标记 NON-TUBE-SPECIFIC；
后续不再用 tube 假设解释全部黑区。
真正原因更可能在 region label / face hole / 绘制顺序。

## 输入色彩泄露（已确认）

原图不是纯色块：渲染/压缩把单个色块变成复杂颜色散点。
全局 k-means 把这些散点吸到黑色/邻区，造成黑色区域与色彩泄露。

证据：

```text
同一 k=10 / min_area
点拟合和 tube 都有黑区
→ 与曲线拟合无关
```

结论：

```text
黑区不是 face hole
是 region colour model 错误
```

正确模型必须是：

```text
局部颜色分布（均值 + 方差/主色）
+ 空间连通/边界支持
```

不是：

```text
全局 palette 最近颜色
```

在修 region colour model 前，不再查 face hole / tube 黑区。

## Coverage 双边交叉验证实验

新增：

```text
PathFunction::coverage_soft(width,height,samples)
PathFunction::coverage_error_soft(alpha,samples)
```

不是只看边界的 iso 点，而是统计曲线覆盖每个像素的面积，
前景和背景像素都参与误差。

64×64 圆，半径 20：

| 候选 | 段数 | 中心 coverage | soft 1x | soft 4x |
|---|---:|---:|---:|---:|
| point fit | 25 | 0.01807 | 0.01001 | 0.01172 |
| tube fit | 25 | 0.01880 | 0.01099 | 0.01149 |
| smooth fit | 17 | 0.00684 | 0.00000 | 0.00674 |

视觉：

```text
point fit：多边形
smooth fit：圆滑
```

结论：

```text
双边 coverage 能选中更平滑且覆盖更准的候选
但 smooth 候选用了固定 sigma=2
这只是评价函数有效，不是可推广的拟合器
```

F6 记 PARTIAL：metric 成立，coverage optimizer 未做。

### coverage 仿射拟合实验

以点拟合为初始，只优化全局尺度+平移，目标为 soft4 双边 coverage：

```text
scale 0.985
dx 0.00 / dy 0.00
soft4 0.01172 → 0.00722
```

对比：

| 候选 | soft4 |
|---|---:|
| point | 0.01172 |
| coverage-affine | 0.00722 |
| smooth（固定 sigma） | 0.00674 |

结论：

```text
coverage 目标确实能改善边界
但只优化仿射参数，形状仍是折线
需要优化控制点/手柄，而不是只缩放
```

记 PARTIAL：评价函数成立，控制点优化未做。

真实全 edge 上复核：全局仿射是负优化。

```text
一个 scale/dx/dy 同时移动所有边
→ 某些边变好
→ 另一些边必然变差
```

结论：

```text
全局仿射不能用于真实边界
F7 从 PARTIAL 降为 NEGATIVE（全局参数版本）
```

正确形式必须是：

```text
每条 shared edge 独立控制点
局部 band 内 coverage
端点/切向固定
不允许全局 transform
```

## 分辨率采样：内存修复后 2×/4× 可跑

原 bug：`LayeredSegmentation::build` 为每个 component 分配全图 bool mask。
43,898 组件 × 4M 像素 = 不可能。
修复：stacked/regions 路径不再构建全图 layer masks。

同一张图，Lanczos 上采样后走 regions/stacked/no-smooth：

```text
1.5× (1536²)：objects 4552 / regions 4000
2×   (2048²)：objects 728  / regions 1445
4×   (4096²)：objects 806  / regions 3027
coverage 全图
```

![compare](<workspace>/output/reference-analysis/observation-benchmark/rawsample-resolution-compare.png)

结论：

```text
2× 采样干净可用
4× 噪点/碎片明显增多
原因：放大后的高频/插值噪声被当成颜色区域
```

F13 记 PARTIAL：内存问题解决；4× 需采样前滤波或分辨率自适应。

## EdgeField 局部回拟合（单色域验证）

不再用 outer 折线点拟合，改为：

```text
outer 只定位 interface + 法向
沿法向 ±2px 搜索原图 EdgeField
亚像素最大值点
fit_pen 闭合成函数
```

最大非背景色域（region-0001）：

```text
outer points 83
fitted nodes 74
fitted segments 74
mean edge response 0.928
```

![fit](<workspace>/output/reference-analysis/observation-benchmark/edgefield-fit-crop.png)

```text
红：outer 折线
绿：EdgeField 回拟合
```

结果：

```text
绿线整体更贴原图暗边，尾部更平滑
但局部法向搜索会跳到邻近边，出现尖点
```

结论：

```text
数据源从折线点换成原图 EdgeField，方向成立
下一步需要：
  法向候选约束
  端点/切向连续
  相邻色域共享 interface
```

F12 记 PARTIAL。

### 低分辨率定位 + 4× EdgeField 细化

区域仍来自 1× JSON，只把坐标映射到 4× 原图：

```text
scale 4
outer points 83
fitted segments 74
mean edge response 0.928 → 0.959
```

![4x](<workspace>/output/reference-analysis/observation-benchmark/edgefield-fit-4x.png)

结论：

```text
颜色区域在 1×/2× 确定
几何边界在 4× EdgeField 细化
比 4× 重新分色干净
```

F12 仍 PARTIAL：单色域、无法向候选约束。

### 4× EdgeField 平滑尝试

新增 `EdgeField::smoothed(sigma)`，在 4× 上测试：

```text
sigma 0：mean response 0.959，凹口不贴
sigma 2：mean response 0.905，凹口仍不贴
sigma 4：mean response 0.806，边缘变钝
```

结论：

```text
平滑能压高频噪点
但凹口错配不是噪声主因
是法向搜索选到了错误的边/邻边
```

需要：

```text
多候选边 + 连续性约束
不是继续加 sigma
```

F14 记 PARTIAL。

## 双边竞争 gap 填充

替换单边最近填充：

```text
gap 连通块
收集两侧 claim
claims >= 2 → 多源 BFS 对撞
claims == 1 → 不填，保持 unknown
```

4× palette256 bleed0：

```text
objects 1034 → 1031
coverage 全图
```

![competition](<workspace>/output/reference-analysis/observation-benchmark/competition-compare.png)

左：bleed0 单边  
右：双边竞争

结论：

```text
缝隙不再靠单边覆盖
单侧 gap 不会擅自侵入
```

F23 记 PARTIAL：填充逻辑成立；SVG 抗锯齿缝隙仍需共享 edge。

### 真实色域双边样条

用 vectorize JSON 的 `region-0001` outer 建 mask，
在 256² 上做双边 coverage + 曲率优化。

12 控制点：

```text
soft 0.061996 → 0.019077
但路径抄近路，穿过区域内部
```

24 控制点：

```text
soft 0.026466 → 0.006889
curvature 13.161 → 10.278
```

![region](<workspace>/output/reference-analysis/observation-benchmark/two-sided-region24.png)

结果：

```text
24 点能贴住真实头发区域
12 点自由度不够，会塌缩/抄近路
```

结论：

```text
双边样条能接真实色域
控制点数要随区域复杂度增加
```

F29 记 PARTIAL（单区域通过，未全色域/共享边）。

### 历史：固定点预算已失败过

`trace_curve_fit`（v0.8.150）：

```text
递归 worst-point split + maxSegments
1126 段短 cubic
切线不连续
视觉像折线
```

v0.8.151 撤销，记录在 `rejected.md`。

当前 N=12/24 是同类错误：
把数值离散预算当成模型参数。
双边 coverage 目标本身没有 N；
N 必须由积分误差自适应产生。

### 导入旧骨架，去掉 max_segments

从 `86788bc` 导入 `curve_fit` 的 LS + worst-point 递归，
删除 `max_segments`，只保留 tolerance/depth 停止。

真实 `region-0001`：

```text
adaptive_segments 34
控制点 34（N 为输出）
init soft 0.034206 / curvature 17.118
final soft 0.004913 / curvature 8.886
```

![adaptive](<workspace>/output/reference-analysis/observation-benchmark/two-sided-adaptive.png)

优于固定 24 点：

```text
fixed24 soft 0.006889
adaptive soft 0.004913
```

F30 记 PARTIAL：N 自适应成立；覆盖误差仍用 supersampling，未精确积分。

## 采样 loop 接局部拟合（失败）

把 vectorize JSON 的 76 个 object outer/holes 直接喂给基线：

```text
fit_pen_cornered → PathFunction → merge_adjacent
```

结果：

```text
loops 76
segments 918 → 915
pen_max_err 11.811
填充重叠/破面
```

对比 matte loop 基线：

```text
loops 58
segments 979 → 571
pen_max_err 1.311
```

结论：

```text
基线没坏
是 JSON outer/holes 不是干净闭合 loop
不能直接进 fit_pen_cornered
```

需要先做：

```text
去重/闭合
outer/holes 分离
自交清理
共享边
```

F31 记 NEGATIVE（直接接入）。

### loop 清理 + 误差门后接通

```text
去重复/闭合 + RDP 0.5
fit_pen_cornered
逐 loop max error > 2px → 回退 fit_pen
仍 >2px → skip
```

结果：

```text
loops 76
segments 1478 → 1477
pen_max_err 1.873
fallback 41
skipped 0
```

![ok](<workspace>/output/reference-analysis/observation-benchmark/sampled-function-fit3.png)

结论：

```text
坏 loop 用误差门隔离后，基线能接采样结果
填充不再破面，绿色布恢复
```

代价：

```text
段数 1478 偏高
41 个 loop 回退，说明 fit_pen_cornered 仍不适配部分轮廓
```

F31 更新为 PARTIAL（接通，段数高）。



## 颜色丢失定位：旧 JSON 只有 8 色

拟合代码没有 maxcolor；颜色直接取 JSON `fill`。

旧输入：

```text
pixelvector-clean.json
unique fills = 8
```

这就是颜色丢失来源。

用 adaptive256 重采样：

```text
objects 923
unique fills 550
```

再跑局部拟合基线：

```text
loops 914
segments 7046 → 7019
pen_max_err 1.991
fallback 36
```

![color](<workspace>/output/reference-analysis/observation-benchmark/sampled-function-256.png)

结果：

```text
绿色/肤色恢复
但对象/段数暴增，碎片明显
```

结论：

```text
颜色丢失 = 输入 palette，不是拟合 maxcolor
高色池恢复颜色，但需要区域合并控制碎片
```

F32 记 PARTIAL。

## 函数层 face merge（设计，未实现）

碎片应在函数层合并：

```text
两个相邻 face 共享 edge e
删除 e
A 剩余 loop + B 剩余 loop 拼接
端点 splice + G1
```

细小区块：

```text
被包围 → dissolve inner loop
弱共享边 → merge faces
明显色差/强边界 → 保留
```

不是像素覆盖，也不是重新拟合。

判据：

```text
ΔE 小
边界 support 弱
面积/尺度小
不跨强边
```

F33 记 PARTIAL：`merge_faces_across_edge` 已实现。

合成两块共享边：

```text
shared edge 1
faces 2 → 1
内部边消失
剩余 loop 闭合
```

![merge](<workspace>/output/reference-analysis/observation-benchmark/face-merge-compare.png)

左：合并前  
右：删共享边后

拓扑成立；颜色合并已接：

```text
Face.color: Option<[u8;3]>
merge 按两侧面积加权
ΔE > max_delta → 拒绝合并
```

合成红/蓝两块：

```text
合并色 = 面积加权 → 紫
不是保留红或蓝
```

![color](<workspace>/output/reference-analysis/observation-benchmark/face-merge2-compare.png)

左：合并前  
右：删边 + 颜色平滑后

真实区域的 ΔE/支持度选边仍未接。

修正：平滑是**边缘**，不是颜色渐变。

```text
面积加权混色 → 错误，产生第三种颜色
现在：ΔE 门内合并，颜色取面积主导侧
```

![dominant](<workspace>/output/reference-analysis/observation-benchmark/face-merge3-compare.png)

左：两块接近红  
右：删边后一块红，不做渐变

如果颜色差异大，ΔE 门拒绝合并。

## 连接层：shared edge → one function → face

冻结输入 `pixelvector-256`，从干净 PNG 建 label map：

```text
palette 256
RegionGraph
每条 segment 一个 function
face 只引用
```

结果：

```text
faces 1553
segments 5385
edge_functions 5385
missing_refs 0
```

三条不变量：

```text
1. 每条 edge 有且只有一个 function
2. face 不自己 fit
3. face 引用不悬空
```

视觉仍有黑洞，但原因不是连接层：

```text
从截图反推 label 时抗锯齿/黑背景被 nearest palette 吸错
```

![pipeline](<workspace>/output/reference-analysis/observation-benchmark/shared-edge-pipeline3.png)

结论：

```text
结构不变量通过
下一层问题是 label 来源必须是精确区域，不是截图最近色
```

F35 记 PARTIAL。

## 魔棒选区（补上）

实现：

```text
magic_wand(image, seed, tolerance)
4 邻接 flood fill
seed 颜色距离 <= tolerance
1.5×tolerance 边缘部分选中
```

背景 seed (0,0) tol20：

![bg](<workspace>/output/reference-analysis/observation-benchmark/magic-wand-a.png)

头发 seed (300,300) tol30：

![hair](<workspace>/output/reference-analysis/observation-benchmark/magic-wand-b.png)

结果：

```text
背景一次选干净
头发只选同一色带
边界无碎片
```

结论：

```text
魔棒正是缺失的局部选区/清理工具
比截图 nearest palette 干净
```

F36 记 PARTIAL：工具成立；多 seed/区域图/动态 tolerance 未接。

## 魔棒区域抹平（wand_flatten）

每个 seed：

```text
magic wand 选中连通区域
计算 median 色
整块抹平
边界不动
```

演示 seeds：

```text
(0,0) tol20   background 777148 px
(300,300) tol30 hair band 17295 px
(350,450) tol25 1051 px（黑描边带）
(520,520) tol30 衣服 9058 px
```

![flat](<workspace>/output/reference-analysis/observation-benchmark/wand-flatten.png)

结果：

```text
区域内部被 median 抹平
区域边界保持
没有跨区域渐变
```

F37 记 PARTIAL：工具成立；多 seed 自动布点/动态 tolerance 未接。

## 全局魔棒扁平化

```text
step 16 网格布 seed
每个未分配 seed 跑 magic wand
选中像素归新 region
区域内 median 抹平
已分配跳过
```

color-photo（tol24, step16）：

```text
regions 193
assigned 1,022,960
unassigned 25,616
```

![global](<workspace>/output/reference-analysis/observation-benchmark/wand-global.png)

结果：

```text
全局颜色干净
绿色/深棕保留
边界平滑
```

未分配主要是背景/边界带，留给 interface。

F38 记 PARTIAL：全局扁平化成立；未接 region graph/函数。

## 魔棒 labels → RegionGraph → 函数矢量化

完整链路：

```text
global magic wand
→ labels
→ RegionGraph
→ 每条 shared edge 一个 function
→ face 引用渲染
```

结果：

```text
regions 193
faces 632
segments 1908
functions 1908
missing 0
```

![vector](<workspace>/output/reference-analysis/observation-benchmark/wand-vectorize.png)

视觉：

```text
区域干净
颜色保留
边界由函数表示
```

仍有少量黑点，但结构已通。

F39 记 PARTIAL：链路通过；黑点/短边还要整理。

## 双边 edge energy（未证明）

实现：

```text
A/B 两侧像素
按曲线最近段判 side
错分率作为 edge error
优化 cubic 控制点
```

合成波浪边界：

```text
side_error 0.0000 → 0.0000
segments 15
```

原因：

```text
初始 fit 已经贴住精确边界
fixture 没有噪声/偏移
无法证明双边约束的收益
```

结论：

```text
edge energy 代码有了
但这个实验 INCONCLUSIVE
wand_vectorize 仍是点拟合，函数质量没修好
```

F40 记 INCONCLUSIVE。

## 逐 edge 均衡脊线（负结果）

尝试每条 shared edge 局部算：

```text
d_A = d_B
取均衡脊线
拟合 cubic
```

结果失败：

```text
face 不再闭合
区域重叠/自交
输出比点拟合更差
```

原因：

```text
每条 edge 独立求脊线
没有全局一致性
端点虽钉住，曲线仍会互相穿过
```

结论：

```text
双边均衡必须在 face/全图层面联合求解
不能逐 edge 独立求
```

F41 记 NEGATIVE。

## 干净色域前置

`wand_clean`：

```text
wand labels
→ 未分配 BFS 归属
→ 3×3 多数滤波 2 遍
→ 干净 label 图
```

color-photo（tol24, step16）：

```text
regions 193
unassigned 0
majority_changed 588
```

![clean](<workspace>/output/reference-analysis/observation-benchmark/wand-clean.png)

结果：

```text
无未分配像素
孤立小岛/洞被局部多数清掉
区域边界保持
```

这是全局均衡求解的前置条件。

F42 记 PARTIAL：干净 label 成立；全局均衡未接。

## 全局边界场（marching squares）

```text
clean labels
→ 全局 boundary mask
→ 高斯平滑
→ iso 0.5
→ chain loops
→ cubic fit
```

结果：

```text
loops 335
segments 1809
```

![global](<workspace>/output/reference-analysis/observation-benchmark/global-equilibrium.png)

特点：

```text
一个场生成所有边界
不是逐 edge 独立拟合
边界连续/不重叠
```

仍有少量纹理小 loop，下一步才做 face fill/共享边引用。

F43 记 PARTIAL。

## 全像素 seed，杜绝漏选

之前 step16 + BFS 填充：

```text
小块漏选
边界噪点被填给邻区
```

现在：

```text
遍历每个未分配像素
每个像素都可以成为 seed
不再 BFS 硬填
```

color-photo（tol24）：

```text
regions 7672
assigned 1,048,576
unassigned 0
```

![full](<workspace>/output/reference-analysis/observation-benchmark/wand-global-full.png)

结果：

```text
每个像素都有色块归属
没有漏选
没有把噪点硬填进邻区
```

F44 记 DONE（全覆盖）；区域数量多但这是真实色块数。

## 全像素 labels 的函数

```text
7672 个真实色块
→ 全局 boundary field
→ iso 0.5
→ 289 loops
→ 2938 cubic segments
```

![func](<workspace>/output/reference-analysis/observation-benchmark/global-full-functions.png)

说明：

```text
每条边界都是函数
小 loop 对应真实色块，不是漏选
```

F45 记 PARTIAL：函数覆盖完整；小 loop 的表示/合并还没做。

## 颜色类整体 + 独立填充（负结果）

```text
256 量化
每色全局 class mask
class 轮廓 evenodd 填充
```

结果：

```text
classes 256
loops 2182
segments 8740
黑块/挖洞严重
```

原因：

```text
每个颜色类独立 evenodd
多个 class 的 loop 互相覆盖/挖洞
没有 planar face ownership
```

结论：

```text
同色身份对了
但填充必须由统一平面分割的 face 拥有
不能每类各自 evenodd
```

F46 记 NEGATIVE。

## 复用魔棒：mask = 填充 + 边界

不再另做颜色类/边缘器：

```text
magic wand alpha
→ 局部 bbox
→ iso 0.5 等值线
→ fit cubic
→ 同一 alpha 填充
```

color-photo（tol24）：

```text
regions 7672
loops 8601
segments 36750
```

![wandfunc](<workspace>/output/reference-analysis/observation-benchmark/wand-regions-function.png)

结果：

```text
无黑洞
颜色保留
边界由 cubic 表示
```

F47 记 PARTIAL：链路成立；段数高，后续做函数合并。

## 两阶段：wand 只跑一次

```text
阶段1 collect_regions:
  magic_wand -> WandRegion { alpha, color, bbox }

阶段2 fit:
  只读 WandRegion.alpha
  iso 0.5 -> cubic fit -> merge
  不再调用 magic_wand
```

color-photo（tol24）：

```text
collected_regions 7672
loops 8601
segments 36750
```

![two-stage](<workspace>/output/reference-analysis/observation-benchmark/wand-regions-function2.png)

结论：

```text
函数合并直接消费魔棒边界值
没有第二次魔棒
```

F48 记 DONE。

## 任务卡工作流实际跑通

```text
color-photo.png (1024)
→ color-photo-4x.png (4096)
→ rawsample-4x-p256-crisp.png (4096, adaptive256)
→ regions-4x.json (6612 regions, 8.0MB)
→ fit_artifact（不调用 magic_wand）
→ workflow-4x.svg
```

结果：

```text
regions 6612
loops 7436
segments 55646
```

![workflow](<workspace>/output/reference-analysis/observation-benchmark/workflow-4x-preview.png)

关键：

```text
魔棒只跑一次，边界落 artifact
拟合只读 artifact
没有换图/重跑 wand
```

F49 记 DONE。

## wand 坐标作为初始平滑函数

```text
magic wand alpha
→ iso 0.5 最大 loop
→ 圆形高斯平滑
→ fit_pen cubic
→ merge_adjacent
```

color-photo（tol20, sigma3）：

```text
raw_points 3786
smoothed_points 3786
segments 154
```

![smooth](<workspace>/output/reference-analysis/observation-benchmark/smooth-wand-boundary.png)

红：wand 原始坐标  
绿：平滑函数

结论：

```text
wand 坐标可以直接作为函数初始点
平滑项能跨过边缘小噪点
```

F50 记 PARTIAL：坐标→平滑函数成立；双端 robust 权重未接。

## wand 初始点 + 鲁棒重拟合

```text
wand 边界点
→ fit_pen
→ 点到函数残差
→ 剔除 > 2.5×median 的毛刺
→ 重拟合
```

color-photo（tol20）：

```text
raw 3786
kept 3523（剔除 263）
segments 310
```

![robust](<workspace>/output/reference-analysis/observation-benchmark/robust-wand-boundary.png)

红：原始 wand 点  
绿：鲁棒 refit

结论：

```text
毛刺点被剔除
主曲线继续平滑
```

F51 记 PARTIAL：单边界鲁棒成立；A/B 双端权重未接。

## 连续双区域势场

```text
A = wand 背景
B = 前景
f = d_A - d_B
热扩散 12 步
f = 0 等值线
fit cubic
```

结果：

```text
loops 1
segments 170
raw_points 3786
```

![continuous](<workspace>/output/reference-analysis/observation-benchmark/continuous-equilibrium.png)

没有：

```text
高斯 sigma
残差阈值剔除
硬角点判定
```

F52 记 PARTIAL：连续场成立；凹口保留需逐段验收。

## 端到端成品：shared edge 函数 + face 填充

```text
rawsample-4x-crisp.png (4096)
→ label map
→ RegionGraph
→ 每条 shared edge 一个 function
→ face 引用填充
```

结果：

```text
faces 4469
segments 17861
functions 17861
missing 0
```

![final](<workspace>/output/reference-analysis/observation-benchmark/final-shared-4x.png)

特点：

```text
不是 per-mask contour
一条共享边只有一个函数
face 只引用，不自己 fit
```

仍缺：

```text
edge function 还是点拟合
不是双端能量推进
```

F53 记 PARTIAL（端到端成品，双端未替换）。

## 双端 refinement 接进 shared edge

```text
先点拟合保证 face 完整
再对每条 edge：
  局部 d_A,d_B
  优化 cubic 使 d_A≈d_B
  端点钉死
```

4× 成品：

```text
faces 4469
segments 17861
functions 17861
missing 0
two-sided refined 8147
fallback 9714
```

![two](<workspace>/output/reference-analysis/observation-benchmark/final-two-sided.png)

结论：

```text
face 全闭合
双端 refinement 生效 8147 条
短边/窗口不足仍回退点拟合
```

F54 记 PARTIAL：成品完整；不是所有 edge 都双端。

## 气球式整体位移

```text
一条闭合曲线 512 点
所有点同时更新
v = 双侧势场 + 曲率 + 小压力
```

color-photo（tol20, 120 iter）：

```text
mean|f| 0.920 -> 0.527
points 512
```

![balloon](<workspace>/output/reference-analysis/observation-benchmark/balloon-contour2.png)

特点：

```text
整条曲线共同位移
没有逐点删除
没有逐 edge 拟合
```

F55 记 PARTIAL：A/B 整体演化成立；全色域多区域未接。

## 全局场直接填 loop（负结果）

尝试：

```text
clean labels
→ 全局 boundary field
→ iso loops
→ 每个 loop 填充内部取色
```

结果：

```text
loops 256
segments 1529
但填充是线框/错色
```

原因：

```text
iso loop 是边界线，不是 face 区域
没有 face ownership
```

F56 记 NEGATIVE：全局场不能直接代替 face 分区。

## 曲线失真实验：点拟合跟着噪点走

合成：

```text
base: y = 256 + 30 sin(x/50)
mask: + 4 sin(x/3) + 1.5 cos(x/1.7)
+ 像素抖动 + 1200 斑点
```

魔棒取边界点后 `fit_pen_open`：

```text
raw 误差 2.603
fit 误差 2.949（更差）
segments 151
```

![distort](<workspace>/output/reference-analysis/observation-benchmark/curve-distortion-result.png)

青：基准  
红：wand 原始  
绿：cubic 拟合

结论：

```text
点拟合把噪点也拟进去
没有双端能量，拟合不会更接近真值
```

F57 记 NEGATIVE（点拟合对失真曲线无效）。

## 独立管线骨架

新 crate：

```text
engine/crates/ude-pipeline
  sample.rs    4×/256 输入表示
  wand.rs      magic wand -> 两侧 labels
  graph.rs     RegionGraph / shared edge
  bilateral.rs 必需的双端模块
  render.rs    face 序列化
```

执行：

```text
run(image, options)
sample -> wand -> graph -> bilateral -> render
```

约束：

```text
bilateral 缺失 -> PipelineError::BilateralUnavailable
不 fallback 到点拟合
src 内 grep 不到 fit_pen
```

单测：

```text
missing_bilateral_is_an_error_not_a_fallback
```

F58 记 PARTIAL：执行体独立；bilateral 未实现。

## 独立管线首次闭环

```text
ude-pipeline run()
sample -> wand -> graph -> bilateral -> render
```

结果：

```text
size 1026x1026
faces 1
```

![pipe](<workspace>/output/reference-analysis/observation-benchmark/pipeline-two-domain.png)

问题：

```text
bilateral 输出大色块+尖刺
形态错误
```

结论：

```text
执行体独立成立
双端求解器仍不对
```

F59 记 PARTIAL：管线闭环；bilateral 形态失败。

## 双 front 零等值线（负结果）

```text
A/B 两个距离场
f = d_A - d_B
f = 0 作为碰撞线
```

结果：

```text
轮廓变成大 blob
细节丢失
```

原因：

```text
Manhattan 距离 + 只取最大 loop
零等值线不是真正双 front 对撞
```

F60 记 NEGATIVE。

## 多标签管线重搭（未通过）

```text
wand_multi
→ shared-edge Catmull cubic
→ faces
```

结果：

```text
faces 12630
黑洞/覆盖
```

结论：

```text
multilabel 成立
face/边界未对齐
不是完成品
```

F61 记 PARTIAL。

## 管线 stage 切片

```text
01_sample.png
02_wand_labels.png
03_graph.png
04_bilateral.svg
05_render.svg
```

实际：

```text
02 wand labels 干净
03 graph 正常
04 bilateral faces 12630
05 render 黑洞/覆盖
```

结论：

```text
故障在 bilateral/render
不在 wand
```

F62 记 DONE（可定位）。

## 闭合双边：d_in - d_out = 0

```text
每个 label
  inside / outside
  d_in - d_out
  零等值线
  自然闭合 loop
```

结果：

```text
labels 10650
faces 4489
```

![closed](<workspace>/output/reference-analysis/observation-benchmark/closed-bilateral.png)

特点：

```text
每个 face 自己闭合
不是逐 edge
不是点拟合
无双边能量也能闭合
```

F63 记 PARTIAL：闭合边界成立；全局对撞能量未接。

## 闭合双边转 cubic

```text
closed loops
→ Catmull-Rom
→ cubic
```

结果：

```text
labels 10650
faces 4489
cubic_segments 100128
```

![cubic](<workspace>/output/reference-analysis/observation-benchmark/closed-bilateral-functions.png)

说明：

```text
无 fit_pen
无点拟合
loop 自然闭合
```

F64 记 PARTIAL：函数表示成立；段数高。

## 闭合双边段数优化

```text
闭合 loop
→ RDP 0.75 几何简化
→ Catmull cubic
```

结果：

```text
100128 → 25439 segments
-74.6%
```

![opt](<workspace>/output/reference-analysis/observation-benchmark/closed-bilateral-opt.png)

说明：

```text
不是点拟合
是函数前的几何压缩
视觉基本保持
```

F65 记 PARTIAL：段数下降；仍有细节损失。

## 共享边 chain merge（逼近前）

```text
labels
→ 边界边
→ 按端点串 maximal chain
→ RDP
→ Catmull
```

结果：

```text
edges 72667
chains 4077
cubics 4731
```

![chains](<workspace>/output/reference-analysis/observation-benchmark/shared-edge-chains.png)

结论：

```text
先合并共享边链，再逼近
cubic 从 25439 降到 4731
一条视觉边一条 chain
```

F66 记 PARTIAL：函数网络成立；face 填充未接。

## 采样硬 256 索引

```text
top palette 256
nearest 映射
无 AA/dither
```

结果：

```text
faces 12630 -> 5574
```

![indexed](<workspace>/output/reference-analysis/observation-benchmark/pipeline-trace2/01b_indexed.png)

但最终仍黑：

```text
bilateral_all 还是 per-edge Catmull
不是双边
```

F67 记 PARTIAL：采样修复；bilateral 未修。

## 实验代码清理

删除被管线取代的重复 examples：

```text
two_sided_*
balloon_contour
continuous_equilibrium
global_*
color_class_*
curve_distortion
fit_artifact / wand_artifact
shared_edge_pipeline
...
共 21 个
```

保留：

```text
closed_bilateral
shared_edge_chains
function_validate
magic_wand_demo / wand_*
```

F68 记 DONE（清理）。

## 管线闭环：闭合双边

```text
硬 256 采样
→ wand_multi
→ graph
→ 每个 label d_in-d_out=0
→ face 填充
```

结果：

```text
faces 5574
全图干净
无黑洞
```

![closed](<workspace>/output/reference-analysis/observation-benchmark/pipeline-closed.png)

切片：

```text
01_sample / 01b_indexed
02_wand_labels
03_graph
04_bilateral
05_render
```

F69 记 PARTIAL：管线闭环；函数仍是 polygon loop，未转 cubic。

## thin-line barrier（未通过）

```text
局部梯度 > mean + 1.2σ
屏障像素不参与区域生长
屏障连通块单独 label
```

结果：

```text
faces 5574 -> 2045
但 02_wand_labels 细线已丢
```

![lines](<workspace>/output/reference-analysis/observation-benchmark/pipeline-lines.png)

结论：

```text
问题在 barrier 选择
不是 bilateral
```

F70 记 PARTIAL：屏障接入；细线未保住。

## 反向选择边线（测试）

```text
256 palette 各取一个 seed
wand tol6
并集
补集 = 红线
```

结果：

```text
claimed 870131
edge 178445 (17.02%)
```

![inverse](<workspace>/output/reference-analysis/observation-benchmark/inverse-edges.png)

问题：

```text
补集不是细线
是大片未覆盖内部
```

原因：

```text
palette seed 没覆盖完整区域
```

F71 记 NEGATIVE：反向逻辑成立，区域并集不完整。

## 回退到早期采样基线

当前主基线恢复为：

```text
pixelvector-clean.png/json/svg
k=8, min_area=24
direct ude-vectorize
```

降为实验、不作为基线：

```text
4×/256 采样
hard 256 quantize
wand_multi exhaustive
thin-line barrier
inverse edge selection
```

原因：

```text
后续实验没有超过 pixelvector-clean 的可用性
继续叠加只会偏离基线
```

F72 记 DONE（回退）。

## 恢复 B：4× EdgeField 细化

```text
1× JSON 区域
→ 坐标 ×4
→ EdgeField 法向候选细调
→ cubic
```

结果：

```text
objects 76
contours 76
fitted 76
mean_response 0.975
```

![edgefield](<workspace>/output/reference-analysis/observation-benchmark/edgefield-baseline.png)

结论：

```text
区域在 1× 定
几何在 4× 细化
比 4× 重新分色干净
```

F73 记 DONE（基线恢复）。

## 恢复：4× + adaptive256 + 魔棒区域优化

```text
rawsample-4x-p256-crisp.png (4096)
→ magic wand 区域优化
→ 区域 median 扁平
```

结果：

```text
regions 4474
assigned 16,724,811
unassigned 52,405
tol 20 / step 4
```

![wand4x](<workspace>/output/reference-analysis/observation-benchmark/wand-4x-p256.png)

结论：

```text
256 色不硬拆
4× 超采样
魔棒清理区域
```

F74 记 DONE（版本恢复）。

## 冻结基线：去噪 + 抗锯齿

```text
wand-4x-p256.png (4096)
→ 3×3 median
→ Lanczos 1024
```

对比：

![compare](<workspace>/output/reference-analysis/observation-benchmark/wand-aa-denoise-compare.png)

左：nearest 缩小  
右：median + Lanczos

结论：

```text
噪点减少
边缘更顺
略有软化
```

F75 记 PARTIAL：视觉改善；不是矢量函数。

## 复杂图测试（冻结逻辑）

```text
原图 2886×1453
→ 基准 1443×726
→ 4× nearest 5772×2904
→ adaptive 256
→ wand tol24 step4
```

结果：

```text
regions 14455
assigned 16,741,914
unassigned 19,974
```

对比（左 nearest / 右 median+Lanczos）：

![complex](<workspace>/output/reference-analysis/observation-benchmark/complex-wand-compare.png)

结论：

```text
复杂图整体站得住
天空/云层有轻微分层与软化
角色边缘保持
```

F76 记 PARTIAL：复杂图可用；高频天空仍偏软。

### 运行中的基线：局部拟合 + 合并

`examples/function_validate.rs` 一直是可运行版本：

```text
每个 loop：fit_pen_cornered
→ PathFunction
→ merge_adjacent
```

重新验证：

```text
loops 58
segments 979 → 571
pen_max_err 1.311
```

这条管线应在采样结果上继续，
不要再用固定 N 的新 spline 替代。

## 双边样条拟合（合成圆通过）

变量从逐 cubic 控制点改为：

```text
10 个闭合样条控制点
Catmull-Rom → cubic
目标：soft coverage + λ * 曲率
```

结果：

```text
初始 soft2 0.021864 / curvature 7.728
最终 soft2 0.005920 / curvature 7.720
segments 10
```

![spline](<workspace>/output/reference-analysis/observation-benchmark/two-sided-spline.png)

形状：

```text
平滑圆
不再折线
```

结论：

```text
双边 coverage + 受控样条自由度 + 曲率正则
能同时得到贴合与平滑
```

限制：

```text
目前是 64px 合成圆
真实多区域/细描边还没接
```

F28 记 PARTIAL（合成通过）。

## 双边 coverage 函数拟合（初版）

不再只拟合边界点，目标同时约束 A/B 两侧：

```text
coverage(A) + coverage(B) + curvature
```

合成圆：

```text
初始点拟合 soft2 0.010986
中间优化     0.003662
G1 约束后    0.010132
segments 25
```

![fit](<workspace>/output/reference-analysis/observation-benchmark/two-sided-after.png)

结论：

```text
双边目标能降低覆盖误差
但当前只做控制点坐标下降
形状仍偏折线
```

不足：

```text
搜索步长/变量不足
没有全局曲率项
G1 约束会抵消部分覆盖收益
```

F27 记 PARTIAL。

## 原图颜色引导扩张

新增 `--guided-bleed`：

```text
每个 region 向邻居像素扩张
比较原图颜色到本区域/邻区域的距离
只有更接近本区域才扩
background 不扩
```

4× palette256 crispEdges：

```text
objects 1047
coverage 全图
```

![guided](<workspace>/output/reference-analysis/observation-benchmark/rawsample-4x-guided.png)

结论：

```text
缝隙归属由原图颜色决定
黑描边不会被两侧无条件吞掉
```

F26 记 PARTIAL：扩张逻辑成立；要完全无接缝仍需 shared edge。

## 竞争扩张在 mask 层

确认：`coverage=全图` 时 label 无洞，SVG 缝来自 object mask 不相接。

新增：

```text
--competitive-bleed
只向另一个前景 region 扩 1px
不向 background 扩
```

4× palette256 crispEdges：

```text
objects 991
coverage 全图
```

![cb](<workspace>/output/reference-analysis/observation-benchmark/rawsample-4x-competitive-bleed.png)

结论：

```text
label gap fill 对 render seam 无效
必须在 mask 层竞争扩张
单侧不得侵入 background
```

F25 记 PARTIAL：缝基本闭合；1px 扩张可能让细描边变薄。

## 关闭 SVG 抗锯齿

输出加：

```text
shape-rendering="crispEdges"
```

4× crispEdges：

```text
objects 1026
coverage 全图
边缘是硬像素阶梯
```

![crisp](<workspace>/output/reference-analysis/observation-benchmark/rawsample-4x-crisp.png)

结论：

```text
抗锯齿会制造半透明缝
函数拟合阶段不需要 AA
crispEdges 给拟合提供确定边界
```

最终输出仍可在拟合后重新开启 AA。

## bleed 与双边边界

`bleed=1` 会让相邻 region 各扩 1px，合起来 2px 重叠；
后画的 region 覆盖先画的，边线被吃掉。

4× palette256 对照：

| bleed | objects |
|---:|---:|
| 1 | 1011 |
| 0 | 1034 |

![bleed](<workspace>/output/reference-analysis/observation-benchmark/bleed-compare.png)

左：bleed1  
右：bleed0

结论：

```text
bleed 是单边覆盖 hack
调 0 只能减少覆盖
不能保证两边共享同一条曲线
```

正确解：

```text
一条 shared edge C
两侧 coverage 同时约束
A 侧不能压到 B，B 侧不能压到 A
max margin / min curvature
```

不是：

```text
每边各扩一圈，靠绘制顺序决定边
```

F22 记 PARTIAL。

## Adobe 式自适应 256 色池

修正 `prefilter::quantize`：

```text
5-bit 实际颜色直方图
颜色数 <= 256 → 原样保留
颜色数 > 256 → median-cut 合并到上限
```

256 是**上限池**，不是固定 256 个候选。

4× 对照（左 palette8+link4 / 中 palette0 / 右 palette256）：

![3way](<workspace>/output/reference-analysis/observation-benchmark/palette-3way.png)

结果：

| 版本 | objects | 绿色布 |
|---|---:|---|
| palette8 | 789 | 丢失，变米色 |
| palette0 | 957 | 恢复 |
| palette256 | 1011 | 恢复 |

结论：

```text
palette8 是颜色读取错误的根因
自适应 256 池能保留绿色/低饱和色域
palette256 与 palette0 视觉接近
```

F20 记 PARTIAL：颜色池修好；区域合并仍需局部模型。

### 关键确认：噪点主要是颜色压缩伪影

palette8 → adaptive 256 后：

```text
噪点明显减少
绿色/深棕恢复
假中间色区域减少
```

说明：

```text
之前的“噪点”很多不是原图噪声
是低色池量化制造的假颜色/假区域
再用 region-consistency / 同色连接去修
→ 越修越糟
```

结论：

```text
低 palette 不能当降噪
自适应高色池才是正确采样
剩余局部问题才是真实区域/边界问题
```

F21 记 DONE（结论）。

## 颜色读取：palette=8 是错的

左：palette=8 + 同色连接  
右：palette=0（不全局量化）

![palette](<workspace>/output/reference-analysis/observation-benchmark/palette-compare.png)

palette=8 结果：

```text
绿色布被并成米色/棕色
脸部颜色也被压扁
objects 789
```

palette=0：

```text
绿色布恢复
脸部颜色更准
objects 957
coverage 全图
```

结论：

```text
颜色错误来自全局 8 色量化
不是边缘拟合
低饱和/小面积色域会被 palette 吞掉
```

Adobe 式做法应是 256 色/自适应局部采样，
不是 8 色全局 palette。

F19 记 PARTIAL：palette=0 颜色恢复；仍需局部颜色模型。

## 同色碎片连接（深棕区域）

原图深棕不是噪点，是真实深棕区域被采样冲碎。
实验：

```text
10 色量化
每个非黑颜色类做 7px 闭运算
类内颜色距离 < 60 的像素回填类色
再跑 4× 采样
```

结果：

```text
objects 1019 → 787
深棕碎片连成连续区域
```

![link](<workspace>/output/reference-analysis/observation-benchmark/linked-compare.png)

左：barrier 采样  
右：同色碎片连接后

结论：

```text
同色类连接能恢复真实碎片区域
但 7px 闭运算有过度连接风险
需要按组件距离/边界约束，不是统一半径
```

F18 记 NEGATIVE。

复核：7px 全类闭运算过度连接。

```text
深棕区域扩成大块
头发内部结构/tail 被吞
问题比原采样更大
```

原因：

```text
闭运算不知道其他颜色/边界
固定半径跨过了真实边界
```

不再使用全类闭运算；同色连接必须限制在
“同一表面、未跨其他颜色类、按组件距离”的局部范围。

### 闭运算半径 2–5px 对照

固定其他参数，只改闭运算半径：

| 半径 | objects |
|---:|---:|
| 2px | 772 |
| 3px | 785 |
| 4px | 789 |
| 5px | 779 |

![grid](<workspace>/output/reference-analysis/observation-benchmark/link-radius-grid.png)

上左 2 / 上右 3 / 下左 4 / 下右 5。

结果：

```text
2px 损伤最小
半径越大，头发被并成整块越严重
5px 已明显过度连接
```

但即使 2px，仍是全类闭运算，有跨边界风险。
F18 保持 NEGATIVE；只记录 2px 是当前最不坏的值。

## 区域一致性覆盖

新增 `--region-consistency`：

```text
粗分割（tolerance×2）识别区域
区域内部像素若偏离区域主色 > 1.5×tolerance
→ 覆盖为区域主色
边界像素不动
再正式采样
```

4×（edge-barrier 基础上）：

| 版本 | objects |
|---|---:|
| edge-barrier | 1019 |
| + region-consistency | 1051 |

![consistency](<workspace>/output/reference-analysis/observation-benchmark/consistency-compare.png)

结果：

```text
皮肤/头发内部更干净
尾部高频噪点仍在
```

结论：

```text
区域主色覆盖能压内部离群点
但无法处理跨区域/高频纹理
```

F17 记 PARTIAL。

## Edge-barrier 采样

新增 `--edge-barrier`：

```text
高梯度像素 → barrier
区域只在低梯度 core 内生长
barrier 最后归并到最近区域
```

4×（tolerance 16, min_area 64, palette 8）：

| 版本 | objects |
|---|---:|
| 无 barrier | 806 |
| edge-barrier | 1019 |

![barrier](<workspace>/output/reference-analysis/observation-benchmark/barrier-compare.png)

结果：

```text
皮肤/脸部溢出减少
尾部高频噪点仍在
```

结论：

```text
边界优先采样方向成立
但 barrier 只压边界穿越
不能消除 4× 插值高频噪声
```

F16 记 PARTIAL。

## 多候选边 + DP 连续性

每个点保留最多 3 个局部 edge 最大值 + base 候选，
用 DP 选连续路径：

```text
cost = edge_response*4
     - 1.2 * (s_i - s_{i-1})²
     - 0.15 * |s_i|
```

结果：

```text
points 83
segments 83
mean response 0.414
凹口仍不贴
```

![dp](<workspace>/output/reference-analysis/observation-benchmark/edgefield-dp-4x.png)

结论：

```text
多候选 + 连续性方向成立
但候选质量/代价权重不足
很多点退回 base 候选
```

下一步需要：

```text
按 edge 宽度/双边界生成候选
而不是单点局部最大
```

F15 记 PARTIAL。

### 法向搜索区间修正

原区间：

```text
±2×scale（4× = ±2 原像素）
step .1×scale
top 3 + base 候选
threshold .15
```

问题：

```text
真实边超出 ±2 原像素 → 被丢弃
DP 退回 base → 凹口不贴
```

修正：

```text
±6×scale
top 5
threshold .08
base 只在无候选时使用
```

结果：

```text
mean response 0.414 → 0.911
凹口明显改善
```

![wide](<workspace>/output/reference-analysis/observation-benchmark/edgefield-dp-wide.png)

结论：

```text
区间太窄会丢弃真实边
base 兜底会掩盖丢弃
```

F15 更新为 PARTIAL（明显改善，未全通过）。

### 全 object / 全 contour 回拟合

之前 `edge_field_fit` 只处理单个 object outer，
所以裁图里看起来“丢区域”。改为遍历：

```text
所有 objects
outer + holes
每条 contour 都走 4× EdgeField / DP
```

结果：

```text
objects 76
contours 76
fitted 76
mean response 0.941
```

![all](<workspace>/output/reference-analysis/observation-benchmark/all-contours-fit.png)

结论：

```text
丢区域不是 edge 拟合失败
是范围只取了单个 outer
全 object/全 contour 后覆盖完整
```

F15 仍 PARTIAL：只是 outline overlay，尚未做 face fill / 共享 interface。



## 高保真像素采样（允许噪点）

旧方案，不做平滑，目标是保留区域/边缘信息：

```text
preset sketch
smooth none
tolerance 4
min_area 4
merge_diff 8
palette 32
max_objects 4000
```

输出：

```text
objects 4434
regions 4000
coverage 全图
```

![raw](<workspace>/output/reference-analysis/observation-benchmark/rawsample.png)

特点：

```text
噪点多
细节/描边保留
不替函数做平滑
```

这可以作为像素采样阶段输入；
后续边界不能拟合这些 outer 折线，
必须回原图 EdgeField 取亚像素证据。

F11 记 PARTIAL。

## 每个色域对象的接口函数拟合

输入改为 vectorize JSON 的区域对象，不再从截图反推 label。

```text
objects 76
fitted  76
function segments 1526
```

做法：

```text
每个 object.outer 折线
→ fit_pen 连续 cubic
→ 每个色域单独成 face
```

对照原图：

| 版本 | mean diff | p95 |
|---|---:|---:|
| pixelvector 底图 | 5.06 | 17.3 |
| 逐对象函数拟合 | 4.58 | 24.0 |

视觉：

```text
整体更平滑，所有色域都有边界
但相邻 object 独立拟合，出现少量叠色/缝隙
```

结论：

```text
输入层级对了：按色域对象，不是整图轮廓
但共享 interface 还没统一
相邻 object 的边界必须只拟合一次
```

F10 记 PARTIAL。

### tolerance 对照

```text
0.25 → 1526 段，视觉与 1.0 相同
1.00 → 1526 段
3.00 → 845 段，但形状严重变形/叠色
```

结论：

```text
“方”不是 tolerance 太大
fit_pen 每个 RDP span 独立拟合
线段/角点被保留，没有全局曲率
```

正确方向：

```text
scale-space 角点分类
+ 平滑段全局 G1 拟合
不是继续调 point tolerance
```

## 描边是区域，不是中心线

深色描边不是数学线，而是有宽度的区域：

```text
R_line：窄带区域
edge1：R_line / R_fill_inner
edge2：R_line / R_fill_outer
```

之前只取一条中心线/单侧边，导致：

```text
丢宽度
丢另一侧曲率
细区域被压成折线
```

正确采样：

```text
1. line color 作为独立 region
2. min_area/palette 不得合并细描边
3. 提取描边两侧边界
4. 两条边界各自函数化
5. thin face 用 inner/outer 两条 loop
```

结论：

```text
描边要框选两侧，不是找中心线
```

这是采样/区域模型问题，不是拟合器问题。

### thin region 保护测试

合成测试：2px 竖线 + 两侧色块，min_area=500。

```text
merge_small_regions 保留 thin line：PASS
```

真实图（k=10, min_area=24）：

```text
faces 195 → 425
segments 552 → 1271
黑描边碎片被大量保留
视觉更差
```

结论：

```text
“面积小 + 细长”不够
还需要：
  连续长度
  边界支持
  两侧颜色对比
否则会把压缩噪点也当描边保留
```

F9 记 PARTIAL，不接默认。

更正：thin 保护应在干净重采样图上测试，不在原图。

干净图 `pixelvector-clean`（k=8, min_area=24）：

```text
无 thin 保护：faces 88
有 thin 保护：faces 129
视觉：眼睛处重新出现黑洞
```

结论：

```text
thin 保护仍然过度
不是原图脏导致的
干净底图本身已经处理了描边
```

因此 F9 仍不接默认。

## 局部 segment 回拟合（中间负结果）

从底图 SVG 的 L 段取一段折线，直接拟 cubic：

```text
红：底图折线
绿：对折线点直接 cubic 拟合
```

结果：

```text
绿线偏离真实暗边，穿过黑边
因为底图点已经被简化，丢失了原始 edge 信息
```

结论：

```text
不能只拟合底图折线点
必须回原图，在该 segment 的局部法向带内取 edge 点
并固定端点/切向，再拟合
```

记 NEGATIVE：采样源错误，不是拟合器错误。

## R3 最小区域合并

`merge_small_regions(map, min_area)`：

```text
4 邻接 connected component
面积 < min_area
→ 并入邻接主区域
```

color-photo，k=10，min_area=24：

```text
faces     2551 → 193
segments 12340 → 550
merged    5335 个碎片
```

视觉明显干净；但仍是每 face 独立拟合，shared edge 组装未接。

per-face `denoise_boundary(sigma=2)` 实验：

```text
边缘变顺
但脸/头发/手臂形状整体漂移
coverage 位置没有被约束
```

结论：per-face 平滑不可用；必须做 shared edge 的受约束拟合。
记 NEGATIVE，不接默认。

![merge](<workspace>/output/reference-analysis/observation-benchmark/all-regions-merge24.png)

R2 仍 PARTIAL，R3 全图 region merge 不存在。

## 真实图固定 trimap（B4）

`color-photo` 用手工多边形 trimap（外圈 unknown，内圈 foreground）：

```text
loops 2
dropped 1
alpha 在 F seed 内恒为 1
```

叠加图显示：

```text
0.5 等值线跟着 F seed 多边形走
不是人物真实剪影
```

结论：

```text
当前 alpha_from_trimap 已改为局部 F/B（BFS 最近已知像素）
+ 颜色自适应平滑；loop 也改为代价选边。
但真实图仍锁在 F seed 边界：

```text
loops 32
dropped 475
mean confidence 0.932
```

原因不是投影公式，是 trimap 的 F seed 包含了背景。
这说明 matte 只能精修 seed 之间的未知带，不能纠正坏 seed。
```

B4 的失败版本是“大块 F seed”。
改成 selection + 窄 band 后，叠加图已贴住剪影；
B4 记为通过，但初始 selection 仍是粗的，后续要接更好的 Select。

## 独立全流程验证

```bash
cargo run -p ude-matte --example validate -- <image> <out.svg> [threshold]
```

链路：

```text
自动/给定 trimap
→ MatteService.select
→ MatteService.refine
→ alpha 0.5 marching-squares
→ loop chain
→ RDP
→ SVG
```

合成圆（128×128）单测：

```text
trimap → alpha → contour
loops 1
mean radius 误差 < 2px
```

真实图（color-sea3）example：

```text
loops 17 / points 1095
自动 trimap 很粗，只作可视化样本，不是质量门
```

## F1/F2：连续函数层

```text
CubicBezier { p0, p1, p2, p3 }
ParametricCurve { eval, derivative, second_derivative, split, bounds }
PathFunction { segments, closed }
```

`PenPath → PathFunction` 是无损转换：

```text
node[i].point
node[i].out_handle
node[i+1].in_handle
node[i+1].point
→ 一个 CubicBezier
```

点列只保留为 debug/预览；canonical 几何开始转为函数。

F3 已接入 BoundaryGraph：

```text
SharedSegment { points 缓存, curve: CubicBezier }
BoundaryGraph::path_function(loop)
```

loop 直接组装 `PathFunction`，反向量段时翻转 Bezier 控制点。

F4 函数域合并已接：

```text
相邻 cubic → G1 检查 → 单 cubic 近似 → 误差门
```

真实图 `color-photo`（固定窄带 trimap）：

```text
segments 979 → 784（-20%）
pen_max_err 1.31
```

合并已改为对两段采样做 LS 重拟合，不是复用旧手柄；
但视觉仍有折线/大直线。F4 记 **PARTIAL**，不接默认。

JoinKind 已进 PathFunction：

```text
Corner：手柄独立
Smooth：enforce_g1() 共线
from_pen / boundary / merge 后都执行
```

真实图 `color-photo`：

```text
segments 979 → 571
pen_max_err 1.31
```

段数下降，但视觉仍有折线；G1 接缝成立，拟合质量仍 PARTIAL。

新增函数覆盖率评估：

```text
PathFunction::coverage(width,height)
PathFunction::coverage_error(alpha)
```

这样后续合并/拟合可以直接看 alpha 覆盖率误差，而不是只看节点数。

![function](<workspace>/output/reference-analysis/observation-benchmark/function-photo3.png)

## 算法阶段

```text
M1 EdgeField
   luminance + chroma gradient + structure coherence

M2 Boundary band
   dilate(E > t, 2–3px)

M3 Alpha matte
   F/B color line projection + guided smoothing

M4 0.5 iso-contour
   marching squares + bilinear subpixel

M5 Shared boundary graph
   segment 只算一次，face 正反复用

M6 Constrained fit
   line / arc / cubic，权重 = confidence
   Chamfer < 0.35px，否则细分

M7 Golden set
   lineart / color / sea3 / scarf
```

## 非目标

```text
不做语义分割
不做 AI Select Subject 模型
不把 alpha 当最终图层
```

它只回答“边界在哪、有多确定”，语义由上层决定。

## 迁移顺序

```text
1. ude-matte 独立测试
2. ude-vectorize 接 EdgeField/AlphaMatte
3. mask/cutout 接 AlphaMatte
4. AI selection 接 Boundary
5. 最后才替换旧边界逻辑
```

在 M4/M6 稳定前，不改现有生产默认。