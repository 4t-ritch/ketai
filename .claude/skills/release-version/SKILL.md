---
name: release-version
description: "Trigger: push main, merge dev into main, release, bump version, version update. Bump the ketai version (major, minor or patch) before every push to main."
license: MIT
metadata:
  author: "4t-ritch"
  version: "1.1"
---

## Activation Contract

Use every time `main` is about to be pushed (usually after merging `dev`
into `main`). The version bump happens BEFORE that push, never after.

## Hard Rules

- The version lives in the root `Cargo.toml`: `[workspace.package] version`
  and the `version` of the three path dependencies (`ketai-core`, `ketai-protocol`, `ketai-romanize`). Change all four together, then
  `cargo update -w`.
- The bump is decided from the commits that `main` does not have yet:
  `git log --no-merges <last tag>..dev` (last tag: `git describe --tags --abbrev=0`).
- One bump per push to `main`, the highest that applies. Reset lower parts
  (`0.2.3` + minor = `0.3.0`).
- Commit on `dev` as `chore(release): bump version to X.Y.Z`, then merge into
  `main`, then push. Tag `vX.Y.Z` (annotated) on that commit and push the tag.
- ketai is not on crates.io (all crates were deleted on 2026-12-06 and every
  crate has `publish = false`): never run or offer `cargo publish`.
- A GitHub release is a separate decision: offer
  them, do not run them unasked.
- After the tag is pushed, free the build cache: cargo never deletes old
  artifacts and `target/` grows to tens of GB. Run `cargo clean` in the root
  and in each private workspace that exists (`tui/`, `mobile/`, `desktop/`).
  Never clean `walkman/target/`: it holds the zig cross toolchain and boot
  images. Skip it if a build is still running.
- If the type is unclear (for example a large `feat` that may be major), ask
  the user once before bumping.

## Decision Gates

| Commits since the last tag | Bump |
|---|---|
| Large change: a roadmap major update, a breaking change (`!` or `BREAKING CHANGE`), protocol or config incompatibility | **major** (`X+1.0.0`) |
| New features that do not break anything (`feat`) | **minor** (`X.Y+1.0`) |
| Only bug fixes (`fix`, `perf`) | **patch** (`X.Y.Z+1`) |
| Only `docs`, `chore`, `test`, `ci`, `style`, `refactor` | No bump: tell the user and push without it |

## Execution Steps

1. On `dev`, clean tree. Read the last tag and list the commits since it.
2. Classify with the table; state the chosen bump and the commits that decide it.
3. Edit the four versions, `cargo update -w`, run `cargo test -q` (stop on failures).
4. Commit, push `dev`, merge `dev` into `main` (`--no-ff`), push `main`.
5. `git tag -a vX.Y.Z -m "ketai X.Y.Z"` on the bump commit; push the tag.
6. Go back to `dev`.
7. Free disk: `du -sh` the targets, then `cargo clean` in `.`, `tui/`,
   `mobile/`, `desktop/` (only those present), and `du -sh` again.

## Output Contract

Report: previous and new version, bump type and the commits that justify it,
test result, pushed branches and tag, space freed by the clean, and offer a GitHub release.
