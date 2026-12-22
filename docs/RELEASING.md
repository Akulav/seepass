# Versions and releases

SeePass follows the same versioning and release convention as every Akulav desktop app (Fast Disk Eraser, Fast File Recovery, Akulav Tracker, Hyve, IPTrail, SeePass, Akulav Launcher, Lumen and Tsukimi). The web apps share it too; they just publish no program files.

## Versions

- **[Semantic versioning](https://semver.org/)**: `MAJOR.MINOR.PATCH`. Breaking change (files, settings or command line that no longer work as before) → major; new feature → minor; fix → patch. Plain `X.Y.Z`: no pre-release suffixes.
- **One version file**, the source of truth: `version` in `Cargo.toml` (`Cargo.lock` carries it too). The window title and the Windows file properties come from it.
- **`CHANGELOG.md`** in the [Keep a Changelog](https://keepachangelog.com/) layout. Work in progress goes under `## [Unreleased]`; a release turns it into `## [X.Y.Z] - YYYY-MM-DD`, with `### Added`, `### Changed`, `### Fixed`, `### Removed` or `### Security` subsections. The newest release is always at the top.
- **The release commit** is titled `vX.Y.Z: <what changed, in a few words>` and tagged **`vX.Y.Z`**.

The vault *file format* has its own version number (in the file header, currently `1`). It changes only when the layout on disk changes, and a newer SeePass must keep opening older vaults; a change that breaks that is a major version.

SeePass never touches the network, so installed copies don't look for updates: running a newer setup or program updates the installed copy in its folder. Releases are not code-signed yet, so SmartScreen and Gatekeeper warn on the first start.

## Releasing

1. Bump the version file and move the `[Unreleased]` notes under a new `## [X.Y.Z] - YYYY-MM-DD` heading.
2. Check locally: `bash .github/scripts/version.sh` prints the version, or says what disagrees.
3. Commit as `vX.Y.Z: …`, tag `vX.Y.Z`, push the commit and the tag.

A push to `main` only runs the checks; **the tag is what publishes**. Pushing it runs [`.github/workflows/release.yml`](../.github/workflows/release.yml):

1. [`ci.yml`](../.github/workflows/ci.yml) runs again as a reusable workflow: the checks, then the builds, which leave the release files as artifacts;
2. `version.sh vX.Y.Z` checks that the tag equals the version file and that `CHANGELOG.md` has that version's section, which becomes the release notes;
3. the two builds get their release names (below);
4. **`seepass-X.Y.Z-SHA256SUMS.txt`** is made: the SHA-256 of every release file and of GitHub's two source archives (`seepass-X.Y.Z.zip`, `seepass-X.Y.Z.tar.gz`), downloaded exactly as the release page serves them;
5. `gh release create` publishes "SeePass vX.Y.Z" with the files, the checksums and a downloads list in the notes. GitHub attaches **Source code (zip)** and **Source code (tar.gz)** itself.

### Release files

One file per system, the same file installs and updates:

| File | System |
|---|---|
| `seepass-X.Y.Z-windows-x64-setup.exe` | Windows x64: Inno Setup, installs and updates |
| `seepass-X.Y.Z-linux-x64` | Linux x64: the program, installs itself into a folder you pick |
| `seepass-X.Y.Z-SHA256SUMS.txt` | SHA-256 of each file above and of the source archives |

The pattern is `<repo>-X.Y.Z-<system>` in every Akulav repository. Up to 8.6.1 the files were called `SeePass-setup.exe`, `SeePass-linux-x64` and `SHA256SUMS.txt`; SeePass never goes online, so no installed copy depends on these names (`OLD_NAMES` is `"false"` in `release.yml`).

## Checking a download

```bash
sha256sum -c seepass-X.Y.Z-SHA256SUMS.txt --ignore-missing
```

(On Windows: `Get-FileHash <file> -Algorithm SHA256` and compare with the line in the file.)

## CI

[`ci.yml`](../.github/workflows/ci.yml) runs on every push to `main` and every pull request:

- **Version**: the same in every Akulav repository, `bash .github/scripts/version.sh`.
- **Format & Clippy**: `cargo fmt --check`, Clippy with `-D warnings`.
- **Windows x64** and **Linux x64**: tests and the release build; on Windows also the setup.
