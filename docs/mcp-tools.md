# MCP tools（v0.8.462）

> 工具数量与分类以 [tool-inventory.md](tool-inventory.md) 为准；本文只写传输/分组说明，不重复计数。
> **本文只列引擎工具；`skill.search/read/compile/categories` 尚未实现，不要在这里假设它们存在。** 差距见 [gap-audit.md](gap-audit.md) §3.1。
> 代码：`engine/crates/ude-mcp/src/lib.rs`。
> 传输：stdio，newline-delimited JSON-RPC 2.0。stdout 只放协议消息；stderr 放诊断。

## 启动

```bash
ude mcp --stdio
```

- 一个进程一个文档。
- 启动后等待 `initialize`。
- EOF 时退出。
- 不自动读写项目文件；只有 `doc_save` / `render_preview` 写 `UDE_WORKSPACE`。

## 生命周期

Modern（2026-07-28）：

```text
server/discover
tools/list        （每次请求 _meta 带 protocolVersion）
tools/call ...
```

Legacy（2025-11-25 及更早）：

```text
initialize
notifications/initialized
tools/list
tools/call ...
EOF
```

支持版本：

```text
2026-07-28  modern
2025-11-25
2025-06-18
2025-03-26
2024-11-05
```

`server/discover` 返回 `supportedVersions`；modern result 必须带
`resultType: "complete"`，list/read 还带 `ttlMs` / `cacheScope`。
DSH MCP client rc.3 的 auto 协商会选 2026-07-28，不再回退 legacy。

## Tool manifest

外部软件直接读取：

```text
MCP resource: ude://tool-manifest
CLI:          ude tool-manifest
```

声明 `mode=tool`、`modelDecisions=false`、`planLock=false`、stdio/entry、session 资源与 toolCount。

外部集成 smoke：`node tools/dev/tool-mode-smoke.mjs`（stdio、无 agent、无 manifest）。

## Toolsets

`UDE_TOOLSET` filters `tools/list`:

```text
all       83
design    57
session   13
project   19
audio      6
output     8
scene3d    1（只 scene3d_preview）
```

## Tools

