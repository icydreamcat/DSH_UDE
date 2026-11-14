> **历史归档，不是现状。** 快照 v0.8.247，2026-11-12。  
> 状态、ID 和计数已被后续实现推翻；只用于追溯。当前 backlog 是 [../master-backlog.md](../master-backlog.md)。  
> 归档原因：102 个未闭合 ID 中大量已实现或与 current-state 冲突，继续维护会产生假剩余量。

# UDE Master Backlog

> **硬规则（每次实验前先读）**
>
> 禁止写死 `N` / `tolerance` / `min_area` / `max_delta` / `sigma`
> 作为模型参数。所有尺度、阈值、控制点数必须由局部证据动态推导：
> 两侧 coverage 误差、局部噪声/方差、边界支持度、区域尺度。
>
> 采样已干净时，两个色域的 interface 由双侧约束求唯一解；
> 不允许用全局常数或手调预算替代它。
>
> 实验纪律：冻结基线，只改一个动态机制；禁止单图/单指标结论。


> Single active backlog. Snapshot: 2026-11-14, dev build `0.8.462`（未发布）.  
> **当前构建冻结**：主机不稳，release 构建暂停；最新源码不等于已交付二进制。  
> **R11 规划**：[roadmap-r11.md](roadmap-r11.md)（矢量函数化 / 音频合成 / 图形学论文 / 工具模式）。
> Counts are not frozen here; re-measure per crate. Last measured:
> vectorize 43, encode 9, project 18 + compat 9, mcp 44.
> Engine version source is `engine/Cargo.toml`.
>
> Status: `DONE` / `PARTIAL` / `MISSING` / `BLOCKED` / `DEFERRED`.
> This document replaces ad-hoc gap lists. Historical analyses stay as history,
> not as current status.
| D30 | resolution / supersampling | DONE：resolutionScale 1–4；1x 19.59 / 2x 23.31 PSNR；color family 合并阈值修复 |

## 0. External reference study

Research notes from video-shotcraft, EAC design world, guizang design,
Code2Video, Multiplane and the local director pack:
[reference-projects.md](reference-projects.md).

**Decision:** these are research references, not active roadmap items. Their
production workflows must not be forced into UDE. Active work is §0.2/§0.3 and
§A–H engine gaps.

## 0.1 Priority summary

```text
P0  Vector: golden set + subpixel contour + hair line density
P0  Mask production layer + DSH plugin shell + plan/free mode
P0  Vulkan material parameter completion (specular/IOR/transmission/HDRI)
P0  Skill runtime + draft triage
P0  Settings / asset roots / system fonts / recording controls
P1  AI image/video provider adapters + jobs
P1  Material graph editor / texture quality
P1  Docs cleanup + schema/CI
P2  Node editor, advanced materials, motion/audio polish
```

Definition of done: tool + persistence + UI/config path + tests + docs. A backend
struct alone is not done; a preview alone is not production.

---

## 0.2 Engine middle layer

**97 tools are not 97 features.** Current handlers are the integration layer, not a
shared engine service. Audit: [completeness-audit.md](completeness-audit.md).

| id | item | status |
|---|---|---|
| E0 | `EngineService` facade shared by MCP/CLI/panel | PARTIAL：adapter 旁路关闭；内部 handler 仍 &mut Session |
| E1 | persistent scene/material/asset session | PARTIAL：document/selection/workspace save/load；assets 外置 |
| E2 | GPU effect/filter graph (CPU oracle only) | PARTIAL: FrameGraph order; 7 filters; ColorOverlay+Stroke+DropShadow+OuterGlow+InnerGlow GPU; other effects CPU |
| E3 | unified wgpu/Vulkan scene path | PARTIAL |
| E4 | durable job queue + budgets | PARTIAL: budget=16; job metadata persisted as interrupted; no resume |
| E5 | project-level benchmark, not shader-only | PARTIAL: service+CLI; empty-project smoke, rich fixture pending |

## 0.3 Unified render pipeline

See [render-pipeline.md](render-pipeline.md). Batch coalescing is done; service-level
`render(RenderRequest)` and one RenderGraph are missing.

