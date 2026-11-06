"""Build a draft skill package from a design snapshot or an MCP trace."""

from __future__ import annotations

import hashlib
import json
import re
import shutil
from datetime import date, datetime, timezone
from pathlib import Path
from typing import Any

from .analyze import (
    analyse,
    build_manifest,
    build_recipe,
    design_hash,
    load_document,
    make_references,
    recipe_from_trace,
    requirements,
    skill_markdown,
    test_fixture,
)
from .validate import validate_package
from .yaml_lite import dumps_flow_map

_SLUG = re.compile(r"[^a-z0-9-]+")


def slugify(value: str) -> str:
    slug = _SLUG.sub("-", value.strip().lower()).strip("-")
    slug = re.sub(r"-{2,}", "-", slug)
    return slug[:64] or "skill"


def _read_brief(path: Path | None) -> str:
    if path is None:
        return ""
    return path.read_text(encoding="utf-8").strip()


def _first_paragraph(text: str) -> str:
    for block in re.split(r"\n\s*\n", text.strip()):
        block = " ".join(line.strip("# ").strip() for line in block.splitlines()).strip()
        if block:
            return block[:400]
    return ""


def load_trace(path: Path) -> list[dict[str, Any]]:
    text = path.read_text(encoding="utf-8").strip()
    if not text:
        return []
    if text.startswith("["):
        data = json.loads(text)
        if not isinstance(data, list):
            raise ValueError("trace JSON must be an array or JSONL")
        return data
    records = []
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip():
            continue
        try:
            record = json.loads(line)
        except json.JSONDecodeError as error:
            raise ValueError(f"trace line {number}: {error}") from error
        if isinstance(record, dict):
            records.append(record)
    return records


def _source(trace_path: Path | None, design_path: Path | None, document: dict[str, Any] | None) -> dict[str, Any]:
    source: dict[str, Any] = {
        "kind": "trace" if trace_path else "design",
        "generated_at": datetime.now(timezone.utc).date().isoformat(),
    }
    if design_path:
        source["design"] = design_path.name
    if document is not None:
        source["design_sha256"] = design_hash(document)
    if trace_path:
        source["trace"] = trace_path.name
    return source


def _dedupe(items: list[str]) -> list[str]:
    seen: set[str] = set()
    result: list[str] = []
    for item in items:
        text = item.strip()
        if text and text not in seen:
            seen.add(text)
            result.append(text)
    return result


