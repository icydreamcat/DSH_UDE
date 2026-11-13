# UDE tool inventory

> Generated snapshot; counts can lag. Active backlog: [master-backlog.md](master-backlog.md).

Total MCP tools: **112**  
Design toolset: **74**（`trace_soft_edges` 目前只在 `all`，不在 design）

| category | tools |
|---|---:|
| project | 19 |
| content | 21 |
| orchestration | 11 |
| trace | 10 |
| document | 8 |
| render/export | 8 |
| audio | 6 |
| layer effects | 6 |
| canvas filters | 4 |
| animation | 4 |
| recording | 4 |
| composition | 3 |
| scene3d | 3 |
| material | 3 |
| engine | 2 |

## Engine limits

```text
canvas max       8192
layer max        500
layer kinds      rect, ellipse, image, text, video, group, precomp
blend modes      17
layer effects    10
canvas filters   12
fonts            231 families / 405 faces
```

## Tools

### session/project (13)

- `capabilities` — Report engine capabilities and limits.  
  params: —
- `doc_create` — Create an empty RGB document in memory.  
  params: background:string, *height:integer, *width:integer
- `doc_get` — Return the current document as JSON.  
  params: —
- `doc_save` — Save the current document under UDE_WORKSPACE (default projects/default/design.json).  
  params: path:string
- `doc_load` — Load a document JSON from UDE_WORKSPACE and reset undo history.  
  params: *path:string
- `doc_recover` — Load cache/autosave.json from UDE_WORKSPACE.  
  params: —
- `undo` — Undo the last document edit.  
  params: —
- `redo` — Redo the last undone edit.  
  params: —
- `design_plan` — Compile a compact scene/shot plan without mutating the document. Returns a compact summary and warnings; rejects duplicate asset bindings unless reuse:true is explicit.  
  params: *plan:object
- `design_apply` — Atomically replace the current document from a validated scene/shot plan. Returns a compact summary, warnings and revision, not the full document JSON.  
  params: *plan:object
- `shot_compose` — Replace or append one shot in the last applied design plan and recompile atomically. Use this for plan-level incremental edits instead of resubmitting a whole document.  
  params: *shot:object
- `design_qa` — Preflight the current document: validate, list unique asset bindings, flag reuse/out-of-canvas layers. Read-only.  
  params: —
- `design_summary` — Return a compact document summary (canvas, duration, layer count, asset bindings) instead of doc_get's full JSON.  
  params: —

### project (19)

- `project_create` — Create a .udep project from a shot plan. Assets stay external under the project's assets/ directory.  
  params: path:string, *plan:object
- `project_open` — Open a .udep header/TOC/index and return a compact summary; shots stay on disk until project_shot.  
  params: *path:string
- `project_index` — Return the .udep shot and asset index without decoding shot payloads.  
  params: *path:string
- `project_shot` — Read one shot section from a .udep project. Only that section is decoded.  
  params: *path:string, *shot_id:string
- `project_shot_patch` — Replace one shot payload in a .udep project and commit a new generation. Other shot sections are not rewritten.  
  params: *path:string, *shot:object, *shot_id:string
- `project_preview` — Render a low-res preview from a .udep project without loading it into the current Session document.  
  params: format:enum(png,jpeg,webp), frame:integer, output_path:string, *path:string, quality:integer, scale:number
- `project_commit` — Compact a .udep project: keep live sections, drop dead sections and the command journal, and commit a new generation.  
  params: *path:string
- `project_export_json` — Export a .udep project back to shot-plan JSON for debugging/interchange.  
  params: json_path:string, *path:string
- `project_import_json` — Import a shot-plan JSON file into a new .udep project. Assets stay external.  
  params: *json_path:string, *path:string
- `project_shot_add` — Add a shot to a .udep project by rewriting the project plan (structural edit).  
  params: *path:string, *shot:object
- `project_shot_remove` — Remove a shot from a .udep project by rewriting the project plan.  
  params: *path:string, *shot_id:string
- `project_shot_reorder` — Reorder shots in a .udep project. shot_ids must contain every shot exactly once.  
  params: *path:string, *shot_ids:array
- `project_meta_patch` — Patch project-level meta (name/canvas/frames/fps/background/asset_root) and rewrite the project.  
  params: *meta:object, *path:string
- `project_undo` — Restore the before-state of the latest journal entry (one-step v1 undo).  
  params: *path:string
- `project_assets_verify` — Verify existing asset files by size and SHA-256 content hash.  
  params: *path:string