| 名称 | 参数 | 返回 |
|---|---|---|
| `capabilities` | 无 | 引擎版本、schema、canvas/layer 上限、格式、blend 模式、renderer 状态 |
| `doc_create` | `width: int`, `height: int`, `background?: string` | 创建空文档；返回 canvas/layerCount |
| `doc_get` | 无 | document JSON（schema v3）+ revision/undo/redo 状态 |
| `doc_save` | `path?: string` | 保存到工作区；默认 `projects/default/design.json` |
| `doc_load` | `path: string` | 从工作区加载 v3/v2/v1 JSON，重置历史 |
| `doc_recover` | 无 | 加载 `cache/autosave.json` |
| `undo` / `redo` | 无 | 快照撤销/重做；返回 revision/layerCount |
| `design_plan` | `plan: object`（canvas + shots + elements） | 只校验/编译，不写文档；返回 compact summary + warnings；未标 `reuse:true` 的重复 asset 直接报错 |
| `design_apply` | `plan: object` | 原子替换当前文档；返回 revision + compact summary + warnings，不返回整份 JSON |
| `shot_compose` | `shot: object` | 在最近一次 `design_apply` 的 plan 中替换/追加一个 shot，并原子重编译；用于增量改镜头 |
| `design_qa` | 无 | 只读预检：document validate、asset 缺失/共享、越界图层；返回 errors/warnings/summary |
| `design_summary` | 无 | 只读 compact summary；替代 `doc_get` 的大 JSON |
| `project_create` | `plan: object`, `path?: string` | 从 plan 写 `.udep` 容器；素材保持在 project root 的 `assets/`，不内嵌 |
| `project_open` | `path: string` | 只读 header/TOC/index；返回 meta/shots/assets/missing，不解析 shot payload |
| `project_index` | `path: string` | 返回 shot/asset 索引，不解码 shot payload |
| `project_shot` | `path: string`, `shot_id: string` | 只解码指定 shot section |
| `project_shot_patch` | `path: string`, `shot_id: string`, `shot: object` | 替换一个 shot section 并提交新 generation；其他 shot 不重写 |
| `project_assets_relink` | `path: string`, `asset_id: string`, `new_path: string` | 重链外部素材并提交新的 ASSET_INDEX |
| `project_shot_add` | `path: string`, `shot: object` | 追加 shot；当前通过重写 plan 实现 |
| `project_shot_remove` | `path: string`, `shot_id: string` | 删除 shot；不允许删最后一个 |
| `project_shot_reorder` | `path: string`, `shot_ids: string[]` | 按给定顺序重排 shot |
| `project_meta_patch` | `path: string`, `meta: object` | 改工程名/画布/帧率/背景/asset_root |
| `project_undo` | `path: string` | 恢复最近 journal entry 的 before 状态（一步） |
| `project_assets_verify` | `path: string` | 按 size + SHA-256 验证素材内容 |
| `project_checkout` | `path: string` | 把工程编译进当前可编辑 Session Document；有 Document snapshot 时精确恢复 |
| `project_save` | `path?: string` | 把当前 Document 存成 .udep；shot 里保存精确 Document snapshot + plan preview |
| `project_commit` | `path: string` | 压缩工程：保留 live sections，删除死 section 和 journal，提交新 generation |
| `project_preview` | `path: string`, `output_path?`, `frame?`, `scale?`, `format?` | 从工程渲染低清预览，不载入当前 Session 文档 |
| `project_export_json` | `path: string`, `json_path?` | 工程导出为 shot-plan JSON，用于调试/交换 |
| `project_import_json` | `path: string`, `json_path: string` | 从 plan JSON 创建 `.udep`；素材仍外置 |
| `project_assets_scan` | `path: string` | 创建/扫描 `assets/`，返回资产记录和缺失文件 |
| `layer_add` | `x,y,w,h`, `fill`, `corner_radius?`, `id?`, `name?`, `opacity?`, `blend?` | 添加 rect；corner_radius 单标量（PS-like） |
| `layer_update` | `layer_id` + 任意 `name/visible/opacity/blend/x/y/w/h/fill/corner_radius/text/size/font/weight/color/italic/vertical/align/line_height/runs/src/fit/transform/mask/particle/path/path_progress` | 原地修改图层；transform 支持 skew/perspective |
| `layer_delete` | `layer_id` | 删除图层 |
| `layer_reorder` | `layer_id`, `index` | 改 z-order，0=最底 |
| `layer_duplicate` | `layer_id`, `new_id?` | 复制图层 |
| `group_add` | `layer_ids: string[]`, `id?`, `name?` | 把顶层图层收进 group |
| `group_ungroup` | `group_id` | 展开 group |
| `precomp_add` | `group_id` | group → precomp composition + precomp layer |
| `precomp_list` | 无 | 列出 precomp |
| `precomp_ungroup` | `layer_id` | precomp → 可编辑 group |
| `ellipse_add` | 同上 | 添加 ellipse |
| `particle_add` | 同上 | 添加一个 shader 批处理粒子层；`count`、`seed`、`colors`、`size`、`speed`、`wrap` |
| `path_add` | `x,y,w,h`, `points`, `fill?`, `holes?`, `fill_rule?`, `stroke?`, `width?`, `closed?`, `progress?` | 矢量路径；支持 fill-only（width 0）、holes、evenodd/nonzero |
| `image_add` | `x,y,w,h`, `src: string`, `fit?: cover/contain/stretch`, `opacity?`, `blend?` | 添加图片层；`src` 相对工作区 |
| `video_add` | `x,y,w,h`, `src`, `fit?`, `start_frame?`, `fps?` | 添加视频层；ffmpeg 按帧解码 |
| `text_add` | `x,y,w,h`, `text`, `size`, `color`, `font?`, `weight?`, `align?`, `line_height?`, `runs?`, `italic?`, `vertical?`, `opacity?`, `blend?` | 添加文字层；runs 为 byte-range 字体/字号/字重/颜色/italic |
| `text_split` | `layer_id`, `mode?`, `advance?`, `group?`, `id_prefix?` | 将 text layer 拆成 glyph/line 子层；不新增 layer kind |
| `text_reflow` | `group_id`, `advance` | 对 text_split 的 group 重新排 advance，不重新拆字 |
| `scene3d_layer_add` | `x,y,w,h`, `scene`, `id?`, `name?`, `opacity?`, `blend?` | 新增 native `LayerKind::Scene3d`；支持 `camera.keyframes`；raster 走 GPU 4× MSAA triangle pass；full-scope raytrace/pathtrace 走 GPU ray shader（2 bounce/GI/soft shadow/denoise/temporal）；selected 仍 CPU |
| `scene3d_add` | `x,y,w,h`, `scene`, `path?`, `id?`, `name?`, `opacity?`, `blend?` | 把静态 3D 场景渲染成 image layer（precomp-style snapshot）；不是 native 3D layer |
| `scene3d_preview` | `width?`, `height?`, `path?`, `scene` | 独立 3D 验证；scene 支持 camera/light/objects + render.mode/context/quality/scope/selected_objects/allow_global_pathtrace；不写入 Document |
| `text_on_path` | `layer_id`, `path_id`, `advance?`, `offset?`, `align?`, `group?` | macro：沿 path 排 glyph；shaped advance；font 必须是 OS 已装 family |
| `effect_add` | `layer_id`, `type: ...` + 各自参数，`scope?: MaskSpec` | 给图层加 Adobe 风格 effect |
| `effect_update` | `layer_id`, `effect_id`, `patch: object`, `scope?` | 只改参数，保留 id/顺序；不能改 type |
| `effect_remove` | `layer_id`, `effect_id` | 删除效果 |
| `effect_reorder` | `layer_id`, `effect_id`, `index` | 调整效果顺序 |
| `filter_add` | `type: ...` + 各自参数，`scope?: MaskSpec` | 13 filters；`glass` 为 WGSL blur+tint+reflection，rect scope 支持 corner_radius |
| `filter_update` | `filter_id`, `patch: object`, `scope?` | 只改参数，保留 id/顺序；不能改 type |
| `filter_remove` | `filter_id` | 删除滤镜 |
| `filter_reorder` | `filter_id`, `index` | 调整滤镜顺序 |
| `mask_set` | `layer_id`, `mask?: MaskSpec`, `frame?`（`rect` / `ellipse` / `path`，省略即清除） | 设置/清除图层 mask；`path` 使用 `points`；带 `frame` 存 keyed mask |
| `transform_set` | `layer_id`, `scale_x?`, `scale_y?`, `rotation?`, `anchor_x?`, `anchor_y?` | 设置图层 scale/rotation/anchor |
| `layer_timing_set` | `layer_id`, `start_frame?`, `end_frame?` | 设置图层 in/out（end exclusive） |
| `audio_set` | `src`, `offset_frames?`, `volume?` | 挂一条音频供视频 mux |
| `audio_clear` | 无 | 移除全部音频 |
| `audio_add` | `src`, `id?`, `offset_frames?`, `volume?` | 增加一条音轨 |
| `audio_update` | `id`, `src?`, `offset_frames?`, `volume?` | 修改音轨 |
| `audio_remove` | `id` | 删除音轨 |
| `audio_list` | 无 | 列出音轨 |
| `timeline_set_duration` | `frames`, `fps?` | 设置 composition 帧数/有理 fps |
| `keyframe_set` | `layer_id`, `property`, `frame`, `value`, `easing?` | 插入/替换数值 keyframe |
| `keyframe_remove` | `layer_id`, `property`, `frame` | 删除 keyframe |
| `keyframe_list` | `layer_id?` | 列出 duration 与 keyframe tracks |
| `render_preview` | `scale?` (0.05–2), `format?: png/jpeg/webp`, `quality?: 1–100`, `path?`, `frame?` | 图片 + report；`frame` 求值关键帧 |
| `render_export` | `format: png/jpeg/webp/psd`, `scale?`, `quality?`, `path?`, `include_hidden?`, `async?`, `frame?` | 同步写文件，或 `async:true` 返回 job id |
| `video_export` | `format: mp4/webm/gif`, `path?`, `scale?`, `fps?`, `workers?`, `cache?`, `proxy?`, `hardCancel?` | 包渲染 + ffmpeg + audio；hardCancel 用可 kill worker 进程；返回 job id |
| `proxy_export` | `format`, `path?`, `scale?`, `workers?` | 低分辨率 proxy + `.proxy.json` |
| `job_status` | `id` | 单个 job 状态/进度/bytes/error |
| `job_cancel` | `id` | 请求取消 |
| `job_list` | 无 | 所有 job |
| `job_resume` | `id` | 从持久 manifest 续渲，复用帧缓存 |

