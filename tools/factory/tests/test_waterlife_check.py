from __future__ import annotations

import json
import sys
import tempfile
import unittest
from importlib.util import find_spec
from pathlib import Path
from unittest.mock import patch

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from waterlife_check import plate_summary, validate_brief  # noqa: E402

try:
    from PIL import Image, ImageDraw
except ImportError:  # pragma: no cover
    Image = ImageDraw = None  # type: ignore[assignment]


def brief() -> dict:
    return {
        "system": "water-life",
        "topic_density": {"tier": "balanced-dual", "rationale": "图与档并重"},
        "continuity": {
            "palette": "archive paper / ink / signal",
            "typography": "one display and one mono family",
            "light": "single upper-left key",
        },
        "anchor_stage": {"primary_anchors": ["a0"]},
        "subjects": [
            {
                "subject_id": "a0",
                "wave": 1,
                "intent": "anchor",
                "material_mode": "backdrop",
                "value_zone": "light",
                "depth_layer": {"z_plane": 0.0},
                "visual_direction": "wide paper field",
                "handoff_interface": {"kind": "field"},
                "open_to_block": "region",
            },
            {
                "subject_id": "a1",
                "wave": 2,
                "intent": "claim",
                "material_mode": "graphic-mass",
                "value_zone": "accent",
                "depth_layer": {"z_plane": 0.2},
                "visual_direction": "camera position: 35mm, 1/2 stop under",
                "handoff_interface": {"kind": "text"},
                "open_to_block": "region",
                "relative_to": "a0",
                "content_refs": ["copy.headline_zh"],
                "approx_placement": {"band": [0.08, 0.2, 0.5, 0.4]},
            },
        ],
    }


class WaterLifeValidateTests(unittest.TestCase):
    @patch.dict(sys.modules, {"yaml": None})
    def test_valid_brief_and_copy(self) -> None:
        self._assert_valid_brief_and_copy("stdlib-top-level-keys")

    @unittest.skipUnless(find_spec("yaml") is not None, "PyYAML unavailable")
    def test_valid_brief_and_copy_with_pyyaml(self) -> None:
        self._assert_valid_brief_and_copy("yaml.safe_load")

    def _assert_valid_brief_and_copy(self, expected_mode: str) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            brief_path = root / "brief.json"
            copy_path = root / "copy.yaml"
            brief_path.write_text(json.dumps(brief(), ensure_ascii=False), encoding="utf-8")
            copy_path.write_text("headline_zh: 测试\nsubsystems:\n  - code: A\n", encoding="utf-8")
            result = validate_brief(brief_path, copy_path)
            self.assertTrue(result["ok"], result)
            self.assertEqual(result["copy_check"]["mode"], expected_mode)
            self.assertEqual(result["copy_check"]["missing"], [])

    def test_forbidden_technique_and_steps(self) -> None:
        data = brief()
        data["subjects"][1]["skill_ids"] = ["T04"]
        data["subjects"][1]["handoff_interface"]["steps"] = [{"tool": "layer_add"}]
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            joined = "\n".join(result["errors"])
            self.assertIn("skill_ids", joined)
            self.assertIn("executable", joined)

    def test_anchor_must_be_wave_one(self) -> None:
        data = brief()
        data["anchor_stage"]["primary_anchors"] = ["a1"]
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("wave == 1" in error for error in result["errors"]))

    def test_dangling_copy_ref(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            brief_path = root / "brief.json"
            copy_path = root / "copy.yaml"
            brief_path.write_text(json.dumps(brief()), encoding="utf-8")
            copy_path.write_text("deck_zh: 其它\n", encoding="utf-8")
            result = validate_brief(brief_path, copy_path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("dangling" in error for error in result["errors"]))

    def test_absolute_band_is_rejected(self) -> None:
        data = brief()
        data["subjects"][1]["approx_placement"]["band"] = [0, 0, 1920, 1080]
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("normalized" in error for error in result["errors"]))

    def test_mountain_omitted_is_backwards_compatible(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(brief(), ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertTrue(result["ok"], result)
            self.assertEqual(
                result["mountain_check"],
                {"provided": False, "path_length": 0, "subjects": []},
            )

    def test_mountain_valid_string_path(self) -> None:
        data = brief()
        data["mountain"] = {"expected_path": ["a0", "a1"]}
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertTrue(result["ok"], result)
            self.assertEqual(
                result["mountain_check"],
                {"provided": True, "path_length": 2, "subjects": ["a0", "a1"]},
            )

    def test_mountain_valid_structured_stops_and_transitions(self) -> None:
        data = brief()
        data["mountain"] = {
            "expected_path": [
                {"subject_id": "a0", "order": 1, "weight_band": "primary", "note": "entry"},
                {"subject_id": "a1", "order": 2, "weight_band": "secondary"},
            ],
            "expected_transitions": [["a0", "a1"], {"from": "a1", "to": "a0"}],
        }
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertTrue(result["ok"], result)
            self.assertEqual(
                result["mountain_check"],
                {"provided": True, "path_length": 2, "subjects": ["a0", "a1"]},
            )

    def test_mountain_unknown_subject_rejected(self) -> None:
        data = brief()
        data["mountain"] = {"expected_path": ["a0", "missing"]}
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("unknown subject_id" in error for error in result["errors"]))

    def test_mountain_duplicate_subject_rejected(self) -> None:
        data = brief()
        data["mountain"] = {"expected_path": ["a0", "a0"]}
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("duplicates subject_id" in error for error in result["errors"]))

    def test_mountain_non_ascending_order_rejected(self) -> None:
        data = brief()
        data["mountain"] = {
            "expected_path": [
                {"subject_id": "a0", "order": 2},
                {"subject_id": "a1", "order": 2},
            ]
        }
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("strictly ascending" in error for error in result["errors"]))

    def test_mountain_invalid_weight_band_rejected(self) -> None:
        data = brief()
        data["mountain"] = {
            "expected_path": [
                {"subject_id": "a0", "order": 1, "weight_band": "huge"},
            ]
        }
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            self.assertTrue(any("weight_band" in error for error in result["errors"]))

    def test_mountain_invalid_transitions_rejected(self) -> None:
        data = brief()
        data["mountain"] = {
            "expected_path": ["a0", "a1"],
            "expected_transitions": [["a0", "ghost"], {"from": "a1", "to": "a1"}],
        }
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "brief.json"
            path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
            result = validate_brief(path)
            self.assertFalse(result["ok"])
            joined = "\n".join(result["errors"])
            self.assertIn("unknown to subject_id", joined)
            self.assertIn("self-loop", joined)


