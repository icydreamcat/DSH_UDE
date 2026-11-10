# 外部矢量化基线：VTracer / Potrace

同一张 650×500 scarf crop，对比我们的独立 contour 与成熟工程。

![baseline comparison](<D:/DSH_UDE/output/reference-analysis/observation-benchmark/compare-baselines.png>)

## 数据

| 方案 | paths | SVG 大小 | 白缝 | 备注 |
|---|---:|---:|---|---|
| ours（SDF+snap） | 1552 | 318 KB | 严重 | 1200 objects，独立 contour |
| VTracer stacked | 621 | 268 KB | 无 | 分层覆盖，避免挖洞 |
| VTracer cutout | 281 | 163 KB | 少量 | 独立 cutout，路径最少 |
| Potrace（单层 mask） | 53 | 16 KB | 无 | 只测二值 mask，不测彩色 |

## 结论

### 1. 白缝是 cutout 拓扑问题

VTracer README 直接写了 cutout 模式：

> shapes do not share boundaries perfectly, but have seams.

stacked 模式通过层叠覆盖避免这个问题。我们现在的每区域独立 contour，本质就是 cutout，而且平滑/吸附让缝更大。

### 2. 我们过分割

```text
ours           1200 objects / 1552 paths
VTracer stacked 621 paths
VTracer cutout  281 paths
```

当前 `max_objects=1200` 和 tolerance 10 把大量小色差切成独立对象；对象越多，独立边界越多，缝越多。

### 3. Potrace 的强项是单层轮廓

Potrace 在单张二值 mask 上只用 53 paths 就得到干净轮廓；彩色图需要按颜色分层分别跑。

## 采用顺序

```text
第一优先：stacked 分层覆盖
  先保证无白缝，允许后层覆盖前层

第二优先：降低对象数
  color precision / layer difference / merge small regions

第三优先：cutout 才需要 shared boundary graph
  如果必须每个 region 独立，再做 half-edge/face

曲线质量：Potrace 单层拟合
  按颜色层跑，不进实时主路径
```

## 原生 stacked 复测

按 VTracer 原理实现原生 stacked（清 holes + depth 排序 + 覆盖），
650×500 围巾仍然有白缝。原因不是 holes，而是独立 contour 不相交；
黑底实验里缝变成黑色，确认是背景透出。

结论：stacked 只能解决“挖洞”，不能解决“独立边界不重合”；
原生版本还需要一张真正的 coverage base 或 shared boundary。

## 参考

- [VTracer](https://github.com/visioncortex/vtracer)
- [Potrace](https://potrace.sourceforge.net/)
- [ImageTracer.js](https://github.com/jankovicsandras/imagetracerjs)
- [AutoTrace](https://github.com/autotrace/autotrace)
