use super::*;
use ude_service::EngineService;
use std::sync::atomic::Ordering;
use crate::catalog::tool_in_toolset;
use ude_service::session::JobQueue;

fn engine_service() -> EngineService {
    EngineService::new()
}

    fn request(id: u64, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
    }

    fn temp_workspace(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "ude-mcp-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn call_json(session: &mut EngineService, id: u64, name: &str, args: Value) -> Value {
        let response = handle_message(
            session,
            request(id, "tools/call", json!({ "name": name, "arguments": args })),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], false, "{response}");
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        serde_json::from_str(text).expect("json")
    }

    #[test]
    fn initialize_and_discovery_report_protocol_versions() {
        let mut session = EngineService::new();
        let response = handle_message(
            &mut session,
            request(1, "initialize", json!({ "protocolVersion": "2025-06-18" })),
        )
        .expect("response");
        assert_eq!(response["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(response["result"]["serverInfo"]["name"], "ude");

        let discover =
            handle_message(&mut session, request(2, "server/discover", json!({}))).expect("response");
        let versions = discover["result"]["supportedVersions"]
            .as_array()
            .expect("supported versions");
        assert!(versions.iter().any(|value| value == "2026-07-28"));
        assert_eq!(discover["result"]["resultType"], "complete");

        let modern = handle_message(
            &mut session,
            request(
                3,
                "tools/list",
                json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } }),
            ),
        )
        .expect("response");
        assert_eq!(modern["result"]["resultType"], "complete");
        assert_eq!(modern["result"]["ttlMs"], 0);
        assert_eq!(modern["result"]["cacheScope"], "private");
    }

    #[test]
    fn image_add_rejects_missing_source_file() {
        let workspace = temp_workspace("image-missing");
        let mut session = EngineService::with_workspace(workspace.clone());
        let error = crate::tools::layer::tool_image_add(
            &mut session,
            &json!({ "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "src": "missing.png" }),
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(message.contains("missing.png"), "{message}");
        assert!(message.contains("does not exist"), "{message}");
        let _ = std::fs::remove_dir_all(workspace);
    }

    #[test]
    fn lists_m2_tools() {
        let mut session = EngineService::new();
        let response =
            handle_message(&mut session, request(2, "tools/list", json!({}))).expect("response");
        let tools = response["result"]["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 132);
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"doc_create"));
        assert!(names.contains(&"layer_add"));
        assert!(names.contains(&"ellipse_add"));
        assert!(names.contains(&"particle_add"));
        assert!(names.contains(&"path_add"));
        assert!(names.contains(&"image_add"));
        assert!(names.contains(&"text_add"));
        assert!(names.contains(&"text_split"));
        assert!(names.contains(&"text_reflow"));
        assert!(names.contains(&"effect_add"));
        assert!(names.contains(&"filter_add"));
        assert!(names.contains(&"mask_set"));
        assert!(names.contains(&"transform_set"));
        assert!(names.contains(&"undo"));
        assert!(names.contains(&"redo"));
        assert!(names.contains(&"job_status"));
        assert!(names.contains(&"layer_update"));
        assert!(names.contains(&"effect_update"));
        assert!(names.contains(&"filter_update"));
        assert!(names.contains(&"render_preview"));
        assert!(names.contains(&"render_export"));
    }

    #[test]
    fn design_plan_applies_atomically_and_qa_passes() {
        let workspace = temp_workspace("design-plan");
        std::fs::create_dir_all(workspace.join("assets")).unwrap();
        std::fs::write(workspace.join("assets/test.png"), b"placeholder").unwrap();
        let mut session = EngineService::with_workspace(&workspace);
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 30,
            "fps": "30/1",
            "background": "#080A0D",
            "shots": [{
                "id": "intro",
                "start_frame": 0,
                "end_frame": 30,
                "background": "#101216",
                "elements": [
                    { "id": "title", "kind": "text", "x": 20, "y": 20, "w": 280, "h": 50,
                      "text": "UNITY", "size": 24, "color": "#F2EFE6" },
                    { "id": "card", "kind": "rect", "x": 20, "y": 90, "w": 120, "h": 80,
                      "fill": "#D7FF3F" },
                    { "id": "still", "kind": "image", "x": 160, "y": 90, "w": 120, "h": 80,
                      "src": "assets/test.png" }
                ]
            }]
        });

        let planned = call_json(&mut session, 10, "design_plan", json!({ "plan": plan }));
        assert_eq!(planned["summary"]["layerCount"], 4);
        assert!(planned["warnings"].as_array().is_some());

        let applied = call_json(&mut session, 11, "design_apply", json!({ "plan": plan }));
        assert!(applied["revision"].as_u64().unwrap_or(0) >= 1);
        assert_eq!(applied["summary"]["layerCount"], 4);

        let summary = call_json(&mut session, 12, "design_summary", json!({}));
        assert_eq!(summary["summary"]["width"], 320);
        let qa = call_json(&mut session, 13, "design_qa", json!({}));
        assert_eq!(qa["ok"], true);

        let revised = call_json(
            &mut session,
            15,
            "shot_compose",
            json!({
                "shot": {
                    "id": "intro",
                    "start_frame": 0,
                    "end_frame": 30,
                    "background": "#101216",
                    "elements": [
                        { "id": "revised", "kind": "rect", "x": 20, "y": 20,
                          "w": 180, "h": 100, "fill": "#D7FF3F" }
                    ]
                }
            }),
        );
        assert_eq!(revised["shot"], "intro");
        assert_eq!(revised["summary"]["layerCount"], 2);
    }

    #[test]
    fn stores_a_keyed_path_mask() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            140,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            141,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        call_json(
            &mut session,
            142,
            "layer_add",
            json!({ "id": "field", "x": 0, "y": 0, "w": 320, "h": 200, "fill": "#FFFFFF" }),
        );
        let masked = call_json(
            &mut session,
            143,
            "mask_set",
            json!({
                "layer_id": "field", "frame": 0,
                "mask": { "shape": "path", "points": [[10.0, 10.0], [100.0, 20.0], [50.0, 80.0]] }
            }),
        );
        assert_eq!(masked["layer"]["mask_keys"][0]["frame"], 0);
    }

    #[test]
    fn updates_particle_and_path_parameters() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            120,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            121,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        call_json(
            &mut session,
            122,
            "particle_add",
            json!({
                "id": "field", "x": 0, "y": 0, "w": 320, "h": 200, "count": 100, "seed": 1
            }),
        );
        let updated = call_json(
            &mut session,
            123,
            "layer_update",
            json!({
                "layer_id": "field",
                "particle": { "count": 500, "seed": 9, "size_max": 2.0, "speed_y": -0.05 }
            }),
        );
        assert_eq!(updated["layer"]["particle"]["count"], 500);
        assert_eq!(updated["layer"]["particle"]["seed"], 9);

        call_json(
            &mut session,
            124,
            "path_add",
            json!({
                "id": "line", "x": 0, "y": 0, "w": 320, "h": 200,
                "points": [[0.1, 0.8], [0.5, 0.2], [0.9, 0.8]], "stroke": "#FFFFFF", "width": 2
            }),
        );
        let updated = call_json(
            &mut session,
            125,
            "layer_update",
            json!({
                "layer_id": "line",
                "path": { "points": [[0.2, 0.7], [0.5, 0.3], [0.8, 0.7]], "width": 6.0, "progress": 0.5 }
            }),
        );
        assert_eq!(updated["layer"]["path"]["width"], 6.0);
        assert_eq!(updated["layer"]["path"]["progress"], 0.5);
    }

    #[test]
    fn adds_path_and_keys_progress() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            110,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            1101,
            "timeline_set_duration",
            json!({ "frames": 60, "fps": "30/1" }),
        );
        let path = call_json(
            &mut session,
            111,
            "path_add",
            json!({
                "id": "line", "x": 0, "y": 0, "w": 320, "h": 200,
                "points": [[0.1, 0.8], [0.3, 0.2], [0.6, 0.6], [0.9, 0.3]],
                "stroke": "#FFFFFF", "width": 4
            }),
        );
        assert_eq!(path["layer"]["kind"], "path");
        call_json(
            &mut session,
            112,
            "keyframe_set",
            json!({
                "layer_id": "line", "property": "path_progress", "frame": 0, "value": 0
            }),
        );
        call_json(
            &mut session,
            113,
            "keyframe_set",
            json!({
                "layer_id": "line", "property": "path_progress", "frame": 30, "value": 1
            }),
        );
        let doc = call_json(&mut session, 114, "doc_get", json!({}));
        assert_eq!(doc["document"]["composition"]["layers"][0]["kind"], "path");
    }

    #[test]
    fn reflows_a_text_group() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            130,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            131,
            "text_add",
            json!({
                "id": "line", "x": 20, "y": 40, "w": 280, "h": 80,
                "text": "AB", "size": 60, "font": "Arial", "color": "#FFFFFF"
            }),
        );
        let split = call_json(
            &mut session,
            132,
            "text_split",
            json!({
                "layer_id": "line", "mode": "chars", "group": true
            }),
        );
        assert_eq!(split["count"], 2);
        let group_id = split["group"]["id"].as_str().unwrap();
        let reflow = call_json(
            &mut session,
            133,
            "text_reflow",
            json!({
                "group_id": group_id, "advance": 40.0
            }),
        );
        assert_eq!(reflow["count"], 2);
    }

    #[test]
    fn splits_text_into_glyph_layers() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            100,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            101,
            "text_add",
            json!({
                "id": "line", "x": 20, "y": 40, "w": 280, "h": 80,
                "text": "AB", "size": 60, "font": "Arial", "color": "#FFFFFF"
            }),
        );
        let split = call_json(
            &mut session,
            102,
            "text_split",
            json!({
                "layer_id": "line", "mode": "chars", "group": false
            }),
        );
        assert_eq!(split["count"], 2);
        assert_eq!(split["children"][0], "line-g0");
        let doc = call_json(&mut session, 103, "doc_get", json!({}));
        assert_eq!(
            doc["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn creates_and_reads_udep_project() {
        let workspace = temp_workspace("udep-mcp");
        std::fs::create_dir_all(workspace.join("proj/assets/images")).unwrap();
        std::fs::write(
            workspace.join("proj/assets/images/plate.png"),
            b"placeholder",
        )
        .unwrap();
        let mut session = EngineService::with_workspace(&workspace);
        let plan = json!({
            "name": "UDEP test",
            "width": 320,
            "height": 200,
            "frames": 60,
            "shots": [
                { "id": "intro", "start_frame": 0, "end_frame": 30,
                  "elements": [{ "id": "a", "kind": "rect", "x": 10, "y": 10,
                                 "w": 100, "h": 50, "fill": "#D7FF3F" }] },
                { "id": "body", "start_frame": 30, "end_frame": 60,
                  "elements": [{ "id": "b", "kind": "text", "x": 10, "y": 60,
                                 "w": 200, "h": 40, "text": "BODY", "size": 20,
                                 "color": "#FFFFFF" }] }
            ]
        });

        let created = call_json(
            &mut session,
            20,
            "project_create",
            json!({ "path": "proj/design.udep", "plan": plan }),
        );
        assert_eq!(created["shots"].as_array().unwrap().len(), 2);
        assert_eq!(created["assetCount"], 1);

        let opened = call_json(
            &mut session,
            21,
            "project_open",
            json!({ "path": "proj/design.udep" }),
        );
        assert_eq!(opened["meta"]["name"], "UDEP test");

        let index = call_json(
            &mut session,
            22,
            "project_index",
            json!({ "path": "proj/design.udep" }),
        );
        assert_eq!(index["shots"][1]["id"], "body");

        let shot = call_json(
            &mut session,
            23,
            "project_shot",
            json!({ "path": "proj/design.udep", "shot_id": "body" }),
        );
        assert_eq!(shot["shot"]["elements"][0]["text"], "BODY");

        let patched = call_json(
            &mut session,
            24,
            "project_shot_patch",
            json!({
                "path": "proj/design.udep",
                "shot_id": "body",
                "shot": {
                    "id": "body",
                    "start_frame": 30,
                    "end_frame": 60,
                    "elements": [{ "id": "b", "kind": "text", "x": 10, "y": 60,
                                   "w": 200, "h": 40, "text": "PATCHED", "size": 20,
                                   "color": "#FFFFFF" }]
                }
            }),
        );
        assert_eq!(patched["generation"], 2);
        let reopened = call_json(
            &mut session,
            25,
            "project_shot",
            json!({ "path": "proj/design.udep", "shot_id": "body" }),
        );
        assert_eq!(reopened["shot"]["elements"][0]["text"], "PATCHED");

        let asset_id = created["assets"][0]["asset_id"]
            .as_str()
            .unwrap()
            .to_string();
        std::fs::rename(
            workspace.join("proj/assets/images/plate.png"),
            workspace.join("proj/assets/images/plate2.png"),
        )
        .unwrap();
        let relinked = call_json(
            &mut session,
            26,
            "project_assets_relink",
            json!({
                "path": "proj/design.udep",
                "asset_id": asset_id,
                "new_path": "assets/images/plate2.png"
            }),
        );
        assert_eq!(relinked["asset"]["stored_path"], "assets/images/plate2.png");

        let committed = call_json(
            &mut session,
            27,
            "project_commit",
            json!({ "path": "proj/design.udep" }),
        );
        assert!(committed["generation"].as_u64().unwrap_or(0) >= 4);

        let exported = call_json(
            &mut session,
            28,
            "project_export_json",
            json!({ "path": "proj/design.udep", "json_path": "proj/export/plan.json" }),
        );
        assert_eq!(exported["shots"], 2);
        assert!(workspace.join("proj/export/plan.json").is_file());

        let imported = call_json(
            &mut session,
            29,
            "project_import_json",
            json!({ "path": "proj/imported.udep", "json_path": "proj/export/plan.json" }),
        );
        assert_eq!(imported["shots"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn saves_document_snapshot_and_checkouts_exactly() {
        let workspace = temp_workspace("udep-save");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            30,
            "doc_create",
            json!({ "width": 320, "height": 200, "background": "#080A0D" }),
        );
        call_json(
            &mut session,
            31,
            "layer_add",
            json!({ "id": "box", "x": 10, "y": 10, "w": 100, "h": 50, "fill": "#D7FF3F" }),
        );
        call_json(
            &mut session,
            32,
            "effect_add",
            json!({ "layer_id": "box", "type": "dropShadow" }),
        );
        let saved = call_json(
            &mut session,
            33,
            "project_save",
            json!({ "path": "proj/snapshot.udep" }),
        );
        assert_eq!(saved["shots"].as_array().unwrap().len(), 1);

        let checked_out = call_json(
            &mut session,
            34,
            "project_checkout",
            json!({ "path": "proj/snapshot.udep" }),
        );
        assert_eq!(checked_out["fromSnapshot"], true);
        let document = session.doc().expect("document");
        assert_eq!(document.layers()[0].effects.len(), 1);
    }

    #[test]
    fn design_plan_rejects_unmarked_asset_reuse() {
        let mut session = EngineService::new();
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 10,
            "shots": [{
                "id": "s",
                "start_frame": 0,
                "end_frame": 10,
                "elements": [
                    { "id": "a", "kind": "image", "x": 0, "y": 0, "w": 100, "h": 100,
                      "src": "assets/same.png" },
                    { "id": "b", "kind": "image", "x": 100, "y": 0, "w": 100, "h": 100,
                      "src": "assets/same.png" }
                ]
            }]
        });
        let response = handle_message(
            &mut session,
            request(
                14,
                "tools/call",
                json!({ "name": "design_plan", "arguments": { "plan": plan } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], true);
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("asset_reuse"), "{text}");
    }

    #[test]
    fn design_plan_rejects_absolute_asset_path() {
        let workspace = temp_workspace("design-absolute");
        let mut session = EngineService::with_workspace(&workspace);
        let plan = json!({
            "width": 320,
            "height": 200,
            "frames": 10,
            "shots": [{
                "id": "s",
                "start_frame": 0,
                "end_frame": 10,
                "elements": [
                    { "id": "a", "kind": "image", "x": 0, "y": 0, "w": 100, "h": 100,
                      "src": "/tmp/outside.png" }
                ]
            }]
        });
        let response = handle_message(
            &mut session,
            request(
                16,
                "tools/call",
                json!({ "name": "design_plan", "arguments": { "plan": plan } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], true);
        let text = response["result"]["content"][0]["text"]
            .as_str()
            .expect("text");
        assert!(text.contains("asset_path_not_relative"), "{text}");
    }

    #[test]
    fn creates_document_and_adds_layer() {
        let mut session = EngineService::new();
        let create = handle_message(
            &mut session,
            request(
                3,
                "tools/call",
                json!({
                    "name": "doc_create",
                    "arguments": { "width": 320, "height": 200, "background": "#F2F2EC" }
                }),
            ),
        )
        .expect("create response");
        assert_eq!(create["result"]["isError"], false);

        let add = handle_message(
            &mut session,
            request(
                4,
                "tools/call",
                json!({
                    "name": "layer_add",
                    "arguments": { "id": "bar", "x": 20, "y": 20, "w": 120, "h": 40, "fill": "#20241C" }
                }),
            ),
        )
        .expect("add response");
        assert_eq!(add["result"]["isError"], false);

        let ellipse = handle_message(
            &mut session,
            request(
                6,
                "tools/call",
                json!({
                    "name": "ellipse_add",
                    "arguments": {
                        "id": "dot", "x": 180, "y": 40, "w": 60, "h": 60,
                        "fill": "#B45A3C", "opacity": 0.5, "blend": "multiply"
                    }
                }),
            ),
        )
        .expect("ellipse response");
        assert_eq!(ellipse["result"]["isError"], false);

        let particles = handle_message(
            &mut session,
            request(
                61,
                "tools/call",
                json!({
                    "name": "particle_add",
                    "arguments": {
                        "id": "field", "x": 0, "y": 0, "w": 320, "h": 200,
                        "count": 20000, "seed": 7, "colors": ["#BFE8FF", "#FFD59A"]
                    }
                }),
            ),
        )
        .expect("particle response");
        assert_eq!(particles["result"]["isError"], false);
        let particles_text = particles["result"]["content"][0]["text"]
            .as_str()
            .expect("particle text");
        let particles_json: Value = serde_json::from_str(particles_text).expect("particle json");
        assert_eq!(particles_json["layer"]["kind"], "particle");
        assert_eq!(particles_json["layer"]["particle"]["count"], 20000);

        let text_layer = handle_message(
            &mut session,
            request(
                7,
                "tools/call",
                json!({
                    "name": "text_add",
                    "arguments": {
                        "id": "title", "x": 20, "y": 120, "w": 280, "h": 60,
                        "text": "UDE M2", "size": 24, "font": "Arial",
                        "color": "#20241C", "weight": 600, "align": "center"
                    }
                }),
            ),
        )
        .expect("text response");
        assert_eq!(text_layer["result"]["isError"], false);

        let effect_layer = handle_message(
            &mut session,
            request(
                8,
                "tools/call",
                json!({
                    "name": "effect_add",
                    "arguments": {
                        "layer_id": "bar", "type": "dropShadow",
                        "color": "#000000", "opacity": 0.4, "distance": 6, "size": 8
                    }
                }),
            ),
        )
        .expect("effect response");
        assert_eq!(effect_layer["result"]["isError"], false);

        let gradient = handle_message(
            &mut session,
            request(
                10,
                "tools/call",
                json!({
                    "name": "effect_add",
                    "arguments": {
                        "layer_id": "title", "type": "gradientOverlay",
                        "opacity": 0.4,
                        "gradient": { "angle": 45, "stops": ["#B45A3C", "#20241C"] }
                    }
                }),
            ),
        )
        .expect("gradient effect response");
        assert_eq!(gradient["result"]["isError"], false);

        let mask = handle_message(
            &mut session,
            request(
                11,
                "tools/call",
                json!({
                    "name": "mask_set",
                    "arguments": {
                        "layer_id": "bar",
                        "mask": {
                            "shape": "rect", "x": 20, "y": 20, "w": 60, "h": 40,
                            "feather": 4, "invert": false, "opacity": 0.8
                        }
                    }
                }),
            ),
        )
        .expect("mask response");
        assert_eq!(mask["result"]["isError"], false);

        let transform = handle_message(
            &mut session,
            request(
                12,
                "tools/call",
                json!({
                    "name": "transform_set",
                    "arguments": {
                        "layer_id": "dot",
                        "scale_x": 1.2, "scale_y": 0.8,
                        "rotation": 15, "anchor_x": 0.5, "anchor_y": 0.5
                    }
                }),
            ),
        )
        .expect("transform response");
        assert_eq!(transform["result"]["isError"], false, "{transform}");

        let filter = handle_message(
            &mut session,
            request(
                9,
                "tools/call",
                json!({
                    "name": "filter_add",
                    "arguments": { "type": "posterize", "levels": 6 }
                }),
            ),
        )
        .expect("filter response");
        assert_eq!(filter["result"]["isError"], false);

        let get = handle_message(
            &mut session,
            request(
                5,
                "tools/call",
                json!({ "name": "doc_get", "arguments": {} }),
            ),
        )
        .expect("get response");
        let text = get["result"]["content"][0]["text"].as_str().expect("text");
        let value: Value = serde_json::from_str(text).expect("json");
        assert_eq!(
            value["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["kind"],
            "ellipse"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["blend"],
            "multiply"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][2]["kind"],
            "particle"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][3]["kind"],
            "text"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][0]["effects"][0]["effect"]["type"],
            "dropShadow"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][0]["mask"]["shape"],
            "rect"
        );
        assert_eq!(
            value["document"]["composition"]["layers"][1]["transform"]["rotation"],
            15.0
        );
        assert_eq!(
            value["document"]["composition"]["filters"][0]["filter"]["type"],
            "posterize"
        );
    }

    #[test]
    fn updates_layers_effects_and_filters_in_place() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 40, "h": 30, "fill": "#C83232" }),
        );
        let with_effect = call_json(
            &mut session,
            3,
            "effect_add",
            json!({ "layer_id": "a", "type": "dropShadow", "color": "#000000", "opacity": 0.5, "distance": 4, "size": 3 }),
        );
        let effect_id = with_effect["layer"]["effects"][0]["id"]
            .as_str()
            .expect("effect id")
            .to_string();
        let updated = call_json(
            &mut session,
            4,
            "effect_update",
            json!({
                "layer_id": "a",
                "effect_id": effect_id,
                "patch": { "opacity": 0.2, "distance": 2 }
            }),
        );
        assert_eq!(updated["effect"]["id"], effect_id);
        let patched_opacity = updated["effect"]["effect"]["opacity"]
            .as_f64()
            .expect("opacity");
        assert!((patched_opacity - 0.2).abs() < 1e-6);
        assert_eq!(updated["effectCount"], 1);

        call_json(
            &mut session,
            5,
            "effect_remove",
            json!({ "layer_id": "a", "effect_id": effect_id }),
        );
        let after_remove = call_json(&mut session, 6, "doc_get", json!({}));
        assert_eq!(
            after_remove["document"]["composition"]["layers"][0]["effects"]
                .as_array()
                .unwrap()
                .len(),
            0
        );

        let updated_layer = call_json(
            &mut session,
            7,
            "layer_update",
            json!({
                "layer_id": "a", "fill": "#3264C8", "opacity": 0.5, "visible": false,
                "x": 12, "y": 14, "w": 50, "h": 36
            }),
        );
        assert_eq!(updated_layer["layer"]["fill"], "#3264C8");
        assert_eq!(updated_layer["layer"]["opacity"], 0.5);
        assert_eq!(updated_layer["layer"]["visible"], false);

        let filter = call_json(
            &mut session,
            8,
            "filter_add",
            json!({ "type": "blur", "radius": 2 }),
        );
        let filter_id = filter["filters"][0]["id"]
            .as_str()
            .expect("filter id")
            .to_string();
        let filter_updated = call_json(
            &mut session,
            9,
            "filter_update",
            json!({ "filter_id": filter_id, "patch": { "radius": 5 } }),
        );
        assert_eq!(
            filter_updated["filter"]["filter"]["radius"]
                .as_f64()
                .expect("radius"),
            5.0
        );
        call_json(
            &mut session,
            10,
            "filter_remove",
            json!({ "filter_id": filter_id }),
        );

        call_json(
            &mut session,
            11,
            "layer_duplicate",
            json!({ "layer_id": "a" }),
        );
        call_json(
            &mut session,
            12,
            "layer_reorder",
            json!({ "layer_id": "a-copy", "index": 0 }),
        );
        let state = call_json(&mut session, 13, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        call_json(
            &mut session,
            14,
            "layer_delete",
            json!({ "layer_id": "a-copy" }),
        );
        let state = call_json(&mut session, 15, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn sets_duration_and_keyframes() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 0, "y": 0, "w": 10, "h": 10, "fill": "#000000" }),
        );
        let duration = call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 10, "fps": "24/1" }),
        );
        assert_eq!(duration["frames"], 10);
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 0 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 9, "value": 90, "easing": "easeInOut" }),
        );
        let list = call_json(&mut session, 6, "keyframe_list", json!({ "layer_id": "a" }));
        assert_eq!(list["frames"], 10);
        assert_eq!(
            list["tracks"][0]["keyframes"]["x"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        call_json(
            &mut session,
            7,
            "keyframe_remove",
            json!({ "layer_id": "a", "property": "x", "frame": 9 }),
        );
        call_json(
            &mut session,
            8,
            "layer_timing_set",
            json!({ "layer_id": "a", "start_frame": 2, "end_frame": 8 }),
        );
        let state = call_json(&mut session, 9, "doc_get", json!({}));
        assert_eq!(
            state["document"]["composition"]["layers"][0]["timing"]["start_frame"],
            2
        );
        call_json(
            &mut session,
            10,
            "audio_set",
            json!({ "src": "tone.wav", "volume": 0.5 }),
        );
        let with_audio = call_json(&mut session, 11, "doc_get", json!({}));
        assert_eq!(
            with_audio["document"]["composition"]["audio_tracks"][0]["volume"],
            0.5
        );
        call_json(&mut session, 12, "audio_clear", json!({}));
        let cleared = call_json(&mut session, 13, "doc_get", json!({}));
        assert!(
            cleared["document"]["composition"]["audio_tracks"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn undo_redo_autosave_and_recover() {
        let workspace = temp_workspace("history");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        let state = call_json(&mut session, 3, "doc_get", json!({}));
        assert_eq!(state["revision"], 1);
        assert_eq!(state["canUndo"], true);

        let undone = call_json(&mut session, 4, "undo", json!({}));
        assert_eq!(undone["layerCount"], 0);
        let redone = call_json(&mut session, 5, "redo", json!({}));
        assert_eq!(redone["layerCount"], 1);

        let autosave = workspace.join("cache").join("autosave.json");
        assert!(autosave.exists(), "autosave should be written after edits");

        let mut recovered = EngineService::with_workspace(&workspace);
        let recovered_state = call_json(&mut recovered, 6, "doc_recover", json!({}));
        assert_eq!(recovered_state["layerCount"], 1);

        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn job_queue_enforces_budget() {
        let queue = JobQueue::default();
        for i in 0..16 {
            queue.create("png", &format!("cache/job-{i}.png")).expect("within budget");
        }
        assert!(queue.create("png", "cache/overflow.png").is_err());
    }

    #[test]
    fn job_queue_exposes_state_and_cancellation() {
        let queue = JobQueue::default();
        let (id, cancelled, _children) = queue.create("png", "cache/job.png").expect("job");
        assert_eq!(queue.get(&id).unwrap()["state"], "queued");
        queue.update(&id, "running", 0.5, 10, None);
        assert_eq!(queue.get(&id).unwrap()["progress"], 0.5);
        let stopped = queue.cancel(&id).unwrap();
        assert_eq!(stopped["state"], "cancelled");
        assert!(cancelled.load(Ordering::SeqCst));
        assert_eq!(queue.list().len(), 1);
        assert!(queue.get("missing").is_none());
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_job_completes() {
        if std::env::var("FFMPEG_PATH").is_err() {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        }
        let workspace = temp_workspace("video");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 6, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 10 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 5, "value": 80 }),
        );
        let started = call_json(
            &mut session,
            6,
            "video_export",
            json!({ "format": "mp4", "scale": 0.5, "path": "cache/video.mp4" }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let mut state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 7, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        let path = workspace.join("cache").join("video.mp4");
        assert!(path.exists());
        let size = std::fs::metadata(path).unwrap().len();
        assert!(size > 0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_with_audio_and_frame_cache() {
        let Ok(ffmpeg) = std::env::var("FFMPEG_PATH") else {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        };
        let workspace = temp_workspace("video-audio");
        let audio = workspace.join("tone.wav");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.5",
                "-ar",
                "44100",
            ])
            .arg(&audio)
            .status()
            .expect("generate audio");
        assert!(status.success());
        let audio2 = workspace.join("tone2.wav");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=660:duration=0.5",
                "-ar",
                "44100",
            ])
            .arg(&audio2)
            .status()
            .expect("generate audio 2");
        assert!(status.success());

        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 80, "height": 60, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 6, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            4,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 0, "value": 10 }),
        );
        call_json(
            &mut session,
            5,
            "keyframe_set",
            json!({ "layer_id": "a", "property": "x", "frame": 5, "value": 50 }),
        );
        call_json(
            &mut session,
            6,
            "audio_set",
            json!({ "src": "tone.wav", "volume": 0.5 }),
        );
        call_json(
            &mut session,
            60,
            "audio_add",
            json!({ "id": "audio-2", "src": "tone2.wav", "offset_frames": 2, "volume": 0.3 }),
        );
        let audio_list = call_json(&mut session, 61, "audio_list", json!({}));
        assert_eq!(audio_list["audioTracks"].as_array().unwrap().len(), 2);
        let started = call_json(
            &mut session,
            7,
            "video_export",
            json!({
                "format": "mp4", "scale": 0.5, "workers": 2, "cache": true,
                "path": "cache/audio.mp4"
            }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let frames_dir = started["framesDir"]
            .as_str()
            .expect("frames dir")
            .to_string();
        let mut state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 8, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        assert!(workspace.join("cache").join("audio.mp4").exists());
        let cached = std::fs::read_dir(&frames_dir).unwrap().count();
        assert_eq!(cached, 6);

        let proxy = call_json(
            &mut session,
            62,
            "proxy_export",
            json!({ "format": "mp4", "scale": 0.25, "path": "cache/proxy.mp4" }),
        );
        let proxy_id = proxy["jobId"].as_str().expect("proxy id").to_string();
        let mut proxy_state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 63, "job_status", json!({ "id": proxy_id }));
            proxy_state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if proxy_state == "succeeded" || proxy_state == "failed" || proxy_state == "cancelled" {
                break;
            }
        }
        assert_eq!(proxy_state, "succeeded");
        assert!(workspace.join("cache").join("proxy.mp4").exists());
        assert!(workspace.join("cache").join("proxy.proxy.json").exists());
        let resumed = call_json(&mut session, 64, "job_resume", json!({ "id": id }));
        let inner = resumed["result"]["content"][0]["text"]
            .as_str()
            .expect("resume text");
        let resumed_report: Value = serde_json::from_str(inner).expect("resume json");
        assert_eq!(resumed_report["cache"], true);
        let resumed_id = resumed_report["jobId"]
            .as_str()
            .expect("resume job")
            .to_string();
        let mut resumed_state = String::new();
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 65, "job_status", json!({ "id": resumed_id }));
            resumed_state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if resumed_state == "succeeded"
                || resumed_state == "failed"
                || resumed_state == "cancelled"
            {
                break;
            }
        }
        assert_eq!(resumed_state, "succeeded");
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_export_webm_and_gif() {
        if std::env::var("FFMPEG_PATH").is_err() {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        }
        let workspace = temp_workspace("video-codecs");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 64, "height": 48, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#C83232" }),
        );
        call_json(
            &mut session,
            3,
            "timeline_set_duration",
            json!({ "frames": 2, "fps": "12/1" }),
        );
        for (index, format) in ["webm", "gif"].iter().enumerate() {
            let started = call_json(
                &mut session,
                4 + index as u64,
                "video_export",
                json!({
                    "format": format, "workers": 1, "cache": false,
                    "path": format!("cache/codec.{format}")
                }),
            );
            let id = started["jobId"].as_str().expect("job id").to_string();
            let mut state = String::new();
            for _ in 0..200 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let status = call_json(
                    &mut session,
                    10 + index as u64,
                    "job_status",
                    json!({ "id": id }),
                );
                state = status["job"]["state"].as_str().unwrap_or("").to_string();
                if state == "succeeded" || state == "failed" || state == "cancelled" {
                    break;
                }
            }
            assert_eq!(state, "succeeded", "{format} failed: {state}");
            assert!(
                workspace
                    .join("cache")
                    .join(format!("codec.{format}"))
                    .exists()
            );
        }
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn group_and_precomp_render() {
        let workspace = temp_workspace("group-precomp");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        for (id, x) in [("a", 10), ("b", 40)] {
            call_json(
                &mut session,
                2,
                "layer_add",
                json!({ "id": id, "x": x, "y": 20, "w": 30, "h": 30, "fill": "#3366CC" }),
            );
        }
        call_json(
            &mut session,
            3,
            "group_add",
            json!({ "id": "g", "name": "group", "layer_ids": ["a", "b"] }),
        );
        call_json(
            &mut session,
            4,
            "effect_add",
            json!({ "layer_id": "g", "type": "dropShadow", "opacity": 0.4 }),
        );
        call_json(
            &mut session,
            5,
            "layer_update",
            json!({ "layer_id": "g", "transform": { "scale_x": 1.2, "scale_y": 1.2 } }),
        );
        let group_render = call_json(
            &mut session,
            6,
            "render_preview",
            json!({ "path": "cache/group.png" }),
        );
        assert!(group_render["bytes"].as_u64().unwrap() > 0);

        call_json(&mut session, 7, "precomp_add", json!({ "group_id": "g" }));
        let listed = call_json(&mut session, 8, "precomp_list", json!({}));
        assert_eq!(listed["precomps"].as_array().unwrap().len(), 1);
        let precomp_render = call_json(
            &mut session,
            9,
            "render_preview",
            json!({ "path": "cache/precomp.png" }),
        );
        assert!(precomp_render["bytes"].as_u64().unwrap() > 0);
        assert!(workspace.join("cache").join("precomp.png").exists());

        let ungrouped = call_json(
            &mut session,
            10,
            "precomp_ungroup",
            json!({ "layer_id": "g" }),
        );
        assert_eq!(ungrouped["moved"].as_u64().unwrap(), 2);
        let listed_again = call_json(&mut session, 11, "precomp_list", json!({}));
        assert!(listed_again["precomps"].as_array().unwrap().is_empty());
        let group_again = call_json(
            &mut session,
            12,
            "render_preview",
            json!({ "path": "cache/group-again.png" }),
        );
        assert!(group_again["bytes"].as_u64().unwrap() > 0);

        let snapshot = workspace.join("cache").join("snapshot.json");
        std::fs::write(
            &snapshot,
            serde_json::to_string(session.require_doc().unwrap()).unwrap(),
        )
        .unwrap();
        let worker_out = workspace.join("cache").join("worker.png");
        ude_service::render_frame_file(&snapshot, &worker_out, 0, 1.0, &workspace).unwrap();
        assert!(worker_out.exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU and FFMPEG_PATH"]
    fn video_asset_frame_decoding() {
        let Ok(ffmpeg) = std::env::var("FFMPEG_PATH") else {
            eprintln!("skip: FFMPEG_PATH is not set");
            return;
        };
        let workspace = temp_workspace("video-asset");
        let source = workspace.join("clip.mp4");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=64x48:d=1",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source)
            .status()
            .expect("generate video");
        assert!(status.success());

        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "timeline_set_duration",
            json!({ "frames": 10, "fps": "12/1" }),
        );
        call_json(
            &mut session,
            3,
            "video_add",
            json!({
                "id": "clip", "x": 10, "y": 10, "w": 80, "h": 80,
                "src": "clip.mp4", "fps": "12/1"
            }),
        );
        let rendered = call_json(
            &mut session,
            4,
            "render_preview",
            json!({ "frame": 3, "path": "cache/video-frame.png" }),
        );
        assert!(rendered["bytes"].as_u64().unwrap() > 0);
        assert!(workspace.join("cache").join("video-frame.png").exists());
        assert!(
            std::fs::read_dir(workspace.join("cache").join("video_frames"))
                .unwrap()
                .count()
                > 0
        );
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn async_export_job_completes() {
        let workspace = temp_workspace("job");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 120, "height": 80, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "a", "x": 10, "y": 10, "w": 40, "h": 30, "fill": "#C83232" }),
        );
        let started = call_json(
            &mut session,
            3,
            "render_export",
            json!({ "format": "png", "async": true, "path": "cache/async.png" }),
        );
        let id = started["jobId"].as_str().expect("job id").to_string();
        let mut state = String::new();
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let status = call_json(&mut session, 4, "job_status", json!({ "id": id }));
            state = status["job"]["state"].as_str().unwrap_or("").to_string();
            if state == "succeeded" || state == "failed" || state == "cancelled" {
                break;
            }
        }
        assert_eq!(state, "succeeded");
        assert!(workspace.join("cache").join("async.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn toolset_membership_is_partitioned() {
        let all = schemas::all_tools();
        let tools = all["tools"].as_array().expect("tools");
        let count = |set: &str| {
            tools
                .iter()
                .filter(|tool| {
                    tool["name"]
                        .as_str()
                        .is_some_and(|name| tool_in_toolset(name, set))
                })
                .count()
        };
        assert_eq!(count("all"), tools.len());
        assert!(count("design") > count("session"));
        assert!(count("project") > 0);
        assert!(count("audio") > 0);
        assert!(count("output") > 0);
        assert_eq!(count("scene3d"), 6);
        assert!(tool_in_toolset("layer_add", "design"));
        assert!(!tool_in_toolset("layer_add", "project"));
        assert!(tool_in_toolset("project_create", "project"));
        assert!(!tool_in_toolset("project_create", "design"));
        assert!(tool_in_toolset("engine_batch", "design"));
        assert!(tool_in_toolset("engine_batch", "session"));
        assert!(tool_in_toolset("material_preview", "scene3d"));
        assert!(tool_in_toolset("material_layer_add", "scene3d"));
        assert!(tool_in_toolset("material_layer_add", "design"));
        assert!(tool_in_toolset("trace_soft_edges", "design"));
    }

    #[test]
    fn write_gate_blocks_new_scene_and_path_tools() {
        let mut session = EngineService::new();
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#111" }),
        );
        session.set_plan_lock(true);
        for (index, name) in ["text_on_path", "scene3d_add", "scene3d_layer_add", "scene3d_vulkan_add", "material_layer_add"]
            .into_iter()
            .enumerate()
        {
            let response = handle_message(
                &mut session,
                request(index as u64 + 2, "tools/call", json!({ "name": name, "arguments": {} })),
            )
            .expect("response");
            assert_eq!(response["result"]["isError"], true, "{name}: {response}");
        }
    }

    #[test]
    fn subagent_role_blocks_new_scene_and_path_tools() {
        let mut session = EngineService::new();
        session.set_actor_role("subagent".to_string());
        for (index, name) in ["text_on_path", "scene3d_add", "scene3d_layer_add", "scene3d_vulkan_add", "material_layer_add"]
            .into_iter()
            .enumerate()
        {
            let response = handle_message(
                &mut session,
                request(index as u64 + 1, "tools/call", json!({ "name": name, "arguments": {} })),
            )
            .expect("response");
            assert_eq!(response["result"]["isError"], true, "{name}: {response}");
        }
    }

    #[test]
    fn text_on_path_expands_to_rotated_glyphs() {
        let workspace = temp_workspace("text-path");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 400, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            2,
            "text_add",
            json!({ "id": "label", "x": 20, "y": 20, "w": 300, "h": 50, "text": "ON PATH", "size": 30, "color": "#FFFFFF", "font": "Arial" }),
        );
        call_json(
            &mut session,
            3,
            "path_add",
            json!({ "id": "arc", "x": 20, "y": 100, "w": 360, "h": 80, "points": [[0.0,0.5]], "curves": [[0.2,0.0,0.8,0.0,1.0,0.5]], "stroke": "#FFFFFF", "width": 2 }),
        );
        let out = call_json(
            &mut session,
            4,
            "text_on_path",
            json!({ "layer_id": "label", "path_id": "arc", "advance": 34.0, "group": true }),
        );
        assert_eq!(out["ok"], true);
        assert_eq!(out["count"], 6);
        let group = out["group"].as_object().expect("group");
        assert!(group["id"].as_str().unwrap().ends_with("-group"));
        assert_eq!(out["group"]["children"].as_array().map(Vec::len), Some(6));
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_split_preserves_rich_run_style() {
        let workspace = temp_workspace("split-runs");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 300, "height": 100, "background": "#FFFFFF" }),
        );
        call_json(
            &mut session,
            2,
            "text_add",
            json!({
                "id": "rich", "x": 10, "y": 10, "w": 280, "h": 60,
                "text": "AB", "size": 30, "color": "#111111", "font": "Arial",
                "runs": [{ "start": 0, "end": 1, "size": 44, "color": "#C83232", "italic": true }]
            }),
        );
        call_json(
            &mut session,
            3,
            "text_split",
            json!({ "layer_id": "rich", "mode": "chars", "group": false }),
        );
        let doc = call_json(&mut session, 4, "doc_get", json!({}));
        let glyphs = doc["document"]["composition"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|layer| {
                layer["id"]
                    .as_str()
                    .is_some_and(|id| id.ends_with('0') || id.ends_with('1'))
            })
            .filter(|layer| layer["text"].is_object())
            .collect::<Vec<_>>();
        assert_eq!(glyphs.len(), 2);
        let first = glyphs
            .iter()
            .find(|layer| layer["id"] == "rich-g0")
            .expect("glyph 0");
        assert_eq!(first["text"]["size"], 44.0);
        assert_eq!(first["text"]["color"], "#C83232");
        assert_eq!(first["text"]["italic"], true);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_preview_renders_isolated_scene() {
        let workspace = temp_workspace("scene3d");
        let mut session = EngineService::with_workspace(&workspace);
        let out = call_json(
            &mut session,
            1,
            "scene3d_preview",
            json!({
                "width": 320, "height": 180, "path": "cache/scene3d.png",
                "scene": {
                    "camera": { "position": [3, 2, 4], "target": [0, 0.5, 0], "fov": 45 },
                    "objects": [
                        { "shape": "plane", "position": [0,0,0], "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.7,0], "rotation": [0,30,0], "size": [1.2,1.2,1.2], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["objects"], 2);
        assert!(workspace.join("cache/scene3d.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_layer_add_inserts_native_layer() {
        let workspace = temp_workspace("scene3d-layer");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 640, "height": 360 }),
        );
        let out = call_json(
            &mut session,
            2,
            "scene3d_layer_add",
            json!({
                "x": 0, "y": 0, "w": 640, "h": 360, "id": "native3d",
                "scene": {
                    "camera": {
                        "position": [3,2,4], "target": [0,0.5,0],
                        "keyframes": [
                            { "frame": 0, "position": [3,2,4], "target": [0,0.5,0] },
                            { "frame": 24, "position": [-3,2,4], "target": [0,0.5,0] }
                        ]
                    },
                    "objects": [
                        { "shape": "plane", "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.5,0], "size": [1,1,1], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["layer"]["kind"], "scene3d");
        assert_eq!(out["native"], true);
        assert_eq!(out["cameraKeyframes"], 2);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_add_inserts_image_snapshot_layer() {
        let workspace = temp_workspace("scene3d-add");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 640, "height": 360 }),
        );
        let out = call_json(
            &mut session,
            2,
            "scene3d_add",
            json!({
                "x": 40, "y": 40, "w": 400, "h": 220,
                "id": "hero3d", "name": "Hero 3D",
                "scene": {
                    "camera": { "position": [3,2,4], "target": [0,0.5,0] },
                    "objects": [
                        { "shape": "plane", "size": [4,0,4], "color": "#2E5A50" },
                        { "shape": "box", "position": [0,0.5,0], "size": [1,1,1], "color": "#D4AF37" }
                    ]
                }
            }),
        );
        assert_eq!(out["layer"]["kind"], "image");
        assert_eq!(out["layer"]["image"]["src"], "cache/scene3d-hero3d.png");
        assert!(workspace.join("cache/scene3d-hero3d.png").exists());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn scene3d_video_requires_opt_in_or_selected_scope() {
        let workspace = temp_workspace("scene3d-video");
        let mut session = EngineService::with_workspace(&workspace);
        let scene = json!({
            "camera": { "position": [3,2,4], "target": [0,0.5,0] },
            "render": { "mode": "raytrace", "context": "video", "scope": "full" },
            "objects": [
                { "shape": "plane", "size": [4,0,4] },
                { "shape": "box", "position": [0,0.5,0], "size": [1,1,1] }
            ]
        });
        let response = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({ "name": "scene3d_preview", "arguments": { "width": 160, "height": 100, "scene": scene } }),
            ),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"].as_bool(), Some(true));

        let selective = json!({
            "camera": { "position": [3,2,4], "target": [0,0.5,0] },
            "render": { "mode": "raytrace", "context": "video", "scope": "selected", "selected_objects": [1] },
            "objects": [
                { "shape": "plane", "size": [4,0,4] },
                { "shape": "box", "position": [0,0.5,0], "size": [1,1,1] }
            ]
        });
        let out = call_json(
            &mut session,
            2,
            "scene3d_preview",
            json!({ "width": 160, "height": 100, "path": "cache/selective.png", "scene": selective }),
        );
        assert_eq!(out["scope"], "selected");
        assert_eq!(out["selectedObjects"][0], 1);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_accepts_vertical() {
        let workspace = temp_workspace("vertical");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 300, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "text_add",
            json!({ "id": "v", "x": 20, "y": 20, "w": 120, "h": 260, "text": "山河入梦", "size": 48, "color": "#111111", "font": "Microsoft YaHei", "vertical": true }),
        );
        assert_eq!(added["layer"]["text"]["vertical"], true);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_accepts_rich_runs() {
        let workspace = temp_workspace("rich-text");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 300, "height": 100, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "text_add",
            json!({
                "id": "rich", "x": 10, "y": 10, "w": 280, "h": 60,
                "text": "BIG small", "size": 24, "color": "#111111", "font": "Arial",
                "runs": [
                    { "start": 0, "end": 3, "size": 40, "color": "#C83232", "weight": 700 },
                    { "start": 4, "end": 9, "size": 18, "color": "#1D3557" }
                ]
            }),
        );
        let runs = added["layer"]["text"]["runs"].as_array().expect("runs");
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0]["size"], 40.0);
        assert_eq!(runs[0]["color"], "#C83232");
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn text_add_rejects_unknown_font() {
        let workspace = temp_workspace("font");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 100, "background": "#FFFFFF" }),
        );
        let response = handle_message(
            &mut session,
            request(
                2,
                "tools/call",
                json!({
                    "name": "text_add",
                    "arguments": {
                        "x": 10, "y": 10, "w": 160, "h": 40,
                        "text": "test", "size": 20, "color": "#000000",
                        "font": "__ude_font_that_does_not_exist__"
                    }
                }),
            ),
        )
        .expect("response");
        assert_eq!(
            response["result"]["isError"].as_bool(),
            Some(true),
            "unknown font must fail"
        );
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn transform_set_accepts_skew_and_perspective() {
        let workspace = temp_workspace("transform");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 200, "background": "#000000" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "card", "x": 20, "y": 20, "w": 100, "h": 80, "fill": "#C83232" }),
        );
        let out = call_json(
            &mut session,
            3,
            "transform_set",
            json!({ "layer_id": "card", "skew_x": 20, "skew_y": -10, "perspective_x": 0.35, "perspective_y": 0.1 }),
        );
        assert_eq!(out["layer"]["transform"]["skew_x"], 20.0);
        assert_eq!(out["layer"]["transform"]["skew_y"], -10.0);
        assert!((out["layer"]["transform"]["perspective_x"].as_f64().unwrap() - 0.35).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn path_add_accepts_fill_only_shape() {
        let workspace = temp_workspace("fill-path");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 200, "background": "#000000" }),
        );
        let added = call_json(
            &mut session,
            2,
            "path_add",
            json!({
                "id": "tri", "x": 0, "y": 0, "w": 200, "h": 200,
                "points": [[0.5, 0.1], [0.9, 0.9], [0.1, 0.9]],
                "fill": "#C83232", "closed": true, "width": 0
            }),
        );
        assert_eq!(added["layer"]["path"]["fill"], "#C83232");
        assert_eq!(added["layer"]["path"]["width"], 0.0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn layer_corner_radius_add_and_update() {
        let workspace = temp_workspace("corner");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 200, "height": 120, "background": "#FFFFFF" }),
        );
        let added = call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "id": "card", "x": 10, "y": 10, "w": 80, "h": 50, "fill": "#C83232", "corner_radius": 18 }),
        );
        assert_eq!(added["layer"]["corner_radius"], 18.0);
        let updated = call_json(
            &mut session,
            3,
            "layer_update",
            json!({ "layer_id": "card", "corner_radius": 24 }),
        );
        assert_eq!(updated["layer"]["corner_radius"], 24.0);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn capabilities_lists_actual_filter_and_layer_surface() {
        let session = EngineService::new();
        let response = capabilities_result(&session);
        let text = response["content"][0]["text"]
            .as_str()
            .expect("capabilities text");
        let value: Value = serde_json::from_str(text).expect("capabilities json");
        assert!(
            value["filters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "glass")
        );
        assert!(
            value["layers"]["types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "particle")
        );
        assert!(
            value["layers"]["types"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "path")
        );
        assert!(
            value["layers"]["masks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "path")
        );
    }
    #[test]
    fn observation_channel_cache_selection_and_frame_resource() {
        let mut session = EngineService::with_workspace(temp_workspace("observation"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        call_json(
            &mut session,
            2,
            "layer_add",
            json!({ "x": 20, "y": 20, "w": 80, "h": 50, "fill": "#F00", "id": "A" }),
        );
        let first = call_json(
            &mut session,
            3,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-a.png" }),
        );
        let second = call_json(
            &mut session,
            4,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-b.png" }),
        );
        assert_eq!(first["cached"], false, "{first}");
        assert_eq!(second["cached"], true, "{second}");
        assert_eq!(first["frameId"], second["frameId"]);
        assert!(first["frameId"].as_str().unwrap().starts_with('f'));

        call_json(
            &mut session,
            5,
            "selection_set",
            json!({
                "kind": "layer",
                "ids": ["A"],
                "bounds": { "x": 20, "y": 20, "w": 80, "h": 50 }
            }),
        );
        let selection = read_resource_json(&mut session, "ude://selection");
        assert_eq!(selection["kind"], "layer");
        assert_eq!(selection["ids"][0], "A");

        let state = read_resource_json(&mut session, "ude://session");
        assert_eq!(state["dirty"], false, "{state}");
        assert_eq!(state["revision"], session.revision());
        assert!(state["cachedFrames"].as_array().unwrap().len() >= 1);

        let frame_uri = format!("ude://frame/{}", first["frameId"].as_str().unwrap());
        let frame = read_resource_value(&mut session, &frame_uri);
        assert!(frame["contents"][0]["blob"].as_str().unwrap().len() > 100);
        assert_eq!(frame["contents"][0]["mimeType"], "image/png");

        let roi_uri = format!(
            "ude://frame/{}?roi=selection&max=64",
            first["frameId"].as_str().unwrap()
        );
        let roi = read_resource_value(&mut session, &roi_uri);
        assert!(roi["contents"][0]["blob"].as_str().unwrap().len() > 50);

        let recording = read_resource_json(&mut session, "ude://recording");
        assert_eq!(recording["recording"], false, "{recording}");
        let diagnostics_revision = session.revision();
        let diagnostics = read_resource_value(
            &mut session,
            &format!("ude://diagnostics/{diagnostics_revision}"),
        );
        let qa: Value =
            serde_json::from_str(diagnostics["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert!(qa["qa"].is_object(), "{qa}");

        call_json(
            &mut session,
            6,
            "layer_update",
            json!({ "layer_id": "A", "x": 120 }),
        );
        let third = call_json(
            &mut session,
            7,
            "render_preview",
            json!({ "width": 320, "height": 180, "path": "cache/obs-c.png" }),
        );
        let diff_uri = format!(
            "ude://diff/{}/{}",
            first["frameId"].as_str().unwrap(),
            third["frameId"].as_str().unwrap()
        );
        let diff = read_resource_value(&mut session, &diff_uri);
        let diff_json: Value =
            serde_json::from_str(diff["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert!(
            diff_json["changedPixels"].as_u64().unwrap() > 0,
            "{diff_json}"
        );
        assert!(diff_json["bbox"].is_object(), "{diff_json}");
        assert!(diff["contents"][1]["blob"].as_str().unwrap().len() > 100);
    }

    #[test]
    fn tool_manifest_resource_describes_direct_mode() {
        let mut session = EngineService::new();
        let manifest = read_resource_json(&mut session, "ude://tool-manifest");
        assert_eq!(manifest["mode"], "pro");
        assert_eq!(manifest["modelDecisions"], false);
        assert_eq!(manifest["writePolicy"]["planLock"], false);
        assert_eq!(manifest["writePolicy"]["manifestRequired"], false);
        assert!(manifest["toolCount"].as_u64().unwrap_or(0) >= 100);
    }

    fn read_resource_value(session: &mut EngineService, uri: &str) -> Value {
        let response = handle_message(
            session,
            request(99, "resources/read", json!({ "uri": uri })),
        )
        .expect("resource response");
        response["result"].clone()
    }

    fn read_resource_json(session: &mut EngineService, uri: &str) -> Value {
        let result = read_resource_value(session, uri);
        let text = result["contents"][0]["text"]
            .as_str()
            .expect("resource text");
        serde_json::from_str(text).expect("resource json")
    }

    #[test]
    fn engine_apply_returns_batch_receipt() {
        let mut session = EngineService::with_workspace(temp_workspace("apply"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        let applied = call_json(
            &mut session,
            2,
            "engine_apply",
            json!({
                "operations": [
                    { "name": "layer_add", "arguments": { "x": 10, "y": 10, "w": 40, "h": 20, "fill": "#F00", "id": "A" } },
                    { "name": "layer_add", "arguments": { "x": 60, "y": 10, "w": 40, "h": 20, "fill": "#0F0", "id": "B" } }
                ]
            }),
        );
        assert_eq!(applied["ok"], true, "{applied}");
        assert_eq!(applied["changed"], json!(["A", "B"]));
        assert_eq!(applied["dirty"], true);
        assert_eq!(applied["revision"], session.revision());
    }

    #[test]
    fn hard_workflow_blocks_mutation_until_manifest_accepted() {
        let mut session = EngineService::with_workspace(temp_workspace("hard-workflow"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 320, "height": 180, "background": "#111" }),
        );
        let mode = call_json(&mut session, 2, "design_mode", json!({ "mode": "simple" }));
        assert_eq!(mode["planLock"], true);

        let blocked = handle_message(
            &mut session,
            request(
                3,
                "tools/call",
                json!({
                    "name": "layer_add",
                    "arguments": { "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#F00" }
                }),
            ),
        )
        .expect("blocked response");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            4,
            "design_manifest",
            json!({
                "action": "set_global",
                "global": { "id": "global", "regions": [{ "id": "hero" }, { "id": "body" }] }
            }),
        );
        call_json(
            &mut session,
            5,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut session,
            6,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "body", "parent": "root", "kind": "region" }
            }),
        );
        let merged = call_json(
            &mut session,
            7,
            "design_manifest",
            json!({ "action": "merge" }),
        );
        assert_eq!(merged["accepted"], false);
        let accepted = call_json(
            &mut session,
            8,
            "design_manifest",
            json!({ "action": "accept" }),
        );
        assert_eq!(accepted["accepted"], true);
        assert!(!accepted["manifestHash"].as_str().unwrap().is_empty());
        let binding = session
            .doc()
            .unwrap()
            .extensions
            .get("ude.design_manifest")
            .cloned()
            .unwrap();
        assert_eq!(binding["manifestHash"], accepted["manifestHash"]);

        let revised = call_json(
            &mut session,
            9,
            "design_manifest",
            json!({
                "action": "revise_region",
                "region": { "id": "hero", "parent": "root", "kind": "region", "tokens": { "accent": "#F00" } }
            }),
        );
        assert_eq!(revised["accepted"], false);
        assert_ne!(revised["previousHash"], revised["manifestHash"]);
        assert!(
            session
                .doc()
                .unwrap()
                .extensions
                .get("ude.design_manifest")
                .is_none()
        );
        let state = call_json(
            &mut session,
            10,
            "design_manifest",
            json!({ "action": "get" }),
        );
        let ids: Vec<&str> = state["manifest"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|child| child["id"].as_str())
            .collect();
        assert_eq!(ids, vec!["hero", "body"]);

        let accepted_again = call_json(
            &mut session,
            11,
            "design_manifest",
            json!({ "action": "accept" }),
        );
        assert_eq!(accepted_again["accepted"], true);
        call_json(
            &mut session,
            12,
            "layer_add",
            json!({ "x": 10, "y": 10, "w": 20, "h": 20, "fill": "#F00" }),
        );
        assert!(session.doc().is_some());
    }

    #[test]
    fn subagent_role_is_read_only_but_can_build_manifest() {
        let mut session = EngineService::with_workspace(temp_workspace("subagent-role"));
        session.set_actor_role("architecture".to_string());
        let blocked = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({
                    "name": "doc_create",
                    "arguments": { "width": 100, "height": 100, "background": "#111" }
                }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            2,
            "design_manifest",
            json!({
                "action": "set_global",
                "global": { "id": "global", "regions": [{ "id": "hero" }] }
            }),
        );
        call_json(
            &mut session,
            3,
            "design_manifest",
            json!({
                "action": "set_region",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut session,
            4,
            "design_manifest",
            json!({ "action": "merge" }),
        );
        let accepted = handle_message(
            &mut session,
            request(
                5,
                "tools/call",
                json!({
                    "name": "design_manifest",
                    "arguments": { "action": "accept" }
                }),
            ),
        )
        .expect("accept");
        assert_eq!(accepted["result"]["isError"], true, "{accepted}");
    }

    #[test]
    fn subagent_artifacts_are_loaded_by_main_from_project_files() {
        let workspace = temp_workspace("artifact-handoff");
        let mut subagent = EngineService::with_workspace(workspace.clone());
        subagent.set_actor_role("architecture".to_string());
        call_json(
            &mut subagent,
            1,
            "design_manifest",
            json!({
                "action": "set_global",
                "project": "demo",
                "global": { "id": "global", "regions": [{ "id": "hero" }] }
            }),
        );
        call_json(
            &mut subagent,
            2,
            "design_manifest",
            json!({
                "action": "set_region",
                "project": "demo",
                "region": { "id": "hero", "parent": "root", "kind": "region" }
            }),
        );
        call_json(
            &mut subagent,
            3,
            "design_manifest",
            json!({
                "action": "merge",
                "project": "demo"
            }),
        );
        let path = workspace.join("projects/demo/artifacts/design/manifest.json");
        assert!(path.exists(), "artifact file missing: {}", path.display());

        let mut main = EngineService::with_workspace(workspace);
        call_json(&mut main, 4, "design_mode", json!({ "mode": "simple" }));
        let loaded = call_json(
            &mut main,
            5,
            "design_manifest",
            json!({
                "action": "load",
                "project": "demo"
            }),
        );
        assert_eq!(loaded["accepted"], false);
        assert!(loaded["manifestHash"].as_str().unwrap().len() >= 8);
        let accepted = call_json(
            &mut main,
            6,
            "design_manifest",
            json!({
                "action": "accept",
                "project": "demo"
            }),
        );
        assert_eq!(accepted["accepted"], true);
    }

    #[test]
    fn ai_recording_requires_local_permission() {
        let workspace = temp_workspace("recording-policy");
        let mut session = EngineService::with_workspace(workspace.clone());
        let blocked = handle_message(
            &mut session,
            request(
                1,
                "tools/call",
                json!({
                    "name": "recording_start",
                    "arguments": { "source": "desktop" }
                }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");
        let message = blocked["result"]["content"][0]["text"].as_str().unwrap();
        assert!(
            message.contains("recording_permission_required"),
            "{message}"
        );

        std::fs::create_dir_all(workspace.join("cache")).unwrap();
        std::fs::write(
            workspace.join("cache/recording-policy.json"),
            r#"{"aiAllowed":true}"#,
        )
        .unwrap();
        let policy = read_resource_json(&mut session, "ude://recording-policy");
        assert_eq!(policy["aiAllowed"], true, "{policy}");
    }

    #[test]
    fn skill_execution_requires_matching_approval() {
        let mut session = EngineService::with_workspace(temp_workspace("skill-approval"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#111" }),
        );
        let args = json!({
            "skill": { "id": "rules-mode-pipeline", "version": "0.1.0", "hash": "abc123" },
            "operations": [{ "name": "layer_add", "arguments": { "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" } }]
        });
        let blocked = handle_message(
            &mut session,
            request(
                2,
                "tools/call",
                json!({ "name": "engine_apply", "arguments": args }),
            ),
        )
        .expect("blocked");
        assert_eq!(blocked["result"]["isError"], true, "{blocked}");

        call_json(
            &mut session,
            3,
            "skill_approval",
            json!({
                "action": "approve",
                "id": "rules-mode-pipeline",
                "version": "0.1.0",
                "hash": "abc123",
                "approvedBy": "user"
            }),
        );
        let applied = call_json(
            &mut session,
            4,
            "engine_apply",
            json!({
                "skill": { "id": "rules-mode-pipeline", "version": "0.1.0", "hash": "abc123" },
                "operations": [{ "name": "layer_add", "arguments": { "x": 2, "y": 2, "w": 10, "h": 10, "fill": "#0F0" } }]
            }),
        );
        assert_eq!(applied["ok"], true, "{applied}");

        call_json(
            &mut session,
            5,
            "skill_approval",
            json!({
                "action": "revoke",
                "id": "rules-mode-pipeline",
                "version": "0.1.0"
            }),
        );
        let blocked_again = handle_message(
            &mut session,
            request(
                6,
                "tools/call",
                json!({ "name": "engine_apply", "arguments": args }),
            ),
        )
        .expect("blocked again");
        assert_eq!(blocked_again["result"]["isError"], true, "{blocked_again}");
    }

    #[test]
    fn free_mode_unlocked_calls_tools_directly() {
        let mut session = EngineService::with_workspace(temp_workspace("free-unlocked"));
        call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "width": 100, "height": 100, "background": "#111" }),
        );
        let mode = call_json(
            &mut session,
            2,
            "design_mode",
            json!({ "mode": "free", "planLock": false }),
        );
        assert_eq!(mode["architectureRequired"], false);
        call_json(
            &mut session,
            3,
            "layer_add",
            json!({ "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" }),
        );
    }

    #[test]
    fn workspace_settings_seed_design_and_canvas_defaults() {
        let workspace = temp_workspace("settings-defaults");
        std::fs::create_dir_all(workspace.join("cache")).unwrap();
        std::fs::write(
            workspace.join("cache/ude-settings.json"),
            r#"{
            "schemaVersion": 1,
            "designMode": "free",
            "planLock": false,
            "canvasPreset": "4k"
        }"#,
        )
        .unwrap();
        let mut session = EngineService::with_workspace(workspace);
        assert_eq!(session.design_mode(), "free");
        assert_eq!(session.plan_lock(), false);
        assert_eq!(session.architecture_required(), false);
        let created = call_json(
            &mut session,
            1,
            "doc_create",
            json!({ "background": "#111" }),
        );
        assert_eq!(created["canvas"]["width"], 3840);
        assert_eq!(created["canvas"]["height"], 2160);
    }

    #[test]
    fn executor_runs_recipe_without_tool_whitelist() {
        let workspace = temp_workspace("execution-recipe");
        let mut main = EngineService::with_workspace(workspace.clone());
        call_json(&mut main, 1, "doc_create", json!({ "width": 100, "height": 100, "background": "#111" }));
        call_json(&mut main, 2, "design_mode", json!({ "mode": "simple" }));
        call_json(&mut main, 3, "design_manifest", json!({
            "action": "set_global",
            "global": { "id": "global", "regions": [{ "id": "hero" }] }
        }));
        call_json(&mut main, 4, "design_manifest", json!({
            "action": "set_region",
            "region": { "id": "hero", "parent": "root", "kind": "region" }
        }));
        call_json(&mut main, 5, "design_manifest", json!({ "action": "merge" }));
        call_json(&mut main, 6, "design_manifest", json!({ "action": "accept" }));

        let mut executor = EngineService::with_workspace(workspace);
        executor.set_actor_role("executor".to_string());
        executor.apply_command(crate::EngineCommand::ReplaceDocument { doc: main.doc().cloned() }).unwrap();
        let direct = handle_message(
            &mut executor,
            request(7, "tools/call", json!({
                "name": "layer_add",
                "arguments": { "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" }
            })),
        )
        .expect("direct");
        assert_eq!(direct["result"]["isError"], true, "{direct}");

        call_json(&mut executor, 8, "execution_recipe", json!({
            "action": "compile",
            "blockId": "hero",
            "expectedLayerIds": ["a", "b", "c"],
            "steps": [
                { "tool": "layer_add", "arguments": { "id": "a", "x": 1, "y": 1, "w": 10, "h": 10, "fill": "#F00" } },
                { "tool": "layer_add", "arguments": { "id": "b", "x": 12, "y": 1, "w": 10, "h": 10, "fill": "#0F0" } },
                { "tool": "layer_add", "arguments": { "id": "c", "x": 23, "y": 1, "w": 10, "h": 10, "fill": "#00F" } }
            ]
        }));
        let run = call_json(&mut executor, 9, "execution_recipe", json!({ "action": "run" }));
        assert_eq!(run["ok"], true, "{run}");
        assert_eq!(run["results"].as_array().map(Vec::len), Some(3));
        assert_eq!(executor.doc().map(|doc| doc.composition.layers.len()), Some(3));
    }



    #[test]
    fn executor_tool_list_hides_management() {
        let mut session = EngineService::new();
        session.set_actor_role("executor".to_string());
        let response =
            handle_message(&mut session, request(2, "tools/list", json!({}))).expect("response");
        let names: Vec<&str> = response["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str())
            .collect();
        assert!(names.contains(&"execution_recipe"));
        assert!(!names.contains(&"design_manifest"));
        assert!(!names.contains(&"design_mode"));
    }


    #[test]
    fn block_brief_and_design_artifacts() {
        let workspace = temp_workspace("block-artifacts");
        let mut lead = EngineService::with_workspace(workspace.clone());
        lead.set_actor_role("design-lead".to_string());
        let brief = call_json(&mut lead, 1, "design_block", json!({
            "action": "brief",
            "blockId": "hero",
            "brief": {
                "blockId": "hero",
                "intent": "title dominates",
                "bounds": { "x": 0, "y": 0, "w": 100, "h": 50 }
            }
        }));
        let brief_hash = brief["briefHash"].as_str().expect("hash").to_string();

        let mut block = EngineService::with_workspace(workspace.clone());
        block.set_actor_role("block-designer".to_string());
        block.set_block_scope(Some("hero".to_string()));
        call_json(&mut block, 2, "design_block", json!({
            "action": "design",
            "blockId": "hero",
            "briefHash": brief_hash,
            "design": {
                "blockId": "hero",
                "nodes": [{ "id": "hero-title", "kind": "text", "role": "primary" }]
            }
        }));

        call_json(&mut block, 3, "design_block", json!({
            "action": "summary",
            "blockId": "hero",
            "summary": {
                "hierarchy": ["title-primary"],
                "relations": ["title → rule"],
                "density": { "nodes": 1, "layers": 1 },
                "qa": ["inside bounds"]
            }
        }));
        call_json(&mut lead, 4, "design_block", json!({
            "action": "review",
            "blockId": "hero",
            "decision": "approved",
            "notes": "summary passes"
        }));

        let mut executor = EngineService::with_workspace(workspace);
        executor.set_actor_role("executor".to_string());
        let got = call_json(&mut executor, 5, "design_block", json!({
            "action": "get", "blockId": "hero", "kind": "all"
        }));
        assert_eq!(got["brief"]["blockId"], "hero");
        assert_eq!(got["design"]["briefHash"], brief_hash);
        assert_eq!(got["summary"]["summary"]["hierarchy"][0], "title-primary");
        assert_eq!(got["review"]["decision"], "approved");

        let wrong = handle_message(
            &mut block,
            request(6, "tools/call", json!({
                "name": "design_block",
                "arguments": {
                    "action": "get", "blockId": "footer"
                }
            })),
        )
        .expect("wrong scope");
        assert_eq!(wrong["result"]["isError"], true, "{wrong}");
    }


    #[test]
    fn pro_mode_supports_direct_call_and_rejects_legacy_modes() {
        let mut session = EngineService::new();
        let mode = call_json(&mut session, 1, "design_mode", json!({ "mode": "pro", "planLock": false }));
        assert_eq!(mode["designMode"], "pro");
        assert_eq!(mode["planLock"], false);
        assert_eq!(mode["architectureRequired"], false);

        let created = call_json(
            &mut session,
            2,
            "doc_create",
            json!({ "width": 32, "height": 32, "background": "#FFFFFF" }),
        );
        assert_eq!(created["ok"], true, "{created}");
        let layer = call_json(
            &mut session,
            3,
            "layer_add",
            json!({ "x": 0, "y": 0, "w": 8, "h": 8, "fill": "#FF0000" }),
        );
        assert_eq!(layer["ok"], true, "{layer}");

        let report = call_json(&mut session, 4, "design_mode", json!({}));
        assert_eq!(report["designMode"], "pro");
        assert_eq!(report["planLock"], false);

        // Switching to pro or simple defaults planLock to true.
        let pro_default = call_json(&mut session, 5, "design_mode", json!({ "mode": "pro" }));
        assert_eq!(pro_default["designMode"], "pro");
        assert_eq!(pro_default["planLock"], true);

        // Legacy names must be rejected.
        for legacy in ["rules", "tool"] {
            let resp = handle_message(
                &mut session,
                request(6, "tools/call", json!({ "name": "design_mode", "arguments": { "mode": legacy } })),
            )
            .expect("legacy rejection response");
            assert_eq!(resp["result"]["isError"], true, "expected error for legacy mode {legacy}: {resp}");
        }
    }

    #[test]
    fn reference_trace_creates_native_paths() {
        let workspace = temp_workspace("trace-native");
        let mut image = image::RgbaImage::from_pixel(32, 32, image::Rgba([255, 255, 255, 255]));
        for y in 6..26 {
            for x in 6..26 {
                image.put_pixel(x, y, image::Rgba([210, 40, 40, 255]));
            }
        }
        image.save(workspace.join("ref.png")).expect("png");
        let mut session = EngineService::with_workspace(workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 32, "height": 32, "background": "#FFFFFF" }));
        call_json(&mut session, 2, "design_mode", json!({ "mode": "free", "planLock": false }));
        call_json(&mut session, 3, "trace_task", json!({
            "action": "brief", "traceId": "t1",
            "brief": { "reference": "ref.png", "purpose": "native trace test", "acceptance": { "paths": ">0" } }
        }));
        call_json(&mut session, 4, "trace_task", json!({
            "action": "concepts", "traceId": "t1",
            "concepts": [{ "id": "test-line", "semantic": "test", "description": "continuous test line" }]
        }));
        call_json(&mut session, 5, "trace_task", json!({
            "action": "plan", "traceId": "t1",
            "plan": { "reference": "ref.png", "colors": 4, "grid": 64, "removeBg": true, "minArea": 4 }
        }));
        call_json(&mut session, 6, "trace_task", json!({ "action": "approve", "traceId": "t1" }));
        let traced = call_json(&mut session, 7, "reference_trace", json!({
            "action": "run",
            "planId": "t1"
        }));
        assert_eq!(traced["ok"], true, "{traced}");
        assert!(traced["paths"].as_u64().unwrap_or(0) > 0);
        assert!(session.doc().map(|doc| doc.layers().len()).unwrap_or(0) > 0);
    }


#[cfg(test)]
mod engine_service_session_tests {
    use super::*;

    #[test]
    fn adapter_entry_does_not_require_engine_handler() {
        let mut session = EngineService::new();
        let response = handle_message(&mut session, json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "doc_create", "arguments": {} }
        })).expect("response");
        assert!(response.get("result").is_some(), "{response:?}");
        assert!(session.doc().is_some());
    }

    #[test]
    fn session_restores_jobs_as_interrupted() {
        let service = engine_service();
        let queue = service.jobs().clone();
        let (_id, _cancelled, _children) = queue.create("png", "cache/job.png").expect("job");
        let path = std::env::temp_dir().join(format!("ude-jobs-{}.json", std::process::id()));
        service.save_session(&path).expect("save");
        let mut restored = engine_service();
        restored.load_session(&path).expect("load");
        let jobs = restored.jobs().list();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["state"], "interrupted");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn schema_and_dispatch_are_bijective() {
        let schema = schemas::all_tools();
        let schema_names: std::collections::BTreeSet<String> = schema["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|tool| tool["name"].as_str().expect("tool name").to_string())
            .collect();

        let source = include_str!("lib.rs");
        let start = source
            .find("let result: Result<Value> = match name {")
            .expect("dispatch start");
        let end = source[start..].find("\n    };").expect("dispatch end") + start;
        let mut dispatch = std::collections::BTreeSet::new();
        for line in source[start..end].lines() {
            let Some((lhs, _)) = line.split_once("=>") else { continue; };
            let mut rest = lhs;
            while let Some(open) = rest.find('"') {
                let after = &rest[open + 1..];
                let Some(close) = after.find('"') else { break; };
                dispatch.insert(after[..close].to_string());
                rest = &after[close + 1..];
            }
        }
        assert_eq!(schema_names.len(), 132, "schema count");
        assert_eq!(dispatch.len(), 132, "dispatch count");
        assert_eq!(schema_names, dispatch, "schema/dispatch mismatch");
    }

    #[test]
    fn tool_modules_do_not_write_document_directly() {
        let sources = [
            ("audio", include_str!("tools/audio.rs")),
            ("job", include_str!("tools/job.rs")),
            ("recording", include_str!("tools/recording.rs")),
            ("project", include_str!("tools/project.rs")),
            ("doc", include_str!("tools/doc.rs")),
            ("design", include_str!("tools/design.rs")),
            ("trace", include_str!("tools/trace.rs")),
            ("scene3d", include_str!("tools/scene3d.rs")),
            ("render", include_str!("tools/render.rs")),
            ("layer", include_str!("tools/layer.rs")),
            ("text", include_str!("tools/text.rs")),
            ("effect", include_str!("tools/effect.rs")),
            ("timeline", include_str!("tools/timeline.rs")),
            ("engine", include_str!("tools/engine.rs")),
            ("misc", include_str!("tools/misc.rs")),
            ("perception", include_str!("tools/perception.rs")),
        ];
        for (name, source) in sources {
            assert!(!source.contains("require_doc_mut"), "{name} still calls require_doc_mut");
            assert!(!source.contains("session.doc ="), "{name} still assigns session.doc");
        }
    }


    #[test]
    fn skill_runtime_tools_end_to_end() {
        let mut session = engine_service();
        let search = call_json(&mut session, 1, "skill_search", json!({ "query": "plan" }));
        assert!(search["skills"].as_array().is_some_and(|skills| !skills.is_empty()));
        let read = call_json(&mut session, 2, "skill_read", json!({ "id": "plan-before-mutate" }));
        assert!(read["skillMd"].as_str().is_some_and(|value| !value.is_empty()));
        let assign = call_json(&mut session, 3, "skill_assign", json!({ "role": "pm", "requiredIds": ["plan-before-mutate"] }));
        assert_eq!(assign["assignment"]["required"][0], "plan-before-mutate");
        let validate = call_json(&mut session, 4, "skill_validate", json!({
            "role": "pm", "assigned": [], "requiredIds": ["plan-before-mutate"]
        }));
        assert_eq!(validate["validation"]["correctedAssignment"][0], "plan-before-mutate");
    }

    #[test]
    fn tools_index_and_schema_are_derived_from_registry() {
        let mut session = engine_service();
        let index = call_json(&mut session, 1, "tools_index", json!({}));
        assert_eq!(index["totalCount"], 132);
        let tools = index["tools"].as_array().expect("tools");
        assert_eq!(tools.len(), 132);
        assert!(tools.iter().all(|tool| tool["brief"].as_str().is_some_and(|brief| brief.chars().count() <= 61)));
        let filtered = call_json(&mut session, 2, "tools_index", json!({ "query": "doc_get" }));
        assert_eq!(filtered["returnedCount"], 1);
        let schema = call_json(&mut session, 3, "tools_schema", json!({ "names": ["doc_get", "missing_tool"] }));
        assert_eq!(schema["tools"].as_array().unwrap().len(), 1);
        assert_eq!(schema["unknown"][0], "missing_tool");
    }

    #[test]
    fn doc_get_summary_and_file_modes() {
        let workspace = temp_workspace("doc-get-modes");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 32, "height": 24, "background": "#000000" }));
        let summary = call_json(&mut session, 2, "doc_get", json!({ "mode": "summary" }));
        assert_eq!(summary["summary"]["layerCount"], 0);
        let file = call_json(&mut session, 3, "doc_get", json!({ "mode": "file" }));
        let path = file["path"].as_str().expect("path");
        let text = std::fs::read_to_string(path).expect("doc file");
        let parsed: Value = serde_json::from_str(&text).expect("valid json");
        assert!(parsed["composition"]["layers"].is_array());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn render_preview_can_omit_inline_base64() {
        let workspace = temp_workspace("inline-off");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 16, "height": 16, "background": "#808080" }));
        let response = handle_message(
            &mut session,
            request(2, "tools/call", json!({
                "name": "render_preview",
                "arguments": { "inline_image": false }
            })),
        )
        .expect("response");
        assert_eq!(response["result"]["isError"], false);
        assert_eq!(response["result"]["content"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn compact_tool_surface_keeps_core_only() {
        let session = engine_service();
        let list = crate::catalog::tools_list_with_compact(&session, true);
        let names: Vec<&str> = list["tools"].as_array().unwrap().iter()
            .filter_map(|tool| tool["name"].as_str()).collect();
        assert_eq!(names.len(), 12);
        assert!(names.contains(&"tools_index"));
        assert!(names.contains(&"render_export"));
        assert!(!names.contains(&"video_export"));
    }

    #[test]
    fn review_overlay_and_brand_kit_end_to_end() {
        let workspace = temp_workspace("review-brand");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 100, "height": 80, "background": "#000000" }));
        call_json(&mut session, 2, "layer_add", json!({ "x": 10, "y": 10, "w": 40, "h": 30, "fill": "#112233" }));
        let preview = handle_message(&mut session, request(3, "tools/call", json!({
            "name": "render_preview", "arguments": { "overlay": true, "inline_image": false }
        }))).expect("preview");
        let text = preview["result"]["content"][0]["text"].as_str().expect("text");
        let parsed: Value = serde_json::from_str(text).expect("json");
        assert_eq!(parsed["overlay"], true);
        assert_eq!(parsed["overlayLayers"].as_array().unwrap().len(), 1);

        let kit = json!({"id":"acme","name":"Acme","allowed_colors":["#FFFFFF"],"fonts":["Arial"]});
        call_json(&mut session, 4, "brand_kit", json!({ "action": "set", "kit": kit }));
        let saved = call_json(&mut session, 5, "brand_kit", json!({ "action": "save" }));
        assert!(saved["path"].as_str().is_some());
        let listed = call_json(&mut session, 6, "brand_kit", json!({ "action": "list" }));
        assert_eq!(listed["count"], 1);
        let validated = call_json(&mut session, 7, "brand_kit", json!({ "action": "validate" }));
        assert_eq!(validated["compliant"], false);
        call_json(&mut session, 8, "brand_kit", json!({ "action": "load", "id": "acme" }));
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn contact_sheet_tool_writes_grid() {
        let workspace = temp_workspace("contact-sheet");
        let mut session = EngineService::with_workspace(&workspace);
        for index in 0..2usize {
            let asset = workspace.join(format!("candidate-{index}.png"));
            image::RgbaImage::from_pixel(20, 20, image::Rgba([index as u8 * 200, 50, 50, 255])).save(&asset).unwrap();
        }
        let result = call_json(&mut session, 1, "review_contact_sheet", json!({
            "images": [{ "path": "candidate-0.png" }, { "path": "candidate-1.png" }],
            "inline_image": false
        }));
        assert_eq!(result["count"], 2);
        assert!(std::path::Path::new(result["path"].as_str().unwrap()).is_file());
        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn perception_observe_state_machine_and_resources() {
        let workspace = temp_workspace("perception-observe");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 120, "height": 80, "background": "#101216" }));
        call_json(&mut session, 2, "layer_add", json!({ "id": "hero", "x": 10, "y": 10, "w": 45, "h": 40, "fill": "#FFFFFF" }));
        call_json(&mut session, 3, "layer_add", json!({ "id": "badge", "x": 75, "y": 20, "w": 30, "h": 25, "fill": "#283444" }));
        let mountain = json!({ "expected_path": ["hero", "badge"] });

        let first = call_json(&mut session, 4, "perception_observe", json!({ "scale": 0.5, "mountain": mountain, "aspects": ["gaze"] }));
        assert_eq!(first["lvl"], "L2", "{first}");
        assert_eq!(first["wake"], true, "{first}");
        let gaze = first["gaze"].as_array().expect("gaze rows");
        assert!(gaze.iter().all(|row| row.as_array().is_some_and(|r| r.len() == 3)), "{first}");
        assert!(first.get("frameId").is_none() && first.get("observe").is_none() && first.get("bbox").is_none(), "{first}");
        assert!(first.get("color").is_none() && first.get("hierarchy").is_none() && first.get("density").is_none(), "{first}");
        let v1 = first["v"].as_u64().expect("v1");

        let color = call_json(&mut session, 5, "perception_observe", json!({ "scale": 0.5, "mountain": mountain, "aspects": ["color"] }));
        assert_eq!(color["lvl"], "L0", "{color}");
        assert_eq!(color["wake"], false, "{color}");
        assert_eq!(color["v"], v1, "{color}");
        assert!(color.get("frameId").is_none(), "{color}");
        for k in ["temp", "sat", "dom", "pop"] { assert!(color["color"].get(k).is_some(), "{color}"); }

        let hd = call_json(&mut session, 6, "perception_observe", json!({ "scale": 0.5, "mountain": mountain, "aspects": ["hierarchy", "density", "horizons"] }));
        assert!(hd["hierarchy"].is_object() && hd["density"].is_object() && hd["horizons"].is_object() && hd.get("frameId").is_none(), "{hd}");

        let quiet = call_json(&mut session, 7, "perception_observe", json!({ "scale": 0.5, "mountain": mountain, "aspects": ["gaze"] }));
        assert_eq!(quiet["lvl"], "L0", "{quiet}");
        assert_eq!(quiet["wake"], false, "{quiet}");
        assert_eq!(quiet["gaze"], "same", "{quiet}");

        call_json(&mut session, 8, "layer_update", json!({ "layer_id": "badge", "x": 70, "y": 30, "w": 35, "h": 35, "fill": "#446688" }));
        let third = call_json(&mut session, 9, "perception_observe", json!({ "scale": 0.5, "mountain": mountain, "aspects": ["gaze"] }));
        assert_eq!(third["lvl"], "L1", "{third}");
        assert_eq!(third["wake"], true, "{third}");
        assert!(third["d"].is_object() && third["gaze"].is_array() && third.get("frameId").is_none(), "{third}");
        let v3 = third["v"].as_u64().expect("v3");

        let inverted = call_json(&mut session, 10, "perception_observe", json!({ "scale": 0.5, "mountain": { "expected_path": ["badge", "hero"] }, "aspects": ["gaze"] }));
        assert_eq!(inverted["lvl"], "L3", "{inverted}");
        assert_eq!(inverted["wake"], true, "{inverted}");
        assert!(inverted["frameId"].as_str().is_some(), "{inverted}");
        assert!(inverted["observe"].as_array().is_some_and(|arr| arr.len() >= 2), "{inverted}");

        assert!(read_resource_json(&mut session, "ude://perception/gaze")["gaze"].is_array());
        assert!(read_resource_json(&mut session, "ude://perception/color")["color"].is_object());
        assert!(read_resource_json(&mut session, "ude://perception/aspect/density")["density"].is_object());
        assert!(read_resource_json(&mut session, "ude://perception/aspect/horizons")["horizons"].is_object());
        assert_eq!(read_resource_json(&mut session, "ude://perception/latest")["obs_version"], inverted["v"]);
        let diff = read_resource_json(&mut session, &format!("ude://perception/diff/{v1}/{v3}"));
        assert_eq!(diff["base"], v1, "{diff}");
        assert_eq!(diff["version"], v3, "{diff}");

        let _ = std::fs::remove_dir_all(&workspace);
    }

    #[test]
    fn design_qa_and_diagnostics_report_text_clipped_and_occluded_layer() {
        let workspace = temp_workspace("perception-qa");
        let mut session = EngineService::with_workspace(&workspace);
        call_json(&mut session, 1, "doc_create", json!({ "width": 120, "height": 80, "background": "#101216" }));
        call_json(&mut session, 2, "text_add", json!({ "id": "clipped-title", "x": 90, "y": 10, "w": 60, "h": 30, "text": "OUT", "size": 18, "color": "#FFFFFF", "font": "Arial" }));
        call_json(&mut session, 3, "layer_add", json!({ "id": "under", "x": 10, "y": 10, "w": 40, "h": 40, "fill": "#3366CC" }));
        call_json(&mut session, 4, "layer_add", json!({ "id": "cover", "x": 10, "y": 10, "w": 40, "h": 40, "fill": "#000000" }));

        let qa = call_json(&mut session, 5, "design_qa", json!({}));
        let warnings = qa["warnings"].as_array().expect("warnings");
        assert!(
            warnings.iter().any(|w| w["code"] == "text_clipped"),
            "{qa}"
        );
        assert!(
            warnings.iter().any(|w| w["code"] == "occluded_layer"),
            "{qa}"
        );

        let diag_rev = session.revision();
        let diag = read_resource_json(&mut session, &format!("ude://diagnostics/{diag_rev}"));
        let diag_warnings = diag["qa"]["warnings"].as_array().expect("diag warnings");
        assert!(
            diag_warnings.iter().any(|w| w["code"] == "text_clipped"),
            "{diag}"
        );
        assert!(
            diag_warnings.iter().any(|w| w["code"] == "occluded_layer"),
            "{diag}"
        );

        let _ = std::fs::remove_dir_all(&workspace);
    }
}
