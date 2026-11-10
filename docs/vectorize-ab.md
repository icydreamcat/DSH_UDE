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

## 已有 A/B

| 版本 | 变动 | objects | PSNR | 结论 |
|---|---|---:|---:|---|
| baseline | 旧 hierarchical | 482 | 26.24 | 基线 |
| + edges | 加 skeleton/边界线 | 1426 | 25.46 | 细节换 PSNR，需视觉验收 |
| L1-L7 生产 | tree cut0 + area absorb | 220 | 23.38 | 明显退步，已回退 |
| cut 300 + absorb | L1-L7 300 层 | 220 | 23.38 | 细节被吸收 |
| VT stacked | 外部基线 | — | 23.90 | 参考 |
| VT cutout | 外部基线 | — | 23.83 | 参考 |

结论：

```text
L1-L7 全员接入：退步 2.86 dB，拒绝
edges：退步 0.78 dB，但补线，单独验收
VT PSNR 也不是最高；PSNR 不能单独当质量门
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
