# Changelog

All notable changes to SeePass are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and SeePass uses
[Semantic Versioning](https://semver.org/). The release workflow publishes the
section of the tagged version as that release's notes.

## [Unreleased]

## [8.8.0] - 2026-12-27

### Security

- The master password could be brought back on the lock screen with Ctrl+Z and read with the eye button, because the text field kept an undo history. Secret fields keep none now, and what fields remember is wiped on every screen change.
- After changing the master password (or strengthening the vault), the previous version in `vault.seepass.bak` still opened with the old password. It is re-encrypted too now.
- Auto-lock could be skipped after the computer woke up: the first mouse move counted as activity before the idle time was checked.
- Text copied with Ctrl+C from a field or a selection was never cleared and reached the Windows clipboard history. Every copy goes through the same timed, private clipboard now.
- If another program was using the clipboard when a copied password was due to be cleared, it stayed there. SeePass tries again until it works.
- The button that opens an entry's website only opens `http` and `https` addresses, not files or other programs.
- A backup needs a password as strong as a master password (it was: any 10 characters), and backups of old vaults use this computer's stronger key settings.
- Updated `serde_json` and `url`, which had published advisories.

### Added

- A side bar with All entries, Favorites and To check (reused or old passwords), the generator, vault and backup, settings and about.
- Theme: follow the system, light or dark.
- When the vault file is missing but its previous version is there, the first screen offers to restore it.

### Changed

- A completely new look, the one of the fast-apps suite: flat cards, a side bar, line icons, a title bar in the app's colour.
- Locking or closing with an unsaved entry keeps the changes as a separate "(draft)" entry instead of dropping them.
- When another window or a synced folder changed the vault file, the changes are merged. If its master password was changed there, SeePass refuses to overwrite it.

### Fixed

- When a save failed, the app went on as if it had worked: a deleted entry stayed gone and a new master password looked active. The change is undone now and the error is shown.
- Creating a vault next to a leftover `vault.seepass.bak` replaced that last copy. It is kept as `vault.seepass.bak.old`.
- A backup could be exported over the open vault itself.
- Ctrl+C copies the selected entry's password, as documented.
- Esc with unsaved changes asks before discarding, and Enter on a focused Cancel button cancels instead of deleting.
- The dark theme on a light Windows showed partly light controls.
- A wrong current master password says so, instead of "key derivation failed".
- Linux: an install folder with a `%` in its name works in the app menu.

## [8.7.0] - 2026-12-22

### Changed

- Release files are named the same way in every Akulav project: `seepass-X.Y.Z-windows-x64-setup.exe`, `seepass-X.Y.Z-linux-x64` and `seepass-X.Y.Z-SHA256SUMS.txt`. SeePass never goes online, so nothing depends on the old names: run a newer setup or program to update, as before.

### Removed

- macOS builds: releases are for Windows and Linux only. Installed macOS copies keep working.

## [8.6.1] - 2026-12-21

### Added

- [docs/API.md](docs/API.md): the full API reference (vault file format, backups, settings, command line).
- [docs/RELEASING.md](docs/RELEASING.md): versions, the changelog and how a tag becomes a release with checksums.

### Changed

- Releases follow the convention shared by every Akulav app ([docs/RELEASING.md](docs/RELEASING.md)): pushing a `vX.Y.Z` tag publishes the release (a push to `main` only runs the checks), and `SHA256SUMS.txt` now also lists the SHA-256 of the source archives. The workflows are `ci.yml` (checks and builds) and `release.yml`. The release file names are unchanged, so installed copies keep updating.
- Links point at the repository's current name, `Akulav/seepass`.

## [8.6.0] - 2026-12-13

### Changed
- New look, in the colours shared by Akulav's apps (dark `#0a0c11`, light
  `#f4f6fa`, accent `#2d6fe8`): cards with hairline borders, 34 px controls,
  10 px / 16 px corners, one blue button per screen.
- Search sits centred in the top bar; New is the main action on the right.
- Entry details are centred: avatar, title, then Star / Edit / Delete as equal
  buttons, and all fields in one card with the Copy buttons lined up.
- The editor puts the form in one card with aligned fields; Cancel and Save
  sit bottom right.
- Lock and setup screens are one centred card with the logo inside.
- Settings use a segmented tab control and right-aligned controls; "Lock when
  minimized" is a switch.
- Dialogs and the generator have more padding and right-aligned buttons; the
  strength meter has five segments.
- Thinner status bar with a coloured lock-state dot.

## [8.5.0] - 2026-11-29

### Security
- **Key derivation tuned to your computer.** New vaults, new master passwords and backups made after a password change
  get Argon2id settings measured on this machine (~0.75 s per unlock, ~2 s with "extra strong"): as much memory as
  fits, at least 3 passes, never weaker than before and never more than 1/8 of the RAM. On a typical desktop that is
  512 MiB × 4 passes instead of 64 MiB × 3, so every guess costs an attacker over 10× more. **Existing vaults open
  exactly as before** (their settings are stored in the file); Settings → General offers **Strengthen…** to re-key
  one with the same master password.
