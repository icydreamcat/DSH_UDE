# Unified render pipeline

> Status: **not unified yet**. `engine_batch` now supports one optional render after
> all mutations. The next step is `EngineService::render(RenderRequest)` and a single
> RenderGraph; tools must stop rendering on their own.

## Current paths

| entry | backend |
|---|---|
| `render_preview` / `render_export` | wgpu 2D compositor (native) |
| `scene3d_layer_add` | wgpu 3D raster/ray pass |
| `scene3d_add` | CPU scene render → image layer |
| `scene3d_vulkan_add` | Vulkan offline snapshot |
| `material_compare` | CPU + wgpu + Vulkan, three images |

This is why a batch can still produce several renders: each render tool has its own
path, and the agent calls them between mutations.

## Batch render (done)

```json
{
  "operations": [ "..." ],
  "render": { "width": 640, "height": 360, "path": "output/renders/shot.png" }
}
```

- Mutations run first.
- At most one `render_preview` runs after them.
- One transaction, one output sink.
- `render` failure marks the batch failed.

This is a coalescing primitive, not the final render graph.

## Target

```text
EngineService
  apply(operations) -> dirty state
  render(RenderRequest) -> RenderResult
        |
        v
  RenderGraph
    2D layers + 3D scene passes
    wgpu native (primary)
    Vulkan offline (optional hero backend)
    CPU oracle (tests only)
        |
        v
  output sink (UDE_WORKSPACE)
```

Rules:

```text
tools never call a renderer directly
render is explicit at the service boundary
one dirty scene -> one render pass
wgu builds stay GPU-resident; no per-call init/readback
Vulkan is a backend choice, not a separate render pipeline
```

## P0

| id | item | status |
|---|---|---|
| R0 | batch single render | DONE |
| R1 | `EngineService::render(RenderRequest)` | PARTIAL：入口存在，尚未被 preview/export adapter 全部替换 |
| R2 | one RenderGraph for 2D + 3D | MISSING |
| R3 | remove render calls from non-render tools | PARTIAL |
| R4 | GPU-resident scene/material/atlas cache | PARTIAL |
| R5 | service-level render benchmark | MISSING |
| R6 | Vulkan as backend, not separate tool path | PARTIAL |

## Acceptance

```text
- one batch: N mutations + 1 render, regardless of N
- render_preview, export, scene3d and material share one request type
- no tool handler constructs a renderer or calls render functions directly
- 1080p render latency measured at service level, not only shader time
```

## CPU planner + GPU executor (target contract)

```text
MCP tools / panel / CLI
        |
        v
RenderIntent (mutations + desired output)
        |
        v
CPU RenderPlanner
  - validate scene/document
  - build effect/filter graph
  - prepare material atlas / textures
  - cull + tile + sort layers/passes
  - parallel prep on worker threads
  - deterministic merge
        |
        v
RenderGraph (one frame graph)
  2D layers / effects / filters / masks
  3D raster / ray / path passes
  wgpu primary; Vulkan optional backend
        |
        v
one GPU submit -> one readback -> one output sink
```

Rules:

```text
tools never render
CPU plans in parallel; GPU executes in parallel
one transaction -> one RenderGraph -> one submit
no per-tool renderer init, bake, readback or encode
CPU reference is fallback/oracle, not the production frame path
```

The planner must be deterministic: parallel preparation may reorder work, but pass
order, blending and output must not depend on thread scheduling.

## Current gap

```text
batch render coalescing        DONE
EngineService facade           PARTIAL
CPU ray reference parallel     DONE
one 2D+3D RenderGraph          MISSING
CPU planner / pass compiler    PARTIAL: plan before clear; CPU filters explicit; filter+readback+blend+effect+2D content one encoder; group/precomp/scene3d remain
GPU effect/filter passes       PARTIAL: backend is CPU-planned; FrameExecutor owns pending; not one encoder yet
handlers that still render     render_preview/export, scene3d_add, material_compare
3D ScenePort                  PARTIAL: CPU + Vulkan; wgpu pending
```


## Why the current batching is not enough

Deferring command buffers after each layer function returns does not create a CPU
planner. The layer functions still own their encoders and submits; resources are not
allocated by a graph, and Scene3d/readback still submit independently.

A real CPU-planned GPU frame needs:

```text
CPU RenderPlanner
  allocate/reuse transient textures
  declare pass inputs/outputs
  build dependencies/barriers
  choose pass order and batching
  decide CPU breakpoints (if any)

GPU RenderExecutor
  one command encoder
  record every pass into it
  no queue.submit inside layer/effect/scene3d functions
  one submit, one readback copy
```

CPU effects/filters are a hard breakpoint. They cannot be inside a single GPU submit
unless ported to GPU passes; pretending otherwise would be forced merging.

### Refactor order

1. Introduce `FrameGraph` resource handles and `RenderPass` records.
2. Convert layer functions to `record_*` APIs writing into a shared encoder.
3. Convert blend/glass to recorded passes.
4. Record Scene3d passes without internal submit.
5. Put readback copy in the same encoder; submit once.
6. Port CPU filters/effects to GPU passes; otherwise expose an explicit CPU barrier
   and report 2 submits honestly.


## Two-stage CPU decision (review → final)

The service makes the stage explicit:

```rust
RenderStage::Review  // low budget; for AI/human inspection
RenderStage::Final   // full resolution/samples; only after acceptance
```

`RenderRequest::effective_scale()` caps Review at 0.5; Final keeps the requested
scale. Both stages use the same RenderPlanner/RenderGraph. Review is never a
deliverable; Final is the same path at full quality.

Current wiring:

```text
render_preview   Review
render_export    Final
video frames     Final
material_compare Review
```
