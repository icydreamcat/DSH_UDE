"""Deterministic design analysis and recipe extraction."""

from __future__ import annotations

import hashlib
import json
import math
import re
from collections import Counter
from datetime import date
from pathlib import Path
from typing import Any, Iterable

_HEX = re.compile(r"^#([0-9a-fA-F]{3,8})$")


def load_document(path: Path) -> dict[str, Any]:
    with path.open(encoding="utf-8") as handle:
        document = json.load(handle)
    if "composition" not in document:
        raise ValueError("design JSON has no composition")
    return document


def design_hash(document: dict[str, Any]) -> str:
    payload = json.dumps(document, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(payload).hexdigest()


def _normalise_colour(value: Any) -> str | None:
    if not isinstance(value, str):
        return None
    text = value.strip()
    if not _HEX.match(text):
        return None
    digits = text[1:]
    if len(digits) in (3, 4):
        digits = "".join(ch * 2 for ch in digits[:3])
    if len(digits) == 6:
        return f"#{digits.upper()}"
    if len(digits) == 8:
        return f"#{digits[:6].upper()}"
    return None


def _walk(layers: Iterable[dict[str, Any]]) -> Iterable[dict[str, Any]]:
    for layer in layers:
        yield layer
        children = layer.get("children") or []
        if isinstance(children, list):
            yield from _walk(children)


def _layer_colours(layer: dict[str, Any]) -> Iterable[str]:
    for value in (layer.get("fill"), (layer.get("text") or {}).get("color")):
        colour = _normalise_colour(value)
        if colour:
            yield colour
    for key in ("fills", "colors"):
        for value in (layer.get("text") or {}).get(key, []) or []:
            colour = _normalise_colour(value)
            if colour:
                yield colour


def _float(value: Any, default: float = 0.0) -> float:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return default
    return number if math.isfinite(number) else default


def _median(values: list[float]) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    middle = len(ordered) // 2
    if len(ordered) % 2:
        return ordered[middle]
    return (ordered[middle - 1] + ordered[middle]) / 2


def analyse(document: dict[str, Any]) -> dict[str, Any]:
    composition = document.get("composition") or {}
    canvas = composition.get("canvas") or {}
    duration = composition.get("duration") or {}
    width = int(canvas.get("width") or 0)
    height = int(canvas.get("height") or 0)
    background = _normalise_colour(canvas.get("background")) or "#FFFFFF"
    layers = composition.get("layers") or []
    flat = list(_walk(layers))
    visible = [layer for layer in flat if layer.get("visible", True)]

    colour_counter: Counter[str] = Counter()
    for layer in visible:
        colour_counter.update(_layer_colours(layer))
    colours = [
        {"hex": colour, "count": count}
        for colour, count in colour_counter.most_common(8)
        if colour != background
    ]

    text_sizes = sorted(
        {
            round(_float((layer.get("text") or {}).get("size")), 2)
            for layer in visible
            if layer.get("kind") == "text" and _float((layer.get("text") or {}).get("size")) > 0
        }
    )
    families = sorted(
        {
            str((layer.get("text") or {}).get("font"))
            for layer in visible
            if layer.get("kind") == "text" and (layer.get("text") or {}).get("font")
        }
    )

    kinds: Counter[str] = Counter(str(layer.get("kind") or "rect") for layer in visible)
    effects: Counter[str] = Counter()
    filters: Counter[str] = Counter()
    for layer in visible:
        for entry in layer.get("effects") or []:
            effect = entry.get("effect") or {}
            effects[str(effect.get("type") or "unknown")] += 1
    for entry in composition.get("filters") or []:
        effect = entry.get("filter") or {}
        filters[str(effect.get("type") or "unknown")] += 1

    xs = sorted({round(_float(layer.get("x")), 2) for layer in visible})
    narrow = [
        layer
        for layer in visible
        if 0 < _float(layer.get("w")) < width * 0.95 and _float(layer.get("h")) < height * 0.95
    ]
    lefts = sorted({round(_float(layer.get("x")), 2) for layer in narrow})
    columns = len(lefts) if 1 < len(lefts) <= 12 else 1
    margin = round(min(xs), 2) if xs else 0.0
    right = round(
        max(0.0, width - max((_float(layer.get("x")) + _float(layer.get("w")) for layer in visible), default=width)),
        2,
    )
    top = round(max(0.0, min((_float(layer.get("y")) for layer in visible), default=0.0)), 2)
    bottom = round(
        max(
            0.0,
            height
            - max((_float(layer.get("y")) + _float(layer.get("h")) for layer in visible), default=height),
        ),
        2,
    )
    gaps = [round(lefts[index + 1] - lefts[index], 2) for index in range(len(lefts) - 1)]
    gutter = round(_median(gaps), 2) if gaps else 0.0
    column_width = round(_median([_float(layer.get("w")) for layer in narrow]), 2) if narrow else 0.0

    keyframed = [layer for layer in flat if layer.get("keyframes")]
    masks = [layer for layer in flat if layer.get("mask")]
    motion = {
        "frames": int(duration.get("frames") or 1),
        "fps": str(duration.get("fps") or "30/1"),
        "keyframed_layers": len(keyframed),
        "masked_layers": len(masks),
    }
    palette = {
        "background": background,
        "primary": colours[0]["hex"] if colours else background,
        "accent": colours[1]["hex"] if len(colours) > 1 else (colours[0]["hex"] if colours else background),
        "text": next(
            (
                _normalise_colour((layer.get("text") or {}).get("color"))
                for layer in visible
                if layer.get("kind") == "text"
            ),
            colours[0]["hex"] if colours else "#000000",
        ),
    }
    type_scale = {
        "families": families,
        "sizes": text_sizes,
        "ratio": round(text_sizes[-1] / text_sizes[0], 3) if len(text_sizes) > 1 and text_sizes[0] else None,
    }
    return {
        "canvas": {"width": width, "height": height, "background": background},
        "duration": duration,
        "layer_count": len(flat),
        "visible_layer_count": len(visible),
        "renderable_count": len([layer for layer in layers if layer.get("visible", True)]),
        "kinds": dict(kinds),
        "colours": colours,
        "palette": palette,
        "type": type_scale,
        "grid": {
            "columns": columns,
            "margin_px": margin,
            "gutter_px": gutter,
            "column_width_px": column_width,
            "right_margin_px": right,
            "top_margin_px": top,
            "bottom_margin_px": bottom,
        },
        "margins": {"left": margin, "right": right, "top": top, "bottom": bottom},
        "effects": dict(effects),
        "filters": dict(filters),
        "motion": motion,
        "layer_names": [str(layer.get("id") or layer.get("name") or "") for layer in visible],
    }


def requirements(analysis: dict[str, Any], document: dict[str, Any] | None = None) -> list[str]:
    requires: list[str] = []
    kinds = analysis.get("kinds") or {}
    for key in ("rect", "ellipse", "text", "image", "video", "group", "precomp"):
        if kinds.get(key):
            requires.append(key)
    if analysis.get("effects"):
        requires.append("effects")
    if analysis.get("filters"):
        requires.append("filters")
    if (analysis.get("motion") or {}).get("frames", 1) > 1:
        requires.append("timeline")
    if document and document.get("precomps"):
        requires.append("precomp")
    return requires


def _base_layer_params(layer: dict[str, Any], tool: str) -> dict[str, Any]:
    params: dict[str, Any] = {}
    for key in ("id", "name", "x", "y", "w", "h"):
        if key in layer:
            params[key] = layer[key]
    if tool in ("layer_add", "ellipse_add") and layer.get("fill"):
        params["fill"] = layer["fill"]
    if tool == "text_add":
        text = layer.get("text") or {}
        for key in ("text", "size", "color", "font", "weight", "line_height", "align"):
            if key in text:
                params[key] = text[key]
    if tool in ("image_add", "video_add"):
        content = layer.get("image") if tool == "image_add" else layer.get("video")
        if isinstance(content, dict):
            for key in ("src", "fit", "start_frame", "fps"):
                if key in content:
                    params[key] = content[key]
    opacity = _float(layer.get("opacity"), 1.0)
    if opacity != 1.0:
        params["opacity"] = opacity
    if layer.get("blend") and layer.get("blend") != "normal":
        params["blend"] = layer["blend"]
    return params


def _append_effects(layer: dict[str, Any], steps: list[dict[str, Any]]) -> None:
    for entry in layer.get("effects") or []:
        effect = entry.get("effect") or {}
        if not isinstance(effect, dict) or "type" not in effect:
            continue
        params = {"layer_id": layer.get("id"), **effect}
        steps.append({"tool": "effect_add", "params": params})


def _append_decorations(layer: dict[str, Any], steps: list[dict[str, Any]]) -> None:
    transform = layer.get("transform") or {}
    if any(
        _float(transform.get(key), default) != default
        for key, default in (
            ("scale_x", 1.0),
            ("scale_y", 1.0),
            ("rotation", 0.0),
            ("anchor_x", 0.5),
            ("anchor_y", 0.5),
        )
    ):
        steps.append(
            {
                "tool": "transform_set",
                "params": {
                    "layer_id": layer.get("id"),
                    "scale_x": _float(transform.get("scale_x"), 1.0),
                    "scale_y": _float(transform.get("scale_y"), 1.0),
                    "rotation": _float(transform.get("rotation"), 0.0),
                    "anchor_x": _float(transform.get("anchor_x"), 0.5),
                    "anchor_y": _float(transform.get("anchor_y"), 0.5),
                },
            }
        )
    timing = layer.get("timing") or {}
    if _float(timing.get("start_frame"), 0.0) or timing.get("end_frame") is not None:
        params = {"layer_id": layer.get("id"), "start_frame": int(_float(timing.get("start_frame"), 0.0))}
        if timing.get("end_frame") is not None:
            params["end_frame"] = int(_float(timing.get("end_frame"), 0.0))
        steps.append({"tool": "layer_timing_set", "params": params})
    if layer.get("mask"):
        steps.append({"tool": "mask_set", "params": {"layer_id": layer.get("id"), "mask": layer["mask"]}})
    for property_name, track in (layer.get("keyframes") or {}).items():
        for keyframe in track or []:
            params = {
                "layer_id": layer.get("id"),
                "property": property_name,
                "frame": int(_float(keyframe.get("frame"), 0.0)),
                "value": keyframe.get("value"),
            }
            if keyframe.get("easing"):
                params["easing"] = keyframe["easing"]
            steps.append({"tool": "keyframe_set", "params": params})
    _append_effects(layer, steps)


def build_recipe(document: dict[str, Any], recipe_id: str) -> dict[str, Any]:
    composition = document.get("composition") or {}
    canvas = composition.get("canvas") or {}
    duration = composition.get("duration") or {}
    steps: list[dict[str, Any]] = [
        {
            "tool": "doc_create",
            "params": {
                "width": int(canvas.get("width") or 800),
                "height": int(canvas.get("height") or 600),
                "background": canvas.get("background") or "#FFFFFF",
            },
        }
    ]
    frames = int(duration.get("frames") or 1)
    fps = str(duration.get("fps") or "30/1")
    if frames > 1 or fps != "30/1":
        steps.append({"tool": "timeline_set_duration", "params": {"frames": max(1, frames), "fps": fps}})

    def add_layers(layers: list[dict[str, Any]]) -> list[str]:
        ids: list[str] = []
        for layer in layers:
            if not layer.get("visible", True):
                continue
            kind = str(layer.get("kind") or "rect")
            layer_id = str(layer.get("id") or "")
            if not layer_id:
                continue
            if kind == "group":
                children = layer.get("children") or []
                child_ids = add_layers(children)
                if child_ids:
                    steps.append(
                        {
                            "tool": "group_add",
                            "params": {
                                "layer_ids": child_ids,
                                **({"id": layer_id} if layer_id else {}),
                                **({"name": layer["name"]} if layer.get("name") else {}),
                            },
                        }
                    )
                    _append_decorations(layer, steps)
                    ids.append(layer_id)
                continue
            if kind == "precomp":
                continue
            tool = {
                "rect": "layer_add",
                "ellipse": "ellipse_add",
                "text": "text_add",
                "image": "image_add",
                "video": "video_add",
            }.get(kind)
            if not tool:
                continue
            steps.append({"tool": tool, "params": _base_layer_params(layer, tool)})
            _append_decorations(layer, steps)
            ids.append(layer_id)
        return ids

    add_layers(composition.get("layers") or [])
    for entry in composition.get("filters") or []:
        effect = entry.get("filter") or {}
        if isinstance(effect, dict) and "type" in effect:
            steps.append({"tool": "filter_add", "params": dict(effect)})
    for track in composition.get("audio_tracks") or []:
        params = {"src": track.get("src")}
        if track.get("id"):
            params["id"] = track["id"]
        if _float(track.get("offset_frames"), 0.0):
            params["offset_frames"] = int(_float(track.get("offset_frames"), 0.0))
        if _float(track.get("volume"), 1.0) != 1.0:
            params["volume"] = _float(track.get("volume"), 1.0)
        steps.append({"tool": "audio_add", "params": params})
    steps.append({"tool": "render_preview", "params": {"scale": 0.5, "path": "cache/skill-preview.png"}})
    steps = [step for step in steps if step["params"].get("src") is not None or step["tool"] != "audio_add"]
    expect = [
        f"report.layer_count >= {len(composition.get('layers') or [])}",
        f"report.filter_count == {len(composition.get('filters') or [])}",
    ]
    return {"id": recipe_id, "version": 1, "steps": steps[:80], "expect": expect}


def recipe_from_trace(trace: list[dict[str, Any]], recipe_id: str) -> dict[str, Any]:
    steps: list[dict[str, Any]] = []
    editable = {
        "doc_create", "timeline_set_duration", "layer_add", "ellipse_add", "text_add",
        "image_add", "video_add", "group_add", "effect_add", "filter_add", "transform_set",
        "mask_set", "layer_timing_set", "keyframe_set", "audio_add", "render_preview",
    }
    for record in trace:
        name = None
        arguments: dict[str, Any] = {}
        if isinstance(record.get("params"), dict):
            name = record["params"].get("name")
            arguments = record["params"].get("arguments") or {}
        if not name:
            name = record.get("tool") or record.get("name")
            arguments = record.get("arguments") or record.get("params") or {}
        if name in editable and isinstance(arguments, dict):
            steps.append({"tool": name, "params": arguments})
    if not steps:
        raise ValueError("trace contains no editable UDE tool calls")
    return {
        "id": recipe_id,
        "version": 1,
        "steps": steps[:80],
        "expect": ["report.layer_count >= 1"],
    }


def build_manifest(
    *,
    skill_id: str,
    layer: str,
    name: str,
    thesis: str,
    when: list[str],
    when_not: list[str],
    tags: list[str],
    requirements_list: list[str],
    analysis: dict[str, Any] | None,
    document: dict[str, Any] | None,
    source: dict[str, Any],
    conflicts: list[str] | None = None,
    category: str = "other",
) -> dict[str, Any]:
    palette = (analysis or {}).get("palette") or {}
    type_scale = (analysis or {}).get("type") or {}
    grid = (analysis or {}).get("grid") or {}
    motion = (analysis or {}).get("motion") or {}
    parameters = {
        "palette": palette,
        "type": type_scale,
        "grid": grid,
        "texture": {
            "effects": (analysis or {}).get("effects") or {},
            "filters": (analysis or {}).get("filters") or {},
        },
        "motion": motion,
    }
    checks = [
        "canvas and margins follow the extracted grid",
        "palette stays within the declared roles",
        "text hierarchy keeps the extracted scale ratio",
        "preview has no missing assets",
    ]
    if (analysis or {}).get("filters"):
        checks.append("canvas filters remain in the declared order")
    return {
        "id": skill_id,
        "layer": layer,
        "category": category,
        "name": name,
        "version": "0.1.0",
        "status": "draft",
        "thesis": thesis,
        "when": when,
        "when_not": when_not,
        "requires": requirements_list,
        "conflicts": conflicts or [],
        "parameters": parameters,
        "checks": checks,
        "references_file": "references.json",
        "tags": tags,
        "source": source,
    }


def make_references(
    *,
    document: dict[str, Any] | None,
    design_path: Path | None,
    analysis: dict[str, Any] | None,
    urls: list[str],
    extra: list[dict[str, Any]],
) -> list[dict[str, Any]]:
    references: list[dict[str, Any]] = []
    if document is not None:
        digest = design_hash(document)
        references.append(
            {
                "url": f"design://sha256/{digest}",
                "title": "Source design snapshot",
                "author": "",
                "license": "unknown",
                "retrieved_at": date.today().isoformat(),
                "source_type": "primary",
                "confidence": "high",
                "measurements": {
                    "sha256": digest,
                    "canvas": (analysis or {}).get("canvas"),
                    "layer_count": (analysis or {}).get("layer_count"),
                },
                "notes": f"Derived from {design_path.name if design_path else 'design.json'}",
            }
        )
    for url in urls:
        references.append(
            {
                "url": url,
                "title": url,
                "author": "",
                "license": "unknown",
                "retrieved_at": date.today().isoformat(),
                "source_type": "unknown",
                "confidence": "low",
                "measurements": {},
                "notes": "Collected as a URL; fill title/author/license before publishing.",
            }
        )
    for item in extra:
        reference = {
            "url": item.get("url", ""),
            "title": item.get("title", item.get("url", "")),
            "author": item.get("author", ""),
            "license": item.get("license", "unknown"),
            "retrieved_at": item.get("retrieved_at", date.today().isoformat()),
            "source_type": item.get("source_type", "unknown"),
            "confidence": item.get("confidence", "low"),
            "measurements": item.get("measurements", {}),
            "notes": item.get("notes", ""),
        }
        references.append(reference)
    return references


def skill_markdown(
    *,
    manifest: dict[str, Any],
    analysis: dict[str, Any] | None,
    brief: str,
    recipe: dict[str, Any],
    references: list[dict[str, Any]],
) -> str:
    palette = (analysis or {}).get("palette") or {}
    grid = (analysis or {}).get("grid") or {}
    type_scale = (analysis or {}).get("type") or {}
    motion = (analysis or {}).get("motion") or {}
    when = "\n".join(f"- {item}" for item in manifest["when"])
    when_not = "\n".join(f"- {item}" for item in manifest["when_not"]) or "- none recorded"
    procedure = "\n".join(
        f"{index}. `{step['tool']}` — {', '.join(step['params'].keys()) or 'no params'}"
        for index, step in enumerate(recipe["steps"], 1)
    )
    evidence = "\n".join(f"- {item['title']} — {item['url']}" for item in references) or "- no references yet"
    return f"""# {manifest['name']}

> status: `{manifest['status']}` · layer: `{manifest['layer']}` · version: `{manifest['version']}`

## Thesis

{manifest['thesis']}

## When to use

{when}

## When not to use

{when_not}

## Extracted grammar

- Canvas: {((analysis or {}).get('canvas') or {}).get('width', '?')}×{((analysis or {}).get('canvas') or {}).get('height', '?')}, background `{palette.get('background', '?')}`
- Palette: primary `{palette.get('primary', '?')}`, accent `{palette.get('accent', '?')}`, text `{palette.get('text', '?')}`
- Type: sizes {type_scale.get('sizes') or []}, ratio {type_scale.get('ratio')}, families {type_scale.get('families') or []}
- Grid: {grid.get('columns', 1)} columns, margin {grid.get('margin_px', 0)}px, gutter {grid.get('gutter_px', 0)}px
- Motion: {motion.get('frames', 1)} frames @ {motion.get('fps', '30/1')}, {motion.get('keyframed_layers', 0)} keyframed layers
- Layer kinds: {(analysis or {}).get('kinds') or {}}

## Procedure

{procedure}

## Avoid

{when_not}

## Brief notes

{brief.strip() or '_No brief supplied; the design snapshot is the primary source._'}

## Evidence

{evidence}
"""


def test_fixture(brief: str, analysis: dict[str, Any] | None) -> dict[str, Any]:
    return {
        "brief": (brief.strip()[:800] or "Recreate the extracted visual language on a neutral brief."),
        "expect": {
            "canvas": (analysis or {}).get("canvas"),
            "layerCount": (analysis or {}).get("layer_count"),
            "palette": (analysis or {}).get("palette"),
            "filters": list(((analysis or {}).get("filters") or {}).keys()),
        },
    }
