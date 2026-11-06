"""Command line entry for the UDE skill factory."""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path
from typing import Any

from .distill import distill, slugify
from .publish import publish
from .pipeline import ingest, screen_package
from .runner import run_recipe
from .validate import validate_package


def _repo_root() -> Path:
    return Path(__file__).resolve().parents[3]


def _workspace(repo_root: Path, override: str | None) -> Path:
    if override:
        return Path(override)
    configured = os.environ.get("UDE_WORKSPACE")
    if configured:
        path = Path(configured)
        # A stale shell env can point at a deleted workspace after a move.
        # Prefer the sibling output/ directory when the configured path is gone.
        if path.exists() and (path / "projects").exists():
            return path
    output = repo_root.parent / "output"
    if output.exists():
        return output
    if configured and Path(configured).exists():
        return Path(configured)
    return Path(configured) if configured else repo_root.parent / "UDE_WORK"


def _references(values: list[str]) -> list[dict[str, Any]]:
    result = []
    for value in values:
        candidate = Path(value)
        raw = candidate.read_text(encoding="utf-8") if candidate.exists() else value
        try:
            item = json.loads(raw)
        except json.JSONDecodeError as error:
            raise ValueError(f"--reference is not JSON or a JSON file: {error}") from error
        if not isinstance(item, dict):
            raise ValueError("--reference must be a JSON object")
        result.append(item)
    return result


def _read_text(path: str | None) -> str:
    if not path:
        return ""
    if path.startswith("@"):
        return Path(path[1:]).read_text(encoding="utf-8").strip()
    candidate = Path(path)
    return candidate.read_text(encoding="utf-8").strip() if candidate.exists() else path.strip()


def _parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="ude-skill", description="UDE skill factory")
    parser.add_argument("--repo", help="repository root (defaults to this checkout)")
    sub = parser.add_subparsers(dest="command")

    dist = sub.add_parser("distill", help="build a draft skill from a design or trace")
    dist.add_argument("--design")
    dist.add_argument("--trace")
    dist.add_argument("--brief")
    dist.add_argument("--id", dest="skill_id")
    dist.add_argument("--name")
    dist.add_argument("--layer", default="technique", choices=["logic", "profile", "style", "technique"])
    dist.add_argument("--category", default="other", help="category id under the selected layer")
    dist.add_argument("--thesis")
    dist.add_argument("--version", default="0.1.0")
    dist.add_argument("--when", action="append", default=[])
    dist.add_argument("--when-not", action="append", default=[])
    dist.add_argument("--tag", action="append", default=[])
    dist.add_argument("--conflict", action="append", default=[])
    dist.add_argument("--url", action="append", default=[])
    dist.add_argument("--reference", action="append", default=[], help="JSON object or path to JSON")
    dist.add_argument("--out")
    dist.add_argument("--workspace")
    dist.add_argument("--force", action="store_true")

    collect = sub.add_parser("collect", help="fetch URLs, screen them and compose a draft")
    collect.add_argument("--url", action="append", default=[])
    collect.add_argument("--urls-file")
    collect.add_argument("--sources", help="reuse an existing sources.jsonl / research directory")
    collect.add_argument("--id", dest="skill_id")
    collect.add_argument("--name")
    collect.add_argument("--layer", default="style", choices=["logic", "profile", "style", "technique"])
    collect.add_argument("--category")
    collect.add_argument("--brief")
    collect.add_argument("--design")
    collect.add_argument("--out")
    collect.add_argument("--workspace")
    collect.add_argument("--timeout", type=float, default=20.0)
    collect.add_argument("--delay", type=float, default=1.0)
    collect.add_argument("--heuristic", action="store_true", help="force the deterministic screen")
    collect.add_argument("--force", action="store_true")

    screen = sub.add_parser("screen", help="re-run AI/heuristic screening for an existing draft")
    screen.add_argument("package")
    screen.add_argument("--workspace")
    screen.add_argument("--heuristic", action="store_true")
    screen.add_argument("--write", action="store_true")

    val = sub.add_parser("validate", help="validate an existing package")
    val.add_argument("package")

    run = sub.add_parser("run", help="execute a recipe against the UDE MCP server")
    run.add_argument("package")
    run.add_argument("--workspace")
    run.add_argument("--bin")

    pub = sub.add_parser("publish", help="copy an approved package into knowledge/")
    pub.add_argument("package")
    pub.add_argument("--approved-by", required=True)
    pub.add_argument("--confirm", action="store_true")
    pub.add_argument("--replace", action="store_true")

    cons = sub.add_parser("consolidate", help="scan published skills and draft a merge")
    cons.add_argument("--threshold", type=float, default=0.78)
    cons.add_argument("--workspace")
    cons.add_argument("--layer")
    cons.add_argument("--category")
    cons.add_argument("--apply", action="store_true")
    cons.add_argument("--group", type=int, default=0, help="group index from the scan report")
    cons.add_argument("--id", dest="new_id")
    cons.add_argument("--name")
    cons.add_argument("--out")
    cons.add_argument("--force", action="store_true")
    cons.add_argument("--allow-executable", action="store_true")

    studio = sub.add_parser("studio", help="open the local human review studio")
    studio.add_argument("--workspace")
    studio.add_argument("--host", default="127.0.0.1")
    studio.add_argument("--port", type=int, default=8765)
    studio.add_argument(
        "--open",
        dest="open_browser",
        action="store_true",
        default=True,
        help="open the Studio in the default browser (default)",
    )
    studio.add_argument(
        "--no-open",
        dest="open_browser",
        action="store_false",
        help="print the URL but do not open a browser",
    )
    return parser


