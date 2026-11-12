# ude-vectorize：独立矢量组件

独立于 MCP / agent / PM 的 raster → 可编辑矢量组件。

## 当前管线

```text
原图（默认不缩放）
→ guided 保边平滑
→ 可选 palette k-means 量化
→ hierarchical / regions 聚类
→ area absorb / merge_similar
→ mosaic graph / faces
→ shared contour cubic
→ background / subject / lines 三层
→ SVG / .udep / PSD
```

关键默认：

```text
--max-dimension 0   原图，不缩图
--smooth guided     P0 保边平滑
--line-layer        默认开启
```

## 预设

### `--preset lineart`

```text
palette 4
good_min_area 300
merge_diff 100
guided radius 8 / eps 400
line layer on
max_objects >= 2000
```

适合黑/白/红硬边线稿。

### `--preset color`

```text
palette 0
good_min_area 30 / merge_diff 30
guided radius 4 / eps 100
geometric on / fit_epsilon 0.5
line layer on
```

适合彩色平涂/插画。color-book PSNR 28.69（base 28.70），
outer 点 -65%；color-sea 25.45（base 25.49），点 -51%。

### `--preset sketch`

```text
palette 0
good_min_area 30
merge_diff 30
guided radius 4 / eps 100
line layer on
```

适合浅灰铅笔线稿；palette 4 会把浅线压没。

## 实验：pixel 前端

```bash
--frontend pixel
--palette-colors 24
--good-min-area 50
--merge-diff 30
--geometric --fit-epsilon 2.0
```

流程：

```text
调色板量化
→ 每像素单元
→ 同色 4 邻接 union
→ 小区域吸收
→ 大容差图元简化
```

特点：边缘更整、更图形化；颜色/细节会丢，PSNR 21–22（color-book），
复杂卷发/缎带会被并掉（color-sea3 PSNR 21.3 vs preset color 32.25）。
不适合高保真。保留为实验前端，不替换 `--preset color`。

## 输出

```bash
ude-vectorize input.png \
  --out scene.json \
  --svg scene.svg \
  --udep-out scene.udep \
  --preset lineart
```

```text
scene.udep    canonical 工程（CBOR shot section，1.1 MB 级）
scene.svg     预览 / 分发
scene.json    debug，不是 canonical
```

`.udep` 中 Document 为 schema v4：

```text
3 个顶层 Layer：
  background
  subject
  lines
每个 Layer 1 个 compound PathSpec + N 个 VectorSubpath
没有 children
```

## 实测

红线稿 1672×2508：

```text
objects   560
strokes   2000
regions   280
coverage  4193376 / 4193376
.udep     约 1.1 MB（动态点数预算）
```

scarf 650×500 默认：

```text
objects   452
strokes    53
layers    226
coverage  325000 / 325000
```

## 拟合容差

```text
fit_epsilon       lineart 0.8px / color 0.5px
RDP 下限          0.4px
圆弧残差          max(0.6, 1.5 * fit_epsilon)
直线合并误差      <= fit_epsilon
圆弧合并          同圆心 <= 2 * fit_epsilon，半径差 <= 2 * fit_epsilon
圆弧最小弦长      4px
小图形椭圆先验    短边 <= 12px，椭圆残差 <= max(0.7, 1.5 * fit_epsilon)
```

容差是**绝对像素值**，不随图形尺寸缩放；短边 <10px 时边界
只有几个像素采样，拟合无法恢复不存在的曲率。

## 关键参数

```text
--palette-colors N       k-means 调色板量化
--good-min-area N        小区域吸收
--merge-diff N           相邻 label 合并
--smooth guided          保边平滑
--line-layer             独立线层
--ude-point-budget N     UDE 路径点数预算，默认 120000
--fit-epsilon N          mosaic segment 拟合误差，默认 0.8
--contour-smoothing N    contour 平滑次数，默认 2
--geometric              图元拟合（直线/圆弧/三次）；preset lineart 默认开启
--subpixel               梯度峰值亚像素边界修正；默认关，结果不稳定
--region-denoise         两遍区域降噪（预分割→降噪→重分割）；默认关
--edge-refine            共享 segment 梯度脊线亚像素修正；默认关
--denoise-detail N       降噪后重采样回填高频，默认 0.25
--udep-out path          canonical 工程
--ude-out path           JSON debug
```

