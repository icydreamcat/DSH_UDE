# MCP 工具与资源接口

本文说明 UDE 的 MCP 传输、工具发现、常用参数与响应。完整参数以运行中服务返回的定义为准。可对照 [工具定义](../engine/crates/ude-mcp/src/schemas.rs)与[分派实现](../engine/crates/ude-mcp/src/lib.rs)。本机 HTTP 接口的独立示例见 [examples](../examples/README.md)。

## 启动

```bash
ude mcp --stdio
```

服务通过标准输入和输出传输按行分隔的 JSON-RPC 2.0 消息，诊断信息写入标准错误流。每个进程维护一个活动文档，输入流结束时退出。文档保存、自动保存、预览、工程操作与导出均可能写入工作区。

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
DSH 客户端的配置与协商条件见[接入说明](../agent/mcp/README.md)。

## 工具发现与调用

`ude tool-manifest` 和 `ude://tool-manifest` 提供直接调用所需的清单。`tool` 模式由客户端给出操作与参数，`planLock=false`。可通过 `node tools/dev/tool-mode-smoke.mjs` 检查直接调用路径。

`UDE_TOOLSET` 可取 `all`、`design`、`session`、`project`、`audio`、`output` 或 `scene3d`。`tools/list` 还受会话角色和 `UDE_MCP_TOOL_SURFACE` 影响。在 `compact` 模式下，使用 `tools_index` 查找候选工具，并通过 `tools_schema` 的 `names` 数组获取参数定义。列表大小不能用于推断整个引擎的操作数量。

`engine_batch` 依序执行 1 至 64 项操作。`atomic` 默认为 `true`。附加的 `render` 请求在操作成功后生成一次预览。操作失败与附加预览失败的回滚范围不同，详见[服务层](engine-service.md)。

知识包接口包括 `skill_search`、`skill_read`、`skill_assign` 与 `skill_validate`。`perception_observe` 提供[结构化观察](jiangtun-protocol.md)。这些接口与下表列出的文档、工程及媒体操作共用 `tools/call`。

## 常用工具参数