def _collect(args: argparse.Namespace, repo_root: Path) -> dict[str, Any]:
    urls = [str(item).strip() for item in args.url if str(item).strip()]
    if args.urls_file:
        urls.extend(
            line.strip()
            for line in Path(args.urls_file).read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.strip().startswith("#")
        )
    return ingest(
        repo_root=repo_root,
        workspace=_workspace(repo_root, args.workspace),
        urls=urls,
        name=args.name,
        skill_id=args.skill_id,
        layer=args.layer,
        category=args.category,
        brief=_read_text(args.brief),
        design=Path(args.design) if args.design else None,
        out=Path(args.out) if args.out else None,
        timeout=args.timeout,
        delay=args.delay,
        force=args.force,
        heuristic=args.heuristic,
        sources_path=Path(args.sources) if args.sources else None,
    )


def _screen(args: argparse.Namespace, repo_root: Path) -> dict[str, Any]:
    return screen_package(
        repo_root=repo_root,
        package=Path(args.package),
        heuristic=args.heuristic,
        write=args.write,
    )


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(argv)
    repo_root = Path(args.repo).resolve() if getattr(args, "repo", None) else _repo_root()
    if args.command == "distill":
        design = Path(args.design).resolve() if args.design else None
        trace = Path(args.trace).resolve() if args.trace else None
        brief = Path(args.brief).resolve() if args.brief else None
        identifier = slugify(args.skill_id or (design.stem if design else "skill"))
        workspace = _workspace(repo_root, args.workspace)
        out = Path(args.out).resolve() if args.out else workspace / "research" / identifier / "draft"
        try:
            result = distill(
                repo_root=repo_root,
                out_dir=out,
                design_path=design,
                trace_path=trace,
                brief_path=brief,
                skill_id=identifier,
                name=args.name,
                layer=args.layer,
                category=args.category,
                thesis=args.thesis,
                when=args.when,
                when_not=args.when_not,
                tags=args.tag,
                conflicts=args.conflict,
                urls=args.url,
                references=_references(args.reference),
                version=args.version,
                force=args.force,
            )
        except (OSError, ValueError) as error:
            print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
            return 2
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0 if result["ok"] else 1
    if args.command == "collect":
        try:
            result = _collect(args, repo_root)
        except (OSError, ValueError) as error:
            print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
            return 2
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0 if result["ok"] else 1
    if args.command == "screen":
        try:
            result = _screen(args, repo_root)
        except (OSError, ValueError) as error:
            print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
            return 2
        print(json.dumps(result, ensure_ascii=False, indent=2, default=str))
        return 0 if result["ok"] else 1
    if args.command == "validate":
        report = validate_package(Path(args.package), repo_root=repo_root, for_publish=False)
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 0 if report["ok"] else 1
    if args.command == "run":
        try:
            result = run_recipe(
                Path(args.package),
                repo_root=repo_root,
                binary=Path(args.bin).resolve() if args.bin else None,
                workspace=Path(args.workspace).resolve() if args.workspace else None,
            )
        except (OSError, ValueError, RuntimeError) as error:
            print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
            return 2
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0 if result["ok"] else 1
    if args.command == "publish":
        if not args.confirm:
            print(json.dumps({"ok": False, "error": "publish requires --confirm and a human --approved-by"}, ensure_ascii=False))
            return 2
        try:
            result = publish(
                Path(args.package),
                repo_root=repo_root,
                approved_by=args.approved_by,
                replace=args.replace,
            )
        except (OSError, ValueError) as error:
            print(json.dumps({"ok": False, "error": str(error)}, ensure_ascii=False))
            return 2
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0 if result["ok"] else 1
    if args.command is None:
        from .studio import run_studio

        run_studio(
            repo_root=repo_root,
            workspace=_workspace(repo_root, None),
            open_browser=True,
        )
        return 0
    if args.command == "consolidate":
        from .merge import apply_merge, scan_library

        knowledge = repo_root / "knowledge"
        report = scan_library(knowledge, threshold=args.threshold, layer=args.layer, category=args.category)
        if not args.apply:
            print(json.dumps(report, ensure_ascii=False, indent=2))
            return 0
        groups = report.get("groups", [])
        if not groups:
            print(json.dumps({"ok": False, "error": "no duplicate group found", **report}, ensure_ascii=False))
            return 1
        if args.group < 0 or args.group >= len(groups):
            print(json.dumps({"ok": False, "error": f"group index out of range: {args.group}"}, ensure_ascii=False))
            return 2
        group = groups[args.group]
        if group.get("executable") and not args.allow_executable:
            print(json.dumps({"ok": False, "error": "executable skills need --allow-executable; merge may change behavior", "group": group}, ensure_ascii=False))
            return 2
        try:
            result = apply_merge(
                knowledge,
                group,
                repo_root=repo_root,
                workspace=_workspace(repo_root, args.workspace),
                out_dir=Path(args.out).resolve() if args.out else None,
                new_id=args.new_id,
                name=args.name,
                force=args.force,
            )
        except (OSError, ValueError, FileExistsError) as error:
            print(json.dumps({"ok": False, "error": str(error), "group": group}, ensure_ascii=False))
            return 2
        print(json.dumps({"ok": result["ok"], "group": group, "merge": result}, ensure_ascii=False, indent=2))
        return 0 if result["ok"] else 1
    if args.command == "studio":
        from .studio import run_studio

        run_studio(
            repo_root=repo_root,
            workspace=_workspace(repo_root, args.workspace),
            host=args.host,
            port=args.port,
            open_browser=args.open_browser,
        )
        return 0
    return 2


if __name__ == "__main__":
    sys.exit(main())
