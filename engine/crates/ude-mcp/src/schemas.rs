//! MCP tool family (moved from lib.rs).

use serde_json::{Value, json};
use ude_core::{BlendMode, MAX_CANVAS};

pub(crate) fn all_tools() -> Value {
    json!({
        "tools": [
            tool(
                "font_catalog_build",
                "Build readable local font annotation sheets for AI review.",
                json!({
                    "output": { "type": "string", "description": "Relative output directory; default cache/fonts" },
                    "limit": { "type": "integer", "minimum": 1, "description": "Optional family limit for a quick pass" }
                }),
                vec![]
            ),
            tool(
                "font_catalog_page",
                "Read one generated font annotation page as JSON plus PNG.",
                json!({
                    "page": { "type": "integer", "minimum": 1, "default": 1 },
                    "directory": { "type": "string", "description": "Relative catalog directory; default cache/fonts" }
                }),
                vec!["page"]
            ),
            tool(
                "font_catalog_import",
                "Validate and merge AI annotations into the local font catalog.",
                json!({
                    "directory": { "type": "string", "description": "Relative catalog directory; default cache/fonts" },
                    "annotations": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "index": { "type": "integer", "minimum": 1 },
                                "family": { "type": "string" },
                                "serif": { "type": ["boolean", "null"] },
                                "usage": { "type": "array", "items": { "enum": ["title","subtitle","body","caption","ui","code","display","poster","long-text","print","screen"] } },
                                "personality": { "type": "array", "items": { "type": "string" } },
                                "confidence": { "type": "number", "minimum": 0, "maximum": 1 },
                                "status": { "enum": ["annotated", "unverified"] }
                            },
                            "required": ["index", "family"]
                        }
                    }
                }),
                vec!["annotations"]
            ),
            tool(
                "font_catalog_lookup",
                "Query the local annotated font catalog. Returns the whole table by default; filter by tag, usage, serif, CJK or family text. Call this before choosing fonts instead of guessing installed families.",
                json!({
                    "directory": { "type": "string", "description": "Relative catalog directory; default cache/fonts" },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Match usage or personality tags" },
                    "usage": { "type": "string", "description": "One usage enum: title/subtitle/body/caption/ui/code/display/poster/long-text/print/screen" },
                    "serif": { "type": "boolean" },
                    "cjk": { "type": "boolean" },
                    "text": { "type": "string", "description": "Family name substring, case-insensitive" },
                    "limit": { "type": "integer", "minimum": 1 }
                }),
                vec![]
            ),
            tool(
                "capabilities",
                "Report engine capabilities and limits.",
                json!({}),
                vec![]
            ),
            tool(
                "doc_create",
                "Create an empty RGB document in memory.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": MAX_CANVAS, "description": "Omit to use the Settings canvas preset" },
                    "height": { "type": "integer", "minimum": 1, "maximum": MAX_CANVAS, "description": "Omit to use the Settings canvas preset" },
                    "background": { "type": "string", "description": "#RRGGBB or #RRGGBBAA", "default": "#FFFFFF" }
                }),
                vec![]
            ),
            tool(
                "doc_get",
                "Return the current document; supports inline, summary, or file-backed JSON.",
                json!({
                    "mode": { "type": "string", "enum": ["inline", "summary", "file"], "default": "inline" }
                }),
                vec![]
            ),
            tool(
                "doc_save",
                "Save the current document under UDE_WORKSPACE (default projects/default/design.json).",
                json!({
                    "path": { "type": "string", "description": "Relative path inside UDE_WORKSPACE" }
                }),
                vec![]
            ),
            tool(
                "doc_load",
                "Load a document JSON from UDE_WORKSPACE and reset undo history.",
                json!({
                    "path": { "type": "string", "description": "Relative path inside UDE_WORKSPACE" }
                }),
                vec!["path"]
            ),
            tool(
                "doc_recover",
                "Load cache/autosave.json from UDE_WORKSPACE.",
                json!({}),
                vec![]
            ),
            tool(
                "undo",
                "Undo the last document edit.",
                json!({}),
                vec![]
            ),
            tool(
                "redo",
                "Redo the last undone edit.",
                json!({}),
                vec![]
            ),
            tool(
                "design_plan",
                "Compile a compact scene/shot plan without mutating the document. Returns a compact summary and warnings; rejects duplicate asset bindings unless reuse:true is explicit.",
                json!({
                    "plan": { "type": "object", "additionalProperties": true, "description": "Canvas + shots + elements; see docs/architecture.md §3.7" }
                }),
                vec!["plan"]
            ),
            tool(
                "design_apply",
                "Atomically replace the current document from a validated scene/shot plan. Returns a compact summary, warnings and revision, not the full document JSON.",
                json!({
                    "plan": { "type": "object", "additionalProperties": true, "description": "Same plan shape as design_plan" }
                }),
                vec!["plan"]
            ),
            tool(
                "shot_compose",
                "Replace or append one shot in the last applied design plan and recompile atomically. Use this for plan-level incremental edits instead of resubmitting a whole document.",
                json!({
                    "shot": { "type": "object", "additionalProperties": true, "description": "One shot object with id/start_frame/end_frame/elements" }
                }),
                vec!["shot"]
            ),
            tool(
                "design_qa",
                "Preflight the current document: validate, list unique asset bindings, flag reuse/out-of-canvas layers. Read-only.",
                json!({}),
                vec![]
            ),
            tool(
                "design_summary",
                "Return a compact document summary (canvas, duration, layer count, asset bindings) instead of doc_get's full JSON.",
                json!({}),
                vec![]
            ),
            tool(
                "perception_observe",
                "Run deterministic JIANGTUN v1 aspect-sliced visual perception (gaze|color|hierarchy|density|qa|motion|horizons) and optional Mountain scanpath alignment. Coordinate- and image-handle-free on L0-L2; unlocks frameId and observe URIs only on L3 or debug=true.",
                json!({
                    "frame_id": { "type": "string", "description": "Optional cached frame id; omit to reuse or render the current live review frame" },
                    "scale": { "type": "number", "minimum": 0.1, "maximum": 1.0, "default": 0.5, "description": "Preview scale used when rendering a live frame (clamped to 0.1..=1.0)" },
                    "mode": { "type": "string", "enum": ["auto", "l1", "l2", "l3"], "default": "auto", "description": "Observation escalation mode" },
                    "aspects": {
                        "description": "Requested observation aspects (default [\"gaze\"]): string or array of gaze|color|hierarchy|density|qa|motion|horizons",
                        "oneOf": [
                            { "type": "string", "enum": ["gaze", "color", "hierarchy", "density", "qa", "motion", "horizons"] },
                            {
                                "type": "array",
                                "items": { "type": "string", "enum": ["gaze", "color", "hierarchy", "density", "qa", "motion", "horizons"] }
                            }
                        ]
                    },
                    "debug": { "type": "boolean", "default": false, "description": "Unlock frameId/observe URIs and raw coordinates even below L3" },
                    "mountain": { "type": ["object", "array"], "description": "Optional Mountain expected scanpath; falls back to document extension ude.mountain" }
                }),
                vec![]
            ),
            tool(
                "project_create",
                "Create a .udep project from a shot plan. Assets stay external under the project's assets/ directory.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path; default projects/default/design.udep" },
                    "plan": { "type": "object", "additionalProperties": true, "description": "Shot plan; same shape as design_plan" }
                }),
                vec!["plan"]
            ),
            tool(
                "project_open",
                "Open a .udep header/TOC/index and return a compact summary; shots stay on disk until project_shot.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_index",
                "Return the .udep shot and asset index without decoding shot payloads.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_shot",
                "Read one shot section from a .udep project. Only that section is decoded.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "shot_id": { "type": "string" }
                }),
                vec!["path", "shot_id"]
            ),
            tool(
                "project_shot_patch",
                "Replace one shot payload in a .udep project and commit a new generation. Other shot sections are not rewritten.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "shot_id": { "type": "string" },
                    "shot": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "shot_id", "shot"]
            ),
            tool(
                "project_preview",
                "Render a low-res preview from a .udep project without loading it into the current Session document.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "output_path": { "type": "string", "description": "Relative output path under project root" },
                    "frame": { "type": "integer", "minimum": 0 },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2 },
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp"] },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100 }
                }),
                vec!["path"]
            ),
            tool(
                "project_commit",
                "Compact a .udep project: keep live sections, drop dead sections and the command journal, and commit a new generation.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_export_json",
                "Export a .udep project back to shot-plan JSON for debugging/interchange.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "json_path": { "type": "string", "description": "Relative output JSON path" }
                }),
                vec!["path"]
            ),
            tool(
                "project_import_json",
                "Import a shot-plan JSON file into a new .udep project. Assets stay external.",
                json!({
                    "path": { "type": "string", "description": "Relative output .udep path" },
                    "json_path": { "type": "string", "description": "Relative input plan JSON path" }
                }),
                vec!["path", "json_path"]
            ),
            tool(
                "project_shot_add",
                "Add a shot to a .udep project by rewriting the project plan (structural edit).",
                json!({
                    "path": { "type": "string" },
                    "shot": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "shot"]
            ),
            tool(
                "project_shot_remove",
                "Remove a shot from a .udep project by rewriting the project plan.",
                json!({
                    "path": { "type": "string" },
                    "shot_id": { "type": "string" }
                }),
                vec!["path", "shot_id"]
            ),
            tool(
                "project_shot_reorder",
                "Reorder shots in a .udep project. shot_ids must contain every shot exactly once.",
                json!({
                    "path": { "type": "string" },
                    "shot_ids": { "type": "array", "items": { "type": "string" } }
                }),
                vec!["path", "shot_ids"]
            ),
            tool(
                "project_meta_patch",
                "Patch project-level meta (name/canvas/frames/fps/background/asset_root) and rewrite the project.",
                json!({
                    "path": { "type": "string" },
                    "meta": { "type": "object", "additionalProperties": true }
                }),
                vec!["path", "meta"]
            ),
            tool(
                "project_undo",
                "Restore the before-state of the latest journal entry (one-step v1 undo).",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_assets_verify",
                "Verify existing asset files by size and SHA-256 content hash.",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_save",
                "Save the current Session Document into a .udep project (stores an exact Document snapshot plus a plan preview).",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path; default projects/default/design.udep" }
                }),
                vec![]
            ),
            tool(
                "project_checkout",
                "Compile a .udep project into the current editable Session Document.",
                json!({
                    "path": { "type": "string" }
                }),
                vec!["path"]
            ),
            tool(
                "project_assets_relink",
                "Relink one external asset to a project-relative path and commit the new asset index.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" },
                    "asset_id": { "type": "string" },
                    "new_path": { "type": "string", "description": "Project-relative path" }
                }),
                vec!["path", "asset_id", "new_path"]
            ),
            tool(
                "project_assets_scan",
                "Create/scan the project's external assets/ directory and return asset records plus missing files.",
                json!({
                    "path": { "type": "string", "description": "Relative .udep path" }
                }),
                vec!["path"]
            ),
            tool(
                "layer_add",
                "Add a visible rectangle layer.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "corner_radius": { "type": "number", "minimum": 0, "description": "Rounded rectangle radius in pixels" },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "material": { "type": "object", "description": "MaterialSpec P0: base_color/roughness/metalness/emissive/opacity", "additionalProperties": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "fill"]
            ),
            tool(
                "layer_update",
                "Update an existing layer in place: geometry, fill, text/image content, particle/path parameters, opacity, blend, transform or mask.",
                json!({
                    "layer_id": { "type": "string" },
                    "name": { "type": "string" },
                    "visible": { "type": "boolean" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum() },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "corner_radius": { "type": "number", "minimum": 0 },
                    "fill": { "type": "string" },
                    "text": { "type": "string" },
                    "size": { "type": "number", "exclusiveMinimum": 0 },
                    "font": { "type": "string" },
                    "weight": { "type": "integer", "minimum": 100, "maximum": 900 },
                    "color": { "type": "string" },
                    "align": { "type": "string", "enum": ["left", "center", "right"] },
                    "line_height": { "type": "number", "exclusiveMinimum": 0 },
                    "italic": { "type": "boolean" },
                    "vertical": { "type": "boolean" },
                    "runs": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "src": { "type": "string" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"] },
                    "video_start_frame": { "type": "integer", "minimum": 0 },
                    "video_fps": { "type": "string" },
                    "transform": {
                        "type": "object",
                        "properties": {
                            "scale_x": { "type": "number", "exclusiveMinimum": 0 },
                            "scale_y": { "type": "number", "exclusiveMinimum": 0 },
                            "rotation": { "type": "number" },
                            "skew_x": { "type": "number", "minimum": -85, "maximum": 85 },
                            "skew_y": { "type": "number", "minimum": -85, "maximum": 85 },
                            "perspective_x": { "type": "number", "minimum": -1, "maximum": 1 },
                            "perspective_y": { "type": "number", "minimum": -1, "maximum": 1 },
                            "anchor_x": { "type": "number", "minimum": 0, "maximum": 1 },
                            "anchor_y": { "type": "number", "minimum": 0, "maximum": 1 }
                        }
                    },
                    "particle": {
                        "type": "object",
                        "properties": {
                            "count": { "type": "integer", "minimum": 1, "maximum": 200000 },
                            "seed": { "type": "integer", "minimum": 0 },
                            "colors": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 8 },
                            "size_min": { "type": "number", "exclusiveMinimum": 0 },
                            "size_max": { "type": "number", "exclusiveMinimum": 0 },
                            "speed_x": { "type": "number" },
                            "speed_y": { "type": "number" },
                            "speed_jitter": { "type": "number", "minimum": 0, "maximum": 4 },
                            "alpha_min": { "type": "number", "minimum": 0, "maximum": 1 },
                            "alpha_max": { "type": "number", "minimum": 0, "maximum": 1 },
                            "wrap": { "type": "boolean" }
                        }
                    },
                    "path": {
                        "type": "object",
                        "properties": {
                            "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "maxItems": 4096 },
                            "curves": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 6, "maxItems": 6 }, "maxItems": 1024 },
                            "stroke": { "type": "string" },
                            "width": { "type": "number", "exclusiveMinimum": 0 },
                            "width_profile": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 64 },
                            "dash": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 32 },
                            "closed": { "type": "boolean" },
                            "progress": { "type": "number", "minimum": 0, "maximum": 1 }
                        }
                    },
                    "path_progress": { "type": "number", "minimum": 0, "maximum": 1 },
                    "mask": mask_schema()
                }),
                vec!["layer_id"]
            ),
            tool(
                "layer_delete",
                "Delete one layer by id.",
                json!({ "layer_id": { "type": "string" } }),
                vec!["layer_id"]
            ),
            tool(
                "layer_reorder",
                "Move one layer to a z-order index (0 = bottom).",
                json!({
                    "layer_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["layer_id", "index"]
            ),
            tool(
                "layer_duplicate",
                "Duplicate one layer, optionally with an explicit new id.",
                json!({
                    "layer_id": { "type": "string" },
                    "new_id": { "type": "string" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "group_add",
                "Group top-level layers into one group layer.",
                json!({
                    "layer_ids": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "id": { "type": "string" },
                    "name": { "type": "string" }
                }),
                vec!["layer_ids"]
            ),
            tool(
                "group_ungroup",
                "Flatten one group's children back into the top level.",
                json!({ "group_id": { "type": "string" } }),
                vec!["group_id"]
            ),
            tool(
                "precomp_add",
                "Convert a top-level group into a precomp composition + precomp layer.",
                json!({ "group_id": { "type": "string" } }),
                vec!["group_id"]
            ),
            tool(
                "precomp_list",
                "List precomp compositions.",
                json!({}),
                vec![]
            ),
            tool(
                "precomp_ungroup",
                "Convert a precomp layer back to an editable group.",
                json!({ "layer_id": { "type": "string" } }),
                vec!["layer_id"]
            ),
            tool(
                "ellipse_add",
                "Add a visible ellipse layer.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "material": { "type": "object", "description": "MaterialSpec P0: base_color/roughness/metalness/emissive/opacity", "additionalProperties": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "fill"]
            ),
            tool(
                "particle_add",
                "Add a deterministic shader-batched particle field. One layer, one draw call; no per-particle layers.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "count": { "type": "integer", "minimum": 1, "maximum": 200000, "default": 1000 },
                    "seed": { "type": "integer", "minimum": 0, "default": 7 },
                    "colors": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 8 },
                    "size_min": { "type": "number", "exclusiveMinimum": 0, "default": 1 },
                    "size_max": { "type": "number", "exclusiveMinimum": 0, "default": 4 },
                    "speed_x": { "type": "number", "default": 0 },
                    "speed_y": { "type": "number", "default": 0 },
                    "speed_jitter": { "type": "number", "minimum": 0, "maximum": 4, "default": 0.25 },
                    "alpha_min": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.25 },
                    "alpha_max": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "wrap": { "type": "boolean", "default": true },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h"]
            ),
            tool(
                "path_add",
                "Add a vector path: stroke and/or closed fill, normalized points, progress reveal.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 1, "maxItems": 4096 },
                    "curves": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 6, "maxItems": 6 }, "maxItems": 1024, "description": "[c1x,c1y,c2x,c2y,x,y] cubic curves from points[0]" },
                    "stroke": { "type": "string", "description": "#RRGGBB or #RRGGBBAA; omit for fill-only" },
                    "fill": { "type": "string", "description": "#RRGGBB or #RRGGBBAA; closed fill" },
                    "holes": { "type": "array", "items": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 3 }, "description": "Normalized hole contours" },
                    "fill_rule": { "type": "string", "enum": ["evenodd", "nonzero"], "default": "evenodd" },
                    "width": { "type": "number", "exclusiveMinimum": 0, "default": 2 },
                    "width_profile": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 64 },
                    "dash": { "type": "array", "items": { "type": "number", "exclusiveMinimum": 0 }, "minItems": 2, "maxItems": 32 },
                    "closed": { "type": "boolean", "default": false },
                    "progress": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "points"]
            ),
            tool(
                "image_add",
                "Add an image layer. `src` is relative to UDE_WORKSPACE.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "src": { "type": "string", "description": "Relative asset path inside UDE_WORKSPACE" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"], "default": "cover" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "src"]
            ),
            tool(
                "video_add",
                "Add a video layer; frames are decoded by ffmpeg on demand.",
                json!({
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "src": { "type": "string", "description": "Relative video path inside UDE_WORKSPACE" },
                    "fit": { "type": "string", "enum": ["cover", "contain", "stretch"], "default": "cover" },
                    "start_frame": { "type": "integer", "minimum": 0, "default": 0 },
                    "fps": { "type": "string", "description": "optional rational source fps" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "src"]
            ),
            tool(
                "text_add",
                "Add a text layer. Font names are resolved from the system font database.",
                json!({
                    "id": { "type": "string", "description": "Optional unique layer id" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "text": { "type": "string" },
                    "size": { "type": "number", "exclusiveMinimum": 0 },
                    "font": { "type": "string", "default": "sans-serif" },
                    "weight": { "type": "integer", "minimum": 100, "maximum": 900, "default": 400 },
                    "color": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "align": { "type": "string", "enum": ["left", "center", "right"], "default": "left" },
                    "line_height": { "type": "number", "exclusiveMinimum": 0, "default": 1.2 },
                    "italic": { "type": "boolean", "default": false },
                    "vertical": { "type": "boolean", "default": false },
                    "runs": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "start": { "type": "integer", "minimum": 0 },
                                "end": { "type": "integer", "minimum": 1 },
                                "font": { "type": "string" },
                                "size": { "type": "number", "exclusiveMinimum": 0 },
                                "weight": { "type": "integer", "minimum": 100, "maximum": 900 },
                                "color": { "type": "string" },
                                "italic": { "type": "boolean" }
                            },
                            "required": ["start", "end"]
                        }
                    },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 },
                    "fill_opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1, "description": "Photoshop fill opacity; effects remain visible" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" }
                }),
                vec!["x", "y", "w", "h", "text", "size", "color"]
            ),
            tool(
                "text_split",
                "Split one text layer into glyph or line text layers; optional group. This is a layout tool, not a new layer kind.",
                json!({
                    "layer_id": { "type": "string", "description": "Existing text layer id" },
                    "mode": { "type": "string", "enum": ["chars", "lines"], "default": "chars" },
                    "advance": { "type": "number", "exclusiveMinimum": 0, "description": "Optional advance per character; defaults to a size-relative estimate" },
                    "group": { "type": "boolean", "default": true },
                    "id_prefix": { "type": "string", "description": "Optional child id prefix" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "text_reflow",
                "Reflow a text-split group with a new character advance, without re-splitting the source.",
                json!({
                    "group_id": { "type": "string", "description": "Group created by text_split" },
                    "advance": { "type": "number", "exclusiveMinimum": 0 }
                }),
                vec!["group_id", "advance"]
            ),
            tool(
                "text_on_path",
                "Macro: split a text layer into glyphs and place them along a path layer. Expands to text_split plus per-glyph transforms; it is not a new layer kind.",
                json!({
                    "layer_id": { "type": "string", "description": "Existing text layer id" },
                    "path_id": { "type": "string", "description": "Existing path layer id" },
                    "advance": { "type": "number", "exclusiveMinimum": 0, "description": "Optional glyph advance" },
                    "offset": { "type": "number", "minimum": 0, "maximum": 1, "default": 0, "description": "Offset as a fraction of path length" },
                    "align": { "type": "string", "enum": ["start", "center", "end"], "default": "start" },
                    "group": { "type": "boolean", "default": false },
                    "id_prefix": { "type": "string" }
                }),
                vec!["layer_id", "path_id"]
            ),
            tool(
                "scene3d_preview",
                "Render an isolated minimal 3D scene through cpu, wgpu or vulkan and return a PNG preview.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 960 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 540 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "backend": { "enum": ["cpu", "wgpu", "vulkan"], "default": "cpu", "description": "CPU oracle, native wgpu, or Vulkan snapshot backend" },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "scene": {
                        "type": "object",
                        "description": "Scene3d JSON: camera, light, objects",
                        "additionalProperties": true
                    }
                }),
                vec!["scene"]
            ),
            tool(
                "scene3d_vulkan_preview",
                "Render a Scene3d through the lazily loaded Vulkan 3D backend and return a PNG preview. The DLL is loaded on first use and its Vulkan context is kept for the session.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 960 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 4096, "default": 540 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "scene": {
                        "type": "object",
                        "description": "Scene3d JSON: camera, light, objects",
                        "additionalProperties": true
                    }
                }),
                vec!["scene"]
            ),
            tool(
                "scene3d_vulkan_add",
                "Render a Scene3d through the lazily loaded Vulkan backend and insert the result as a static image layer in the current document.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true },
                    "frame": { "type": "integer", "minimum": 0, "default": 0, "description": "Evaluate camera keyframes at this frame" },
                    "path": { "type": "string", "description": "Relative PNG path; default cache/scene3d-vulkan-<id>.png" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "material_preview",
                "Evaluate a MaterialGraph on a CPU material ball and return a PNG. Functional test for texture, UV, mix, normal map and output channels.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 720 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 720 },
                    "path": { "type": "string", "description": "Relative output PNG path" },
                    "graph": { "type": "object", "description": "MaterialGraph: nodes[], output", "additionalProperties": true }
                }),
                vec!["graph"]
            ),
            tool(
                "material_layer_add",
                "Bake a MaterialGraph into a flat RGBA image and insert it as an ImageLayer. P1 2D material binding; graph changes require a re-bake.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "graph": { "type": "object", "description": "MaterialGraph: nodes[], output", "additionalProperties": true },
                    "path": { "type": "string", "description": "Relative PNG path" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "graph"]
            ),
            tool(
                "material_compare",
                "Render the same Scene3d/MaterialGraph through CPU, wgpu native and Vulkan, then return three PNG paths and a pixel diff.",
                json!({
                    "width": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 640 },
                    "height": { "type": "integer", "minimum": 1, "maximum": 2048, "default": 360 },
                    "path": { "type": "string", "description": "Relative output prefix; default cache/material-compare" },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true }
                }),
                vec!["scene"]
            ),
            tool(
                "skill_search",
                "Search the skill routing index without loading skill bodies.",
                json!({
                    "query": { "type": "string", "default": "" },
                    "layer": { "type": "string", "enum": ["logic", "profile", "style", "technique"] },
                    "category": { "type": "string" },
                    "tag": { "type": "string" },
                    "includeDrafts": { "type": "boolean", "default": false }
                }),
                vec![]
            ),
            tool(
                "skill_read",
                "Read one skill's SKILL.md, optional recipe.yaml, or a cards/examples sub-file.",
                json!({
                    "id": { "type": "string" },
                    "file": { "type": "string", "description": "Relative POSIX path inside the skill package" },
                    "section": { "type": "string", "description": "Optional heading slice" }
                }),
                vec!["id"]
            ),
            tool(
                "skill_assign",
                "Deterministically assign required and enhanced skills for a role and block budget.",
                json!({
                    "role": { "type": "string", "enum": ["pm", "design-lead", "block-designer", "executor"] },
                    "blockType": { "type": "string" },
                    "requiredTags": { "type": "array", "items": { "type": "string" } },
                    "requiredIds": { "type": "array", "items": { "type": "string" } },
                    "enhanceTags": { "type": "array", "items": { "type": "string" } },
                    "excludedTags": { "type": "array", "items": { "type": "string" } },
                    "excludedIds": { "type": "array", "items": { "type": "string" } },
                    "budgetOverride": { "type": "object", "properties": { "base": { "type": "integer", "minimum": 0 }, "enhance": { "type": "integer", "minimum": 0 } }, "required": ["base", "enhance"] },
                    "includeDrafts": { "type": "boolean", "default": false }
                }),
                vec!["role"]
            ),
            tool(
                "skill_validate",
                "Validate a proposed assignment with PM exclusion, completion, and yield in that order.",
                json!({
                    "role": { "type": "string", "enum": ["pm", "design-lead", "block-designer", "executor"] },
                    "blockType": { "type": "string" },
                    "requiredIds": { "type": "array", "items": { "type": "string" } },
                    "requiredTags": { "type": "array", "items": { "type": "string" } },
                    "assigned": { "type": "array", "items": { "type": "string" } },
                    "enhanceTags": { "type": "array", "items": { "type": "string" } },
                    "excludedTags": { "type": "array", "items": { "type": "string" } },
                    "excludedIds": { "type": "array", "items": { "type": "string" } },
                    "budgetOverride": { "type": "object", "properties": { "base": { "type": "integer", "minimum": 0 }, "enhance": { "type": "integer", "minimum": 0 } }, "required": ["base", "enhance"] },
                    "includeDrafts": { "type": "boolean", "default": false }
                }),
                vec!["role", "assigned"]
            ),
            tool(
                "tools_index",
                "Return a compact index of every registered MCP tool, derived from the schema at runtime.",
                json!({
                    "group": { "type": "string" },
                    "query": { "type": "string", "default": "" }
                }),
                vec![]
            ),
            tool(
                "tools_schema",
                "Return full schemas for selected tool names only.",
                json!({
                    "names": { "type": "array", "items": { "type": "string" } },
                    "name": { "type": "string" }
                }),
                vec![]
            ),
            tool(
                "review_contact_sheet",
                "Compose 2-9 candidate renders into a labelled contact sheet.",
                json!({
                    "images": { "type": "array", "minItems": 2, "maxItems": 9, "items": { "type": "object", "properties": { "path": { "type": "string" }, "label": { "type": "string" } }, "required": ["path"] } },
                    "columns": { "type": "integer", "minimum": 1, "default": 2 },
                    "padding": { "type": "integer", "minimum": 0, "default": 16 },
                    "path": { "type": "string", "default": "cache/contact-sheet.png" },
                    "inline_image": { "type": "boolean", "default": true }
                }),
                vec!["images"]
            ),
            tool(
                "brand_kit",
                "Set/get/save/load/list/validate a brand kit bound to the document.",
                json!({
                    "action": { "type": "string", "enum": ["set", "get", "save", "load", "list", "validate"], "default": "get" },
                    "id": { "type": "string" },
                    "kit": { "type": "object", "additionalProperties": true }
                }),
                vec!["action"]
            ),
            tool(
                "skill_approval",
                "List, approve, revoke or check local skill approvals bound to id + version + hash.",
                json!({
                    "action": { "type": "string", "enum": ["list", "approve", "revoke", "check"], "default": "list" },
                    "id": { "type": "string" },
                    "version": { "type": "string" },
                    "hash": { "type": "string" },
                    "approvedBy": { "type": "string" },
                    "scope": { "type": "string", "enum": ["local", "official"], "default": "local" }
                }),
                vec!["action"]
            ),
            tool(
                "design_mode",
                "Get or set the hard design orchestration mode and write policy.",
                json!({
                    "mode": { "type": "string", "enum": ["simple", "pro", "free"] },
                    "planLock": { "type": "boolean" }
                }),
                vec![]
            ),
            tool(
                "design_manifest",
                "Hard rules-mode manifest pipeline: set global/regions, merge, accept, inspect.",
                json!({
                    "action": { "type": "string", "enum": ["status", "get", "load", "set_global", "set_region", "revise_region", "merge", "accept", "reset"] },
                    "project": { "type": "string", "description": "Project id; artifacts live under projects/<id>/artifacts/design" },
                    "global": { "type": "object", "additionalProperties": true },
                    "region": { "type": "object", "additionalProperties": true }
                }),
                vec!["action"]
            ),
            tool(
                "trace_task",
                "PM/Lead trace workflow: write TraceBrief, TracePlan, approve, and review the TraceReport.",
                json!({
                    "action": { "type": "string", "enum": ["brief", "plan", "concepts", "components", "approve", "review", "status", "get"] },
                    "project": { "type": "string", "description": "Project id; artifacts live under projects/<id>/artifacts/trace" },
                    "traceId": { "type": "string" },
                    "brief": { "type": "object", "additionalProperties": true },
                    "plan": { "type": "object", "additionalProperties": true },
                    "concepts": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "components": { "type": "array", "items": { "type": "object", "additionalProperties": true } },
                    "decision": { "type": "string", "enum": ["accepted", "rejected"] },
                    "notes": { "type": "string" }
                }),
                vec!["action"]
            ),
            tool(
                "trace_brush",
                "Draw continuous brush strokes for one VisualConcept from an approved TracePlan.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "conceptId": { "type": "string" },
                    "project": { "type": "string" },
                    "strokes": {
                        "type": "array", "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "points": { "type": "array", "minItems": 2, "items": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "number" } } },
                                "width": { "type": "number", "exclusiveMinimum": 0 },
                                "color": { "type": "string" },
                                "opacity": { "type": "number", "minimum": 0, "maximum": 1 }
                            },
                            "required": ["points"]
                        }
                    }
                }),
                vec!["action", "planId", "conceptId", "strokes"]
            ),
            tool(
                "trace_anchor",
                "Stage 1: mechanical line anchor, one layer per stroke plus anchor metadata. Noisy is allowed.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_refine",
                "Stage 2: refine anchor strokes by strokeId: delete, replace, merge, keep.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "operations": {
                        "type": "array", "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": ["delete", "replace", "merge", "keep"] },
                                "strokeIds": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                                "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } },
                                "width": { "type": "number", "exclusiveMinimum": 0 },
                                "color": { "type": "string" }
                            },
                            "required": ["op", "strokeIds"]
                        }
                    }
                }),
                vec!["action", "planId", "operations"]
            ),
            tool(
                "trace_pool",
                "Paged anchor observation: open/next/apply/status. The model sees one small page, not all strokes.",
                json!({
                    "action": { "type": "string", "enum": ["open", "next", "apply", "status"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "pageSize": { "type": "integer", "minimum": 1, "maximum": 8 },
                    "tileSize": { "type": "integer", "minimum": 128, "maximum": 1024 },
                    "operations": { "type": "array", "items": { "type": "object", "additionalProperties": true } }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_region_fill",
                "Line-first colour: rasterise line art into a barrier, flood-fill regions, fill each from reference, place under lines.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "lineGroup": { "type": "string", "description": "anchor or refined" },
                    "maxRegions": { "type": "integer", "minimum": 1, "maximum": 500 },
                    "minArea": { "type": "integer", "minimum": 1 },
                    "simplify": { "type": "number", "minimum": 0.1 }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_line_from_regions",
                "Colour-seeded line art: quantise regions, take shared boundaries, emit closed seed strokes into anchor.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "tolerance": { "type": "number", "minimum": 1, "maximum": 80 },
                    "minArea": { "type": "integer", "minimum": 1 },
                    "maxRegions": { "type": "integer", "minimum": 1 },
                    "maxStrokes": { "type": "integer", "minimum": 0, "maximum": 4000, "description": "0 = all region boundaries" },
                    "simplify": { "type": "number", "minimum": 0.1 }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_component",
                "PM ComponentMap → executor scope: assign seed strokes to a semantic component, then refine that component.",
                json!({
                    "action": { "type": "string", "enum": ["scope", "data", "refine"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" },
                    "componentId": { "type": "string" },
                    "page": { "type": "integer", "minimum": 0 },
                    "pageSize": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "operations": { "type": "array", "items": { "type": "object", "additionalProperties": true } }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "trace_soft_edges",
                "Biomimetic soft edge field from the original image: luminance + chroma gradients, no hard threshold.",
                json!({
                    "action": { "type": "string", "enum": ["run"] },
                    "planId": { "type": "string" },
                    "project": { "type": "string" }
                }),
                vec!["action", "planId"]
            ),
            tool(
                "reference_trace",
                "Vectorize a workspace reference image into native UDE path layers through the unified document pipeline.",
                json!({
                    "action": { "type": "string", "enum": ["run", "status"] },
                    "planId": { "type": "string", "description": "Approved TracePlan id; required for run" },
                    "mode": { "type": "string", "enum": ["fast", "line", "handdrawn", "full"], "description": "fast=base only; line=anchor scaffold; handdrawn/full=hand-drawn pipeline" },
                    "project": { "type": "string" },
                    "reference": { "type": "string", "description": "Workspace-relative PNG/JPEG/WebP path" },
                    "x": { "type": "integer", "minimum": 0 },
                    "y": { "type": "integer", "minimum": 0 },
                    "w": { "type": "integer", "minimum": 1 },
                    "h": { "type": "integer", "minimum": 1 },
                    "colors": { "type": "integer", "minimum": 2, "maximum": 24, "default": 12 },
                    "grid": { "type": "integer", "minimum": 64, "maximum": 1024, "default": 499 },
                    "epsilon": { "type": "number", "minimum": 0.25, "maximum": 8, "default": 2.0 },
                    "minArea": { "type": "integer", "minimum": 1, "maximum": 500, "default": 10 },
                    "removeBg": { "type": "boolean", "default": true },
                    "maxPaths": { "type": "integer", "minimum": 1, "maximum": 400, "default": 320 },
                    "detail": { "type": "boolean", "default": false },
                    "detailMaxRegions": { "type": "integer", "minimum": 1, "maximum": 8, "default": 3 },
                    "detailTile": { "type": "integer", "minimum": 16, "maximum": 128, "default": 32 },
                    "detailColors": { "type": "integer", "minimum": 4, "maximum": 24, "default": 16 },
                    "detailEpsilon": { "type": "number", "minimum": 0.25, "maximum": 4, "default": 1.0 },
                    "lineArt": { "type": "boolean", "default": false },
                    "lineScale": { "type": "integer", "minimum": 1, "maximum": 4, "default": 2 },
                    "lineThreshold": { "type": "integer", "minimum": 4, "maximum": 80, "default": 18 },
                    "lineMaxStrokes": { "type": "integer", "minimum": 1, "maximum": 400, "default": 120 },
                    "lineWidth": { "type": "number", "minimum": 0.2, "maximum": 8, "default": 1.15 }
                }),
                vec!["action", "reference"]
            ),
            tool(
                "design_block",
                "Write or inspect BlockBrief/BlockDesign artifacts; does not mutate the live document.",
                json!({
                    "action": { "type": "string", "enum": ["brief", "design", "summary", "review", "get", "list", "status"] },
                    "project": { "type": "string", "description": "Project id; blocks live under projects/<id>/artifacts/design/blocks" },
                    "blockId": { "type": "string" },
                    "brief": { "type": "object", "additionalProperties": true },
                    "design": { "type": "object", "additionalProperties": true },
                    "briefHash": { "type": "string" },
                    "kind": { "type": "string", "enum": ["brief", "design", "summary", "review", "both", "all"] }
                }),
                vec!["action"]
            ),
            tool(
                "execution_recipe",
                "Compile a design into an executable tool recipe, load it, or run its steps.",
                json!({
                    "action": { "type": "string", "enum": ["compile", "load", "run", "status"] },
                    "project": { "type": "string", "description": "Project id; recipes live under projects/<id>/artifacts/design/recipes" },
                    "recipeId": { "type": "string", "description": "Recipe id; defaults to blockId" },
                    "blockId": { "type": "string" },
                    "manifestHash": { "type": "string" },
                    "steps": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "properties": {
                                "tool": { "type": "string" },
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true },
                                "args": { "type": "object", "additionalProperties": true }
                            }
                        }
                    },
                    "checks": { "type": "array", "items": { "type": "string" } },
                    "expectedLayerIds": { "type": "array", "items": { "type": "string" } }
                }),
                vec!["action"]
            ),
            tool(
                "engine_apply",
                "Apply a batch of engine operations atomically and return a compact receipt.",
                json!({
                    "atomic": { "type": "boolean", "default": true },
                    "skill": { "type": "object", "description": "Optional approved skill identity", "additionalProperties": true },
                    "render": { "type": "object", "additionalProperties": true },
                    "operations": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 64,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true }
                            },
                            "required": ["name"]
                        }
                    }
                }),
                vec!["operations"]
            ),
            tool(
                "engine_batch",
                "Run multiple UDE tool calls in one request. The middle-layer entry point for AI-driven multi-step work.",
                json!({
                    "atomic": { "type": "boolean", "default": true },
                    "skill": { "type": "object", "description": "Optional approved skill identity", "additionalProperties": true },
                    "render": {
                        "type": "object",
                        "description": "Optional single render after all operations; same arguments as render_preview.",
                        "additionalProperties": true
                    },
                    "operations": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 64,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string" },
                                "arguments": { "type": "object", "additionalProperties": true }
                            },
                            "required": ["name"]
                        }
                    }
                }),
                vec!["operations"]
            ),
            tool(
                "effect_template",
                "Save, apply, list or remove a named reusable effect stack. Templates are stored in the document and follow the project.",
                json!({
                    "action": { "type": "string", "enum": ["save", "apply", "list", "remove"] },
                    "name": { "type": "string" },
                    "from_layer": { "type": "string", "description": "save: source layer id" },
                    "to_layers": { "type": "array", "items": { "type": "string" }, "description": "apply: target layer ids" },
                    "effect_ids": { "type": "array", "items": { "type": "string" }, "description": "save: optional subset" },
                    "copy_scope": { "type": "boolean", "default": true }
                }),
                vec!["action"]
            ),
            tool(
                "effect_copy",
                "Copy an effect stack (or selected effects) from one layer to multiple target layers.",
                json!({
                    "from_layer": { "type": "string" },
                    "to_layers": { "type": "array", "items": { "type": "string" }, "minItems": 1 },
                    "effect_ids": { "type": "array", "items": { "type": "string" } },
                    "copy_scope": { "type": "boolean", "default": true }
                }),
                vec!["from_layer", "to_layers"]
            ),
            tool(
                "scene3d_add",
                "Render a static 3D scene into an image layer in the current document. This is a precomp-style snapshot, not a native 3D layer.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON", "additionalProperties": true },
                    "path": { "type": "string", "description": "Relative PNG path; default cache/scene3d-<id>.png" },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "scene3d_layer_add",
                "Add a native 3D scene layer. The renderer evaluates camera keyframes at the current frame and composites it in the document.",
                json!({
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "w": { "type": "number", "exclusiveMinimum": 0 },
                    "h": { "type": "number", "exclusiveMinimum": 0 },
                    "scene": { "type": "object", "description": "Scene3d JSON; camera.keyframes supported", "additionalProperties": true },
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "blend": { "type": "string" }
                }),
                vec!["x", "y", "w", "h", "scene"]
            ),
            tool(
                "effect_add",
                "Add an Adobe-style layer effect: dropShadow, outerGlow, innerShadow, innerGlow, colorOverlay, stroke, gradientOverlay, patternOverlay, bevel, or satin.",
                json!({
                    "layer_id": { "type": "string", "description": "Target layer id" },
                    "type": { "type": "string", "enum": ["dropShadow", "outerGlow", "innerShadow", "innerGlow", "colorOverlay", "stroke", "gradientOverlay", "patternOverlay", "bevel", "satin"] },
                    "color": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" },
                    "opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "angle": { "type": "number", "description": "Light/gradient angle in degrees" },
                    "distance": { "type": "number", "minimum": 0 },
                    "spread": { "type": "number", "minimum": 0 },
                    "choke": { "type": "number", "minimum": 0 },
                    "size": { "type": "number", "minimum": 0, "description": "Blur radius / stroke / pattern / bevel size" },
                    "scale": { "type": "number", "exclusiveMinimum": 0, "description": "Pattern scale" },
                    "position": { "type": "string", "enum": ["outside", "inside", "center"], "default": "outside" },
                    "blend": { "type": "string", "enum": blend_enum(), "default": "normal" },
                    "gradient": {
                        "type": "object",
                        "description": "Linear gradient for gradientOverlay",
                        "properties": {
                            "angle": { "type": "number", "default": 90 },
                            "stops": { "type": "array", "items": { "type": "string" }, "minItems": 2 },
                            "scale": { "type": "number", "exclusiveMinimum": 0, "default": 1 },
                            "reverse": { "type": "boolean", "default": false }
                        },
                        "additionalProperties": false
                    },
                    "pattern": { "type": "string", "enum": ["grid", "dots", "hatch", "crosshatch", "checker", "lines"] },
                    "ink": { "type": "string", "description": "Pattern ink colour" },
                    "ground": { "type": "string", "description": "Pattern ground colour; default transparent" },
                    "depth": { "type": "number", "minimum": 0 },
                    "soften": { "type": "number", "minimum": 0 },
                    "altitude": { "type": "number" },
                    "highlight": { "type": "string" },
                    "highlight_opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "shadow": { "type": "string" },
                    "shadow_opacity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "style": { "type": "string", "enum": ["innerBevel", "outerBevel", "emboss", "pillow", "stroke"], "default": "innerBevel" },
                    "invert": { "type": "boolean", "default": false },
                    "scope": mask_schema()
                }),
                vec!["layer_id", "type"]
            ),
            tool(
                "effect_update",
                "Patch an existing effect by id; only supplied parameters change. Cannot change effect type.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" },
                    "patch": { "type": "object", "additionalProperties": true },
                    "scope": mask_schema()
                }),
                vec!["layer_id", "effect_id", "patch"]
            ),
            tool(
                "effect_remove",
                "Remove one effect by id.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" }
                }),
                vec!["layer_id", "effect_id"]
            ),
            tool(
                "effect_reorder",
                "Move one effect to an index in the layer effect stack.",
                json!({
                    "layer_id": { "type": "string" },
                    "effect_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["layer_id", "effect_id", "index"]
            ),
            tool(
                "filter_add",
                "Add a post-composite Adobe-style filter: blur, posterize, duotone, levels, hueSaturation, filmGrain, sharpen, motionBlur, unsharp, highPass, curves, vignette, glass.",
                json!({
                    "type": { "type": "string", "enum": ["blur", "posterize", "duotone", "levels", "hueSaturation", "filmGrain", "sharpen", "motionBlur", "unsharp", "highPass", "curves", "vignette", "glass"] },
                    "radius": { "type": "number", "minimum": 0 },
                    "angle": { "type": "number", "description": "Motion blur angle in degrees" },
                    "levels": { "type": "integer", "minimum": 2, "maximum": 255 },
                    "shadows": { "type": "string" },
                    "midtones": { "type": "string" },
                    "highlights": { "type": "string" },
                    "strength": { "type": "number", "minimum": 0, "maximum": 1 },
                    "black": { "type": "number", "minimum": 0, "maximum": 1 },
                    "white": { "type": "number", "minimum": 0, "maximum": 1 },
                    "gamma": { "type": "number", "exclusiveMinimum": 0 },
                    "hue": { "type": "number", "description": "Degrees; 0 = unchanged" },
                    "saturation": { "type": "number", "description": "-1..1; 0 = unchanged" },
                    "lightness": { "type": "number", "description": "-1..1; 0 = unchanged" },
                    "intensity": { "type": "number", "minimum": 0, "maximum": 1 },
                    "amount": { "type": "number", "minimum": 0 },
                    "blur": { "type": "number", "minimum": 0, "description": "Backdrop blur radius in pixels (glass)" },
                    "fill": { "type": "number", "minimum": 0, "maximum": 1, "description": "Glass tint fill amount" },
                    "reflection": { "type": "number", "minimum": 0, "maximum": 1, "description": "Glass edge/sheen reflection" },
                    "tint": { "type": "string", "description": "Glass tint #RRGGBB or #RRGGBBAA" },
                    "threshold": { "type": "number", "minimum": 0, "maximum": 1 },
                    "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 2, "description": "Curve points [x, y], both 0..1" },
                    "seed": { "type": "integer", "minimum": 0 },
                    "scope": mask_schema()
                }),
                vec!["type"]
            ),
            tool(
                "filter_update",
                "Patch an existing canvas filter by id; only supplied parameters change. Cannot change filter type.",
                json!({
                    "filter_id": { "type": "string" },
                    "patch": { "type": "object", "additionalProperties": true },
                    "scope": mask_schema()
                }),
                vec!["filter_id", "patch"]
            ),
            tool(
                "filter_remove",
                "Remove one canvas filter by id.",
                json!({
                    "filter_id": { "type": "string" }
                }),
                vec!["filter_id"]
            ),
            tool(
                "filter_reorder",
                "Move one canvas filter to an index.",
                json!({
                    "filter_id": { "type": "string" },
                    "index": { "type": "integer", "minimum": 0 }
                }),
                vec!["filter_id", "index"]
            ),
            tool(
                "mask_set",
                "Set or clear a rect/ellipse/path mask on one layer; optional `frame` stores a keyed mask snapshot.",
                json!({
                    "layer_id": { "type": "string" },
                    "mask": mask_schema(),
                    "frame": { "type": "integer", "minimum": 0, "description": "Optional keyframe; omit for a static mask" }
                }),
                vec!["layer_id"]
            ),
            tool(
                "transform_set",
                "Set a layer transform: scale, rotation, skew, perspective and normalized anchor.",
                json!({
                    "layer_id": { "type": "string" },
                    "scale_x": { "type": "number", "exclusiveMinimum": 0, "default": 1.0 },
                    "scale_y": { "type": "number", "exclusiveMinimum": 0, "default": 1.0 },
                    "rotation": { "type": "number", "default": 0.0 },
                    "skew_x": { "type": "number", "minimum": -85, "maximum": 85, "default": 0.0 },
                    "skew_y": { "type": "number", "minimum": -85, "maximum": 85, "default": 0.0 },
                    "perspective_x": { "type": "number", "minimum": -1, "maximum": 1, "default": 0.0 },
                    "perspective_y": { "type": "number", "minimum": -1, "maximum": 1, "default": 0.0 },
                    "anchor_x": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.5 },
                    "anchor_y": { "type": "number", "minimum": 0, "maximum": 1, "default": 0.5 }
                }),
                vec!["layer_id"]
            ),
            tool(
                "layer_timing_set",
                "Set a layer's in/out window. end_frame is exclusive; omit for composition end.",
                json!({
                    "layer_id": { "type": "string" },
                    "start_frame": { "type": "integer", "minimum": 0, "default": 0 },
                    "end_frame": { "type": "integer", "minimum": 1 }
                }),
                vec!["layer_id"]
            ),
            tool(
                "audio_set",
                "Attach one audio track for video muxing (path relative to UDE_WORKSPACE).",
                json!({
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer", "default": 0 },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2, "default": 1.0 }
                }),
                vec!["src"]
            ),
            tool(
                "audio_clear",
                "Remove all audio tracks.",
                json!({}),
                vec![]
            ),
            tool(
                "audio_add",
                "Add one audio track (ordinary multi-track mix).",
                json!({
                    "id": { "type": "string" },
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer", "default": 0 },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2, "default": 1.0 }
                }),
                vec!["src"]
            ),
            tool(
                "audio_update",
                "Patch one audio track by id.",
                json!({
                    "id": { "type": "string" },
                    "src": { "type": "string" },
                    "offset_frames": { "type": "integer" },
                    "volume": { "type": "number", "minimum": 0, "maximum": 2 }
                }),
                vec!["id"]
            ),
            tool(
                "audio_remove",
                "Remove one audio track by id.",
                json!({ "id": { "type": "string" } }),
                vec!["id"]
            ),
            tool(
                "audio_list",
                "List audio tracks.",
                json!({}),
                vec![]
            ),
            tool(
                "timeline_set_duration",
                "Set composition duration in frames and optional rational fps.",
                json!({
                    "frames": { "type": "integer", "minimum": 1 },
                    "fps": { "type": "string", "default": "30/1", "description": "rational, e.g. 30/1" }
                }),
                vec!["frames"]
            ),
            tool(
                "keyframe_set",
                "Insert or replace one numeric keyframe. Layer props or effects.<id>.<field> / filters.<id>.<field>.",
                json!({
                    "layer_id": { "type": "string", "description": "Omit for filters.* targets" },
                    "property": { "type": "string", "description": "x/y/w/h/opacity/rotation/scale_x/scale_y, effects.<id>.<field>, filters.<id>.<field>" },
                    "frame": { "type": "integer", "minimum": 0 },
                    "value": { "type": "number" },
                    "easing": { "description": "linear|hold|easeIn|easeOut|easeInOut or {bezier:[x1,y1,x2,y2]}" }
                }),
                vec!["property", "frame", "value"]
            ),
            tool(
                "keyframe_remove",
                "Remove one keyframe by layer/property/frame (omit layer_id for filters).",
                json!({
                    "layer_id": { "type": "string" },
                    "property": { "type": "string" },
                    "frame": { "type": "integer", "minimum": 0 }
                }),
                vec!["property", "frame"]
            ),
            tool(
                "keyframe_list",
                "List keyframes and duration.",
                json!({ "layer_id": { "type": "string" } }),
                vec![]
            ),
            tool(
                "selection_set",
                "Set the current native selection used by the observation channel.",
                json!({
                    "kind": { "type": "string", "enum": ["none", "layer", "object", "material", "camera", "mask"] },
                    "ids": { "type": "array", "items": { "type": "string" }, "maxItems": 64 },
                    "bounds": { "type": "object", "additionalProperties": true }
                }),
                vec!["kind"]
            ),
            tool(
                "recording_sources",
                "List displays, windows and audio devices for the standalone recorder.",
                json!({}),
                vec![]
            ),
            tool(
                "recording_start",
                "Start the standalone screen/window recorder. User-visible while active.",
                json!({
                    "source": { "type": "string", "description": "desktop or window:<exact title>; omitted uses Settings default" },
                    "audio": { "type": "string", "description": "dshow audio device name; omitted uses Settings default" },
                    "fps": { "type": "integer", "minimum": 1, "maximum": 120, "default": 30 },
                    "codec": { "type": "string", "enum": ["h264", "h265", "vp9", "prores"], "description": "omitted uses Settings default" },
                    "bitrateKbps": { "type": "integer", "minimum": 100, "maximum": 100000, "description": "omitted uses Settings default" },
                    "outputDir": { "type": "string", "description": "omitted uses Settings default" }
                }),
                vec![]
            ),
            tool(
                "recording_status",
                "Status of the active recording (elapsed, bytes, path).",
                json!({}),
                vec![]
            ),
            tool(
                "recording_stop",
                "Stop and finalize the active recording.",
                json!({}),
                vec![]
            ),
            tool(
                "render_preview",
                "Render the current document to PNG/JPEG/WebP under UDE_WORKSPACE and return the image plus report.",
                json!({
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2.0, "default": 1.0 },
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp"], "default": "png" },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100, "description": "JPEG quality; ignored for PNG/WebP" },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "frame": { "type": "integer", "minimum": 0, "description": "Evaluate keyframes at this frame" },
                    "inline_image": { "type": "boolean", "default": true, "description": "Omit the base64 image block when false" }
                }),
                vec![]
            ),
            tool(
                "render_export",
                "Export the document as PNG/JPEG/WebP/PSD under UDE_WORKSPACE. PSD keeps visible top-level layers with baked effects/text.",
                json!({
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp", "psd"], "default": "png" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 4.0, "default": 1.0, "description": "PSD requires scale 1" },
                    "quality": { "type": "integer", "minimum": 1, "maximum": 100 },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "include_hidden": { "type": "boolean", "default": false, "description": "PSD only: include hidden layers" },
                    "async": { "type": "boolean", "default": false, "description": "Return a job id and run export in a worker thread" },
                    "inline_image": { "type": "boolean", "default": true, "description": "Omit the base64 image block when false" },
                    "frame": { "type": "integer", "minimum": 0, "description": "Evaluate keyframes at this frame" }
                }),
                vec!["format"]
            ),
            tool(
                "video_export",
                "Render all composition frames and encode MP4/WebM/GIF via ffmpeg. Returns a job id.",
                json!({
                    "format": { "type": "string", "enum": ["mp4", "webm", "gif"], "default": "mp4" },
                    "path": { "type": "string", "description": "Relative output path inside UDE_WORKSPACE" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 2.0, "default": 1.0 },
                    "fps": { "type": "string", "description": "rational fps override, e.g. 30/1" },
                    "workers": { "type": "integer", "minimum": 1, "maximum": 8, "default": 2 },
                    "cache": { "type": "boolean", "default": true, "description": "reuse rendered frames by content hash" },
                    "hardCancel": { "type": "boolean", "default": false, "description": "render each frame in a killable worker process" }
                }),
                vec!["format"]
            ),
            tool(
                "proxy_export",
                "Render a low-resolution proxy video plus a .proxy.json manifest.",
                json!({
                    "format": { "type": "string", "enum": ["mp4", "webm", "gif"], "default": "mp4" },
                    "path": { "type": "string" },
                    "scale": { "type": "number", "minimum": 0.05, "maximum": 1.0, "default": 0.5 },
                    "workers": { "type": "integer", "minimum": 1, "maximum": 8, "default": 2 }
                }),
                vec!["format"]
            ),
            tool(
                "job_status",
                "Read one export job.",
                json!({
                    "id": { "type": "string" }
                }),
                vec!["id"]
            ),
            tool(
                "job_cancel",
                "Request cancellation of one export job.",
                json!({
                    "id": { "type": "string" }
                }),
                vec!["id"]
            ),
            tool(
                "job_list",
                "List export jobs.",
                json!({}),
                vec![]
            ),
            tool(
                "job_resume",
                "Resume a persisted video job by id, reusing its rendered frame cache.",
                json!({ "id": { "type": "string" } }),
                vec!["id"]
            ),
            tool(
                "agent_dispatch",
                "Mechanically assemble role_doc + skills for a sub-agent role. Preview by default (confirm=false); confirm=true writes the dispatch bundle, delivers waterlife-handoff/v1 to inbox, and returns a zero-content wakeup.",
                json!({
                    "role": { "type": "string", "enum": ["design-lead", "lead", "specialist", "block-designer", "designer", "block-executor", "executor", "reviewer"] },
                    "agent_id": { "type": "string" },
                    "scope_id": { "type": "string" },
                    "specialty": { "type": "string" },
                    "block_type": { "type": "string" },
                    "message": { "type": "string" },
                    "confirm": { "type": "boolean", "default": false },
                    "project_rev": {},
                    "wave": {},
                    "required_tags": { "type": "array", "items": { "type": "string" } },
                    "required_ids": { "type": "array", "items": { "type": "string" } },
                    "enhance_tags": { "type": "array", "items": { "type": "string" } },
                    "excluded_tags": { "type": "array", "items": { "type": "string" } },
                    "artifact_refs": { "type": "array" },
                    "hard_bounds": { "type": "array" },
                    "claims": { "type": "array" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec!["role", "message"]
            ),
            tool(
                "coord_inbox",
                "Fetch coordination inbox items for the authenticated agent (or specified agent_id for admin).",
                json!({
                    "agent_id": { "type": "string" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec![]
            ),
            tool(
                "coord_receipt",
                "Submit a waterlife-receipt/v1 receipt to the loopback control plane.",
                json!({
                    "schema": { "type": "string", "default": "waterlife-receipt/v1" },
                    "status": { "type": "string", "enum": ["done_my_part", "needs_decision", "unverified_handoff"] },
                    "summary": { "type": "string" },
                    "artifact_ref": { "type": "string" },
                    "draft_ref": { "type": "string" },
                    "question": { "type": "object" },
                    "unverified_items": { "type": "array" },
                    "project_rev": {},
                    "card": { "type": "object" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec!["status", "summary"]
            ),
            tool(
                "coord_consult",
                "Open, route, reply to, or resolve a coordination consult thread on the loopback control plane.",
                json!({
                    "action": { "type": "string", "enum": ["open", "route", "reply", "resolve"] },
                    "thread_id": { "type": "string" },
                    "to": { "type": "string" },
                    "reply_action": { "type": "string", "enum": ["say", "pass"] },
                    "text": { "type": "string" },
                    "evidence": { "type": "string" },
                    "evidence_ref": { "type": "string" },
                    "decision": { "type": "string" },
                    "question": { "type": "object" },
                    "project_rev": {},
                    "draft_ref": { "type": "string" },
                    "card": { "type": "object" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec!["action"]
            ),
            tool(
                "coord_handoff",
                "Submit a waterlife-handoff/v1 handoff with relay integrity verification to the loopback control plane.",
                json!({
                    "to": { "type": "string" },
                    "recipient": { "type": "string" },
                    "handoff": { "type": "object" },
                    "letter": { "type": "string" },
                    "card": { "type": "object" },
                    "orig_claims": { "type": "array" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec![]
            ),
            tool(
                "coord_query",
                "Execute a safe read-only coordination query (settings_summary, run_status, doctor, doc_summary) on the loopback control plane.",
                json!({
                    "kind": { "type": "string", "enum": ["settings_summary", "run_status", "doctor", "doc_summary"] },
                    "args": { "type": "object" },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec!["kind"]
            ),
            tool(
                "agent_dispatch_batch",
                "Dispatch multiple sub-agent roles in one wave and optionally spawn concurrent worker jobs via the built-in dispatcher.",
                json!({
                    "run_id": { "type": "string" },
                    "wave": {},
                    "project_rev": {},
                    "confirm": { "type": "boolean", "default": false },
                    "spawn": { "type": "boolean" },
                    "items": { "type": "array", "items": { "type": "object" } },
                    "control_plane_url": { "type": "string" },
                    "token": { "type": "string" }
                }),
                vec!["items"]
            )
        ]
    })
}

pub(crate) fn blend_enum() -> Value {
    serde_json::to_value(BlendMode::ALL).unwrap_or_else(|_| json!([]))
}

pub(crate) fn mask_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "shape": { "type": "string", "enum": ["rect", "ellipse", "path"] },
            "x": { "type": "number" },
            "y": { "type": "number" },
            "w": { "type": "number", "exclusiveMinimum": 0 },
            "h": { "type": "number", "exclusiveMinimum": 0 },
            "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 }, "minItems": 3, "maxItems": 4096 },
            "feather": { "type": "number", "minimum": 0, "default": 0 },
            "invert": { "type": "boolean", "default": false },
            "opacity": { "type": "number", "minimum": 0, "maximum": 1, "default": 1 }
        },
        "required": ["shape"]
    })
}

pub(crate) fn tool(name: &str, description: &str, properties: Value, required: Vec<&str>) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        }
    })
}
