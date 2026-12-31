# ADR-0172: What an Older Phone Lacks Is Found Before It Runs There

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.1, each version of Android

---

## Context

An app of Aratu runs on Android 11 and iOS 16, and on all that came after them. Every test that needs a phone had run
on Android 17 and iOS 27 alone. On 31 December they ran on Android 11 and iOS 18.3 for the first time:

- An app that asked for the place ended on Android 11. `LocationManager.hasProvider` is there since Android 12.
- A field of a web page, or of any native view, had its caret and no keyboard on Android 11, and each tap in such a view
  waited for 0.4 seconds ([ADR-0066](adr-0066-native-views-between-the-layers.md)).
- A dark app in a light system had a dark clock on Android 11 ([ADR-0050](adr-0050-the-systems-appearance.md)).
- The first keyboard after each start covered its field on iOS 18
  ([ADR-0044](adr-0044-the-screen-and-the-keyboard-together.md)).

The first is of a kind that a machine finds. Our Java is compiled against the newest Android, so the compiler says
nothing of a method that an older one lacks. The app ends as it calls it, on the phone of somebody else.

## Decision

**The classes are compared with the table of the SDK.** `scripts/android_versions.py` reads what each method refers to
out of the class files, which `scripts/check_java.sh` makes anyway. In each platform of the SDK is a table of the
version that has a class, a method or a field first, `data/api-versions.xml`. What is newer than the oldest phone is
told, and the check fails.

It is right in three places:

- in a method that asks for `Build.VERSION.SDK_INT`,
- in one that calls a method of its class which answers yes or no by that,
- in a method or a class that says `@TargetApi`, which means that whoever calls it has asked.

The Java of the tests is held to it as well, or they could not run on an older phone.

**The tests inside of apps run on older systems too**, before a version comes out. `docs/contributing/tests.md` says how
to get them. Where an older system does something else, the test says so by the version.

**On Android that is each version from 11 on** (version 1.1). The oldest and the newest passed all tests, and between them
each app closed: on Android 12, 13 and 14, at the first touch after two seconds of rest, in every version of Aratu until
0.2.0 ([ADR-0078](adr-0078-android-screens-as-surfaces.md)). `RestTest` leaves an app alone, looks at it and uses it then.

## Alternatives Considered

- **`NewApi` of the lint of Android.** It follows the conditions, and so knows which branch is for whom. It needs
  Gradle and a project of its kind, of which this repository has none (ADR-0151).
- **Compiling against Android 11.** Each call that somebody asked for is an error, too: 193 lines, with both mistakes
  among them. It is another platform to download, and nothing that a machine can decide.
- **Animal Sniffer**, which compares classes with the signature of an older API. It does not know of a question for the
  version either: each such method would need its annotation.
- **An old phone alone.** It finds what a test calls. It is needed all the same, as what it does with a call that it has
  is in no table.

## Consequences

Of 23 calls that were told at first, 21 were asked for by whoever called them, and say so now. The other two were
`hasProvider`, and `List.copyOf` as the native views of an app go, which the tool that makes the code of Android may or
may not replace. The check takes 0.3 seconds for 175 classes on a MacBook M4.

- A call in the wrong branch of a question is not found. The same `hasProvider` was once more in the branch for older
  phones of a method that asks.
- What Rust calls by its name through JNI is not seen, and neither is a constant: the compiler puts its number in the
  place of it. In one of our tests the number of a gesture that Android 11 does not know did nothing there.
- For iOS there is no such check. All calls go by name there, and only the tests on an older system tell.

## Prior Art

- [`NewApi`](https://googlesamples.github.io/android-custom-lint-rules/checks/NewApi.md.html) of Android's lint: from it
  are the question for the version and `@TargetApi` as what makes a call right.
- [Animal Sniffer](https://www.mojohaus.org/animal-sniffer/): that the classes are read, and not the sources.

## References

- [ADR-0033](adr-0033-an-android-shell-of-our-own.md), [ADR-0166](adr-0166-checks-by-what-a-change-reaches.md)
- `scripts/android_versions.py`, `scripts/android_versions_test.py`, `docs/contributing/tests.md`