| 名称 | 参数 | 返回 |
|---|---|---|
| `capabilities` | 无 | 引擎版本、文档模式版本、画布与图层限制、可用格式、混合模式及渲染器状态 |
| `doc_create` | `width: int`, `height: int`, `background?: string` | 创建文档，返回画布信息与图层数量 |
| `doc_get` | `mode?: inline/summary/file` | 默认返回文档与修订状态。`summary` 返回摘要，`file` 写入工作区并返回路径 |
| `doc_save` | `path?: string` | 保存到工作区；默认 `projects/default/design.json` |
| `doc_load` | `path: string` | 从工作区加载文档 JSON（v1 至 v4），重置历史 |
| `doc_recover` | 无 | 加载 `cache/autosave.json` |
| `undo` / `redo` | 无 | 恢复快照，返回修订号与图层数量 |
| `design_plan` | `plan: object`（canvas + shots + elements） | 校验并编译计划，返回摘要和警告。重复引用同一素材时需要显式设置 `reuse:true` |
| `design_apply` | `plan: object` | 原子替换当前文档，返回修订号、摘要和警告 |
| `shot_compose` | `shot: object` | 在最近一次应用的计划中替换或追加镜头，重新编译后提交 |
| `design_qa` | 无 | 检查文档结构、素材缺失与复用情况及图层越界，返回错误、警告和摘要 |
| `design_summary` | 无 | 只读设计摘要 |
| `project_create` | `plan: object`, `path?: string` | 根据计划创建 `.udep` 容器，素材仍保存在工程的 `assets/` 目录 |
| `project_open` | `path: string` | 读取文件头、区段目录和索引，返回工程元数据、镜头、素材及缺失项 |
| `project_index` | `path: string` | 返回镜头与素材索引，无需解码镜头内容 |
| `project_shot` | `path: string`, `shot_id: string` | 读取并解码指定镜头区段 |
| `project_shot_patch` | `path: string`, `shot_id: string`, `shot: object` | 更新指定镜头区段并提交新一代索引，保留其他镜头 |
| `project_assets_relink` | `path: string`, `asset_id: string`, `new_path: string` | 重新关联外部素材，更新 `ASSET_INDEX` |
| `project_shot_add` | `path: string`, `shot: object` | 通过重写计划追加镜头 |
| `project_shot_remove` | `path: string`, `shot_id: string` | 删除指定镜头，工程至少保留一个镜头 |
| `project_shot_reorder` | `path: string`, `shot_ids: string[]` | 按给定顺序排列镜头 |
| `project_meta_patch` | `path: string`, `meta: object` | 更新名称、画布、帧率、背景或素材根目录 |
| `project_undo` | `path: string` | 恢复最近一次日志记录中的修改前状态，支持单步撤销 |
| `project_assets_verify` | `path: string` | 按文件大小与 SHA-256 校验素材内容 |
| `project_checkout` | `path: string` | 将工程加载为当前可编辑文档，存在快照时按快照恢复 |
| `project_save` | `path?: string` | 保存为 `.udep` 工程，写入文档快照和预览计划 |
| `project_commit` | `path: string` | 整理工程，保留有效区段，移除无引用区段和日志，提交新一代索引 |
| `project_preview` | `path: string`, `output_path?`, `frame?`, `scale?`, `format?` | 生成工程预览，保留当前会话文档 |
| `project_export_json` | `path: string`, `json_path?` | 导出镜头计划 JSON，用于调试与交换 |
| `project_import_json` | `path: string`, `json_path: string` | 根据计划 JSON 创建 `.udep` 工程，保留外部素材引用 |
| `project_assets_scan` | `path: string` | 创建/扫描 `assets/`，返回资产记录和缺失文件 |
| `layer_add` | `x,y,w,h`, `fill`, `corner_radius?`, `id?`, `name?`, `opacity?`, `blend?` | 添加矩形，圆角半径为单个标量 |
| `layer_update` | `layer_id` + 任意 `name/visible/opacity/blend/x/y/w/h/fill/corner_radius/text/size/font/weight/color/italic/vertical/align/line_height/runs/src/fit/transform/mask/particle/path/path_progress` | 仅更新指定字段，变换支持斜切和透视 |
| `layer_delete` | `layer_id` | 删除图层 |
| `layer_reorder` | `layer_id`, `index` | 调整图层顺序，索引 0 表示底层 |
| `layer_duplicate` | `layer_id`, `new_id?` | 复制图层 |
| `group_add` | `layer_ids: string[]`, `id?`, `name?` | 将顶层图层编组 |
| `group_ungroup` | `group_id` | 解散图层组 |
| `precomp_add` | `group_id` | 将图层组转换为预合成和引用该合成的图层 |
| `precomp_list` | 无 | 列出预合成 |
| `precomp_ungroup` | `layer_id` | 将预合成还原为可编辑的图层组 |
| `ellipse_add` | `x,y,w,h`、`fill` 等 | 添加椭圆 |
| `particle_add` | `x,y,w,h` 及粒子参数 | 批量渲染粒子；`count`、`seed`、`colors`、`size`、`speed`、`wrap` |
| `path_add` | `x,y,w,h`, `points`, `fill?`, `holes?`, `fill_rule?`, `stroke?`, `width?`, `closed?`, `progress?` | 添加矢量路径。支持仅填充、孔洞及 `evenodd` 和 `nonzero` 填充规则 |
| `image_add` | `x,y,w,h`, `src: string`, `fit?: cover/contain/stretch`, `opacity?`, `blend?` | 添加图片层；`src` 相对工作区 |
| `video_add` | `x,y,w,h`, `src`, `fit?`, `start_frame?`, `fps?` | 添加视频图层，使用 FFmpeg 按帧解码 |
| `text_add` | `x,y,w,h`, `text`, `size`, `color`, `font?`, `weight?`, `align?`, `line_height?`, `runs?`, `italic?`, `vertical?`, `opacity?`, `blend?` | 添加文字图层，`runs` 按字节区间指定字体、字号、字重、颜色和斜体 |
| `text_split` | `layer_id`, `mode?`, `advance?`, `group?`, `id_prefix?` | 按字形或行将文字拆分为子图层 |
| `text_reflow` | `group_id`, `advance` | 调整已拆分字形的排布间距，保留原有分组 |
| `scene3d_layer_add` | `x,y,w,h`, `scene`, `id?`, `name?`, `opacity?`, `blend?` | 创建可编辑三维场景层，支持相机关键帧、光栅化、光线追踪和路径追踪。执行路径取决于渲染模式与作用范围 |
| `scene3d_add` | `x,y,w,h`, `scene`, `path?`, `id?`, `name?`, `opacity?`, `blend?` | 将静态三维场景渲染为图像图层，保留栅格结果 |
| `scene3d_preview` | `width?`, `height?`, `path?`, `backend?`, `scene` | 单独渲染三维场景，不修改文档。可选后端为 `cpu`、`wgpu` 和 `vulkan` |
| `text_on_path` | `layer_id`, `path_id`, `advance?`, `offset?`, `align?`, `group?` | 按整形后的字形步进量沿路径排列文字，所选字体族应已安装 |
| `effect_add` | `layer_id`, `type: ...` + 各自参数，`scope?: MaskSpec` | 添加图层效果 |
| `effect_update` | `layer_id`, `effect_id`, `patch: object`, `scope?` | 局部更新参数，保留标识符、类型与顺序 |
| `effect_remove` | `layer_id`, `effect_id` | 删除效果 |
| `effect_reorder` | `layer_id`, `effect_id`, `index` | 调整效果顺序 |
| `filter_add` | `type: ...` + 各自参数，`scope?: MaskSpec` | 添加画布滤镜。`glass` 支持模糊、着色与反射，矩形作用域可设置圆角 |
| `filter_update` | `filter_id`, `patch: object`, `scope?` | 局部更新参数，保留标识符、类型与顺序 |
| `filter_remove` | `filter_id` | 删除滤镜 |
| `filter_reorder` | `filter_id`, `index` | 调整滤镜顺序 |
| `mask_set` | `layer_id`, `mask?: MaskSpec`, `frame?`（`rect` / `ellipse` / `path`，省略即清除） | 设置或清除图层蒙版。路径使用 `points`，指定 `frame` 时记录蒙版关键帧 |
| `transform_set` | `layer_id`, `scale_x?`, `scale_y?`, `rotation?`, `anchor_x?`, `anchor_y?` | 设置图层缩放、旋转与锚点 |
| `layer_timing_set` | `layer_id`, `start_frame?`, `end_frame?` | 设置图层生效区间，不含结束帧 |
| `audio_set` | `src`, `offset_frames?`, `volume?` | 指定视频混音使用的音轨 |
| `audio_clear` | 无 | 移除全部音频 |
| `audio_add` | `src`, `id?`, `offset_frames?`, `volume?` | 增加一条音轨 |
| `audio_update` | `id`, `src?`, `offset_frames?`, `volume?` | 修改音轨 |
| `audio_remove` | `id` | 删除音轨 |
| `audio_list` | 无 | 列出音轨 |
| `timeline_set_duration` | `frames`, `fps?` | 设置合成帧数和有理数帧率 |
| `keyframe_set` | `layer_id`, `property`, `frame`, `value`, `easing?` | 插入或替换数值关键帧 |
| `keyframe_remove` | `layer_id`, `property`, `frame` | 删除关键帧 |
| `keyframe_list` | `layer_id?` | 列出时长与关键帧轨道 |
| `render_preview` | `scale?`、`overlay?`、`inline_image?`, `format?: png/jpeg/webp`, `quality?: 1–100`, `path?`, `frame?` | 预览与报告，有效缩放比例上限为 0.5 |
| `render_export` | `format: png/jpeg/webp/psd`, `scale?`, `quality?`, `path?`, `include_hidden?`, `inline_image?`, `async?`, `frame?` | 同步写入文件，指定 `async:true` 时返回作业标识符 |
| `video_export` | `format: mp4/webm/gif`, `path?`, `scale?`, `fps?`, `workers?`, `cache?`, `proxy?`, `hardCancel?` | 逐帧渲染并交由 FFmpeg 编码，返回作业标识符 |
| `proxy_export` | `format`, `path?`, `scale?`, `workers?` | 生成低分辨率代理文件和 `.proxy.json` 清单 |
| `job_status` | `id` | 查询作业状态、进度、字节数和错误 |
| `job_cancel` | `id` | 请求取消 |
| `job_list` | 无 | 列出所有作业 |
| `job_resume` | `id` | 根据持久化清单恢复作业并复用帧缓存 |