def distill(
    *,
    repo_root: Path,
    out_dir: Path,
    design_path: Path | None = None,
    trace_path: Path | None = None,
    brief_path: Path | None = None,
    skill_id: str | None = None,
    name: str | None = None,
    layer: str = "technique",
    category: str = "other",
    thesis: str | None = None,
    when: list[str] | None = None,
    when_not: list[str] | None = None,
    tags: list[str] | None = None,
    conflicts: list[str] | None = None,
    urls: list[str] | None = None,
    references: list[dict[str, Any]] | None = None,
    version: str = "0.1.0",
    force: bool = False,
) -> dict[str, Any]:
    if layer not in {"logic", "profile", "style", "technique"}:
        raise ValueError(f"unknown layer {layer!r}")
    from .categories import ensure_category

    category = ensure_category(repo_root / "knowledge", layer, category, "other")
    if design_path is None and trace_path is None:
        raise ValueError("distill needs --design or --trace")
    if design_path and not design_path.exists():
        raise ValueError(f"design not found: {design_path}")
    if trace_path and not trace_path.exists():
        raise ValueError(f"trace not found: {trace_path}")

    document = load_document(design_path) if design_path else None
    analysis = analyse(document) if document is not None else None
    trace = load_trace(trace_path) if trace_path else []
    brief = _read_brief(brief_path)

    resolved_id = slugify(skill_id or (Path(design_path).stem if design_path else "skill"))
    resolved_name = (name or resolved_id).strip()
    recipe = (
        recipe_from_trace(trace, resolved_id)
        if trace_path
        else build_recipe(document or {}, resolved_id)
    )
    present = [item for item in (when or []) if item.strip()]
    if not present:
        present = _dedupe((tags or []) + ([layer] if layer else []) + ((analysis or {}).get("layer_names") or [])[:3])
    if not present:
        present = [f"{layer} derived from {resolved_id}"]
    absent = _dedupe(when_not or ["the brief needs a different visual language"])
    tag_list = _dedupe(tags or ([layer] if layer else []))
    requirement_list = requirements(analysis or {}, document)
    if trace_path:
        for step in recipe["steps"]:
            tool = step["tool"]
            if tool not in requirement_list:
                requirement_list.append(tool)
    resolved_thesis = (thesis or _first_paragraph(brief) or f"A reusable {layer} extracted from {resolved_id}.").strip()

    manifest = build_manifest(
        skill_id=resolved_id,
        layer=layer,
        category=category,
        name=resolved_name,
        thesis=resolved_thesis,
        when=present,
        when_not=absent,
        tags=tag_list,
        requirements_list=_dedupe(requirement_list),
        analysis=analysis,
        document=document,
        source=_source(trace_path, design_path, document),
        conflicts=conflicts,
    )
    manifest["version"] = version
    reference_list = make_references(
        document=document,
        design_path=design_path,
        analysis=analysis,
        urls=urls or [],
        extra=references or [],
    )
    if trace_path and document is None:
        digest = hashlib.sha256(trace_path.read_bytes()).hexdigest()
        reference_list.insert(
            0,
            {
                "url": f"trace://sha256/{digest}",
                "title": "Source MCP trace",
                "author": "",
                "license": "unknown",
                "retrieved_at": date.today().isoformat(),
                "source_type": "primary",
                "confidence": "high",
                "measurements": {"sha256": digest, "steps": len(recipe["steps"])},
                "notes": f"Distilled from {trace_path.name}",
            },
        )
    markdown = skill_markdown(
        manifest=manifest,
        analysis=analysis,
        brief=brief,
        recipe=recipe,
        references=reference_list,
    )
    fixture = test_fixture(brief, analysis)

    if out_dir.exists():
        if not force:
            raise FileExistsError(f"output exists (use --force): {out_dir}")
        shutil.rmtree(out_dir)
    (out_dir / "tests").mkdir(parents=True)
    (out_dir / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
    (out_dir / "recipe.yaml").write_text(dumps_flow_map(recipe), encoding="utf-8")
    (out_dir / "SKILL.md").write_text(markdown, encoding="utf-8")
    (out_dir / "references.json").write_text(
        json.dumps(reference_list, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    (out_dir / "tests" / "brief.json").write_text(
        json.dumps(fixture, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    (out_dir / "CHANGELOG.md").write_text(
        f"# Changelog\n\n## {date.today().isoformat()} — {version}\n\n- Draft distilled by `skill_factory`.\n",
        encoding="utf-8",
    )
    if analysis is not None:
        (out_dir / "analysis.json").write_text(
            json.dumps(analysis, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
    (out_dir / "sources.jsonl").write_text(
        "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in reference_list),
        encoding="utf-8",
    )
    evidence_url = reference_list[0]["url"] if reference_list else "none"
    claims = []
    if analysis:
        palette = analysis.get("palette") or {}
        grid = analysis.get("grid") or {}
        type_scale = analysis.get("type") or {}
        claims.extend(
            [
                {"claim": f"Canvas is {analysis['canvas']['width']}x{analysis['canvas']['height']}", "evidence": evidence_url, "confidence": "high"},
                {"claim": f"Primary colour is {palette.get('primary')}", "evidence": evidence_url, "confidence": "high"},
                {"claim": f"Accent colour is {palette.get('accent')}", "evidence": evidence_url, "confidence": "medium"},
                {"claim": f"Grid uses {grid.get('columns')} column bands with {grid.get('margin_px')}px margin", "evidence": evidence_url, "confidence": "medium"},
                {"claim": f"Type sizes are {type_scale.get('sizes') or []}", "evidence": evidence_url, "confidence": "high"},
            ]
        )
        if analysis.get("effects"):
            claims.append({"claim": f"Layer effects: {analysis['effects']}", "evidence": evidence_url, "confidence": "high"})
        if analysis.get("filters"):
            claims.append({"claim": f"Canvas filters: {analysis['filters']}", "evidence": evidence_url, "confidence": "high"})
    (out_dir / "claims.jsonl").write_text(
        "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in claims),
        encoding="utf-8",
    )
    report = validate_package(out_dir, repo_root=repo_root, for_publish=False)
    (out_dir / "validation.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    review_lines = [
        "# Factory review",
        "",
        f"- status: `{manifest['status']}`",
        f"- recipe steps: {len(recipe['steps'])}",
        f"- references: {len(reference_list)} (HTTP: {sum(1 for item in reference_list if str(item.get('url', '')).startswith('http'))})",
        f"- validation: {'passed' if report['ok'] else 'failed'}",
        "- plagiarism check: not automated",
        "- human sign-off: required before publish",
    ]
    if report["errors"]:
        review_lines += ["", "## Errors", *[f"- {item}" for item in report["errors"]]]
    if report["warnings"]:
        review_lines += ["", "## Warnings", *[f"- {item}" for item in report["warnings"]]]
    (out_dir / "review.md").write_text("\n".join(review_lines) + "\n", encoding="utf-8")
    return {
        "ok": report["ok"],
        "id": resolved_id,
        "layer": layer,
        "out": str(out_dir),
        "recipeSteps": len(recipe["steps"]),
        "references": len(reference_list),
        "errors": report["errors"],
        "warnings": report["warnings"],
        "status": manifest["status"],
    }
