# Security design

This page explains what SeePass protects against, how, and where its limits are.
If you find a problem, please open a private security advisory on GitHub
(**Security → Report a vulnerability**) rather than a public issue.

## Threat model

**SeePass is designed to protect you when someone gets a copy of your vault file**:
a stolen laptop or USB stick, a leaked backup, a synced folder, a curious
person with access to your disk. With a strong master password, the file alone
reveals nothing useful: not the entries, how many there are, or which sites
they belong to.

**It also limits exposure while you use it.** Secrets are wiped from memory on
lock and exit, the clipboard is cleared after a copy, and the vault auto-locks
when you're idle.

**It cannot protect you from malware already running as your user** while the
vault is unlocked. A keylogger can capture the master password. A process
that can read SeePass's memory can read decrypted entries. No password manager
fully solves this, and SeePass does not claim to.

Out of scope:
- A compromised OS or hardware.
- A weak master password. SeePass enforces a minimum, but Argon2 only slows
  guessing down; it does not stop it.
- Shoulder-surfing and screen recording.
- Copies the GUI toolkit (egui) makes of text while you type. These are not
  zeroized. They live only in process memory and are gone when the process exits.
  What the toolkit *remembers* about a field is dropped: secret fields keep no undo
  history, and the state of every text field is wiped on each screen change, so
  Ctrl+Z on the lock screen brings nothing back.

## Cryptography

| Purpose | Algorithm | Parameters |
|---|---|---|
| Password → key | Argon2id (v1.3) | tuned per computer (see below), never less than 64 MiB × 3 passes × 1 lane; 16-byte random salt |
| Encryption + integrity | XChaCha20-Poly1305 | 256-bit key, 192-bit random nonce per save, 128-bit tag |
| Random numbers | OS CSPRNG (`getrandom`) | salts, nonces, entry ids, generated passwords |

All primitives come from the audited [RustCrypto](https://github.com/RustCrypto)
crates. SeePass does not implement any cryptography of its own.

### Key-derivation settings, tuned per computer

Memory is what makes Argon2 expensive on GPUs, so SeePass spends as much of it as the
time budget allows. When it creates a vault, sets a new master password or strengthens
a vault, it times one 32 MiB pass of Argon2id (about 10–50 ms) and picks the largest of
1 GiB / 512 / 256 / 128 / 64 MiB that still allows **at least 3 passes** within
**~0.75 s** (~2 s for "extra strong"), up to 8 passes, and never more than **1/8 of the
computer's RAM**. The result is never weaker than 64 MiB × 3 (8.4's default; "extra
strong" never below 8.4's 256 MiB × 4).

| Computer (measured) | Default | Extra strong |
|---|---|---|
| Fast desktop, 2026 (64 MiB × 3 took 0.06 s) | 512 MiB × 4 (0.71 s) | 1 GiB × 5 (1.85 s) |
| Slow or low-RAM machine | at least 64 MiB × 3 | at least 256 MiB × 4 |

The chosen settings are written into the vault's header, as always, so a vault opens with
the settings it was made with on any computer. A vault created on a slow machine keeps its
cheaper settings until you use **Vault and backup → Strengthen**, which re-encrypts it
with the same master password and this computer's settings (shown only when they are
stronger). Opening a strongly tuned vault on a much slower computer takes proportionally
longer.

### Vault file format (version 1)

```text
offset  size  field
0       8     magic "SEEPASS\0"
8       2     format version (u16 LE) = 1
10      4     Argon2id memory cost in KiB (u32 LE)
14      4     Argon2id passes (u32 LE)
18      4     Argon2id parallelism (u32 LE)
22      16    Argon2id salt
38      24    XChaCha20 nonce
62      n+16  ciphertext of the JSON payload || Poly1305 tag
```

The **whole 62-byte header is authenticated** as associated data. Changing the
version, KDF parameters, salt or nonce makes decryption fail, exactly as
changing the ciphertext does. Before running Argon2, the reader rejects
parameters above 2 GiB / 64 passes / 16 lanes, so a hostile file can't make
SeePass exhaust memory.

The decrypted payload is JSON:

```json
{ "entries": [ { "id": "…", "title": "…", "username": "…", "password": "…",
                 "url": "…", "notes": "…", "created": 1762128000, "updated": 1762128000 } ] }
```