### MaskSpec

```json
{
  "shape": "rect",
  "x": 0, "y": 0, "w": 100, "h": 100,
  "feather": 0,
  "invert": false,
  "opacity": 1
}
```

`shape` 支持 `rect`、`ellipse` 和 `path`。`mask_set` 省略 `mask` 时清除蒙版。路径的 `points` 使用文档像素坐标并隐式闭合。`effect_add` 和 `filter_add` 的 `scope` 使用相同的数据结构。

### 局部修改与标识符

`layer_update` 仅修改传入字段。文字、图像、粒子与路径均支持局部更新。`effect_add` 和 `filter_add` 返回稳定标识符，后续操作通过该标识符引用对应条目。更新时将 `patch` 与现有参数合并，类型保持不变。删除与重排分别使用 `*_remove` 和 `*_reorder`。以上操作均计入撤销历史。

以下示例分别更新文字样式和阴影效果。

```json
{ "layer_id": "title", "size": 48, "color": "#C83232" }
```

```json
{
  "layer_id": "title",
  "effect_id": "fx-title-1",
  "patch": { "opacity": 0.6, "distance": 4 }
}
```

### 能力与响应示例

`capabilities` 报告引擎版本、文档模式版本、画布与图层限制、图层类型、混合模式、效果、滤镜、输出格式和渲染器状态。请记录实际返回值。以下 JSON 展示响应结构，尺寸、耗时和字节数仅为示例，不能用作基准数据。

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

