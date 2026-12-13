"""Small local checks. No history or external repositories required."""
from collections import Counter
from pathlib import Path
import shutil
import tempfile
import unittest

from fixtures import apply, isolated, plan, prepare
from run import control, oracle


class Replay(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="sash-replay-test-")
        self.addCleanup(folder.cleanup)
        base = Path(folder.name).resolve()
        self.root = base / "work tree"
        self.files = {".config/rules": b"OLD OLD\n", "src/a b": b"a\r\nOLD\r\n",
                      "src/文件": b"OLD\n", "skipped": b"unchanged"}
        self.terms = ("OLD", "NEW")
        prepare(self.root, self.files, isolated(base))

    def test_oracle(self):
        original, gaps, counts, verdicts = oracle(self.files, self.terms)
        self.assertEqual(original, Counter({(".config/rules", 1, 0): 2,
                                           ("src/a b", 2, 0): 1, ("src/文件", 1, 0): 1}))
        self.assertEqual((gaps, counts, verdicts), ([], [4, 0], ["failed", "failed"]))

    def test_rehearsals(self):
        for edit, verdicts in [
            ("all", ["passed", "passed"]),
            ("miss_one", ["failed", "passed"]),
            ("drop_one", ["unknown", "passed"]),
            ("drop_and_miss", ["failed", "passed"]),
            ("no_new", ["passed", "failed"]),
        ]:
            patch = plan(self.files, self.terms, edit)
            expected = oracle({**self.files, **patch}, self.terms)
            self.assertEqual(expected[3], verdicts)
            apply(self.root, patch)
            for tool in ("git", "rg"):
                if tool == "rg" and not shutil.which(tool):
                    continue
                with self.subTest(edit=edit, tool=tool):
                    self.assertEqual(control(self.root, tool, self.terms), expected)
            apply(self.root, self.files)


if __name__ == "__main__":
    unittest.main()
