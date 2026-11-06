from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

FACTORY = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(FACTORY))

from skill_factory.dedupe import similarity, write_dedupe  # noqa: E402
from skill_factory.images import find_ffmpeg, measure_image_bytes  # noqa: E402
from skill_factory.pdf import extract_pdf_text  # noqa: E402
from skill_factory.yaml_lite import dumps_flow_map  # noqa: E402


def sample_pdf(text: str) -> bytes:
    stream = f"BT /F1 12 Tf 72 720 Td ({text}) Tj ET".encode("latin-1")
    return (
        b"%PDF-1.4\n"
        b"1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n"
        b"2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n"
        b"3 0 obj << /Type /Page /Parent 2 0 R /Contents 4 0 R >> endobj\n"
        b"4 0 obj << /Length " + str(len(stream)).encode() + b" >>\nstream\n"
        + stream
        + b"\nendstream\nendobj\n%%EOF\n"
    )


class MediaDedupeTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def tearDown(self) -> None:
        self.temp.cleanup()

    def test_stdlib_pdf_text(self) -> None:
        result = extract_pdf_text(sample_pdf("Hello PDF text"))
        self.assertTrue(result["ok"], result)
        self.assertIn("Hello PDF text", result["text"])

    def test_image_measurement_with_ffmpeg(self) -> None:
        ffmpeg = find_ffmpeg(self.root)
        if not ffmpeg:
            self.skipTest("ffmpeg not available")
        image = self.root / "red.png"
        completed = subprocess.run(
            [ffmpeg, "-y", "-v", "error", "-f", "lavfi", "-i", "color=c=red:s=64x48:d=1", "-frames:v", "1", str(image)],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
        )
        if completed.returncode != 0:
            self.skipTest("ffmpeg cannot generate PNG")
        result = measure_image_bytes(image.read_bytes(), ffmpeg=ffmpeg)
        self.assertEqual((result["width"], result["height"]), (64, 48))
        self.assertTrue(any(item["hex"].startswith("#F") or item["hex"].startswith("#E") for item in result["colors"]))
        self.assertGreater(result["saturation"], 0.5)

    def _package(self, name: str, summary: str, category: str = "modernism") -> Path:
        package = self.root / "workspace" / "research" / name / "draft"
        package.mkdir(parents=True)
        manifest = {
            "id": name,
            "layer": "style",
            "category": category,
            "name": name,
            "version": "0.1.0",
            "status": "draft",
            "thesis": summary,
            "summary": summary,
            "when": ["editorial"],
            "when_not": [],
            "requires": [],
            "conflicts": [],
            "parameters": {},
            "checks": [],
            "references_file": "references.json",
            "tags": ["grid", "editorial"],
        }
        (package / "manifest.yaml").write_text(dumps_flow_map(manifest), encoding="utf-8")
        return package

    def test_dedupe_similarity_and_report(self) -> None:
        first = self._package(
            "grid-one",
            "A quiet twelve column editorial grid with monochrome typography and generous margins.",
        )
        second = self._package(
            "grid-two",
            "A quiet twelve column editorial grid with monochrome typography and wide margins.",
        )
        self.assertGreater(similarity("editorial grid typography", "editorial grid typography"), 0.9)
        report = write_dedupe(
            second,
            repo_root=self.root / "repo",
            workspace=self.root / "workspace",
        )
        self.assertGreaterEqual(report["maxScore"], 0.5)
        self.assertEqual(report["matches"][0]["id"], "grid-one")
        self.assertTrue((second / "dedupe.json").exists())


if __name__ == "__main__":
    unittest.main()
