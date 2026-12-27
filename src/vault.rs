//! The unlocked vault: entries in memory plus the key needed to write them back.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::crypto::{self, KdfParams, MasterKey};
use crate::error::{Error, Result};

// Defaults are per field: a container-level `#[serde(default)]` would move
// fields out of a `Drop` type, which zeroize-on-drop forbids.
// `Debug` is written by hand below so a stray `{:?}` can never print a secret.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Entry {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub notes: String,
    /// Unix seconds.
    #[serde(default)]
    pub created: u64,
    /// Unix seconds; used to resolve conflicts when merging backups.
    #[serde(default)]
    pub updated: u64,
    /// Unix seconds of the last password change (0 in vaults from 8.0 = unknown).
    #[serde(default)]
    pub password_changed: u64,
    /// Pinned to the top of the list.
    #[serde(default)]
    pub favorite: bool,
}

impl Entry {
    pub fn new() -> Self {
        // No `..Default::default()`: Entry implements Drop (zeroize-on-drop).
        let mut e = Self::default();
        e.id = new_id();
        e.created = now();
        e.updated = e.created;
        e.password_changed = e.created;
        e
    }

    /// When the password was last changed, falling back to creation time.
    pub fn password_age_secs(&self) -> u64 {
        let since = if self.password_changed > 0 { self.password_changed } else { self.created };
        now().saturating_sub(since)
    }

    pub fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        // The lowercase copies hold entry text too: wipe them as well.
        let q = Zeroizing::new(query.to_lowercase());
        [&self.title, &self.username, &self.url, &self.notes]
            .iter()
            .any(|f| Zeroizing::new(f.to_lowercase()).contains(q.as_str()))
    }

    /// The website as an address that is safe to hand to the browser: http or https only. An entry can come
    /// from somebody else's backup, and `file:` or an app's own scheme would start programs.
    pub fn web_address(&self) -> Option<String> {
        let url = self.url.trim();
        if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return None;
        }
        match url.split_once("://") {
            Some((scheme, rest)) => {
                let web = scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
                (web && !rest.is_empty()).then(|| url.to_string())
            }
            None => Some(format!("https://{url}")),
        }
    }
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("title", &"<redacted>")
            .field("username", &"<redacted>")
            .field("password", &"<redacted>")
            .field("url", &"<redacted>")
            .field("notes", &"<redacted>")
            .field("created", &self.created)
            .field("updated", &self.updated)
            .field("favorite", &self.favorite)
            .finish()
    }
}

#[derive(Default, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct VaultData {
    #[serde(default)]
    pub entries: Vec<Entry>,
}

impl std::fmt::Debug for VaultData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VaultData {{ {} entries }}", self.entries.len())
    }
}

