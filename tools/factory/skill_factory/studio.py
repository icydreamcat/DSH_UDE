"""Local review studio: search, tag, categorize, approve and publish drafts."""

from __future__ import annotations

import getpass
import json
import re
import os
import subprocess
import sys
import threading
import urllib.parse
import webbrowser
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from .categories import LAYER_ORDER, add_category, ensure_category, load_categories, load_taxonomy
from .merge import apply_merge, scan_library
from .pipeline import ingest, screen_package
from .publish import publish
from .review import load_review, save_review
from .validate import _v2_sections, validate_package
from .tags import tag_labels
from .translation import translate_package, translation_status
from .yaml_lite import loads_flow_map

STATIC = Path(__file__).resolve().parent / "static"
MAX_BODY = 1_000_000


def default_reviewer() -> str:
    for key in ("USERNAME", "USER", "LOGNAME"):
        value = os.environ.get(key, "").strip()
        if value:
            return value
    try:
        return getpass.getuser().strip()
    except (OSError, KeyError):
        return "reviewer"


def _read_json(path: Path, fallback: Any) -> Any:
    if not path.exists():
        return fallback
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return fallback


def _library_report(package: Path, skill_text: str) -> dict[str, Any] | None:
    path = package / "library.yaml"
    if not path.exists():
        return None
    library = _manifest(path)
    if not library:
        return None
    headings = [
        line[3:].strip()
        for line in skill_text.splitlines()
        if line.startswith("## ")
    ]
    counts: dict[str, int] = {}
    for heading in headings:
        counts[heading] = counts.get(heading, 0) + 1
    entries: list[dict[str, Any]] = []
    for entry in library.get("entries", []) if isinstance(library.get("entries"), list) else []:
        if not isinstance(entry, dict):
            continue
        section = str(entry.get("section") or "")
        entries.append({
            **entry,
            "present": section in counts,
            "duplicate": counts.get(section, 0) > 1,
        })
    required = [
        str(item)
        for item in library.get("requiredSections", [])
        if isinstance(item, str)
    ] if isinstance(library.get("requiredSections"), list) else []
    missing = [item for item in required if item not in counts]
    duplicates = [item for item, count in counts.items() if count > 1]
    entry_counts: dict[str, int] = {}
    for entry in entries:
        section = str(entry.get("section") or "")
        entry_counts[section] = entry_counts.get(section, 0) + 1
    duplicate_entries = [item for item, count in entry_counts.items() if count > 1]
    manifest = _manifest(package / "manifest.yaml")
    contract = manifest.get("style_contract") if isinstance(manifest.get("style_contract"), dict) else {}
    routes = contract.get("routes") if isinstance(contract.get("routes"), list) else []
    by_need: dict[str, list[dict[str, Any]]] = {}
    for route in routes:
        if not isinstance(route, dict):
            continue
        need = str(route.get("need") or "").strip()
        if need:
            by_need.setdefault(need, []).append(route)
    conflicting = []
    for need, items in by_need.items():
        signatures = {json.dumps(item, sort_keys=True, ensure_ascii=False) for item in items}
        if len(signatures) > 1:
            conflicting.append({"need": need, "routes": items})
    return {
        **library,
        "entryCount": len(entries),
        "entries": entries,
        "missingSections": missing,
        "duplicateSections": duplicates,
        "duplicateEntries": duplicate_entries,
        "conflictingRoutes": conflicting,
        "organized": not missing and not duplicates and not duplicate_entries and not conflicting and all(item.get("present") for item in entries),
    }

def _subfiles(package: Path) -> list[dict[str, Any]]:
    files: list[dict[str, Any]] = []
    for folder in ("cards", "examples"):
        base = package / folder
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*")):
            if not path.is_file():
                continue
            try:
                text = path.read_text(encoding="utf-8")[:24000]
            except (OSError, UnicodeDecodeError):
                continue
            files.append({"path": path.relative_to(package).as_posix(), "name": path.name, "chars": len(text), "content": text})
    return files


