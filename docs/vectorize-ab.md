# 逐层 A/B 测试

> 规则：固定输入、固定上游、一次只换一层。
> 整条链路替换不算测试。

## 固定基线

```text
source: scarf-crop.png 650×500
base: 旧 hierarchical frontend + mosaic + underlay
      good_min_area 30 / merge_diff 30
      no edge strokes
```

基线结果：

```text
objects   482
PSNR      26.24
coverage  325000 / 325000
```

## 本轮 A/B（脚本固定参数）

`tools/dev/vectorize-ab.py` 生成；PSNR 是渲染截图 vs 原图，只用于相对比较。

| variant | objects | paths | layers | coverage | PSNR |
|---|---:|---:|---:|---:|---:|
| baseline（旧 hierarchical + mosaic + underlay） | 414 | 418 | 207 | 325000 | 25.82 |
| L1-L3 tree | 696 | 716 | 332 | 325000 | 25.82 |
| L4-L5 stacked | 418 | 418 | 209 | 325000 | 23.52 |
| L6 legacy fit | 406 | 406 | 208 | 325000 | 25.58 |
| L7 evenodd | 418 | 422 | 209 | 325000 | 25.97 |
| F8 edges | 416 | 421 | 208 | 325000 | 25.90 |
| P0 guided | 412 | 415 | 206 | 325000 | **26.14** |
| P1 no merge | 432 | 440 | 216 | 325000 | 25.73 |
| P2 boundary lines | 416 | 420 | 208 | 325000 | 25.93 |
P2 boundary chains（强边界链） | 450 | 452 | 225 | 325000 | 25.67（baseline 26.18，拒默认） |
| P3 no underlay | 207 | 212 | 207 | 325000 | 25.57 |

P0 guided 是唯一明确正收益（+0.32 dB），已设为默认。

结论：

```text
P0 guided：26.14 > baseline 25.82，启用
P1 关 merge：25.73，退步，保留 merge
P2 boundary lines：25.93，略升，保留可选
P3 关 underlay：25.57，明显退步，保留 underlay
L4-L5 stacked：23.47，拒绝
L1-L3 tree：25.71，暂无收益
L6 legacy fit：25.92，和 segment fit 接近，保留架构版
L7 evenodd：25.89，待 holes 视觉验证
```

PSNR 不能单独当质量门，但足以否掉明显退步的整链替换。

## 历史结论更正（2026-11-13）

以下旧结论**不再作为依据**，避免继续误导：

### 1. “geometric 点减少 82–88% = 质量提升”

错误。

```text
点减少是真的
但 lineart 的灰阶排线、发丝层次被抹平
VTracer/旧管线在边缘/过渡上仍更好
```

证据：`history-lineart.png`、`history-hair.png`。

### 2. “color preset PSNR 持平 = 保真持平”

错误。

```text
PSNR 受背景/合成方式影响
VTracer 的云/衣服颜色过渡更连续
我们曾有锯齿/色带/黑色碎线
```

证据：`compare-current-vt.png`。

### 3. “pixel 前端失败 = 用户方向不成立”

错误。

```text
当时测的是 exact RGB + 小容差
不是用户说的大容差 + 图形简化 + 渐变
```

即使后续大容差也失败，也只能否定那个实现，不能否定方向。

### 4. “loops/points 干净 = matte 边界正确”

错误。

```text
loops 17 / points 1095 看起来干净
叠加图显示轮廓跟亮度边界
黑发被当背景
脸/袖出现不存在的直线
```

证据：`history-recent.png`、`sea3-matte-face-2x.png`。

### 5. “颜色更完整/鲜艳 = 新算法更好”

错误。

```text
旧算法在边缘连续性和颜色过渡上更好
我们拿可编辑性/覆盖度指标去证明保真
```

### 结论保留条件

```text
任何矢量质量结论必须同时有：
- 源图/裁剪叠加
- baseline 同预算
- 边缘/过渡/细节分轴
- 不用单图单指标
```

## 几何图元多图对照

`--geometric`（preset lineart 默认开启）对同一分割结果替换边界→图形：

