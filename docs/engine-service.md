# Engine Service / middle layer

> Status: **execution ownership not migrated**. `EngineService` currently owns
> Session + persistence only. `CommandHandler` and `EngineService::execute` were
> removed because they called back into MCP. MCP tools still hold `&mut Session`
> and execute commands/resources directly. This document's target is the service
> execution boundary; the current code does not satisfy it yet.

## Why

The agent currently composes many MCP calls. That works, but each call repeats JSON,
validation, workspace lookup and sometimes a render/bake. Effects are rebuilt per
component instead of reused. The middle layer gives the agent one place to schedule
work and reuse effects.

## Current surface

### `engine_batch`

```json
{
  "atomic": true,
  "operations": [
    { "name": "layer_add", "arguments": { "x": 0, "y": 0, "w": 100, "h": 40, "fill": "#fff" } },
    { "name": "effect_copy", "arguments": { "from_layer": "hero", "to_layers": ["card-1", "card-2"] } },
    { "name": "transform_set", "arguments": { "layer_id": "card-1", "rotation": 8 } }
  ]
}
```

- One MCP roundtrip for many tools.
- `atomic: true` restores the document, design plan, concept and revision if a later operation fails.
- Per-operation results returned in order.
- Limit 64 operations.

The batch now calls the internal `dispatch_tool` directly instead of recursively
calling the public MCP `call_tool`. There is one outer transaction/commit, not one
commit per operation.

Renderer and material preview ownership moved to the `ude-service` crate:

```text
ude-service::RenderService
  owns GpuRenderer
  render_document / render_with_cancel / render_layer
  MaterialService::preview / swatch / compare_cpu_wgpu / compare_all
  SceneService::preview
  VulkanBridge（lazy DLL；优先 workspace/tools/bin）
  RenderPlanner::plan(document) -> RenderPlan
  no GpuRenderer import in ude-mcp
```

Current session service owns the session, but not execution:

```rust
pub struct EngineService { session: Session }
EngineService::new() / with_workspace(path)
EngineService::session() / session_mut()
EngineService::save_session() / load_session()
// no CommandHandler
// no execute(name, args)
```

`engine_batch` still lives in MCP and calls `dispatch_tool` directly.  
This is the known architectural mismatch, not the target state.

`RenderPlan` now lives in `ude-core`; `GpuRenderer` consumes its layer pass order.
Layer order and effect/filter **indices** are read from the plan; the renderer no
longer counts or guesses which effect/filter to run. `RenderGraph` is the plan-backed entry point.
2D layer blends are accumulated and submitted once; Scene3d still submits its own
GPU work internally. Video frames go through RenderService, so each frame is planned
by the same planner. This is still not one merged 2D/3D graph.
Renderer/jobs/audio files are not transactionally rolled back.

### `effect_template`

Named, reusable effect stack stored in the document:

```json
{ "action": "save", "name": "card-shadow", "from_layer": "hero" }
{ "action": "apply", "name": "card-shadow", "to_layers": ["card-1", "card-2"] }
{ "action": "list" }
{ "action": "remove", "name": "card-shadow" }
```

Templates persist in `Document.extensions["ude.effect_templates"]`, so they follow
the project through save/load. `apply` generates fresh effect ids per target.

### `effect_copy`

```json
{ "from_layer": "hero", "to_layers": ["card-1", "card-2"], "effect_ids": ["fx-1"], "copy_scope": true }
```

- Copies the effect stack (or selected effects) to multiple layers.
- New effect ids are generated; source is untouched.
- Scope is copied by default.

### Concept hook

`design_apply` accepts a `concept` object in the plan; it is stored and exposed by
`design_summary`:

```json
{
  "concept": { "thesis": "...", "constraints": [], "references": [] },
  "shots": []
}
```

### Unified render entry

```rust
EngineService::render(&Value) // kind: preview|export
```

`RenderRequest` normalizes width/height/scale/path; adapters should call this instead
of renderer functions. MCP `render_preview`/`render_export` still dispatch directly
in this slice, so R1 is partial.

### Render coalescing

`engine_batch` accepts an optional `render` object (same arguments as
`render_preview`). All mutations run first, then exactly one render. See
[render-pipeline.md](render-pipeline.md).

This is deliberately untyped for now. The future design layer can compile a concept
into a plan, but the engine does not pretend to understand it yet.

## Target service

```text
EngineService
  open_project / scene / assets
  apply(batch)              transaction boundary
  effects.define / effects.apply_to(layers)
  material.get / material.set
  render.preview / render.export
  design.concept / design.plan / design.compile
  jobs
```

Adapters:

```text
MCP tools  → thin JSON adapter
CLI        → thin command adapter
DSH panel  → thin Host+Client adapter
```

## Rules

```text
one capability → one service method → thin adapters
batch is the default AI entry, not a tool-call pile
effect definitions are reusable resources, not per-layer recreation
concept is input to design compilation, not a prompt buried in the agent
```

## Next

1. Move `Session` state into `EngineService`; MCP/CLI/panel become adapters.
2. True transaction boundary (document + design state + jobs).
3. Named effect presets/templates; copy by template id.
4. Concept → plan compiler interface.
5. Plugin panel calls the same service, not separate tool logic.

## VectorService / WandService

Vectorisation and magic wand are service-boundary features, not ad-hoc CLIs.

```text
ude-service::vector::flatten
ude-service::vector::wand
```

Adapters:

```text
ude vector-flatten --input ... --output ... --scale 4 --tolerance 20 --colors 256
ude wand          --input ... --output ... --x 0 --y 0 --tolerance 20
```

Rules:

```text
adapters parse arguments only
no adapter calls sample/wand_multi/magic_wand directly
```

## Engine/Service 欠账清单

```text
E0 EngineService facade            PARTIAL  adapter 旁路关闭；内部 handler 仍 &mut Session
E1 persistent session              PARTIAL  document/selection/workspace save/load
E2 GPU effect/filter graph         PARTIAL  7 GPU filters + ColorOverlay; other effects CPU
E3 unified wgpu/Vulkan scene       PARTIAL
E4 durable job queue + budgets     PARTIAL
E5 project-level benchmark         MISSING
R1 EngineService::render facade    PARTIAL
R2 one 2D+3D RenderGraph           PARTIAL
R3 no tool-level rendering         PARTIAL
R4 GPU-resident scene cache        PARTIAL
R5 service-level benchmark         MISSING
R9 CPU RenderPlanner parallel      PARTIAL
R10 one submit/readback            PARTIAL
R11 tools emit intents             PARTIAL
R8 CPU effects/filters parallel    MISSING
```

First slice landed: `EngineService::save_session` / `load_session`
(document + selection + workspace + design metadata + job metadata).
Running jobs restore as `interrupted`; assets stay external.

