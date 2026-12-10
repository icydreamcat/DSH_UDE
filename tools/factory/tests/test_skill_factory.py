from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.ai import screen_sources  # noqa: E402
from skill_factory.categories import DEFAULT_CATEGORIES  # noqa: E402
from skill_factory.distill import distill  # noqa: E402
from skill_factory.publish import publish  # noqa: E402
from skill_factory.runner import find_binary, run_recipe  # noqa: E402
from skill_factory.validate import validate_package  # noqa: E402
from skill_factory.yaml_lite import dumps_flow_map, loads_flow_map  # noqa: E402

REPO = Path(__file__).resolve().parents[3]


def fixture_document() -> dict:
    return {
        "schema_version": 3,
        "meta": {},
        "composition": {
            "id": "comp-1",
            "name": "Fixture",
            "canvas": {"width": 800, "height": 600, "background": "#F5F0E6"},
            "duration": {"frames": 1, "fps": "30/1"},
            "layers": [
                {
                    "id": "bar", "name": "bar", "visible": True, "kind": "rect",
                    "x": 80, "y": 120, "w": 640, "h": 180, "fill": "#1E2A32",
                    "opacity": 1, "blend": "normal",
                    "transform": {"scale_x": 1, "scale_y": 1, "rotation": 0, "anchor_x": 0.5, "anchor_y": 0.5},
                    "timing": {"start_frame": 0, "end_frame": None},
                    "text": None, "image": None, "video": None, "mask": None,
                    "effects": [], "keyframes": {}, "children": [], "precomp_id": None,
                },
                {
                    "id": "title", "name": "title", "visible": True, "kind": "text",
                    "x": 80, "y": 340, "w": 640, "h": 80, "fill": None,
                    "opacity": 1, "blend": "normal",
                    "transform": {"scale_x": 1, "scale_y": 1, "rotation": 0, "anchor_x": 0.5, "anchor_y": 0.5},
                    "timing": {"start_frame": 0, "end_frame": None},
                    "text": {"text": "A quiet system", "size": 48, "font": "Arial", "weight": 600, "color": "#1E2A32", "align": "left", "line_height": 1.2},
                    "image": None, "video": None, "mask": None,
                    "effects": [], "keyframes": {}, "children": [], "precomp_id": None,
                },
            ],
            "filters": [{"id": "filter-1", "filter": {"type": "filmGrain", "intensity": 0.1, "amount": 0.4, "seed": 3}, "scope": None}],
            "filter_keyframes": {},
            "audio_tracks": [],
        },
        "precomps": {},
        "assets": [],
        "extensions": {},
    }


class SkillFactoryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.design = self.root / "design.json"
        self.design.write_text(json.dumps(fixture_document()), encoding="utf-8")
        self.draft = self.root / "research" / "fixture" / "draft"

    def tearDown(self) -> None:
        self.temp.cleanup()

    def distill(self, **overrides) -> dict:
        values = {
            "repo_root": REPO,
            "out_dir": self.draft,
            "design_path": self.design,
            "skill_id": "fixture-tech",
            "name": "Fixture technique",
            "layer": "technique",
            "brief_path": None,
            "force": True,
        }
        values.update(overrides)
        return distill(**values)

    def test_distill_writes_a_valid_package(self) -> None:
        result = self.distill()
        self.assertTrue(result["ok"], result)
        self.assertEqual(result["errors"], [])
        for name in (
            "manifest.yaml", "recipe.yaml", "SKILL.md", "references.json",
            "analysis.json", "claims.jsonl", "sources.jsonl", "review.md", "tests/brief.json",
        ):
            self.assertTrue((self.draft / name).exists(), name)
        report = validate_package(self.draft, repo_root=REPO)
        self.assertTrue(report["ok"], report)
        manifest = loads_flow_map((self.draft / "manifest.yaml").read_text(encoding="utf-8"))
        self.assertEqual(manifest["layer"], "technique")
        self.assertIn("#1E2A32", manifest["parameters"]["palette"]["primary"])
        recipe = loads_flow_map((self.draft / "recipe.yaml").read_text(encoding="utf-8"))
        self.assertEqual(recipe["steps"][0]["tool"], "doc_create")
        self.assertIn("filter_add", [step["tool"] for step in recipe["steps"]])

    def test_style_evidence_is_a_warning_until_publish(self) -> None:
        result = self.distill(layer="style", skill_id="fixture-style", urls=["https://example.com/one"])
        self.assertTrue(result["ok"], result)
        self.assertTrue(any("3 independent URL" in warning for warning in result["warnings"]))
        report = validate_package(self.draft, repo_root=REPO, for_publish=True)
        self.assertFalse(report["ok"])

    def test_trace_becomes_a_recipe(self) -> None:
        trace = self.root / "trace.jsonl"
        records = [
            {"tool": "doc_create", "arguments": {"width": 400, "height": 300}},
            {"tool": "layer_add", "arguments": {"id": "a", "x": 10, "y": 10, "w": 100, "h": 50, "fill": "#000000"}},
            {"tool": "render_preview", "arguments": {"path": "cache/out.png"}},
        ]
        trace.write_text("\n".join(json.dumps(item) for item in records), encoding="utf-8")
        result = self.distill(design_path=None, trace_path=trace, skill_id="trace-tech")
        self.assertTrue(result["ok"], result)
        recipe = loads_flow_map((self.draft / "recipe.yaml").read_text(encoding="utf-8"))
        self.assertEqual([step["tool"] for step in recipe["steps"]], ["doc_create", "layer_add", "render_preview"])

    def test_publish_needs_human_and_updates_index(self) -> None:
        self.distill()
        with self.assertRaises(ValueError):
            publish(self.draft, repo_root=REPO, knowledge_root=self.root / "knowledge", approved_by="")
        result = publish(
            self.draft,
            repo_root=REPO,
            knowledge_root=self.root / "knowledge",
            approved_by="Reviewer",
        )
        self.assertTrue(result["ok"], result)
        target = self.root / "knowledge" / "skills" / "techniques" / "fixture-tech"
        self.assertTrue((target / "manifest.yaml").exists())
        index = json.loads((self.root / "knowledge" / "index.json").read_text(encoding="utf-8"))
        self.assertEqual(index["skills"][0]["id"], "fixture-tech")

    def test_recipe_runs_against_real_engine(self) -> None:
        if find_binary(REPO) is None:
            self.skipTest("no ude binary; build engine or set UDE_BIN")
        result = self.distill()
        self.assertTrue(result["ok"], result)
        run = run_recipe(self.draft, repo_root=REPO)
        self.assertTrue(run["ok"], run)
        self.assertGreater(run["render"]["bytes"], 0)
        self.assertEqual(run["render"]["report"]["filter_count"], 1)

    def test_validate_rejects_unknown_engine_tool(self) -> None:
        self.distill()
        recipe = loads_flow_map((self.draft / "recipe.yaml").read_text(encoding="utf-8"))
        recipe["steps"][0]["tool"] = "not_a_tool"
        (self.draft / "recipe.yaml").write_text(dumps_flow_map(recipe), encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO)
        self.assertFalse(report["ok"])
        self.assertTrue(any("unknown engine tool" in error for error in report["errors"]))

    def test_command_provider_screen(self) -> None:
        script = self.root / "fake_ai.py"
        script.write_text(
            "import json,sys\n"
            "_ = json.load(sys.stdin)\n"
            "print(json.dumps({'summary':'A grid-led editorial system.',"
            "'thesis':'Quiet grid, strong type.','tags':['grid','editorial'],"
            "'category':'editorial','categoryConfidence':0.9,'qualityScore':0.8,"
            "'recommendedAction':'accept','when':['editorial'],"
            "'whenNot':['playful campaigns'],'claims':[{'claim':'Use a 12 column grid',"
            "'evidence':'https://example.com/a','confidence':'high'}],"
            "'risks':[],'requires':['text'],'duplicateOf':'','notes':''}))\n",
            encoding="utf-8",
        )
        result = screen_sources(
            [{"status": "ok", "url": "https://example.com/a", "title": "A", "text": "grid " * 200}],
            brief="editorial",
            name="Fixture",
            categories=DEFAULT_CATEGORIES,
            config={"provider": "command", "command": [sys.executable, str(script)]},
        )
        self.assertEqual(result["provider"], "command")
        self.assertEqual(result["category"], "editorial")
        self.assertIn("grid", result["tags"])
        self.assertEqual(result["recommendedAction"], "accept")

    def test_flow_yaml_roundtrip(self) -> None:
        data = {"id": "x", "when": ["a", "b"], "parameters": {"palette": {"primary": "#000000"}}, "version": 1}
        self.assertEqual(loads_flow_map(dumps_flow_map(data)), data)