- **Lock when minimized** (on by default): minimizing the window locks the vault and clears a copied secret at once.
- **Crash-safe saves, all the way down:** the `.bak` copy of the previous vault is now written atomically too (a crash
  during the copy could leave a torn backup), the final rename is flushed to disk (`MOVEFILE_WRITE_THROUGH` on
  Windows, a folder fsync on Linux/macOS), and new vault, backup and settings files are created readable only by you
  (0600) on Linux/macOS.
- **Fewer stray copies of secrets in memory:** the vault is serialized into one exactly sized, wiped-on-drop buffer
  (growing a buffer used to leave unwiped copies behind), and search no longer leaves lowercase copies of entry text.
- **Secrets can't leak through debug output:** entries and vault data print `<redacted>` instead of their fields.
- The clipboard's memory of what was copied is a SHA-256 over a random per-run salt, not a plain hash that could be
  matched against a list of common passwords.

### Changed
- **The look of Akulav's other apps** (AutoNode, AkulavBox): blue-black or blue-grey layers, the #2d6fe8 accent,
  10 px controls and 16 px cards, in dark and light. The window keeps the system's own title bar.

### Added
- A test that opens a vault written by 8.4.0 (`tests/fixtures/vault-8.4.0.seepass`), saves it and opens it again, so
  the file format can't break unnoticed.

## [8.4.0] - 2026-11-22

### Changed
- **Settings is a page, not a pop-up window:** it opens in the main area with three tabs (General, Backup, Vault file),
  every setting on its own row with its control lined up on the right. Picking an entry or pressing New leaves it.
- **Centred entry details and editor:** they sit in a centred column instead of stretching across a wide window.
- **Tidier buttons:** the toolbar toggles, show/hide and generate buttons, and the website's Open button are now
  framed buttons of the same height, lined up with the Copy buttons.
## [8.3.0] - 2026-11-21

### Changed
- **New look:** Windows 11's style in both themes: a flat window background, card layers with hairline borders,
  the Windows accent blue for the main button, 4 px controls and 8 px cards, and Segoe UI (Cascadia Mono for
  passwords) read from Windows' own fonts. Other systems keep egui's fonts. Nothing is downloaded.
- The repository is now `Akulav/seepass`.

### Removed
- **Import from SeePass 7** and the 7.x C# source it was based on (with its bundled SQLite and old-crypto
  dependencies). To bring a 7.x vault over, install 8.2.1, import there, then update.
- Moving a vault and settings from the per-user folders of versions before 8.2 into the install folder. Update to
  8.2.1 first if you still have them there.
- The unused Debian packaging metadata and the leftover `.desktop` / 512 px icon files.

## [8.2.1] - 2026-11-20

### Removed
- The old 7.x installer project (`legacy/SeePassInstaller`) and the prebuilt binaries it carried (the 7.x program,
  SQLite, Newtonsoft.Json and FontAwesome DLLs). The 7.x source in `legacy/PasswordManager` stays for reference and
  for the import of old vaults.

## [8.2.0] - 2026-11-12

### Added
- **One file per system that installs and updates itself**, like the other Akulav apps: `SeePass-setup.exe`
  (Windows), `SeePass-linux-x64` and `SeePass-macos-arm64`. Windows asks for the install folder once; Linux and
  macOS offer to install themselves into a folder you pick (with an app-menu entry and `seepass` command, or
  `SeePass.app`), or *Just run it*. To update, run the newer file: it installs into the same folder. SeePass still
  never touches the network.
- `--here`, `--portable` (or `portable.txt` next to the program) and `--uninstall`.

### Changed
- **Your vault and settings now live in the install folder**, not in `%APPDATA%`, `~/.local/share` or
  `~/Library/Application Support`. An 8.0 / 8.1 vault (with its `.bak`) and settings are moved in on the first start
  of the installed copy, also when the install folder is on another drive (copied, checked, then removed).
- The SeePass 7 importer works on its temporary copy in SeePass's own folder instead of the system temp folder.
- One build workflow: every push is checked and built for all three systems. The `.zip`, bare `.exe`, `.tar.gz`
  and `.deb` downloads are replaced by the three files above.
- New README in the same style as the other Akulav apps.

## [8.1.0] - 2026-11-03

A UI overhaul. Vaults stay compatible both ways: 8.0 opens 8.1 vaults and ignores the new fields.

### Added
- **Favorites.** Star an entry (button or `S`) to pin it to a "Favorites" section at the top.
- **Reused-password warning** on the entry page and live in the editor.
- **Password age.** SeePass tracks when each password last changed and suggests
  rotating ones older than a year.
- **Undo delete.** A deleted entry can be restored for 10 seconds.
- **Unsaved-changes guard.** Leaving the editor with edits asks before discarding them.
- **Sort** the list A–Z or by most recently edited.
- **Keyboard navigation:** ↑/↓ move through the list, `E`/Enter edits, Ctrl+C copies
  the password, Ctrl+B copies the username, `Del` deletes.
