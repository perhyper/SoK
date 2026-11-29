# Skill and CLI distribution

A native bundle installs the portable skill and the compiled CLI as one revision.
The portable source tree stays free of Rust code, binaries, and build artifacts.

## Release assets

Each `vMAJOR.MINOR.PATCH` GitHub release supplies these files for each target:

- `sok-<tag>-<target>.tar.gz`
- The same filename followed by `.sha256` (SHA-256 and archive basename).
- The same filename followed by `.manifest.json` (the release manifest below).

Targets initially published are `aarch64-apple-darwin`,
`x86_64-apple-darwin`, and `x86_64-unknown-linux-gnu`. macOS bundles are built
with a macOS 13 deployment target; Linux bundles are built on Ubuntu 22.04.
The separate `structure-of-knowledge-skill.tar.gz` is portable skill content
without an executable. GitHub's automatic source archives are repository sources.

The native archive has one root, `structure-of-knowledge/`. It contains tracked
skill files, `LICENSE`, `bin/sok`, and `sok-bundle.json`. Packaging permits only
`SKILL.md`, `LICENSE`, `bin/sok`, and files under `references/`, `assets/`,
`scripts/`, or `agents/`. Ignored research outputs and private material are excluded.

## Machine contracts

`sok-bundle.json` has these required fields; unknown fields are rejected:

| Field | Contract |
|---|---|
| `schema_version` | `sok-bundle/v1` |
| `version` | CLI semantic version, also used in the release tag |
| `commit` | Exact 40-character Git commit SHA |
| `target` | Rust target triple of the compiled CLI |
| `repository` | GitHub `owner/repository`, used for update discovery |
| `files` | Object mapping every payload path to its SHA-256 digest |

The manifest and installation receipt are excluded from the file hash map.
All other payload files must match the inventory exactly. Paths must be relative
and confined to the bundle, and symlinks and special files are rejected.
The staged executable must report `sok <version> (rust)`.

The external release manifest has `schema_version: sok-release/v1`,
`archive_sha256`, and `bundle` (the complete bundle manifest). It lets checks
compare the release without downloading a binary. The embedded and external
bundle manifests must match during installation.

`.sok-install.json` records `schema_version: sok-install/v1`, `channel`,
`source_ref`, `installed_at` (RFC 3339), and `bundle` (the installed manifest).
`channel` is `stable`, `pinned`, or `source`. A source install records both the
requested ref and its resolved commit. A local checkout records `source_ref: local`;
its commit is the checkout's base commit, and file hashes capture any tracked edits.

These SHA-256 values check content identity and download integrity. They are not
publisher signatures: release authenticity relies on HTTPS and repository access.
Validation and comparison are enforced by `cli/src/distribution.rs`.

## Update behavior

`sok update` finds the installation from its own executable path, including custom
Codex homes. A source-tree build cannot update an installed copy accidentally.

| Invocation | Behavior |
|---|---|
| `sok update --check` | Fetch GitHub release metadata and the small release manifest; report status without changing installed files or downloading the binary. |
| `sok update` | For stable installs, stage and verify the latest stable bundle, then replace the complete installation. |
| `sok update --release vX.Y.Z` | Explicitly select a release and pin the installation to it; permits deliberate downgrades and prereleases. |
| `sok update --force` | Permit replacement of detected local edits. |

Source and pinned installs do not contact the latest-release endpoint without an
explicit `--release`. Rerunning the default installer returns an installation to
the stable channel. Checks compare version, commit, target, repository, and file
hashes; the same version label alone does not establish that files are current.
Implicit updates never downgrade a newer installed version.

Checks exit zero after a successful inspection, whether or not an update exists;
errors exit nonzero. An unsupported platform or incomplete release reports an
error and preserves the installed copy. Network access happens only for explicit
installation or update commands, never as part of research commands. No background
job or scheduled check is installed.

Replacement requires an unchanged receipt-backed installation, or explicit
`--force` for local edits or migration from an older installation without a receipt.
An updater with an unreadable receipt cannot determine its source; rerun the
installer with `--force` to repair it. Concurrent changes are blocked by a sibling
lock file. A check may create this lock file but does not alter installed content.

Downloads and extraction are bounded. Archives may not contain links, special
files, duplicate paths, or paths outside the skill root. The installer verifies
every file and executes the staged CLI version check before moving the old copy.
It stages on the same filesystem, retains the previous installation as the sibling
`.structure-of-knowledge.previous`, and restores it if the final rename fails.
Replacement uses two renames, so it is not a crash-atomic transaction; after an
interruption between renames the previous directory can be restored manually.

## Publishing

`make test`, `make vet`, and `make test-install` validate the implementation.
`make package-binary OUTPUT=...` creates a bundle and both sidecars for the host
target. Only tracked skill files are included; add new skill files to Git first.
`make package` creates the portable skill archive.

The release workflow tests and builds each native target. A manual workflow run
produces reviewable CI artifacts without publishing. Pushing a version tag whose
version matches the crate and harness spec creates a draft, uploads every platform
bundle and sidecar, then publishes it. Drafts and prereleases are excluded from
the stable update channel. Published releases are never overwritten by the workflow.

`tests/install.sh` exercises source and binary bootstrap installs in temporary
Codex homes. Rust distribution tests cover metadata-only checks, revisions and
hashes, pinning, local edits, malformed downloads, archive confinement, failed
staging, migration, and concurrent-update locks, without contacting GitHub.
