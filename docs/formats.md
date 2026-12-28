# 文档、工程与媒体格式

输出格式决定后续可以恢复的信息。需要继续修改文字、矢量路径、关键帧或效果参数时，应保存原始文档及其依赖。需要交换合成结果时，可按下表选择格式。

| 格式 | 用途 | 数据范围与限制 |
|---|---|---|
| [Document JSON v4](document.schema.md) | 单个文档的保存和交换 | 保存主合成、预合成、素材引用和扩展字段。撤销历史由会话管理。 |
| [.udep](project-format.md) | 工程持久化 | 通过区段目录访问镜头和工程数据。素材文件保存在工程目录中，迁移时需保留相对路径。 |
| PNG | 无损图像 | 8 位 RGBA，支持透明度。 |
| JPEG | 有损图像 | RGB，`quality` 范围为 1 至 100。 |
| WebP | 无损图像 | 使用无损编码，可保留透明度。 |
| PSD | 分层图像交换 | 顶层图层及合成图，8 位 RGB，图层包含透明度通道。 |
| MP4 | 视频 | H.264、`yuv420p`、`faststart`，可混入 AAC 音频。 |
| WebM | 视频 | VP9，可混入 Opus 音频。 |
| GIF | 动画 | 调色板量化，无音频。 |

图像输入支持 PNG、JPEG 和 WebP。图像及 PSD 编码见 [ude-encode](../engine/crates/ude-encode/src/)，视频参数见 [FFmpeg 调用实现](../engine/crates/ude-service/src/ffmpeg.rs)。实际可用的编码器取决于本机 FFmpeg 构建。

## 工作区与文件名

MCP 工具使用相对于 `UDE_WORKSPACE` 的路径。输入素材和输出路径应位于工作区内，不能使用绝对路径或 `..`。默认路径如下。

| 操作 | 相对路径 |
|---|---|
| `doc_save` | `projects/default/design.json` |
| `render_preview` | `cache/preview.{png,jpg,webp}` |
| `render_export` | `cache/export.{png,jpg,webp,psd}` |
| `video_export` | `cache/export.{mp4,webm,gif}` |

重复使用默认路径可能覆盖已有结果。比较多个版本时，应分别指定输出路径，记录文档修订号和渲染参数。

## PSD 导出

调用 `render_export` 时设置 `format="psd"` 和 `scale=1`。默认跳过隐藏图层，可通过 `include_hidden` 请求包含隐藏图层。导出器按非透明像素范围裁切图层，写入名称、不透明度、混合模式、可见性与合成图。

图层组和预合成以顶层栅格结果输出。文字、图层效果和蒙版已栅格化。画布滤镜的结果体现在合成图中，不会生成可编辑的调整图层。响应的 `psd.limitations` 列出限制，例如 `effects_baked`、`text_rasterized`、`no_adjustment_layers`，以及适用时的 `hidden_layers_skipped` 或 `transparent_layers_skipped`。

## 视频作业

`video_export` 按帧求值，通过 PNG 序列向 FFmpeg 提供画面。`audio_tracks` 中的音轨按偏移和静态音量参与混音。`envelope` 字段保留用于音量自动化。`proxy_export` 可生成代理文件与相应清单。

帧缓存使用文档内容与缩放比例构造的键。`workers` 指定工作线程数，范围为 1 至 8。`hardCancel=true` 使用独立的 `ude render-frame` 子进程，普通模式使用进程内工作线程。两条路径的渲染阶段见[渲染管线](render-pipeline.md)。验证时应检查实际帧尺寸、帧率、帧数、音轨与总时长，并记录是否复用了缓存。

通过 `FFMPEG_PATH` 可显式指定 FFmpeg 路径。使用 `job_status` 查询进度与错误，使用 `job_cancel` 请求取消。
