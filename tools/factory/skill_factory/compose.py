"""Compose a reviewable package from collected sources and an AI screen."""

from __future__ import annotations

import json
import shutil
from collections import Counter
from datetime import date
from pathlib import Path
from typing import Any

from .categories import ensure_category
from .analyze import (
    analyse,
    build_recipe,
    design_hash,
    load_document,
    requirements,
    test_fixture,
)
from .review import load_review, save_review
from .validate import validate_package
from .yaml_lite import dumps_flow_map

REVIEW_QUESTIONS = [
    "Does the evidence support the thesis, or is it a generic mood board?",
    "Is the category the human would actually search for?",
    "Are the tags useful for retrieval, not just synonyms of the title?",
    "Is there a license/provenance gap?",
    "Is this close enough to an existing skill to merge instead of publish?",
]


def _source_reference(source: dict[str, Any]) -> dict[str, Any]:
    return {
        "url": source.get("canonical") or source["url"],
        "title": source.get("title") or source["url"],
        "author": source.get("author") or "",
        "license": source.get("license") or "unknown",
        "retrieved_at": source.get("retrievedAt") or date.today().isoformat(),
        "source_type": source.get("sourceType") or "unknown",
        "confidence": source.get("confidence") or "medium",
        "measurements": {
            "characters": source.get("characters", len(str(source.get("text") or ""))),
            "textSha256": source.get("textHash", ""),
            "images": len([item for item in source.get("images") or [] if item.get("status") == "ok"]),
        },
        "notes": source.get("description", "")[:300],
    }


def _palette(sources: list[dict[str, Any]]) -> list[dict[str, Any]]:
    weights: Counter[str] = Counter()
    for source in sources:
        for item in source.get("palette") or []:
            if isinstance(item, dict) and item.get("hex"):
                weights[str(item["hex"])] += float(item.get("share") or 0)
    total = sum(weights.values()) or 1.0
    return [
        {"hex": colour, "share": round(weight / total, 3)}
        for colour, weight in weights.most_common(8)
    ]


def _image_summary(sources: list[dict[str, Any]]) -> dict[str, Any]:
    images = [item for source in sources for item in (source.get("images") or []) if item.get("status") == "ok"]
    if not images:
        return {"count": 0}
    return {
        "count": len(images),
        "meanBrightness": round(sum(float(item.get("brightness") or 0) for item in images) / len(images), 3),
        "meanContrast": round(sum(float(item.get("contrast") or 0) for item in images) / len(images), 3),
        "meanSaturation": round(sum(float(item.get("saturation") or 0) for item in images) / len(images), 3),
    }


def _markdown(
    *,
    manifest: dict[str, Any],
    ai: dict[str, Any],
    sources: list[dict[str, Any]],
    recipe: dict[str, Any] | None,
    brief: str,
) -> str:
    when = "\n".join(f"- {item}" for item in manifest["when"]) or "- not specified"
    when_not = "\n".join(f"- {item}" for item in manifest["when_not"]) or "- not specified"
    tags = ", ".join(f"`{tag}`" for tag in manifest.get("tags", [])) or "-"
    evidence = "\n".join(f"- [{item.get('title') or item['url']}]({item['url']})" for item in sources) or "- no usable source"
    claims = "\n".join(f"- {item['claim']} — {item['evidence']}" for item in ai.get("claims", [])) or "- no claims extracted"
    risks = "\n".join(f"- {item}" for item in ai.get("risks", [])) or "- none recorded"
    parameters = manifest.get("parameters") or {}
    palette = ", ".join(
        f"`{item['hex']}` ({item.get('share', 0)})" for item in parameters.get("palette", [])[:6]
    ) or "- not measured"
    images = parameters.get("images") or {}
    image_line = (
        f"{images.get('count', 0)} images · brightness {images.get('meanBrightness')} · contrast {images.get('meanContrast')}"
        if images.get("count")
        else "no images measured"
    )
    if recipe:
        procedure = "\n".join(
            f"{index}. `{step['tool']}` — {', '.join(step['params'].keys()) or 'no params'}"
            for index, step in enumerate(recipe["steps"], 1)
        )
    else:
        procedure = "_No recipe in this draft. This is a reference/style pack until a design snapshot or trace supplies an executable recipe._"
    return f"""# {manifest['name']}

> status: `{manifest['status']}` · layer: `{manifest['layer']}` · category: `{manifest.get('category', 'other')}` · executable: `{manifest.get('executable', False)}`

## Thesis

{manifest['thesis']}

## AI screen

{ai.get('summary') or '_No summary._'}

- tags: {tags}
- screen: `{ai.get('provider')}` / `{ai.get('model')}` · quality `{ai.get('qualityScore')}` · recommendation `{ai.get('recommendedAction')}`
- sources: {ai.get('sources', len(sources))}
- observed palette: {palette}
- images: {image_line}

## When to use

{when}

## When not to use

{when_not}

## Claims

{claims}

## Evidence

{evidence}

## Procedure

{procedure}

## Risks / review questions

{risks}

## Brief notes

{brief.strip()[:1500] or '_No brief supplied._'}
"""


