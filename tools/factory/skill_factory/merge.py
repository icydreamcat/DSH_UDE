"""Post-publication consolidation: find near-duplicate skills and draft a merge.

Drafts are not touched. Only published library packages are scanned; a merge
always produces a new draft for human review, then the human publish step can
deprecate the superseded originals.
"""

from __future__ import annotations

import json
from datetime import date
from pathlib import Path
from typing import Any

from .dedupe import candidate_text, similarity
from .validate import validate_package
from .yaml_lite import dumps_flow_map, loads_flow_map

MIN_SKILL_MD = 120


def _manifest(package: Path) -> dict[str, Any]:
    path = package / "manifest.yaml"
    if not path.exists():
        return {}
    try:
        return loads_flow_map(path.read_text(encoding="utf-8"))
    except ValueError:
        return {}


def _json(path: Path, fallback: Any) -> Any:
    if not path.exists():
        return fallback
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return fallback


def published_packages(knowledge_root: Path) -> list[Path]:
    packages: list[Path] = []
    for path in sorted((knowledge_root / "skills").glob("*/*")):
        manifest = _manifest(path)
        if manifest and manifest.get("status") == "published":
            packages.append(path)
    return packages


def _record(package: Path) -> dict[str, Any] | None:
    manifest = _manifest(package)
    if not manifest:
        return None
    references = _json(package / "references.json", [])
    ai = _json(package / "ai_review.json", {})
    return {
        "id": str(manifest.get("id") or package.name),
        "name": str(manifest.get("name") or manifest.get("id") or package.name),
        "layer": str(manifest.get("layer") or ""),
        "category": str(manifest.get("category") or "other"),
        "thesis": str(manifest.get("thesis") or ""),
        "summary": str(manifest.get("summary") or ai.get("summary") or ""),
        "tags": list(manifest.get("tags") or ai.get("tags") or []),
        "when": list(manifest.get("when") or []),
        "whenNot": list(manifest.get("when_not") or []),
        "requires": list(manifest.get("requires") or []),
        "conflicts": list(manifest.get("conflicts") or []),
        "executable": bool(manifest.get("executable")),
        "references": references if isinstance(references, list) else [],
        "quality": ai.get("qualityScore") if isinstance(ai, dict) else None,
        "path": str(package),
        "text": candidate_text(package),
    }


def _components(records: list[dict[str, Any]], threshold: float) -> list[list[dict[str, Any]]]:
    parent = {record["id"]: record["id"] for record in records}

    def find(value: str) -> str:
        while parent[value] != value:
            parent[value] = parent[parent[value]]
            value = parent[value]
        return value

    def union(left: str, right: str) -> None:
        a, b = find(left), find(right)
        if a != b:
            parent[b] = a

    by_id = {record["id"]: record for record in records}
    for index, left in enumerate(records):
        for right in records[index + 1 :]:
            if similarity(left["text"], right["text"]) >= threshold:
                union(left["id"], right["id"])
    groups: dict[str, list[dict[str, Any]]] = {}
    for record in records:
        groups.setdefault(find(record["id"]), []).append(by_id[record["id"]])
    return [group for group in groups.values() if len(group) > 1]


def _canonical(group: list[dict[str, Any]]) -> dict[str, Any]:
    return max(
        group,
        key=lambda item: (
            len(item.get("references") or []),
            item.get("quality") if isinstance(item.get("quality"), (int, float)) else 0,
            len(item.get("text") or ""),
        ),
    )


def scan_library(
    knowledge_root: Path,
    *,
    threshold: float = 0.78,
    layer: str | None = None,
    category: str | None = None,
) -> dict[str, Any]:
    records = [record for package in published_packages(knowledge_root) if (record := _record(package))]
    buckets: dict[tuple[str, str], list[dict[str, Any]]] = {}
    for record in records:
        if layer and record["layer"] != layer:
            continue
        if category and record["category"] != category:
            continue
        buckets.setdefault((record["layer"], record["category"]), []).append(record)

    groups: list[dict[str, Any]] = []
    for (layer_id, category_id), items in sorted(buckets.items()):
        for component in _components(items, threshold):
            canonical = _canonical(component)
            pairs = []
            for index, left in enumerate(component):
                for right in component[index + 1 :]:
                    score = similarity(left["text"], right["text"])
                    if score >= threshold:
                        pairs.append({"left": left["id"], "right": right["id"], "score": round(score, 3)})
            max_score = max((pair["score"] for pair in pairs), default=0.0)
            groups.append(
                {
                    "layer": layer_id,
                    "category": category_id,
                    "canonical": canonical["id"],
                    "ids": [item["id"] for item in sorted(component, key=lambda x: x["id"])],
                    "names": [item["name"] for item in component],
                    "maxScore": max_score,
                    "pairs": pairs,
                    "executable": any(item["executable"] for item in component),
                    "recommendation": "review" if any(item["executable"] for item in component) else "merge",
                }
            )
    groups.sort(key=lambda item: (-item["maxScore"], item["layer"], item["category"]))
    return {
        "schemaVersion": 1,
        "threshold": threshold,
        "published": len(records),
        "groups": groups,
        "total": len(groups),
    }