### MaskSpec

```json
{
  "shape": "rect" | "ellipse",
  "x": 0, "y": 0, "w": 100, "h": 100,
  "feather": 0,
  "invert": false,
  "opacity": 1
}
```

`mask_set` 省略 `mask` 即清除；`path` mask 的 `points` 是文档坐标多边形，隐式闭合；`effect_add`/`filter_add` 的 `scope` 用同一结构。

### 原地修改（M3.6）

- `layer_update` 只改传入字段；text/image content 用局部 patch，不重建图层。`particle` 和 `path` 也是局部 patch，关键参数不需要重建图层。
- effect/filter 有稳定 `id`：`effect_add` / `filter_add` 返回的条目带 `id`。
- `effect_update` / `filter_update` 接受 `patch`，和现有参数做 JSON merge；type 不允许改。
- `effect_remove` / `filter_remove` 按 id 删除；`*_reorder` 只改顺序。
- `layer_update` 与 effect/filter 的 update/remove/reorder 都进 undo 历史。

示例：

```json
{ "layer_id": "title", "size": 48, "color": "#C83232" }
```

效果调参：

```json
{
  "layer_id": "title",
  "effect_id": "fx-title-1",
  "patch": { "opacity": 0.6, "distance": 4 }
}
```

### `capabilities` 返回

