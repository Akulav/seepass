# API reference

SeePass is an offline password manager: **it never touches the network**, has no server, no account, no sync and no
update check (running a newer download is the update). So its interfaces are the ones that outlive a version: the
**vault file format**, the **backup and merge** rules, the **settings file**, the **command line** and the
**environment variables**. This page documents each: what it does, how and why. The security reasoning behind the
format (threat model, Argon2id tuning, memory hygiene, clipboard, locking) is in [security.md](security.md).

| Interface | Where |
|---|---|
| [Vault file format](#vault-file-format) | `src/crypto.rs`, `src/vault.rs` |
| [Saving and the `.bak` copy](#saving) | `src/vault.rs` |
| [Backups and merging](#backups-and-merging) | `src/vault.rs` |
| [Settings and other files](#files) | `src/settings.rs`, `src/install.rs` |
| [Command line](#command-line) and [environment variables](#environment-variables) | `src/main.rs`, `src/install.rs` |
| [Release files](#release-files) | `.github/workflows/release.yml` |

---

## Vault file format

`vault.seepass`, format version 1. All integers little-endian.

```text
offset  size  field
0       8     magic "SEEPASS\0"
8       2     format version (u16) = 1
10      4     Argon2id memory cost in KiB (u32)
14      4     Argon2id passes (u32)
18      4     Argon2id parallelism (u32)
22      16    Argon2id salt
38      24    XChaCha20-Poly1305 nonce
62      n+16  ciphertext of the JSON payload || 16-byte Poly1305 tag
```

**How it is read:** the magic and version are checked; the Argon2id parameters are rejected above 2 GiB, 64 passes or
16 lanes (so a crafted file can't make SeePass exhaust memory before the tag is checked); the key is derived from the
master password with those parameters and the salt; the payload is decrypted with the **whole 62-byte header as
associated data**. Why: changing the version, the KDF parameters, the salt or the nonce then fails decryption exactly
like changing the ciphertext, so the header can't be downgraded. A wrong password and a corrupted file give the same
error on purpose.

**Why the parameters are in the file:** they are tuned per computer when the vault is created or strengthened (never
less than 64 MiB × 3 passes; see security.md), and a vault must open anywhere with the settings it was made with.

The decrypted **payload** is JSON:

```json
{ "entries": [ {
  "id": "…", "title": "…", "username": "…", "password": "…", "url": "…", "notes": "…",
  "created": 1762128000, "updated": 1762128000, "password_changed": 1762128000, "favorite": false
} ] }
```

| Field | Meaning |
|---|---|
| `id` | Random id, the identity of an entry across copies of a vault (merging uses it) |
| `title`, `username`, `password`, `url`, `notes` | The entry's text |
| `created`, `updated` | Unix seconds; `updated` decides which copy wins in a merge |
| `password_changed` | Unix seconds of the last password change; `0` in vaults from 8.0 means unknown (the app then uses `created`) |
| `favorite` | Pinned to the top of the list |

Every field has its own default, so vaults written by older versions open: `tests/compat.rs` opens a vault written by
8.4.0, saves it and opens it again on every test run.

## Saving

Every save re-encrypts the whole payload with a **fresh random nonce** and writes it atomically: a new temporary
sibling file (random name, created exclusively, mode 0600 on Linux), `fsync`, then a rename over the vault,
made durable with `MoveFileExW(MOVEFILE_WRITE_THROUGH)` on Windows or an `fsync` of the folder elsewhere. A crash or
power loss leaves the old vault or the new one, never half of each.

Before replacing the vault, the **previous version** is written to `vault.seepass.bak` the same way. It is the same
encrypted file one generation back, so a bad save or a mistaken delete can be undone by opening it. A failure to write
the `.bak` doesn't stop the save. After a change of the key, the `.bak` is re-encrypted with the new one.

If the file on disk is no longer the one SeePass last read or wrote, its entries are merged first (as below); if it
doesn't open with the current key, the save is refused.

## Backups and merging

- **Export backup** writes a normal vault file with **its own password** (chosen at export, as strong as a master password),
  using the current vault's KDF parameters or this computer's recommended ones, whichever are stronger. Because it is an ordinary vault, it can be opened directly as well as merged.
- **Merge** reads any vault file (a backup, or a copy from another computer) with its password and folds its entries
  in: unknown `id`s are added; for an `id` both have, the copy with the newer `updated` wins; the rest are counted as
  unchanged. The vault is saved only when something was added or updated, and the counts are shown. Why by `id` and
  `updated`: two computers can edit different entries of copies of one vault and be merged without losing either side.

## Files

All in one folder: the install folder when installed, else next to the program (`data_root()`), never the system's
per-user app-data folders.

| File | Contents |
|---|---|
| `vault.seepass` | The vault (above), unless `vault_path` points elsewhere |
| `vault.seepass.bak` | The previous generation of the vault, encrypted |
| `vault.seepass.bak.old` | A `.bak` that was left without its vault when a new vault was created there |
| `settings.json` | `dark_mode`, `follow_system` (default false; true = the system's theme instead of `dark_mode`), `auto_lock_secs` (default 300; 0 = never), `clipboard_clear_secs` (default 20; 0 = never), `lock_on_minimize`, `vault_path` (a custom vault location). **Not encrypted**, so the lock screen can apply the theme before unlock; it holds no secrets |
| `portable.txt` | If present next to the program, SeePass runs portable (data next to it, never offers to install) |

## Command line

| Argument | Effect |
|---|---|
| `<path>` or `--vault <path>` | Open that vault file instead of the default (e.g. a vault on a USB stick) |
| `--portable` | Keep data next to the program and never offer to install (same as `SEEPASS_PORTABLE` or `portable.txt`) |
| `--here` | Linux: run without offering to install, this once |
| `--installed` | Set by the setup / self-installer after a fresh install |
| `--uninstall` | Linux: remove the installed app (Windows uses its uninstaller) |

## Environment variables

| Variable | Effect |
|---|---|
| `SEEPASS_HOME` | Use this folder for the vault and settings (tests, a second vault) |
| `SEEPASS_PORTABLE` | Same as `--portable` |
| `SEEPASS_DEV_PASSWORD` | Debug aid: typed into the lock screen once at start. Never set it on a real vault |
| `SEEPASS_UI_SNAPSHOTS=<dir>` | UI tests render each step to a PNG there (how the screenshots are made) |

## Release files

SeePass never checks for updates itself; the names stay fixed anyway so links and scripts keep working.

| File | System |
|---|---|
| `seepass-X.Y.Z-windows-x64-setup.exe` | Windows x64: Inno Setup; asks for the folder once, a newer setup reuses it |
| `seepass-X.Y.Z-linux-x64` | Linux x64: the program; it installs itself into a folder you pick, and a newer one updates it |
| `seepass-X.Y.Z-SHA256SUMS.txt` | SHA-256 of both and of the source archives (`seepass-X.Y.Z.zip`, `.tar.gz`): check a download before trusting it with your passwords |

How releases are made: [RELEASING.md](RELEASING.md).
