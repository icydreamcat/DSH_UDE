# reference_trace: native raster → vector

`reference_trace` is a deterministic geometry compiler, not an image effect and
not a second renderer. The model supplies a workspace reference and parameters;
the engine produces native UDE path layers inside the normal document transaction.

## Native pipeline (no Node, no SVG)

```text
RGBA source
→ composite on white
→ work-grid resize (area average)
→ border background flood
→ k-means palette
→ despeckle / merge small bright specks
→ 4-connected labels
→ horizontal runs per color
→ compound path per color (PathSpec.subpaths)
→ one commit → unified render
```

No external process, no JavaScript runtime, no SVG intermediate, no image layer.

## Why runs

A pixel label map can be covered exactly with horizontal runs. A run is a
four-point rectangle; all runs of one palette color become `subpaths` of one
compound path. This gives exact tiling (no seams), 12 layers instead of ~280
component layers, and a measurable PSNR higher than contour tracing:

```text
reference_trace native-runs, 12 colors: PSNR 20.15
drawai contour core (oracle):          PSNR 14.51
previous component-path native:        PSNR 12.12
```

The tradeoff is pixel-aligned edges rather than smooth curves. This is the
correct first native backend: it is cheap, deterministic, fully editable, and
gives the observation/ROI layer a reliable base. A contour backend can be added
later without changing the tool contract.

## Parameters

```text
reference   workspace-relative PNG/JPEG/WebP
colors      2..24, default 12
grid        64..1024, default 499
minArea     bright-speck merge threshold, default 10
removeBg    border flood of near-white, default true
crop        x/y/w/h optional
```

`epsilon` and `maxPaths` remain accepted for the later contour backend; the
run backend does not need them.

## Receipt

```text
traceId
engine: native-runs
revision
layerCount
paths
sampleIds (at most 8)
metrics
```

No full path list, no SVG, no document dump.

## Engine integration

```text
reference_trace
  → validate workspace path/parameters
  → trace core (in-process)
  → add native compound path layers
  → one commit/revision/undo
  → render_preview / render_export use the same pipeline
```

`PathSpec.subpaths` and nonzero fill are the native compound-path contract.

## Next

```text
1. contour backend for smooth edges (optional)
2. semantic groups: hair / face / dress / accessories
3. ROI trace: only the current block/error region
4. cache by source hash + options
5. direct-core vs MCP latency/bytes comparison
```