```json
{
  "name": "ude",
  "version": "0.1.0",
  "schemaVersion": 3,
  "canvas": { "max": 8192 },
  "toolset": "design",
  "toolsets": ["all", "design", "session", "project", "audio", "output", "scene3d"],
  "layers": { "types": ["rect", "ellipse", "image", "text", "video", "particle", "path", "group", "precomp"], "max": 500, "masks": ["rect", "ellipse", "path"] },
  "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true },
  "blendModes": ["normal", "multiply", "screen", "overlay", "darken", "lighten",
    "color-dodge", "color-burn", "hard-light", "soft-light", "difference", "exclusion",
    "hue", "saturation", "color", "luminosity", "add"],
  "effects": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"],
  "filters": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"],
  "history": { "undoLimit": 50, "autosave": true, "recovery": true },
  "timeline": { "keyframes": ["x", "y", "w", "h", "opacity", "rotation", "scale_x", "scale_y", "effects.<id>.<field>", "filters.<id>.<field>"], "audio": true },
  "jobs": { "async": true, "formats": ["png", "jpeg", "webp", "psd", "mp4", "webm", "gif"] },
  "renderer": { "backend": "wgpu", "initialized": false }
}
```

### `scene3d_preview` 返回

```json
{
  "ok": true,
  "path": "...",
  "mode": "raytrace",
  "context": "video",
  "quality": "preview",
  "scope": "selected",
  "selectedObjects": [1],
  "stats": {
    "triangles": 26,
    "primary_rays": 1166400,
    "samples": 8,
    "bounces": 1,
    "elapsed_ms": 13
  }
}
```

视频全帧 ray tracing 会被拒绝，除非 `allow_global_pathtrace=true`。

### `render_preview` 返回

`content` 数组：

1. `{"type":"text","text":"{...}"}`：路径、format、mimeType、字节数、report。
2. `{"type":"image","data":"<base64>","mimeType":"image/png|image/jpeg|image/webp"}`：渲染结果。

report：

```json
{
  "width": 600,
  "height": 450,
  "scale": 0.75,
  "layer_count": 3,
  "visible_layer_count": 3,
  "filter_count": 1,
  "renderer": "Vulkan/<adapter>",
  "elapsed_ms": 23
}
```

### `render_export` 返回

- PNG/JPEG/WebP：`content[0]` 是 text（路径/format/bytes/report），`content[1]` 是 image。
- PSD：只有 text；形如：

