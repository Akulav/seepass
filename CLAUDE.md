# CLAUDE.md

Notes for working on **SeePass** (repo `offline-password-manager`, crate `seepass`), an offline password manager made
by Akulav. It never touches the network for vault data. Rust + eframe. Version 8.x is the Rust rewrite of the old C# app (7.x);
the 7.x importer and source were removed in 8.3.0 (8.2.1 is the last version that imports). See `docs/architecture.md`,
`docs/security.md`, `docs/API.md` and `docs/RELEASING.md`.

## Commands (same as CI)

```bash
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
cargo run --example demo_vault               # sample vault for screenshots / manual checks
```

## Layout

- `src/crypto.rs` — key derivation (Argon2, tuned per computer: `KdfParams::recommended()` / `strong()`) and
  encryption (ChaCha20-Poly1305), `zeroize` for secrets
- `src/vault.rs` — vault format and storage (atomic, durable writes)
- `src/clipboard.rs` — `ClipboardGuard` (auto-clear, salted fingerprint)
- `tests/compat.rs` + `tests/fixtures/vault-8.4.0.seepass` — a vault from 8.4.0 must keep opening
- `src/generator.rs`, `src/strength.rs` — password generator and strength meter
- `src/settings.rs`, `src/install.rs`, `src/error.rs`, `src/lib.rs`, `src/main.rs`
- `src/ui/` — eframe app: `mod.rs` (state, locking, copies), `lock.rs`, `vault_view.rs` (side bar, list), `entry.rs`
  (details, editor), `pages.rs`, `dialogs.rs`, `install_prompt.rs`, `task.rs`, `theme.rs`, `icons.rs`, `widgets.rs`,
  `tests.rs`
- `installer/seepass.iss` — Inno Setup script. **Never change its AppId.**

## Security rules

- **The vault format is frozen**: existing vaults must keep opening. Format changes need a version field bump and a
  migration path, plus tests that open the old format.
- Never log, print, or put in an error message any password, master key, or decrypted field. Zeroize secrets.
- **No network code at all.** SeePass doesn't even check for updates: running a newer download is the update
  (`src/install.rs`). Don't add HTTP dependencies.
- Clipboard copies of secrets must keep their auto-clear. All copies, egui's own included, go through `ClipboardGuard`.
- Secret text fields keep no undo history, and text-field state is wiped on every screen change.
- Tests use generated throwaway vaults only; never commit a real vault.
- Look: the design language of the fast-apps suite (`#0a0c11`/`#f3f5f9`, accent `#2d6fe8`, flat borderless cards, side
  bar, line icons), dark/light, Segoe UI from the Windows fonts folder, in `src/ui/theme.rs`.
- The window stays egui with the system title bar. GPUI was considered (2026-11) and **not** adopted: gpui 0.2.2
  links a full HTTP/TLS client (`zed-reqwest`) into the binary, which the "no network code" rule forbids.

## Releases

The convention shared by every Akulav app, in [docs/RELEASING.md](docs/RELEASING.md): SemVer, one version file,
`CHANGELOG.md` with `## [X.Y.Z] - YYYY-MM-DD` sections, a release commit `vX.Y.Z: <summary>` tagged `vX.Y.Z`.
Pushing the tag runs `.github/workflows/release.yml`: `ci.yml` again (its build jobs leave the release files as
artifacts), then a release with `seepass-X.Y.Z-windows-x64-setup.exe`, `seepass-X.Y.Z-linux-x64` and
`seepass-X.Y.Z-SHA256SUMS.txt` (also covering the source archives).
A push to `main` only runs `ci.yml`. `bash .github/scripts/version.sh` (the same in every repository) checks the
version file against the changelog; with a tag it prints that version's notes.
SeePass has no updater (no network code), but the names stay fixed so links and scripts keep working.

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships. It is local only (`graphify-out/` is git-ignored).

Rules:
- When graphify-out/graph.json exists, run `graphify query "<question>"` before your first grep, search or source-file read for a codebase question, and put this rule in every subagent prompt that explores code. Read raw files only for lines the graph or an earlier read already located. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost). If graphify-out/ is missing, rebuild it the same way.
