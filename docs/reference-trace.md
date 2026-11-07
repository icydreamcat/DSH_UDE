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

## Native semantic assembly

The first native backend groups palette entries into colour families (blue hair,
navy dress, white lace, skin, gold, ...). One family becomes one compound base
path plus a gradient effect; only materially different member colours survive as
small detail overlays. Dark families become the line-art layer. This is the UDE
version of "one blue block, then effects and local detail", not thousands of
pixel runs.

```text
4 families / 2 details / 7 layers   PSNR 19.25
12 flat colour layers               PSNR 20.15
```

The flat backend has the higher pixel score; the semantic backend has the lower
path count and a structure that can be edited, effected and reviewed by region.

## Why runs

A pixel label map can be covered exactly with horizontal runs. A run is a
four-point rectangle; all runs of one palette color become `subpaths` of one
compound path. This gives exact tiling (no seams), 12 layers instead of ~280
component layers, and a measurable PSNR higher than contour tracing:

```text
reference_trace semantic families:       PSNR 19.25
reference_trace flat runs, 12 colors:    PSNR 20.15
drawai contour core (oracle):          PSNR 14.51
previous component-path native:        PSNR 12.12
```

The flat run backend is kept as a control. The semantic assembler is the product
path: it costs fewer layers and exposes material families, effects and line art.
A contour backend can be added later without changing the tool contract.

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