def _unique(values: list[str]) -> list[str]:
    seen: set[str] = set()
    result: list[str] = []
    for value in values:
        value = str(value).strip()
        if value and value not in seen:
            seen.add(value)
            result.append(value)
    return result


def _merge_references(groups: list[dict[str, Any]]) -> list[dict[str, Any]]:
    merged: list[dict[str, Any]] = []
    seen: set[str] = set()
    for record in groups:
        for reference in record.get("references", []):
            if not isinstance(reference, dict):
                continue
            key = str(reference.get("url") or reference.get("title") or "")
            if not key or key in seen:
                continue
            seen.add(key)
            merged.append(reference)
    return merged


def _merge_id(canonical: dict[str, Any], layer: str, category: str) -> str:
    base = canonical["id"].replace("_", "-").lower()
    return f"{base}-merged"


def _skill_markdown(
    *,
    name: str,
    thesis: str,
    summary: str,
    group: list[dict[str, Any]],
    tags: list[str],
    when: list[str],
    differences: list[str],
) -> str:
    shared_tags = "、".join(tags[:8]) if tags else "—"
    lines = [
        f"# {name}",
        "",
        f"> 合并技能 / merged skill. {thesis}",
        "",
        "## 为什么合并",
        "",
        f"这些已发布 skill 在 `{group[0]['layer']}/{group[0]['category']}` 下有大量重复，合并为新版本；原文保留在 source 包中，不删除。",
        "",
        "## 共同逻辑",
        "",
        summary or thesis,
        "",
        f"- 共享检索标签：{shared_tags}",
        f"- 合并来源：{', '.join(item['id'] for item in group)}",
        "",
        "## 仍然不同的部分",
        "",
    ]
    lines.extend(f"- {item}" for item in differences) if differences else lines.append("- 暂无；由人审补充。")
    lines.extend(
        [
            "",
            "## 何时使用",
            "",
        ]
    )
    lines.extend(f"- {item}" for item in when) if when else lines.append("- 由人审补充 when。")
    lines.extend(
        [
            "",
            "## 证据",
            "",
            "证据合并到 `references.json`；原 skill 的 URL 与测量保留，不复制版权素材。",
            "",
            "## 人审",
            "",
            "- [ ] 确认合并没有丢失关键差异",
            "- [ ] 确认 thesis 重新解释，而不是简单拼接",
            "- [ ] 确认 license / provenance",
            "- [ ] 发布后把被合并的旧 skill 标 deprecated",
        ]
    )
    return "\n".join(lines).strip() + "\n"


