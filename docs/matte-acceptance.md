# Matte / Boundary 原理验收协议

> 目的：证明“连续 alpha 边界”相对“硬 label 边界”有**结构性优势**，而不是靠调参。
> 规则：先冻结策略，再跑实验；不过门就回退结构，不修局部参数。

## 假设

```text
H1：同一图像、同一 trimap/预算下
    连续 alpha 0.5 等值线
    比硬 label 边界 + 事后拟合
    边缘更准、更连续，且矢量质量不降。
```

零假设：

```text
H0：两者无显著差异，或 alpha 边界更差。
```

## 结构性优势怎么判定

不是“某张图某个指标更好”，而是下面五条同时成立：

### 1. 多图 Pareto

```text
至少 3/4 张图
在边缘、颜色过渡、拓扑、节点数中
至少两项变好，且没有一项显著变差
```

### 2. Scaling

```text
提高分辨率 / trimap 质量 / 计算预算
新结构的误差下降斜率 > 旧结构
旧结构饱和，新结构还能继续下降
```

这是“上限空间”的可测形式。

### 3. Ablation

```text
去掉 alpha / 连续边界 / 共享 segment
性能显著下降
```

如果去掉核心机制仍然一样好，说明优势来自拟合器或调参，不是结构。

### 4. Stress

```text
细结构、凹形、低对比、渐变、半透明
新结构失败得更少，或失败模式可结构性修复
```

### 5. 失败模式

```text
参数优势：换图就退步，靠单图调参
结构优势：错误类型减少，剩余错误有明确机制
```

## 禁止的单点结论

```text
只看颜色更鲜艳
只看色块更完整
只看一张图
只看一个指标
看到一处变好就下结论
```

必须同时报告：

```text
边缘连续性
颜色过渡
拓扑/洞
节点数
跨图方差
```

参数更好可能只是局部环境适配；结构优势必须跨图、跨预算成立。

## 实验 A：合成 ground truth

固定图集：

```text
圆 / 椭圆
凹形（C、U）
细结构（1–3px 线）
软渐变边界
半透明边缘
```

指标：

```text
alpha IoU
boundary Chamfer (px)
concavity/thin preservation
```

过门：

```text
alpha IoU >= 0.98
Chamfer <= 0.5px
凹形/细结构不丢
```

## 实验 B：真实图固定 trimap

图集：

```text
lineart
color-sea3
scarf
color-book
```

要求：

```text
trimap 固定，不由亮度阈值自动生成
同一张图 baseline/candidate 共用
```

Baseline：

```text
现有 label/mosaic 边界
```

Candidate：

```text
alpha 0.5 contour + 同一拟合预算
```

指标：

```text
边界 Chamfer
edge F1
4× 目视
```

过门：

```text
Chamfer 改善 >= 30%
edge F1 +5 点
至少 3/4 张不退步
```

## 实验 C：端到端矢量

```text
baseline path vs matte path
节点数
渲染 PSNR
4× 边缘
```

过门：

```text
PSNR 下降 <= 0.2
节点数不增加 >10%
边缘连续性目视更好
```

## 冻结规则

```text
所有参数用同一套 policy
不按图调 radius/threshold/palette
实验前写死阈值
失败只允许改结构，不允许改单图参数
```

## 失败处理

```text
A 失败：alpha/contour 表示不成立 → 回退
B 失败：连续边界的结构优势不成立 → 不接 vectorize
C 失败：端到端无收益 → 保留旧管线
```

失败记录进 [rejected.md](rejected.md)，不进入局部优化。

## A 结果（合成，128px，坐标修正后）

问题根因不是拟合参数，而是坐标约定：
alpha 样本在像素中心 `(x+0.5,y+0.5)`，iso-contour 却输出整数坐标。
修正后：

```text
fixture      IoU     Chamfer  loops  dropped
circle       1.000   0.178    1      0
ellipse      1.000   0.196    1      0
concave_c    1.000   0.066    1      0
thin         1.000   0.093    1      0
```

判定：

```text
IoU >= 0.98       4/4 过
Chamfer <= 0.5px  4/4 过
A：PASS
```

## B 首轮（真实图 color-photo）

固定 selection + 窄带 trimap，原图梯度支持度：

```text
边界                  mean gradient  top-10% 命中
硬 selection 边界       1.59           99.7%
当前 vector baseline    0.56           86.4%
matte 边界              1.25           98.7%
```

判定：

```text
matte 赢 vector baseline
但没有赢硬 selection 边界
```

因此 B 记为 **PARTIAL**，不宣称结构优势。

## 当前状态

```text
A：4 fixture，IoU 过；Chamfer 2/4 过，凹形/细线 0.501/0.505 → PARTIAL
B：matte 赢 vector baseline，未赢硬 selection → PARTIAL
C：未接 vectorize → 未过门
```

结论：**当前只能算 feasibility，不是 principle validated。**
