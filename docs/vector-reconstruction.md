# 矢量重建 / Vector Reconstruction

> 这是 UDE 的主路线，取代“手绘流程”。
> 目标不是仿手绘，也不是像素级复制，而是把 raster 变成**可控、可拆解、可再次运用**的矢量场景。

## 产品定义

输入：

```text
一张参考图
```

输出：

```text
原生矢量对象
  路径 / 区域 / 洞
  纯色 / 渐变 / 描边
  父子层级
  组件标记
  可编辑 ID
```

不是：

```text
一张被描了一遍的图
一层不可拆的图像
```

## 核心指标

```text
可控      每个对象能选中、移动、改色、改形
可拆解    区域/组件/层级独立，不烘焙
可重建    能重新组合成新构图
可理解    componentId / semantic / 数据元
```

视觉相似度只是 guardrail，不是唯一目标。

## 管线

```text
原图
→ soft segmentation
   L + chroma 梯度
   soft mask
   SDF
   0.5 iso-contour
→ 区域矢量化
   outer path + holes
   fill / gradient
→ 层级与组件
   componentId / parent / z-order
→ 可选线稿
   只作为描边或细节层，不是质量门槛
→ UDE 场景
   effects / filters / animation / export
```

## 与手绘流程的区别

```text
手绘流程
  线稿 → refine → 填色
  依赖模型画线/选线
  当前不可稳定交付

矢量重建
  区域 → 平滑边界 → 原生 path
  线稿可选
  重点是可编辑结构
```

手绘流程降级为实验，不再是产品主路径。

## 数据模型

```json
{
  "objectId": "region-0042",
  "componentId": "scarf",
  "kind": "path",
  "path": {
    "outer": [[x,y], ...],
    "holes": [[[x,y], ...]]
  },
  "fill": "#4A90C2",
  "gradient": null,
  "parent": "component-scarf",
  "z": 12,
  "confidence": 0.86
}
```

所有对象必须是原生 `LayerSpec`，可被 UDE 工具直接编辑。

## 验收

```text
1. 无 raster layer
2. 区域可单独选中
3. 层级可拆
4. 边界平滑
5. 颜色/渐变可改
6. PM 能在新构图中复用对象
```

## 下一步

```text
1. soft edge / SDF 已从原图跑通
2. 做 0.5 iso-contour
3. 区域 path + holes
4. component 层级
5. 原生场景组装
6. 拒绝回到手绘选线/描图
```
