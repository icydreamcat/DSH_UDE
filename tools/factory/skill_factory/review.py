"""Human review state kept beside a draft package."""

from __future__ import annotations

import json
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .yaml_lite import dumps_flow_map, loads_flow_map

STATUSES = {"pending", "approved", "rejected", "hold", "published"}


def _now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def load_review(package: Path) -> dict[str, Any]:
    path = package / "review.json"
    if path.exists():
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
        except (OSError, json.JSONDecodeError):
            pass
    manifest = {}
    if (package / "manifest.yaml").exists():
        try:
            manifest = loads_flow_map((package / "manifest.yaml").read_text(encoding="utf-8"))
        except ValueError:
            pass
    ai = {}
    if (package / "ai_review.json").exists():
        try:
            ai = json.loads((package / "ai_review.json").read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            pass
    return {
        "status": "pending",
        "tags": list(manifest.get("tags") or ai.get("tags") or []),
        "category": manifest.get("category") or ai.get("category") or "other",
        "notes": "",
        "reviewedBy": "",
        "updatedAt": _now(),
    }


def save_review(
    package: Path,
    *,
    status: str,
    tags: list[str],
    category: str,
    notes: str,
    reviewed_by: str,
    layer: str | None = None,
) -> dict[str, Any]:
    if status not in STATUSES:
        raise ValueError(f"unknown review status {status!r}")
    if layer is not None and layer not in {"logic", "profile", "style", "technique"}:
        raise ValueError(f"unknown layer {layer!r}")
    review = {
        "status": status,
        "tags": [str(tag).strip() for tag in tags if str(tag).strip()],
        "category": category.strip() or "other",
        "notes": notes.strip(),
        "reviewedBy": reviewed_by.strip(),
        "updatedAt": _now(),
    }
    (package / "review.json").write_text(
        json.dumps(review, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    manifest_path = package / "manifest.yaml"
    if manifest_path.exists():
        try:
            manifest = loads_flow_map(manifest_path.read_text(encoding="utf-8"))
        except ValueError:
            manifest = {}
        if manifest:
            manifest["tags"] = review["tags"]
            manifest["category"] = review["category"]
            if layer is not None:
                manifest["layer"] = layer
            manifest_path.write_text(dumps_flow_map(manifest), encoding="utf-8")
    return review


def is_approved(package: Path) -> bool:
    return load_review(package).get("status") == "approved"