## 几何图元原型

`--geometric` 在边界→图形这一步替换：

```text
RDP anchors
→ 直线段吸附
→ 圆弧吸附（有符号 sweep，端点钉住）
→ 弯曲段 Catmull-Rom
```

红线稿对照：

```text
outer points  536,974 → 94,148（-82%）
outer curves  268,207 → 47,515（-82%）
PSNR          19.151 → 19.102
4× 放大边缘更连续
```

`preset lineart` 默认开启；其他模式默认关闭。
红线稿 preset：PSNR 19.073（base 19.151），outer 点约 -83%；
线层 outline 也走图元拟合，2000 条线 outline 9,075 点（base 9,572）。

## 小图形椭圆先验

短边 <=12px 的闭合小形状，若椭圆残差足够小，直接输出 4 段椭圆 cubic：

```text
color-book 小对象 230 / 730（短边 <10px）
PSNR 28.69 → 28.58（-0.11）
小眼睛/圆点边缘更连续
```

这是“图元先验”，不是继续描像素边；大形状不走这条路径。

## 共享边梯度修正

```text
每条 graph segment 只修一次
沿法线找亮度梯度脊线
端点固定
```

color-sea3：

```text
强度 1.0   30.28
强度 0.35  32.09
base       32.25
```

方向对，但收益不足；保留 opt-in，不默认。

## 区域自适应降噪实验

```text
按每个 label 的面积/颜色方差选半径
只在本 label 内平均，边界不跨区
低频降噪 → 2× 降采样 → 回采样 → 高频回填
```

color-sea3：

| detail | PSNR |
|---|---:|
| 0 | 30.79 |
| 0.25 | 31.21 |
| 0.5 | 31.55 |
| base | 32.25 |

两遍版本（预分割 → 区域降噪 → 重分割）：

```text
detail 0     26.49
detail 0.25  27.46
detail 0.5   28.98
base         32.25
objects      884 → 1134–1314
```

预分割用 region growing，最终用 hierarchical，两者区域不一致；
降噪后重分割反而制造新边界。保留 opt-in，不默认。

## 亚像素修正实验

`--subpixel` 沿轮廓法线找亮度梯度峰值，做亚像素偏移：

```text
color-sea  25.294 → 25.679 (+0.39)
color-book 28.403 → 28.058 (-0.35)
lineart    19.086 → 18.812 (-0.27)
```

结果不稳定：平滑彩图可能受益，硬边线稿会被推歪。默认关闭，
不进入 preset；需要按图类型判定后再启用。

## 线层

```text
平滑前原图
→ 线/边界判据（中心比两侧暗或亮，两侧颜色相似）
→ skeleton
→ 闭环边检测（避免无限循环）
→ 端点/切线链合并
→ EDT 逐点宽度
→ 可变宽 outline
```

线层现在是全原图提取，不再固定 1200px。

## 测试

```text
cargo test --offline -p ude-vectorize
43 passed
```

覆盖：

```text
聚类 / cut / label map
graph / faces / closed ring
线层三组 / 可变宽 outline
v4 PathSpec / .udep round-trip
PSD 相关 writer 在 ude-encode
```

## 当前限制

```text
1. 色块边缘仍有像素台阶
2. 复杂头发上线条偏密
3. SVG importer 未确认（仓库未发现）
4. UDE Studio 产品层弱
5. PSD 当前是栅格层，不是矢量智能对象
```

历史实验（half-edge、SDF、VTracer 逐位复刻）见
[vectorize-checklist.md](vectorize-checklist.md) 和
[architecture.md](architecture.md) 的 changelog，不放在本页当现状。
