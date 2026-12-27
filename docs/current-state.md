# 当前状态（上下文恢复入口）

> 快照：2026-11-25，开发构建 `0.8.462`（dev checkpoint；**未发布**）。Git push 只是开发同步。**AI 恢复上下文**：本页 → [architecture.md](architecture.md) → [master-backlog.md](master-backlog.md) → [dsh-plugin-panel.md](dsh-plugin-panel.md)。  
> **人理解 why**：[technical-explainer.md](technical-explainer.md)。
> **文档清点**：[doc-inventory.md](doc-inventory.md)。

- **构建状态**：主机已修复稳定；full workspace test 与 opt3 release build 均通过；`tools/bin/ude.exe` 已更新。仍属开发构建、未发布。见 [build-stability.md](build-stability.md)。
- **R11 规划**：[roadmap-r11.md](roadmap-r11.md)（矢量函数化 / 音频合成 / 图形学论文 / 工具模式），均为 PLANNED。
- **方向研究**：18 篇 PLANNED/DRAFT，覆盖引擎内核、复杂效果、MCP 优化、平台适配、交互/视频/音频专项、代码质量；见 [doc-inventory](doc-inventory.md)，不自动进 active。
- **代码结构**：文件结构与 Session/EngineService 已下沉；文档写入口已命令化；但 MCP 仍持有 Session/执行渲染，执行权未迁入 EngineService。见 [code-refactor-plan.md](code-refactor-plan.md) §4.1。见 [code-refactor-plan.md](code-refactor-plan.md)。
- 主路线：**矢量重建**（可控/可拆解的原生 path），手绘流程已退役。见 [vector-reconstruction.md](vector-reconstruction.md)。

## 已经能跑

- Rust workspace：`ude-core` / `ude-gpu` / `ude-encode` / `ude-project` / `ude-mcp` / `ude-cli` / `ude-vectorize` / `ude-matte`，实验 `ude-scene3d`。
- 边界基座：`ude-matte` 提供 `EdgeField` / `AlphaMatte`；矢量化/抠图尚未迁移。
- MCP stdio：**125 tools / 17 resources / jobs**；`mcp-ude` active；`dsh-mcp-client` 0.4.0-rc.1；DSH 0.4.0-rc.1 auto 协商已走 **2026-07-28 modern**（`server/discover` + per-request `_meta`）。
- 模式：`rules` / `free` / `tool`；`tool` 走直接调用并强制 `planLock=false`，面板中锁写选项自动置灰；capability manifest 见 `ude://tool-manifest` / `ude tool-manifest`；tool-mode smoke 已验证无 agent 直调；HTTP 入口仍待 R11-4。
- Toolsets：`all / design / session / project / audio / output / scene3d`。
- 2D：Document / GPU / 图层 / 文字 / 矢量 / 图像 / 视频 / 音频 / PSD / `.udep` / jobs。
- 矢量：schema v4 `VectorSubpath`；三层导出（无 children）；`.udep` 约 1.1MB；PSD 三层。
- 文字：rich runs、vertical CJK、`text_on_path`、`text_split/reflow`。
- 字体：**无内置字体**，只读 OS fontdb；显式 family 缺失会报错。
- 矢量：fill / holes / even-odd / nonzero / rounded / 4× MSAA。
- 变换：scale / rotation / skew / 2D projective perspective。
- 滤镜：13 canvas filters；GPU 8 条；GPU filter + readback + blend + effect + 2D content 共用 encoder；每帧由 FrameGraph 唯一驱动（Layer/Effect/Mask/Blend/Filter）；2D group/precomp 递归录制，无 readback；scene3d CPU/GPU raster/ray 也已共用帧 encoder；scene3d_vulkan_preview/add 已有；CPU barrier 显式；staging buffer + 全画布 transient 纹理帧末池化复用；rect/ellipse/path/image/video/text/particle 无 effect/mask 时使用 layer-local target。
- Effects：10 layer effects；GPU 7 条（GradientOverlay 新增，Normal/≤16 stops）。
- 3D native：`LayerKind::Scene3d` + camera keyframes；GPU raster/raytrace/pathtrace；Vulkan snapshot 后端；ScenePort 已覆盖 CPU/wgpu/Vulkan；`scene3d_preview` 入口走 `CpuScenePort`。
- Vulkan：lazy project context；C ABI raw RGBA；MaterialGraph atlas；quality presets；contact shadow；denoise。
- 2D/3D 材质：MaterialSpec P0；MaterialGraph CPU evaluator；2D bake；3D CPU；Vulkan atlas 采样。
- Mask 后端：rect/ellipse/path + feather/invert/opacity + layer mask_keys + effect/filter scope。
- 视频：1080p MP4/WebM/GIF、音频 mux、jobs；30 秒 motion proof。
- Skill Factory + Review Studio；repo 发布索引 8 个 logic 包（1 published + 7 draft）；外部 `output/research` 历史 193 条旧草稿已移出至仓库外备份，现存放 **40 条 Skill `v2.2` 阶段一主干 `pending` 草案**（`6 logic / 8 profile (+56 cards) / 10 style / 12 technique (+12 preview.png) / 4 specialty (+4 examples)`，详见 [skill-v2-checklist.md](skill-v2-checklist.md)）。

