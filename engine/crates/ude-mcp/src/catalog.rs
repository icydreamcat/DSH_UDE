//! [block: catalog] Tool catalog, toolset/role filtering and the machine manifest.

use serde_json::{Value, json};

use crate::{EngineService, MODERN_PROTOCOL_VERSION, is_actor_mutation, schemas};

pub(crate) fn active_toolset() -> String {
    std::env::var("UDE_TOOLSET")
        .unwrap_or_else(|_| "all".to_string())
        .to_ascii_lowercase()
}

pub(crate) fn toolset_names() -> &'static [&'static str] {
    &[
        "all", "design", "session", "project", "audio", "output", "scene3d",
    ]
}

pub(crate) fn tool_in_toolset(name: &str, toolset: &str) -> bool {
    if toolset == "all" {
        return true;
    }
    if toolset == "scene3d" {
        return matches!(
            name,
            "scene3d_preview"
                | "scene3d_vulkan_preview"
                | "scene3d_vulkan_add"
                | "material_preview"
                | "material_layer_add"
                | "material_compare"
        );
    }
    let project = name.starts_with("project_");
    let design_verbs = matches!(
        name,
        "capabilities"
            | "doc_create"
            | "doc_get"
            | "doc_save"
            | "doc_load"
            | "doc_recover"
            | "undo"
            | "redo"
            | "design_plan"
            | "design_apply"
            | "shot_compose"
            | "design_qa"
            | "design_summary"
            | "perception_observe"
            | "selection_set"
            | "design_mode"
            | "design_manifest"
            | "design_block"
            | "reference_trace"
            | "trace_task"
            | "trace_brush"
            | "trace_anchor"
            | "trace_refine"
            | "trace_pool"
            | "trace_region_fill"
            | "trace_line_from_regions"
            | "trace_component"
            | "trace_soft_edges"
            | "engine_batch"
            | "engine_apply"
            | "execution_recipe"
            | "skill_approval"
            | "skill_search"
            | "skill_read"
            | "skill_assign"
            | "skill_validate"
            | "agent_dispatch"
            | "agent_dispatch_batch"
            | "coord_inbox"
            | "coord_handoff"
            | "coord_query"
            | "coord_receipt"
            | "coord_consult"
            | "tools_index"
            | "tools_schema"
            | "brand_kit"
    );
    let content = matches!(
        name,
        "layer_add"
            | "layer_update"
            | "layer_delete"
            | "layer_reorder"
            | "layer_duplicate"
            | "ellipse_add"
            | "particle_add"
            | "path_add"
            | "scene3d_add"
            | "material_layer_add"
            | "review_contact_sheet"
            | "scene3d_layer_add"
            | "image_add"
            | "video_add"
            | "text_add"
            | "text_split"
            | "text_reflow"
            | "text_on_path"
            | "group_add"
            | "group_ungroup"
            | "precomp_add"
            | "precomp_list"
            | "precomp_ungroup"
    );
    let composition = matches!(name, "mask_set" | "transform_set" | "layer_timing_set");
    let fonts = name.starts_with("font_catalog_");
    let effects = name.starts_with("effect_");
    let filters = name.starts_with("filter_");
    let animation = matches!(
        name,
        "timeline_set_duration" | "keyframe_set" | "keyframe_remove" | "keyframe_list"
    );
    let output = matches!(
        name,
        "render_preview" | "render_export" | "video_export" | "proxy_export" | "review_contact_sheet"
    ) || name.starts_with("job_");
    let audio = name.starts_with("audio_");
    match toolset {
        "design" => {
            design_verbs || content || composition || effects || filters || animation || output || fonts
        }
        "session" => design_verbs && !project,
        "project" => project,
        "audio" => audio,
        "output" => output,
        _ => true,
    }
}

pub(crate) fn role_tool_visible(role: &str, name: &str) -> bool {
    if role == "executor" {
        return !matches!(name, "design_mode" | "design_manifest" | "skill_approval" | "trace_task")
            && !name.starts_with("project_");
    }
    if matches!(role, "design-lead" | "block-designer") {
        return !is_actor_mutation(name) && !name.starts_with("project_");
    }
    true
}

pub(crate) fn tools_list(session: &EngineService) -> Value {
    let compact = std::env::var("UDE_MCP_TOOL_SURFACE").is_ok_and(|value| value.eq_ignore_ascii_case("compact"));
    tools_list_with_compact(session, compact)
}

pub(crate) fn tools_list_with_compact(session: &EngineService, compact: bool) -> Value {
    let active = active_toolset();
    let mut value = schemas::all_tools();
    if let Some(tools) = value.get_mut("tools").and_then(Value::as_array_mut) {
        tools.retain(|tool| {
            tool.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| {
                    tool_in_toolset(name, &active) && role_tool_visible(&session.actor_role(), name)
                })
        });
    }
    if compact && let Some(tools) = value.get_mut("tools").and_then(Value::as_array_mut) {
        const CORE: &[&str] = &[
            "capabilities", "tools_index", "tools_schema", "engine_batch", "doc_create",
            "doc_get", "render_preview", "render_export", "skill_search", "skill_read",
            "skill_assign", "skill_validate",
        ];
        tools.retain(|tool| tool.get("name").and_then(Value::as_str).is_some_and(|name| CORE.contains(&name)));
    }
    value
}


pub fn tool_manifest(session: &EngineService) -> Value {
    let tool_count = tools_list(session)
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| tools.len())
        .unwrap_or(0);
    json!({
        "schemaVersion": 1,
        "name": "ude",
        "version": env!("CARGO_PKG_VERSION"),
        "mode": "pro",
        "modelDecisions": false,
        "transport": {
            "kind": "stdio",
            "protocol": "mcp",
            "protocolVersion": MODERN_PROTOCOL_VERSION,
            "entry": ["ude", "mcp", "--stdio"]
        },
        "session": {
            "kind": "process",
            "stateful": true,
            "stateResource": "ude://session"
        },
        "writePolicy": {
            "planLock": false,
            "manifestRequired": false
        },
        "toolset": active_toolset(),
        "toolsets": toolset_names(),
        "toolCount": tool_count,
        "resources": ["ude://session", "ude://tool-manifest"],
        "entrypoints": {
            "mcp": "ude mcp --stdio",
            "manifest": "ude tool-manifest"
        },
        "description": "Direct external calls; no implicit LLM or design-agent decision."
    })
}

