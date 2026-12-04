# UDE · Universal Design Engine

**通用设计引擎 / UDE** — 一个给 AI agent 用的、MCP 原生的设计引擎。

> 引擎只负责「文档 + 工具 + 渲染 + 编码」；
> 审美、规范、风格与最终判断都在引擎之外。

> 当前状态与上下文恢复入口：[docs/current-state.md](docs/current-state.md)。

## 为什么需要 UDE

让模型直接生成一张图，得到的是**一次性像素**：不能局部改、不能复用、不能审阅、不能续渲。

UDE 把设计变成一份可编辑的 **Document**：

- 图层、效果、滤镜、mask 都有稳定 id；
- 参数可以原地修改，不需要重建对象；
- 静态图和视频共用同一套图元与渲染器；
- 每个动作都可撤销、可保存、可恢复；
- Agent 通过 MCP 调用工具，不直接操作像素。

它不做 AE/PS 的全量复刻，也不把设计规范塞进 renderer。

## 核心模型

```text
Document
  ├── Composition
  │     ├── layers        rect / ellipse / path / image / text / video
  │     │                 particle / group / precomp
  │     ├── effects       primitive effects, stacked
  │     ├── filters       canvas-level filters
  │     ├── keyframes     layer + effect/filter parameters
  │     ├── timing        layer in/out
  │     └── audio_tracks
  ├── precomps
  └── assets

Document ──► MCP tools ──► Command / undo / autosave
Document ──► Renderer ──► PNG / JPEG / WebP / PSD
Document ──► Timeline ──► frame cache ──► MP4 / WebM / GIF
```

静态与动态是两条调度路径，不是两套场景模型：

```text
静态:  Document@frame0 ──► GpuRenderer ──► image/PSD
动态:  Document ──► evaluate(frame) ──► Document@frame ──► GpuRenderer ──► video
```

## 能力边界

**图层与合成**

- rect / ellipse / path / image / text / video / particle
- rounded rect（单 corner_radius）、path fill/holes、4× MSAA
- text runs / vertical CJK / text_on_path
- group 独立合成 pass，precomp 嵌套 composition
- opacity、17 种 blend mode、transform（skew/perspective）、rect/ellipse/path mask
- 图层 timing、数值 keyframe、effect/filter 参数 keyframe

**效果与滤镜**

- 10 个 layer effects：shadow、glow、overlay、stroke、bevel、satin 等
- 13 个 canvas filters：blur、grain、duotone、curves、vignette、glass 等
- 只提供 primitive；复杂视觉由叠加、混合与 scope 组合

**3D（实验层）**

- `ude-scene3d`：plane/box/sphere、perspective camera、directional light
- Vulkan 3D 实验：`experiments/vulkan-3d`（独立 compute renderer；未接 engine）
- native `Scene3d` layer：GPU raster（4× MSAA）+ GPU raytrace/pathtrace（2 bounces、GI、denoise）+ camera keyframes
- raster / raytrace / pathtrace（one-bounce GI）
- `scene3d` 独立 toolset；尚未进入 Document
- 静态可高精度；视频默认 selected scope；全帧光追需显式 opt-in

**输出**

- PNG / JPEG / WebP
- 分层 PSD
- MP4 / WebM / GIF，多轨音频，proxy，frame cache，断点续渲
- export / video 走 job；支持取消与进度

**运行时**

- 单机 wgpu 逐层合成
- Document 校验、稳定 id、undo/redo、autosave/recovery
- MCP stdio server；112 tools（含 `scene3d_add` 快照与 `scene3d_layer_add` native 3D layer）；toolsets（design/session/project/audio/output/scene3d）
- agent 只通过工具调用引擎能力

## 新克隆

```text
powershell -NoProfile -ExecutionPolicy Bypass -File tools/dev/bootstrap.ps1
```

MCP 注册使用 `tools/dev/ude-mcp.cmd`；路径从 clone 位置自动解析。

## 快速开始

```bash
# 构建到工作区，不把 target 留在仓库
cd engine
cargo build --release --target-dir "$UDE_WORKSPACE/build/repo-target"

# 启动 MCP stdio server
"$UDE_WORKSPACE/build/repo-target/release/ude" mcp --stdio
```

MCP client 配置示例（`<ude-binary>` 指向刚构建的 `ude`）：

```yaml
serverName: ude
transport: stdio
command: '<ude-binary>'
args: ['mcp', '--stdio']
env:
  UDE_WORKSPACE: '<workspace>/output'
  FFMPEG_PATH: '<workspace>/tools/bin/ffmpeg.exe'
```