- `project_save` — Save the current Session Document into a .udep project (stores an exact Document snapshot plus a plan preview).  
  params: path:string
- `project_checkout` — Compile a .udep project into the current editable Session Document.  
  params: *path:string
- `project_assets_relink` — Relink one external asset to a project-relative path and commit the new asset index.  
  params: *asset_id:string, *new_path:string, *path:string
- `project_assets_scan` — Create/scan the project's external assets/ directory and return asset records plus missing files.  
  params: *path:string

### content (14)

- `layer_add` — Add a visible rectangle layer.  
  params: blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), corner_radius:number, *fill:string, *h:number, id:string, name:string, opacity:number, *w:number …
- `layer_update` — Update an existing layer in place: geometry, fill, text/image content, particle/path parameters, opacity, blend, transform or mask.  
  params: align:enum(left,center,right), blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), color:string, corner_radius:number, fill:string, fit:enum(cover,contain,stretch), font:string, h:number …
- `layer_delete` — Delete one layer by id.  
  params: *layer_id:string
- `layer_reorder` — Move one layer to a z-order index (0 = bottom).  
  params: *index:integer, *layer_id:string
- `layer_duplicate` — Duplicate one layer, optionally with an explicit new id.  
  params: *layer_id:string, new_id:string
- `ellipse_add` — Add a visible ellipse layer.  
  params: blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), *fill:string, *h:number, id:string, name:string, opacity:number, *w:number, *x:number …
- `particle_add` — Add a deterministic shader-batched particle field. One layer, one draw call; no per-particle layers.  
  params: alpha_max:number, alpha_min:number, blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), colors:array, count:integer, *h:number, id:string, name:string …
- `path_add` — Add a vector path: stroke and/or closed fill, normalized points, progress reveal.  
  params: blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), closed:boolean, curves:array, dash:array, fill:string, fill_rule:enum(evenodd,nonzero), *h:number, holes:array …
- `image_add` — Add an image layer. `src` is relative to UDE_WORKSPACE.  
  params: blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), fit:enum(cover,contain,stretch), *h:number, id:string, name:string, opacity:number, *src:string, *w:number …
- `video_add` — Add a video layer; frames are decoded by ffmpeg on demand.  
  params: blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), fit:enum(cover,contain,stretch), fps:string, *h:number, id:string, name:string, opacity:number, *src:string …
- `text_add` — Add a text layer. Font names are resolved from the system font database.  
  params: align:enum(left,center,right), blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), *color:string, font:string, *h:number, id:string, italic:boolean, line_height:number …
- `text_split` — Split one text layer into glyph or line text layers; optional group. This is a layout tool, not a new layer kind.  
  params: advance:number, group:boolean, id_prefix:string, *layer_id:string, mode:enum(chars,lines)
- `text_reflow` — Reflow a text-split group with a new character advance, without re-splitting the source.  
  params: *advance:number, *group_id:string
- `text_on_path` — Macro: split a text layer into glyphs and place them along a path layer. Expands to text_split plus per-glyph transforms; it is not a new layer kind.  
  params: advance:number, align:enum(start,center,end), group:boolean, id_prefix:string, *layer_id:string, offset:number, *path_id:string

### composition (5)

- `group_add` — Group top-level layers into one group layer.  
  params: id:string, *layer_ids:array, name:string
- `group_ungroup` — Flatten one group's children back into the top level.  
  params: *group_id:string
- `precomp_add` — Convert a top-level group into a precomp composition + precomp layer.  
  params: *group_id:string
- `precomp_list` — List precomp compositions.  
  params: —
- `precomp_ungroup` — Convert a precomp layer back to an editable group.  
  params: *layer_id:string

### layer ops (3)

- `mask_set` — Set or clear a rect/ellipse/path mask on one layer; optional `frame` stores a keyed mask snapshot.  
  params: frame:integer, *layer_id:string, mask:object
- `transform_set` — Set a layer transform: scale, rotation, skew, perspective and normalized anchor.  
  params: anchor_x:number, anchor_y:number, *layer_id:string, perspective_x:number, perspective_y:number, rotation:number, scale_x:number, scale_y:number …
- `layer_timing_set` — Set a layer's in/out window. end_frame is exclusive; omit for composition end.  
  params: end_frame:integer, *layer_id:string, start_frame:integer

### layer effects (4)

- `effect_add` — Add an Adobe-style layer effect: dropShadow, outerGlow, innerShadow, innerGlow, colorOverlay, stroke, gradientOverlay, patternOverlay, bevel, or satin.  
  params: altitude:number, angle:number, blend:enum(normal,multiply,screen,overlay,darken,lighten,color-dodge,color-burn,hard-light,soft-light,difference,exclusion,hue,saturation,color,luminosity,add), choke:number, color:string, depth:number, distance:number, gradient:object …
