//! Which version of each artifact goes into an app: the latest that anything in it asks for, as Gradle does.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};

use super::metadata::{Artifact, Dependency, Excluded, Needs, Release};
use super::version::Version;

const ROUNDS_IN_WHICH_A_VERSION_MAY_FALL: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub(super) release: Release,
    pub(super) file: String,
}

// Each with what may not come by it, whichever way leads there.
type Reached = BTreeMap<Artifact, BTreeSet<Excluded>>;

#[derive(Default)]
struct Walk {
    wanted: BTreeMap<Artifact, Version>,
    reached: Reached,
}

impl Walk {
    fn want(&mut self, artifact: &Artifact, version: &Version) {
        let wanted = self.wanted.entry(artifact.clone());
        let wanted = wanted.or_insert_with(|| version.clone());
        if version > wanted {
            wanted.clone_from(version);
        }
    }

    fn reach(&mut self, artifact: &Artifact, excluded: BTreeSet<Excluded>) -> bool {
        let left = match self.reached.get(artifact) {
            Some(before) => {
                let left: BTreeSet<_> = before.intersection(&excluded).cloned().collect();
                if left == *before {
                    return false;
                }
                left
            }
            None => excluded,
        };
        self.reached.insert(artifact.clone(), left);
        true
    }
}

#[derive(Default)]
struct Known {
    chosen: BTreeMap<Artifact, Version>,
    needs: BTreeMap<Release, Needs>,
}

impl Known {
    fn release_of(&self, artifact: &Artifact) -> Option<Release> {
        let version = self.chosen.get(artifact)?.clone();
        let artifact = artifact.clone();
        Some(Release { artifact, version })
    }

    fn needs_of(&self, artifact: &Artifact) -> Option<&Needs> {
        self.needs.get(&self.release_of(artifact)?)
    }

    fn walk(&self, asked_for: &[Dependency]) -> Walk {
        let mut walk = Walk::default();
        let first = asked_for.iter().map(|it| (it, it.excluded.clone()));
        let mut to_visit: Vec<_> = first.collect();
        while let Some((dependency, excluded)) = to_visit.pop() {
            let artifact = &dependency.artifact;
            if let Some(version) = &dependency.version {
                walk.want(artifact, version);
            }
            if !walk.reach(artifact, excluded) {
                continue;
            }
            let Some(needs) = self.needs_of(artifact) else {
                continue;
            };
            for Release { artifact, version } in &needs.constraints {
                walk.want(artifact, version);
            }
            let left = &walk.reached[artifact];
            for next in &needs.dependencies {
                if !left.iter().any(|excluded| excluded.is(&next.artifact)) {
                    let below = left.union(&next.excluded).cloned().collect();
                    to_visit.push((next, below));
                }
            }
        }
        walk
    }
}

pub(super) fn resolve(
    asked_for: &[Dependency],
    ask: &mut dyn FnMut(&[Release]) -> Result<Vec<Needs>>,
) -> Result<Vec<Found>> {
    let mut known = Known::default();
    for round in 0.. {
        let mut walk = known.walk(asked_for);
        if round > ROUNDS_IN_WHICH_A_VERSION_MAY_FALL {
            for (artifact, version) in &known.chosen {
                walk.want(artifact, version);
            }
        }
        let is_settled = walk.wanted == known.chosen;
        known.chosen = walk.wanted;
        let releases = walk.reached.keys().filter_map(|it| known.release_of(it));
        let unknown: Vec<_> = releases
            .filter(|it| !known.needs.contains_key(it))
            .collect();
        if !unknown.is_empty() {
            let needs = ask(&unknown)?;
            known.needs.extend(unknown.into_iter().zip(needs));
        } else if is_settled {
            let order = known.in_order_of_need(asked_for, walk.reached);
            let found = order.iter().map(|artifact| known.found(artifact));
            return found.filter_map(Result::transpose).collect();
        }
    }
    unreachable!("versions only go up in the end")
}

impl Known {
    fn in_order_of_need(&self, asked_for: &[Dependency], mut reached: Reached) -> Vec<Artifact> {
        let mut from_last = Vec::new();
        for dependency in asked_for.iter().rev() {
            self.add_with_needs(&dependency.artifact, &mut reached, &mut from_last);
        }
        from_last.reverse();
        from_last
    }

    fn add_with_needs(
        &self,
        artifact: &Artifact,
        left: &mut Reached,
        from_last: &mut Vec<Artifact>,
    ) {
        if left.remove(artifact).is_none() {
            return;
        }
        let needs = self.needs_of(artifact).into_iter();
        for next in needs.flat_map(|needs| &needs.dependencies).rev() {
            self.add_with_needs(&next.artifact, left, from_last);
        }
        from_last.push(artifact.clone());
    }

