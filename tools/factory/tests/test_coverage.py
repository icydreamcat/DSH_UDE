from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "skill_coverage.py"


class CoverageGateTests(unittest.TestCase):
    def run_gate(self, workspace: Path, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--workspace", str(workspace), *args],
            capture_output=True,
            text=True,
        )

    def make_workspace(self, root: Path, pending: int = 0) -> None:
        ledger = root / "reference-analysis" / "source-coverage.json"
        ledger.parent.mkdir(parents=True)
        entries = [
            {"id": f"S{index}", "series": "X", "status": "pending" if index < pending else "imported"}
            for index in range(max(pending, 1))
        ]
        ledger.write_text(
            json.dumps({"schema": 1, "total": len(entries), "entries": entries}),
            encoding="utf-8",
        )
        (root / "research").mkdir()

    def test_pending_blocks_by_default(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            workspace = Path(temporary)
            self.make_workspace(workspace, pending=1)
            result = self.run_gate(workspace)
            self.assertEqual(result.returncode, 1)
            self.assertIn("pending", result.stdout)

    def test_allow_pending_reports_ok(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            workspace = Path(temporary)
            self.make_workspace(workspace, pending=1)
            result = self.run_gate(workspace, "--allow-pending", "--json")
            self.assertEqual(result.returncode, 0, result.stdout)
            payload = json.loads(result.stdout)
            self.assertTrue(payload["ok"])
            self.assertEqual(payload["sources"]["pending"], 1)

    def test_missing_canonical_variant_fails(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            workspace = Path(temporary)
            self.make_workspace(workspace)
            package = workspace / "research" / "demo" / "draft"
            package.mkdir(parents=True)
            (package / "manifest.yaml").write_text(
                'id: "demo"\ncanonical: true\n', encoding="utf-8"
            )
            (package / "variants.yaml").write_text(
                'canonical: "demo"\nvariants: [{"id": "v1", "recipe": "variants/v1.yaml"}]\naliases: ["v1"]\n',
                encoding="utf-8",
            )
            result = self.run_gate(workspace, "--allow-pending")
            self.assertEqual(result.returncode, 1)
            self.assertIn("missing variant recipe", result.stdout)


if __name__ == "__main__":
    unittest.main()