## 完整度

Observation channel：O0/O1/O2 DONE（session/selection/frame/diff/receipts）；O3/O4 PARTIAL。

Recorder：FFmpeg display/window + h264 实测；AI tools 已接；AI 录制默认拒绝（policy/env）；独立进程/面板/系统 loopback 未做。

Manifest：子代理写 `projects/<id>/artifacts/design/manifest.json`，主代理 load/accept。

Skills：8 个 logic 包通过 validator；1 published（plan-before-mutate）、7 draft。硬流程见 hard-workflows.md。

Panel：`Settings → UDE` v0.1 已安装（含 Block 策略 A/B、常驻数、层级/宽度）（中文优先/英文兜底、参数 `?` 帮助、模式中文标签；Recording 源/音频来自 Host 枚举桥，开始/停止/计时接 `ude-recorder.exe`（无控制台）；design/canvas/aiAllowed/recording defaults/CPU/GPU mode 已由 Settings 快照消费；planLock 默认双模式开启，关闭后直接调用工具；execution_recipe 已接（兼容 workspace/output 父级 cache））；保存后重启。

Panel scope clarified：**DSH Settings 配置页**，不是 live studio；无画布/时间线/Review 控件。

Panel requirements clarified：RT intensity=光追/光栅混合、1080p/4K=canvas 预设、录制=独立 OBS 类工具且 AI 可调用、skill 分官方 curator/用户自担；无独立 SuperAgent 模式。设计见 recording.md、skill-governance.md。

116 tools（design toolset 82）≠ 完整引擎。当前 active 缺口见 [architecture.md](architecture.md) §12。`EngineService` 在 ude-service，拥有 Session 与命令/渲染/导出/作业执行；MCP 只接 EngineService，无裸 Session、无 Deref、无 `session_mut`。渲染侧已删掉 `RenderGraph` 包装型，统一为 `RenderPlan → FrameGraph`；仍未做到 one command encoder。见 [architecture.md](architecture.md) 与 [render-pipeline.md](render-pipeline.md)。

## 还没完成（active）

**唯一 active 清单在 [architecture.md](architecture.md) §12。**  
这里只保留摘要，不再复制状态表，避免文档漂移。

```text
active 14：OPEN 6 / PARTIAL 8；DEFERRED 1（D-02）
构建状态 BLD-1（已恢复稳定）
CI：hygiene + architecture + cargo check/test + Python factory + Node guard
warnings：cargo check --workspace --all-targets = 0
color：2D Rgba8Unorm sRGB + premultiplied 合成；readback straight
mask：Rect/Ellipse SDF + Path 纹理；scoped effect/filter GPU；默认单 submit
cache：图片 64 张 / Path 128 项
benchmark：R5 1920×1080 mean 49.08ms / p95 64.06ms / peak 119MB / submit 1
R11 规划 5（PLANNED）
Phase 0：B-01–B-09 + MCP 门禁/toolset + CI + color-pipeline-contract 已完成
P1-1：Mask / effect scope / filter scope GPU 化，submit_count == 1
P1-2：Rect/Ellipse SDF、图片/Path 缓存、R5 benchmark 已完成
P1-3A：持久化导出 Worker + EngineService 统一渲染入口 已完成
P1-3B：EngineService 零裸写口 + trace_algo 归位 ude-service，P1 收官
P2-1：Rust Skill Runtime + skill_search/read/assign/validate；S-01 PARTIAL
P2-2：tools_index/tools_schema、compact tool surface、doc_get/render 大返回落盘
P2-3：ude serve loopback HTTP JSON-RPC + ude doctor 五项自检
P2-4：Review 编号叠加、Explore 拼版、Brand Kit 资产化，P2 核心闭环收官
S2-A：Skill v2 schema/Studio/specialty 平级层完成；193 legacy drafts 已归档
S2-C：fill_opacity、8 向角度标定、skill_read 子文件、recipe 参数校验
```

