import contextlib
import io
import tempfile
import unittest
from datetime import datetime
from pathlib import Path

import handoff


class HandoffTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.project = Path(temporary.name)
        self.folder = self.project / handoff.FOLDER

    def run_tool(self, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = handoff.main([*args, "--project", str(self.project)])
        self.assertEqual(code, 0)
        return out.getvalue().splitlines()

    def add(self, *names):
        self.folder.mkdir(parents=True, exist_ok=True)
        for name in names:
            (self.folder / name).write_text("x", encoding="utf-8")

    def names(self):
        return sorted(path.name for path in self.folder.iterdir())

    def test_path_creates_the_folder_and_a_name_prune_recognises(self):
        [line] = self.run_tool("path", "--model", "Claude Opus_5.5")
        path = Path(line)
        self.assertTrue(self.folder.is_dir())
        self.assertFalse(path.exists())
        self.assertTrue(path.name.startswith("claude-opus-5.5_"))
        path.write_text("x", encoding="utf-8")
        self.assertIsNotNone(handoff.written_at(path))

    def test_model_name_cannot_leave_the_folder(self):
        self.assertEqual(handoff.slug("../../etc/x"), "etc-x")
        self.assertEqual(handoff.slug("модель"), "unknown")

    def test_a_taken_name_moves_to_the_next_second(self):
        self.add("m_2026-01-01_23-59-59.md")
        path = handoff.new_path(self.folder, "m", datetime(2026, 1, 1, 23, 59, 59))
        self.assertEqual(path.name, "m_2026-01-02_00-00-00.md")

    def test_a_new_handoff_survives_pruning_when_older_ones_have_later_times(self):
        self.add("m_2999-01-01_10-00-00.md")
        [line] = self.run_tool("path", "--model", "m")
        Path(line).write_text("new", encoding="utf-8")
        self.run_tool("prune", "--keep", "1")
        self.assertEqual(self.names(), [Path(line).name])

    def test_prune_keeps_the_newest_five_by_time_not_by_model(self):
        self.add("zeta_2026-01-01_10-00-00.md", *(f"alpha_2026-01-0{day}_10-00-00.md" for day in range(2, 7)))
        deleted = self.run_tool("prune")
        self.assertEqual([Path(line).name for line in deleted], ["zeta_2026-01-01_10-00-00.md"])
        self.assertEqual(len(self.names()), 5)
        self.assertEqual(self.run_tool("prune"), [])

    def test_prune_ignores_other_files(self):
        other = ["README.md", "notes_2026-01-01.md", "m_2026-13-01_10-00-00.md", "m_2026-01-01_10-00-00.md.bak"]
        self.add(*other, "m_2026-01-01_10-00-00.md", "m_2026-01-02_10-00-00.md")
        (self.folder / "dir_2025-01-01_10-00-00.md").mkdir()
        self.run_tool("prune", "--keep", "1")
        self.assertEqual(self.names(), sorted([*other, "dir_2025-01-01_10-00-00.md", "m_2026-01-02_10-00-00.md"]))

    def test_prune_without_a_folder_does_nothing(self):
        self.assertEqual(self.run_tool("prune"), [])
        self.assertFalse(self.folder.exists())

    def test_keep_must_be_positive(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            handoff.main(["prune", "--keep", "0"])


if __name__ == "__main__":
    unittest.main()
