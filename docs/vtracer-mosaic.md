# VTracer Mosaic：源码结论与本项目清单

> 只读参考，不复制代码。VTracer 是 Rust 工程，但 UDE 需要原生接入自己的
> Document / Layer / 工具链，不能直接 vendoring。

参考：

- [vtracer](https://github.com/visioncortex/vtracer)
- [mosaic.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic.rs)
- [graph.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/graph.rs)
- [face.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/mosaic/face.rs)
- [compose.rs](https://github.com/visioncortex/vtracer/blob/main/crates/vtracer/src/compose.rs)

## 源码事实

`compose.rs` 有两种 compositing：

```text
Stacked  每个 layer 独立闭合轮廓，按画家顺序叠
Mosaic   seam-free tessellation，共享边界几何
```

`mosaic.rs` 的管线：

```text
LabelMap
→ BoundaryGraph
→ faces
→ fit each shared segment once
→ compose
```

关键约束：

```text
每条 boundary curve 只存在一次
相邻两个 region 引用同一拟合几何
一个正向、一个反向，反转是精确的
```

`LabelMap`：

```text
每个像素一个 region id
OUTSIDE 哨兵表示图片外/透明
先 merge_similar（颜色相近的相邻 region union-find 合并）
再建 boundary graph
```

`graph.rs`：

```text
像素角点晶格 0..=W × 0..=H
单元边只在 label 不同处存在
degree>=3 的角点是 node
node 之间是 maximal segment
segment 带 left/right label
```

`face.rs`：

```text
沿“region 保持在左侧”的 successor 走
outer/hole winding 自动相反
用 nonzero 填充，不额外做 containment
同一个 region 的 disjoint island 分成不同 face
```

## 我们的失败原型

尝试过：

```text
每个 island 的像素边界 loop
+ 全部晶格顶点全局 Laplacian 平滑
```

结果：

```text
objects 2529
paths   3207
大量白块/碎片
```

失败原因：

```text
没有真正的 boundary graph
没有 junction node / maximal chain
没有 left-region successor face
把 loop 当 face，holes/nesting 仍然错
```

已撤出主线，不保留坏默认。

## 第一版原生 half-edge

已实现：

```text
LabelMap
→ unit boundary half-edge（每条边界只建一次）
→ left-region successor（right/straight/left）
→ face loops
→ 全局晶格顶点 Laplacian（两侧共享坐标）
```

实测 650×500 围巾：

```text
objects 1200
paths   1214
holes   14
```

比伪 Mosaic 的 2529 objects / 3207 paths / 白块碎片稳定得多。
但画面仍有白色细线；黑底实验确认其中一部分是背景透出，另一部分是
近白抗锯齿 region，尚未完全归并。

## 原生实现清单

```text
[x] dense LabelMap + OUTSIDE
[x] 像素角点 unit boundary half-edge
[x] left-region successor 追 face
[x] 每个 face 的 outer + holes
[x] 全局晶格顶点平滑（两侧共享坐标）
[ ] 颜色相近邻接 region 完整 union-find 合并
[ ] degree>=3 junction / maximal chain（当前是 unit-edge 版）
[ ] 近白抗锯齿 region 完全归并
[ ] 黑色背景零透缝
[ ] 相邻 face 共享边坐标逐点相等测试
```

在清单完成前：

```text
不使用 stacked 冒充无缝
不使用 bleed/同色 stroke 补缝
不把 pixel loop 叫 mosaic
```
