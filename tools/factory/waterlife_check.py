#!/usr/bin/env python3
"""Water-Life brief isolation checks and plate fact summaries.

This tool is deliberately structural. It does not enforce prose length, byte
limits, or banned natural-language words: a visual direction may legitimately
mention camera terms. It only rejects broken hierarchy, dangling anchors,
cross-layer executable payloads, and absolute placement where a relative band
was promised.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from pathlib import Path
from typing import Any, Iterable

try:  # Pillow is optional for validate-brief, required for plate-summary.
    from PIL import Image, ImageDraw, ImageFilter
except ImportError:  # pragma: no cover - exercised only on a bare Python
    Image = ImageDraw = ImageFilter = None  # type: ignore[assignment]


MATERIAL_MODES = {"backdrop", "focal-subject", "graphic-mass", "reading", "bridge"}
VALUE_ZONES = {"light", "mid", "dark", "accent"}
TIER_VALUES = {"image-led", "balanced-dual", "info-ordered"}
WEIGHT_BANDS = {"primary", "secondary", "supporting", "ambient"}
TECHNIQUE_KEY = re.compile(r"^T\d{2,3}$")
ABSOLUTE_PARAM = re.compile(r"\b\d+(?:\.\d+)?px\b|position\s*:\s*\[", re.IGNORECASE)
ZONE_COLORS = {
    "dark": (28, 32, 38),
    "mid": (122, 128, 136),
    "light": (236, 234, 226),
    "accent": (217, 75, 32),
}
COPY_KEY = re.compile(r"^[A-Za-z_][A-Za-z0-9_.-]*$")


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(float(value))


def _nonempty(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _walk(value: Any) -> Iterable[tuple[str, Any]]:
    if isinstance(value, dict):
        for key, item in value.items():
            yield str(key), item
            yield from _walk(item)
    elif isinstance(value, list):
        for item in value:
            yield from _walk(item)


def _find_forbidden(value: Any, label: str) -> list[str]:
    errors: list[str] = []
    for key, item in _walk(value):
        if key in {"technique_hints", "techniques", "skill_ids"}:
            errors.append(f"{label}: forbidden technique assignment key {key!r}")
        if isinstance(item, list):
            strings = [entry for entry in item if isinstance(entry, str)]
            if strings and any(TECHNIQUE_KEY.fullmatch(entry.strip()) for entry in strings):
                errors.append(f"{label}: structured tag array names a Txx technique")
        if key == "steps" and isinstance(item, list) and any(
            isinstance(step, dict) and "tool" in step for step in item
        ):
            errors.append(f"{label}: executable drawing steps are not allowed")
    return errors


def _parse_copy_keys(text: str) -> set[str]:
    """Parse top-level and second-level YAML keys without PyYAML."""
    keys: set[str] = set()
    stack: list[tuple[int, str]] = []
    for raw in text.splitlines():
        line = raw.rstrip()
        if not line or line.lstrip().startswith("#") or ":" not in line:
            continue
        head = line.lstrip()
        if head.startswith("- "):
            continue
        indent = len(line) - len(head)
        key = head.split(":", 1)[0].strip().strip("'\"")
        if not key or not COPY_KEY.fullmatch(key):
            continue
        while stack and stack[-1][0] >= indent:
            stack.pop()
        keys.add(key)
        if indent <= 2:
            keys.add(key)
        stack.append((indent, key))
    return keys


def _load_copy_keys(path: Path) -> tuple[set[str], str]:
    try:
        import yaml  # type: ignore

        data = yaml.safe_load(path.read_text(encoding="utf-8"))
        if isinstance(data, dict):
            keys: set[str] = set()

            def visit(node: Any, depth: int = 0) -> None:
                if depth > 2:
                    return
                if isinstance(node, dict):
                    for key, child in node.items():
                        keys.add(str(key))
                        visit(child, depth + 1)

            visit(data)
            return keys, "yaml.safe_load"
    except ImportError:
        pass
    except Exception:
        pass
    return _parse_copy_keys(path.read_text(encoding="utf-8")), "stdlib-top-level-keys"


def _copy_refs(subject: dict[str, Any]) -> list[str]:
    refs = subject.get("content_refs")
    if refs is None:
        return []
    if isinstance(refs, str):
        refs = [refs]
    if not isinstance(refs, list):
        return []
    return [ref for ref in refs if isinstance(ref, str)]


def _anchor_id(item: Any) -> str | None:
    if isinstance(item, str):
        return item
    if isinstance(item, dict):
        value = item.get("subject_id", item.get("id"))
        return value if isinstance(value, str) else None
    return None


def _validate_band(band: Any, where: str) -> list[str]:
    if band is None:
        return []
    if not isinstance(band, list) or len(band) != 4 or not all(_is_number(value) for value in band):
        return [f"{where}.approx_placement.band must be four numbers [x0,y0,x1,y1]"]
    x0, y0, x1, y1 = (float(value) for value in band)
    if not (0.0 <= x0 < x1 <= 1.0 and 0.0 <= y0 < y1 <= 1.0):
        return [
            f"{where}.approx_placement.band must satisfy 0 <= x0 < x1 <= 1 and 0 <= y0 < y1 <= 1; "
            "use normalized relative bounds, not absolute pixels"
        ]
    return []


def validate_brief(brief_path: str | Path, copy_path: str | Path | None = None) -> dict[str, Any]:
    errors: list[str] = []
    warnings: list[str] = []
    path = Path(brief_path)
    try:
        brief = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return {"ok": False, "errors": [f"cannot read brief: {error}"], "warnings": []}
    if not isinstance(brief, dict):
        return {"ok": False, "errors": ["brief root must be an object"], "warnings": []}

    if brief.get("system") != "water-life":
        errors.append('system must be "water-life"')
    density = brief.get("topic_density")
    if not isinstance(density, dict):
        errors.append("topic_density must be an object")
    else:
        if density.get("tier") not in TIER_VALUES:
            errors.append("topic_density.tier must be image-led / balanced-dual / info-ordered")
        if not _nonempty(density.get("rationale")):
            errors.append("topic_density.rationale must be a non-empty string")

    continuity = brief.get("continuity")
    if not isinstance(continuity, dict) or not continuity:
        errors.append("continuity must be a non-empty object")
    else:
        roles = {
            "palette": any(key in continuity for key in ("palette", "colors", "palette_roles")),
            "type": any(key in continuity for key in ("typography", "type", "font", "type_family")),
            "light": any(key in continuity for key in ("light", "key_light", "key_dir", "lighting")),
        }
        for role, present in roles.items():
            if not present:
                errors.append(f"continuity must declare {role}-family continuity")

    subjects = brief.get("subjects")
    if not isinstance(subjects, list) or not subjects:
        errors.append("subjects must be a non-empty list")
        subjects = []
    by_id: dict[str, dict[str, Any]] = {}
    subject_index: dict[str, int] = {}
    for index, subject in enumerate(subjects):
        where = f"subjects[{index}]"
        if not isinstance(subject, dict):
            errors.append(f"{where} must be an object")
            continue
        subject_id = subject.get("subject_id")
        if not _nonempty(subject_id):
            errors.append(f"{where}.subject_id must be non-empty")
        elif subject_id in by_id:
            errors.append(f"{where}.subject_id is duplicated: {subject_id}")
        else:
            by_id[subject_id] = subject
            subject_index[subject_id] = index
        wave = subject.get("wave")
        if not isinstance(wave, int) or isinstance(wave, bool) or wave < 1:
            errors.append(f"{where}.wave must be an integer >= 1")
        if not _nonempty(subject.get("intent")):
            errors.append(f"{where}.intent must be a non-empty string")
        if subject.get("material_mode") not in MATERIAL_MODES:
            errors.append(f"{where}.material_mode is invalid")
        if subject.get("value_zone") not in VALUE_ZONES:
            errors.append(f"{where}.value_zone is invalid")
        depth = subject.get("depth_layer")
        if not isinstance(depth, dict) or not _is_number(depth.get("z_plane")):
            errors.append(f"{where}.depth_layer.z_plane must be a finite number")
        if not _nonempty(subject.get("visual_direction")):
            errors.append(f"{where}.visual_direction must be a non-empty string")
        if not isinstance(subject.get("handoff_interface"), dict):
            errors.append(f"{where}.handoff_interface must be an object")
        if not _nonempty(subject.get("open_to_block")):
            errors.append(f"{where}.open_to_block must be a non-empty string")
        if isinstance(subject.get("visual_direction"), str) and ABSOLUTE_PARAM.search(subject["visual_direction"]):
            warnings.append(f"{where}.visual_direction looks like it contains absolute pixel geometry; keep prose non-binding")
        band = subject.get("approx_placement")
        if isinstance(band, dict):
            errors.extend(_validate_band(band.get("band"), where))
        errors.extend(_find_forbidden(subject, where))

    errors.extend(_find_forbidden(brief, "brief"))

    anchor_stage = brief.get("anchor_stage")
    primary = anchor_stage.get("primary_anchors") if isinstance(anchor_stage, dict) else None
    primary_ids: set[str] = set()
    if not isinstance(primary, list) or not primary:
        errors.append("anchor_stage.primary_anchors must be a non-empty list")
    else:
        for index, item in enumerate(primary):
            anchor = _anchor_id(item)
            if not anchor or anchor not in by_id:
                errors.append(f"anchor_stage.primary_anchors[{index}] does not reference a subject")
                continue
            primary_ids.add(anchor)
            if by_id[anchor].get("wave") != 1:
                errors.append(f"anchor {anchor} must have wave == 1")

    for subject in subjects:
        if not isinstance(subject, dict):
            continue
        subject_id = subject.get("subject_id")
        wave = subject.get("wave")
        if not isinstance(wave, int) or isinstance(wave, bool) or wave < 2:
            continue
        if subject.get("material_mode") == "backdrop":
            continue
        relative = subject.get("relative_to")
        refs: list[str] = []
        if isinstance(relative, str):
            refs = [relative]
        elif isinstance(relative, list):
            refs = [item for item in (_anchor_id(entry) for entry in relative) if item]
        if not refs:
            errors.append(f"{subject_id}.relative_to is required for a non-backdrop wave >= 2 subject")
            continue
        for ref in refs:
            if ref not in by_id:
                errors.append(f"subject {subject_id} relative_to references unknown {ref}")
                continue
            if by_id[ref].get("wave") >= wave and ref not in primary_ids:
                errors.append(f"subject {subject_id} relative_to must reference an earlier wave or an existing anchor")
            if by_id[ref].get("wave") == wave and ref not in primary_ids:
                errors.append(f"subject {subject_id} relative_to same-wave reference must be an anchor")

    mountain_info: dict[str, Any] = {"provided": False, "path_length": 0, "subjects": []}
    mountain = brief.get("mountain")
    if mountain is not None:
        mountain_info["provided"] = True
        if not isinstance(mountain, dict):
            errors.append("mountain must be an object")
        else:
            expected_path = mountain.get("expected_path")
            path_subjects: list[str] = []
            seen_path: set[str] = set()
            last_order: int | None = None
            if not isinstance(expected_path, list) or not expected_path:
                errors.append("mountain.expected_path must be a non-empty list")
            else:
                for index, entry in enumerate(expected_path):
                    where = f"mountain.expected_path[{index}]"
                    if isinstance(entry, str):
                        if not _nonempty(entry):
                            errors.append(f"{where} must be a non-empty string")
                            continue
                        subject_id = entry
                    elif isinstance(entry, dict):
                        subject_id = entry.get("subject_id")
                        if not _nonempty(subject_id):
                            errors.append(f"{where}.subject_id must be a non-empty string")
                            continue
                        if "order" in entry and entry["order"] is not None:
                            order = entry["order"]
                            if not isinstance(order, int) or isinstance(order, bool) or order < 1:
                                errors.append(f"{where}.order must be an integer >= 1")
                            else:
                                if last_order is not None and order <= last_order:
                                    errors.append(f"{where}.order must be strictly ascending")
                                last_order = order
                        if "weight_band" in entry and entry["weight_band"] is not None:
                            if entry["weight_band"] not in WEIGHT_BANDS:
                                errors.append(
                                    f"{where}.weight_band must be one of {sorted(WEIGHT_BANDS)}"
                                )
                        if "note" in entry and entry["note"] is not None and not isinstance(entry["note"], str):
                            errors.append(f"{where}.note must be a string")
                    else:
                        errors.append(f"{where} must be a non-empty string or object")
                        continue

                    if subject_id not in by_id:
                        errors.append(f"{where} references unknown subject_id: {subject_id}")
                    if subject_id in seen_path:
                        errors.append(f"{where} duplicates subject_id: {subject_id}")
                    else:
                        seen_path.add(subject_id)
                        path_subjects.append(subject_id)

            mountain_info["path_length"] = len(path_subjects)
            mountain_info["subjects"] = path_subjects

            transitions = mountain.get("expected_transitions")
            if transitions is not None:
                if not isinstance(transitions, list):
                    errors.append("mountain.expected_transitions must be a list")
                else:
                    for index, item in enumerate(transitions):
                        where = f"mountain.expected_transitions[{index}]"
                        if isinstance(item, list) and len(item) == 2:
                            from_id, to_id = item[0], item[1]
                        elif isinstance(item, dict):
                            from_id, to_id = item.get("from"), item.get("to")
                        else:
                            errors.append(f"{where} must be [from_id, to_id] or {{\"from\": id, \"to\": id}}")
                            continue
                        if not _nonempty(from_id) or not _nonempty(to_id):
                            errors.append(f"{where} endpoints must be non-empty strings")
                            continue
                        if from_id not in by_id:
                            errors.append(f"{where} references unknown from subject_id: {from_id}")
                        if to_id not in by_id:
                            errors.append(f"{where} references unknown to subject_id: {to_id}")
                        if from_id == to_id:
                            errors.append(f"{where} must not be a self-loop: {from_id}")

    copy_info: dict[str, Any] = {"provided": False, "mode": None, "checked": [], "missing": []}
    if copy_path is not None:
        copy_info["provided"] = True
        try:
            keys, mode = _load_copy_keys(Path(copy_path))
            copy_info["mode"] = mode
            for subject in subjects:
                if not isinstance(subject, dict):
                    continue
                for ref in _copy_refs(subject):
                    if not ref.startswith("copy."):
                        continue
                    leaf = ref.split(".", 1)[1]
                    copy_info["checked"].append(ref)
                    if leaf not in keys:
                        copy_info["missing"].append(ref)
                        errors.append(f"content_refs {ref} is dangling in copy contract")
        except OSError as error:
            errors.append(f"cannot read copy contract: {error}")

    return {
        "ok": not errors,
        "system": brief.get("system"),
        "subject_count": len(subjects),
        "waves": sorted({subject.get("wave") for subject in subjects if isinstance(subject.get("wave"), int)}),
        "errors": errors,
        "warnings": warnings,
        "copy_check": copy_info,
        "mountain_check": mountain_info,
    }


def _hex_rgb(value: str) -> tuple[int, int, int]:
    text = value.strip().lstrip("#")
    if len(text) != 6:
        raise ValueError("color must be #RRGGBB")
    return int(text[0:2], 16), int(text[2:4], 16), int(text[4:6], 16)


def _luma(pixel: tuple[int, int, int]) -> float:
    return 0.2126 * pixel[0] + 0.7152 * pixel[1] + 0.0722 * pixel[2]


def _zone(mean: float) -> str:
    return "dark" if mean < 75 else "mid" if mean < 180 else "light"


def _load_rgb(path: str | Path, bg: tuple[int, int, int]) -> "Image.Image":
    if Image is None:
        raise RuntimeError("Pillow is required for plate-summary")
    image = Image.open(path)
    if image.mode in {"RGBA", "LA"}:
        image = image.convert("RGBA")
        canvas = Image.new("RGBA", image.size, (*bg, 255))
        canvas.alpha_composite(image)
        return canvas.convert("RGB")
    return image.convert("RGB")


def _grid_means(image: "Image.Image", columns: int, rows: int) -> list[list[dict[str, Any]]]:
    width, height = image.size
    pixels = image.load()
    cells: list[list[dict[str, Any]]] = []
    for row in range(rows):
        y0, y1 = round(row * height / rows), round((row + 1) * height / rows)
        line: list[dict[str, Any]] = []
        for column in range(columns):
            x0, x1 = round(column * width / columns), round((column + 1) * width / columns)
            total = 0.0
            count = 0
            for y in range(y0, y1):
                for x in range(x0, x1):
                    total += _luma(pixels[x, y])
                    count += 1
            mean = round(total / count) if count else 0
            line.append({"mean": mean, "band": _zone(mean)})
        cells.append(line)
    return cells


def _quiet_zones(image: "Image.Image", bg: tuple[int, int, int]) -> list[dict[str, Any]]:
    width, height = image.size
    columns, rows = 12, 8
    pixels = image.load()
    cells: list[list[bool]] = []
    means: list[list[float]] = []
    for row in range(rows):
        y0, y1 = round(row * height / rows), round((row + 1) * height / rows)
        quiet_line: list[bool] = []
        mean_line: list[float] = []
        for column in range(columns):
            x0, x1 = round(column * width / columns), round((column + 1) * width / columns)
            values: list[float] = []
            for y in range(y0, y1):
                for x in range(x0, x1):
                    values.append(_luma(pixels[x, y]))
            mean = sum(values) / len(values) if values else 0.0
            variance = sum((value - mean) ** 2 for value in values) / len(values) if values else 0.0
            deviation = math.sqrt(variance)
            manhattan = abs(mean - _luma(bg))
            quiet_line.append(deviation <= 12.0 and (manhattan <= 32.0 or mean < 55.0 or mean > 210.0))
            mean_line.append(mean)
        cells.append(quiet_line)
        means.append(mean_line)

    seen: set[tuple[int, int]] = set()
    components: list[dict[str, Any]] = []
    for row in range(rows):
        for column in range(columns):
            if not cells[row][column] or (row, column) in seen:
                continue
            stack = [(row, column)]
            seen.add((row, column))
            members: list[tuple[int, int]] = []
            while stack:
                current = stack.pop()
                members.append(current)
                for dr, dc in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                    nr, nc = current[0] + dr, current[1] + dc
                    if 0 <= nr < rows and 0 <= nc < columns and cells[nr][nc] and (nr, nc) not in seen:
                        seen.add((nr, nc))
                        stack.append((nr, nc))
            xs = [entry[1] for entry in members]
            ys = [entry[0] for entry in members]
            x0, x1 = min(xs), max(xs) + 1
            y0, y1 = min(ys), max(ys) + 1
            area = len(members)
            mean = sum(means[y][x] for y, x in members) / len(members)
            components.append(
                {
                    "bbox": [round(x0 / columns, 3), round(y0 / rows, 3), round(x1 / columns, 3), round(y1 / rows, 3)],
                    "cells": area,
                    "mean": round(mean, 1),
                    "band": _zone(mean),
                }
            )
    components.sort(key=lambda item: (item["cells"], item["mean"]), reverse=True)
    return components[:3]


def plate_summary(
    image_path: str | Path,
    out_json: str | Path,
    *,
    bg: str = "#EFECE4",
    notan_out: str | Path | None = None,
    brief_path: str | Path | None = None,
    massing_out: str | Path | None = None,
) -> dict[str, Any]:
    if Image is None:
        raise RuntimeError("Pillow is required for plate-summary")
    bg_rgb = _hex_rgb(bg)
    image = _load_rgb(image_path, bg_rgb)
    width, height = image.size
    pixels = image.load()
    means = [m for row in _grid_means(image, 3, 3) for cell in row for m in [cell["mean"]]]
    total_luma = 0.0
    for y in range(height):
        for x in range(width):
            total_luma += _luma(pixels[x, y])
    bg_luma = _luma(bg_rgb)
    non_bg = 0
    x0, y0, x1, y1 = width, height, -1, -1
    for y in range(height):
        for x in range(width):
            r, g, b = pixels[x, y]
            if abs(r - bg_rgb[0]) + abs(g - bg_rgb[1]) + abs(b - bg_rgb[2]) > 24:
                non_bg += 1
                x0, y0, x1, y1 = min(x0, x), min(y0, y), max(x1, x), max(y1, y)
    summary: dict[str, Any] = {
        "width": width,
        "height": height,
        "bg_hex": bg if bg.startswith("#") else f"#{bg}",
        "bt709_mean": round(total_luma / (width * height), 1),
        "luminance_grid_3x3": _grid_means(image, 3, 3),
        "non_bg_coverage": round(non_bg / (width * height), 4),
        "non_bg_bbox_norm": None
        if x1 < 0
        else [round(x0 / width, 3), round(y0 / height, 3), round((x1 + 1) / width, 3), round((y1 + 1) / height, 3)],
        "quiet_zones_norm": _quiet_zones(image, bg_rgb),
    }
    summary["luminance_mean_3x3"] = round(sum(means) / len(means), 1)
    summary["bg_bt709"] = round(bg_luma, 1)

    if notan_out is not None:
        gray = image.convert("L")
        notan_width = 480
        notan_height = max(1, round(height * notan_width / width))
        gray = gray.resize((notan_width, notan_height), Image.Resampling.LANCZOS)
        gray = gray.filter(ImageFilter.GaussianBlur(radius=2.0))
        Path(notan_out).parent.mkdir(parents=True, exist_ok=True)
        gray.save(notan_out)
        summary["notan"] = {"path": str(notan_out), "width": notan_width, "height": notan_height}

    if massing_out is not None:
        if brief_path is None:
            raise ValueError("--massing-out requires --brief")
        brief = json.loads(Path(brief_path).read_text(encoding="utf-8"))
        subjects = brief.get("subjects", []) if isinstance(brief, dict) else []
        placed: list[dict[str, Any]] = []
        skipped: list[str] = []
        for subject in subjects:
            if not isinstance(subject, dict):
                continue
            band = subject.get("approx_placement", {}).get("band") if isinstance(subject.get("approx_placement"), dict) else None
            if not isinstance(band, list) or len(band) != 4:
                skipped.append(str(subject.get("subject_id")))
                continue
            depth = subject.get("depth_layer", {})
            z = depth.get("z_plane", 0.0) if isinstance(depth, dict) else 0.0
            placed.append({"subject": subject, "band": band, "z": z if _is_number(z) else 0.0})
        placed.sort(key=lambda item: item["z"])
        panel = Image.new("RGB", (480, 270), bg_rgb)
        draw = ImageDraw.Draw(panel)
        for item in placed:
            subject = item["subject"]
            x0, y0, x1, y1 = (float(value) for value in item["band"])
            color = ZONE_COLORS.get(subject.get("value_zone"), ZONE_COLORS["mid"])
            draw.rectangle([x0 * 480, y0 * 270, x1 * 480, y1 * 270], fill=color, outline=(20, 22, 26))
            draw.text((x0 * 480 + 4, y0 * 270 + 4), f"{subject.get('subject_id')} W{subject.get('wave')}", fill=(255, 255, 255))
        right = image.convert("L").resize((480, 270), Image.Resampling.LANCZOS).filter(ImageFilter.GaussianBlur(radius=2.0))
        canvas = Image.new("RGB", (960, 270), (255, 255, 255))
        canvas.paste(panel, (0, 0))
        canvas.paste(right.convert("RGB"), (480, 0))
        Path(massing_out).parent.mkdir(parents=True, exist_ok=True)
        canvas.save(massing_out)
        summary["massing"] = {"path": str(massing_out), "width": 960, "height": 270, "subjects": len(placed), "skipped": skipped}

    Path(out_json).parent.mkdir(parents=True, exist_ok=True)
    Path(out_json).write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return summary


def _emit(payload: dict[str, Any], code: int = 0) -> int:
    print(json.dumps(payload, ensure_ascii=False, separators=(",", ":")))
    return code


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Water-Life structural checks and plate summaries")
    subparsers = parser.add_subparsers(dest="command", required=True)
    validate = subparsers.add_parser("validate-brief")
    validate.add_argument("brief")
    validate.add_argument("--copy")
    summary = subparsers.add_parser("plate-summary")
    summary.add_argument("image")
    summary.add_argument("--out-json", required=True)
    summary.add_argument("--bg", default="#EFECE4")
    summary.add_argument("--notan-out")
    summary.add_argument("--brief")
    summary.add_argument("--massing-out")
    args = parser.parse_args(argv)
    try:
        if args.command == "validate-brief":
            result = validate_brief(args.brief, args.copy)
            return _emit(result, 0 if result["ok"] else 1)
        result = plate_summary(
            args.image,
            args.out_json,
            bg=args.bg,
            notan_out=args.notan_out,
            brief_path=args.brief,
            massing_out=args.massing_out,
        )
        return _emit(result, 0)
    except Exception as error:  # CLI contract: always a compact JSON result.
        return _emit({"ok": False, "error": f"{type(error).__name__}: {error}"}, 1)


if __name__ == "__main__":
    raise SystemExit(main())