- `effect_update` — Patch an existing effect by id; only supplied parameters change. Cannot change effect type.  
  params: *effect_id:string, *layer_id:string, *patch:object, scope:object
- `effect_remove` — Remove one effect by id.  
  params: *effect_id:string, *layer_id:string
- `effect_reorder` — Move one effect to an index in the layer effect stack.  
  params: *effect_id:string, *index:integer, *layer_id:string

### canvas filters (4)

- `filter_add` — Add a post-composite Adobe-style filter: blur, posterize, duotone, levels, hueSaturation, filmGrain, sharpen, motionBlur, unsharp, highPass, curves, vignette, glass.  
  params: amount:number, angle:number, black:number, blur:number, fill:number, gamma:number, highlights:string, hue:number …
- `filter_update` — Patch an existing canvas filter by id; only supplied parameters change. Cannot change filter type.  
  params: *filter_id:string, *patch:object, scope:object
- `filter_remove` — Remove one canvas filter by id.  
  params: *filter_id:string
- `filter_reorder` — Move one canvas filter to an index.  
  params: *filter_id:string, *index:integer

### animation (4)

- `timeline_set_duration` — Set composition duration in frames and optional rational fps.  
  params: fps:string, *frames:integer
- `keyframe_set` — Insert or replace one numeric keyframe. Layer props or effects.<id>.<field> / filters.<id>.<field>.  
  params: easing:any, *frame:integer, layer_id:string, *property:string, *value:number
- `keyframe_remove` — Remove one keyframe by layer/property/frame (omit layer_id for filters).  
  params: *frame:integer, layer_id:string, *property:string
- `keyframe_list` — List keyframes and duration.  
  params: layer_id:string

### audio (6)

- `audio_set` — Attach one audio track for video muxing (path relative to UDE_WORKSPACE).  
  params: offset_frames:integer, *src:string, volume:number
- `audio_clear` — Remove all audio tracks.  
  params: —
- `audio_add` — Add one audio track (ordinary multi-track mix).  
  params: id:string, offset_frames:integer, *src:string, volume:number
- `audio_update` — Patch one audio track by id.  
  params: *id:string, offset_frames:integer, src:string, volume:number
- `audio_remove` — Remove one audio track by id.  
  params: *id:string
- `audio_list` — List audio tracks.  
  params: —

### render/export (8)

- `render_preview` — Render the current document to PNG/JPEG/WebP under UDE_WORKSPACE and return the image plus report.  
  params: format:enum(png,jpeg,webp), frame:integer, path:string, quality:integer, scale:number
- `render_export` — Export the document as PNG/JPEG/WebP/PSD under UDE_WORKSPACE. PSD keeps visible top-level layers with baked effects/text.  
  params: async:boolean, *format:enum(png,jpeg,webp,psd), frame:integer, include_hidden:boolean, path:string, quality:integer, scale:number
- `video_export` — Render all composition frames and encode MP4/WebM/GIF via ffmpeg. Returns a job id.  
  params: cache:boolean, *format:enum(mp4,webm,gif), fps:string, hardCancel:boolean, path:string, scale:number, workers:integer
- `proxy_export` — Render a low-resolution proxy video plus a .proxy.json manifest.  
  params: *format:enum(mp4,webm,gif), path:string, scale:number, workers:integer
- `job_status` — Read one export job.  
  params: *id:string
- `job_cancel` — Request cancellation of one export job.  
  params: *id:string
- `job_list` — List export jobs.  
  params: —
- `job_resume` — Resume a persisted video job by id, reusing its rendered frame cache.  
  params: *id:string

### other (3)

- `scene3d_preview` — Render an isolated minimal 3D scene (plane/box, perspective camera, directional light). Experimental scene3d toolset; not yet a Document layer.  
  params: height:integer, path:string, *scene:object, width:integer
- `scene3d_add` — Render a static 3D scene into an image layer in the current document. This is a precomp-style snapshot, not a native 3D layer.  
  params: blend:string, *h:number, id:string, name:string, opacity:number, path:string, *scene:object, *w:number …
- `scene3d_layer_add` — Add a native 3D scene layer. The renderer evaluates camera keyframes at the current frame and composites it in the document.  
  params: blend:string, *h:number, id:string, name:string, opacity:number, *scene:object, *w:number, *x:number …

