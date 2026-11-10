# ude-vectorize：独立矢量组件

独立于 MCP / agent / PM / 手绘流程的 raster → 可编辑矢量区域组件。

## 当前能力

```text
输入     PNG/JPEG/WebP
分割     容差 region growing
边界     soft mask → SDF → 0.5 iso-contour(edge-ID marching squares) → RDP
输出     VectorScene JSON
         SVG preview
         每个区域 outer + holes
```

已实现：

```text
objectId / fill / bbox / area
outer path / holes
SDF + 0.5 iso-contour
1px bleed，让相邻区域叠住
可选 --edges 边缘 detail 层（skeleton centerline）
strokes 253 条（示例）
单元测试
```

## 命令

构建：

```bash
cargo build --offline -p ude-vectorize
```

测试：

```bash
cargo test --offline -p ude-vectorize
```

运行：

```bash
cargo run --offline -p ude-vectorize -- input.png \
  --out scene.json \
  --svg scene.svg \
  --tolerance 15 \
  --min-area 20 \
  --max-dimension 650
```

## 实测

输入：650×500 围巾 crop

```text
objects   298
paths     312
regions   300
size      650×500
```

输出：

```text
vector-scene.json
vector-scene.svg
```

SVG 可被浏览器渲染，区域是原生 path，不是 raster。

## 库 API

```rust
let scene = ude_vectorize::vectorize(
    path,
    &VectorizeOptions {
        tolerance: 15.0,
        min_area: 20,
        max_objects: 300,
        max_dimension: 650,
        simplify: 1.2,
    },
)?;
```

## 边缘 detail 层

色块稳定但细边缘会丢；`--edges` 增加独立边缘 path：

```bash
--edges --edge-percentile 0.995
```

实测 650×500 围巾：

```text
base objects  1200
edge objects   141
total         1341
```

现在边缘 detail 复用 `lineart.rs` 的思路：local contrast → skeletonize →
trace skeleton → smooth → RDP → Catmull-Rom cubic → stroke。650×500 围巾输出
253 条 strokes，不再把边缘带填成黑块。

每条 stroke 带逐点颜色 profile（不再统一 #17161A），颜色从原图边缘像素采样。
参数：`--edge-threshold` 控制 local contrast 阈值；`--edges` 默认关闭。

`--good-min-area 12` 在 label 阶段吸收小 patch（VT 的 good_min_area 语义），
不是后处理删对象。围巾实测 paths 1214 → 1200，近白细线基本消失。

`--merge-diff 12` 再做相邻 label 的 union-find 合并（VT 的 merge_similar 语义），
颜色按面积加权重算。

`--underlay` 生成 layered masks：每个 region 先画一份 solid silhouette（无洞），
再画带 holes 的细节层。黑底渲染背景色缝消失，这是覆盖层，不是 bleed 补缝。

hole-only underlay 试过（只给带 holes 的 face），会将 scarf 从 4002 降到 2065，
但复杂衣服区域失去覆盖、出现大面积崩溃，已退回全量 underlay。

`--absorb-thin` 吸收“细长且偏暗”的 label 到邻接更亮色块（VT 的 thread-like
rejection 对应物），不动大面积衣服。scarf 实测 objects 4038 → 2522，黑锯齿
基本消失。

`--color-bits` 对应 VT 的 `color_precision_loss`：先量化 RGB，再做 region growing。
6 bit 更平滑；5 bit 细节损失明显，默认 8 bit（不量化）。

F1a layers：`layers=1706`，`coverage=325000/325000`，`uncovered=0`。
F1b hierarchical clustering：scarf 243 clusters，coverage 325000/325000，uncovered 0；
`--report-clusters` 可只读验证，不接生产。

mosaic 区域输出 `gradient`：逐通道最小二乘平面拟合求颜色变化方向；
端点颜色取真实像素两端 20% 区域均值，避免外推。色差 >=18 才输出。

`--boundary-lines` 从共享 segment 生成强色块边界 stroke（色差 >=60），
不再用随机 skeleton。线宽固定 1.0，方向/颜色与色块一致。

L1-L7 数据层已实现，但生产接入已回退：area absorb 到 300 层会吸收发丝/
衣服细节，质量退化。`--frontend hierarchical` 仍走旧 hierarchical 聚类
（约 1426 objects / 713 layers）。L6 closed ring 修复保留。

P0 预处理：`--smooth guided` 默认开启（A/B +0.32 dB）；
`--smooth bilateral` 失败保留实验。

线条层：`--line-layer` 显式开启，从**平滑前原图**提取，
输出 `<g id="lines">`；每条线带 `widths` 和可变宽 outline cubic。
默认开启。线/边界判据：中心比两侧暗或亮，且两侧颜色相似。
线层在最高 1200px 原图尺度提取，再缩放到输出；线色按原图采样。
1600px debug 会超时；900px 会丢细排线。
line_chain 端点/切线合并已实现；线谷判据实验失败已回退。
连续色场原型：`--mesh-preview` 是整图 mesh，验证过但会糊。
现在正确单位是**组件**：`--component-preview out.png --mesh-cols 12 --mesh-rows 12`
每个 component 只在自己的 mask 内插值，组件边界锐利，内部平滑。
scarf 实测 207 components，无跨组件混色。

mosaic contour 再做 corner-preserving Chaikin；随后从最终 contour 点生成
corner-aware cubic。64×64 三色块直角不变；scarf 边界更顺。

关键修正：cubic 必须从**组装后的 contour points**生成，不能把各 segment 的
curve 序列直接拼到 contour，否则端点会跳变、直角会被磨圆。

## 原生 stacked / cutout

`--hierarchical stacked|cutout|mosaic`，默认 `stacked`：

```text
stacked  清除 holes，按 containment depth 从后往前覆盖
cutout   保留 holes，每块独立
mosaic   segment graph + shared lattice（实验，见 vtracer-mosaic.md）
```

原生 stacked 已实现，不依赖 VTracer。mosaic 已接 segment graph：
64×64 三色块输出 4 objects / 7 paths 正确；scarf 输出 2029 objects / 2084 paths，
shared segment 只拟合一次，黑底仍有少量暗线，暂作为实验模式。

## 线条 × 色块联合

`--edges` 下先算 skeleton strokes，再：

```text
1. strokes 栅格化为 region-growing barrier
2. 色块在 barrier 前停止，边界与线条对齐
3. 色块边界反过来给 stroke 打 support
4. support < min_stroke_support 的纹理线丢弃
```

实测 650×500 围巾：253 strokes → 245（低 support 过滤 8 条）。

色块轮廓还会吸附到最近 stroke：

```text
snap radius 2.5px
point = 0.55 * region_point + 0.45 * nearest_stroke_point
```

这就是线条和色块的第二次互相约束。仍是单轮，不是交替收敛。

## 当前限制

```text
stroke 仍是单色 profile 近似；没有 width profile / gradient 对象
没有渐变/描边属性
没有 component hierarchy
没有 UDE LayerSpec 适配层
```

这是第一版可测试组件；下一步：

```text
1. soft mask → SDF → 0.5 iso-contour
2. fill / gradient / stroke 属性
3. componentId / parent / z
4. 输出到 UDE VectorScene
```
