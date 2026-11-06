"""Translation cache tests; no network or real provider required."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.translation import translate_package, translation_status
from skill_factory.yaml_lite import dumps_flow_map


class TranslationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.package = self.root / "draft"
        self.package.mkdir(parents=True)
        (self.package / "manifest.yaml").write_text(
            dumps_flow_map(
                {
                    "id": "fixture",
                    "layer": "style",
                    "category": "modernism",
                    "summary": "A quiet grid.",
                    "thesis": "Grid first.",
                    "tags": ["grid", "quiet"],
                }
            ),
            encoding="utf-8",
        )
        (self.package / "ai_review.json").write_text(
            json.dumps({"claims": [{"claim": "Use a grid."}]}, ensure_ascii=False),
            encoding="utf-8",
        )
        self.script = self.root / "fake_translate.py"
        self.script.write_text(
            "import json,sys\n"
            "_ = json.load(sys.stdin)\n"
            "sys.stdout.buffer.write(json.dumps({'summary':'安静的网格。','thesis':'网格优先。','claims':['使用网格。']}, ensure_ascii=False).encode('utf-8'))\n",
            encoding="utf-8",
        )

    def tearDown(self) -> None:
        self.temp.cleanup()

    def _env(self, command: str = "", key: str = "") -> dict[str, str]:
        return {
            "UDE_TRANSLATE_COMMAND": command,
            "UDE_LLM_COMMAND": "",
            "UDE_TRANSLATE_API_KEY": key,
            "UDE_LLM_API_KEY": "",
            "UDE_TRANSLATE_PROVIDER": "",
            "UDE_LLM_PROVIDER": "",
        }

    def test_translate_once_cache_and_invalidate(self) -> None:
        command = f'"{sys.executable}" "{self.script}"'
        with mock.patch.dict(os.environ, self._env(command=command), clear=False):
            first = translate_package(self.package)
            self.assertFalse(first["cached"])
            self.assertEqual(first["translation"]["provider"], "command")
            self.assertEqual(first["translation"]["zh"]["summary"], "安静的网格。")
            self.assertEqual(first["translation"]["zh"]["tagLabels"]["grid"], "网格")
            self.assertEqual(translation_status(self.package, first["translation"]), "fresh")

            second = translate_package(self.package)
            self.assertTrue(second["cached"])

            ai = json.loads((self.package / "ai_review.json").read_text(encoding="utf-8"))
            ai["claims"].append({"claim": "Keep margins."})
            (self.package / "ai_review.json").write_text(
                json.dumps(ai, ensure_ascii=False), encoding="utf-8"
            )
            self.assertEqual(translation_status(self.package, first["translation"]), "stale")

    def test_dictionary_fallback_without_provider(self) -> None:
        with mock.patch.dict(os.environ, self._env(), clear=False):
            result = translate_package(self.package)
            self.assertEqual(result["translation"]["provider"], "dictionary")
            self.assertEqual(result["translation"]["zh"]["summary"], "")
            self.assertEqual(result["translation"]["zh"]["tagLabels"]["grid"], "网格")
            self.assertIn("no translation provider", result["warning"])


if __name__ == "__main__":
    unittest.main()
