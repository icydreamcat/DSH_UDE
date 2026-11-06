# Formats（M3.6）

> 状态：PNG/JPEG/WebP 编码与解码；分层 PSD；MP4/WebM/GIF 视频。  
> 代码：`engine/crates/ude-encode/src/lib.rs`、`psd.rs`、`ude-mcp`（ffmpeg）。

## 已实现

| 类型 | 格式 | 状态 | 备注 |
|---|---|---|---|
| 图片输出 | PNG | ✅ | RGBA8，无损 |
| 图片输出 | JPEG | ✅ | RGB，quality 1–100，默认 85 |
| 图片输出 | WebP | ✅ | 无损 VP8L（`image` crate） |
| 图片输入 | PNG/JPEG/WebP | ✅ | image layer 解码 |
| 分层 | PSD | ✅ | 顶层可见图层 + merged；RLE/raw channels |
| 视频 | MP4 | ✅ | H.264 / yuv420p / faststart；本地验收 |
| 视频 | WebM/GIF | ✅ | VP9 / paletteuse；本地验收 |

- 音频：多轨 `AudioTrack`（`envelope` 预留自动化），MP4 AAC / WebM Opus；GIF 无音频。
- 帧缓存：content hash + scale；`cache/frames/<key>/`。
- 并行：`workers` 1–8，每个 worker 独立 `GpuRenderer`。

## 能力

`capabilities` 当前返回：

```json
{ "formats": { "image": ["png", "jpeg", "webp"], "video": ["mp4", "webm", "gif"], "psd": true } }
```

## 输出位置

所有输出必须相对 `UDE_WORKSPACE`：

```text
<workspace>/projects/<project>/renders/
<workspace>/cache/
```

- `render_preview` 默认 `cache/preview.{png,jpg,webp}`，按 `format`。
- `render_export` 默认 `cache/export.{png,jpg,webp,psd}`，按 `format`。
- `doc_save` 默认 `projects/default/design.json`。
- 拒绝绝对路径、`..`、盘符/根路径。
- `image.src` 同样相对工作区，拒绝绝对路径 / `..`。

## PSD（M3 已实现）

`render_export({ format: "psd" })`：

- 每个**可见顶层 layer** → 一个 PSD layer；按 alpha 实际 bounds 裁剪。
- layer name / opacity / blend mode / visibility 保留。
- effects、filters、mask、text **烘焙进像素**；文字栅格化。
- 附完整 merged composite（PSD image data，RLE）。
- 8-bit RGB；每层 alpha channel；最大 30,000 px。
- `report.psd.limitations` 记录：

```text
effects_baked
text_rasterized
no_adjustment_layers
hidden_layers_skipped      # 有隐藏层且 include_hidden=false
transparent_layers_skipped # 图层 alpha 全 0
```

- PSD 读回验证：`psd` crate 解析层数/名称/尺寸/opacity（见 `ude-gpu/tests/render.rs`）。
- 限制：group 目前不存在；没有调整层；没有 PSD 导入；PSD 不承诺可编辑文字/效果。
- PSD 导出要求 `scale = 1`；其他格式支持 scale。

## 视频（M3.6 基础版）

- 引擎内部调用 ffmpeg；AI 不直接调。
- `video_export` 逐帧渲染 PNG 序列，再编码：
  - MP4：H.264 / yuv420p / `+faststart`；本地验收 6 帧 12fps。
  - WebM：VP9；代码路径已接，未验收。
  - GIF：palettegen/paletteuse；代码路径已接，未验收。
- ffmpeg 路径：`FFMPEG_PATH` > workspace `tools/bin/ffmpeg.exe` > PATH。
- 音频：`Composition.audio_tracks` 多轨 → AAC/Opus；GIF 忽略音频。
- 帧缓存：`cache/frames/<content-hash>/`；`workers` 1–8；`proxy_export` 生成独立 proxy + manifest。
- `hardCancel:true`：每帧由 `ude render-frame` 子进程渲染，取消直接 kill；CLI 也可单独调用。
- 取消在帧间/ffmpeg 进程检查；临时帧在 `cache/jobs/<jobId>/`。
- 不做视频工程文件、剪辑时间线、多轨音频、硬件编码。
