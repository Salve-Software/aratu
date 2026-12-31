"""Plans the checks of a small workspace, and those of this one:  python3 -B scripts/plan_test.py"""

import json
import re
import unittest

import plan

ANDROID, APPLE = 'cfg(target_os = "android")', 'cfg(target_vendor = "apple")'


def needs(name, target=None, kind=None, optional=False, features=()):
    return {
        "name": name, "target": target, "kind": kind, "optional": optional,
        "features": list(features), "uses_default_features": True,
    }


def crate(place, *dependencies, name=None, features=None):
    name = name or place.rsplit("/", 1)[-1]
    return {"name": name, "manifest_path": f"/a/{place}/Cargo.toml", "dependencies": dependencies, "features": features or {}}


SMALL = plan.Crates({
    "workspace_root": "/a",
    "packages": [
        crate("crates/aratu-layout"),
        crate("crates/aratu-android"),
        crate("crates/aratu-metal", needs("aratu-layout")),
        crate("crates/aratu-surfaces", needs("aratu-layout")),
        crate(
            "crates/aratu-ui", needs("aratu-layout"), needs("aratu-android", ANDROID), needs("aratu-metal", APPLE),
            needs("aratu-damage", kind="dev"),
        ),
        crate("crates/aratu-damage"),
        crate("crates/aratu-charts", needs("aratu-ui")),
        crate("crates/aratu-maps", needs("aratu-ui")),
        crate("crates/aratu-writing", needs("aratu-ui")),
        crate(
            "crates/aratu", needs("aratu-ui"), needs("aratu-charts", optional=True), needs("aratu-maps", optional=True),
            features={"charts": ["dep:aratu-charts"], "all": ["charts", "aratu-maps?/tiles"], "maps": ["dep:aratu-maps"]},
        ),
        crate("crates/aratu-cli"),
        crate("crates/aratu-interpreter"),
        crate("crates/aratu-updates", needs("aratu-interpreter"), needs("aratu-ui")),
        crate("examples/starter", needs("aratu")),
        crate("examples/services", needs("aratu", features=["all"])),
        crate("examples/push", needs("aratu")),
        crate("examples/shopping", needs("aratu")),
        crate(
            "bench/frames", needs("aratu-ui"), needs("aratu-charts"), needs("aratu-maps"), needs("aratu-writing"),
            needs("aratu-surfaces"), name="frame-cost",
        ),
    ],
})


