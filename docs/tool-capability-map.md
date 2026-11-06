# UDE tool capability map

> Generated snapshot; active backlog: [master-backlog.md](master-backlog.md).

Snapshot: 90 MCP tools, engine `0.1.0`, schema version 3.

Raw inventory:

- `tool-inventory.md`
- `tool-inventory.json`
- `capabilities.json`

## 1. Counts

```text
90 total MCP tools

32  session / project management
48  authoring + production
 1  scene3d_preview prototype (separate toolset)
 1  scene3d_add (document image snapshot)
 1  scene3d_layer_add (native 3D layer)
   14 content
    5 composition
    3 layer ops
    4 layer effects
    4 canvas filters
    4 animation
    6 audio
    8 render / export
```

The visual authoring core is:

```text
14 content + 5 composition + 3 layer ops + 4 effect tools + 4 filter tools = 30
```

Animation, audio and output add 18; project/session adds 32.

## 2. Primitive content

| tool | what it makes | limits |
|---|---|---|
| `layer_add` | rectangle with uniform `corner_radius` | no per-corner radius, no vector fill; 4× MSAA |
| `ellipse_add` | ellipse | no boolean/compound shape |
| `path_add` | stroke and/or closed fill | holes + even-odd/nonzero; trapezoid fill; curves flattened |
| `text_add` | text layer with optional styled `runs` and `vertical` | byte-range font/size/weight/color/italic; CJK columns |
| `text_split` | glyph/line layers; inherits run styles | layout tool, not a new content type |
| `text_reflow` | re-layout split text | only with text-split group |
| `text_on_path` | macro: glyphs along a path | shaped per-char advance; group works; run styles inherited per glyph |
| `image_add` | still image | cover/contain/stretch; no crop tool |
| `video_add` | video layer | ffmpeg decode; no retime/trim tool beyond keys |
| `particle_add` | deterministic particle field | one field; no per-particle control |
| `group_add` | group layer | top-level layers only |
| `precomp_add` | precomp from group | composition primitive |

### 3D prototype

`scene3d_add` inserts a static image snapshot; `scene3d_layer_add` inserts a native `LayerKind::Scene3d` with camera keyframes; `scene3d_preview` is a separate toolset, not a Document primitive:

```text
camera / plane / box / sphere
raster | raytrace | pathtrace
still/video context, quality, selected scope
```

It returns an isolated PNG and stats; it does not create a layer.

## 3. Composition

- 17 blend modes
- 10 layer effects: `dropShadow`, `outerGlow`, `innerShadow`, `innerGlow`, `colorOverlay`, `stroke`, `gradientOverlay`, `patternOverlay`, `bevel`, `satin`
- 13 canvas filters: `blur`, `posterize`, `duotone`, `levels`, `hueSaturation`, `filmGrain`, `sharpen`, `motionBlur`, `unsharp`, `highPass`, `curves`, `vignette`, `glass`
- masks: rect, ellipse, path
- transform: scale, rotation, skew, 2D projective perspective, anchor (no true 3D camera)
- keyframes: x, y, w, h, opacity, rotation, scale_x, scale_y, effects.<id>.<field>, filters.<id>.<field>
- precomp: nested composition

These are the **base composition surface**. A style should be assembled from
them before adding a new engine feature.

## 4. Macros vs primitives

A macro is a named convenience over base tools. It must not be treated as a
new primitive.

### Glass macro

Current engine path:

```text
filter_add type=glass
  blur / tint / fill / reflection
```

Decomposed base path:

```text
filter_add type=blur scope=card       # backdrop blur
layer_add fill=tint opacity=fill      # tint plate
path_add rim stroke=white             # reflection / rim
mask_set path/rect scope              # card shape
```

So `glass` is **composed**, not a primitive. The current implementation keeps
it as a macro filter because it needs the composited backdrop and a WGSL pass;
the macro should be documented and eventually generated from the base chain,
not hidden in the filter list.

### Other macros

```text
text_split       text layer -> glyph/line layers
design_plan      compact scene plan -> document operations
shot_compose     shot-level scene composition
project_*        project/container operations, not visual primitives
```

## 5. Tool-level gaps

These are missing **tools**, not style features:

| gap | current workaround | needed |
|---|---|---|
| antialiased vector edges | 4× MSAA for rect/ellipse/path | text/image own raster AA |
| rounded scope | `mask_set` rect `corner_radius` + GPU glass | rounded scope works for glass; CPU fallback ignores radius |
| curved hole contour | holes are polygon points | curved hole contours |
| per-particle control | one particle field | per-particle attributes or forces |
| shape boolean | none | union/subtract/intersect |
| adjustment layer | scoped filters only | adjustment layer with mask |
| Document 3D layer/precomp | isolated `scene3d_preview` only | 3D precomp layer |
| 3D GPU/BVH/denoise | CPU reference | GPU hybrid |
| shader/material graph | fixed WGSL passes | F11 |
| audio synthesis/analysis | audio tracks only | F09 |

## 6. Mapping rules

```text
If a look can be made from content + composition + effects + filters:
  write a macro/standard and route
  do not add an engine feature

If it needs a missing base capability:
  add a tool gap with a feature id
  do not hide it inside a style filter
```

Current `glass` is exactly the boundary case: it is useful as a macro, but it
must remain explainable as:

```text
blur + tint + rim + scope
```

## 7. Usage reality (189 skill recipes)

```text
tools used by recipes: 18 / 87
unused by recipes:     63
```

Most used:

```text
keyframe_set 493
layer_add 306
text_add 268
render_preview 189
doc_create 188
timeline_set_duration 185
ellipse_add 123
filter_add 47
effect_add 38
path_add 37
text_on_path 3
```

Project tools: **0 uses** in skill recipes.
Audio tools: **0 uses** in skill recipes.
`design_plan` / `design_apply` / `design_qa`: 1 use each (pilot).

This does not mean the project tools are dead code; it means they are a
**production container API**, not part of the visual authoring surface.
The MCP surface should expose them as a separate toolset, not one 79-tool list.

Full audit:

- `tool-usage-audit.md`
- `tool-usage-audit.json`

## 8. Toolsets

`UDE_TOOLSET` controls which tools `tools/list` exposes:

```text
all       90
design    57   content + effects + filters + animation + render + doc basics
scene3d    1   isolated 3D preview
session   13   doc / undo / design plan verbs
project   19   .udep container
audio      6   audio tracks
output     8   render/export/jobs
```

Example:

```bash
UDE_TOOLSET=design ude mcp --stdio
```

The server still knows every tool internally; the toolset filters the
model-facing list. `tools/call` enforcement is intentionally not applied yet,
so an existing client that already knows a name keeps working.

Capabilities now reports:

```json
{ "toolset": "design", "toolsets": ["all","design","session","project","audio","output","scene3d"] }
```


Remaining checklist: [tool-gaps.md](tool-gaps.md)