if __name__ == "__main__":
    unittest.main()

class SkillV2Tests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.design = self.root / "design.json"
        self.design.write_text(json.dumps(fixture_document()), encoding="utf-8")
        self.draft = self.root / "research" / "v2" / "draft"

    def tearDown(self) -> None:
        self.temp.cleanup()

    def make(self, **overrides) -> dict:
        values = dict(repo_root=REPO, out_dir=self.draft, design_path=self.design,
                      skill_id="v2-skill", name="V2 skill", layer="technique", brief_path=None, force=True)
        values.update(overrides)
        return distill(**values)

    def test_v2_sections_and_stats(self) -> None:
        self.make()
        manifest = loads_flow_map((self.draft / "manifest.yaml").read_text(encoding="utf-8"))
        manifest["schema_version"] = 2
        (self.draft / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO)
        self.assertFalse(report["ok"])
        body = "# V2\n\n" + "\n\n".join(f"## {heading}\n\n内容 " + "x" * 40 for heading in ["决策提问", "核心判断与原理", "技法与相对比例配方", "反偷懒黑名单", "视觉自检清单"])
        (self.draft / "SKILL.md").write_text(body, encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO)
        self.assertTrue(report["ok"], report)
        self.assertTrue(report["stats"]["v2Sections"]["complete"])

    def test_curated_v2_style_warns_not_fails(self) -> None:
        self.make(layer="style", skill_id="curated-style", urls=["https://example.com/one"])
        manifest = loads_flow_map((self.draft / "manifest.yaml").read_text(encoding="utf-8"))
        manifest["source"] = {"kind": "curated-v2"}
        (self.draft / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO, for_publish=True)
        self.assertTrue(report["ok"], report)
        self.assertTrue(any("curated-v2" in warning for warning in report["warnings"]))

    def test_recipe_parameter_validation(self) -> None:
        self.make()
        recipe = loads_flow_map((self.draft / "recipe.yaml").read_text(encoding="utf-8"))
        recipe.setdefault("steps", []).append({"tool": "image_add", "params": {"path": "x.png"}})
        (self.draft / "recipe.yaml").write_text(dumps_flow_map(recipe), encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO)
        self.assertFalse(report["ok"])
        self.assertTrue(any("src" in error and "path" in error for error in report["errors"]))
        recipe["steps"][-1] = {"tool": "image_add", "params": {"src": "x.png"}}
        recipe["steps"].append({"tool": "layer_add", "params": {"x": 0, "y": 0, "w": 1, "h": 1, "fill": "#fff", "blend": "Plus"}})
        (self.draft / "recipe.yaml").write_text(dumps_flow_map(recipe), encoding="utf-8")
        report = validate_package(self.draft, repo_root=REPO)
        self.assertTrue(any("invalid blend" in error for error in report["errors"]))

    def test_specialty_publish_target(self) -> None:
        self.make(skill_id="v2-specialty")
        manifest = loads_flow_map((self.draft / "manifest.yaml").read_text(encoding="utf-8"))
        manifest["layer"] = "specialty"
        (self.draft / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        result = publish(self.draft, repo_root=REPO, knowledge_root=self.root / "knowledge", approved_by="Reviewer")
        self.assertTrue(result["ok"], result)
        self.assertTrue((self.root / "knowledge" / "specialties" / "v2-specialty" / "manifest.yaml").exists())
        index = json.loads((self.root / "knowledge" / "index.json").read_text(encoding="utf-8"))
        self.assertEqual(index["skills"][0]["path"], "specialties/v2-specialty")
