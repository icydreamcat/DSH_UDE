"""A small YAML writer/reader for generated skill files.

Values are emitted as JSON flow values. JSON is valid YAML, so the result is
readable by any YAML parser while this repository stays dependency-free.
The reader intentionally accepts only this generated subset.
"""

from __future__ import annotations

import json
from typing import Any


def dumps_flow_map(data: dict[str, Any], *, sort_keys: bool = False) -> str:
    """Write a top-level mapping with one JSON flow value per line."""
    lines: list[str] = []
    items = sorted(data.items()) if sort_keys else data.items()
    for key, value in items:
        if not isinstance(key, str) or not key:
            raise ValueError("YAML keys must be non-empty strings")
        encoded = json.dumps(value, ensure_ascii=False, separators=(", ", ": "))
        lines.append(f"{key}: {encoded}")
    return "\n".join(lines) + "\n"


def loads_flow_map(text: str) -> dict[str, Any]:
    """Read the mapping emitted by ``dumps_flow_map``."""
    data: dict[str, Any] = {}
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        key, separator, value = line.partition(":")
        if not separator:
            raise ValueError(f"line {number}: missing ':'")
        key = key.strip()
        if not key or key in data:
            raise ValueError(f"line {number}: invalid or duplicate key {key!r}")
        try:
            data[key] = json.loads(value.strip())
        except json.JSONDecodeError as error:
            raise ValueError(f"line {number}: value is not JSON flow data: {error}") from error
    return data
