"""Human-gated publish step for a validated draft."""

from __future__ import annotations

import json
import shutil
from datetime import date
from pathlib import Path
from typing import Any

from .validate import validate_package
from .yaml_lite import dumps_flow_map, loads_flow_map

LAYER_DIRS = {"logic": "logic", "profile": "profiles", "style": "styles", "technique": "techniques"}


def _load_index(path: Path) -> dict[str, Any]:
    if path.exists():
        with path.open(encoding="utf-8") as handle:
            data = json.load(handle)
        if isinstance(data, dict):
            return data
    return {"schemaVersion": 1, "updatedAt": date.today().isoformat(), "skills": []}


def publish(
    package: Path,
    *,
    repo_root: Path,
    knowledge_root: Path | None = None,
    approved_by: str,
    replace: bool = False,
) -> dict[str, Any]:
    approved_by = approved_by.strip()
    if not approved_by:
        raise ValueError("publish needs a human --approved-by name")
    report = validate_package(package, repo_root=repo_root, for_publish=True)
    if not report["ok"]:
        return {
            "ok": False,
            "errors": report["errors"],
            "warnings": report["warnings"],
            "stats": report["stats"],
        }
    manifest = loads_flow_map((package / "manifest.yaml").read_text(encoding="utf-8"))
    layer = manifest["layer"]
    skill_id = manifest["id"]
    knowledge = knowledge_root or (repo_root / "knowledge")
    target = (knowledge / "specialties" / skill_id) if layer == "specialty" else (knowledge / "skills" / LAYER_DIRS.get(layer, layer) / skill_id)
    if target.exists() and not replace:
        return {"ok": False, "errors": [f"target exists: {target}"], "warnings": [], "stats": report["stats"]}

    package_copy = package.resolve()
    if target.exists():
        shutil.rmtree(target)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(package_copy, target)
    manifest["status"] = "published"
    manifest["approvedBy"] = approved_by
    manifest["publishedAt"] = date.today().isoformat()
    (target / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
    review_path = target / "review.json"
    if review_path.exists():
        try:
            review = json.loads(review_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            review = {}
        if isinstance(review, dict):
            review["status"] = "published"
            review["reviewedBy"] = approved_by
            review["updatedAt"] = date.today().isoformat()
            review_path.write_text(json.dumps(review, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    changelog = target / "CHANGELOG.md"
    entry = f"\n## {date.today().isoformat()} — published\n\n- Approved by {approved_by}.\n"
    if changelog.exists():
        with changelog.open("a", encoding="utf-8") as handle:
            handle.write(entry)
    else:
        changelog.write_text(f"# Changelog\n{entry}", encoding="utf-8")

    index_path = knowledge / "index.json"
    index = _load_index(index_path)
    skills = [entry for entry in index.get("skills", []) if entry.get("id") != skill_id]
    skill_md = target / "SKILL.md"
    token_estimate = max(1, len(skill_md.read_text(encoding="utf-8")) // 4) if skill_md.exists() else 0
    skills.append(
        {
            "id": skill_id,
            "layer": layer,
            "category": manifest.get("category", "other"),
            "name": manifest.get("name", skill_id),
            "version": manifest.get("version", "0.1.0"),
            "status": "published",
            "path": f"specialties/{skill_id}" if layer == "specialty" else f"skills/{LAYER_DIRS.get(layer, layer)}/{skill_id}",
            "summary": manifest.get("summary", ""),
            "thesis": manifest.get("thesis", ""),
            "when": manifest.get("when", []),
            "whenNot": manifest.get("when_not", []),
            "requires": manifest.get("requires", []),
            "logic": manifest.get("logic", []),
            "always": bool(manifest.get("always", False)),
            "temporal": manifest.get("temporal", {}),
            "tags": manifest.get("tags", []),
            "executable": bool(manifest.get("executable", False)),
            "tokenEstimate": token_estimate,
            "updatedAt": date.today().isoformat(),
            "schemaVersion": manifest.get("schema_version", 1),
            "code": manifest.get("code", ""),
            "codeLabel": manifest.get("code_label", ""),
            "nameZh": manifest.get("name_zh", ""),
            "stage": manifest.get("stage", []),
            "blockTypes": manifest.get("block_types", []),
            "enhances": manifest.get("enhances", []),
            "softTensions": manifest.get("soft_tensions", []),
            "conflicts": manifest.get("conflicts", []),
            "alternatives": manifest.get("alternatives", []),
        }
    )
    skills.sort(key=lambda item: (item.get("layer", ""), item.get("id", "")))
    index["skills"] = skills
    index["updatedAt"] = date.today().isoformat()

    superseded: list[str] = []
    merge_path = package / "merge.json"
    if merge_path.exists():
        try:
            merge = json.loads(merge_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            merge = {}
        for source_id in merge.get("mergedFrom", []) if isinstance(merge, dict) else []:
            source_id = str(source_id)
            if source_id == skill_id:
                continue
            entry = next((item for item in skills if item.get("id") == source_id), None)
            if entry is None:
                continue
            source_path = knowledge / str(entry.get("path", ""))
            source_manifest = source_path / "manifest.yaml"
            if source_manifest.exists():
                try:
                    data = loads_flow_map(source_manifest.read_text(encoding="utf-8"))
                    data["status"] = "deprecated"
                    data["supersededBy"] = skill_id
                    source_manifest.write_text(dumps_flow_map(data), encoding="utf-8")
                except (OSError, ValueError):
                    continue
            entry["status"] = "deprecated"
            entry["supersededBy"] = skill_id
            entry["updatedAt"] = date.today().isoformat()
            superseded.append(source_id)

    index_path.parent.mkdir(parents=True, exist_ok=True)
    index_path.write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {
        "ok": True,
        "path": str(target),
        "id": skill_id,
        "superseded": superseded,
        "layer": layer,
        "approvedBy": approved_by,
        "warnings": report["warnings"],
    }
