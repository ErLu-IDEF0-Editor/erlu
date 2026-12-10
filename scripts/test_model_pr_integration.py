"""End-to-end Git / Python / real ErLu CLI contract tests."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
CLI = Path(os.environ.get("ERLU_CLI", ROOT / "target/debug/erlu")).resolve()
VALID = ROOT / "crates/erlu-core/tests/fixtures/validation/valid.idef0"
EXAMPLE = ROOT / "examples/order-fulfilment.idef0"


class RealModelReviewTest(unittest.TestCase):
    def setUp(self):
        self.assertTrue(CLI.is_file(), f"Build real CLI first: {CLI}")
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.repo = Path(tmp.name)
        self.env = os.environ.copy()
        for key in list(self.env):
            if key.startswith("GIT_") or key in ("GITHUB_STEP_SUMMARY", "DISPLAY", "WAYLAND_DISPLAY"):
                self.env.pop(key)
        self.env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        self.git("init", "-q")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "test@example.invalid")
        self.base = self.commit()

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo,
                                       env=self.env, text=True).strip()

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qm", "fixture", "--allow-empty")
        return self.git("rev-parse", "HEAD")

    def put(self, name, data=None):
        (self.repo / name).write_bytes(VALID.read_bytes() if data is None else data)

    def review(self, expected):
        head = self.commit()
        result = subprocess.run([sys.executable, str(ROOT / "scripts/model_pr_report.py"),
                                 str(CLI), self.base, head], cwd=self.repo,
                                env=self.env, capture_output=True, timeout=60)
        self.assertEqual(result.returncode, expected, (result.stdout, result.stderr))
        report = json.loads(result.stdout)
        self.assertEqual((report["base"], report["head"]), (self.base, head))
        return {e["file"]: e for e in report["files"]}

    def test_added(self):
        self.put("new.idef0")
        entry = self.review(0)["new.idef0"]
        self.assertEqual(entry["errors"], 0)
        self.assertEqual({d["diagram"] for d in entry["changed_diagrams"]}, {1, 6})
        self.assertTrue(all(d["change"] == "added" for d in entry["changed_diagrams"]))

    def test_modified(self):
        model = json.loads(EXAMPLE.read_bytes())
        block = model["diagrams"]["7"]["blocks"]["13"]
        block["title"] = "Before review"
        self.put("model.idef0", json.dumps(model).encode())
        self.base = self.commit()
        block["title"] = ""
        self.put("model.idef0", json.dumps(model).encode())
        entry = self.review(1)["model.idef0"]
        self.assertEqual([d["diagram"] for d in entry["changed_diagrams"]], [7])
        self.assertTrue(any(d["code"] == "block_name" and d["diagram"] == 7
                            and d["object"] == 13 and d["severity"] == "error"
                            for d in entry["diagnostics"]))

    def test_removed_invalid(self):
        model = json.loads(VALID.read_bytes())
        model["diagrams"]["1"]["blocks"]["2"]["title"] = ""
        self.put("old.idef0", json.dumps(model).encode())
        self.base = self.commit()
        (self.repo / "old.idef0").unlink()
        entry = self.review(0)["old.idef0"]
        self.assertEqual({d["diagram"] for d in entry["changed_diagrams"]}, {1, 6})
        self.assertTrue(all(d["change"] == "removed" for d in entry["changed_diagrams"]))
        self.assertNotIn("errors", entry)
        self.assertNotIn("diagnostics", entry)

    def test_rename(self):
        self.put("old.idef0")
        self.base = self.commit()
        self.git("mv", "old.idef0", "новая модель.idef0")
        entry = self.review(0)["новая модель.idef0"]
        self.assertEqual(entry["previous_file"], "old.idef0")
        self.assertEqual(entry["changed_diagrams"], [])

    def test_extension_boundary(self):
        for old, new, kind, key in [("a.txt", "a.idef0", "added", "a.idef0"),
                                    ("a.idef0", "a.txt", "removed", "a.idef0")]:
            with self.subTest(kind=kind):
                self.put(old)
                self.base = self.commit()
                self.git("mv", old, new)
                entry = self.review(0)[key]
                self.assertTrue(entry["changed_diagrams"])
                self.assertTrue(all(d["change"] == kind for d in entry["changed_diagrams"]))

    def test_corrupt_and_valid(self):
        self.put("bad.idef0", b"{")
        self.put("good.idef0")
        entries = self.review(2)
        self.assertEqual(set(entries), {"bad.idef0", "good.idef0"})
        self.assertIsInstance(entries["bad.idef0"]["error"]["code"], str)
        self.assertNotEqual(entries["bad.idef0"]["error"]["code"], "cli_failure")
        self.assertEqual(entries["good.idef0"]["errors"], 0)

    def test_no_models(self):
        self.put("notes.txt", b"notes")
        self.assertEqual(self.review(0), {})


if __name__ == "__main__":
    unittest.main()
