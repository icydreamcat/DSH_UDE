"""Collect → AI screen → compose pipeline shared by CLI and Studio."""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Any

from .ai import config_from_env, screen_sources
from .categories import add_category, ensure_category, load_categories
from .collector import collect_urls, load_sources
from .compose import compose_package
from .dedupe import write_dedupe
from .distill import slugify
from .review import load_review, save_review
from .validate import validate_package


def ingest(
    *,
    repo_root: Path,
    workspace: Path,
    urls: list[str],
    name: str | None = None,
    skill_id: str | None = None,
    layer: str = "style",
    category: str | None = None,
    brief: str = "",
    design: Path | None = None,
    out: Path | None = None,
    timeout: float = 20.0,
    delay: float = 1.0,
    force: bool = False,
    heuristic: bool = False,
    sources_path: Path | None = None,
) -> dict[str, Any]:
    identifier = slugify(skill_id or name or (urls[0].split("//")[-1].split("/")[0] if urls else "source"))
    draft = out.resolve() if out else workspace / "research" / identifier / "draft"
    research = draft.parent
    if draft.exists() and not force:
        raise FileExistsError(f"output exists (use --force): {draft}")
    research.mkdir(parents=True, exist_ok=True)
    if sources_path:
        sources = load_sources(sources_path)
        (research / "sources.jsonl").write_text(
            "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in sources),
            encoding="utf-8",
        )
    else:
        if not urls:
            raise ValueError("collect needs URLs or a sources file")
        collected = collect_urls(urls, out_dir=research, timeout=timeout, delay=delay)
        sources = collected["sources"]
    categories = [item for item in load_categories(repo_root / "knowledge") if item.get("layer") == layer]
    config = config_from_env()
    if heuristic:
        config = {**config, "provider": "heuristic", "api_key": "", "command": ""}
    ai_review = screen_sources(
        sources,
        brief=brief,
        name=name or identifier,
        categories=categories,
        config=config,
    )
    if category:
        created = add_category(repo_root / "knowledge", layer=layer, name=category)
        category_id = ensure_category(repo_root / "knowledge", layer, str(created["category"]["id"]))
    else:
        category_id = ensure_category(
            repo_root / "knowledge",
            layer,
            str(ai_review.get("category") or "other"),
        )
    result = compose_package(
        repo_root=repo_root,
        out_dir=draft,
        sources=sources,
        ai_review=ai_review,
        skill_id=identifier,
        name=name or identifier,
        layer=layer,
        category=category_id,
        brief=brief,
        design_path=design.resolve() if design else None,
        force=force,
    )
    result["ai"] = {
        "provider": ai_review.get("provider"),
        "model": ai_review.get("model"),
        "quality": ai_review.get("qualityScore"),
        "recommendation": ai_review.get("recommendedAction"),
        "tags": ai_review.get("tags"),
        "category": ai_review.get("category"),
    }
    result["dedupe"] = write_dedupe(draft, repo_root=repo_root, workspace=workspace)
    return result


def screen_package(
    *,
    repo_root: Path,
    package: Path,
    heuristic: bool = False,
    write: bool = False,
) -> dict[str, Any]:
    sources_path = package.parent / "sources.jsonl"
    if not sources_path.exists():
        sources_path = package / "sources.jsonl"
    sources = load_sources(sources_path)
    manifest = {}
    manifest_path = package / "manifest.yaml"
    if manifest_path.exists():
        from .yaml_lite import loads_flow_map

        manifest = loads_flow_map(manifest_path.read_text(encoding="utf-8"))
    layer = str(manifest.get("layer") or "style")
    categories = [item for item in load_categories(repo_root / "knowledge") if item.get("layer") == layer]
    config = config_from_env()
    if heuristic:
        config = {**config, "provider": "heuristic", "api_key": "", "command": ""}
    review = screen_sources(
        sources,
        brief="",
        name=str(manifest.get("name") or package.name),
        categories=categories,
        config=config,
    )
    if write:
        (package / "ai_review.json").write_text(
            json.dumps(review, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        existing = load_review(package)
        if existing.get("status") in {"pending", "hold"}:
            category = ensure_category(
                repo_root / "knowledge",
                layer,
                str(review.get("category") or existing.get("category") or "other"),
            )
            save_review(
                package,
                status=str(existing.get("status") or "pending"),
                tags=review.get("tags", []),
                category=category,
                notes=str(existing.get("notes") or ""),
                reviewed_by=str(existing.get("reviewedBy") or ""),
            )
        report = validate_package(package, repo_root=repo_root)
        (package / "validation.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
    return {"ok": True, "provider": review.get("provider"), "review": review, "written": write}


def default_workspace(repo_root: Path) -> Path:
    configured = os.environ.get("UDE_WORKSPACE")
    if configured:
        path = Path(configured)
        if path.exists() and (path / "projects").exists():
            return path
    output = repo_root.parent / "output"
    if output.exists():
        return output
    if configured and Path(configured).exists():
        return Path(configured)
    return Path(configured) if configured else repo_root.parent / "UDE_WORK"
