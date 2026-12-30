# Versions

What an app can count on when it takes a newer version of Aratu. It starts to hold with the first
published version, 0.1.0.

## What is promised

- **The crate `aratu`**, with all of its features: every public item of its documentation, and the
  names of the features.
- **`[package.metadata.aratu]`**, and the commands and options of the tool.
- **`AratuDelegate`, `AratuActivity` and `AratuApplication`** of `dev.aratu`, in Java, and what they
  read in the manifest.
- **What an app has kept on a phone.** `saved`, `persisted` and `secret` are read by the next version of
  the framework as they were left.

A library for apps can count on the same: `aratu docs libraries`.

The other crates (`aratu-ui`, `aratu-render` and so on) are there because `aratu` needs them. They
change in any version, and so do the items marked `#[doc(hidden)]`.

## Versions and betas

|                | What it is                             | Made when something is merged into |
| -------------- | -------------------------------------- | --------------------------------- |
| `0.2.0`        | a version, for apps that people have   | `main`                            |
| `0.2.0-beta.3` | the third try of what will be `0.2.0`  | `release/v0.2.0`                  |

Each has [a page](https://github.com/Salve-Software/aratu/releases) that says what is new and what an app
has to change, with the tool for each kind of computer. An app names the one that it takes, and stays with
it until somebody writes another:

```toml
aratu = { git = "https://github.com/Salve-Software/aratu", tag = "v0.2.0" }
```

`aratu new` writes the version of the tool that makes the app. What is new in a beta may still change
before its version. The code of a branch has no number: it is called `0.0.0-dev`.

## Which number changes

Aratu follows [Semantic Versioning](https://semver.org), and all the crates have the same version.
While it is `0.x.y`, the numbers mean what they mean to
[cargo](https://doc.rust-lang.org/cargo/reference/semver.html): `x` goes up when an app may have to change
something, and `y` when it goes on as it is.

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
3. The page of the version that removes it says so, with the code before and after.

Once it was otherwise: 0.2.0 has no `aratu::database` any more, days after the first version, and no version had both.
[ADR-0169](adrs/adr-0169-a-database-is-a-library.md) says what an app does that used it.

## What is required

|         | Oldest      |                                                             |
| ------- | ----------- | ----------------------------------------------------------- |
| Rust    | 1.95        | stable, and never newer than the one of three months before |
| iOS     | 16.0        |                                                             |
| Android | 11 (API 30) | with Vulkan 1.0, on `arm64-v8a`                             |
| macOS   | 13.0        |                                                             |

## How it is checked

Nobody chooses a number. It follows from what each commit says of itself, and `docs/API.md`, the list of
every public function, is compared with that of the last version: the checks fail if something is gone or
takes other types, and no commit says that apps have to change. What such a list does not show, as a default
or an older iOS, is for who writes the commit. [How a version is made](contributing/releases.md) has the rest.

## When it is 1.0

When three apps that are not ours are in the stores, and two versions `x` in a row removed nothing.
