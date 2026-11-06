# Agent observation channel

> Status: O0 first slice implemented (session/selection/frame cache/resources); panel
> is **DEFERRED** until the user supplies the complete workflow/requirements.

## 1. Why

MCP currently compresses every action into a tool call and often returns large JSON
or a path. That is good for reducing model input, but it isolates the model from the
live software state: the model has to ask for a screenshot/state again after every
change.

The target is the interaction model of a native tool:

```text
software is always running
AI can look whenever it needs
MCP compresses actions, not observation
```

Two channels:

```text
Action channel       MCP tools; few, typed, transactional
Observation channel  MCP resources; on demand, stable IDs, bounded
```

## 2. Architecture

```text
DSH Host / Panel
  ├─ Action tools     engine_apply / engine_render / engine_design / engine_job
  ├─ Observation      ude://session, selection, frame, diff, diagnostics
  └─ Human UI         live canvas, selection (deferred)
          │
EngineService (persistent, revisioned)
  ├─ Document / Scene IR
  ├─ RenderPlanner (Review/Final)
  ├─ FrameCache
  ├─ SelectionState
  ├─ Diff / Diagnostics
  ├─ Jobs / Lease
  └─ Operation catalog
```

## 3. Action surface

Keep the model-facing surface small; route details through an operation catalog.

```text
engine_apply    operations[] + atomic
engine_render   stage=review|final, view/roi
engine_design   concept/plan/qa
engine_job      list/status/cancel
engine_asset    assets/fonts/import
```

High-frequency, schema-heavy operations (text, scene3d) may keep dedicated tools.
Tool count is not the goal; input efficiency is.

## 4. Observation resources

| URI | content | when |
|---|---|---|
| `ude://session` | revision, dirty, stage, selection, jobs | always cheap |
| `ude://selection` | selected layer/object/material/camera/mask + bounds/key props | after human selection |
| `ude://frame/{frame_id}` | image | only when visual check needed |
| `ude://frame/{frame_id}/meta` | width/height/plan_hash/revision/stage/cached | before deciding to read image |
| `ude://diff/{from}/{to}` | changed IDs, bbox, diff/overlay | after mutation, before full frame |
| `ude://diagnostics/{revision}` | QA/lint/asset/font/material issues | on failure |
| `ude://operations` | operation catalog | discovery |

Query parameters:

```text
ude://frame/f_42_review?roi=selection&max=1024
ude://frame/f_42_review?overlay=qa
ude://frame/f_42_review?crop=0.2,0.1,0.6,0.7
```

## 5. Tool receipts

Tools return handles, not payloads:

```json
{
  "ok": true,
  "revision": 42,
  "changed": ["layer:hero-title"],
  "dirty": true,
  "frame": "f_42_review",
  "observe": ["ude://frame/f_42_review", "ude://diff/41/42"]
}
```

Rules:

```text
mutation does not render by default
render is explicit and returns a frame_id
same revision/view/stage/size returns the cached frame
no full document JSON in receipts
```

## 6. Frame cache

```text
key = document_revision
    + stage (review/final)
    + view (camera/zoom/pan)
    + roi
    + output size
    + plan_hash
```

- Same key → same `frame_id`, `cached: true`.
- Mutation increments revision and marks dirty.
- Cache is invalidated by revision/plan changes.
- Review and Final are separate entries but share the same graph structure.

## 7. Attention ladder

```text
1. semantic receipt: changed IDs, bbox, diagnostics
2. diff image
3. low-resolution full frame
4. high-resolution ROI around selection/change
5. final full frame + QA overlay
```

Do not default to a full image after every edit.

## 8. Selection

Selection is state, not a tool call:

```text
human selects in panel
→ ude://selection updates
→ model reads directly
```

Fields:

```text
kind, ids, bounds, parent, key properties, revision
```

## 9. Lease and jobs

```text
lease_acquire / release (single writer)
revision check on every mutation
job receipt: job_id, revision, plan_hash, phase, progress
```

## 10. Phases

### O0 — observation contract (DONE for first slice)

```text
revision/dirty state                 DONE (ude://session)
frame cache + frame_id               DONE (render_preview cache)
selection state                      DONE (selection_set + ude://selection)
receipt-shaped tool results          DONE (engine_batch + render_preview)
engine_render explicit               DONE (render_preview)
engine_apply batch/atomic            DONE (engine_apply alias, one commit per batch)
```

### O1 — diff and receipts

```text
engine_batch receipt                 DONE (revision/dirty/changed/frame)
engine_apply                          DONE (atomic alias, single revision)
ude://diff/{from}/{to}               DONE (bbox + overlay)
ROI / multi-resolution               DONE (crop + max; no higher-res re-render yet)
diagnostics resource                 DONE (ude://diagnostics/{revision})
```

### O1 — attention efficiency

```text
diff + changed IDs
ROI / multi-resolution
diagnostics
QA overlay
```

### O2 — panel (DEFERRED)

```text
live canvas / viewport
selection → context chip
@layer / @material / @camera
Review → Final
```

**Do not implement the panel until the user provides the full workflow and
requirements.** It remains a required deliverable.

### O3 — video/jobs

```text
per-frame cache
job receipts
final gate
```

## 11. Acceptance

```text
3 mutations → 1 preview
same revision → cached frame
selection read does not render
receipt contains no full document
Review → Final uses same graph structure
images per edit, cache hit rate, redundant renders measured
```

## 12. Non-goals

```text
no Blender integration
no one-tool-per-engine-API
no auto-render after every mutation
no full-canvas image every turn
no MCP JSON dump as the only feedback
no panel implementation before requirements are supplied
```
