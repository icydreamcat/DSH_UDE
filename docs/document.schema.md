# UDE 文档数据模型（Document v4）

`Document` 保存主合成、预合成、素材引用和扩展字段。文档版本由 `schema_version` 标识，与引擎版本及 `.udep` 容器版本分别管理。命令历史、作业和修订号由服务层维护。

字段定义见 [Rust 数据类型](../engine/crates/ude-core/src/document/types.rs)，版本常量见 [document.rs](../engine/crates/ude-core/src/document.rs)。下例可以直接用于[单帧渲染](../engine/README.md#单帧渲染与重复测量)。后续代码块分别展示局部字段。

## JSON 示例

```json
{
  "schema_version": 4,
  "meta": {
    "title": "Layer mask and scoped shadow",
    "author": "",
    "created_at": "2026-10-19",
    "updated_at": "2026-10-19"
  },
  "composition": {
    "id": "comp-1",
    "name": "Untitled",
    "canvas": { "width": 800, "height": 600, "background": "#F2F2EC" },
    "duration": { "frames": 1, "fps": "30/1" },
    "layers": [
      {
        "id": "band",
        "name": "band",
        "visible": true,
        "kind": "rect",
        "x": 80.0, "y": 120.0, "w": 640.0, "h": 220.0,
        "fill": "#20241C",
        "opacity": 1.0,
        "blend": "normal",
        "transform": {
          "scale_x": 1.0, "scale_y": 1.0,
          "rotation": 0, "anchor_x": 0.5, "anchor_y": 0.5
        },
        "mask": {
          "shape": "rect",
          "x": 80, "y": 120, "w": 320, "h": 220,
          "feather": 8, "invert": false, "opacity": 1.0
        },
        "effects": [
          {
            "effect": {
              "type": "dropShadow",
              "color": "#000000",
              "opacity": 0.35,
              "angle": 135,
              "distance": 8,
              "size": 12
            },
            "scope": {
              "shape": "ellipse",
              "x": 80, "y": 120, "w": 640, "h": 220,
              "feather": 24, "invert": false, "opacity": 1.0
            }
          }
        ]
      }
    ],
    "filters": [
      {
        "filter": { "type": "filmGrain", "intensity": 0.12, "amount": 0.6, "seed": 1 },
        "scope": null
      }
    ]
  },
  "assets": [],
  "extensions": {}
}
```

## 顶层字段

| 字段 | 类型 | 必填 | 说明 |
|---|---|---|---|
| `schema_version` | integer | 是 | `4`，兼容性见下文 |
| `meta` | object | 否 | title/author/created_at/updated_at |
| `composition` | object | 是 | 主合成 |
| `precomps` | object | 否 | 按标识符索引的预合成 |
| `assets` | array | 否 | id/kind/relative_path/hash/width/height |
| `extensions` | object | 否 | 按名称保存扩展数据 |

## Composition

| 字段 | 类型 | 说明 |
|---|---|---|
| `id/name` | string | 合成标识符与名称 |
| `canvas` | object | width/height/background |
| `duration` | object | `{frames, fps}`；静态 `frames=1`，fps 用 `"30/1"` |
| `layers` | array | 最多 500 |
| `filters` | array | 画布滤镜序列 |
| `filter_keyframes` | object | 按属性路径索引的滤镜关键帧 |
| `audio_tracks` | array | 多轨 `{id, src, offset_frames, volume, envelope}`；旧 `audio` 仍可读 |

## Layer

| 字段 | 类型 | 说明 |
|---|---|---|
| `id/name` | string | 图层标识符与显示名称，标识符需唯一 |
| `visible` | boolean | 默认 true |
| `kind` | string | rect / ellipse / text / image / video / particle / path / scene3d / group / precomp |
| `x/y/w/h` | number | 文档像素；左上原点，y 向下 |
| `fill` | string | rect/ellipse 必填 |
| `opacity` | number | 图层不透明度，范围为 0 至 1 |
| `fill_opacity` | number | 内容填充不透明度，默认值为 1，与图层效果分别控制 |
| `blend` | string | 17 种混合模式 |
| `transform` | Transform | 缩放、旋转、斜切、透视和锚点，默认为恒等变换 |
| `timing` | object | `{ start_frame, end_frame? }`；不包含结束帧 |
| `text` / `image` / `video` / `particle` / `path` / `scene3d` | object | 按图层类型选择内容字段 |
| `children` | array | 组内子图层 |
| `precomp_id` | string? | 预合成引用的合成标识符 |
| `mask` | MaskSpec? | 图层透明度蒙版 |
| `effects` | array | `{ id, effect, scope? }` 或旧版未包装的效果对象 |
| `keyframes` | object | `{ property: Keyframe[] }`；可选 |

### Keyframes

支持属性：

```text
x, y, w, h, opacity, rotation, scale_x, scale_y
effects.<effect_id>.<numericField>
filters.<filter_id>.<numericField>
```

- `effects.fx-title-1.opacity` / `filters.filter-1.radius` 这类路径可直接动画化参数；filter 路径不需要 layer_id。
- `timing.start_frame/end_frame` 控制图层在时间轴上的存在区间；不包含结束帧。
- 在目标帧对关键帧求值，并与静态属性合并。下例要求合成至少包含 25 帧。

```json
{
  "x": [
    { "frame": 0, "value": 80, "easing": "linear" },
    { "frame": 24, "value": 160, "easing": "easeInOut" }
  ]
}
```

- `frame` 是整数帧；范围 `< duration.frames`。
- `easing`: `linear | hold | easeIn | easeOut | easeInOut | { "bezier": [x1,y1,x2,y2] }`。
- 没有 keyframe 的属性用静态值；`evaluate(frame)` 生成该帧文档。
- 静态文档 `duration.frames = 1`；视频导出时至少 1 帧。

### Transform

```json
{
  "scale_x": 1, "scale_y": 1,
  "rotation": 0,
  "skew_x": 0, "skew_y": 0,
  "perspective_x": 0, "perspective_y": 0,
  "anchor_x": 0.5, "anchor_y": 0.5
}
```

- `x/y/w/h` 定义布局框。缩放与旋转围绕归一化锚点进行。
- `skew_x/y` 是角度；`perspective_x/y` 是 2D projective 项（非 3D camera）。
- 旋转角度为屏幕坐标顺时针；renderer 对 rect/ellipse/path/text/image 的顶点应用同一变换。
- 默认使用恒等变换。缩放系数应为正，锚点坐标范围为 0 至 1。

### MaskSpec

```json
{
  "shape": "rect",
  "x": 0, "y": 0, "w": 100, "h": 100,
  "corner_radius": 0,
  "feather": 0,
  "invert": false,
  "opacity": 1
}
```

- 几何参数使用文档像素坐标。`feather` 控制边缘过渡，`invert` 反转覆盖范围，`opacity` 缩放覆盖率。
- `shape` 可取 `rect`、`ellipse` 或 `path`。仅矩形接受 `corner_radius`，路径由 `points` 定义。

### TextSpec

```json
{
  "text": "BOLD italic BOLD",
  "size": 84,
  "font": "Arial",
  "weight": 700,
  "color": "#F7F3EA",
  "italic": false,
  "vertical": false,
  "align": "left",
  "line_height": 1.2,
  "runs": [
    { "start": 0, "end": 4, "size": 96, "color": "#F2B84B" }
  ]
}
```

- `runs` 通过 UTF-8 字节区间指定局部样式，可以覆盖字体、字号、字重、颜色与斜体设置。
- `vertical: true` 启用中日韩文字竖排。`text_on_path` 是沿路径排列字形的工具。
- 字体来自操作系统字体目录。显式指定的字体族必须已安装。

### PathSpec v4

```json
{
  "fill_rule": "evenodd",
  "fill": "#20241C",
  "stroke": "#00000000",
  "width": 0,
  "closed": true,
  "progress": 1.0,
  "points": [[0.1,0.1],[0.9,0.1],[0.9,0.9],[0.1,0.9]],
  "subpaths": [
    {
      "points": [[0.35,0.35],[0.65,0.35],[0.65,0.65],[0.35,0.65]],
      "curves": [],
      "fill": "#D4AF37",
      "stroke": null,
      "width": 0,
      "width_profile": []
    }
  ]
}
```

- `points` 是第一轮廓；`subpaths` 中每个 `VectorSubpath` 有自己的 fill/stroke/width。
- 旧 v1-v3 的 `subpaths: [[...]]` 数组仍可读，迁移时继承顶层 fill/stroke/width。
- 线性轮廓归一化 0–1；`fill_rule` 支持 evenodd/nonzero。
- 矢量重建的三层表示可以为背景、主体和线条分别使用一个 `PathSpec`，无需为每条子路径创建图层。

### EffectEntry / FilterEntry

`effects` 中的条目以 `effect` 保存图层效果，`filters` 中的条目以 `filter` 保存画布滤镜。以下分别给出两个条目。

```json
{ "id": "fx-band-1", "effect": { "type": "dropShadow", "color": "#000000", "opacity": 0.35, "angle": 135, "distance": 8, "size": 12 }, "scope": null }
```

```json
{ "id": "filter-1", "filter": { "type": "filmGrain", "intensity": 0.12, "amount": 0.6, "seed": 1 }, "scope": null }
```

- `id` 是层内/滤镜栈内稳定标识；`*_update` / `*_remove` / `*_reorder` 按 id 操作。
- `scope` 为 `null` 或缺省时作用于整层/整画布。
- v2 的平铺 effect/filter 仍可读；加载时自动补 `id` 并转为带 scope 的条目。

## 求值规则

1. 画布使用左上角原点，颜色以 sRGB 十六进制值表示。
2. `scope` 按覆盖率在处理前后插值，计算式为 `before + (effected - before) × coverage`。
3. 图层蒙版在图层效果之后应用，同时缩放预乘颜色和透明度。
4. 素材路径相对于工作区解析。保存文档时需同时保留被引用的文件。
5. 单帧合成使用 `duration.frames = 1`，多帧合成的关键帧编号必须小于总帧数。

## 兼容

- v1/v2 扁平文档（`canvas/layers/filters`）反序列化时包装成 `composition`。
- v3 的 PathSpec 数组 subpaths 迁移为 v4 `VectorSubpath`，继承顶层 paint。
- 新文档写 v4；v1-v3 可读；不认识的 `schema_version > 4` 报 `invalid_document`。
- `revision` / undo/redo 栈是 **Session 状态**，不写进 document JSON；保存的文档可直接重新打开。