| id | item | status |
|---|---|---|
| R0 | batch single render | DONE |
| R1 | `EngineService::render` facade | PARTIAL：`ude-service` 渲染/材质/场景服务；adapter 仍在 ude-mcp |
| R12 | material preview/swatch via service | DONE |
| R13 | material_compare CPU/wgpu via service | DONE |
| R14 | VulkanBridge in service | DONE |
| R2 | one 2D+3D RenderGraph | PARTIAL：Scene3d pass kind 已有；GPU 未合并 |
| R3 | no tool-level rendering | PARTIAL |
| R4 | GPU-resident scene cache | PARTIAL |
| R5 | service-level benchmark | DONE: ude benchmark + project fixture |
| R9 | CPU `RenderPlanner` (parallel, deterministic) | PARTIAL：确定性 pass 列表已有；并行准备/GPU 消费未接 |
| R10 | one RenderGraph → one GPU submit/readback | PARTIAL: GPU-only submit=1；CPU barrier 显式多提交；尚未 one encoder |
| R11 | tools emit intents, never render | PARTIAL |
| R7 | CPU reference parallel (Rayon) | DONE：640² 16spp 45→7.8s (8 threads) |
| R8 | CPU effects/filters parallel | MISSING |

## 0.5 Agent observation channel

MCP tools compress actions; they must not isolate live feedback. Observation is a
separate resource channel: [agent-observation.md](agent-observation.md).

| id | item | status |
|---|---|---|
| O0 | revision/dirty + selection + frame cache + receipt results | DONE：ude://session/selection/frame、cache、frameId |
| O1 | `engine_apply` batch/atomic + explicit `engine_render` | DONE：engine_apply 统一入口 + atomic + receipt；engine_batch 兼容 |
| O2 | diff/changed IDs/bbox | DONE：ude://diff/{from}/{to} 返回 bbox + overlay |
| O3 | ROI / multi-resolution frames | PARTIAL：裁剪/缩放 DONE；ROI 重渲高分辨率 TODO |
| O4 | diagnostics / QA overlay resources | PARTIAL：`ude://diagnostics/{revision}` DONE；overlay TODO |
| O5 | DSH **Settings** panel: design defaults/performance/recording/assets/AI/skills | **PARTIAL：Settings→UDE v0.1 已安装；运行时消费/技能审批/服务端测试 TODO** |

Rules:

```text
mutation does not auto-render
same revision/view/stage returns cached frame_id
tool results carry handles, not full documents
selection is readable without a tool call
panel is required, but not before requirements are supplied
```

**Panel requirements received; extra requirements/open decisions pending.** Capture entry/layout, live state, selection
semantics, Review→Final flow, jobs/lease/errors, i18n/theme, performance, and
mutation permissions before coding. See [agent-observation.md](agent-observation.md) §10.1.

## 0.4 Reference forms (kept, not active)

Reference catalog: [reference-projects.md](reference-projects.md) §8.

- **A functional/technical contracts**: HOLD; localize/integrate after engine closure.
- **B engine old debt**: active; see §0.2/§0.3 and §A–H.
- **C product surface**: deferred; keep forms, do not build now.

This is a catalog, not a commitment. Production workflows from other projects are
not forced into UDE.

## A. Material system

> **Quality gate:** [material-quality.md](material-quality.md). Current render is **not** shippable.
>
> **Dual-path rule:** wgpu native and Vulkan must consume the same material bake.
> Current matrix: [material-parity.md](material-parity.md). wgpu graph sampling is missing.

| id | item | status | notes |
|---|---|---|---|
| A0 | dual-path material parity | MISSING | wgpu native does not sample MaterialGraph; no image diff |


Current: `MaterialSpec` P0, `MaterialGraph` CPU evaluator, `material_preview`,
2D bake layer, CPU 3D graph, Vulkan atlas sampling, quality-dependent atlas.

