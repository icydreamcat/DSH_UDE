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
| F8 edges | 410 | 414 | 205 | 325000 | 25.75 |

结论：

```text
L4-L5 stacked：PSNR 明显退步，mosaic 保留
L6 segment fit：25.82 > legacy 25.58，保留
L7 evenodd：25.97 > nonzero 25.82，但要看 holes/视觉再决定
L1-L3 tree：PSNR 持平，objects 更多，暂无收益
F8 edges：25.75 略低，细节换像素，单独视觉验收
```

PSNR 不能单独当质量门，但足以否掉明显退步的整链替换。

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