@unittest.skipIf(Image is None, "Pillow unavailable")
class WaterLifePlateTests(unittest.TestCase):
    def test_plate_summary_and_sidecars(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            image = Image.new("RGB", (320, 180), (239, 236, 228))
            draw = ImageDraw.Draw(image)
            draw.rectangle([32, 45, 160, 135], fill=(28, 32, 38))
            draw.rectangle([200, 60, 290, 100], fill=(217, 75, 32))
            image_path = root / "plate.png"
            image.save(image_path)
            brief_path = root / "brief.json"
            brief_path.write_text(json.dumps(brief()), encoding="utf-8")
            summary = plate_summary(
                image_path,
                root / "summary.json",
                bg="#EFECE4",
                notan_out=root / "notan.png",
                brief_path=brief_path,
                massing_out=root / "massing.png",
            )
            self.assertEqual((summary["width"], summary["height"]), (320, 180))
            self.assertGreater(summary["non_bg_coverage"], 0)
            self.assertIsNotNone(summary["non_bg_bbox_norm"])
            self.assertGreaterEqual(summary["non_bg_bbox_norm"][0], 0.0)
            self.assertLessEqual(summary["non_bg_bbox_norm"][2], 1.0)
            self.assertEqual(len(summary["luminance_grid_3x3"]), 3)
            self.assertTrue((root / "summary.json").exists())
            self.assertTrue((root / "notan.png").exists())
            self.assertTrue((root / "massing.png").exists())
            self.assertEqual(summary["massing"]["skipped"], ["a0"])
            with Image.open(root / "notan.png") as notan:
                self.assertEqual(notan.width, 480)
            with Image.open(root / "massing.png") as massing:
                self.assertEqual((massing.width, massing.height), (960, 270))

    def test_all_background_gives_null_bbox(self) -> None:
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            image = Image.new("RGB", (80, 60), (239, 236, 228))
            path = root / "plate.png"
            image.save(path)
            summary = plate_summary(path, root / "summary.json")
            self.assertIsNone(summary["non_bg_bbox_norm"])
            self.assertEqual(summary["non_bg_coverage"], 0.0)


if __name__ == "__main__":
    unittest.main()
