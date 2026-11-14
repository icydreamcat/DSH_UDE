# 当前状态（上下文恢复入口）

> 快照：2026-11-14，开发构建 `0.8.462`（dev checkpoint；**未发布**）。Git push 只是开发同步。**AI 恢复上下文**：本页 → [architecture.md](architecture.md) → [master-backlog.md](master-backlog.md) → [dsh-plugin-panel.md](dsh-plugin-panel.md)。  
> **人理解 why**：[technical-explainer.md](technical-explainer.md)。
> **文档清点**：[doc-inventory.md](doc-inventory.md)。

- **构建冻结**：主机 rustc 随机崩溃，release 构建暂停；`tools/bin/ude.exe` 仍是上一版可用二进制，最新源码未构建。见 [build-stability.md](build-stability.md)。
- **R11 规划**：[roadmap-r11.md](roadmap-r11.md)（矢量函数化 / 音频合成 / 图形学论文 / 工具模式），均为 PLANNED。
- 主路线：**矢量重建**（可控/可拆解的原生 path），手绘流程已退役。见 [vector-reconstruction.md](vector-reconstruction.md)。

## 已经能跑

- Rust workspace：`ude-core` / `ude-gpu` / `ude-encode` / `ude-project` / `ude-mcp` / `ude-cli` / `ude-vectorize` / `ude-matte`，实验 `ude-scene3d`。
- 边界基座：`ude-matte` 提供 `EdgeField` / `AlphaMatte`；矢量化/抠图尚未迁移。
- MCP stdio：**112 tools / 12 resources / jobs**；`mcp-ude` active；DSH rc.3 auto 协商已走 **2026-07-28 modern**（`server/discover` + per-request `_meta`）。
- Toolsets：`all / design / session / project / audio / output / scene3d`。
- 2D：Document / GPU / 图层 / 文字 / 矢量 / 图像 / 视频 / 音频 / PSD / `.udep` / jobs。
- 矢量：schema v4 `VectorSubpath`；三层导出（无 children）；`.udep` 约 1.1MB；PSD 三层。
- 文字：rich runs、vertical CJK、`text_on_path`、`text_split/reflow`。
- 字体：**无内置字体**，只读 OS fontdb；显式 family 缺失会报错。
- 矢量：fill / holes / even-odd / nonzero / rounded / 4× MSAA。
- 变换：scale / rotation / skew / 2D projective perspective。
- 滤镜：13 canvas filters；GPU 8 条；GPU filter + readback + blend + effect + 2D content 共用 encoder；每帧按 layer 顺序单 encoder；2D group/precomp 递归录制，无 readback；scene3d CPU/GPU raster/ray 也已共用帧 encoder；CPU barrier 显式；staging buffer + 全画布 transient 纹理帧末池化复用；rect/ellipse/path/image/video/text/particle 无 effect/mask 时使用 layer-local target。
- Effects：10 layer effects；GPU 7 条（GradientOverlay 新增，Normal/≤16 stops）。
- 3D native：`LayerKind::Scene3d` + camera keyframes；GPU raster/raytrace/pathtrace；Vulkan snapshot 后端；ScenePort 已覆盖 CPU/wgpu/Vulkan；`scene3d_preview` 入口走 `CpuScenePort`。
- Vulkan：lazy project context；C ABI raw RGBA；MaterialGraph atlas；quality presets；contact shadow；denoise。
- 2D/3D 材质：MaterialSpec P0；MaterialGraph CPU evaluator；2D bake；3D CPU；Vulkan atlas 采样。
- Mask 后端：rect/ellipse/path + feather/invert/opacity + layer mask_keys + effect/filter scope。
- 视频：1080p MP4/WebM/GIF、音频 mux、jobs；30 秒 motion proof。
- Skill Factory + Review Studio；repo 发布索引 8 个 logic 包（1 published + 7 draft）；Factory staging `output/research` 另有 192 个 draft 包（121 technique / 28 profile / 23 style / 20 logic；177 pending + 14 approved + 1 缺 review）。

## 完整度

Observation channel：O0/O1/O2 DONE（session/selection/frame/diff/receipts）；O3/O4 PARTIAL。

Recorder：FFmpeg display/window + h264 实测；AI tools 已接；AI 录制默认拒绝（policy/env）；独立进程/面板/系统 loopback 未做。

