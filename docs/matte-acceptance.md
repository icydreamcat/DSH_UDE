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

> 基本纪律见 [development-discipline.md](development-discipline.md)。

## 视觉优先（开发阶段）

开发阶段必须先看，不是先读 PSNR/Chamfer：

```text
源图
叠加 contour
2× / 4× 局部
脸 / 头发 / 缎带 / 洞 / 袖口
```

参数只是 guardrail，不是结论。

当前 color-sea3 叠加图暴露的问题：

```text
轮廓主要跟着亮度边界走
黑发/黑帽被当背景
脸和袖子上出现不属于物体轮廓的直线
外层剪影/裙摆缺失
```

这不是“再调一个阈值”能修的，说明当前 trimap/alpha 还没有表达物体边界。

禁止：

```text
只看 loops/points/PSNR 就下结论
看到某一处变好就宣布有效
用参数表替代亲眼看图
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

## 当前状态

```text
A：仅合成圆，未覆盖凹形/细结构/渐变 → 未过门
B：未做固定 trimap 对照 → 未过门
C：未接 vectorize → 未过门
```

结论：**当前只能算 feasibility，不是 principle validated。**