/// Serialize the payload into one exactly sized, wiped-on-drop buffer. `serde_json::to_vec`
/// grows its `Vec` as it goes, and every reallocation leaves an unwiped copy of the
/// plaintext behind in freed memory.
fn to_json(data: &VaultData) -> Result<Zeroizing<Vec<u8>>> {
    struct Count(usize);
    impl Write for Count {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0 += b.len();
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    serde_json::to_writer(&mut count, data)?;
    let mut out = Zeroizing::new(Vec::with_capacity(count.0));
    serde_json::to_writer(&mut *out, data)?;
    debug_assert_eq!(out.len(), count.0, "the buffer never grew");
    Ok(out)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct MergeReport {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
}

pub struct Vault {
    path: PathBuf,
    key: MasterKey,
    data: VaultData,
    /// SHA-256 of the vault file as this window last read or wrote it, to notice changes made elsewhere.
    on_disk: Option<[u8; 32]>,
    revision: u64,
}

impl Vault {
    /// Create a new, empty vault at `path`. Refuses to overwrite an existing file.
    pub fn create(path: impl Into<PathBuf>, password: &str, params: KdfParams) -> Result<Self> {
        let path = path.into();
        if path.exists() {
            return Err(Error::AlreadyExists(path.display().to_string()));
        }
        // A copy without its vault may be all that is left of the old one. The first saves here would
        // replace it, so it steps aside.
        let copy = backup_path(&path);
        if copy.exists() {
            replace_durably(&copy, &set_aside_path(&path))?;
        }
        let key = MasterKey::derive_new(password, params)?;
        let mut vault = Self { path, key, data: VaultData::default(), on_disk: None, revision: 0 };
        vault.save()?;
        Ok(vault)
    }

    pub fn unlock(path: impl Into<PathBuf>, password: &str) -> Result<Self> {
        let path = path.into();
        let bytes = fs::read(&path)?;
        let (key, data) = open_sealed(&bytes, password)?;
        Ok(Self { path, key, data, on_disk: Some(fingerprint(&bytes)), revision: 0 })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Goes up with every change, so that what is worked out from the entries can be kept until then.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn kdf_params(&self) -> KdfParams {
        self.key.params()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.data.entries
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.data.entries.iter().find(|e| e.id == id)
    }

    /// Insert a new entry or replace the one with the same id, then persist.
    pub fn upsert(&mut self, mut entry: Entry) -> Result<()> {
        if entry.id.is_empty() {
            entry.id = new_id();
        }
        entry.updated = now();
        self.change(|data| match data.entries.iter_mut().find(|e| e.id == entry.id) {
            Some(existing) => {
                if existing.password != entry.password {
                    entry.password_changed = entry.updated;
                }
                *existing = entry;
            }
            None => {
                if entry.password_changed == 0 {
                    entry.password_changed = entry.updated;
                }
                data.entries.push(entry);
            }
        })
    }

    /// Change the entries and save. All or nothing: if saving fails, the entries in memory are what they
    /// were, so nothing looks saved (or deleted) that isn't.
    fn change<T>(&mut self, edit: impl FnOnce(&mut VaultData) -> T) -> Result<T> {
        let before = self.snapshot();
        let result = self.take_in_changes().and_then(|()| {
            let out = edit(&mut self.data);
            self.save().map(|()| out)
        });
        if result.is_err() {
            self.data = before;
        }
        result
    }

    /// Another SeePass window or a synced folder may have changed the file since it was read. Bring those
    /// changes in instead of writing over them. An entry deleted there but still open here stays.
    fn take_in_changes(&mut self) -> Result<()> {
        let bytes = match fs::read(&self.path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if self.on_disk == Some(fingerprint(&bytes)) {
            return Ok(());
        }
        let plaintext = crypto::open_with(&self.key, &bytes).map_err(|_| Error::ChangedElsewhere)?;
        merge_into(&mut self.data, serde_json::from_slice(&plaintext)?);
        Ok(())
    }

    pub fn set_favorite(&mut self, id: &str, favorite: bool) -> Result<()> {
        if self.get(id).is_none_or(|e| e.favorite == favorite) {
            return Ok(());
        }
        self.change(|data| {
            if let Some(e) = data.entries.iter_mut().find(|e| e.id == id) {
                e.favorite = favorite;
                e.updated = now();
            }
        })
    }

    /// How many *other* entries use the same (non-empty) password as `id`.
    pub fn reuse_count(&self, id: &str) -> usize {
        self.get(id).map_or(0, |e| self.count_with_password(&e.password, id))
    }

    /// How many entries other than `exclude_id` use `password` (empty never counts).
    pub fn count_with_password(&self, password: &str, exclude_id: &str) -> usize {
        if password.is_empty() {
            return 0;
        }
        self.data.entries.iter().filter(|e| e.id != exclude_id && e.password == password).count()
    }

    /// Put back an entry removed with [`Vault::delete`] (undo), keeping its
    /// original timestamps.
    pub fn restore(&mut self, entry: Entry) -> Result<()> {
        if self.get(&entry.id).is_none() {
            self.change(|data| data.entries.push(entry))?;
        }
        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> Result<bool> {
        self.remove(id).map(|e| e.is_some())
    }

    /// Delete an entry and hand it back (for undo).
    pub fn remove(&mut self, id: &str) -> Result<Option<Entry>> {
        if self.get(id).is_none() {
            return Ok(None);
        }
        self.change(|data| data.entries.iter().position(|e| e.id == id).map(|pos| data.entries.remove(pos)))
    }

    /// Re-key the vault with a new master password (and a fresh salt).
    pub fn change_password(&mut self, new_password: &str, params: KdfParams) -> Result<()> {
        self.set_key(MasterKey::derive_new(new_password, params)?)
    }

    /// Re-key with a key derived elsewhere (e.g. on a worker thread).
    ///
    /// The previous version (`.bak`) is re-encrypted too: the old password must not open anything any more.
    /// If saving fails, the vault keeps its old key, in memory as on the disk.
    pub fn set_key(&mut self, key: MasterKey) -> Result<()> {
        let before = self.snapshot();
        self.take_in_changes()?;
        let old = std::mem::replace(&mut self.key, key);
        if let Err(e) = self.save() {
            self.key = old;
            self.data = before;
            return Err(e);
        }
        let copy = backup_path(&self.path);
        let resealed = to_json(&self.data).and_then(|json| atomic_write(&copy, &self.key.seal(&json)));
        if resealed.is_err() && fs::remove_file(&copy).is_err() && copy.exists() {
            return Err(Error::OldCopyLeft(copy.display().to_string()));
        }
        Ok(())
    }

    /// Check `password` against what is on disk without touching this vault.
    pub fn verify_password(&self, password: &str) -> Result<()> {
        read_sealed(&self.path, password).map(|_| ())
    }

    /// A copy of the entries, e.g. for exporting on a worker thread.
    pub fn snapshot(&self) -> VaultData {
        VaultData { entries: self.data.entries.clone() }
    }

    /// Write an encrypted backup with its own password. The backup is a normal
    /// vault file, so it can also be opened directly.
    pub fn export_backup(&self, dest: &Path, password: &str) -> Result<()> {
        write_backup(dest, password, self.key.params(), &self.data)
    }

    /// Read a backup (or any other vault file) for merging.
    pub fn read_backup(src: &Path, password: &str) -> Result<VaultData> {
        read_sealed(src, password).map(|(_, data)| data)
    }

    /// Merge entries from another vault. Unknown ids are added; for known ids
    /// the more recently updated copy wins.
    pub fn merge(&mut self, other: VaultData) -> Result<MergeReport> {
        let news = other.entries.iter().any(|i| self.get(&i.id).is_none_or(|e| i.updated > e.updated));
        if !news {
            return Ok(MergeReport { unchanged: other.entries.len(), ..Default::default() });
        }
        self.change(|data| merge_into(data, other))
    }

    fn save(&mut self) -> Result<()> {
        let json = to_json(&self.data)?;
        let sealed = self.key.seal(&json);
        // Keep the previous generation around in case something goes wrong between now and the
        // next successful unlock. Written atomically too, so a crash mid-copy can't leave a torn
        // .bak behind; it's only a convenience, so a failure doesn't stop the save.
        if let Ok(previous) = fs::read(&self.path) {
            let _ = atomic_write(&backup_path(&self.path), &previous);
        }
        atomic_write(&self.path, &sealed)?;
        self.on_disk = Some(fingerprint(&sealed));
        self.revision += 1;
        Ok(())
    }
}

fn fingerprint(file: &[u8]) -> [u8; 32] {
    Sha256::digest(file).into()
}

fn merge_into(data: &mut VaultData, mut other: VaultData) -> MergeReport {
    let mut report = MergeReport::default();
    for incoming in other.entries.drain(..) {
        match data.entries.iter_mut().find(|e| e.id == incoming.id) {
            None => {
                data.entries.push(incoming);
                report.added += 1;
            }
            Some(existing) if incoming.updated > existing.updated => {
                *existing = incoming;
                report.updated += 1;
            }
            Some(_) => report.unchanged += 1,
        }
    }
    report
}

/// Whether `dest` is the vault at `path` or one of the copies SeePass keeps next to it. A backup must not be
/// written over those: it has a password of its own.
pub fn is_own_file(path: &Path, dest: &Path) -> bool {
    let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    [path.to_path_buf(), backup_path(path), set_aside_path(path)].iter().any(|p| real(p) == real(dest))
}

/// Bring back the vault from its automatic copy when the vault file itself is gone.
pub fn restore_previous(path: &Path) -> Result<()> {
    if path.exists() {
        return Err(Error::AlreadyExists(path.display().to_string()));
    }
    atomic_write(path, &fs::read(backup_path(path))?)
}

/// See [`Vault::export_backup`].
pub fn write_backup(dest: &Path, password: &str, params: KdfParams, data: &VaultData) -> Result<()> {
    let key = MasterKey::derive_new(password, params)?;
    let json = to_json(data)?;
    atomic_write(dest, &key.seal(&json))
}

fn read_sealed(path: &Path, password: &str) -> Result<(MasterKey, VaultData)> {
    open_sealed(&fs::read(path)?, password)
}

fn open_sealed(bytes: &[u8], password: &str) -> Result<(MasterKey, VaultData)> {
    let (key, plaintext) = crypto::open(password, bytes)?;
    let data: VaultData = serde_json::from_slice(&plaintext)?;
    Ok((key, data))
}

/// Path of the automatic previous-generation copy, `<vault>.bak`.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".bak");
    PathBuf::from(p)
}

/// Where a leftover `.bak` goes when a new vault is made in its place, `<vault>.bak.old`.
pub fn set_aside_path(path: &Path) -> PathBuf {
    let mut p = backup_path(path).into_os_string();
    p.push(".old");
    PathBuf::from(p)
}

/// Write to a sibling temp file, fsync, then rename over the destination so a
/// crash mid-write can never leave a half-written vault behind.
///
/// * The temp file is created new (`create_new`, random name) and, on Unix, readable only by
///   you (0600) from the first byte.
/// * The rename is made durable as well: on Windows with `MOVEFILE_WRITE_THROUGH`, on Unix by
///   fsyncing the folder afterwards. Otherwise a power cut right after a save could bring back
///   the previous file.
pub fn atomic_write(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(format!(".tmp-{:016x}", OsRng.next_u64()));
    let tmp = PathBuf::from(tmp);
    let result = (|| {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        replace_durably(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}

#[cfg(windows)]
fn replace_durably(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (a, b) = (wide(from), wide(to));
    // SAFETY: two NUL-terminated UTF-16 paths that outlive the call.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn replace_durably(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)?;
    // Persist the directory entry change too.
    if let Some(dir) = to.parent().filter(|d| !d.as_os_str().is_empty()) {
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

/// Delete the vault and its backup. Because every byte on disk is encrypted
/// under a key derived from the master password, removing the files is enough;
/// overwriting them in place gives no real guarantee on SSDs or journaling
/// filesystems anyway.
pub fn destroy(path: &Path) -> Result<()> {
    for p in [path.to_path_buf(), backup_path(path), set_aside_path(path)] {
        match fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_id() -> String {
    let mut b = [0u8; 16];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: KdfParams = KdfParams::INSECURE_FAST;

    fn entry(title: &str, pw: &str) -> Entry {
        let mut e = Entry::new();
        e.title = title.into();
        e.username = "me".into();
        e.password = pw.into();
        e
    }

    #[test]
    fn create_add_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.seepass");
        let mut v = Vault::create(&path, "master", P).unwrap();
        v.upsert(entry("github", "s3cret")).unwrap();
        drop(v);

        let v = Vault::unlock(&path, "master").unwrap();
        assert_eq!(v.entries().len(), 1);
        assert_eq!(v.entries()[0].password, "s3cret");
        assert!(Vault::unlock(&path, "nope").is_err());
    }

    #[test]
    fn create_refuses_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.seepass");
        Vault::create(&path, "a", P).unwrap();
        assert!(matches!(Vault::create(&path, "b", P), Err(Error::AlreadyExists(_))));
    }

    #[test]
    fn plaintext_never_hits_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v.seepass");
        let mut v = Vault::create(&path, "master", P).unwrap();
        v.upsert(entry("needle-title", "needle-password")).unwrap();
        for p in [path.clone(), backup_path(&path)] {
            let raw = fs::read(p).unwrap();
            assert!(!raw.windows(6).any(|w| w == b"needle"));
        }
    }

    #[test]
    fn upsert_edits_in_place_and_delete_removes() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::create(dir.path().join("v"), "m", P).unwrap();
        let mut e = entry("a", "1");
        v.upsert(e.clone()).unwrap();
        e.password = "2".into();
        v.upsert(e.clone()).unwrap();
        assert_eq!(v.entries().len(), 1);
        assert_eq!(v.get(&e.id).unwrap().password, "2");
        assert!(v.delete(&e.id).unwrap());
        assert!(!v.delete(&e.id).unwrap());
        assert!(v.entries().is_empty());
    }

    #[test]
    fn change_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "old", P).unwrap();
        v.upsert(entry("x", "y")).unwrap();
        v.change_password("new", P).unwrap();
        assert!(Vault::unlock(&path, "old").is_err());
        assert_eq!(Vault::unlock(&path, "new").unwrap().entries().len(), 1);
    }

    #[test]
    fn the_old_password_opens_nothing_after_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "old", P).unwrap();
        v.upsert(entry("x", "y")).unwrap();
        v.change_password("new", P).unwrap();
        assert!(Vault::unlock(backup_path(&path), "old").is_err(), "the .bak must not keep the old password");
        assert_eq!(Vault::unlock(backup_path(&path), "new").unwrap().entries().len(), 1);
    }

    /// Makes saving fail: a folder can't be replaced by a file.
    fn block(path: &Path) {
        fs::remove_file(path).unwrap();
        fs::create_dir(path).unwrap();
        fs::write(path.join("x"), b"x").unwrap();
    }

    #[test]
    fn a_failed_save_changes_nothing_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "m", P).unwrap();
        let e = entry("keep", "1");
        v.upsert(e.clone()).unwrap();
        let good = fs::read(&path).unwrap();
        block(&path);
        assert!(v.remove(&e.id).is_err());
        assert!(v.upsert(entry("new", "2")).is_err());
        assert!(v.set_favorite(&e.id, true).is_err());
        assert!(v.change_password("other", P).is_err());
        assert_eq!(v.entries(), std::slice::from_ref(v.get(&e.id).unwrap()));
        assert!(!v.entries()[0].favorite);
        // The disk is back: the vault is still under the old password.
        fs::remove_dir_all(&path).unwrap();
        fs::write(&path, good).unwrap();
        v.set_favorite(&e.id, true).unwrap();
        assert!(Vault::unlock(&path, "m").unwrap().entries()[0].favorite);
    }

    #[test]
    fn two_windows_do_not_overwrite_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut a = Vault::create(&path, "m", P).unwrap();
        let mut b = Vault::unlock(&path, "m").unwrap();
        a.upsert(entry("from a", "1")).unwrap();
        b.upsert(entry("from b", "2")).unwrap();
        assert_eq!(b.entries().len(), 2);
        assert_eq!(Vault::unlock(&path, "m").unwrap().entries().len(), 2);
        // After a password change elsewhere, the old key must not write the vault back.
        b.change_password("n", P).unwrap();
        assert!(matches!(a.upsert(entry("late", "3")), Err(Error::ChangedElsewhere)));
        assert_eq!(Vault::unlock(&path, "n").unwrap().entries().len(), 2);
    }

    #[test]
    fn a_leftover_copy_survives_a_new_vault_and_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "m", P).unwrap();
        v.upsert(entry("a", "1")).unwrap();
        v.upsert(entry("b", "1")).unwrap();
        fs::remove_file(&path).unwrap();
        restore_previous(&path).unwrap();
        assert_eq!(Vault::unlock(&path, "m").unwrap().entries().len(), 1);
        assert!(restore_previous(&path).is_err(), "never over an existing vault");

        fs::remove_file(&path).unwrap();
        let mut new = Vault::create(&path, "n", P).unwrap();
        new.upsert(entry("c", "1")).unwrap();
        assert_eq!(Vault::unlock(set_aside_path(&path), "m").unwrap().entries().len(), 1);
    }

    #[test]
    fn a_backup_never_goes_over_the_vault() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        Vault::create(&path, "m", P).unwrap();
        assert!(is_own_file(&path, &path));
        assert!(is_own_file(&path, &dir.path().join(".").join("v")));
        assert!(is_own_file(&path, &backup_path(&path)));
        assert!(!is_own_file(&path, &dir.path().join("backup")));
    }

    #[test]
    fn only_web_addresses_are_opened() {
        let of = |url: &str| {
            let mut e = Entry::new();
            e.url = url.into();
            e.web_address()
        };
        assert_eq!(of("github.com").as_deref(), Some("https://github.com"));
        assert_eq!(of(" HTTP://nas.local ").as_deref(), Some("HTTP://nas.local"));
        for bad in ["", "file:///C:/Windows/System32/calc.exe", "ms-settings://x", "smb://host/x", "a b", "https://"] {
            assert_eq!(of(bad), None, "{bad}");
        }
    }

    #[test]
    fn backup_roundtrip_and_merge() {
        let dir = tempfile::tempdir().unwrap();
        let mut a = Vault::create(dir.path().join("a"), "pa", P).unwrap();
        let shared = entry("shared", "v1");
        a.upsert(shared.clone()).unwrap();
        a.upsert(entry("only-a", "x")).unwrap();
        let backup = dir.path().join("backup.seepass");
        a.export_backup(&backup, "backup-pw").unwrap();
        assert!(Vault::read_backup(&backup, "pa").is_err());

        let mut b = Vault::create(dir.path().join("b"), "pb", P).unwrap();
        b.upsert(entry("only-b", "z")).unwrap();
        let data = Vault::read_backup(&backup, "backup-pw").unwrap();
        let r = b.merge(data).unwrap();
        assert_eq!(r, MergeReport { added: 2, updated: 0, unchanged: 0 });
        assert_eq!(b.entries().len(), 3);

        // Merging the same backup again changes nothing.
        let r = b.merge(Vault::read_backup(&backup, "backup-pw").unwrap()).unwrap();
        assert_eq!(r, MergeReport { added: 0, updated: 0, unchanged: 2 });
    }

    #[test]
    fn merge_prefers_newer() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::create(dir.path().join("v"), "m", P).unwrap();
        let mut e = entry("site", "old");
        v.upsert(e.clone()).unwrap();
        e.password = "new".into();
        e.updated = u64::MAX;
        let r = v.merge(VaultData { entries: vec![e.clone()] }).unwrap();
        assert_eq!(r.updated, 1);
        assert_eq!(v.get(&e.id).unwrap().password, "new");
    }

    #[test]
    fn search() {
        let mut e = entry("GitHub", "x");
        e.url = "https://github.com".into();
        assert!(e.matches("git"));
        assert!(e.matches("HUB"));
        assert!(e.matches(""));
        assert!(!e.matches("gitlab"));
        assert!(!e.matches("x"), "passwords must not be searchable");
    }

    #[test]
    fn password_change_is_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::create(dir.path().join("v"), "m", P).unwrap();
        let mut e = entry("a", "1");
        e.password_changed = 1; // pretend it is ancient
        v.upsert(e.clone()).unwrap();
        assert_eq!(v.get(&e.id).unwrap().password_changed, 1, "new entries keep a given timestamp");

        e.notes = "edited".into();
        v.upsert(e.clone()).unwrap();
        assert_eq!(v.get(&e.id).unwrap().password_changed, 1, "other edits don't reset the age");

        e.password = "2".into();
        v.upsert(e.clone()).unwrap();
        assert!(v.get(&e.id).unwrap().password_changed > 1);
        assert!(v.get(&e.id).unwrap().password_age_secs() < 60);
    }

    #[test]
    fn reuse_count_ignores_self_and_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut v = Vault::create(dir.path().join("v"), "m", P).unwrap();
        let (a, b, c, d) = (entry("a", "same"), entry("b", "same"), entry("c", "other"), entry("d", ""));
        let e = entry("e", "");
        for x in [&a, &b, &c, &d, &e] {
            v.upsert(x.clone()).unwrap();
        }
        assert_eq!(v.reuse_count(&a.id), 1);
        assert_eq!(v.reuse_count(&c.id), 0);
        assert_eq!(v.reuse_count(&d.id), 0, "empty passwords are not 'reused'");
        assert_eq!(v.reuse_count("missing"), 0);
    }

    #[test]
    fn favorite_persists_and_remove_restore_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "m", P).unwrap();
        let e = entry("a", "1");
        v.upsert(e.clone()).unwrap();
        v.set_favorite(&e.id, true).unwrap();
        let removed = v.remove(&e.id).unwrap().unwrap();
        assert!(v.entries().is_empty());
        v.restore(removed).unwrap();
        drop(v);
        let v = Vault::unlock(&path, "m").unwrap();
        assert!(v.get(&e.id).unwrap().favorite);
    }

    #[test]
    fn reads_8_0_entries_without_new_fields() {
        let json = br#"{"entries":[{"id":"x","title":"t","username":"u","password":"p","url":"","notes":"","created":5,"updated":5}]}"#;
        let data: VaultData = serde_json::from_slice(json).unwrap();
        assert!(!data.entries[0].favorite);
        assert_eq!(data.entries[0].password_changed, 0);
    }

    #[test]
    fn destroy_removes_vault_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v");
        let mut v = Vault::create(&path, "m", P).unwrap();
        v.upsert(entry("a", "b")).unwrap();
        assert!(backup_path(&path).exists());
        destroy(&path).unwrap();
        assert!(!path.exists() && !backup_path(&path).exists());
        destroy(&path).unwrap();
    }
}