在视频上下文中，对整个场景启用光线追踪需显式设置 `allow_global_pathtrace=true`。

### `render_preview` 返回

`content` 包含文本块和可选图像块。显式指定 `inline_image=false` 或设置 `UDE_MCP_INLINE_IMAGE=0` 可省略图像块。

1. `{"type":"text","text":"{...}"}`：路径、format、mimeType、字节数、report。
2. `{"type":"image","data":"<base64>","mimeType":"image/png|image/jpeg|image/webp"}`：渲染结果。

report：

```json
{
  "width": 600,
  "height": 450,
  "scale": 0.5,
  "layer_count": 3,
  "visible_layer_count": 3,
  "filter_count": 1,
  "renderer": "Vulkan/<adapter>",
  "elapsed_ms": 23
}
```

### `render_export` 返回

- PNG/JPEG/WebP：`content[0]` 是 text（路径/format/bytes/report），启用内联图像时 `content[1]` 为图像块。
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

### 关键帧与视频

```json
{ "frames": 24, "fps": "24/1" }
```

- 支持属性：`x/y/w/h/opacity/rotation/scale_x/scale_y`、`effects.<id>.<numericField>`、`filters.<id>.<numericField>`。
- `layer_timing_set` 控制图层在时间轴上的存在区间；`end_frame` exclusive。
- `keyframe_set` 的 `easing`：`linear|hold|easeIn|easeOut|easeInOut` 或 `{ "bezier": [x1,y1,x2,y2] }`。
- `render_preview` / `render_export` 的 `frame` 用于单帧预览/导出。
- `video_export` 逐帧求值并缓存渲染结果。`workers` 范围为 1 至 8。容器、编码器、混音和取消方式见[媒体格式](formats.md)。
- `audio_set` 设置单个音轨，`audio_add` 可添加多个音轨。混音采用静态 `volume`。`AudioTrack.envelope` 为音量自动化预留。

## 设计计划与镜头操作

以下计划描述一个含文字和图像的镜头。执行前需要准备对应的图像素材。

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
          "text": "展览概览", "size": 56, "color": "#F2EFE6" },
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
- 响应返回计划摘要。

工程读写、区段索引及素材解析见[工程容器规范](project-format.md)。

### 异步导出

`render_export({ "async": true, ... })` 立即返回：

```json
{ "ok": true, "async": true, "jobId": "job-1", "state": "queued" }
```

- 异步图像导出由服务层的持久工作线程处理，线程复用 `RenderService`。
- `job_status` 返回 `state/progress/bytes/error`；`job_cancel` 请求取消。
- `design://jobs` / `design://jobs/{id}` 提供只读资源。
- `render_export` 同步模式仍保留，供简单调用。

## 只读资源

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

## DSH 接入

将 `serverName` 配置为 `ude` 后，客户端用 `mcp__ude__<tool>` 标识工具。例如，`doc_create` 对应 `mcp__ude__doc_create`。启动配置与调用检查见 [DSH MCP 客户端](../agent/mcp/README.md)。
