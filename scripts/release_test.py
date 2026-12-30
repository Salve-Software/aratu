"""Makes versions in a repository of its own, to see which ones they are:  python3 -B scripts/release_test.py"""

import io
import json
import os
import pathlib
import subprocess
import sys
import tarfile
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "release.py"
INSTALL = SCRIPT.with_name("install.sh")
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"]
API = "# The public API\n\n## elements: What a screen is made of\n\n- `.gap(gap: ~f32)`: The room between two.\n"
NOBODY = {f"GIT_{who}_{what}": "a@b.c" for who in ("AUTHOR", "COMMITTER") for what in ("NAME", "EMAIL")}


class Versions(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        self.environment = {**os.environ, **NOBODY, "GIT_CONFIG_GLOBAL": os.devnull}
        self.git("init", "--quiet", "--initial-branch=main")
        self.write("Cargo.toml", '[workspace.package]\nversion = "0.0.0-dev"\n\n[workspace.dependencies]\nserde = { version = "1" }\n')
        self.write("Cargo.lock", '[[package]]\nname = "aratu"\nversion = "0.0.0-dev"\n\n[[package]]\nname = "aratu-ui"\nversion = "0.0.0-dev"\n')
        self.write("docs/API.md", API)

    def write(self, name, text):
        file = self.folder / name
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def git(self, *arguments):
        ran = subprocess.run(["git", *arguments], cwd=self.folder, env=self.environment, capture_output=True, text=True)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return ran.stdout.strip()

    def commit(self, *messages):
        for message in messages:
            self.git("add", "--all")
            self.git("commit", "--quiet", "--allow-empty", "--message", message)

    def ask(self, *arguments):
        return subprocess.run([sys.executable, "-B", SCRIPT, *arguments], cwd=self.folder, env=self.environment, capture_output=True, text=True)

    def next(self, *arguments):
        asked = self.ask("next", *arguments)
        self.assertEqual(asked.returncode, 0, asked.stderr)
        return asked.stdout.strip()

    def make(self, version):
        """Does as the CI: the number goes into a commit that only the tag has."""
        branch = self.git("branch", "--show-current")
        self.assertEqual(self.ask("set", version).returncode, 0)
        self.git("commit", "--quiet", "--all", "--message", f"release: {version}")
        self.git("tag", "--annotate", f"v{version}", "--message", version)
        self.git("switch", "--quiet", "--force-create", branch, "HEAD^")

    def release(self, *arguments):
        version = self.next(*arguments)
        self.assertTrue(version, "there is nothing to release")
        self.make(version)
        return version

    def test_the_number_that_goes_up_is_the_one_that_an_app_has_to_see(self):
        self.commit("feat: draw a box")
        self.assertEqual(self.release(), "0.1.0")
        self.commit("docs: tell of boxes", "refactor(ui): split a file", "test: draw two")
        self.assertEqual(self.next(), "")
        for message, version in [
            ("fix(ui): draw it once", "0.1.1"),
            ("feat: draw a circle", "0.1.2"),
            ("feat(ui)!: name the sides", "0.2.0"),
            ("perf: draw it faster", "0.2.1"),
            ("refactor: one way\n\nBREAKING CHANGE: `box` is `square` now.", "0.3.0"),
        ]:
            self.commit(message)
            self.assertEqual(self.release(), version)

    def test_1_0_never_comes_by_itself(self):
        self.commit("feat!: draw a box\n\nBREAKING CHANGE: all of it.")
        self.assertEqual((self.next(), self.next("--beta")), ("0.1.0", "0.1.0-beta.1"))
        for number in range(1, 12):
            self.assertEqual(self.release(), f"0.{number}.0")
            self.commit("feat(ui)!: another way", "fix!: and another")

    def test_from_1_0_on_the_three_numbers_are_those_of_semver(self):
        self.commit("feat: draw a box")
        self.make("1.0.0")
        for message, version in [("fix: one", "1.0.1"), ("feat: two", "1.1.0"), ("fix!: three", "2.0.0")]:
            self.commit(message)
            self.assertEqual(self.release(), version)

    def test_a_beta_is_of_the_version_that_comes_next(self):
        self.commit("feat: draw a box")
        self.assertEqual(self.release("--beta"), "0.1.0-beta.1")
        self.assertEqual(self.release(), "0.1.0")
        self.git("switch", "--quiet", "--create", "develop")
        for message, version in [
            ("feat: a circle", "0.1.1-beta.1"),
            ("fix: a circle", "0.1.1-beta.2"),
            ("feat!: a ring", "0.2.0-beta.1"),
            ("fix: a ring", "0.2.0-beta.2"),
        ]:
            self.commit(message)
            self.assertEqual(self.release("--beta"), version)
        self.commit("docs: a ring")
        self.assertEqual(self.next("--beta"), "", "nothing is new for apps")

        self.git("switch", "--quiet", "main")
        self.git("merge", "--quiet", "--no-ff", "--message", "Merge develop", "develop")
        self.assertEqual(self.release(), "0.2.0")
        self.assertEqual(self.next(), "")
        self.git("switch", "--quiet", "develop")
        self.assertEqual(self.next("--beta"), "", "all of it is in 0.2.0")
        self.commit("feat: a star")
        self.assertEqual(self.release("--beta"), "0.2.1-beta.1", "without main merged back")

    def test_a_beta_has_all_that_the_last_version_has(self):
        self.commit("feat: draw a box")
        self.release()
        self.git("switch", "--quiet", "--create", "develop")
        self.commit("feat: a circle")
        self.git("switch", "--quiet", "main")
        self.commit("fix: a box that is empty")
        self.assertEqual(self.release(), "0.1.1")
        self.git("switch", "--quiet", "develop")
        refused = self.ask("next", "--beta")
        self.assertIn("fix: a box that is empty", refused.stderr)
        self.assertNotEqual(refused.returncode, 0)
        self.git("merge", "--quiet", "--message", "Merge main", "main")
        self.assertEqual(self.next("--beta"), "0.1.2-beta.1")

    def test_a_branch_has_the_name_of_what_is_in_it(self):
        self.commit("feat: draw a box")
        self.release()
        self.assertIn("no version to bring out", self.ask("branch").stderr)
        self.commit("fix: draw it once")
        self.assertEqual(self.ask("branch").stdout.strip(), "release/v0.1.1")
        self.assertEqual(self.ask("branch", "release/v0.1.1").returncode, 0)
        self.commit("feat!: name the box")
        asked = self.ask("branch", "release/v0.1.1")
        self.assertEqual((asked.returncode, "a branch release/v0.2.0" in asked.stderr), (1, True))

    def test_a_change_that_breaks_apps_has_to_say_so(self):
        self.commit("feat: draw a box")
        self.release()
        self.write("docs/API.md", API.replace("gap: ~f32", "size: ~f32") + "- `.wrap()`: More lines.\n")
        self.commit("feat: more lines")
        self.assertEqual(self.ask("check").returncode, 0, "names of parameters are for who reads")
        self.write("docs/API.md", API.replace("~f32", "f32"))
        self.commit("feat: a gap that stays")
        refused = self.ask("check")
        self.assertIn(".gap(~f32)", refused.stderr)
        self.commit("chore: say it\n\nCompatible: yes")
        self.assertEqual(self.ask("check").returncode, 0)
        self.commit("feat!: a gap that stays\n\nBREAKING CHANGE: read the signal before.")
        self.assertEqual((self.ask("check").returncode, self.next()), (0, "0.2.0"))

    def test_what_takes_a_signal_too_goes_on_with_a_value(self):
        self.write("docs/API.md", API.replace("~f32", "f32"))
        self.commit("feat: draw a box")
        self.release()
        self.write("docs/API.md", API)
        self.commit("feat: a gap that changes")
        self.assertEqual(self.ask("check").returncode, 0)

    def test_a_commit_has_to_say_what_it_is(self):
        self.commit("feat: draw a box", "wip")
        refused = self.ask("check")
        self.assertIn("wip", refused.stderr)
        self.assertNotEqual(refused.returncode, 0)
        self.assertEqual(self.ask("check", "HEAD").returncode, 0, "only what comes after it")

    def test_the_page_of_a_version_tells_what_to_change_first(self):
        self.commit("feat: draw a box")
        self.assertIn("The first version.", self.ask("notes", "0.1.0").stdout)
        self.release()
        self.commit("fix(text): one", "docs: two", "feat(ui)!: three\n\nBREAKING CHANGE: write `four`.\n\nRefs: 5")
        self.release()
        page = self.ask("notes", "0.2.0").stdout
        self.assertLess(page.index("**ui**: three"), page.index("**text**: one"))
        self.assertIn("  write `four`.", page)
        self.assertIn('tag = "v0.2.0"', page)
        self.assertNotIn("two", page)
        self.assertNotIn("Refs", page)
        self.assertIn("compare/v0.1.0...v0.2.0", page)

    def test_what_was_new_in_a_crate_that_is_gone_is_left_out(self):
        for crate in ("maps", "ui"):
            self.write(f"crates/aratu-{crate}/lib.rs", "")
        self.commit("feat: draw a box")
        self.release()
        self.commit("feat(maps): turn a map", "feat(ui): turn a box", "fix(ui): turn it back")
        (self.folder / "crates/aratu-maps/lib.rs").unlink()
        (self.folder / "crates/aratu-maps").rmdir()
        self.commit("feat(maps)!: leave them to a library\n\nBREAKING CHANGE: take one of these.")
        self.assertEqual(self.release(), "0.2.0")
        page = self.ask("notes", "0.2.0").stdout
        self.assertNotIn("turn a map", page)
        for told in ("leave them to a library", "take one of these", "turn a box", "turn it back"):
            self.assertIn(told, page)

    def announced(self, *arguments):
        asked = self.ask("announce", *arguments)
        self.assertEqual(asked.returncode, 0, asked.stderr)
        message = json.loads(asked.stdout)
        return message, message["embeds"][0]

    def test_a_message_tells_what_is_new_and_calls_nobody_by_itself(self):
        self.commit("feat: draw a box")
        self.release()
        self.assertIn("The first version.", self.announced("0.1.0")[1]["description"])
        self.commit("fix(text): greet @everyone", "docs: tell of it")
        message, embed = self.announced(self.release())
        self.assertEqual(embed["title"], "Aratu 0.1.1")
        self.assertTrue(embed["url"].endswith("/releases/tag/v0.1.1"))
        self.assertIn("## Corrected\n\n- **text**: greet @everyone", embed["description"])
        self.assertNotIn("tell of it", embed["description"])
        self.assertNotIn("cargo install", embed["description"])
        self.assertNotIn("content", message)
        self.assertEqual(message["allowed_mentions"], {"parse": []})
        message, _ = self.announced("0.1.1", "--role", "42")
        self.assertEqual((message["content"], message["allowed_mentions"]), ("<@&42>", {"roles": ["42"]}))

    def test_a_long_message_ends_with_a_whole_line_and_the_page(self):
        self.commit("feat: draw a box")
        self.release()
        self.commit(*(f"feat: draw the shape {at} of many that there are" for at in range(60)), "fix: end")
        _, embed = self.announced(self.release())
        *lines, room, last = embed["description"].splitlines()
        self.assertLess(len(embed["description"]), 2000)
        self.assertRegex(lines[-1], r"^- draw the shape \d+ of many that there are \(\w+\)$")
        self.assertEqual((room, last), ("", f"[All that is new in it]({embed['url']})"))

    def test_the_number_goes_where_cargo_reads_it(self):
        self.commit("feat: draw a box")
        self.assertEqual(self.ask("set", "0.1.0").returncode, 0)
        self.assertIn('version = "0.1.0"\n\n[workspace.dependencies]\nserde = { version = "1" }', (self.folder / "Cargo.toml").read_text())
        self.assertEqual((self.folder / "Cargo.lock").read_text().count('version = "0.1.0"'), 2)
        self.assertNotEqual(self.ask("set", "0.1.1").returncode, 0, "it is no working copy of a branch anymore")
        self.assertNotEqual(self.ask("set", "next").returncode, 0)


class Installed(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        (self.folder / "cargo/bin").mkdir(parents=True)
        self.publish("latest/download", "0.1.0")
        self.publish("download/v0.2.0-beta.1", "0.2.0-beta.1")

    def publish(self, place, version):
        for target in TARGETS:
            file = self.folder / "versions" / place / f"aratu-{target}.tar.gz"
            file.parent.mkdir(parents=True, exist_ok=True)
            tool = f"#!/bin/sh\necho aratu {version}\n".encode()
            with tarfile.open(file, "w:gz") as packed:
                of = tarfile.TarInfo("aratu")
                of.size, of.mode = len(tool), 0o755
                packed.addfile(of, io.BytesIO(tool))

    def install(self, *arguments, cargo="cargo"):
        environment = {**os.environ, "ARATU_VERSIONS": f"file://{self.folder}/versions", "CARGO_HOME": str(self.folder / cargo)}
        return subprocess.run(["sh", "-s", "--", *arguments], input=INSTALL.read_text(), env=environment, capture_output=True, text=True)

    def test_the_tool_is_put_beside_cargo_also_over_an_older_one(self):
        for arguments, version in [((), "0.1.0"), (("0.2.0-beta.1",), "0.2.0-beta.1"), (("v0.2.0-beta.1",), "0.2.0-beta.1"), ((), "0.1.0")]:
            told = self.install(*arguments)
            self.assertEqual((told.returncode, told.stderr), (0, ""))
            self.assertIn(f"aratu {version} is in", told.stdout)
            tool = self.folder / "cargo/bin/aratu"
            self.assertEqual(subprocess.run([tool], capture_output=True, text=True).stdout, f"aratu {version}\n")

    def test_what_is_missing_is_told(self):
        self.assertIn("Cannot get", self.install("9.9.9").stderr)
        self.assertIn("Aratu needs Rust", self.install(cargo="nothing").stderr)


if __name__ == "__main__":
    unittest.main()
