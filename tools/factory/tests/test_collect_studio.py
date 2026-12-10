from __future__ import annotations

import json
import shutil
import sys
import tempfile
import threading
import unittest
import urllib.request
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.pipeline import ingest  # noqa: E402
from skill_factory.review import load_review  # noqa: E402
from skill_factory.studio import Handler, SkillStore, _library_report  # noqa: E402
from skill_factory.yaml_lite import dumps_flow_map, loads_flow_map  # noqa: E402

REPO = Path(__file__).resolve().parents[3]


def _write_page(root: Path, name: str, title: str, author: str, body: str) -> None:
    (root / name).write_text(
        f"""<!doctype html><html><head>
        <title>{title}</title>
        <meta name="author" content="{author}">
        <meta name="description" content="A collected visual reference">
        </head><body>
        <nav>navigation should be skipped</nav>
        <article><h1>{title}</h1>{''.join(f'<p>{line}</p>' for line in body.split(chr(10)) if line.strip())}</article>
        <footer>footer should be skipped</footer>
        </body></html>""",
        encoding="utf-8",
    )


class _QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *_args) -> None:
        return


class CollectorStudioTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.pages = tempfile.TemporaryDirectory()
        root = Path(cls.pages.name)
        _write_page(
            root,
            "one.html",
            "Modernism Grid Editorial",
            "Ada",
            "The grid uses twelve columns with a wide outer margin.\n"
            "Typography is restrained and the palette is almost monochrome.\n"
            "Use white space to separate the headline from the caption.",
        )
        _write_page(
            root,
            "two.html",
            "Poster Rhythm Study",
            "Bau",
            "A poster series repeats a narrow column rhythm across the sheet.\n"
            "The accent color is used only on the index and the date.\n"
            "Avoid decorative shadows; keep the surface flat.",
        )
        _write_page(
            root,
            "three.html",
            "Editorial Type Notes",
            "Cora",
            "Editorial hierarchy depends on a clear scale ratio between headline and body.\n"
            "The layout uses a baseline rhythm and a small number of type sizes.\n"
            "Keep the composition quiet and legible.",
        )
        cls.server = ThreadingHTTPServer(
            ("127.0.0.1", 0),
            partial(_QuietHandler, directory=str(root)),
        )
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()
        cls.port = cls.server.server_address[1]

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.server.server_close()
        cls.pages.cleanup()

    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        (self.repo / "schemas").mkdir(parents=True)
        shutil.copy(REPO / "schemas" / "skill.schema.json", self.repo / "schemas" / "skill.schema.json")
        (self.repo / "knowledge").mkdir()
        self.workspace = self.root / "workspace"

    def tearDown(self) -> None:
        self.temp.cleanup()

    def ingest(self, **overrides) -> dict:
        values = {
            "repo_root": self.repo,
            "workspace": self.workspace,
            "urls": [f"http://127.0.0.1:{self.port}/{name}" for name in ("one.html", "two.html", "three.html")],
            "name": "Modernism Grid",
            "skill_id": "modernism-grid",
            "layer": "style",
            "category": "modernism",
            "brief": "A quiet editorial system for a cultural journal.",
            "heuristic": True,
        }
        values.update(overrides)
        return ingest(**values)

    def test_collect_screen_and_compose(self) -> None:
        result = self.ingest()
        self.assertTrue(result["ok"], result)
        package = self.workspace / "research" / "modernism-grid" / "draft"
        self.assertTrue((package / "manifest.yaml").exists())
        self.assertTrue((package / "library.yaml").exists())
        manifest = loads_flow_map((package / "manifest.yaml").read_text(encoding="utf-8"))
        self.assertEqual(manifest["category"], "modernism")
        self.assertFalse(manifest["executable"])
        ai = json.loads((package / "ai_review.json").read_text(encoding="utf-8"))
        self.assertEqual(ai["provider"], "heuristic")
        self.assertIn("grid", ai["tags"])
        self.assertGreater(ai["qualityScore"], 0.3)
        draft_sources = (package / "sources.jsonl").read_text(encoding="utf-8")
        self.assertNotIn('"text":', draft_sources)
        full_sources = self.workspace / "research" / "modernism-grid" / "sources.jsonl"
        self.assertIn('"text":', full_sources.read_text(encoding="utf-8"))
        self.assertEqual(load_review(package)["status"], "pending")

    def test_style_library_report(self) -> None:
        package = self.root / "style-package"
        package.mkdir()
        (package / "SKILL.md").write_text(
            "# Modernism\n\n## Start with the need\n\nA.\n\n## The instruction\n\nB.\n\n"
            "## Technique routing\n\nC.\n\n## Operation cards\n\nD.\n\n"
            "## What the style does not decide\n\nE.\n\n## Checks\n\nF.\n",
            encoding="utf-8",
        )
        manifest = {
            "id": "modernism",
            "style_contract": {"routes": [{"need": "type", "skill": "typography-and-scale", "range": "3-5 levels"}]},
        }
        (package / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        library = {
            "schemaVersion": 1,
            "id": "modernism",
            "name": "Modernism",
            "status": "draft",
            "requiredSections": ["Start with the need", "The instruction", "Technique routing", "Operation cards", "What the style does not decide", "Checks"],
            "entries": [
                {"id": "need", "section": "Start with the need"},
                {"id": "principles", "section": "The instruction"},
                {"id": "routing", "section": "Technique routing"},
                {"id": "operations", "section": "Operation cards"},
                {"id": "boundaries", "section": "What the style does not decide"},
            ],
        }
        (package / "library.yaml").write_text(dumps_flow_map(library), encoding="utf-8")
        report = _library_report(package, (package / "SKILL.md").read_text(encoding="utf-8"))
        self.assertIsNotNone(report)
        self.assertTrue(report["organized"])
        library["entries"].append({"id": "need-again", "section": "Start with the need"})
        (package / "library.yaml").write_text(dumps_flow_map(library), encoding="utf-8")
        report = _library_report(package, (package / "SKILL.md").read_text(encoding="utf-8"))
        self.assertFalse(report["organized"])
        self.assertTrue(report["duplicateEntries"])

    def test_review_and_publish(self) -> None:
        self.ingest()
        store = SkillStore(self.repo, self.workspace)
        record = store.find("modernism-grid")
        self.assertIsNotNone(record)
        self.assertEqual(record["status"], "pending")
        reviewer = 'O\'Neil "Q"'
        store.review(
            "modernism-grid",
            status="approved",
            tags=["grid", "editorial"],
            category="editorial",
            layer="profile",
            notes="Good evidence; keep.",
            reviewed_by=reviewer,
        )
        self.assertEqual(store.default_reviewer(), reviewer)
        result = store.publish("modernism-grid", reviewer)
        self.assertTrue(result["ok"], result)
        target = self.repo / "knowledge" / "skills" / "profiles" / "modernism-grid"
        self.assertTrue((target / "manifest.yaml").exists())
        manifest = loads_flow_map((target / "manifest.yaml").read_text(encoding="utf-8"))
        self.assertEqual(manifest["status"], "published")
        self.assertEqual(manifest["layer"], "profile")
        self.assertEqual(manifest["category"], "editorial")
        index = json.loads((self.repo / "knowledge" / "index.json").read_text(encoding="utf-8"))
        self.assertEqual(index["skills"][0]["id"], "modernism-grid")
        self.assertEqual(index["skills"][0]["layer"], "profile")
        self.assertEqual(index["skills"][0]["category"], "editorial")
        self.assertIn("tokenEstimate", index["skills"][0])
        settings = json.loads((self.workspace / "config" / "studio.json").read_text(encoding="utf-8"))
        self.assertEqual(settings["reviewer"], reviewer)
        self.assertEqual(SkillStore(self.repo, self.workspace).default_reviewer(), reviewer)
        self.assertFalse((target / "sources.jsonl").read_text(encoding="utf-8").find('"text":') >= 0)

    def test_studio_api_and_custom_category(self) -> None:
        self.ingest()
        store = SkillStore(self.repo, self.workspace)
        handler = type("TestHandler", (Handler,), {"store": store})
        server = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        base = f"http://127.0.0.1:{server.server_address[1]}"
        try:
            with urllib.request.urlopen(f"{base}/", timeout=10) as response:
                self.assertIn("UDE 技能评审台", response.read().decode("utf-8"))
            with urllib.request.urlopen(f"{base}/api/state", timeout=10) as response:
                state = json.loads(response.read())
            self.assertEqual(state["skills"][0]["id"], "modernism-grid")
            self.assertTrue(state["defaultReviewer"])
            self.assertEqual(state["tagLabels"]["grid"], "网格")
            request = urllib.request.Request(
                f"{base}/api/category",
                data=json.dumps({"layer": "style", "name": "策展海报", "id": "curated-poster"}).encode(),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(request, timeout=10) as response:
                created = json.loads(response.read())
            self.assertEqual(created["category"]["id"], "curated-poster")
            self.assertEqual(created["category"]["layer"], "style")
            self.assertTrue(created["category"].get("custom"))
            request = urllib.request.Request(
                f"{base}/api/category",
                data=json.dumps({"layer": "technique", "name": "策展海报", "id": "curated-poster"}).encode(),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(request, timeout=10) as response:
                scoped = json.loads(response.read())
            self.assertEqual(scoped["category"]["id"], "curated-poster")
            self.assertEqual(scoped["category"]["layer"], "technique")
            for layer in ("logic", "profile"):
                request = urllib.request.Request(
                    f"{base}/api/category",
                    data=json.dumps({"layer": layer, "name": f"{layer} custom", "id": f"{layer}-custom"}).encode(),
                    headers={"Content-Type": "application/json"},
                    method="POST",
                )
                with urllib.request.urlopen(request, timeout=10) as response:
                    extra = json.loads(response.read())
                self.assertEqual(extra["category"]["layer"], layer)
                self.assertTrue(extra["category"].get("custom"))
            request = urllib.request.Request(
                f"{base}/api/review",
                data=json.dumps(
                    {
                        "id": "modernism-grid", "status": "hold", "tags": ["grid"],
                        "category": "curated-poster", "notes": "check", "reviewedBy": "Reviewer",
                    }
                ).encode(),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(request, timeout=10) as response:
                reviewed = json.loads(response.read())
            with urllib.request.urlopen(f"{base}/api/export-feedback?scope=commented", timeout=10) as response:
                feedback = json.loads(response.read())
            self.assertTrue(feedback["ok"])
            self.assertIn("modernism-grid", feedback["markdown"])
            self.assertIn("check", feedback["markdown"])
            request = urllib.request.Request(
                f"{base}/api/batch-review",
                data=json.dumps({"ids": ["modernism-grid"], "status": "hold", "reviewedBy": "Reviewer"}).encode(),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(request, timeout=10) as response:
                batch = json.loads(response.read())
            self.assertEqual(batch["count"], 1)

            self.assertEqual(reviewed["review"]["status"], "hold")
            self.assertEqual(reviewed["review"]["category"], "curated-poster")
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    unittest.main()


class SkillV2StudioTests(unittest.TestCase):
    def test_export_feedback_markdown_and_scope(self) -> None:
        temp = tempfile.TemporaryDirectory()
        try:
            root = Path(temp.name)
            repo = root / "repo"
            (repo / "schemas").mkdir(parents=True)
            shutil.copy(REPO / "schemas" / "skill.schema.json", repo / "schemas" / "skill.schema.json")
            package = root / "workspace" / "research" / "demo" / "draft"
            package.mkdir(parents=True, exist_ok=True)
            (package / "manifest.yaml").write_text(dumps_flow_map({"id": "demo", "layer": "style", "name": "Demo", "version": "0.1.0", "status": "draft", "thesis": "t", "when": [], "when_not": [], "requires": [], "conflicts": [], "category": "other", "code": "S01", "code_label": "S01·Demo", "name_zh": "演示", "schema_version": 2}), encoding="utf-8")
            (package / "SKILL.md").write_text("# Demo\n\n## 决策提问\n\n" + "x" * 120, encoding="utf-8")
            (package / "review.json").write_text(json.dumps({"status": "approved", "notes": "重点意见", "reviewedBy": "Reviewer", "tags": [], "category": "other"}, ensure_ascii=False), encoding="utf-8")
            (package / "references.json").write_text("[]", encoding="utf-8")
            (package / "cards").mkdir()
            (package / "cards" / "a1.md").write_text("## A1\ncard content", encoding="utf-8")
            store = SkillStore(repo, root / "workspace")
            result = store.export_feedback("all")
            self.assertIn("S01·Demo", result["markdown"])
            self.assertIn("重点意见", result["markdown"])
            self.assertEqual(store.export_feedback("commented")["count"], 1)
            self.assertEqual(store.all()[0]["code"], "S01")
            detail = store.detail("demo")
            self.assertTrue(any(item["path"] == "cards/a1.md" for item in detail["subfiles"]))
            second = root / "workspace" / "research" / "demo2" / "draft"
            second.mkdir(parents=True)
            (second / "manifest.yaml").write_text(dumps_flow_map({"id": "demo2", "layer": "style", "name": "Demo 2", "version": "0.1.0", "status": "draft", "thesis": "t", "when": [], "when_not": [], "requires": [], "conflicts": [], "category": "other", "code": "S02", "code_label": "S02·Demo2", "name_zh": "演示2", "schema_version": 2}), encoding="utf-8")
            (second / "SKILL.md").write_text("# Demo 2\n\n## 决策提问\n\n" + "x" * 120, encoding="utf-8")
            (second / "review.json").write_text(json.dumps({"status": "pending", "tags": [], "category": "other"}), encoding="utf-8")
            (second / "references.json").write_text("[]", encoding="utf-8")
            store = SkillStore(repo, root / "workspace")
            self.assertEqual([item["code"] for item in store.all()[:2]], ["S01", "S02"])
        finally:
            temp.cleanup()
