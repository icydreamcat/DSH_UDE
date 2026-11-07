# reference_trace: native raster → vector

`reference_trace` is a deterministic geometry compiler, not an image effect and
not a second renderer. The model supplies a workspace reference and parameters;
the engine produces native UDE path layers inside the normal document transaction.

## Two layers, one core

```text
trace_core (direct function)
  image → composite on white → palette → labels → components → grid-edge loops
  → RDP simplify → TraceOutput { layers, metrics, trace_id }

reference_trace (MCP facade)
  validate workspace path/params → trace_core
  → add native path layers → one commit → compact receipt

render_preview / render_export
  → the same Document → RenderPlanner → GPU pipeline
```

Direct function is for tests/tuning. The MCP facade is the agent-facing entry.
Neither path bypasses Document, revision, undo, role gates or the renderer.

## Parameters

```text
reference   workspace-relative PNG/JPEG/WebP
colors      2..24, default 12
grid        64..1024, default 499
epsilon     RDP tolerance, default 2.0
minArea     despeckle threshold, default 10
removeBg    flood-fill near-white border, default true
maxPaths    hard cap, default 320
crop        x/y/w/h optional
```

## Receipt

The tool returns counts, traceId, metrics and at most eight sample layer IDs.
It never returns the full path list, all points, or a full document; those stay
in the document and are inspected through the normal observation channel.

## Current measured state (255×340)

```text
AI primitives, 48 ops:       PSNR 10.73
reference_trace v1.1, 12c/2px: PSNR 12.12
trace paths:                 283
trace time:                  ~13 ms
```

This is better than the hand-drawn pilot but not yet drawai-level. Known gaps:

```text
- no 3× supersampling/conditional mode filter yet
- small bright specks are merged, but dark line protection is still coarse
- holes are not emitted yet; 2px same-color stroke closes anti-alias seams
- flat palette only; gradients/texture are lost
- color quantization ceiling is ~19.8 dB; current contour/order loss is the gap
```

## Why it is still useful

```text
- deterministic base geometry for manual/AI refinement
- native editable paths instead of one embedded SVG
- full undo/revision/observation/effects/export
- cheap compared with asking a model to redraw hundreds of primitives
```

## Next

```text
1. add 3× supersampling + protected line-art labels
2. proper hole loops and nonzero fill
3. semantic grouping by color + component
4. on-demand ROI trace for local refinement
5. compare direct core vs MCP latency/bytes on the same reference
```
