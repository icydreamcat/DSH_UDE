#!/usr/bin/env python3
"""Coverage and alias gate for the skill research workspace.

Fails when the 341-source ledger has unclassified entries, when an alias points
at a missing canonical, or when a canonical variant is missing its recipe.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from skill_factory.yaml_lite import loads_flow_map  # noqa: E402


def read_json(path: Path) -> dict:
    with path.open(encoding="utf-8") as handle:
        value = json.load(handle)
    if not isinstance(value, dict):
        raise ValueError(f"{path}: expected object")
    return value


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workspace", default="output", help="UDE output workspace")
    parser.add_argument("--allow-pending", action="store_true", help="report pending instead of failing")
    parser.add_argument("--json", action="store_true", help="machine-readable output")
    args = parser.parse_args()

    workspace = Path(args.workspace).resolve()
    research = workspace / "research"
    errors: list[str] = []
    warnings: list[str] = []

    coverage_path = workspace / "reference-analysis" / "source-coverage.json"
    coverage: dict = {}
    counts: Counter[str] = Counter()
    if not coverage_path.exists():
        errors.append(f"missing {coverage_path}")
    else:
        try:
            coverage = read_json(coverage_path)
            entries = coverage.get("entries") or []
            if coverage.get("total") != len(entries):
                errors.append("source-coverage.total does not match entries")
            allowed = {"imported", "empty", "pending", "blocked"}
            for entry in entries:
                status = entry.get("status")
                counts[status] += 1
                if status not in allowed:
                    errors.append(f"{entry.get('id')}: invalid coverage status {status!r}")
        except (OSError, ValueError, json.JSONDecodeError) as error:
            errors.append(f"source-coverage.json: {error}")

    aliases: dict[str, str] = {}
    aliases_path = research / "_aliases.json"
    if aliases_path.exists():
        try:
            raw = read_json(aliases_path).get("aliases") or {}
            if not isinstance(raw, dict):
                errors.append("_aliases.json: aliases must be an object")
            else:
                for alias, canonical in raw.items():
                    aliases[alias] = canonical
                    if not (research / canonical / "draft").exists():
                        errors.append(f"alias {alias!r}: missing canonical {canonical!r}")
                    if (research / alias / "draft").exists():
                        errors.append(f"alias {alias!r}: still exists as a top-level skill")
        except (OSError, ValueError, json.JSONDecodeError) as error:
            errors.append(f"_aliases.json: {error}")
    else:
        warnings.append("_aliases.json is missing")

    style_variants: list[str] = []
    style_variants_path = research / "_style_variants.json"
    if style_variants_path.exists():
        try:
            registry = read_json(style_variants_path)
            for entry in registry.get("variants") or []:
                identifier = entry.get("id") if isinstance(entry, dict) else None
                base = entry.get("variant_of") if isinstance(entry, dict) else None
                if not identifier or not base:
                    errors.append("_style_variants.json: each variant needs id and variant_of")
                    continue
                style_variants.append(identifier)
                if not (research / base / "draft" / "manifest.yaml").exists():
                    errors.append(f"style variant {identifier!r}: missing base style {base!r}")
        except (OSError, ValueError, json.JSONDecodeError) as error:
            errors.append(f"_style_variants.json: {error}")

    canonicals: list[str] = []
    variants_total = 0
    for package in sorted(research.glob("*/draft")):
        manifest_path = package / "manifest.yaml"
        if not manifest_path.exists():
            continue
        try:
            manifest = loads_flow_map(manifest_path.read_text(encoding="utf-8"))
        except ValueError as error:
            errors.append(f"{package.parent.name}: {error}")
            continue
        if not manifest.get("canonical"):
            continue
        canonicals.append(str(manifest.get("id")))
        variants_path = package / "variants.yaml"
        if not variants_path.exists():
            errors.append(f"{manifest.get('id')}: canonical missing variants.yaml")
            continue
        try:
            variants = loads_flow_map(variants_path.read_text(encoding="utf-8"))
        except ValueError as error:
            errors.append(f"{manifest.get('id')}: variants.yaml: {error}")
            continue
        if variants.get("canonical") != manifest.get("id"):
            errors.append(f"{manifest.get('id')}: variants.canonical mismatch")
        entries = variants.get("variants") or []
        variants_total += len(entries)
        for entry in entries:
            recipe = entry.get("recipe") if isinstance(entry, dict) else None
            if not recipe or not (package / str(recipe)).exists():
                errors.append(f"{manifest.get('id')}: missing variant recipe {recipe!r}")
        aliases_for_canonical = set(variants.get("aliases") or [])
        for entry in entries:
            variant_id = entry.get("id") if isinstance(entry, dict) else None
            if variant_id and variant_id not in aliases_for_canonical:
                warnings.append(f"{manifest.get('id')}: variant {variant_id!r} missing from aliases")
            if variant_id and aliases.get(variant_id) != manifest.get("id"):
                warnings.append(f"{manifest.get('id')}: alias table does not map {variant_id!r} here")

    pending = counts.get("pending", 0)
    if pending and not args.allow_pending:
        errors.append(f"{pending} source entries are still pending")

    result = {
        "ok": not errors,
        "workspace": str(workspace),
        "sources": {
            "total": coverage.get("total", 0),
            "imported": counts.get("imported", 0),
            "empty": counts.get("empty", 0),
            "blocked": counts.get("blocked", 0),
            "pending": pending,
        },
        "aliases": len(aliases),
        "canonicals": len(canonicals),
        "variants": variants_total,
        "style_variants": len(style_variants),
        "errors": errors,
        "warnings": warnings,
    }
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(
            f"sources {result['sources']['imported']} imported / "
            f"{result['sources']['empty']} empty / {pending} pending; "
            f"aliases {result['aliases']}; canonicals {result['canonicals']}; variants {result['variants']}"
        )
        for error in errors:
            print(f"ERROR {error}")
        for warning in warnings:
            print(f"WARN {warning}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
