# 共享边界 / Planar Partition

> 白缝的根因是拓扑，不是 bleed 参数。
> 当前每块色块独立 contour；平滑、支持度、吸附各自移动边界，相邻侧不再重合。

## 错误模型

```text
region A contour ──独立平滑──┐
                              ├── 白缝
region B contour ──独立平滑──┘
```

增加 `bleed` 或同色 `stroke` 只是让两侧重叠，属于遮羞布，不是共享边界。

## 正确模型

```text
label map
→ 共享 boundary graph
   edge 带 leftLabel / rightLabel
→ 每条 shared edge 只平滑一次
→ 两侧 face 使用同一组坐标
→ 无白缝
```

## 关键约束

```text
1. 一条边界只有一个几何表示
2. 两侧 region 不能各自再平滑
3. 平滑/吸附操作作用在 shared edge 上
4. face 只负责引用 edge，不复制坐标
```

## 实现路线

```text
1. 从 label map 提取 boundary segments
2. 构建 half-edge / face graph
3. 在 shared edge 上做 Laplacian/Chaikin
4. 按 face 组装 path
5. 线条 support/snap 也作用在 shared edge
6. 最后拟合 cubic
```

## 验收

```text
相邻 region 边界坐标完全一致
渲染无背景白缝
线条 support 和 region boundary 指向同一 edge
```

在完成前，不再用 bleed/stroke overlap 冒充“无缝”。
