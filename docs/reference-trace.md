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

`lineArt`, `lineScale`, `lineThreshold`, `lineMaxStrokes`, `lineWidth` are opt-in.
`epsilon` and `maxPaths` remain accepted for the later contour backend; the
run backend does not need them.

## Two-pass detail cost

`detail:true` selects high-edge tiles (first selector; a render-residual selector
is the next step), traces each ROI at higher colour/epsilon settings, and offsets
the resulting compound paths back onto the canvas.

Measured on the 255×340 reference:

| phase | time | layers | paths | pixels |
|---|---:|---:|---:|---:|
| base semantic | 12 ms | 7 | 7 | 86,700 |
| detail (3×48×48 ROI) | 6 ms | 17 | 17 | 6,912 (8.0%) |
| total | 18 ms | 24 | 24 | — |

PSNR: base 19.25 → detail 19.48 (+0.22).  This is the current cost structure:
the second pass is cheap, but edge-density ROI selection gives a small gain.
The next selector must use **base render vs reference residual**, not edges alone.

## Experimental line-art pass

`lineArt:true` runs at `lineScale` (default 2), extracts local-contrast dark
ridges, thins them with Zhang-Suen, converts skeleton branches to cubic Bezier
strokes, and inserts a native `lineart` group above the fills.

Measured on the 255×340 reference:

```text
lineScale 2 / threshold 14
47 ms
138 strokes
mask 104,318 / skeleton 16,581 work pixels
PSNR 19.19 (base 19.25; -0.06)
```

The current line pass is an experimental overlay, not yet a quality win. It is
off by default; enable it explicitly when testing line quality. The next step is
to select only lines that improve the render-vs-reference edge error, instead of
drawing every contrast ridge.

## Receipt

```text
traceId
engine: native-runs
revision
layerCount
basePaths / detailPaths / paths
sampleIds (at most 8)
metrics
cost { baseMs, detail{ms,rois,paths}, totalMs }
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
