# 手绘流程 / Hand-drawn pipeline

> **DEPRECATED（实验，不是产品主路线）**
> 主路线已改为 [矢量重建 / Vector Reconstruction](vector-reconstruction.md)。
> 原因：线稿提取/refine/画线不可稳定交付；UDE 的差异化是可编辑矢量结构。

This is the PM-facing name for the trace pipeline. It is not a hand-drawn filter.
It reconstructs the *process* of drawing, so each stage can be reviewed and
refined instead of judging one noisy output.

## Geometry is now biomimetic

`trace_draw` and `trace_curve_fit` were removed as failed experiments. Geometry
extraction moves to soft masks and SDF iso-contours; see
[biomimetic.md](biomimetic.md). ComponentMap, tagged seed data and region fill
remain as infrastructure.

## 工序

```text
1. 起草  trace_anchor
         机械 anchor，一条线一个图层
         允许噪、允许断，只负责空间关系

2. 勾线  trace_refine
         模型按 strokeId 删除/替换/合并
         输出连续、语义正确的 line art

3. 上色  reference_trace / base families
         铺色在勾线下面
         线稿作为区域边界

4. 验收  PM art direction
         看整体 + 关键 crop
         accepted / rejected + rollback
```

## 为什么叫手绘

Hand-drawn quality comes from staged craft:

```text
草图可以脏
勾线必须准
上色服从线稿
最后由艺术总监看整体
```

One-shot tracing cannot reach that ceiling because there is no stage where the
model can correct meaning or continuity.

## Observation pool

Full anchor input is not fed to the model or the GPU at once.

```text
anchor.json        full stroke metadata on disk
trace_pool open    split into 512 px tiles
trace_pool next    return one page (default 4 tiles)
trace_pool apply   refine operations for that page
trace_pool status  cursor / last page / applied count
```

Each tile is `reference | anchor overlay`. The model sees four small images at
a time, not 400 strokes. `apply` writes a trace_refine transaction and advances
the pool cursor, so a crash can resume from the pool state.

Measured on the 2886×1453 sky image:

```text
anchor strokes   400
pool tiles       14
page size        4
open             0.10 s
```

Full-canvas GPU render with 400 strokes OOMs; tile rendering does not.

## Line-first colour fill

`trace_region_fill` implements the actual line → region → colour path:

```text
rasterise line group into a barrier mask
dilate to close one-pixel gaps
flood fill every non-line component
sample reference colour per component
emit one editable path fill per region, below the lines
```

It is not palette-family tracing. Each region is a native path with a sampled
fill, so it can be edited like an Illustrator region.

Measured on the 2886×1453 sky image with 80 anchor strokes:

```text
flood fill       1.45 s
regions          1
pixels           4,156,072
```

That is a legitimate failure of the input, not of the fill: 80 open anchor
strokes do not close the character silhouette, so all pixels are one region.
The fill code is ready; the line set must be closed/refined first.

## Colour-seeded line art

`trace_line_from_regions` closes the bootstrap loop:

```text
tolerance region growing (no fixed colour count)
→ connected regions
→ region boundaries
→ sorted by boundary length
→ closed seed strokes into anchor
→ trace_refine / trace_pool
→ trace_region_fill
```

The old top-24 palette was removed: it dropped rare but visually large colours
such as the blue scarf (its bins ranked 51–100 by global pixel count). Tolerance
region growing keeps those regions. Measured on the sky image:

```text
tolerance 20   regions 1267
```

The scarf boundary now appears in the seed line crop. A second loss was found:
the seed stroke list was still capped at 120. The scarf's black stripe region was
produced but its boundary ranked below the cap. Seed extraction now has **no
stroke cap**: on the 650×500 scarf crop it produced 286 regions → 348 seed
strokes, and the black stripe boundary is present. LLM refinement is responsible
for confirming which seed lines are real structure; the mechanical stage no
longer drops them.

This is not "copy the colour blocks". The blocks only provide topology; final
colour comes from flood fill under the lines.

Measured on the 2886×1453 sky image:

```text
seed regions      1442
seed strokes      120
region fill       80 regions
full render       OOM
0.5× render       0.64–0.73 s
```

The seed line covers the character but is noisy, and the filled result has white
gaps under the line barrier. The true line-first path exists; line smoothing,
gap closing and texture-line removal are still required.