工具以 `mcp__ude__*` 暴露；工具清单见 [docs/mcp-tools.md](docs/mcp-tools.md)。

## 仓库结构

```text
engine/      Rust workspace：core / gpu / encode / mcp / cli / matte / vectorize
agent/       DSH preset、policy、MCP client 配置
knowledge/   logic / profile / style / technique 四层 skill
tools/       Skill Factory 与开发脚本
schemas/     跨语言 JSON Schema
docs/        架构、schema、格式、路线图、ADR
examples/    小型示例
```

Skill Factory 是引擎外的研究/提炼工具，不参与渲染；入口见 [docs/skill-schema.md](docs/skill-schema.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [technical-explainer.md](docs/technical-explainer.md) | **给人**：完整技术原理、why/trade-off（不作为状态源） |
| [current-state.md](docs/current-state.md) | **给 agent 恢复上下文**：一页现状、缺口、下一步 |
| [architecture.md](docs/architecture.md) | **当前架构**：分层、数据流、边界（只描述现在） |
| [architecture-history.md](docs/architecture-history.md) | 历史架构、旧决策、版本日志（不作为现状） |

修改架构/边界时必须同时更新 `architecture.md` 与 `architecture-history.md`；仓库规则见 [AGENTS.md](AGENTS.md)。
| [rejected.md](docs/rejected.md) | **已推翻方案清单**：不要再绕回去的路线与原因 |
| [vector-reconstruction.md](docs/vector-reconstruction.md) | **主路线**：可控、可拆解的矢量重建 |
| [vectorize-crate.md](docs/vectorize-crate.md) | 独立 `ude-vectorize` crate：CLI/API/测试 |
| [edge-matte.md](docs/edge-matte.md) | 边界基座：EdgeField / AlphaMatte / 共享边界契约 |
| [selection-architecture.md](docs/selection-architecture.md) | Selection/Mask 非破坏架构（Adobe-informed） |
| [vectorize-checklist.md](docs/vectorize-checklist.md) | F1-F8 串行功能清单、验收、做错记录 |
| [vectorize-ab.md](docs/vectorize-ab.md) | 逐层 A/B 测试矩阵与 PSNR 基线 |
| [vector-data-v2.md](docs/vector-data-v2.md) | 矢量数据 v2：三层/子路径 paint 全局同步清单 |
| [doc-inventory.md](docs/doc-inventory.md) | 文档清点：权威状态源 / 历史证据 / 待复核页 |
| `tools/dev/vectorize-ab.py` | 逐层 A/B 自动跑分脚本 |
| [planar-partition.md](docs/planar-partition.md) | 共享边界：消除色块白缝的拓扑方案 |
| [vectorize-baseline.md](docs/vectorize-baseline.md) | VTracer/Potrace 外部基线对比 |
| [vtracer-mosaic.md](docs/vtracer-mosaic.md) | VTracer Mosaic 源码结论 + 原生实现清单 |
| [vtracer-internals.md](docs/vtracer-internals.md) | VTracer 逐层拆解：frontend→graph→face→fit→compose |
| [document.schema.md](docs/document.schema.md) | Document / Layer / Effect / Timeline |
| [project-format.md](docs/project-format.md) | `.udep` 工程容器：TOC、shot sections、FlatBuffers、事务与恢复 |
| [mcp-tools.md](docs/mcp-tools.md) | MCP 工具、resource、错误 |
| [render-graph.md](docs/render-graph.md) | 逐层合成、坐标、限制 |
| [formats.md](docs/formats.md) | PNG/JPEG/WebP/PSD/视频/音频 |
| [skill-schema.md](docs/skill-schema.md) | Skill 合同与 Factory |
| [project-layout.md](docs/project-layout.md) | 仓库/工作区布局 |
| [roadmap-r11.md](docs/roadmap-r11.md) | 当前 R11 规划 |
| [master-backlog.md](docs/master-backlog.md) | 当前 active 索引 |
| [方向研究/](docs/方向研究/) | PLANNED 方向稿（不自动进 active） |
| [decisions/](docs/decisions/) | ADR |

## License

MIT OR Apache-2.0，任选其一：

- [Apache License 2.0](LICENSE-APACHE)
- [MIT](LICENSE-MIT)

除非明确另行声明，提交到本项目的贡献按上述双许可授权。