```json
{
  "ok": true,
  "path": "<workspace>/cache/export.psd",
  "format": "psd",
  "bytes": 1507577,
  "report": { "layer_count": 3, "filter_count": 1, "...": "..." },
  "psd": {
    "layerCount": 3,
    "merged": true,
    "limitations": ["effects_baked", "text_rasterized", "no_adjustment_layers"]
  }
}
```

PSD 要求 `scale = 1`；`include_hidden` 默认 false。

### Keyframes / video

```json
{ "frames": 24, "fps": "24/1" }
```

- 支持属性：`x/y/w/h/opacity/rotation/scale_x/scale_y`、`effects.<id>.<numericField>`、`filters.<id>.<numericField>`。
- `layer_timing_set` 控制图层在时间轴上的存在区间；`end_frame` exclusive。
- `keyframe_set` 的 `easing`：`linear|hold|easeIn|easeOut|easeInOut` 或 `{ "bezier": [x1,y1,x2,y2] }`。
- `render_preview` / `render_export` 的 `frame` 用于单帧预览/导出。
- `video_export` 是 package job：逐帧求值/渲染到 content-hash cache，`workers` 1–8，再调 ffmpeg。
- MP4 H.264/yuv420p/faststart；WebM VP9；GIF palettegen。
- `audio_set` 挂一条音频；`audio_add` 多轨；MP4 AAC / WebM Opus；GIF 忽略。
- `AudioTrack.envelope` 为后续 gain automation 预留；当前导出使用静态 `volume`。
- `hardCancel:true` 时每帧由独立 `ude render-frame` worker 渲染，`job_cancel` kill 子进程；默认是层边界协作式取消。

## Design verbs（第一版）

第一版不是完整的 `scene.plan` / `shot.compose`，而是把“一次调用完成一个镜头计划”跑通：

```json
{
  "width": 1920,
  "height": 1080,
  "frames": 900,
  "fps": "30/1",
  "background": "#080A0D",
  "shots": [
    {
      "id": "intro",
      "start_frame": 0,
      "end_frame": 150,
      "background": "#101216",
      "elements": [
        { "id": "title", "kind": "text", "x": 80, "y": 80, "w": 1200, "h": 90,
          "text": "统一，不是整齐", "size": 56, "color": "#F2EFE6" },
        { "id": "card", "kind": "image", "x": 80, "y": 220, "w": 800, "h": 450,
          "src": "intro-assets/cards/card_ef.png" }
      ]
    }
  ]
}
```

调用：

```text
design_plan  { "plan": <above> }   # 只校验，不改文档
design_apply { "plan": <above> }   # 原子替换当前文档，记住 plan
shot_compose { "shot": <one shot> } # 只改一个 shot，从记住的 plan 重编译
design_qa    {}                    # 预检
design_summary {}                  # 紧凑摘要
```

规则：

- `kind`: `rect` / `ellipse` / `text` / `image` / `video`；
- `keyframes` 可挂在 element 上：`{ "opacity": [{ "frame": 0, "value": 0 }, ...] }`；
- 同一 `src` 被多个 element 使用时必须显式写 `"reuse": true`，否则 `design_plan` 报 `asset_reuse`；
- `design_apply` 是**原子替换**，失败不改变当前文档；
- `shot_compose` 依赖最近一次 `design_apply` 的 plan；只替换/追加目标 shot，其他 shot 不动；
- asset 文件缺失在 plan/apply 阶段报 `missing_assets`，不留到渲染；
- `src` 必须是相对 project root 的路径；绝对路径、`..`、盘符会被 `asset_path_not_relative` 拒绝；
- 返回是 compact summary，不是整份 document JSON。

> `.udep` 工程容器第一版已实现：`project_create/open/index/shot/assets_scan` + `project_shot_patch` / `project_assets_relink`；独立 `project.commit` / preview 仍是后续；见 [project-format.md](project-format.md)。

### async export job

`render_export({ "async": true, ... })` 立即返回：

```json
{ "ok": true, "async": true, "jobId": "job-1", "state": "queued" }
```

- worker 线程创建独立 `GpuRenderer`，不共享 wgpu 对象。
- `job_status` 返回 `state/progress/bytes/error`；`job_cancel` 请求取消。
- `design://jobs` / `design://jobs/{id}` 提供只读资源。
- `render_export` 同步模式仍保留，供简单调用。

