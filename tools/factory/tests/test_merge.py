"""Post-publication merge: scan, draft, publish, supersede."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.merge import apply_merge, scan_library
from skill_factory.publish import publish
from skill_factory.review import save_review
from skill_factory.yaml_lite import dumps_flow_map

REPO = Path(__file__).resolve().parents[3]
THESIS = "A quiet twelve column editorial grid with monochrome typography and generous margins."
SKILL = (
    "# Shared grid\n\n"
    "Use a twelve-column grid, monochrome type and generous outer margins.\n"
    "Keep the headline separated from the caption by white space.\n"
    "The same logic can be applied to a different subject without copying its art.\n"
)


class MergeTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        (self.repo / "schemas").mkdir(parents=True)
        (self.repo / "knowledge" / "skills" / "styles").mkdir(parents=True)
        (self.repo / "schemas" / "skill.schema.json").write_bytes(
            (REPO / "schemas" / "skill.schema.json").read_bytes()
        )
        self.workspace = self.root / "workspace"

    def tearDown(self) -> None:
        self.temp.cleanup()

    def _publish(self, skill_id: str) -> None:
        package = self.root / f"draft-{skill_id}"
        package.mkdir()
        manifest = {
            "id": skill_id,
            "layer": "style",
            "category": "modernism",
            "name": f"Grid {skill_id}",
            "version": "1.0.0",
            "status": "draft",
            "thesis": THESIS,
            "summary": THESIS,
            "executable": False,
            "when": ["editorial", "grid"],
            "when_not": ["playful"],
            "requires": ["text"],
            "conflicts": [],
            "parameters": {},
            "checks": [],
            "references_file": "references.json",
            "tags": ["grid", "monochrome"],
        }
        references = [
            {
                "url": f"https://example.com/{skill_id}/{index}",
                "title": f"Reference {index}",
                "author": "A",
                "license": "CC0",
                "retrieved_at": "2026-10-20",
                "source_type": "primary",
                "confidence": "high",
                "measurements": {},
                "notes": "",
            }
            for index in range(3)
        ]
        (package / "tests").mkdir()
        (package / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        (package / "SKILL.md").write_text(SKILL, encoding="utf-8")
        (package / "references.json").write_text(json.dumps(references, indent=2), encoding="utf-8")
        (package / "tests" / "brief.json").write_text(
            json.dumps({"brief": "Apply the grid.", "expect": {}}), encoding="utf-8"
        )
        save_review(
            package,
            status="approved",
            tags=["grid"],
            category="modernism",
            notes="ok",
            reviewed_by="Reviewer",
        )
        result = publish(
            package,
            repo_root=self.repo,
            knowledge_root=self.repo / "knowledge",
            approved_by="Reviewer",
        )
        self.assertTrue(result["ok"], result)

    def test_scan_merge_and_supersede(self) -> None:
        self._publish("grid-one")
        self._publish("grid-two")
        report = scan_library(self.repo / "knowledge", threshold=0.5)
        self.assertEqual(report["total"], 1)
        group = report["groups"][0]
        self.assertEqual(group["layer"], "style")
        self.assertEqual(group["category"], "modernism")
        self.assertEqual(len(group["ids"]), 2)
        self.assertEqual(group["recommendation"], "merge")

        merged = apply_merge(
            self.repo / "knowledge",
            group,
            repo_root=self.repo,
            workspace=self.workspace,
            new_id="grid-merged",
            name="Merged grid",
            force=True,
        )
        self.assertTrue(merged["ok"], merged)
        draft = Path(merged["path"])
        self.assertTrue((draft / "merge.json").exists())
        self.assertIn("grid-one", (draft / "SKILL.md").read_text(encoding="utf-8"))

        save_review(
            draft,
            status="approved",
            tags=["grid"],
            category="modernism",
            notes="merged",
            reviewed_by="Reviewer",
        )
        result = publish(
            draft,
            repo_root=self.repo,
            knowledge_root=self.repo / "knowledge",
            approved_by="Reviewer",
        )
        self.assertTrue(result["ok"], result)
        self.assertEqual(sorted(result["superseded"]), ["grid-one", "grid-two"])
        index = json.loads((self.repo / "knowledge" / "index.json").read_text(encoding="utf-8"))
        statuses = {item["id"]: item["status"] for item in index["skills"]}
        self.assertEqual(statuses["grid-merged"], "published")
        self.assertEqual(statuses["grid-one"], "deprecated")
        self.assertEqual(statuses["grid-two"], "deprecated")


if __name__ == "__main__":
    unittest.main()