| id | item | status | notes / acceptance |
|---|---|---|---|
| A1 | `MaterialSpec` flat params | DONE | base_color/roughness/metalness/specular/ior/transmission/emissive/opacity |
| A2 | MaterialGraph IR + CPU evaluator | DONE | Color/Scalar/UV/Texture/Mix/Multiply/NormalMap/BumpHeight/BSDF/Output |
| A3 | `material_preview` material ball | DONE | CPU reference; 512 ≈ 37ms |
| A4 | 2D material bake layer | PARTIAL | `material_layer_add`; baked image only, graph edits require re-bake |
| A5 | 3D CPU MaterialGraph | DONE | 256² bake + bilinear; 320 ≈ 106ms, 512 ≈ 178ms |
| A6 | 3D Vulkan MaterialGraph | PARTIAL | atlas + storage buffer; bilinear albedo/normal/roughness/metalness/emissive |
| A7 | Vulkan `specular` / `ior` / `transmission` | PARTIAL | extra atlas buffer wired; specular/ior in F0, transmission refraction branch; alpha/refraction still approximate |
| A8 | HDRI / prefiltered environment | MISSING | procedural studio environment only; metal still unconvincing |
| A9 | GGX + Fresnel correctness | PARTIAL | direct GGX + Schlick added; environment not prefiltered |
| A10 | alpha / transmission / refraction | PARTIAL | single-sided refraction branch; no alpha compositing/absorption/two-sided glass |
| A11 | atlas mipmap / anisotropy | MISSING | storage buffer bilinear only |
| A12 | texture color management | MISSING | sRGB/linear/ACES path not settled; textures treated in place |
| A13 | UV / tangent / texture transform | PARTIAL | plane/box/sphere UV; no texture offset/rotation node |
| A14 | MaterialGraph validation / cycles / constant fold | PARTIAL | basic validate; no cycle check/optimizer |
| A15 | GPU material codegen | MISSING | atlas bake, not graph execution on GPU |
| A16 | node editor / graph UX | MISSING | no DSH material panel |
| A17 | formal material presets/library | MISSING | 13 old PBR texture sets are fixtures, not library |
| A18 | advanced materials | DEFERRED | clearcoat/sheen/subsurface/anisotropy |
| A19 | material QA / image diff | MISSING | no golden/SSIM for material |
| A20 | 2D live material (non-baked) | MISSING | 2D graph only baked snapshot |
| A21 | shared `MaterialAtlasBake` | DONE | ude-scene3d owns bake; Vulkan consumes it |
| A22 | wgpu atlas sampling | PARTIAL | ray 3D samples albedo/normal/roughness/metalness/specular/ior; raster missing; transmission sampled but unused |
| A23 | `material_compare` + image diff | DONE (basic) | tool renders CPU/wgpu/Vulkan + MAE/RMSE/PSNR; no SSIM; differences now shading/tonemap, not camera |

**Gate before formal library:** A7, A8, A9, A11, A12, A17, A19.

---

## B. Mask system（用户可见的蒙版还没做完）

Backend already has `MaskSpec` rect/ellipse/path + feather/invert/opacity,
layer `mask_keys`, effect/filter `scope`. This is **not** a production mask UI.

| id | item | status | notes |
|---|---|---|---|
| B1 | rect/ellipse/path mask backend | DONE | GPU + CPU + keyed mask |
| B2 | mask editor UI | MISSING | create/edit handles, feather handles, overlay, invert |
| B3 | mask add/subtract/intersect | MISSING | boolean composition |
| B4 | per-effect / per-filter scope UI | MISSING | scope exists in API; no panel |
| B5 | alpha matte / luma matte / track matte | MISSING | not implemented |
| B6 | adjustment layer + mask | MISSING | only scoped filters |
| B7 | mask from channel / asset alpha | MISSING | no matte source |
| B8 | mask transform / tracking | MISSING | no tracker |
| B9 | mask copy/paste/duplicate/combine | MISSING | UI/API convenience |
| B10 | mask keyframe interpolation robustness | PARTIAL | same shape/point-count only |
| B11 | mask export / matte export | MISSING | no alpha matte output |
| B16 | free mode architecture gate | DONE：designMode 后所有模式先写 global architecture |
| B15 | review → final two-stage render decision | DONE：RenderStage Review/Final；Review scale cap 0.5 |
| B12 | mask preview / QA | MISSING | no overlay/onion/quality view |
| B13 | mask panel in DSH plugin | MISSING | depends D1/D2 |

**Definition of done for B:** user can create 2 masks, combine, feather, keyframe,
scope an effect, and see the result without editing JSON.

---

## C. Skills

Current: 192 draft packages, 1 published (`logic/plan-before-mutate`),
Python style-router prototype, no Rust runtime.