Manifest：子代理写 `projects/<id>/artifacts/design/manifest.json`，主代理 load/accept。

Skills：8 个 logic 包通过 validator；1 published（plan-before-mutate）、7 draft。硬流程见 hard-workflows.md。

Panel：`Settings → UDE` v0.1 已安装（含 Block 策略 A/B、常驻数、层级/宽度）（中文优先/英文兜底、参数 `?` 帮助、模式中文标签；Recording 源/音频来自 Host 枚举桥，开始/停止/计时接 `ude-recorder.exe`（无控制台）；design/canvas/aiAllowed/recording defaults/CPU/GPU mode 已由 Settings 快照消费；planLock 默认双模式开启，关闭后直接调用工具；execution_recipe 已接（兼容 workspace/output 父级 cache））；保存后重启。

Panel scope clarified：**DSH Settings 配置页**，不是 live studio；无画布/时间线/Review 控件。

Panel requirements clarified：RT intensity=光追/光栅混合、1080p/4K=canvas 预设、录制=独立 OBS 类工具且 AI 可调用、skill 分官方 curator/用户自担；无独立 SuperAgent 模式。设计见 recording.md、skill-governance.md。

112 tools（design toolset 74）≠ 完整引擎。当前 active 缺口见 [master-backlog.md](master-backlog.md) §2。`EngineService` 已拥有 Session 和 `execute` 事务边界，但 MCP handlers 仍接收 `&mut Session`。渲染侧已删掉 `RenderGraph` 包装型，统一为 `RenderPlan → FrameGraph`；仍未做到 one command encoder。见 [architecture.md](architecture.md) 与 [render-pipeline.md](render-pipeline.md)。

## 还没完成（active）

- **Mask 生产层**：无 mask editor UI、add/subtract/intersect、alpha/luma/track matte、adjustment layer、mask tracking、matte export。后端有基础 mask，不等于用户可见的蒙版做完。
- **Material 双路径**：wgpu ray 已采样 MaterialGraph albedo/normal/roughness/metalness/specular/ior；raster 未接，transmission 未使用；Vulkan 已有 atlas。见 [material-parity.md](material-parity.md)。
- **Material 生产层**：`specular/ior/transmission` 已进 extra atlas；alpha/双面玻璃/吸收未完成；无 HDRI/prefiltered env；无 transmission/refraction；无 mipmap/anisotropy；无 GPU material codegen；无 node editor；无正式材质库。
- **Skill runtime**：无 `skill.search/read/compile/categories`；无 Rust selector/resolver/compiler；Factory staging 192 drafts 未 triage。
- **DSH plugin panel**：v0.1 已安装（Settings → UDE，仅配置页）；live studio 未实现。见 [dsh-plugin-panel.md](dsh-plugin-panel.md)。
- **Plan/free mode**：panel 保存 defaultDesignMode/defaultPlanLock；运行中 mode 由 EngineService 持有，panel 不做 live 切换。
- **AI image/video**：无 provider 配置、任务、导入、预算/凭证。
- **Settings/assets/fonts**：面板 v0.1 已有 Settings 配置；多素材根目录/完整系统字体列表仍未完成。
- **Recording**：FFmpeg/recorder 后端与面板开始/停止已有；独立进程/系统 loopback/完整录制 UI 仍未完成。
- **Engine residual**：GPU denoise、mipmap、native per-frame Vulkan layer、adjustment layer、audio automation、`.udep` hardening、schema/CI。
- **Docs**：历史 gap 文档多份重复；以 master-backlog 为准。

## 渲染

batch 已支持 mutation 后单次收尾渲染；统一 2D+3D FrameGraph / one encoder 尚缺。见 [render-pipeline.md](render-pipeline.md)。

## 大小口径

见 [size-budget.md](size-budget.md)。当前 repo 4.20MB、engine runtime ~21MB、ffmpeg 78MB 外部可选。

## 关键事实

```text
version:           v0.8.462
tools:             112
tests:             88 targeted (ude-mcp 48 / ude-gpu 40)
toolsets:          all 112 / design 74 / session 28 / project 19 / audio 6 / output 8 / scene3d 3
skills:            8（repo 发布索引）
factory drafts:    192（output/research staging；未发布）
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
