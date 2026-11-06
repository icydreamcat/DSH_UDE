# Tool usage audit

Recipes scanned: **189**
Tools used: **18 / 83**
Unused by recipes: **65**

## Most used

| tool | uses |
|---|---:|
| keyframe_set | 493 |
| layer_add | 306 |
| text_add | 268 |
| render_preview | 189 |
| doc_create | 188 |
| timeline_set_duration | 185 |
| ellipse_add | 123 |
| filter_add | 47 |
| effect_add | 38 |
| path_add | 37 |
| text_on_path | 3 |
| particle_add | 2 |
| mask_set | 2 |
| transform_set | 2 |
| text_split | 1 |
| design_plan | 1 |
| design_apply | 1 |
| design_qa | 1 |

## Management tools

| tool | category | uses in recipes | purpose |
|---|---|---:|---|
| capabilities | session/project | 0 | Report engine capabilities and limits. |
| doc_create | session/project | 188 | Create an empty RGB document in memory. |
| doc_get | session/project | 0 | Return the current document as JSON. |
| doc_save | session/project | 0 | Save the current document under UDE_WORKSPACE (default projects/default/design.json). |
| doc_load | session/project | 0 | Load a document JSON from UDE_WORKSPACE and reset undo history. |
| doc_recover | session/project | 0 | Load cache/autosave.json from UDE_WORKSPACE. |
| undo | session/project | 0 | Undo the last document edit. |
| redo | session/project | 0 | Redo the last undone edit. |
| design_plan | session/project | 1 | Compile a compact scene/shot plan without mutating the document. Returns a compact summary and warnings; rejects duplicate asset bindings unless reuse:true is explicit. |
| design_apply | session/project | 1 | Atomically replace the current document from a validated scene/shot plan. Returns a compact summary, warnings and revision, not the full document JSON. |
| shot_compose | session/project | 0 | Replace or append one shot in the last applied design plan and recompile atomically. Use this for plan-level incremental edits instead of resubmitting a whole document. |
| design_qa | session/project | 1 | Preflight the current document: validate, list unique asset bindings, flag reuse/out-of-canvas layers. Read-only. |
| design_summary | session/project | 0 | Return a compact document summary (canvas, duration, layer count, asset bindings) instead of doc_get's full JSON. |
| project_create | project | 0 | Create a .udep project from a shot plan. Assets stay external under the project's assets/ directory. |
| project_open | project | 0 | Open a .udep header/TOC/index and return a compact summary; shots stay on disk until project_shot. |
| project_index | project | 0 | Return the .udep shot and asset index without decoding shot payloads. |
| project_shot | project | 0 | Read one shot section from a .udep project. Only that section is decoded. |
| project_shot_patch | project | 0 | Replace one shot payload in a .udep project and commit a new generation. Other shot sections are not rewritten. |
| project_preview | project | 0 | Render a low-res preview from a .udep project without loading it into the current Session document. |
| project_commit | project | 0 | Compact a .udep project: keep live sections, drop dead sections and the command journal, and commit a new generation. |
| project_export_json | project | 0 | Export a .udep project back to shot-plan JSON for debugging/interchange. |
| project_import_json | project | 0 | Import a shot-plan JSON file into a new .udep project. Assets stay external. |
| project_shot_add | project | 0 | Add a shot to a .udep project by rewriting the project plan (structural edit). |
| project_shot_remove | project | 0 | Remove a shot from a .udep project by rewriting the project plan. |
| project_shot_reorder | project | 0 | Reorder shots in a .udep project. shot_ids must contain every shot exactly once. |
| project_meta_patch | project | 0 | Patch project-level meta (name/canvas/frames/fps/background/asset_root) and rewrite the project. |
| project_undo | project | 0 | Restore the before-state of the latest journal entry (one-step v1 undo). |
| project_assets_verify | project | 0 | Verify existing asset files by size and SHA-256 content hash. |
| project_save | project | 0 | Save the current Session Document into a .udep project (stores an exact Document snapshot plus a plan preview). |
| project_checkout | project | 0 | Compile a .udep project into the current editable Session Document. |
| project_assets_relink | project | 0 | Relink one external asset to a project-relative path and commit the new asset index. |
| project_assets_scan | project | 0 | Create/scan the project's external assets/ directory and return asset records plus missing files. |

## Unused by recipes

- `capabilities` (session/project)
- `doc_get` (session/project)
- `doc_save` (session/project)
- `doc_load` (session/project)
- `doc_recover` (session/project)
- `undo` (session/project)
- `redo` (session/project)
- `shot_compose` (session/project)
- `design_summary` (session/project)
- `project_create` (project)
- `project_open` (project)
- `project_index` (project)
- `project_shot` (project)
- `project_shot_patch` (project)
- `project_preview` (project)
- `project_commit` (project)
- `project_export_json` (project)
- `project_import_json` (project)
- `project_shot_add` (project)
- `project_shot_remove` (project)
- `project_shot_reorder` (project)
- `project_meta_patch` (project)
- `project_undo` (project)
- `project_assets_verify` (project)
- `project_save` (project)
- `project_checkout` (project)
- `project_assets_relink` (project)
- `project_assets_scan` (project)
- `layer_update` (content)
- `layer_delete` (content)
- `layer_reorder` (content)
- `layer_duplicate` (content)
- `group_add` (composition)
- `group_ungroup` (composition)
- `precomp_add` (composition)
- `precomp_list` (composition)
- `precomp_ungroup` (composition)
- `image_add` (content)
- `video_add` (content)
- `text_reflow` (content)
- `scene3d_preview` (other)
- `scene3d_add` (other)
- `scene3d_layer_add` (other)
- `effect_update` (layer effects)
- `effect_remove` (layer effects)
- `effect_reorder` (layer effects)
- `filter_update` (canvas filters)
- `filter_remove` (canvas filters)
- `filter_reorder` (canvas filters)
- `layer_timing_set` (layer ops)
- `audio_set` (audio)
- `audio_clear` (audio)
- `audio_add` (audio)
- `audio_update` (audio)
- `audio_remove` (audio)
- `audio_list` (audio)
- `keyframe_remove` (animation)
- `keyframe_list` (animation)
- `render_export` (render/export)
- `video_export` (render/export)
- `proxy_export` (render/export)
- `job_status` (render/export)
- `job_cancel` (render/export)
- `job_list` (render/export)
- `job_resume` (render/export)
