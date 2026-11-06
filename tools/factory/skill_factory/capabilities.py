"""Engine capability names, loaded from the tool table instead of hard-coded."""

from __future__ import annotations

import re
from pathlib import Path

_TOOL_ROW = re.compile(r"^\|\s*`([a-z][a-z0-9_]*)`\s*\|", re.MULTILINE)

# Fallback for a standalone checkout of this tool; the docs table is the source.
_FALLBACK = {
    "doc_create", "doc_get", "doc_save", "doc_load", "doc_recover", "doc_set_meta",
    "layer_add", "ellipse_add", "particle_add", "path_add", "text_add", "text_split", "image_add", "video_add",
    "layer_update", "layer_delete", "layer_reorder", "layer_duplicate",
    "group_add", "group_ungroup", "precomp_add", "precomp_list", "precomp_ungroup",
    "effect_add", "effect_update", "effect_remove", "effect_reorder",
    "filter_add", "filter_update", "filter_remove", "filter_reorder",
    "mask_set", "transform_set", "layer_timing_set",
    "timeline_set_duration", "keyframe_set", "keyframe_remove", "keyframe_list",
    "audio_set", "audio_clear", "audio_add", "audio_update", "audio_remove", "audio_list",
    "render_preview", "render_export", "video_export", "proxy_export",
    "job_status", "job_cancel", "job_list", "job_resume",
    "undo", "redo", "capabilities",
}


def load_tool_names(repo_root: Path) -> set[str]:
    table = repo_root / "docs" / "mcp-tools.md"
    if table.exists():
        names = set(_TOOL_ROW.findall(table.read_text(encoding="utf-8")))
        names.discard("design")  # resources table rows
        if "undo" in names:
            names.add("redo")  # documented as `undo` / `redo` in one row
        if len(names) >= 20:
            return names
    return set(_FALLBACK)
