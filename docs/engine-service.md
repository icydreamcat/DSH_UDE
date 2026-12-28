# Engine service and transaction boundaries

[EngineService](../engine/crates/ude-service/src/command.rs) owns session state and exposes commands, rendering, job management, and persistence to callers. The MCP adapter translates requests through explicit service methods. The internal `Session` is outside the adapter API.

## Batch operations

`engine_batch` accepts 1 to 64 operations. This example assumes an editable document in which the identifiers `hero` and `card-1` are available. It creates a source layer, applies a shadow, and copies that effect to a second layer before rotating it.

```json
{
  "atomic": true,
  "operations": [
    { "name": "layer_add", "arguments": { "id": "hero", "x": 60, "y": 45, "w": 100, "h": 100, "fill": "#123456" } },
    { "name": "effect_add", "arguments": { "layer_id": "hero", "type": "dropShadow", "color": "#000000", "opacity": 0.35, "distance": 8, "angle": 135, "size": 12 } },
    { "name": "layer_add", "arguments": { "x": 0, "y": 0, "w": 100, "h": 40, "id": "card-1", "fill": "#FFFFFF" } },
    { "name": "effect_copy", "arguments": { "from_layer": "hero", "to_layers": ["card-1"] } },
    { "name": "transform_set", "arguments": { "layer_id": "card-1", "rotation": 8 } }
  ]
}
```

The [batch adapter](../engine/crates/ude-mcp/src/tools/engine.rs) dispatches operations in order and stops on the first operation error. It reports individual results, the current revision, and a dirty flag.

| Outcome | State after the request |
|---|---|
| Operation fails with `atomic=true` (default) | The document, design plan, concept, and revision are restored from the initial snapshot. |
| Operation fails with `atomic=false` | Prior successful changes may remain in the session. |
| Operations succeed and the optional `render` fails | The response reports failure. The preceding edits remain applied. |

Rollback excludes files already written, renderer resources, and external jobs. Inspect the document revision before retrying an operation that creates layers. The optional `render` object accepts `render_preview` arguments. See [render stages](render-pipeline.md) for the effective scale.

## Reusable operations

### `effect_template`

Each line illustrates one independent request. The source must have effects, and each target layer must already exist.

```jsonl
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

## Rendering and persistence

`EngineService::render_document`, `render_layer`, and `render_with_cancel` delegate to service-owned rendering resources. `RenderService` receives a document, a `RenderRequest`, and an asset base directory. The [frame graph](render-graph.md) assigns backend work using the plan generated in `ude-core`. The [asynchronous export worker](../engine/crates/ude-service/src/render_runtime.rs) reuses a renderer across queued image exports.

`save_session` and `load_session` persist and restore document, selection, workspace, design metadata, and job metadata. An interrupted job requires explicit handling after restoration. Retain external assets with the project. A document JSON file alone does not contain the full session.

## Vector and selection operations

The command-line adapter delegates these operations to [ude-service::vector](../engine/crates/ude-service/src/vector.rs).

```bash
ude vector-flatten --input input.png --output flattened.png --scale 4 --tolerance 20 --colors 256
ude wand --input input.png --output selection.png --x 0 --y 0 --tolerance 20
```