| id | item | status | notes |
|---|---|---|---|
| C1 | skill schema/validator | DONE | `skill-schema.md`, Python factory |
| C2 | 192 draft triage | MISSING | 178 pending + 14 approved; duplicates/aliases not resolved |
| C3 | publish workflow | PARTIAL | 1 published; review queue manual |
| C4 | `skill.search/read/compile/categories` MCP | MISSING | blocks runtime |
| C5 | selector / resolver / compiler (Rust) | MISSING | Python prototype only |
| C6 | style module resolver | PARTIAL | style-router prototype; no Rust runtime |
| C7 | route coverage | PARTIAL | 48/121 techniques reachable |
| C8 | executable recipe + golden tests | MISSING | many recipes prose/models |
| C9 | skill versioning / aliases / deprecation | MISSING | draft packages drift |
| C10 | skill browser/publish UI in DSH | MISSING | depends D1/D2 |
| C11 | source coverage / fidelity debt | PARTIAL | 328 imported, 5 blocked; D01–D03 debt |
| C12 | material/3D skills | MISSING | `craft-and-material`, 3D skills need executable recipes |
| C13 | category cleanup / duplicates | MISSING | 23 styles / 28 profiles / 121 techniques need canonicalization |
| C14 | hard workflow spec (design modes/manifest/recording/approval) | DONE | [hard-workflows.md](hard-workflows.md) |
| C15 | logic skill drafts: rules, requirements, recording, assets, AI, curation, performance | DRAFT | 7 packages; validator ok; not indexed/published |
| C16 | enforce hard workflow in tools/engine | PARTIAL：planLock + RegionRevision + artifact handoff + document binding + skill approval gate |

**First cleanup:** dedupe approved vs published, assign owner/status, archive
rejected drafts, publish only tested recipes.

---

## D. DSH plugin panel

> Size scope: a DSH plugin does not exist yet. When it does, measure it separately;
> never include ffmpeg or experiment outputs. See [size-budget.md](size-budget.md).


Design: [dsh-plugin-panel.md](dsh-plugin-panel.md). Engine stays MCP-native;
the panel is a DSH Host+Client bundle, not an engine plugin ABI.

| id | item | status | acceptance |
|---|---|---|---|
| D1 | Host+Client bundle in workspace | MISSING | install via `plugin_manager.install_bundle`; no profile hand-editing |
| D2 | Settings section shell | DONE：Settings→UDE 安装并注册 settings.section；中文优先/英文兜底 |
| D3 | design mode defaults: rules / free | DONE：Settings → ude-settings.json → MCP Session 默认 |
| D4 | mode + planLock persistence | MISSING | designMode + write policy persisted; guard reads planLock |
| D5 | Settings schema/page | PARTIAL：design/canvas/aiAllowed/recording defaults 已消费；CPU/GPU 已进环境；RT/SPP/GPU 实选待接 |
| D6 | asset roots manager | MISSING | add/remove/reorder shared/project/external roots; read-only flags |
| D7 | system fonts browser | MISSING | family/style/path list from OS font DB; search/preview |
| D8 | AI provider config | MISSING | image/video: CLI or API, endpoint/model/key, timeout, budget |
| D9 | AI generate/import actions | MISSING | generate → asset → layer; status/cancel/dry-run |
| D10 | recording defaults in Settings | MISSING | source/audio/codec/bitrate/folder/aiAllowed; start/stop outside |
| D11 | skill approval settings | MISSING | official/local list, approve/revoke, curator status |
| D12 | material editor | DEFERRED | not a Settings panel; separate editor later |
| D13 | mask editor | DEFERRED | not a Settings panel; separate editor later |
| D16 | performance panel: CPU cores, discrete GPU, RT mode/intensity/SPP | MISSING | intensity = RT/raster blend; 1080p/4K = canvas preset |
| D17 | standalone recorder + AI-callable tools | PARTIAL：`ude-recorder.exe` + controls；recording defaults 已进 MCP |
| D18 | asset categories: icon/material/sfx/user imports | MISSING | roots + license/hash + missing report |
| D19 | skill governance: curator + local approval | PARTIAL：local approval store + `engine_apply.skill` gate；panel/curator 未接 |
| D24 | design strategy A/B settings | PARTIAL | Settings fields + snapshot; UI installed; role pipeline not yet enforced |
| D25 | PM / Design Lead / Block Designer / Executor role gates | PARTIAL：execution_recipe + BlockBrief/BlockDesign/summary/review artifacts；常驻池待接 |
| D26 | role-scoped tool visibility / recipe | PARTIAL：executor hides management；block-designer scope；design-role visibility TODO |
| D27 | design_read / design_apply for UDE IR | MISSING | selection, revision, structured created/changed/removed |
| D21 | rules manifest: global → regions → merge; main accepts; regions independently revisable | PARTIAL：artifact persistence/load + revise_region；面板未接 |
| D22 | broad asset registry types | MISSING | image/vector/video/audio/font/3d/material/texture/lut/template/document/other |
| D14 | diagnostics summary | MISSING | read-only version/backend/paths in Settings |
| D15 | command palette/shortcuts | DEFERRED | not a Settings panel |

---

## E. AI image/video integration