| 输入 | 模式 | PSNR | outer points | outer curves |
|---|---|---:|---:|---:|
| lineart | base | 19.15 | 536,974 | 268,207 |
| lineart | geo | 19.07 | 93,072 | 47,000 |
| color-sea | base | 25.49 | 158,218 | 78,549 |
| color-sea | geo | 25.11 | 42,030 | 21,189 |
| color-book | base | 28.70 | 137,122 | 68,196 |
| color-book | geo | 27.55 | 25,604 | 12,906 |
| scarf | base | 26.06 | 60,276 | 29,933 |
| scarf | geo | 25.89 | 17,706 | 8,927 |
| line-soft | base | 18.56 | 87,804 | 43,641 |
| line-soft | geo | 18.49 | 11,606 | 5,856 |

结论：

```text
点/曲线减少 70–87%
PSNR 下降 0–0.38
4× 边缘更连续
color-sea PSNR 持平
```

因此 geometric 只进 `preset lineart`，不全局默认。

蓝色复杂图 color-sea3：

| 模式 | PSNR | objects | outer points | 视觉 |
|---|---:|---:|---:|---|
| preset color | 32.25 | 884 | 67,424 | 卷发/缎带完整 |
| pixel palette48 fit2.5 | 21.31 | 401 | 6,290 | 卷发/缎带并掉，袖子黑洞 |
| pixel palette96 fit0.5 | 21.46 | 620 | 7,759 | 细节略回，但拓扑仍错 |

结论：大容差不是通用解；复杂卷发/缎带会被当作同色块合并。
下一步必须按组件复杂度自适应，而不是全局 2.0–2.5px。

pixel 前端（palette64 + fit 2.0）：

```text
color-book PSNR 21.66
objects 438，outer points 5,261
视觉更整/更图形化，但偏色、细节丢失
→ 实验模式，不进 preset
```

小图形椭圆先验：

```text
color-book 28.69 → 28.58（-0.11）
短边 <10px 对象 230/730
目的：小眼睛/圆点走图元，而不是像素边
```

亚像素实验：

| 输入 | base | +subpixel |
|---|---:|---:|
| color-sea | 25.294 | 25.679 |
| color-book | 28.403 | 28.058 |
| lineart | 19.086 | 18.812 |

结论：不稳定，保持 opt-in，不进 preset。

彩色几何容差：

```text
fit 0.8：过度合并，PSNR 降 0.38–1.15
fit 0.5：PSNR 与 base 持平，点 -51~65%
→ 彩色用 --preset color，线稿用 --preset lineart（0.8）
```

矢量局部实验：

```text
fit 0.8 / smooth 2：PSNR 19.15，头发/脸部基线
fit 0.35 / smooth 3：PSNR 19.04，视觉几乎一样
line max 800/1200/2000：头发差异很小
→ 当前瓶颈不是拟合精度/线数量，而是色块模型本身
```

## 逐层测试矩阵

| 层 | 只改什么 | 指标 | 通过条件 |
|---|---|---|---|
| L1 ClusterTree | 聚类树替换 flat labels | label 数/覆盖率/PSNR | 覆盖 100%，PSNR 不降 >0.5 |
| L2 LayerMask | cut/area 规则 | 层数/最大层占比/PSNR | 无大面积单色 |
| L3 LabelMap | provenance/topmost | 与 L2 一致/覆盖 | 100% |
| L4 Graph | unit vs segment | segment/edge 数/闭合 | 8×8 几何全过 |
| L5 Face | island/winding | face/contour 闭合 | 无开放 contour |
| L6 Fit | closed ring/RDP | 端点/Hausdorff/矩形 | 不退化 |
| L7 Compose | nonzero/evenodd | 黑底缝/PSNR | 无背景缝 |
| F8 Lines | edges on/off | 边缘 F1/PSNR/视觉 | 线改善且不崩 |

## 测试工具

建议加 `vectorize-ab`：

```text
输入：source + variants.toml
输出：
  JSON metrics
  rendered PNG
  side-by-side
  PSNR / edge F1 / coverage / objects
```

在工具完成前，手工 A/B 必须记录到本文件，不再“整体感觉”。

## 下一步

```text
1. 冻结 baseline 参数
2. L1 单独接，PSNR 不降 >0.5 才保留
3. L2 单独接
4. ...
5. 只有所有单层过，才允许整链合并
```

不允许再：

```text
把 L1-L7 一起换掉
用层数目标牺牲细节
用 PSNR 单独决定线描
```