Wrong password and corrupted file are deliberately indistinguishable:
both give "wrong master password, or the vault file is corrupted".

### Saving

Each save re-encrypts the whole payload with a fresh nonce, writes it to a
new temporary sibling file (random name, created exclusively; mode 0600 on
Linux), `fsync`s it, and renames it over the vault. The rename itself is
made durable: `MoveFileExW(MOVEFILE_WRITE_THROUGH)` on Windows, an `fsync` of the
folder on Linux. A crash or power loss during a save leaves either the old
vault or the new one, never half of each. Before replacing the vault, the
previous version is written to `vault.seepass.bak` the same atomic way. That copy
is encrypted the same way. When the key changes (a new master password, or
Strengthen), the `.bak` is re-encrypted with the new key as well, so the old
password opens neither file. Copies made elsewhere (backups, sync history) keep
the password they were made with.

If a save fails, the change is undone in memory too, so the app never shows
something that isn't on disk. Before each save SeePass checks whether the file was
changed by another window or a synced folder. Those changes are merged; if the
file no longer opens with this key, the save is refused rather than overwriting it.

Creating a vault where only a `.bak` is left moves that file to
`vault.seepass.bak.old` instead of replacing it.

Vaults written by older versions keep opening: `tests/compat.rs` opens a vault
written by 8.4.0, saves it and opens it again on every test run.

### Settings

`settings.json` (theme, auto-lock and clipboard timers, a custom vault path) is
**not** encrypted, so the lock screen can apply your theme before unlock. It
holds no secrets.

## Memory hygiene

- The derived key is held in a `Zeroizing<[u8; 32]>` and overwritten on drop.
- Entries derive `ZeroizeOnDrop`, so locking (which drops the whole unlocked
  vault) overwrites every title, username, password and note.
- Password input buffers, decrypted plaintext and generated passwords are
  `Zeroizing` too.
- The JSON payload is serialized into a single buffer sized exactly in advance
  (a first pass only counts bytes), so no reallocation leaves an unwiped copy of
  the plaintext behind. Search compares wiped-on-drop lowercase copies.
- `Entry` and `VaultData` print `<redacted>` for every secret field in debug
  output, so no `{:?}` anywhere can leak one into a log or a crash message.
- Argon2 and file I/O run on a worker thread, so the UI never freezes while
  deriving a key.

## Clipboard

Copying a secret stores a SHA-256 of what was copied. When the timer fires
(20 s by default), SeePass clears the clipboard **only if it still holds that
value**, so something you copied afterwards is left alone. The hash covers a
random per-run salt plus the text, so it can't be looked up in a list of common
passwords. On Windows, the copy is flagged to stay out of clipboard history
(Win+V) and cloud clipboard sync; on Linux, it carries the hint clipboard managers
use to skip passwords. The clipboard is also cleared on lock and on exit. If another
program holds the clipboard at that moment, SeePass tries again.

This covers **every** copy, including Ctrl+C on text selected in a field.

## Locking

The vault locks after the idle time you choose (5 minutes by default), when you
press Ctrl+L, and (by default) **as soon as the window is minimized**. Locking
drops the unlocked vault, which wipes the key and every entry, and clears a
secret you copied.

The idle time is checked before new input counts as activity, so waking the
computer after the time has passed locks the vault first. An entry with unsaved
changes is saved, encrypted, as a separate "(draft)" entry before locking.

## Website addresses

An entry's website opens in the browser only if it is an `http` or `https`
address. `file:` and the schemes of other programs are never launched, since an
entry can come from a backup someone else made.

## Master password policy

New master passwords need at least 10 characters and a
[zxcvbn](https://github.com/dropbox/zxcvbn) score of 3 or higher ("strong").
This rejects keyboard walks, dictionary words with digits stuck on, and the
like, which character-class rules let through. The same rule applies to the password
of an exported backup.

## What 7.x did and why it changed

See the "Security" and "Removed" sections of the [changelog](../CHANGELOG.md#800---2026-11-03).
In short, 7.x had no integrity protection. It used one fixed key/IV pair for
every field, its derivation was 1000 rounds of PBKDF2-SHA1, it stored the
"vector" through a lossy text encoding, and it needed administrator rights.
The 7.x importer shipped up to 8.2.1; it was removed in 8.3.0 along with the 7.x source code.
