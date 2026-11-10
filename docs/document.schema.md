# Document schema v4（矢量 subpath paint）

> v4 已实现：`VectorSubpath` 支持逐 subpath fill/stroke/width，
> 三层文档不再产生子 Layer。全局同步记录见 [vector-data-v2.md](vector-data-v2.md)。

> 状态：M3.6（M3.5 + 可编辑参数 + 时间轴）；`schema_version = 3`。  
> 代码：`engine/crates/ude-core/src/document.rs`、`mask.rs`、`effect.rs`、`filter.rs`。  
> 范围：meta / 单 composition / duration / assets / extensions；layer transform、mask、keyframes；effect/filter scope。  
> command/undo/jobs 是 Session 层；group 仍在后续里程碑。

## JSON 示例

```json
{
  "schema_version": 4,
  "meta": {
    "title": "M3.5 plate",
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
| `schema_version` | integer | 是 | `3`；v1/v2 仍可读 |
| `meta` | object | 否 | title/author/created_at/updated_at |
| `composition` | object | 是 | 当前唯一 composition |
| `assets` | array | 否 | id/kind/relative_path/hash/width/height |
| `extensions` | object | 否 | 未知字段原样保留 |

## Composition

| 字段 | 类型 | 说明 |
|---|---|---|
| `id/name` | string | composition 标识 |
| `canvas` | object | width/height/background |
| `duration` | object | `{frames, fps}`；静态 `frames=1`，fps 用 `"30/1"` |
| `layers` | array | 最多 500 |
| `filters` | array | 0–N 个 `FilterEntry` |
| `audio_tracks` | array | 多轨 `{id, src, offset_frames, volume, envelope}`；旧 `audio` 仍可读 |

## Layer

| 字段 | 类型 | 说明 |
|---|---|---|
| `id/name` | string | 唯一 |
| `visible` | boolean | 默认 true |
| `kind` | string | rect / ellipse / text / image / video / particle / path / group / precomp |
| `x/y/w/h` | number | 文档像素；左上原点，y 向下 |
| `fill` | string | rect/ellipse 必填 |
| `opacity` | number | 0–1 |
| `blend` | string | 17 模式 |
| `transform` | Transform | scale/rotation/skew/perspective/anchor，默认 identity |
| `timing` | object | `{ start_frame, end_frame? }`；end exclusive |
| `text` / `image` / `video` / `particle` / `path` | object | 对应 content |
| `children` | array | group 子图层 |
| `precomp_id` | string? | precomp 引用的 composition id |
| `mask` | MaskSpec? | 图层 alpha mask |
| `effects` | array | `{ id, effect, scope? }` 或旧式平铺 effect |
| `keyframes` | object | `{ property: Keyframe[] }`；可选 |

### Keyframes

支持属性：

```text
x, y, w, h, opacity, rotation, scale_x, scale_y
effects.<effect_id>.<numericField>
filters.<filter_id>.<numericField>
filters.<filter_id>.<numericField>
```

- `effects.fx-title-1.opacity` / `filters.filter-1.radius` 这类路径可直接动画化参数；filter 路径不需要 layer_id。
- `timing.start_frame/end_frame` 控制图层在时间轴上的存在区间；end exclusive。
- 同一帧的静态值 + keyframe 求值结果供 GPU 渲染；不复制第二套场景。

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

- `x/y/w/h` 仍是 layout box；transform 围绕 anchor（归一化 0–1）缩放/旋转。
- `skew_x/y` 是角度；`perspective_x/y` 是 2D projective 项（非 3D camera）。
- 旋转角度为屏幕坐标顺时针；renderer 对 rect/ellipse/path/text/image 的顶点应用同一变换。
- 默认 identity；`scale` 必须 >0，anchor 0–1。

### MaskSpec

```json
{
  "shape": "rect" | "ellipse" | "path",
  "x": 0, "y": 0, "w": 100, "h": 100,
  "corner_radius": 0,
  "feather": 0,
  "invert": false,
  "opacity": 1
}
```

- 文档像素坐标；`feather` 用 blur 生成软边；`invert` 反转；`opacity` 乘到 mask。
- rect 支持 `corner_radius`；path 用 `points` 多边形；shape boolean 仍后置。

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

- `runs` 是 byte range；可覆盖 font/size/weight/color/italic。
- `vertical: true` 为 CJK 竖排；`text_on_path` 是 macro，不是 content 字段。
- 字体来自 OS fontdb，无内置字体；未知显式 family 会被拒绝。

### PathSpec v4

```json
{
  "fill_rule": "evenodd",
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
- 三层文档：background / subject / lines 各一个 PathSpec，无 children。

### EffectEntry / FilterEntry

新文档用带 scope 的包装：

```json
{ "id": "fx-band-1", "effect": { "type": "dropShadow", "...": "..." }, "scope": { "shape": "ellipse", "...": "..." } }
{ "id": "filter-1", "filter": { "type": "filmGrain", "...": "..." }, "scope": null }
```

- `id` 是层内/滤镜栈内稳定标识；`*_update` / `*_remove` / `*_reorder` 按 id 操作。
- `scope` 为 `null` 或缺省时作用于整层/整画布。
- v2 的平铺 effect/filter 仍可读；加载时自动补 `id` 并转为带 scope 的条目。

## 规则

1. 左上原点、像素坐标；颜色 sRGB hex。
2. effect/filter 的 scope 用 `after = before + (effected - before) * mask`。
3. layer mask 在 effects 之后乘 alpha。
4. 素材 `src` 相对工作区；assets 路径不存绝对路径。
5. 验证时机：doc_create、各 add/set、render、save。
6. 静态：`duration.frames=1`；时间轴尚未实现。

## 兼容

- v1/v2 扁平文档（`canvas/layers/filters`）反序列化时包装成 `composition`。
- v3 的 PathSpec 数组 subpaths 迁移为 v4 `VectorSubpath`，继承顶层 paint。
- 新文档写 v4；v1-v3 可读；不认识的 `schema_version > 4` 报 `invalid_document`。
- `revision` / undo/redo 栈是 **Session 状态**，不写进 document JSON；保存的文档可直接重新打开。