def apply_merge(
    knowledge_root: Path,
    group: dict[str, Any],
    *,
    repo_root: Path,
    workspace: Path,
    out_dir: Path | None = None,
    new_id: str | None = None,
    name: str | None = None,
    force: bool = False,
) -> dict[str, Any]:
    records = []
    for skill_id in group.get("ids", []):
        package = next(
            (path for path in published_packages(knowledge_root) if _manifest(path).get("id") == skill_id),
            None,
        )
        if package is None:
            raise ValueError(f"published skill not found: {skill_id}")
        record = _record(package)
        if record:
            records.append(record)
    if len(records) < 2:
        raise ValueError("merge needs at least two published skills")

    layer = str(group.get("layer") or records[0]["layer"])
    category = str(group.get("category") or records[0]["category"])
    canonical = _canonical(records)
    identifier = new_id or _merge_id(canonical, layer, category)
    target = out_dir or (workspace / "research" / identifier / "draft")
    if target.exists() and not force:
        raise FileExistsError(f"merge draft exists (use --force): {target}")
    if target.exists():
        import shutil

        shutil.rmtree(target)

    tags = _unique([tag for record in records for tag in record["tags"]])
    when = _unique([item for record in records for item in record["when"]])
    when_not = _unique([item for record in records for item in record["whenNot"]])
    requires = _unique([item for record in records for item in record["requires"]])
    conflicts = _unique([item for record in records for item in record.get("conflicts", [])])
    references = _merge_references(records)
    thesis_parts = _unique([record["thesis"] for record in records if record["thesis"]])
    summary_parts = _unique([record["summary"] for record in records if record["summary"]])
    merged_name = name or f"{canonical['name']} (merged)"
    thesis = (
        f"Merged {layer}/{category} reference. Shared logic from "
        f"{', '.join(record['id'] for record in records)}: " + " ".join(thesis_parts)
    ).strip()
    summary = " ".join(summary_parts)[:1800]
    differences = [
        f"{record['id']}: {record['thesis'][:180]}" for record in records if record["thesis"] and record["id"] != canonical["id"]
    ]

    manifest = {
        "id": identifier,
        "layer": layer,
        "category": category,
        "name": merged_name,
        "version": "0.1.0",
        "status": "draft",
        "thesis": thesis[:1200],
        "summary": summary,
        "executable": False,
        "when": when or tags[:4] or [category],
        "when_not": when_not or ["when the brief needs a different visual direction"],
        "requires": requires,
        "conflicts": conflicts,
        "parameters": {},
        "checks": [
            "human confirms merged thesis and differences",
            "claims point to a usable source",
            "no unlicensed media is stored in the repository",
        ],
        "references_file": "references.json",
        "tags": tags,
        "mergedFrom": [record["id"] for record in records],
        "source": {
            "kind": "merge",
            "mergedFrom": [record["id"] for record in records],
            "mergeThreshold": group.get("maxScore"),
        },
    }
    ai_review = {
        "schemaVersion": 1,
        "provider": "merge",
        "model": "deterministic",
        "createdAt": date.today().isoformat(),
        "summary": summary or thesis,
        "thesis": thesis,
        "tags": tags,
        "category": category,
        "categoryConfidence": 1.0,
        "qualityScore": 0.5,
        "recommendedAction": "review",
        "when": manifest["when"],
        "whenNot": manifest["when_not"],
        "claims": [],
        "risks": [
            "Merged by local similarity; human must confirm that no meaningful difference was lost.",
            "Superseded skills must be deprecated only after this draft is published.",
        ],
        "requires": requires,
        "notes": f"Merged from {', '.join(record['id'] for record in records)}.",
    }
    review = {
        "status": "pending",
        "tags": tags,
        "category": category,
        "notes": "Post-publication merge; review before superseding originals.",
        "reviewedBy": "",
        "updatedAt": date.today().isoformat(),
    }
    merge = {
        "schemaVersion": 1,
        "mergedFrom": [record["id"] for record in records],
        "canonical": canonical["id"],
        "threshold": group.get("maxScore"),
        "pairs": group.get("pairs", []),
        "createdAt": date.today().isoformat(),
    }
    fixture = {
        "brief": f"Apply the merged {category} logic to a new subject.",
        "expect": {"tags": tags, "category": category, "mergedFrom": merge["mergedFrom"]},
    }

    (target / "tests").mkdir(parents=True)
    (target / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
    (target / "SKILL.md").write_text(
        _skill_markdown(
            name=merged_name,
            thesis=thesis,
            summary=summary,
            group=records,
            tags=tags,
            when=when,
            differences=differences,
        ),
        encoding="utf-8",
    )
    (target / "references.json").write_text(json.dumps(references, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (target / "ai_review.json").write_text(json.dumps(ai_review, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (target / "review.json").write_text(json.dumps(review, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (target / "merge.json").write_text(json.dumps(merge, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (target / "tests" / "brief.json").write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (target / "CHANGELOG.md").write_text(
        f"# Changelog\n\n## {date.today().isoformat()} — merge draft\n\n- Merged from {', '.join(merge['mergedFrom'])}.\n",
        encoding="utf-8",
    )
    report = validate_package(target, repo_root=repo_root)
    (target / "validation.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {
        "ok": report["ok"],
        "id": identifier,
        "path": str(target),
        "mergedFrom": merge["mergedFrom"],
        "validation": report,
    }