    fn found(&self, artifact: &Artifact) -> Result<Option<Found>> {
        let Some(release) = self.release_of(artifact) else {
            bail!(
                "nothing says which version of {artifact} is meant: add it, as `{artifact}:1.0.0`"
            );
        };
        let file = self.needs[&release].file.clone();
        Ok(file.map(|file| Found { release, file }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dependency(text: &str) -> Dependency {
        Dependency::parse(text).expect("an artifact")
    }

    // A line for each release: `a:1 -> b:1 !c, d:2 | e:3`, without `c` from below `b`, and `e` no less than 3.
    fn resolved(asked_for: &[&str], releases: &str) -> Result<Vec<String>> {
        let whole = |text: &str| dependency(&format!("com.example:{}", text.trim()));
        let list = |text: &str| -> Vec<Dependency> {
            let all = text.split(',').filter(|it| !it.trim().is_empty());
            all.map(|it| {
                let (it, excluded) = it.split_once('!').unwrap_or((it, ""));
                let excluded = Some(excluded.trim()).filter(|name| !name.is_empty());
                let excluded = excluded.map(|name| Excluded::new(None, Some(name)));
                Dependency {
                    excluded: excluded.into_iter().collect(),
                    ..whole(it)
                }
            })
            .collect()
        };
        let release = |it: Dependency| Release {
            artifact: it.artifact,
            version: it.version.expect("a version"),
        };
        let mut needs = BTreeMap::new();
        for line in releases.lines().filter(|line| !line.trim().is_empty()) {
            let (it, rest) = line.split_once("->").unwrap_or((line, ""));
            let (dependencies, constraints) = rest.split_once('|').unwrap_or((rest, ""));
            let of = Needs {
                dependencies: list(dependencies),
                constraints: list(constraints).into_iter().map(release).collect(),
                file: Some("it.jar".into()),
            };
            needs.insert(release(whole(it)), of);
        }
        let asked_for: Vec<_> = asked_for.iter().map(|it| whole(it)).collect();
        let found = resolve(&asked_for, &mut |asked| {
            Ok(asked.iter().map(|it| needs[it].clone()).collect())
        })?;
        let name = |it: &Found| format!("{}:{}", it.release.artifact.name, it.release.version);
        Ok(found.iter().map(name).collect())
    }

    #[test]
    fn the_latest_version_that_anything_asks_for_is_taken() {
        let releases = "a:1 -> b:1, c:2\n b:1 -> c:1\n c:2 -> d:1\n c:1 -> e:1\n d:1\n e:1";
        assert_eq!(
            resolved(&["a:1"], releases).expect("versions"),
            ["a:1", "b:1", "c:2", "d:1"]
        );
        assert_eq!(
            resolved(&["b:1"], releases).expect("versions"),
            ["b:1", "c:1", "e:1"]
        );
    }

    #[test]
    fn what_only_a_version_that_lost_asked_for_does_not_count() {
        let releases = "a:1 -> b:1, c:1\n b:1 -> d:5\n b:2 -> d:4\n c:1 -> b:2\n d:4\n d:5";
        assert_eq!(
            resolved(&["a:1"], releases).expect("versions"),
            ["a:1", "c:1", "b:2", "d:4"]
        );
    }

    #[test]
    fn versions_that_go_in_a_circle_come_to_an_end() {
        let releases = "a:1 -> b:1\n a:2\n b:1 -> a:2";
        assert_eq!(resolved(&["a:1"], releases).expect("versions"), ["a:2"]);
    }

    #[test]
    fn a_list_of_versions_adds_nothing_by_itself() {
        let releases = "list:1 -> | b:3, c:1\n a:1 -> b:2\n b:3\n c:1";
        let found = resolved(&["list:1", "a:1"], releases).expect("versions");
        assert_eq!(found, ["list:1", "a:1", "b:3"]);
        let found = resolved(&["list:1", "c"], releases).expect("versions");
        assert_eq!(found, ["list:1", "c:1"]);
        let refused = resolved(&["c"], releases).expect_err("no version");
        assert!(
            refused.to_string().contains("com.example:c:1.0.0"),
            "{refused}"
        );
    }

    #[test]
    fn what_is_excluded_comes_only_by_another_way() {
        let releases = "a:1 -> b:1 !d\n b:1 -> c:1\n c:1 -> d:1\n d:1 -> e:1\n e:1\n f:1 -> c:1";
        assert_eq!(
            resolved(&["a:1"], releases).expect("versions"),
            ["a:1", "b:1", "c:1"]
        );
        let all = resolved(&["a:1", "f:1"], releases).expect("versions");
        assert_eq!(all, ["a:1", "b:1", "f:1", "c:1", "d:1", "e:1"]);
        let all = resolved(&["f:1", "a:1"], releases).expect("versions");
        assert_eq!(all, ["f:1", "a:1", "b:1", "c:1", "d:1", "e:1"]);
    }

    #[test]
    fn an_sdk_comes_before_what_it_needs() {
        let releases = "z:1 -> m:1, a:1\n y:1 -> z:1\n a:1 -> k:1\n k:1 -> m:1\n m:1 -> a:1";
        let found = |asked_for: &[&str]| resolved(asked_for, releases).expect("versions");
        assert_eq!(found(&["z:1", "y:1"]), ["y:1", "z:1", "a:1", "k:1", "m:1"]);
        assert_eq!(
            found(&["k:1", "z:1"]),
            ["z:1", "a:1", "k:1", "m:1"],
            "they need each other"
        );
    }
}
