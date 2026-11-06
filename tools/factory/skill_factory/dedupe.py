"""Cheap local semantic-ish duplicate detection for skill drafts.

No embeddings or network: TF-IDF cosine over words plus CJK bigrams is enough
to surface near-duplicates for a human merge/publish decision.
"""

from __future__ import annotations

import json
import math
import re
from collections import Counter
from pathlib import Path
from typing import Any

from .yaml_lite import loads_flow_map

_WORD = re.compile(r"[a-zA-Z][a-zA-Z0-9-]{2,}|[\u4e00-\u9fff]{2,}")
_STOP = {
    "the", "and", "for", "with", "that", "this", "from", "into", "your", "you",
    "are", "was", "were", "has", "have", "not", "but", "its", "their", "they",
    "will", "can", "how", "what", "when", "where", "why", "about", "over",
    "more", "most", "than", "then", "also", "just", "very", "may", "our",
    "use", "using", "design", "visual", "style", "system", "reference",
}


def _terms(text: str) -> list[str]:
    terms: list[str] = []
    for word in _WORD.findall(text.lower()):
        if word in _STOP:
            continue
        if re.fullmatch(r"[\u4e00-\u9fff]+", word) and len(word) > 2:
            terms.extend(word[index : index + 2] for index in range(len(word) - 1))
        else:
            terms.append(word)
    return terms


def _vector(text: str) -> Counter[str]:
    return Counter(_terms(text))


def similarity(left: str, right: str) -> float:
    a, b = _vector(left), _vector(right)
    if not a or not b:
        return 0.0
    common = set(a) & set(b)
    numerator = sum(a[term] * b[term] for term in common)
    norm_a = math.sqrt(sum(value * value for value in a.values()))
    norm_b = math.sqrt(sum(value * value for value in b.values()))
    return 0.0 if not norm_a or not norm_b else numerator / (norm_a * norm_b)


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


def candidate_text(package: Path) -> str:
    manifest = _manifest(package)
    ai = _json(package / "ai_review.json", {})
    parts = [
        manifest.get("name", ""),
        manifest.get("thesis", ""),
        manifest.get("summary", ""),
        " ".join(str(tag) for tag in manifest.get("tags") or []),
        " ".join(str(item) for item in manifest.get("when") or []),
        str(ai.get("summary") or ""),
        str(ai.get("thesis") or ""),
        " ".join(str(tag) for tag in ai.get("tags") or []),
    ]
    return " ".join(part for part in parts if part).strip()


def corpus(repo_root: Path, workspace: Path, *, exclude: Path | None = None) -> list[dict[str, Any]]:
    packages: list[tuple[Path, bool]] = []
    for path in sorted((workspace / "research").glob("*/draft")):
        packages.append((path, False))
    for path in sorted((repo_root / "knowledge" / "skills").glob("*/*")):
        packages.append((path, True))
    records = []
    for package, published in packages:
        if exclude is not None and package.resolve() == exclude.resolve():
            continue
        manifest = _manifest(package)
        if not manifest:
            continue
        text = candidate_text(package)
        if not text:
            continue
        records.append(
            {
                "id": manifest.get("id") or package.name,
                "name": manifest.get("name") or manifest.get("id"),
                "category": manifest.get("category", "other"),
                "layer": manifest.get("layer", ""),
                "text": text,
                "path": str(package),
                "published": published,
            }
        )
    return records


def find_similar(
    text: str,
    records: list[dict[str, Any]],
    *,
    limit: int = 5,
    minimum: float = 0.2,
) -> list[dict[str, Any]]:
    scored = []
    for record in records:
        score = similarity(text, record.get("text", ""))
        if score >= minimum:
            scored.append(
                {
                    "id": record["id"],
                    "name": record["name"],
                    "category": record.get("category", "other"),
                    "layer": record.get("layer", ""),
                    "score": round(score, 3),
                    "published": bool(record.get("published")),
                    "path": record.get("path", ""),
                }
            )
    scored.sort(key=lambda item: item["score"], reverse=True)
    return scored[:limit]


def write_dedupe(package: Path, *, repo_root: Path, workspace: Path) -> dict[str, Any]:
    text = candidate_text(package)
    matches = find_similar(text, corpus(repo_root, workspace, exclude=package))
    report = {
        "schemaVersion": 1,
        "maxScore": matches[0]["score"] if matches else 0.0,
        "matches": matches,
    }
    (package / "dedupe.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    return report


def load_dedupe(package: Path) -> dict[str, Any]:
    return _json(package / "dedupe.json", {"schemaVersion": 1, "maxScore": 0.0, "matches": []})