## Resources

| URI | 内容 |
|---|---|
| `design://doc` | 当前 document JSON |
| `design://capabilities` | 能力/限制 JSON |
| `design://fonts` | 本机 OS 字体目录中的 family/face |
| `design://jobs` | job 列表 |
| `design://jobs/{id}` | 单个 job |

`resources/read` 返回 `contents: [{ uri, mimeType, text }]`。

## 错误

- JSON-RPC 层：`-32601` unknown method，`-32603` internal。
- Tool 层：`result.isError = true`，`content[0].text` 形如 `invalid_document: ...`。
- 稳定错误码：`invalid_color` / `invalid_document` / `asset_error` / `gpu_error` /
  `encode_error` / `io_error` / `json_error` / `workspace_not_set` / `path_escape` / `unsupported`。

## 工作区路径

- 所有写入必须相对 `UDE_WORKSPACE`。
- 拒绝绝对路径、`..`、盘符/根路径。
- 默认：
  - `doc_save` → `projects/default/design.json`
  - `render_preview` → `cache/preview.{png,jpg,webp}`（按 format）

## M3.6 限制

- 75 个工具；其中 5 个是 design-verb facade 的第一版（`design_plan` / `design_apply` / `shot_compose` / `design_qa` / `design_summary`）；图层/效果/滤镜支持**原地参数修改**，不重建对象。
- 图层类型：rect / ellipse / image / text / video / group / precomp；effects 10 个，filters 12 个；复杂效果靠叠加/混合/scope。
- 图片解码 PNG/JPEG/WebP；输出 PNG/JPEG/WebP/PSD；视频 MP4/WebM/GIF + 可选音频 mux。
- 视频 package render：layer timing + keyframe、content-hash frame cache、2–8 workers、可续渲、proxy、多轨音频、hardCancel worker。
- 文字直接读取 OS 字体目录（Windows Fonts / macOS Fonts / Linux font dirs）；`design://fonts` 可查 family/face；缺字/字体回退报告尚未做。
- `render_preview` 同步；`render_export`/`video_export` 走 job；job 状态/取消/列表可用。
- 有 transform、数值 keyframe、group 独立 pass、precomp 递归渲染。
- undo/redo 是 50 步快照；每次 edit 写 `cache/autosave.json`；`doc_recover` 显式恢复。
- 没有 gates；report 只是事实。
- stdio only。

## DSH 接入

`dsh-mcp-client` 的 `serverName` 用 `ude`，工具会显示为：

```text
mcp__ude__capabilities
mcp__ude__doc_create
mcp__ude__doc_get
mcp__ude__doc_save
mcp__ude__doc_load
mcp__ude__doc_recover
mcp__ude__undo
mcp__ude__redo
mcp__ude__layer_add
mcp__ude__layer_update
mcp__ude__layer_delete
mcp__ude__layer_reorder
mcp__ude__layer_duplicate
mcp__ude__group_add
mcp__ude__group_ungroup
mcp__ude__precomp_add
mcp__ude__precomp_list
mcp__ude__precomp_ungroup
mcp__ude__ellipse_add
mcp__ude__image_add
mcp__ude__video_add
mcp__ude__text_add
mcp__ude__effect_add
mcp__ude__effect_update
mcp__ude__effect_remove
mcp__ude__effect_reorder
mcp__ude__filter_add
mcp__ude__filter_update
mcp__ude__filter_remove
mcp__ude__filter_reorder
mcp__ude__mask_set
mcp__ude__transform_set
mcp__ude__layer_timing_set
mcp__ude__audio_set
mcp__ude__audio_clear
mcp__ude__audio_add
mcp__ude__audio_update
mcp__ude__audio_remove
mcp__ude__audio_list
mcp__ude__timeline_set_duration
mcp__ude__keyframe_set
mcp__ude__keyframe_remove
mcp__ude__keyframe_list
mcp__ude__render_preview
mcp__ude__render_export
mcp__ude__proxy_export
mcp__ude__video_export
mcp__ude__job_status
mcp__ude__job_cancel
mcp__ude__job_list
mcp__ude__job_resume
```

stdio 会先起临时 probe 进程；M1 server 启动无副作用，probe 可安全退出。