def _manifest(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    try:
        return loads_flow_map(path.read_text(encoding="utf-8"))
    except ValueError:
        return {}


class SkillStore:
    def __init__(self, repo_root: Path, workspace: Path) -> None:
        self.repo_root = repo_root
        self.workspace = workspace

    def _settings_path(self) -> Path:
        return self.workspace / "config" / "studio.json"

    def default_reviewer(self) -> str:
        path = self._settings_path()
        if path.exists():
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                name = str(data.get("reviewer") or "").strip()
                if name:
                    return name
            except (OSError, json.JSONDecodeError):
                pass
        return default_reviewer()

    def remember_reviewer(self, name: str) -> None:
        name = name.strip()
        if not name:
            return
        path = self._settings_path()
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            json.dumps({"reviewer": name}, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )

    def _record(self, package: Path, published: bool) -> dict[str, Any] | None:
        manifest = _manifest(package / "manifest.yaml")
        if not manifest:
            return None
        review = load_review(package)
        ai = _read_json(package / "ai_review.json", {})
        validation = _read_json(package / "validation.json", {})
        if not validation:
            validation = validate_package(package, repo_root=self.repo_root)
        references = _read_json(package / "references.json", [])
        dedupe = _read_json(package / "dedupe.json", {"maxScore": 0.0, "matches": []})
        translation = _read_json(package / "translations.zh.json", None)
        recipe = _manifest(package / "recipe.yaml")
        status = "published" if published else review.get("status", "pending")
        tags = review.get("tags") or manifest.get("tags") or ai.get("tags") or []
        layer = str(manifest.get("layer") or "style")
        category = ensure_category(
            self.repo_root / "knowledge",
            layer,
            str(review.get("category") or manifest.get("category") or ai.get("category") or "other"),
        )
        skill_text = (package / "SKILL.md").read_text(encoding="utf-8") if (package / "SKILL.md").exists() else ""
        library = _library_report(package, skill_text)
        record = {
            "id": manifest.get("id") or package.parent.name,
            "name": manifest.get("name") or manifest.get("id"),
            "layer": layer,
            "category": category,
            "tags": tags,
            "tagLabels": tag_labels(tags),
            "status": status,
            "summary": manifest.get("summary") or ai.get("summary") or "",
            "thesis": manifest.get("thesis") or "",
            "score": ai.get("qualityScore"),
            "recommendation": ai.get("recommendedAction"),
            "provider": ai.get("provider"),
            "executable": bool(manifest.get("executable", bool(recipe))),
            "recipeSteps": len(recipe.get("steps", [])) if recipe else 0,
            "sources": len(references) if isinstance(references, list) else 0,
            "sourceUrls": [item.get("url") for item in references if isinstance(item, dict)],
            "validationOk": bool(validation.get("ok", True)),
            "validationErrors": validation.get("errors", []),
            "similarMax": dedupe.get("maxScore", 0.0),
            "similarCount": len(dedupe.get("matches", [])),
            "updatedAt": max(
                (path.stat().st_mtime for path in (package / "manifest.yaml", package / "review.json", package / "ai_review.json") if path.exists()),
                default=0,
            ),
            "path": str(package),
            "parameters": manifest.get("parameters", {}),
            "published": published,
            "preview": (package / "preview.png").exists(),
            "reviewedBy": review.get("reviewedBy", ""),
            "notes": review.get("notes", ""),
            "library": library,
            "schemaVersion": int(manifest.get("schema_version") or 1),
            "code": manifest.get("code", ""),
            "codeLabel": manifest.get("code_label", ""),
            "nameZh": manifest.get("name_zh", ""),
            "stage": manifest.get("stage", []),
            "blockTypes": manifest.get("block_types", []),
            "requires": manifest.get("requires", []),
            "conflicts": manifest.get("conflicts", []),
            "enhances": manifest.get("enhances", []),
            "softTensions": manifest.get("soft_tensions", []),
            "alternatives": manifest.get("alternatives", []),
            "logic": manifest.get("logic", []),
            "profileHub": manifest.get("profile_hub", {}),
            "styleContract": manifest.get("style_contract", {}),
            "techniqueSpec": manifest.get("technique_spec", {}),
            "specialtyContract": manifest.get("specialty_contract", {}),
            "when": manifest.get("when", []),
            "whenNot": manifest.get("when_not", []),
            "checks": manifest.get("checks", []),
            "source": manifest.get("source", {}),
            "sectionSchema": manifest.get("section_schema", ""),
            "v2Sections": _v2_sections(skill_text, layer, manifest.get("section_schema")) if int(manifest.get("schema_version") or 1) == 2 else None,
        }
        return record

    def all(self) -> list[dict[str, Any]]:
        records: list[dict[str, Any]] = []
        for path in sorted((self.workspace / "research").glob("*/draft")):
            record = self._record(path, False)
            if record:
                records.append(record)
        for path in sorted((self.repo_root / "knowledge" / "skills").glob("*/*")):
            record = self._record(path, True)
            if record:
                records.append(record)
        for path in sorted((self.repo_root / "knowledge" / "specialties").glob("*")):
            if path.is_dir():
                record = self._record(path, True)
                if record:
                    records.append(record)
        unique: dict[str, dict[str, Any]] = {}
        for record in records:
            existing = unique.get(record["id"])
            if existing is None or record["published"] or not existing["published"]:
                unique[record["id"]] = record
        layer_order = {layer: index for index, layer in enumerate(LAYER_ORDER)}
        def sort_key(item: dict[str, Any]):
            code = str(item.get("code") or "")
            parts = tuple(int(part) if part.isdigit() else part for part in re.split(r"(\d+)", code) if part)
            return (layer_order.get(item.get("layer"), 99), 0 if code else 1, parts, item.get("id", ""))
        return sorted(unique.values(), key=sort_key)

    def find(self, skill_id: str) -> dict[str, Any] | None:
        return next((item for item in self.all() if item["id"] == skill_id), None)

    def detail(self, skill_id: str) -> dict[str, Any] | None:
        record = self.find(skill_id)
        if record is None:
            return None
        package = Path(record["path"])
        ai = _read_json(package / "ai_review.json", {})
        review = load_review(package)
        validation = validate_package(package, repo_root=self.repo_root)
        references = _read_json(package / "references.json", [])
        dedupe = _read_json(package / "dedupe.json", {"maxScore": 0.0, "matches": []})
        translation = _read_json(package / "translations.zh.json", None)
        recipe = _manifest(package / "recipe.yaml")
        skil = (package / "SKILL.md").read_text(encoding="utf-8") if (package / "SKILL.md").exists() else ""
        source_text = ""
        full_sources = package.parent / "sources.jsonl"
        if full_sources.exists():
            for line in full_sources.read_text(encoding="utf-8").splitlines():
                try:
                    item = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if item.get("status") == "ok" and item.get("text"):
                    source_text = str(item["text"])[:4000]
                    break
        return {
            **record,
            "ai": ai,
            "review": review,
            "validation": validation,
            "references": references if isinstance(references, list) else [],
            "dedupe": dedupe,
            "translation": translation if isinstance(translation, dict) else None,
            "translationStatus": translation_status(package, translation if isinstance(translation, dict) else None),
            "recipe": recipe,
            "skillExcerpt": skil[:24000],
            "sourceExcerpt": source_text,
            "categories": load_categories(self.repo_root / "knowledge"),
            "layers": load_taxonomy(self.repo_root / "knowledge"),
            "subfiles": _subfiles(package),
        }

    def export_feedback(self, scope: str = "all") -> dict[str, Any]:
        records = self.all()
        selected = []
        for item in records:
            status = item.get("status")
            if scope == "commented" and not (item.get("notes") or "").strip():
                continue
            if scope == "non-pending" and status == "pending":
                continue
            selected.append(item)
        lines = ["# UDE Skill Review Feedback", ""]
        counts = {"approved": 0, "hold": 0, "rejected": 0, "pending": 0, "published": 0}
        for layer in LAYER_ORDER:
            group = [item for item in selected if item.get("layer") == layer]
            if not group:
                continue
            lines.append(f"## {layer}")
            for item in group:
                status = str(item.get("status") or "pending")
                counts[status] = counts.get(status, 0) + 1
                label = item.get("codeLabel") or item.get("code") or item.get("id")
                lines.append(f"- `{label}` **{item.get('name')}** — {status}")
                notes = str(item.get("notes") or "").strip()
                if notes:
                    lines.extend(f"  - {line}" for line in notes.splitlines())
            lines.append("")
        return {"ok": True, "markdown": "\n".join(lines).strip() + "\n", "counts": counts, "count": len(selected)}

    def batch_review(self, ids: list[str], status: str, reviewed_by: str) -> dict[str, Any]:
        results = []
        for skill_id in ids:
            record = self.find(str(skill_id))
            if record is None:
                results.append({"id": skill_id, "ok": False, "error": "unknown"})
                continue
            try:
                self.review(
                    str(skill_id), status=status,
                    tags=list(record.get("tags") or []),
                    category=str(record.get("category") or "other"),
                    notes=str(record.get("notes") or ""),
                    reviewed_by=reviewed_by,
                    layer=str(record.get("layer") or ""),
                )
                results.append({"id": skill_id, "ok": True, "status": status})
            except (ValueError, OSError) as error:
                results.append({"id": skill_id, "ok": False, "error": str(error)})
        return {"ok": True, "results": results, "count": len(results)}

    def review(
        self,
        skill_id: str,
        *,
        status: str,
        tags: list[str],
        category: str,
        notes: str,
        reviewed_by: str,
        layer: str | None = None,
    ) -> dict[str, Any]:
        record = self.find(skill_id)
        if record is None:
            raise ValueError(f"unknown skill {skill_id!r}")
        if record["published"]:
            raise ValueError("published skills cannot be edited here")
        target_layer = (layer or str(record["layer"])).strip()
        if target_layer not in LAYER_ORDER:
            raise ValueError(f"unknown layer {target_layer!r}")
        if status == "approved" and record.get("layer") == "style":
            package = Path(record["path"])
            skill_text = (package / "SKILL.md").read_text(encoding="utf-8") if (package / "SKILL.md").exists() else ""
            report = _library_report(package, skill_text)
            if report is not None and not report.get("organized", True):
                raise ValueError("style library is not organized; fix missing/duplicate/conflicting entries before approval")
        entered_reviewer = reviewed_by.strip()
        if entered_reviewer:
            self.remember_reviewer(entered_reviewer)
        elif status == "approved":
            reviewed_by = self.default_reviewer()
        category = ensure_category(
            self.repo_root / "knowledge",
            target_layer,
            category or "other",
        )
        review = save_review(
            Path(record["path"]),
            status=status,
            tags=tags,
            category=category,
            notes=notes,
            reviewed_by=reviewed_by,
            layer=target_layer,
        )
        return {"ok": True, "review": review}

    def publish(self, skill_id: str, approved_by: str) -> dict[str, Any]:
        record = self.find(skill_id)
        if record is None:
            raise ValueError(f"unknown skill {skill_id!r}")
        if record["published"]:
            raise ValueError("already published")
        review = load_review(Path(record["path"]))
        if review.get("status") != "approved":
            raise ValueError("review must be approved before publish")
        approved_by = approved_by.strip() or str(review.get("reviewedBy") or self.default_reviewer())
        if not review.get("reviewedBy"):
            raise ValueError("review has no reviewer")
        if approved_by != review.get("reviewedBy"):
            raise ValueError("publisher must match the reviewer who approved this draft")
        return publish(
            Path(record["path"]),
            repo_root=self.repo_root,
            approved_by=approved_by.strip(),
            replace=False,
        )

    def merge_scan(self, threshold: float = 0.78) -> dict[str, Any]:
        return scan_library(
            self.repo_root / "knowledge",
            threshold=max(0.0, min(1.0, threshold)),
        )

    def merge_apply(self, body: dict[str, Any]) -> dict[str, Any]:
        report = self.merge_scan(float(body.get("threshold") or 0.78))
        groups = report.get("groups", [])
        try:
            index = int(body.get("group") or 0)
        except (TypeError, ValueError) as error:
            raise ValueError("group must be an integer") from error
        if index < 0 or index >= len(groups):
            raise ValueError("merge group not found")
        group = groups[index]
        if group.get("executable"):
            raise ValueError("executable skills need CLI --allow-executable; merge could change behavior")
        return apply_merge(
            self.repo_root / "knowledge",
            group,
            repo_root=self.repo_root,
            workspace=self.workspace,
            new_id=str(body.get("id") or "") or None,
            name=str(body.get("name") or "") or None,
            force=bool(body.get("force")),
        )

    def collect(self, body: dict[str, Any]) -> dict[str, Any]:
        raw_urls = body.get("urls") or []
        if isinstance(raw_urls, str):
            urls = [line.strip() for line in raw_urls.splitlines() if line.strip()]
        else:
            urls = [str(item).strip() for item in raw_urls if str(item).strip()]
        return ingest(
            repo_root=self.repo_root,
            workspace=self.workspace,
            urls=urls,
            name=body.get("name"),
            skill_id=body.get("id"),
            layer=body.get("layer") or "style",
            category=body.get("category"),
            brief=body.get("brief") or "",
            design=Path(body["design"]) if body.get("design") else None,
            timeout=float(body.get("timeout") or 20),
            delay=0.5,
            force=bool(body.get("force")),
            heuristic=bool(body.get("heuristic")),
        )


class Handler(BaseHTTPRequestHandler):
    store: SkillStore

    def log_message(self, _format: str, *_args: Any) -> None:
        return

    def _same_origin(self) -> bool:
        origin = self.headers.get("Origin")
        if not origin:
            return True
        return origin.startswith("http://127.0.0.1:") or origin.startswith("http://localhost:")

    def _send(self, status: int, payload: bytes, content_type: str) -> None:
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(payload)

    def _json(self, status: int, data: Any) -> None:
        self._send(status, json.dumps(data, ensure_ascii=False).encode("utf-8"), "application/json; charset=utf-8")

    def _body(self) -> dict[str, Any]:
        length = int(self.headers.get("Content-Length") or 0)
        if length <= 0 or length > MAX_BODY:
            return {}
        try:
            data = json.loads(self.rfile.read(length).decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError):
            return {}
        return data if isinstance(data, dict) else {}

    def do_GET(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        if parsed.path in {"/", "/index.html"}:
            page = (STATIC / "index.html").read_bytes()
            self._send(HTTPStatus.OK, page, "text/html; charset=utf-8")
            return
        if parsed.path == "/api/state":
            skills = self.store.all()
            categories = load_categories(self.store.repo_root / "knowledge")
            layers = load_taxonomy(self.store.repo_root / "knowledge")
            counts: dict[str, int] = {}
            for item in skills:
                counts[item["status"]] = counts.get(item["status"], 0) + 1
            all_tags = sorted({str(tag) for item in skills for tag in item.get("tags", [])})
            self._json(HTTPStatus.OK, {
                "skills": skills,
                "categories": categories,
                "layers": layers,
                "counts": counts,
                "defaultReviewer": self.store.default_reviewer(),
                "tagLabels": tag_labels(all_tags),
                "aiConfigured": bool(os.environ.get("UDE_LLM_API_KEY") or os.environ.get("UDE_LLM_COMMAND")),
            })
            return
        if parsed.path == "/api/merges":
            try:
                threshold = float(urllib.parse.parse_qs(parsed.query).get("threshold", ["0.78"])[0])
                report = self.store.merge_scan(threshold)
            except ValueError as error:
                self._json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": str(error)})
                return
            self._json(HTTPStatus.OK, {"ok": True, **report})
            return
        if parsed.path == "/api/skill":
            skill_id = urllib.parse.parse_qs(parsed.query).get("id", [""])[0]
            detail = self.store.detail(skill_id)
            if detail is None:
                self._json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "not found"})
            else:
                self._json(HTTPStatus.OK, {"ok": True, "skill": detail})
            return
        if parsed.path == "/api/export-feedback":
            scope = urllib.parse.parse_qs(parsed.query).get("scope", ["all"])[0]
            self._json(HTTPStatus.OK, self.store.export_feedback(scope))
            return
        if parsed.path == "/preview":
            skill_id = urllib.parse.parse_qs(parsed.query).get("id", [""])[0]
            record = self.store.find(skill_id)
            path = Path(record["path"]) / "preview.png" if record else None
            if path and path.exists():
                self._send(HTTPStatus.OK, path.read_bytes(), "image/png")
            else:
                self._json(HTTPStatus.NOT_FOUND, {"ok": False})
            return
        self._json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "not found"})

    def do_POST(self) -> None:
        if not self._same_origin():
            self._json(HTTPStatus.FORBIDDEN, {"ok": False, "error": "cross-origin request blocked"})
            return
        parsed = urllib.parse.urlparse(self.path)
        body = self._body()
        try:
            if parsed.path == "/api/batch-review":
                result = self.store.batch_review(
                    [str(item) for item in body.get("ids", []) if isinstance(item, str)],
                    str(body.get("status") or "pending"),
                    str(body.get("reviewedBy") or ""),
                )
            elif parsed.path == "/api/review":
                result = self.store.review(
                    str(body.get("id") or ""),
                    status=str(body.get("status") or "pending"),
                    tags=body.get("tags") if isinstance(body.get("tags"), list) else [],
                    category=str(body.get("category") or "other"),
                    notes=str(body.get("notes") or ""),
                    reviewed_by=str(body.get("reviewedBy") or ""),
                    layer=str(body.get("layer") or ""),
                )
            elif parsed.path == "/api/category":
                result = add_category(
                    self.store.repo_root / "knowledge",
                    layer=str(body.get("layer") or "style"),
                    name=str(body.get("name") or ""),
                    identifier=str(body.get("id") or body.get("nameEn") or ""),
                    name_zh=str(body.get("nameZh") or ""),
                    description=str(body.get("description") or ""),
                )
            elif parsed.path == "/api/translate":
                record = self.store.find(str(body.get("id") or ""))
                if record is None:
                    raise ValueError("unknown skill")
                if record["published"]:
                    raise ValueError("published skills are read-only here")
                result = translate_package(
                    Path(record["path"]),
                    force=bool(body.get("force")),
                    config_path=self.store.workspace / "config" / "translation.json",
                )
            elif parsed.path == "/api/merge":
                result = self.store.merge_apply(body)
            elif parsed.path == "/api/publish":
                result = self.store.publish(
                    str(body.get("id") or ""),
                    str(body.get("approvedBy") or ""),
                )
            elif parsed.path == "/api/collect":
                result = self.store.collect(body)
            elif parsed.path == "/api/screen":
                record = self.store.find(str(body.get("id") or ""))
                if record is None:
                    raise ValueError("unknown skill")
                result = screen_package(
                    repo_root=self.store.repo_root,
                    package=Path(record["path"]),
                    heuristic=bool(body.get("heuristic")),
                    write=True,
                )
            else:
                self._json(HTTPStatus.NOT_FOUND, {"ok": False, "error": "not found"})
                return
        except (ValueError, OSError, FileExistsError) as error:
            self._json(HTTPStatus.BAD_REQUEST, {"ok": False, "error": str(error)})
            return
        self._json(HTTPStatus.OK, result)