def _library_from_markdown(markdown: str, manifest: dict[str, Any]) -> dict[str, Any]:
    headings = [line[3:].strip() for line in markdown.splitlines() if line.startswith("## ")]
    entries = []
    for index, heading in enumerate(headings, 1):
        entries.append({
            "id": f"entry-{index}",
            "section": heading,
            "kind": "entry",
            "status": "accepted",
        })
    return {
        "schemaVersion": 1,
        "id": manifest.get("id"),
        "name": manifest.get("name") or manifest.get("id"),
        "status": "draft",
        "version": manifest.get("version", "0.1.0"),
        "requiredSections": headings,
        "entries": entries,
        "notes": "Initial library reconstruction from the generated SKILL sections; organize entries before approval.",
    }


def compose_package(
    *,
    repo_root: Path,
    out_dir: Path,
    sources: list[dict[str, Any]],
    ai_review: dict[str, Any],
    skill_id: str,
    name: str,
    layer: str,
    category: str,
    brief: str = "",
    design_path: Path | None = None,
    force: bool = False,
    version: str = "0.1.0",
) -> dict[str, Any]:
    usable = [source for source in sources if source.get("status") == "ok"]
    if not usable:
        raise ValueError("no usable sources")
    if layer == "technique" and design_path is None:
        raise ValueError("technique packages need --design for an executable recipe; use --layer style for reference-only")
    category = ensure_category(repo_root / "knowledge", layer, category, "other")
    document = load_document(design_path) if design_path else None
    analysis = analyse(document) if document else None
    recipe = build_recipe(document, skill_id) if document else None
    palette = _palette(usable)
    images = _image_summary(usable)
    tags = [str(tag) for tag in ai_review.get("tags", [])]
    when = [str(item) for item in ai_review.get("when", [])] or tags[:4] or [category]
    when_not = [str(item) for item in ai_review.get("whenNot", [])] or ["when the brief needs a different visual direction"]
    requires = [str(item) for item in ai_review.get("requires", [])]
    if document:
        for item in requirements(analysis or {}, document):
            if item not in requires:
                requires.append(item)
    manifest: dict[str, Any] = {
        "id": skill_id,
        "layer": layer,
        "category": category,
        "name": name,
        "version": version,
        "status": "draft",
        "thesis": str(ai_review.get("thesis") or name)[:500],
        "summary": str(ai_review.get("summary") or "")[:1200],
        "executable": recipe is not None,
        "when": when,
        "when_not": when_not,
        "requires": requires,
        "conflicts": [],
        "parameters": {
            "screen": {
                "quality": ai_review.get("qualityScore"),
                "categoryConfidence": ai_review.get("categoryConfidence"),
                "provider": ai_review.get("provider"),
            },
            "design": analysis or {},
            "palette": palette,
            "images": images,
        },
        "checks": [
            "human confirms category and tags",
            "claims point to a usable source",
            "no unlicensed media is stored in the repository",
        ],
        "references_file": "references.json",
        "tags": tags,
        "source": {
            "kind": "web",
            "urls": [source.get("canonical") or source["url"] for source in usable],
            "design_sha256": design_hash(document) if document else None,
            "ai_provider": ai_review.get("provider"),
            "ai_model": ai_review.get("model"),
        },
    }
    references = [_source_reference(source) for source in usable]
    markdown = _markdown(manifest=manifest, ai=ai_review, sources=usable, recipe=recipe, brief=brief)
    fixture = test_fixture(brief, analysis)
    fixture["expect"].update({"tags": tags, "category": category})

    if out_dir.exists():
        if not force:
            raise FileExistsError(f"output exists (use --force): {out_dir}")
        shutil.rmtree(out_dir)
    (out_dir / "tests").mkdir(parents=True)
    (out_dir / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
    if recipe:
        (out_dir / "recipe.yaml").write_text(dumps_flow_map(recipe), encoding="utf-8")
    (out_dir / "SKILL.md").write_text(markdown, encoding="utf-8")
    if layer == "style":
        (out_dir / "library.yaml").write_text(
            dumps_flow_map(_library_from_markdown(markdown, manifest)),
            encoding="utf-8",
        )
    (out_dir / "references.json").write_text(json.dumps(references, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    analysis_payload = {
        "design": analysis,
        "palette": palette,
        "images": images,
        "ai": ai_review,
    }
    (out_dir / "ai_review.json").write_text(json.dumps(ai_review, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out_dir / "analysis.json").write_text(json.dumps(analysis_payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out_dir / "claims.jsonl").write_text(
        "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in ai_review.get("claims", [])),
        encoding="utf-8",
    )
    (out_dir / "sources.jsonl").write_text(
        "".join(
            json.dumps(
                {
                    "url": item.get("canonical") or item.get("url"),
                    "title": item.get("title"),
                    "author": item.get("author", ""),
                    "status": item.get("status"),
                    "license": item.get("license", "unknown"),
                    "retrievedAt": item.get("retrievedAt"),
                    "characters": item.get("characters"),
                    "textSha256": item.get("textHash"),
                    "palette": item.get("palette", []),
                    "images": item.get("imageSummary", {}),
                },
                ensure_ascii=False,
            )
            + "\n"
            for item in sources
        ),
        encoding="utf-8",
    )
    (out_dir / "tests" / "brief.json").write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out_dir / "CHANGELOG.md").write_text(
        f"# Changelog\n\n## {date.today().isoformat()} — {version}\n\n- Draft composed from collected sources and AI screen.\n",
        encoding="utf-8",
    )
    save_review(
        out_dir,
        status="pending",
        tags=tags,
        category=category,
        notes="AI screen ready; human review required.",
        reviewed_by="",
    )
    report = validate_package(out_dir, repo_root=repo_root, for_publish=False)
    (out_dir / "validation.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    questions = "\n".join(f"- {item}" for item in REVIEW_QUESTIONS)
    (out_dir / "review.md").write_text(
        "# Human review\n\n"
        f"- status: `{load_review(out_dir)['status']}`\n"
        f"- AI recommendation: `{ai_review.get('recommendedAction')}`\n"
        f"- quality: `{ai_review.get('qualityScore')}`\n"
        f"- category suggestion: `{category}` ({ai_review.get('categoryConfidence')})\n\n"
        "## Questions\n\n"
        f"{questions}\n\n"
        "## Validation\n\n"
        + ("\n".join(f"- {item}" for item in report["errors"]) or "- no errors")
        + "\n",
        encoding="utf-8",
    )
    return {
        "ok": report["ok"],
        "id": skill_id,
        "out": str(out_dir),
        "category": category,
        "tags": tags,
        "executable": recipe is not None,
        "recipeSteps": len(recipe["steps"]) if recipe else 0,
        "sources": len(usable),
        "errors": report["errors"],
        "warnings": report["warnings"],
        "validation": report,
    }
