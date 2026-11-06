# Mask System — 当前实现与缺口

> 状态：**后端基础实现，生产层未完成**。用户说“蒙版没做”指的是没有可用的蒙版工作流；仅存在 `MaskSpec` 不等于功能完成。

## 已实现

```text
MaskSpec::Rect   x/y/w/h + corner_radius + feather + invert + opacity
MaskSpec::Ellipse
MaskSpec::Path   polygon points + feather/invert/opacity
Layer.mask       static mask
Layer.mask_keys  keyed mask snapshots
Effect/Filter scope mask
GPU + CPU mask pass
```

限制：

```text
path keyframe 只支持同 shape/同点数插值
mask 坐标是文档像素坐标
没有 mask editor
```

## 未完成（P0）

| id | item | acceptance |
|---|---|---|
| M1 | mask editor UI | 创建/选择/拖动 handles/feather handle/删除 |
| M2 | add/subtract/intersect | 两个 mask 组合结果可预览 |
| M3 | per-effect scope UI | 选图层 → 选效果 → 画 scope → 预览 |
| M4 | alpha matte / luma matte | 用上层 alpha/luma 裁切下层 |
| M5 | track matte | 上层作为下层 matte，可切换 alpha/luma |
| M6 | adjustment layer + mask | 调整层只影响下方/带 mask |
| M7 | mask from channel/asset | 用图像 alpha/luma 生成 mask |
| M8 | mask transform/link | mask 跟随 layer transform，或独立 |
| M9 | mask tracking | 跟踪目标/点，keyframe 自动 |
| M10 | mask copy/paste/duplicate/invert | UI/命令 |
| M11 | matte export | 导出 alpha matte 序列/单帧 |
| M12 | mask overlay/QA | overlay、onion、mask-only 视图 |
| M13 | mask boolean topology | 不同点数 path 布尔/插值策略 |
| M14 | DSH mask panel | 与 plugin panel 集成 |

## 数据模型约束

```text
mask 在 layer local 坐标还是文档坐标必须明确
feather 是像素还是归一化必须明确
mask 与 effects 的顺序：content → effects → layer mask → composite
scope：after = before + (effected - before) * mask
```

当前实现按文档像素坐标；UI 需要显式显示。

## 验收

```text
1. 一个图层上两个 mask，add/subtract 可切换
2. feather 拖拽实时预览
3. 一个效果只作用在 mask 内
4. 上层 alpha 作为下层 track matte
5. mask 可 keyframe，预览与导出一致
6. 不手写 JSON 就能完成以上操作
```

## 依赖

- [dsh-plugin-panel.md](dsh-plugin-panel.md) M13/panel
- [architecture.md](architecture.md) §2.2.4
- [master-backlog.md](master-backlog.md) §B