def _open_browser(url: str) -> None:
    """Open the Studio in the user's browser, with OS-level fallbacks."""
    try:
        if webbrowser.open(url, new=2):
            return
    except (OSError, webbrowser.Error):
        pass
    try:
        if sys.platform == "win32":
            os.startfile(url)  # type: ignore[attr-defined]
            return
        if sys.platform == "darwin":
            subprocess.Popen(["open", url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            return
        subprocess.Popen(["xdg-open", url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return
    except (OSError, subprocess.SubprocessError):
        pass
    print(f"Could not open a browser automatically; open {url}", flush=True)


def run_studio(
    *,
    repo_root: Path,
    workspace: Path,
    host: str = "127.0.0.1",
    port: int = 8765,
    open_browser: bool = False,
) -> None:
    handler = type("BoundHandler", (Handler,), {"store": SkillStore(repo_root, workspace)})
    try:
        server = ThreadingHTTPServer((host, port), handler)
    except OSError as error:
        print(f"Studio could not listen on {host}:{port}: {error}", flush=True)
        print("Use another --port, or stop the process already using it.", flush=True)
        raise
    url = f"http://{host}:{server.server_address[1]}/"
    print(f"UDE Skill Studio: {url}", flush=True)
    print(f"workspace: {workspace}", flush=True)
    print("Ctrl+C to stop", flush=True)
    if open_browser:
        threading.Timer(0.8, lambda: _open_browser(url)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
