# Architecture

SeePass is one Cargo package with a **library** (`src/lib.rs`, all logic, no UI)
and a **binary** (`src/main.rs` + `src/ui/`, the egui desktop app). Keeping the
logic in the library means every security-relevant code path is unit-tested
without a window.

```text
src/
├── lib.rs          crate root, re-exports Error/Result, VERSION
├── crypto.rs       vault file format: Argon2id + XChaCha20-Poly1305, header parsing, KDF tuning
├── vault.rs        Vault (unlocked state), Entry, atomic + durable save, rollback, .bak, backups, merge, destroy
├── clipboard.rs    ClipboardGuard (timed, ownership-checked clearing, salted fingerprint)
├── generator.rs    CSPRNG password generator + entropy estimate
├── strength.rs     zxcvbn wrapper, master-password policy
├── settings.rs     non-secret Settings (JSON) + AppPaths (in the install folder)
├── install.rs      install folder, self-install (Linux)
├── error.rs        Error enum (thiserror)
├── main.rs         window setup, CLI args
└── ui/
    ├── mod.rs      App: screen state machine (Setup → Locked ⇄ Unlocked), auto-lock, copies, notices
    ├── lock.rs     first-run setup (and restore) and unlock screens
    ├── vault_view.rs  side bar, tool bar, entry list, keyboard shortcuts
    ├── entry.rs    entry details and editor
    ├── pages.rs    generator, vault and backup, settings, about
    ├── dialogs.rs  modal dialogs (discard, delete, change password, backup)
    ├── install_prompt.rs  install / update question (Linux)
    ├── theme.rs    colours, sizes and fonts of the fast-apps suite, dark/light, title bar colour
    ├── icons.rs    line icons, drawn
    ├── widgets.rs  buttons, cards, switches, secret field, strength meter
    ├── task.rs     Task<T>: run slow work on a thread, poll it from the UI
    └── tests.rs    headless UI tests (egui_kittest), optional screenshot rendering
examples/demo_vault.rs         creates a vault with fake data for UI testing
tests/compat.rs                opens tests/fixtures/vault-8.4.0.seepass (written by 8.4.0): the format must not break
```

## Screen state machine

```text
          no vault file                 unlock ok
 start ──────────────────▶ Setup ──────────────────────┐
   │                         ▲  create ok              ▼
   │  vault file exists      │                      Unlocked
   └──────────────────▶ Locked ◀──── lock / auto-lock ─┘
                              ◀──── "delete vault" goes to Setup
```

`App` owns a `Screen` enum. Each screen's `show` function returns an optional
`Next` transition, and `App::update` applies it after drawing. Leaving
`Unlocked` drops the `Vault`, which zeroizes the key and all entries, so
"locking" has no separate cleanup path that could be forgotten.

## Slow work off the UI thread

Argon2id takes roughly 0.3 to 2 s by design. Unlock, create, change password,
and backup export/import each run in a `Task<T>`: a thread plus
an `mpsc` channel, which wakes egui when done. The UI shows a spinner, keeps
repainting, and disables the buttons that would start a second task.

## Editor guard and undo

`Unlocked::request(Nav)` is the only way to leave the current view (select
another entry, start a new one, cancel). If the editor's draft differs from the
copy taken when editing started, it opens a "Discard changes?" dialog instead.
Locking never waits for an answer: it saves the changes as a separate
"(draft)" entry and locks at once. Deleting uses
`Vault::remove`, which hands the entry back. It is kept for 10 s for
`Vault::restore`, then dropped, which zeroizes it.

## Debug-only helpers

`SEEPASS_DEV_PASSWORD` auto-submits the lock screen. The code is inside
`#[cfg(debug_assertions)]`, so release binaries don't contain it.

## Testing

- `cargo test` runs about 40 unit tests: crypto round-trips and tamper detection,
  KDF parameter limits, vault CRUD and persistence, the check that no plaintext
  reaches disk, rollback of failed saves, changes from another window, change
  password, backup/merge semantics, generator guarantees,
  strength policy, settings.
- `src/ui/tests.rs` drives the **real app** headlessly through egui's
  accessibility tree with `egui_kittest`. It clicks buttons, types text and
  presses keys, then asserts on what is on screen. It covers setup validation,
  wrong password, unlock, favorites section, reuse warning, edit + discard
  guard, new entry persisted to disk, delete + undo, settings, lock (nothing left
  to undo in the password field, drafts kept), and the light theme. It needs no window or GPU, so it runs in CI. With
  `SEEPASS_UI_SNAPSHOTS=<dir>` each step is also rendered to PNG with wgpu.
  The README screenshots come from there.

- CI runs clippy with `-D warnings`, rustfmt, and the tests on Windows and
  Linux, and also checks the build without default features.
