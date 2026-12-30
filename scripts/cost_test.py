"""Compares costs in a repository of its own, where nothing is built:  python3 -B scripts/cost_test.py"""

import contextlib
import importlib.util
import io
import os
import pathlib
import subprocess
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "cost.py"
NOBODY = {f"GIT_{who}_{what}": "a@b.c" for who in ("AUTHOR", "COMMITTER") for what in ("NAME", "EMAIL")}
DUMP = """# callgrind format
desc: Trigger: Client Request: nothing\ta list scrolls\t1000\t120
summary: 9000000

fn=(1) place
12 1200

totals: 1200
"""


class Costs(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name).resolve()
        self.environment = {**os.environ, **NOBODY, "GIT_CONFIG_GLOBAL": os.devnull}
        self.git("init", "--quiet", "--initial-branch=main")
        self.write("scripts/cost.py", SCRIPT.read_text())
        self.write(".gitignore", "target\n")
        for name in ("kept.rs", "changed.rs", "gone.rs", "crates/kept/lib.rs", "crates/gone/src/lib.rs"):
            self.write(name, "fn a() {}\n")
        self.git("add", "--all")
        self.git("commit", "--quiet", "--message", "feat: begin")
        spec = importlib.util.spec_from_file_location("cost", self.folder / "scripts/cost.py")
        self.cost = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.cost)

    def write(self, name, text):
        file = self.folder / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def git(self, *arguments):
        ran = subprocess.run(["git", *arguments], cwd=self.folder, env=self.environment, capture_output=True, text=True)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return ran.stdout.strip()

    def judge(self, *rows):
        base = self.git("rev-list", "--max-parents=0", "HEAD")
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            code = self.cost.judged([self.cost.Row(*row) for row in rows], base)
        return code, printed.getvalue()

    def test_a_screen_that_costs_more_than_the_limit_fails(self):
        code, printed = self.judge(("screen", "nothing", "a list scrolls", "1000", "1000", "1031"))
        self.assertEqual(code, 1)
        self.assertIn("| Aratu alone | a list scrolls | 1,000 | 1,000 | 1,031 | **+3.1%** |", printed)

    def test_what_a_build_moves_by_itself_passes(self):
        rows = [("screen", "nothing", name, "10", 1000, 1000 + by) for name, by in (("a", 26), ("b", -20))]
        self.assertEqual(self.judge(*rows)[0], 0)

    def test_many_screens_that_cost_a_little_more_fail_together(self):
        rows = [("screen", "nothing", f"screen {at}", "10", 1000, 1015) for at in range(20)]
        code, printed = self.judge(*rows)
        self.assertEqual(code, 1)
        self.assertIn("| Aratu alone | All screens, in the mean |  |  |  | **+1.5%** |", printed)

    def test_a_few_screens_are_judged_one_by_one(self):
        rows = [("screen", "nothing", f"screen {at}", "10", 1000, 1015) for at in range(19)]
        self.assertEqual(self.judge(*rows)[0], 0)

    def test_a_pull_request_is_told_only_what_costs_more(self):
        base = self.git("rev-parse", "HEAD")
        rows = [self.cost.Row("screen", "nothing", name, "10", 1000, now) for name, now in (("a list", 1_050), ("a map", 1_000))]
        dearer = self.cost.comment([row for row in rows if row.is_past], [], base)
        self.assertTrue(dearer.startswith(self.cost.MORE))
        self.assertIn("| Aratu alone | a list | 10 | 1,000 | 1,050 | **+5.0%** |", dearer)
        self.assertNotIn("a map", dearer)
        self.assertIn("a commit says why it has to", dearer)
        self.assertIn("say why: a list has links.", self.cost.comment(rows[:1], ["a list has links"], base))
        self.assertTrue(self.cost.comment([], [], base).startswith(self.cost.NO_MORE))

    def test_a_commit_may_say_why(self):
        dearer = ("app", "Android", "A small app", "", 3_900_000, 3_950_000)
        self.assertEqual(self.judge(dearer)[0], 1)
        self.git("commit", "--quiet", "--allow-empty", "--message", "feat: look\n\nCosts: a text looks for links")
        code, printed = self.judge(dearer)
        self.assertEqual(code, 0)
        self.assertIn("has a reason: a text looks for links.", printed)

    def test_a_list_that_knows_fewer_functions_than_it_did_fails(self):
        order = lambda now: self.judge(("order", "Android", "Its functions in order", "", 1_000, now))
        self.assertEqual([order(now)[0] for now in (1_200, 901, 899)], [0, 0, 1])
        self.assertIn("`scripts/order/find.py` makes it again", order(899)[1])

    def test_a_screen_that_is_new_has_nothing_to_be_compared_with(self):
        code, printed = self.judge(("screen", "surfaces", "a map moves", "10", "", "500"))
        self.assertEqual((code, "| 500 | new |" in printed), (0, True))

    def test_a_screen_that_seems_to_cost_more_is_counted_again(self):
        slow, steady = ("nothing", "a list scrolls", "10"), ("nothing", "a text", "10")
        counts = {
            "before": [{slow: 100.0, steady: 50.0}, {slow: 100.5}],
            "now": [{slow: 103.0, steady: 50.1}, {slow: 100.2}],
        }
        asked = []

        def counted(program, words):
            asked.append((program, words))
            return counts[program].pop(0)

        self.cost.counted = counted
        rows = self.cost.frames("before", "now", [])
        self.assertEqual([(row.what, row.before, row.now) for row in rows], [("a list scrolls", 100.0, 100.2), ("a text", 50.0, 50.1)])
        self.assertEqual(asked[2:], [("before", ["a list scrolls"]), ("now", ["a list scrolls"])])

    def test_the_total_of_a_dump_is_the_one_at_its_end(self):
        self.assertEqual(self.cost.told(DUMP), (("nothing", "a list scrolls", "1000"), 10.0))
        self.assertIsNone(self.cost.told("desc: Trigger: Program termination\ntotals: 7\n"))

    def test_what_is_built_is_what_is_here_and_the_rest_keeps_its_time(self):
        self.cost.PLACE.mkdir(parents=True)
        self.cost.go_back_to("HEAD")
        tree = self.cost.TREE
        for file in tree.glob("*.rs"):
            os.utime(file, (0, 0))
        self.write("changed.rs", "fn b() {}\n")
        self.write("new.rs", "fn c() {}\n")
        for name in ("gone.rs", "crates/gone/src/lib.rs"):
            (self.folder / name).unlink()
        self.cost.bring_what_is_here()
        self.assertEqual([crate.name for crate in (tree / "crates").iterdir()], ["kept"])
        self.assertEqual({file.name for file in tree.glob("*.rs")}, {"kept.rs", "changed.rs", "new.rs"})
        self.assertEqual((tree / "changed.rs").read_text(), "fn b() {}\n")
        self.assertGreater((tree / "changed.rs").stat().st_mtime, 0)
        self.assertEqual((tree / "kept.rs").stat().st_mtime, 0)
        self.cost.go_back_to("HEAD")
        self.assertEqual((tree / "changed.rs").read_text(), "fn a() {}\n")


if __name__ == "__main__":
    unittest.main()
