# Engine completeness audit

> Question: is the engine actually complete, or is most behavior being driven by the
> agent composing MCP tools? Answer: **not complete**. 88 tools are not 88 engine
> features. This audit records the gap so it is not hidden by tool counts or small
> source size.

## Evidence

```text
Rust source (all crates)      ~900 KB
GPU shader source             ~36 KB
MCP server                    ~329 KB
scene3d crate                 ~91 KB
88 MCP tools                  flat handlers + design verbs
192 skill drafts              outside repo, no Rust runtime
DSH plugin panel              not implemented
```

Small shader source is not automatically wrong: one uber-shader can be compact. The
real question is where each capability executes.

## Capability matrix

| capability | engine-native | agent/tool glue | missing |
|---|---|---|---|
| 2D compositing | wgpu layers/blends | design verbs | no persistent composition service |
| text/layout | CPU shaping + GPU raster | text tools | no layout engine/editor |
| effects/filters | 7 GPU filters + CPU effects | tool calls per effect | GPU effect graph, layer-level shadow/glow |
| 3D raster | wgpu triangle pass | scene3d tools | no scene editor/precomp runtime |
| 3D ray/path | wgpu + Vulkan shaders | one-shot snapshot tools | no per-frame Vulkan layer, no shared IBL |
| material | CPU/Vulkan/wgpu separate paths | material tools | one runtime, node editor, HDRI, parity |
| mask | MaskSpec backend | mask_set | editor, mattes, tracking, scope UI |
| assets | workspace relative paths | asset tools | registry/index, roots, cache |
| jobs | in-process queue | job tools | durable queue, retries, budgets |
| skills | 1 published | AI reads docs | compiler/runtime/selector |
| plugin panel | none | AI/manual config | Host+Client bundle |

## “各自为战”的具体表现

1. **MCP handlers are the integration layer.** Each tool parses JSON and calls a
   function; there is no single `EngineService` facade shared by MCP, CLI and the
   future DSH panel.
2. **CPU/GPU split is inconsistent.** Effects/filters are CPU reference paths;
   scene3d has separate CPU, wgpu and Vulkan paths; material logic is duplicated
   across shaders and the CPU oracle.
3. **No persistent scene graph.** `design_apply` replaces plans; `scene3d_add`
   snapshots; there is no live scene/material/asset session the panel can edit.
4. **No batch/transaction runtime.** Agent composes many calls; each call repeats
   JSON serialization, validation, renderer lookup and sometimes bake/readback.
5. **Skills are documents, not executable units.** Repo has 8 logic packages
   (1 published, 7 draft); the agent interprets them instead of a runtime
   selecting/compiling recipes. Counts live in [current-state.md](current-state.md).
6. **The plugin panel is config-only.** `@local/ude-settings` v0.1 is installed as
   Settings → UDE; mode/switch/live studio are still absent.

## Performance consequences

```text
per-call MCP JSON encode/decode
per-call validation and workspace path resolution
CPU effects/filters and readbacks
material atlas rebakes at graph/scene boundaries
renderer lazy init but no shared GPU-resident scene
one-shot 3D snapshots instead of a live render graph
```

These are architectural overheads, not micro-optimizations. Adding more tools makes
the surface larger without removing them.

## Target middle layer

```text
EngineService
  Project/Document session
  Scene graph + camera keyframes
  MaterialGraph runtime (one graph, one atlas)
  Asset registry + roots
  RenderGraph (2D + 3D, wgpu; Vulkan optional)
  Job queue + budgets
  Capability/QA reports

Adapters:
  MCP tools   (thin JSON adapter)
  CLI         (thin command adapter)
  DSH panel   (thin Host+Client adapter)
```

Rules:

```text
one capability → one engine service → thin adapters
CPU is oracle/fallback, not a second product
GPU state stays GPU-resident; no per-call reinit
batch/transaction first; tool count is not progress
```

## P0 work

1. Introduce `EngineService` facade; move MCP handler logic behind it.
2. Unify 3D render path: one scene/material contract, wgpu primary, Vulkan optional.
3. Move effects/filters to GPU passes; keep CPU reference only for tests.
4. Add persistent asset registry and job queue.
5. Skill runtime/compiler; plugin panel uses the same service.
6. Performance baseline per operation, not per tool call.

## Acceptance

- One scene/material can be opened, edited, rendered and exported without rebuilding
  a plan from scratch.
- MCP, CLI and panel call the same service methods.
- Effects and scene3d do not have separate CPU/GPU feature definitions.
- Benchmarks report service-level latency, not only shader time.