| id | item | status | notes |
|---|---|---|---|
| E1 | provider abstraction | MISSING | `kind: cli|api`, capabilities, timeouts |
| E2 | image adapters | MISSING | local CLI / HTTP API |
| E3 | video adapters | MISSING | local CLI / HTTP API, async polling |
| E4 | job queue + cost cap | MISSING | reuse UDE jobs; budget/dry-run |
| E5 | asset ingestion + provenance | MISSING | license/source/prompt metadata |
| E6 | prompt templates from skills | MISSING | style/technique → prompt |
| E7 | secrets storage | MISSING | DSH credential store; never plain settings |
| E8 | offline/fake provider tests | MISSING | CI without network/keys |

**Decision needed:** which providers are first-class (ComfyUI? OpenAI? Runway?
Kling? local CLI?). Until then keep adapters generic.

---

## F. Settings / assets / fonts

| id | item | status | notes |
|---|---|---|---|
| F1 | settings schema + file | MISSING | versioned JSON, migration |
| F2 | custom asset roots | MISSING | precedence, scan, missing-file report |
| F3 | system font list tool/resource | PARTIAL | capabilities summary only; no full list/preview |
| F4 | workspace/cache/temp paths | PARTIAL | env-driven; no UI |
| F5 | cache cleanup | MISSING | material/render/AI caches |
| F6 | plugin settings persistence | MISSING | Host config / credentials |

---

## G. Recording

| id | item | status | notes |
|---|---|---|---|
| G1 | RecorderService + panel controls | DONE：`ude-recorder.exe` 无控制台；Settings 开始/停止/红点/计时 |
| G2 | display/window source enumeration | DONE：Settings live bridge + `recording_sources` |
| G3 | audio source: mic/system/both | PARTIAL：Settings 枚举音频设备；system loopback 未启用 |
| G4 | encode settings | DONE：h264/h265/vp9/prores + fps/bitrate/folder 实测 |
| G5 | AI-callable recording tools | DONE：sources/start/status/stop + `ude://recording`；panel start/stop |
| G6 | output → asset registry | MISSING：目前只返回 path |
| G7 | permissions/privacy | PARTIAL：AI 录制 policy gate DONE；面板红点/计时未做 |

Design: [recording.md](recording.md).

---

## H. Engine/core residual

| id | item | status | notes |
|---|---|---|---|
| H1 | GPU denoise | MISSING | CPU Rayon denoise now ~31ms @640 |
| H2 | atlas mipmap/anisotropy | MISSING | see A11 |
| H3 | native per-frame Vulkan layer | MISSING | Vulkan is static snapshot / MaterialGraph atlas |
| H4 | 3D precomp nesting | PARTIAL | native Scene3d + precomp; Vulkan snapshot |
| H5 | selected receiver pass | PARTIAL | local expanded bbox |
| H6 | adjustment layer | MISSING | |
| H7 | motion primitives | PARTIAL | text/particle/path; no shape morph/transition |
| H8 | audio automation | MISSING | static volume only |
| H9 | `.udep` hardening | PARTIAL | missing FlatBuffers/journal replay |
| H10 | JSON schemas / CI | MISSING | report/document/mcp/project schemas |
| H11 | hardware ray query | BLOCKED | wgpu 30 no ray-query API; Vulkan RT interface reserved |

---

## V0. Boundary substrate

| id | item | status | notes |
|---|---|---|---|
| B0 | `ude-matte` EdgeField + trimap alpha | DONE | crate + 4 tests；未接 vectorize/mask |
| B1 | 0.5 iso-contour / shared boundary | PARTIAL | 环/细长/凹形 fixture dropped=0；真实图 trimap 噪声 → dropped 5233 |
| B2 | Chamfer 精度门 + 约束拟合 | MISSING | 目前仅 RDP，无约束拟合 |
| B3 | 原理验收 A/B/C | MISSING | 见 matte-acceptance.md；未过门前不接生产 |
| B4 | 真实图固定 trimap | DONE | selection+窄 band：dropped 16，轮廓贴剪影 |
| I7 | 历史错误结论标注 | DONE | vectorize-ab.md「历史结论更正」 |

## S. Selection / Mask architecture

| id | item | status | notes |
|---|---|---|---|
| S1 | Selection/AlphaPlane 类型 | DONE | id/alpha/confidence/vector/provenance/revision |
| S2 | MatteService | DONE | select/refine 最小版；refine 失效 vector |
| S3 | vectorize 消费 Selection | MISSING | 未迁移 |
| S4 | Mask 引用 Selection | MISSING | 现 MaskSpec 仍是几何 |
| S5 | AI 工具操作 SelectionId | MISSING | 未接 |
| S6 | 旧 mask/path 降为 fallback | MISSING | 未迁移 |

