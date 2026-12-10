"""Schema, capability, evidence and budget validation for skill packages."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from .capabilities import load_tool_names
from .schema import load_schema, validate as validate_schema
from .yaml_lite import loads_flow_map


V2_SECTIONS = ["决策提问", "核心判断与原理", "技法与相对比例配方", "反偷懒黑名单", "视觉自检清单"]


def _v2_sections(text: str) -> dict[str, Any]:
    headings = [line[3:].strip() for line in text.splitlines() if line.startswith("## ")]
    present = [heading for heading in V2_SECTIONS if heading in headings]
    missing = [heading for heading in V2_SECTIONS if heading not in headings]
    return {"required": V2_SECTIONS, "present": present, "missing": missing, "complete": not missing}


def _read_json(path: Path) -> Any:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def validate_package(
    package: Path,
    *,
    repo_root: Path,
    for_publish: bool = False,
) -> dict[str, Any]:
    errors: list[str] = []
    warnings: list[str] = []
    package = package.resolve()
    schema_path = repo_root / "schemas" / "skill.schema.json"
    schema = load_schema(schema_path)
    definitions = schema.get("$defs", {})

    manifest_path = package / "manifest.yaml"
    recipe_path = package / "recipe.yaml"
    skill_path = package / "SKILL.md"
    if not manifest_path.exists():
        return {"ok": False, "errors": ["manifest.yaml is missing"], "warnings": [], "stats": {}}

    try:
        manifest = loads_flow_map(manifest_path.read_text(encoding="utf-8"))
    except ValueError as error:
        return {"ok": False, "errors": [f"manifest.yaml: {error}"], "warnings": [], "stats": {}}
    errors.extend(f"manifest: {item}" for item in validate_schema(manifest, definitions["manifest"], schema))

    layer = manifest.get("layer")
    status = manifest.get("status")
    if status not in {"draft", "agent-reviewed", "human-approved", "published", "deprecated"}:
        errors.append(f"manifest: invalid status {status!r}")
    if package.name not in {"draft", "package"} and package.name != manifest.get("id"):
        warnings.append(f"directory name {package.name!r} differs from id {manifest.get('id')!r}")

    recipe: dict[str, Any] | None = None
    if recipe_path.exists():
        try:
            recipe = loads_flow_map(recipe_path.read_text(encoding="utf-8"))
        except ValueError as error:
            errors.append(f"recipe.yaml: {error}")
        else:
            errors.extend(f"recipe: {item}" for item in validate_schema(recipe, definitions["recipe"], schema))
    elif layer == "technique":
        warnings.append("technique has no recipe.yaml; reference-only technique")

    tool_names = load_tool_names(repo_root)
    if recipe:
        for index, step in enumerate(recipe.get("steps", [])):
            tool = step.get("tool") if isinstance(step, dict) else None
            if tool not in tool_names:
                errors.append(f"recipe.steps[{index}]: unknown engine tool {tool!r}")

    variants_path = package / "variants.yaml"
    if manifest.get("canonical") and not variants_path.exists():
        errors.append("canonical technique needs variants.yaml")
    if variants_path.exists():
        try:
            variants = loads_flow_map(variants_path.read_text(encoding="utf-8"))
        except ValueError as error:
            errors.append(f"variants.yaml: {error}")
            variants = {}
        if variants:
            if variants.get("canonical") != manifest.get("id"):
                errors.append("variants.yaml: canonical must equal manifest id")
            entries = variants.get("variants") or []
            if not entries:
                errors.append("variants.yaml: variants must not be empty")
            aliases = variants.get("aliases") or []
            if not isinstance(aliases, list):
                errors.append("variants.yaml: aliases must be a list")
                aliases = []
            for index, variant in enumerate(entries):
                if not isinstance(variant, dict):
                    errors.append(f"variants[{index}]: expected object")
                    continue
                variant_id = variant.get("id")
                recipe_rel = variant.get("recipe")
                if not variant_id:
                    errors.append(f"variants[{index}]: id is required")
                if variant_id and variant_id not in aliases:
                    warnings.append(f"variants[{index}]: id {variant_id!r} is not in aliases")
                if not recipe_rel:
                    errors.append(f"variants[{index}]: recipe is required")
                    continue
                variant_recipe_path = package / str(recipe_rel)
                if not variant_recipe_path.exists():
                    errors.append(f"variants[{index}]: missing {recipe_rel}")
                    continue
                try:
                    variant_recipe = loads_flow_map(variant_recipe_path.read_text(encoding="utf-8"))
                except ValueError as error:
                    errors.append(f"variants[{index}] {recipe_rel}: {error}")
                    continue
                errors.extend(
                    f"variants[{index}] {recipe_rel}: {item}"
                    for item in validate_schema(variant_recipe, definitions["recipe"], schema)
                )
                for step_index, step in enumerate(variant_recipe.get("steps", [])):
                    tool = step.get("tool") if isinstance(step, dict) else None
                    if tool not in tool_names:
                        errors.append(f"variants[{index}].steps[{step_index}]: unknown engine tool {tool!r}")

    reference_path = package / str(manifest.get("references_file") or "references.json")
    references: list[dict[str, Any]] = []
    if not reference_path.exists():
        errors.append(f"missing {reference_path.name}")
    else:
        try:
            references = _read_json(reference_path)
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"references.json: {error}")
        else:
            if not isinstance(references, list):
                errors.append("references.json: expected an array")
                references = []
            else:
                errors.extend(
                    f"references[{index}]: {item}"
                    for index, reference in enumerate(references)
                    for item in validate_schema(reference, definitions["reference"], schema)
                )

    ai_path = package / "ai_review.json"
    if ai_path.exists():
        try:
            ai = _read_json(ai_path)
            errors.extend(f"ai_review: {item}" for item in validate_schema(ai, definitions["aiReview"], schema))
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"ai_review.json: {error}")
    review_path = package / "review.json"
    if review_path.exists():
        try:
            review = _read_json(review_path)
            errors.extend(f"review: {item}" for item in validate_schema(review, definitions["review"], schema))
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"review.json: {error}")

    dedupe_path = package / "dedupe.json"
    if dedupe_path.exists():
        try:
            dedupe = _read_json(dedupe_path)
            errors.extend(f"dedupe: {item}" for item in validate_schema(dedupe, definitions["dedupe"], schema))
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"dedupe.json: {error}")

    v2_sections = _v2_sections("")
    if not skill_path.exists():
        errors.append("SKILL.md is missing")
    else:
        text = skill_path.read_text(encoding="utf-8")
        if len(text.strip()) < 120:
            errors.append("SKILL.md is too short to carry judgement")
        if len(text) > 12000:
            errors.append("SKILL.md exceeds the 12k character budget")
        v2_sections = _v2_sections(text)
        if int(manifest.get("schema_version") or 1) == 2:
            errors.extend(f"SKILL.md missing v2 section: {heading}" for heading in v2_sections["missing"])

    http_refs = [item for item in references if str(item.get("url", "")).startswith(("http://", "https://"))]
    if layer == "style" and len(http_refs) < 3:
        source_kind = (manifest.get("source") or {}).get("kind") if isinstance(manifest.get("source"), dict) else None
        message = f"style needs at least 3 independent URL references, found {len(http_refs)}"
        if source_kind == "curated-v2" and references:
            warnings.append(message + " (curated-v2 warning)")
        else:
            (errors if for_publish else warnings).append(message)
    if layer == "technique" and not references:
        errors.append("technique needs at least one evidence reference")
    if for_publish and status not in {"draft", "agent-reviewed", "human-approved"}:
        errors.append(f"cannot publish package with status {status!r}")

    test_path = package / "tests" / "brief.json"
    if not test_path.exists():
        warnings.append("tests/brief.json is missing")
    else:
        try:
            fixture = _read_json(test_path)
            errors.extend(
                f"tests/brief: {item}" for item in validate_schema(fixture, definitions["test"], schema)
            )
        except (OSError, json.JSONDecodeError) as error:
            errors.append(f"tests/brief.json: {error}")

    index_path = repo_root / "knowledge" / "index.json"
    if index_path.exists():
        try:
            index = _read_json(index_path)
            for entry in index.get("skills", []):
                if entry.get("id") == manifest.get("id") and not for_publish:
                    warnings.append(f"id {manifest.get('id')!r} already exists in knowledge/index.json")
        except (OSError, json.JSONDecodeError):
            warnings.append("knowledge/index.json could not be read")

    stats = {
        "recipeSteps": len(recipe.get("steps", [])) if recipe else 0,
        "references": len(references),
        "httpReferences": len(http_refs),
        "skillCharacters": len(skill_path.read_text(encoding="utf-8")) if skill_path.exists() else 0,
        "code": manifest.get("code", ""),
        "schemaVersion": int(manifest.get("schema_version") or 1),
        "v2Sections": v2_sections,
    }
    return {
        "ok": not errors,
        "errors": errors,
        "warnings": warnings,
        "stats": stats,
    }
