# Feature inventory

> Rebuilt from the current 192-skill catalog and 80 approximated techniques.
> This replaces the earlier `feature-gaps.md` list, which predates K/H/O, the
> style-module pass and the route matrix.

## Baseline

```text
techniques            121
  native               39
  approximated         80
  blocked               2
generic missing         0
style modules          23
techniques reachable   48 / 121
```

All 80 approximated entries now carry a feature/fidelity reference. The old generic strings are gone.

## Engine/render feature queue

| id | feature | why it exists | impacted skills | priority |
|---|---|---|---|---|
| F01 | brush / pressure / paper texture | the medium is the technique | c1, c3, l17, l18, l19, l20, l23, l25, paper-cut | P0 |
| F02 | 3D / camera / parallax | flat layers cannot carry real depth | l12, l13, l14, l50, l58, m29, m33, m5, m6 | P0 |
| F03 | character rig / cel | pose-to-pose is not keyframed rectangles | l45, l46, l47, l48, l51, l52 | P1 |
| F04 | volumetric light | blur is not a light shaft | lighting-atmosphere, hand-drawn-light, l59 | P1 |
| F05 | print / overprint / registration | plate logic is not layer opacity | print-plate, risograph, l2, l25, l35, l53 | P1 |
| F06 | shape / particle morph | target point sets, not scale keyframes | b3, m38, v14 | P2 |
| F07 | data/chart engine | manual bars are not data-bound | data-diagram, l10, l13, l14 | P2 |
| F08 | text-on-path / CJK vertical | text layout is not a text layer | l23, m30, text-split | P2 |
| F09 | audio/beat analysis | manual beats are not sync | news-evidence, storyboard-music-map | P2 |
| F10 | ray-traced lighting/refraction | raster effects cannot do glass/caustics | l59, m6, lighting-atmosphere | research |
| F11 | node-based material debugger | 2D/3D 共用 MaterialGraph；设计完成，渲染稳定后实现 | craft-and-material, l59, paper-cut, print-plate | deferred（见 material-system.md） |
| F12 | style-module resolver | style contracts still need executable modules | all 23 styles / 121 techniques | P0 infra |
| F13 | GPU capability tiers | RT/VRAM/fallback must be explicit | F10, F04, F02 | P0 infra |
| F14 | golden/SSIM visual gate | recipe execution is not visual verification | all executable skills | P0 infra |
| F15 | colour channel / grade engine | channel isolation and grade are not effects | channel-combiner-style, duotone, risograph | P2 |
| F16 | handwriting / whiteboard engine | strokes are not a handwriting font | explainer | P1 |
| F17 | broadcast character generator | lower thirds/ticker need a package, not one text layer | news-evidence | P1 |
| F18 | stop-motion capture cadence | low-frame-rate capture is not a tween | stop-motion | P2 |
| F19 | mask production layer | backend MaskSpec exists; no editor/matte/tracking | all local-effect skills | P0 |
| F20 | DSH plugin panel | settings/mode/AI/assets/fonts/recording need a UI | agent operations | P0 |
| F21 | AI image/video providers | generation is outside the MCP loop | image/video skills | P1 |
| F22 | settings / asset roots / font browser | paths/fonts are env-only | all production | P0 |
| F23 | built-in recording | no capture/encode UI | motion/tutorial | P1 |

## Fidelity debt (not engine features)

| id | debt | meaning |
|---|---|---|
| D01 | source-specific composition/art direction | the recipe is a structural demo, not the source frame |
| D02 | live footage / external asset | the source uses footage or a photo asset not present in the engine |
| D03 | typography/asset fidelity | type, lettering or illustration asset differs from source |

These are tracked separately from F01–F18. They do **not** justify adding an engine feature; they justify better references or a blocked status.

## Current status (2026-11-06, v0.8.44)

```text
F02 3D/camera          native Scene3d + compiler + GPU raster/raytrace/pathtrace + Vulkan snapshot
F08 text-on-path/CJK   done
F10 ray-traced light   prototype: GPU + Vulkan path tracing; selected CPU; no hardware RT
F11 node material      P1 CPU + 2D bake + Vulkan atlas; no editor/formal library
F12 style resolver     Python style-router prototype; no Rust runtime
F13 GPU tiers          gap
F14 golden/SSIM        gap
F19 mask production    backend exists; UI/matte/tracking missing
F20 DSH panel          design only
F21 AI providers       not implemented
F22 settings/assets    not implemented
F23 recording          not implemented
```

Active backlog: [master-backlog.md](master-backlog.md).

## F10 — ray tracing, scoped honestly

Do not build a second path tracer for every frame.

Proposed scope:

```text
still/hero frames only, opt-in
  glass refraction / caustics
  soft shadows / contact shadow
  one-bounce reflections
  denoise + progressive preview
```

Required before implementation:

```text
adapter capability probe: RT support, VRAM, max texture, queue support
quality tiers: off / raster approximation / RT preview / RT final
frame budget: 1080p still target, not real-time 4K
fallback: existing raster + screen-space approximation when no RT
job isolation: RT export must not block interactive sessions
```

Hardware tiers:

```text
tier 0  integrated GPU / no RT: raster fallback only
tier 1  RT-capable 8 GB: 1080p preview, denoised still
tier 2  RT-capable 16 GB+: 4K still, higher sample count
```

Non-goals:

```text
real-time ray tracing in timeline playback
RT for every particle/effect layer
replacing the raster pipeline
```

## F11 — node material debugger

Blueprint-style, but not a second general-purpose node editor.

Scope:

```text
material graph (not composition graph)
nodes: texture, colour, roughness, metallic, normal, emission, transmission
debug views: base colour / normal / roughness / transmission / cost
compile to WGSL; reject cycles; typed sockets
budget check before compile
```

Why:

```text
craft-and-material is currently a prose tactic
print/paper/glass need material graphs, not effect stacks
```

Do not duplicate:

```text
effects/filters stay as post-process stack
material graph only describes a surface
```

## Infrastructure queue

| id | item | dependency |
|---|---|---|
| G01 | style module schema + resolver | F12 |
| G02 | profile route runtime | selector |
| G03 | alias/variant runtime in Studio | coverage gate |
| G04 | visual golden/SSIM | F14 |
| G05 | lightweight intent selector | G01/G02 + short codes |

## Ordering

Execution order is maintained in [master-backlog.md](master-backlog.md):

```text
1. DSH panel shell + settings + plan/free mode + asset roots + fonts
2. Mask production layer
3. Material PBR completion + HDRI + QA
4. Skill triage + Rust runtime
5. AI image/video providers + jobs
6. Recording
7. Material/mask editors
8. Residual engine hardening
```

## Acceptance for every feature

- named source skills it unlocks
- GPU capability probe and fallback
- performance budget at 1080p / 4K
- no duplicate with existing effect/filter/material path
- `layer_update`-equivalent mutability
- recipe migration test
- skill docs and route/code update
- visual golden test