## V. Vectorization current debts

| id | item | status | notes |
|---|---|---|---|
| V1 | subpixel contour / edge anti-alias | PARTIAL | geometric + 椭圆先验；pixel 大容差在 color-sea3 失败（21.3 vs 32.25） |
| V2 | hair line density / long-line chain | PARTIAL | 线层全原图可跑；复杂头发仍偏密 |
| V3 | line/color boundary consistency | PARTIAL | 线层与色块边界仍是两条路径 |
| V4 | SVG importer | MISSING | 仓库未发现 importer；只确认 SVG 输出 |
| V5 | PSD vector smart object | MISSING | 当前 PSD 是栅格层，不是矢量对象 |
| V6 | v3→v4 migration explicit test | MISSING | 迁移代码有，专项测试未补 |
| V7 | golden benchmark | MISSING | 需要固定图集 + 边缘 F1/PSNR/成本 |
| V8 | fit / contour controls | DONE | `--fit-epsilon` / `--contour-smoothing`；A/B 无收益 |
| V9 | `.udep` vector snapshot | DONE | 三层、无 children、约 1.1MB |
| V10 | UDE v4 checkout/render/PSD | DONE | project_checkout + Vulkan + PSD 已验证 |

Vector is the current focus; other P0/P1 items are not cancelled.

## I. Documentation cleanup

| id | action | status |
|---|---|---|
| I1 | single active backlog | DONE (this file) |
| I2 | counts → 93 tools / 145 tests | DONE |
| I3 | mark historical docs | `adobe-feature-audit.md`, `gap-audit.md`, generated inventories |
| I4 | remove completed items from active gaps | tool-gaps/feature-inventory |
| I5 | mask/material/skill/plugin docs cross-linked | in progress |
| I6 | generated tool inventory refresh | TODO |

---

## J. Execution order

```text
0. O0/O1                       observation channel: revision, cache, receipts
1. D1/D2/D3/D5 + F1/F2/F3/F4   DSH shell, mode, settings, assets, fonts
2. B2/B3/B4/B12                 production mask UI/editor
3. A7/A8/A9/A11/A12/A17/A19    material PBR completion + HDRI + QA
4. C2/C4/C5/C6                 skill triage + Rust runtime
5. E1–E8                       AI providers + jobs
6. G1–G6                       recording
7. A16/D12/D13                 editors (material/mask)
8. H1–H11                      residual engine hardening
```

## K. Removed / no longer active gap claims

**SuperAgent mode removed (v0.8.110).** Rules mode is the local superagent
(PM / Design Lead / Block Designer / Executor); free mode is one session with
region-scoped, on-demand tool/skill ports.


These are done and must not be re-listed as open gaps:

```text
F08 text-on-path + vertical CJK
native Scene3d layer + camera keyframes
scene3d_add static snapshot
Vulkan lazy backend + C ABI + atlas MaterialGraph
MaterialSpec P0
2D/3D CPU MaterialGraph
basic rect/ellipse/path mask backend
OS-only font validation
rich text runs / text_split / text_on_path
```

---

## L. R11 planning (2026-11-14)

完整规划见 [roadmap-r11.md](roadmap-r11.md)。状态均为 `PLANNED`，不是 DONE。

| id | 方向 | 状态 | 边界 |
|---|---|---|---|
| R11-1 | 矢量函数化（论文驱动） | PLANNED | 不替换冻结 vector 路径；不搬开源实现 |
| R11-2 | 内置机械合成 + 外置语音模型 | PLANNED | TTS 模型不捆绑；provider 与 ffmpeg 同级 |
| R11-3 | 图形学管线/风格化着色论文与 benchmark | PLANNED | 先论文矩阵和上限，不先堆 pass |
| R11-4 | 工具模式（无模型决策） | PLANNED | 外部软件/AI 直调；EngineService 仍是边界 |
| R11-5 | 外部依赖自检/一键修复 | PLANNED | allowlist + sha256；不静默下载，不捆绑模型 |

构建冻结：

```text
BLD-1  release 构建暂停，等主机稳定
       保留 tools/bin/ude.exe 上一版可用二进制
       最新源码已提交但未构建；不得声称已交付
       恢复后先过 A4 / 4K 回归，再替换二进制
```