- **Status bar countdowns** for auto-lock and clipboard clearing.
- A "N failed attempts" counter on the lock screen.
- Headless UI tests (`egui_kittest`) covering setup, unlock, details, editing,
  discard, generator, delete/undo, settings and lock. They can also render screenshots.
- Debug builds only: `SEEPASS_DEV_PASSWORD` auto-unlocks, for UI work.

### Changed
- New look: colored avatar initials, card-style entry pages with strength pills,
  rounded widgets, and a refined dark and light palette.
- Entry list rows show title and username with clear selection and hover states.
  They are also exposed to screen readers.
- The editor uses a single-column form with labels above the fields and a live avatar preview.
- The generator puts the password first and colors the entropy readout.
- The settings window is grouped into sections, scrolls on small screens, and has a Dark/Light toggle.
- The empty vault shows clear first steps (add, import backup, import from SeePass 7).
  A non-empty vault shows a shortcut cheat-sheet.
- `demo_vault` example now includes a favorite, a reused password and an old password.
- New app icon and branding (an eye with a keyhole) replacing the third-party shield icon,
  and a matching indigo/cyan accent color.
- Redesigned unlock and setup screens: the app icon, a framed card and a filled primary button.
- The window opens centered and slightly larger (1040x680), and identifies itself as
  `seepass` so Linux desktops show the right icon.

### Fixed
- Releases are published automatically: every push to `main` whose `Cargo.toml` version
  has no GitHub release yet builds and publishes one (bare `8.1.0` tags also work now).

### Added (packaging)
- Linux `.deb` package with a desktop entry and icon, alongside the `.tar.gz`. The
  `.tar.gz` now also contains `seepass.desktop` and `seepass.png`.

## [8.0.0] - 2026-11-03

A complete rewrite in Rust. The 7.x C# code is kept under `legacy/` for reference.

### Security
- New single-file vault: **Argon2id** key derivation (64 MiB / 3 passes by
  default, 256 MiB optional) and **XChaCha20-Poly1305** authenticated encryption.
  The header (format version, KDF params, salt, nonce) is authenticated too, so
  tampering is detected rather than silently decrypting to garbage.
- A fresh random nonce on every save. 7.x reused one key and IV for every field
  it ever encrypted, so identical passwords produced identical ciphertext.
- Secrets are wiped from memory (`zeroize`) when the vault locks or the app exits.
- Copied passwords are cleared from the clipboard after 20 s (configurable). On
  Windows they are also kept out of clipboard history (Win+V) and cloud sync.
- Auto-lock after 5 minutes of inactivity (configurable). The vault locks in
  place; 7.x restarted the whole application.
- Master passwords are scored with zxcvbn, and weak ones are rejected.
  `Password1234` passed the 7.x rules; it is refused now.
- Hostile vault headers (huge Argon2 memory requests) are rejected before any
  work is done.
- No SQL, so there is no SQL built from string concatenation.

### Added
- Edit entries (7.x could only add and delete), plus website and notes fields.
- Instant search across title, username, website and notes.
- Password generator (OS CSPRNG, character classes, look-alike filter, entropy estimate).
- Password strength meter with crack-time estimate.
- Change master password.
- Encrypted backup export with its own password, and import that merges by entry id.
- One-click import from SeePass 7.x (data folder or exported `data.zip`), checked
  against vectors produced by the original .NET code.
- Automatic previous-version backup (`vault.seepass.bak`) and atomic saves.
- Linux and macOS builds.
- Keyboard shortcuts: Ctrl+N new, Ctrl+F search, Ctrl+S save, Ctrl+L lock.

### Changed
- Data lives in the per-user profile (`%APPDATA%\SeePass` on Windows). No
  administrator rights, no `C:\PasswordManager`, no installer needed.
- One portable executable, with no DLLs to keep beside it.
- Unlocking needs only the master password. The 7.x username and PIM are
  replaced by tunable Argon2id cost.

### Removed
- The "integrity check" that compared the executable's MD5 with a hash
  downloaded from the same GitHub repo. Releases now publish `SHA256SUMS.txt`.
- The "secure erase" overwrite loop. On SSDs and journaling filesystems it
  never guaranteed anything. With authenticated encryption, deleting the
  file is enough: without the password the data cannot be read.
- The SeePass installer.

## [7.1.1]

Last C# / WinForms release. See `legacy/`.

[Unreleased]: https://github.com/Akulav/seepass/compare/v8.6.1...HEAD
[8.6.1]: https://github.com/Akulav/seepass/releases/tag/v8.6.1
[8.6.0]: https://github.com/Akulav/seepass/releases/tag/v8.6.0
[8.1.0]: https://github.com/Akulav/seepass/releases/tag/v8.1.0
[8.0.0]: https://github.com/Akulav/seepass/blob/main/CHANGELOG.md#800---2026-11-03
