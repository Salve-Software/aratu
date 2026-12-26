# Versions

What an app can count on when it takes a newer version of Aratu. It starts to hold with the first
published version, 0.1.0.

## What is promised

- **The crate `aratu`**, with all of its features: every public item of its documentation, and the
  names of the features.
- **`[package.metadata.aratu]`**, and the commands and options of the tool.
- **`AratuDelegate`, `AratuActivity` and `AratuApplication`** of `dev.aratu`, in Java, and what they
  read in the manifest.
- **What an app has kept on a phone.** `saved`, `storage`, `secret` and a database are read by the
  next version of the framework as they were left.

The other crates (`aratu-ui`, `aratu-render` and so on) are published because `aratu` needs them.
They change in any version, and so do the items marked `#[doc(hidden)]`.

## Which number changes

Aratu follows [Semantic Versioning](https://semver.org), and all the crates have the same version.
While it is `0.x.y`:

| Change                                                          | Number |
| --------------------------------------------------------------- | ------ |
| Something promised is removed, renamed or takes other types     | `x`    |
| A default changes in a way that an app has to undo              | `x`    |
| A newer Rust, or a newer iOS, Android or macOS, is required     | `x`    |
| Something new, a correction, or a faster way to the same result | `y`    |

How a component or a text looks can change by some pixels in any version. A test of an app should
compare what a screen says, not its pixels.

## What happens before something is removed

1. The new way comes first, in a version `y`, and the old one is marked `#[deprecated]` with a note
   that says what to write instead.
2. The old one works for at least one version `x` more, unless it cannot be made to work.
3. The version that removes it says so in `CHANGELOG.md`, with the code before and after.

## What is required

|         | Oldest      |                                                             |
| ------- | ----------- | ----------------------------------------------------------- |
| Rust    | 1.95        | stable, and never newer than the one of three months before |
| iOS     | 16.0        |                                                             |
| Android | 11 (API 30) | with Vulkan 1.0, on `arm64-v8a`                             |
| macOS   | 13.0        |                                                             |

## How it is checked

`cargo semver-checks` compares `aratu` with the last published version on every change, and the
build fails if the number does not follow from the difference. The guide's app is built with the
last published version of the tool and of the crate.

## When it is 1.0

When three apps that are not ours are in the stores, and two versions `x` in a row removed nothing.