Native data：image/video 已走 `AssetSource`；`FrameExtension` 在 readback 前执行；text/scene3d 仍直读。见 [render-extension.md](render-extension.md)。

主要剩余方向：

```text
渲染结构：scene3d GPU/Vulkan 入口、effect/mask 局部化
材质/蒙版：raster/transmission、生产层、mask editor
AI/录制：image/video provider、独立录制 UI/loopback
Skill：runtime、192 draft triage、审批 UI
矢量：自研函数化原型（技术验证）
面板/工作室：live studio UI DEFERRED、live mode 切换 PARTIAL
引擎：GPU denoise、Vulkan native layer、audio automation、.udep hardening
```

## 渲染

batch 已支持 mutation 后单次收尾渲染；统一 2D+3D FrameGraph / one encoder 尚缺。见 [render-pipeline.md](render-pipeline.md)。

## 大小口径

见 [size-budget.md](size-budget.md)。当前 repo 4.20MB、engine runtime ~21MB、ffmpeg 78MB 外部可选。

## 关键事实

```text
version:           v0.8.462
tools:             125
resources:         17
tests:             173 targeted (ude-gpu 77 / ude-mcp 63 + 6 ignored / ude-service 24 / ude-cli 1 / jiangtun 8 --features onnx)
perception:        jiangtun-onnx-v1 (v12_complex_fovea 3.62M FP32/INT8; env UDE_JIANGTUN_ONNX + ORT_DYLIB_PATH, fallback classical-v0)
factory tests:     46 (1 skipped)
toolsets:          all 125 / design 91 / session 39 / project 19 / audio 6 / output 9 / scene3d 6
skills:            8（repo 发布索引）
factory drafts:    42（output/research staging 草案：7L + 8P + 10S + 13T + 4X，含 Water-Life v2.3 试点 L07 / T13 / P01；旧 193 条代码动画草稿已移出仓库外备份）
published:         1（logic/plan-before-mutate）
repo drafts:       7（其余 logic 包）
style libraries:   23 / 23
style contracts:   23 / 23
style variants:    186
technique variants 51
style modules:     23（M01–M23）
layers:            20 logic + 121 technique + 23 style + 28 profile
fonts:             OS-only, no bundled font
mask backend:      rect/ellipse/path + feather/invert/opacity + keyed path mask
mask UI:           missing
material atlas:    preview 1024²/256 tile; hero 2048²/512 tile
```

> toolsets 数字按当前 `tool_in_toolset` 重新核对后填写；若改动工具，先跑测试再改本页。

## 不要把已完成的当 gap

```text
F08 text-on-path + vertical CJK             done
native Scene3d layer + camera keyframes     done
scene3d_add static snapshot                 done
Vulkan lazy backend + C ABI                 done
MaterialSpec P0                             done
2D/3D CPU MaterialGraph                     done
basic rect/ellipse/path mask backend        done
OS-only font validation                     done
rich runs / text_split / text_on_path       done
```

## 下一步（P0）

1. **DSH plugin shell + settings + plan/free mode + asset roots + fonts + status**。
2. **Mask production layer**：editor、boolean、scope UI、matte。
3. **Material PBR completion**：specular/ior/transmission、HDRI、mipmap、QA。
4. **Skill triage + Rust runtime**。
5. **AI provider config/jobs**。
6. **Recording**。

完整表见 [master-backlog.md](master-backlog.md)。

## 常用入口

```text
Studio:  python tools/factory/ude_skill.py studio --workspace <workspace>/output --port 8766
Factory: python tools/factory/ude_skill.py
Tests:   python -m unittest discover -s tools/factory/tests
Guard:   node agent/guard/test-plan-guard.mjs
Preset:  agent/preset/ude/
```

- 冻结项与文档权威顺序：见 [frozen-project.md](frozen-project.md)。