class Plans(unittest.TestCase):
    def planned(self, *files, mode="branch"):
        jobs, costs = plan.plan(mode, list(files), SMALL)
        macs = [job for job in [*jobs, *costs] if (job.runner if isinstance(job, plan.Job) else job["runner"]) == plan.MAC]
        parts = {part for job in jobs for part in job.parts}
        return parts, {cost["of"]: cost["words"] for cost in costs}, len(macs)

    def test_what_is_only_told_needs_no_mac(self):
        for file in ("docs/ROADMAP.md", "README.md"):
            self.assertEqual(self.planned(file), ({"source", "test-engine"}, {}, 0))
        self.assertEqual(self.planned("scripts/release.py"), ({"source"}, {}, 0))

    def test_a_change_of_what_all_stand_on_takes_one_mac(self):
        parts, costs, macs = self.planned("crates/aratu-layout/src/lib.rs")
        self.assertEqual(costs, {"frames": "", "android": ""})
        self.assertLessEqual({"test-engine", "test-ui", "test-examples", "app-android", "test-pixels"}, parts)
        self.assertEqual(macs, 1)

    def test_only_the_screens_that_a_change_can_reach_are_counted(self):
        self.assertEqual(self.planned("crates/aratu-charts/src/lib.rs")[1], {"frames": "aratu-charts"})
        both = self.planned("crates/aratu-charts/src/lib.rs", "crates/aratu-maps/src/lib.rs")[1]
        self.assertEqual(both, {"frames": "aratu-charts aratu-maps"})
        self.assertEqual(self.planned("crates/aratu-surfaces/src/lib.rs")[1], {"frames": ""}, "all are painted with it")

    def test_a_test_makes_nothing_dearer(self):
        for name in ("src/tests/rows.rs", "src/tests.rs", "tests/a.rs", "src/headless/pictures.rs", "src/headless.rs"):
            file = f"crates/aratu-ui/{name}"
            parts, costs, _ = self.planned(file)
            self.assertEqual((costs, "test-ui" in parts, "app-android" in parts), ({}, True, False), file)

    def test_what_only_android_has_needs_no_mac(self):
        parts, costs, macs = self.planned("crates/aratu-android/java/dev/aratu/Editor.java")
        self.assertEqual((costs, macs), ({"android": ""}, 0))
        self.assertLessEqual({"java", "app-android"}, parts)
        self.assertEqual(self.planned("crates/aratu-ui/src/android.rs")[1:], ({"android": ""}, 0))

    def test_what_only_an_iphone_has_is_weighed_there(self):
        for file in ("crates/aratu-metal/src/lib.rs", "crates/aratu-ui/src/uikit/view.rs"):
            _, costs, macs = self.planned(file)
            self.assertEqual((costs, macs), ({"ios": ""}, 2), file)
        self.assertIn("app-apple", self.planned("crates/aratu-cli/src/apple/sign.rs")[0])

    def test_a_feature_that_an_app_does_not_name_is_not_in_it(self):
        self.assertNotIn("aratu-charts", SMALL.built_with(["starter"], "android"))
        built = SMALL.built_with(["services"], "android")
        self.assertIn("aratu-charts", built)
        self.assertNotIn("aratu-maps", built, "`?` asks something of it only if it is there")
        self.assertIn("app-android", self.planned("crates/aratu-charts/src/lib.rs")[0])

    def test_only_its_own_tests_need_what_is_for_them(self):
        self.assertIn("aratu-damage", SMALL.built_with(["aratu-ui"], "linux", tests=True))
        self.assertNotIn("aratu-damage", SMALL.built_with(["aratu-charts"], "linux", tests=True))

    def test_what_nobody_knows_and_what_all_are_built_with_is_checked_for_all(self):
        for file in ("Cargo.lock", "Cargo.toml", "scripts/check.sh", ".github/workflows/check.yml", "crates/new.txt"):
            parts, costs, macs = self.planned(file, "docs/ROADMAP.md")
            self.assertEqual((len(parts), [*costs], macs), (13, ["frames", "android"], 1), file)

    def test_what_updates_are_made_of_is_tried_with_one(self):
        parts, _, macs = self.planned("crates/aratu-interpreter/src/branch.rs")
        self.assertEqual((parts & {"test-as-data", "app-update"}, macs), ({"test-as-data", "app-update"}, 1))
        self.assertIn("app-update", self.planned("crates/aratu-cli/src/updates/patch.rs")[0])
        for file in ("crates/aratu-ui/src/lib.rs", "docs/TOPICS.md"):
            self.assertFalse(self.planned(file)[0] & {"test-as-data", "app-update"}, file)

    def test_a_merge_takes_a_mac_only_for_other_crates(self):
        self.assertEqual(self.planned("crates/aratu-metal/src/lib.rs", mode="merged")[1:], ({}, 0))
        self.assertEqual(self.planned("Cargo.lock", mode="merged")[1:], ({}, 1))

    def test_a_version_is_checked_for_everything(self):
        parts, costs, macs = self.planned(mode="version")
        known = set(re.findall(r"^        ([a-z-]+)\)", (plan.ROOT / "scripts/check.sh").read_text(), re.MULTILINE))
        self.assertEqual(parts, known)
        self.assertEqual((costs, macs), ({"frames": "", "android": "", "ios": ""}, 3))

    def test_a_system_is_told_by_what_a_dependency_says(self):
        for condition, systems in {
            APPLE: ["apple"],
            'cfg(not(any(target_vendor = "apple", target_os = "android")))': ["linux"],
            'cfg(all(unix, target_os = "macos"))': [],
            "cfg(unix)": ["linux", "android", "apple"],
        }.items():
            self.assertEqual([system for system in plan.SYSTEMS if plan.is_met(condition, system)], systems, condition)

    def test_the_crates_that_it_names_are_here(self):
        told = plan.output("cargo", "metadata", "--no-deps", "--format-version", "1")
        crates = plan.Crates(json.loads(told))
        named = {plan.TOOL, plan.COUNTER, plan.SMALL_APP, plan.UPDATES, *plan.APPS, *plan.AS_DATA, *plan.WITH_SCREENS}
        self.assertLessEqual(named, set(crates.all))
        self.assertLessEqual(set(plan.WITH_SCREENS), crates.built_with([plan.COUNTER], "linux"))


if __name__ == "__main__":
    unittest.main()
