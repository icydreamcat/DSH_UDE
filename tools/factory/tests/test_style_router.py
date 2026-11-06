from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.router import resolve  # noqa: E402
from skill_factory.yaml_lite import dumps_flow_map  # noqa: E402


def package(root: Path, slug: str, data: dict) -> None:
    target = root / "research" / slug / "draft"
    target.mkdir(parents=True)
    (target / "manifest.yaml").write_text(dumps_flow_map(data), encoding="utf-8")


class StyleRouterTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.workspace = Path(self.temp.name)
        package(self.workspace, "modernism", {
            "id": "modernism", "layer": "style", "category": "modernism",
            "name": "Modernism", "summary": "base",
            "style_contract": {
                "invariants": ["structure before ornament"],
                "optional_modules": ["photographic evidence"],
                "routes": [
                    {"need": "structure", "skill": "grid-system", "range": "8-12 columns"},
                    {"need": "type", "skill": "typography-and-scale", "range": "3-5 levels"},
                ],
                "gates": ["one primary style"],
                "module_routes": ["M01"],
            },
        })
        package(self.workspace, "minimalism", {
            "id": "minimalism", "layer": "style", "category": "minimalism",
            "name": "Minimalism", "summary": "secondary",
            "style_contract": {
                "invariants": ["reduce"],
                "routes": [{"need": "structure", "skill": "grid-system", "range": "4-6 columns"}],
                "module_routes": ["M01"],
            },
        })
        package(self.workspace, "alignment", {
            "id": "alignment", "layer": "technique", "category": "alignment",
            "name": "Alignment", "summary": "one spine",
        })
        package(self.workspace, "presentation", {
            "id": "presentation", "layer": "profile", "category": "presentation",
            "name": "Presentation", "summary": "stage",
            "checks": ["one claim per slide"],
        })
        package(self.workspace, "kinetic-typography", {
            "id": "kinetic-typography", "layer": "technique", "category": "typography",
            "name": "Kinetic typography", "summary": "type motion",
        })
        (self.workspace / "research" / "_style_modules.json").write_text(
            json.dumps({"schema": 1, "modules": [{
                "code": "M01", "id": "layout.alignment", "function": "layout",
                "operation": "one alignment spine", "technique": ["alignment"],
                "gates": ["one spine"],
            }]}), encoding="utf-8"
        )
        self.decision = {
            "styles": [
                {"id": "modernism", "weight": 0.7, "role": "primary"},
                {"id": "minimalism", "weight": 0.2, "role": "secondary"},
            ],
            "profile": "presentation",
            "techniques": ["kinetic-typography"],
            "deviations": [{"axis": "motion", "direction": "up", "reason": "temporal"}],
            "confidence": 0.8,
        }

    def tearDown(self) -> None:
        self.temp.cleanup()

    def test_resolves_primary_and_route_conflict(self) -> None:
        result = resolve(self.decision, self.workspace)
        self.assertTrue(result["ok"], result)
        framework = result["framework"]
        self.assertEqual(framework["primary"], "modernism")
        self.assertEqual(framework["styles"][0]["role"], "primary")
        self.assertEqual(framework["invariants"], ["structure before ornament"])
        self.assertEqual(framework["profile"]["id"], "presentation")
        self.assertEqual(framework["techniques"][0]["id"], "kinetic-typography")
        self.assertEqual(len(framework["routes"]), 2)
        self.assertTrue(framework["conflicts"])
        self.assertEqual(framework["routes"][0]["range"], "8-12 columns")

    def test_resolves_style_modules(self) -> None:
        result = resolve(self.decision, self.workspace)
        self.assertTrue(result["ok"], result)
        framework = result["framework"]
        self.assertEqual(framework["modules"][0]["code"], "M01")
        self.assertEqual(framework["modules"][0]["technique"], "alignment")
        self.assertTrue(any(item.get("via") == "M01" for item in framework["techniques"]))

    def test_unknown_style_is_error(self) -> None:
        bad = json.loads(json.dumps(self.decision))
        bad["styles"][0]["id"] = "does-not-exist"
        result = resolve(bad, self.workspace)
        self.assertFalse(result["ok"])
        self.assertIn("unknown style id", result["errors"][0])

    def test_two_primaries_are_rejected(self) -> None:
        bad = json.loads(json.dumps(self.decision))
        bad["styles"] = [
            {"id": "modernism", "weight": 0.5},
            {"id": "minimalism", "weight": 0.5},
        ]
        result = resolve(bad, self.workspace)
        self.assertFalse(result["ok"])
        self.assertIn("exactly one style", result["errors"][0])

    def test_unknown_profile_is_error(self) -> None:
        bad = json.loads(json.dumps(self.decision))
        bad["profile"] = "nope"
        result = resolve(bad, self.workspace)
        self.assertFalse(result["ok"])
        self.assertIn("unknown profile", result["errors"][0])


if __name__ == "__main__":
    unittest.main()
