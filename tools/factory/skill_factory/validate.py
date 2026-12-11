"""Schema, capability, evidence and budget validation for skill packages."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from .capabilities import load_blend_modes, load_effect_types, load_filter_types, load_tool_names
from .schema import load_schema, validate as validate_schema
from .yaml_lite import loads_flow_map


V2_SECTIONS = ["决策提问", "核心判断与原理", "技法与相对比例配方", "反偷懒黑名单", "视觉自检清单"]
LAYER_V2_SECTIONS: dict[str, list[str]] = {
    "logic": ["感知与物理机制", "可执行检验方法", "症状诊断表", "跨媒介表现对照"],
    "profile": ["物理边界与硬指标", "视觉域与槽位词典", "结构原型小库", "选型决策表", "体裁专属参考子库", "下游 BlockBrief 模板"],
    "style": ["美学内核与谱系", "八大视觉原语转译表", "真风骨与刻板模仿对照", "技法路由授权区间", "混血权重让渡规则"],
    "technique": ["输入前提与前置条件", "图层树与通道拓扑", "分步施工流程", "强度档位参数表", "渲染排错表", "引擎能力边界与降级"],
    "specialty": ["管线顺位与硬契约", "专业操作方法库", "差稿与成稿对照", "交接与验收门"],
}


WATER_LIFE_SECTIONS: dict[str, list[str]] = {
    "profile": ["体裁使命与观看特性", "题材密度与基准锚点光谱", "空间手法倾向与融合选卡"],
}


def required_v2_sections(layer: str | None = None, section_schema: str | None = None) -> list[str]:
    if section_schema == "water-life" and layer in WATER_LIFE_SECTIONS:
        return WATER_LIFE_SECTIONS[layer]
    if section_schema == "layer-native" and layer in LAYER_V2_SECTIONS:
        return LAYER_V2_SECTIONS[layer]
    return V2_SECTIONS


def _v2_sections(text: str, layer: str | None = None, section_schema: str | None = None) -> dict[str, Any]:
    required = required_v2_sections(layer, section_schema)
    headings = [line[3:].strip() for line in text.splitlines() if line.startswith("## ")]
    present = [heading for heading in required if heading in headings]
    missing = [heading for heading in required if heading not in headings]
    return {"required": required, "present": present, "missing": missing, "complete": not missing, "schema": section_schema or "uniform-v2"}


def _read_json(path: Path) -> Any:
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


_RECIPE_REQUIRED = {
    "layer_add": ("x", "y", "w", "h", "fill"),
    "ellipse_add": ("x", "y", "w", "h", "fill"),
    "image_add": ("src",),
    "path_add": ("x", "y", "w", "h"),
    "text_add": ("x", "y", "w", "h", "text", "size", "color"),
    "effect_add": ("layer_id", "type"),
    "filter_add": ("type",),
    "render_export": ("path",),
    "mask_set": ("layer_id",),
}

def _validate_recipe_params(recipe: dict[str, Any], repo_root: Path, tool_names: set[str]) -> list[str]:
    errors: list[str] = []
    blends = load_blend_modes(repo_root)
    effects = load_effect_types(repo_root)
    filters = load_filter_types(repo_root)
    for index, step in enumerate(recipe.get("steps", [])):
        if not isinstance(step, dict):
            errors.append(f"recipe.steps[{index}]: step must be an object")
            continue
        tool = step.get("tool")
        if tool not in tool_names:
            errors.append(f"recipe.steps[{index}]: unknown engine tool {tool!r}")
            continue
        params = step.get("params") or {}
        if not isinstance(params, dict):
            errors.append(f"recipe.steps[{index}]: params must be an object")
            continue
        if "blend" in params and params["blend"] not in blends:
            errors.append(f"recipe.steps[{index}]: invalid blend {params['blend']!r}")
        for key in _RECIPE_REQUIRED.get(tool, ()):
            if key not in params:
                errors.append(f"recipe.steps[{index}] ({tool}): missing required key {key!r}")
        if tool == "doc_create" and (("width" in params) != ("height" in params)):
            errors.append(f"recipe.steps[{index}] (doc_create): width and height must be provided together")
        if tool == "image_add" and "path" in params:
            errors.append(f"recipe.steps[{index}] (image_add): use 'src', not 'path'")
        if tool == "effect_add" and params.get("type") not in effects:
            errors.append(f"recipe.steps[{index}] (effect_add): invalid type {params.get('type')!r}")
        if tool == "filter_add" and params.get("type") not in filters:
            errors.append(f"recipe.steps[{index}] (filter_add): invalid type {params.get('type')!r}")
        scope = params.get("scope")
        if scope is not None:
            if not isinstance(scope, dict) or scope.get("shape") not in {"rect", "ellipse", "path"}:
                errors.append(f"recipe.steps[{index}]: scope needs shape rect/ellipse/path")
            elif scope.get("shape") == "path":
                points = scope.get("points")
                if not isinstance(points, list) or len(points) < 3:
                    errors.append(f"recipe.steps[{index}]: path scope needs >=3 points")
            elif any(key not in scope for key in ("x", "y", "w", "h")):
                errors.append(f"recipe.steps[{index}]: rect/ellipse scope needs x,y,w,h")
    return errors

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
        errors.extend(_validate_recipe_params(recipe, repo_root, tool_names))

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

    section_schema = manifest.get("section_schema") if isinstance(manifest.get("section_schema"), str) else None
    v2_sections = _v2_sections("", layer, section_schema)
    max_chars = 24000 if int(manifest.get("schema_version") or 1) >= 2 else 12000
    if not skill_path.exists():
        errors.append("SKILL.md is missing")
    else:
        text = skill_path.read_text(encoding="utf-8")
        if len(text.strip()) < 120:
            errors.append("SKILL.md is too short to carry judgement")
        if len(text) > max_chars:
            errors.append(f"SKILL.md exceeds the {max_chars // 1000}k character budget")
        v2_sections = _v2_sections(text, layer, section_schema)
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
