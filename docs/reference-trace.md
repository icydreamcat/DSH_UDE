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

Measured on the 255×340 reference, with the stroke graph and round joins:

```text
base render (first GPU render)   653 ms
line extraction + gating          45 ms
line pass total                  699 ms
strokes kept                     138
mask 104,318 / skeleton 16,581 work pixels
PSNR 19.265 (base 19.25; +0.015)
```

The implementation now includes degree-2 chain merging, cubic Bezier fitting,
distance-transform width profiles and round cap/join vertices.  It is still an
experimental overlay: the clarity gain is not perceptually meaningful yet and
the line pass is off by default.

The gating keeps only strokes whose target is darker than the current base, but
the current strokes still do not beat the semantic base. The pass remains off by
default and is an experiment, not a production quality win.

The next selector must compare **edge error after actually compositing each
stroke**, not just sample target-vs-base luma. That requires a cheap edge buffer,
not another full GPU render per trace.

## Workflow

`reference_trace` now requires an approved `planId`. `reference_trace` has `mode=fast|line|handdrawn` (`full` alias). `fast` is
base/detail only and is the default; `line/handdrawn` adds an anchor scaffold for
`trace_refine`. The PM-facing name is [手绘流程](hand-drawn.md). Color comes
from the base trace; there is no separate `trace_color` pass. Visual concepts are
PM-generated per task and written before the plan with
`trace_task action=concepts`. The full flow, rejection rollback and artifacts are
in [trace-workflow.md](trace-workflow.md).

## Four-panel proof and GPU limits

The hand-drawn proof renders four panels: original / line art / color / final.

Measured on the 2886×1453 sky image, 1× canvas:

```text
trace       725 ms
line render 0.82 s   PSNR 6.87  sat 0.08  (anchor panel almost blank)
color       1.95 s   PSNR 27.19 sat 0.382
final       2.22 s   PSNR 26.98 sat 0.381
```

The color path is strong. The line path is not: the anchor only caught high-
contrast sky/tree edges, not the character's soft contours. This is a line
extraction failure, not a color failure.

`trace_region_fill` was then run on 80 anchor strokes: 1.45 s, 4.16 M pixels,
**1 region**. Open lines cannot partition the image, so flood fill correctly
returned one component.

The colour-seeded path fixes that input: `trace_line_from_regions` produced 120
closed seed strokes from 1442 colour regions, and `trace_region_fill` produced
80 editable regions. Full-size rendering OOMs; 0.5× rendering works. The result
is a real line-first pipeline, but seed lines are noisy and white gaps remain
under the barrier mask. PM rejects it for finish, not for architecture.

The fixed 24-colour cap was then removed. Scarf bins ranked 51–100 globally, so
the old palette dropped them. Tolerance region growing (20) produced 1267
regions; the scarf boundary reappeared in the seed line. Region count is now
bounded by tolerance/minArea, not by a fixed palette size.

A second cap remained: seed strokes were truncated to 120. The scarf's black
stripe boundary ranked below that cap. Seed extraction now has no cap; the
650×500 scarf crop produced 286 regions → 344 seed strokes, including the black
stripe. Seed boundaries are closed cubic Beziers and the region barrier is 1 px;
white seams are narrower but not gone. The mechanical stage no longer drops
regions before LLM review.

At 2× (5772×2906) full-canvas rendering OOMs. At 1× with 400 strokes it also OOMs;
80 strokes renders, but the line set is too sparse. The paged `trace_pool` path
renders 512 px tiles and avoids the OOM, but does not by itself improve line
quality.

## Model freehand drawing (negative)

A main-session model drew a 650×500 scarf crop directly with `trace_brush`:
4 concepts, 9 strokes, 13 layers. The lines were spatially wrong and open; no
usable region topology. This confirms the division of labour: mechanical
seed/anchor supplies location, the LLM supplies judgement and refinement.

`trace_brush` now supports appending to the same concept group across calls, and
generates revision-scoped layer ids to avoid collisions.

`trace_component` implements the PM→executor handoff: `scope` assigns seed strokes
to a semantic component bbox and writes a reference | seed component sheet with
`origin`/`strokeIds`; `refine` accepts only strokes in that component.
`trace_component action=data` returns tagged seed lines (lineId, componentId,
points, bbox, length, closed) with no image. It is confirmed working; a page of 5
already contains lines with 584–668 points, so compacting the data is the next
cost task.

`trace_curve_fit` fits tagged seed lines to piecewise cubic Beziers and returns
control points/error/compression. On the scarf component, 625–661 point lines fit
to 12 segments with ~1.4 px max error (about 13× geometry compression). It is a
prototype; segment budget and tangent continuity are not enforced yet.

`trace_draw` lets the executor draw new strokes in component-local 0..1
coordinates and returns a reference | drawing preview; it does not accept
strokeIds. `trace_brush conceptId=<componentId>` remains for quick additions.
On the scarf crop, background scope had 95 strokes and deleting that component
left the character; region fill then produced 200 regions.

`trace_pool` exposes per-tile `strokeIds`. A real refine pass on the scarf crop
deleted two background tiles (97 strokes), kept the character, and produced a
`refined` group; `trace_region_fill lineGroup=refined` then made 200 regions.
Background cleanup works; character noise and white seams remain.

## resolutionScale

`resolutionScale` (1–4) upscales the cropped reference before tracing. Output
layer coordinates are in the scaled space, so the document canvas must match
the scaled size. `workWidth`/`workHeight` report the actual traced resolution.

## Complex illustration test: 1072×1500, 1x vs 2x

Reference: autumn street illustration with a character, gradients, grain and a
complex background.

```text
1x  trace 535 ms   wall 1.21 s   6 layers   18.16 PSNR
2x  trace 1833 ms  wall 3.87 s   7 layers   21.04 PSNR (downsample to 1x)
```

The first run collapsed to an olive/green palette: skin, silver hair, blue-green
clothing and the orange accent disappeared. Root cause: the family merge used a
global RGB distance of 78, so 32 palette colours collapsed into 4 families.

Fix: merge threshold 22, colours allowed up to 48, and keep distinct hue families
as separate layers. Re-measured:

```text
1x  trace 644 ms    wall 1.61 s   25 layers   24 families   19.59 PSNR
2x  trace 2053 ms   wall 4.14 s   26 layers   25 families   23.31 PSNR (down)
```

Hair, clothing and eye colour survive. The result is still a stylised posterised
vector, not a pixel-exact reconstruction, but it is no longer a colour collapse.

### Rejected experiment: OKLab k-means + dominant family colour

Tried OKLab k-means with medoid snapping and "largest-area palette member" as the
family base. It did not help:

```text
metric              previous   OKLab/dominant
mean saturation     0.305      0.286
PSNR                19.59      19.22
```

The regression was reverted. Next candidates: more palette colours (48), lower
family merge threshold, and disabling gradient/detail blending for saturated
families.

## Resolution experiment: 2x

The same 255×340 reference was upscaled to 510×680 (Lanczos), traced at that
size, rendered, then downsampled back to 255×340.

```text
original trace       19.25 PSNR
2x trace, downsample 22.66 PSNR
2x native vs 2x ref  20.97 PSNR
base                 43 ms
detail               30 ms
```

PSNR improves, but the downsampled image visibly softens: eye highlights,
lace holes and fine stitches are averaged away. The gain is supersampling /
anti-aliasing, not recovered detail. Resolution alone is not the fix.

The useful direction is to keep the high-resolution anchor/refine geometry and
render at the higher resolution, or supersample only the line stage while
preserving the detail layer. Do not blindly downsample the final image.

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