## Component data elements

The executor reads tagged seed lines as data, not images:

```json
{
  "lineId": "seed-0021",
  "componentId": "scarf",
  "points": [[x,y], ...],
  "bbox": [x,y,w,h],
  "length": 719.27,
  "closed": true,
  "curveSegments": 103
}
```

`trace_component action=data` pages this by `page`/`pageSize`; it returns no crop.
Confirmed on the scarf component: total 261 lines, page of 5, geometry and length
are real after Bezier sampling, component tagging is present.

Cost problem measured immediately: one seed line carries 584–668 sampled points;
a page of 20 is context-heavy. `trace_curve_fit` now fits a line to piecewise
cubics instead of returning every sample:

```text
seed-0019  625 input points → 12 cubic segments, max error 1.43 px
seed-0021  661 input points → 12 cubic segments, max error 1.40 px
```

That is roughly 13× compression in geometry storage. The fit is least-squares
with chord-length parameterisation and recursive splitting at the worst point;
it is still a prototype (`maxSegments` is advisory, tangent continuity not yet
enforced). Next: enforce segment budget, emit endpoints/tangents, and page by
curve count rather than point count.

## ComponentMap handoff

PM writes only semantic components with bboxes; it does not select strokes or
tiles.

```text
PM   components.json:
       componentId, semantic, bbox, requirements

Executor:
  trace_component scope   assign seed strokes by bbox
  trace_component refine  delete/merge/replace inside one component
```

Measured on the 650×500 scarf crop:

```text
seed                348
background scope     95 strokes
character scope     261 strokes
scarf scope         166 strokes
background deleted   95 strokes
region fill         200 regions
```

The background cleanup works from a component, not from a PM-selected tile. The
executor owns stroke-level decisions; PM owns component semantics and final
acceptance. Character noise and white seams remain.

`trace_component scope` writes a component sheet: reference | seed overlay with
`origin`. The executor does **not** choose seed strokes; it draws new lines.

`trace_draw` takes local 0..1 points inside the component bbox, converts them to
canvas coordinates, fits closed/open cubic Beziers, appends to `component-<id>`,
and returns a reference | drawing preview. The model reads the preview and
iterates. Tested on the scarf crop: two smooth contour strokes, no strokeIds.
The preview now samples the Bezier; it is not a polyline approximation.

The executor is still far from a finished scarf (top/bottom closure and black
stripe need more passes), but the correction path is drawing, not selecting seed
lines.

## Seed refine through the pool

The model reads one pool page (four reference/overlay tiles), then deletes or
keeps whole tile stroke sets. Measured on the 650×500 scarf crop:

```text
seed strokes       350
pool page          4 tiles
deleted            97 strokes (two background tiles)
refined line       character only
region fill        200 regions
```

The refined line group is written as `refined`; `trace_region_fill lineGroup=refined`
uses it. Background cleanup works. Character lines remain dense and the white
seams remain, so PM still rejects for finish.

## Model freehand test

With the 120-stroke cap removed, a main-session model was asked to draw a scarf
crop from scratch with `trace_brush` — no seed, no anchor.

```text
concepts   4
strokes    9
layers     13
render     13 ms
```

Result: rough contour fragments, wrong placement, no closed regions. Freehand
model drawing is draft-level at this resolution. The workflow therefore keeps
`seed/anchor → LLM refine`; freehand is not the delivery path.

`trace_brush` now appends to an existing `concept-<id>` group instead of failing
with a duplicate group id, and brush layer ids include the revision, so iterative
drawing no longer collides.

## PM arrangement

```text
fast        reference-to-vector; no hand-drawn line stage
line        起草 + 勾线 (line art only)
handdrawn   起草 + 勾线 + 上色 + acceptance
full        alias kept for compatibility
```

PM picks the mode by deliverable:

```text
只需要色块/矢量        fast
需要干净线稿            line
需要完整手绘质感        handdrawn
```

The PM does not approve every stroke. The executor owns stroke-level refinement;
the PM owns mode choice and final acceptance.

## Quality ceiling

The ceiling is high because each stage is independently correctable:

```text
anchor fixes location
refine fixes meaning/continuity
color fixes material/light
PM fixes direction
```

No single model call is asked to do all four.
