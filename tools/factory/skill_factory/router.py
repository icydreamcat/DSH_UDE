"""Weighted style router prototype.

The router is deliberately small: an LLM/agent proposes a StyleDecision, and
this module resolves it deterministically against the registered skill catalog.
It never mutates a document.
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
from typing import Any

from .yaml_lite import loads_flow_map

MAX_STYLES = 4
MIN_PRIMARY = 0.5
SECONDARY_MIN = 0.15


def _manifest(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    try:
        return loads_flow_map(path.read_text(encoding="utf-8"))
    except ValueError:
        return {}


def _json(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return {}
    return value if isinstance(value, dict) else {}


def _packages(workspace: Path) -> list[tuple[str, Path, dict[str, Any]]]:
    root = workspace / "research"
    out = []
    for package in sorted(root.glob("*/draft")):
        manifest = _manifest(package / "manifest.yaml")
        if manifest:
            out.append((package.parent.name, package, manifest))
    return out


def catalog(workspace: Path, layer: str) -> dict[str, dict[str, Any]]:
    rows = {}
    for slug, package, manifest in _packages(workspace):
        if manifest.get("layer") != layer:
            continue
        rows[str(manifest.get("id") or slug)] = {
            "id": str(manifest.get("id") or slug),
            "package": package,
            "manifest": manifest,
            "summary": manifest.get("summary") or manifest.get("thesis") or "",
            "contract": manifest.get("style_contract") if layer == "style" else None,
        }
    return rows


def _normalise_weights(styles: list[dict[str, Any]]) -> tuple[list[dict[str, Any]], list[str]]:
    warnings: list[str] = []
    if not styles:
        raise ValueError("styles must not be empty")
    if len(styles) > MAX_STYLES:
        raise ValueError(f"at most {MAX_STYLES} styles are allowed")
    seen = set()
    cleaned = []
    for item in styles:
        sid = str(item.get("id") or "").strip()
        if not sid:
            raise ValueError("style id is required")
        if sid in seen:
            raise ValueError(f"duplicate style id: {sid}")
        seen.add(sid)
        try:
            weight = float(item.get("weight"))
        except (TypeError, ValueError):
            raise ValueError(f"invalid weight for {sid}")
        if weight <= 0:
            raise ValueError(f"weight must be positive for {sid}")
        cleaned.append({**item, "id": sid, "weight": weight})
    total = sum(item["weight"] for item in cleaned)
    for item in cleaned:
        item["weight"] = round(item["weight"] / total, 6)
    weights = sorted((item["weight"] for item in cleaned), reverse=True)
    if sum(1 for w in weights if w >= MIN_PRIMARY) != 1:
        raise ValueError("exactly one style must carry at least 0.5 normalized weight")
    if warnings:
        return cleaned, warnings
    return cleaned, warnings


def _role(weight: float) -> str:
    if weight >= MIN_PRIMARY:
        return "primary"
    if weight >= SECONDARY_MIN:
        return "secondary"
    return "accent"


def resolve(decision: dict[str, Any], workspace: Path) -> dict[str, Any]:
    errors: list[str] = []
    warnings: list[str] = []
    try:
        styles, warnings = _normalise_weights(decision.get("styles") or [])
    except ValueError as exc:
        return {"ok": False, "errors": [str(exc)], "warnings": [], "framework": None}

    style_catalog = catalog(workspace, "style")
    profile_catalog = catalog(workspace, "profile")
    technique_catalog = catalog(workspace, "technique")

    for item in styles:
        if item["id"] not in style_catalog:
            errors.append(f"unknown style id: {item['id']}")
        item["role"] = _role(item["weight"])

    profile_id = str(decision.get("profile") or "").strip()
    if not profile_id:
        errors.append("profile is required")
    elif profile_id not in profile_catalog:
        errors.append(f"unknown profile id: {profile_id}")

    for tid in decision.get("techniques") or []:
        if tid not in technique_catalog:
            errors.append(f"unknown technique id: {tid}")

    if errors:
        return {"ok": False, "errors": errors, "warnings": warnings, "framework": None}

    primary = next(item for item in styles if item["role"] == "primary")
    primary_row = style_catalog[primary["id"]]
    primary_contract = primary_row.get("contract") or {}
    invariants = primary_contract.get("invariants") or primary_contract.get("principles") or []
    modules: list[dict[str, Any]] = []
    routes: list[dict[str, Any]] = []
    gates = list(primary_contract.get("gates") or [])

    for item in styles:
        row = style_catalog[item["id"]]
        contract = row.get("contract") or {}
        if not contract:
            warnings.append(f"style {item['id']} has no style_contract; using summary only")
        if item["role"] != "primary":
            for module in contract.get("optional_modules") or contract.get("modules") or []:
                modules.append({"style": item["id"], "module": module, "weight": item["weight"]})
            for gate in contract.get("gates") or []:
                gates.append(f"{item['id']}: {gate}")
        for route in contract.get("routes") or []:
            if isinstance(route, dict):
                routes.append({"style": item["id"], "weight": item["weight"], "role": item["role"], **route})

    # Resolve duplicate needs: primary wins; non-primary conflicts become deviations.
    by_need: dict[str, list[dict[str, Any]]] = {}
    for route in routes:
        need = str(route.get("need") or "")
        if need:
            by_need.setdefault(need, []).append(route)
    chosen_routes = []
    conflicts = []
    for need, items in by_need.items():
        items.sort(key=lambda x: (-x["weight"], x["role"] != "primary"))
        chosen = items[0]
        chosen_routes.append(chosen)
        for other in items[1:]:
            if other.get("skill") != chosen.get("skill") or other.get("range") != chosen.get("range"):
                conflicts.append({"need": need, "chosen": chosen, "rejected": other})
    if conflicts:
        warnings.append("style route conflicts were resolved in favour of the primary")

    # Resolve style modules (M01–M22). A module inherits the weight of the
    # style that routes to it; duplicate modules are summed.
    module_registry = {
        item.get("code"): item
        for item in _json(workspace / "reference-analysis" / "style_modules.json").get("modules", [])
        if item.get("code")
    }
    if not module_registry:
        module_registry = {
            item.get("code"): item
            for item in _json(workspace / "research" / "_style_modules.json").get("modules", [])
            if item.get("code")
        }
    code_registry = _json(workspace / "research" / "_skill_codes.json").get("codes", {})
    module_scores: dict[str, float] = {}
    module_sources: dict[str, list[str]] = {}
    for item in styles:
        row = style_catalog[item["id"]]
        module_codes = row["manifest"].get("module_routes") or (
            (row["manifest"].get("style_contract") or {}).get("module_routes")
        ) or []
        for code in module_codes:
            if code in module_registry:
                module_scores[code] = round(module_scores.get(code, 0.0) + item["weight"], 6)
                module_sources.setdefault(code, []).append(item["id"])
            else:
                warnings.append(f"style {item['id']} routes unknown module {code}")
    selected_modules = []
    for code, weight in sorted(module_scores.items(), key=lambda kv: (-kv[1], kv[0])):
        row = module_registry[code]
        technique = (row.get("technique") or [None])[0]
        selected_modules.append({
            "code": code,
            "id": row.get("id"),
            "function": row.get("function"),
            "weight": weight,
            "sources": module_sources.get(code, []),
            "technique": technique,
            "technique_code": code_registry.get(technique, {}).get("code"),
            "gates": row.get("gates") or [],
            "alternatives": [],
        })
    # Only one image language can own the frame. Keep the heavier module and
    # surface the rejected one as an alternative rather than silently merging.
    image_modules = [m for m in selected_modules if str(m["id"]).startswith("image.")]
    if len(image_modules) > 1:
        winner = image_modules[0]
        for other in image_modules[1:]:
            winner["alternatives"].append({"code": other["code"], "id": other["id"], "weight": other["weight"]})
            selected_modules = [m for m in selected_modules if m["code"] != other["code"]]

    profile_row = profile_catalog[profile_id]
    profile_manifest = profile_row["manifest"]
    profile_checks = list(profile_manifest.get("checks") or [])
    techniques = []
    for tid in decision.get("techniques") or []:
        row = technique_catalog[tid]
        techniques.append({"id": tid, "name": row["manifest"].get("name") or tid, "summary": row["summary"]})

    module_techniques = []
    for module in selected_modules:
        technique = module.get("technique")
        if technique and technique not in [item["id"] for item in techniques]:
            module_techniques.append({
                "id": technique,
                "name": technique_catalog.get(technique, {}).get("manifest", {}).get("name", technique),
                "summary": technique_catalog.get(technique, {}).get("summary", ""),
                "via": module["code"],
                "module_function": module["function"],
            })
    techniques.extend(module_techniques)
    framework = {
        "status": "draft",
        "styles": [
            {
                "id": item["id"],
                "weight": item["weight"],
                "role": item["role"],
                **({"reason": item["reason"]} if item.get("reason") else {}),
            }
            for item in styles
        ],
        "primary": primary["id"],
        "profile": {"id": profile_id, "name": profile_manifest.get("name") or profile_id, "checks": profile_checks},
        "invariants": invariants,
        "modules": selected_modules,
        "module_alternatives": [m for m in selected_modules if m.get("alternatives")],
        "deviations": list(decision.get("deviations") or []),
        "techniques": techniques,
        "routes": chosen_routes,
        "gates": gates + profile_checks,
        "conflicts": conflicts,
    }
    return {"ok": True, "errors": [], "warnings": warnings, "framework": framework}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Resolve a StyleDecision into a framework")
    parser.add_argument("--decision", required=True, help="StyleDecision JSON file")
    parser.add_argument("--workspace", default=os.environ.get("UDE_WORKSPACE", str(Path.cwd() / "output")), help="workspace containing research/")
    parser.add_argument("--output", help="optional output JSON path")
    args = parser.parse_args(argv)
    decision = json.loads(Path(args.decision).read_text(encoding="utf-8"))
    result = resolve(decision, Path(args.workspace))
    text = json.dumps(result, ensure_ascii=False, indent=2) + "\n"
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
