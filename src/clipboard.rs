//! Copies secrets to the system clipboard and clears them again after a delay, but only if the
//! clipboard still holds what we put there (so something you copied afterwards is left alone).
//!
//! What was copied is remembered only as a SHA-256 over a random per-run salt and the text, so the
//! fingerprint in memory can't be matched against a list of common passwords.

use std::time::{Duration, Instant};

use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};

pub struct ClipboardGuard {
    inner: Option<arboard::Clipboard>,
    pending: Option<Pending>,
    salt: [u8; 32],
}

struct Pending {
    digest: [u8; 32],
    clear_at: Option<Instant>,
}

impl Default for ClipboardGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipboardGuard {
    pub fn new() -> Self {
        let mut salt = [0u8; 32];
        OsRng.fill_bytes(&mut salt);
        Self { inner: arboard::Clipboard::new().ok(), pending: None, salt }
    }

    pub fn copy(&mut self, text: &str, clear_after: Option<Duration>) -> Result<(), String> {
        let digest = self.digest(text);
        let cb = self.inner.as_mut().ok_or("clipboard is unavailable")?;
        set_text(cb, text).map_err(|e| e.to_string())?;
        self.pending = Some(Pending { digest, clear_at: clear_after.map(|d| Instant::now() + d) });
        Ok(())
    }

    /// Call regularly. Clears when due; returns how long until the next scheduled clear.
    pub fn tick(&mut self) -> Option<Duration> {
        let at = self.pending.as_ref()?.clear_at?;
        let now = Instant::now();
        if now >= at {
            self.clear_if_ours();
            None
        } else {
            Some(at - now)
        }
    }

    /// Time left before the pending clear, for the status bar.
    pub fn remaining(&self) -> Option<Duration> {
        self.pending.as_ref()?.clear_at?.checked_duration_since(Instant::now())
    }

    /// Whether a copied secret is still waiting to be cleared.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn clear_if_ours(&mut self) {
        let Some(p) = self.pending.take() else { return };
        let salt = self.salt;
        let Some(cb) = self.inner.as_mut() else { return };
        let ours = cb.get_text().map(|t| salted(&salt, &zeroize::Zeroizing::new(t)) == p.digest).unwrap_or(false);
        if ours {
            let _ = cb.clear();
        }
    }

    fn digest(&self, text: &str) -> [u8; 32] {
        salted(&self.salt, text)
    }
}

fn salted(salt: &[u8; 32], text: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(salt);
    h.update(text.as_bytes());
    h.finalize().into()
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        self.clear_if_ours();
    }
}

#[cfg(windows)]
fn set_text(cb: &mut arboard::Clipboard, text: &str) -> Result<(), arboard::Error> {
    // Keep secrets out of Win+V history and cloud clipboard sync.
    use arboard::SetExtWindows;
    cb.set().exclude_from_history().exclude_from_cloud().text(text)
}

#[cfg(not(windows))]
fn set_text(cb: &mut arboard::Clipboard, text: &str) -> Result<(), arboard::Error> {
    cb.set_text(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_are_salted_per_run() {
        let (a, b) = (ClipboardGuard::new(), ClipboardGuard::new());
        assert_ne!(a.digest("hunter2"), b.digest("hunter2"));
        assert_eq!(a.digest("hunter2"), a.digest("hunter2"));
        let plain: [u8; 32] = Sha256::digest(b"hunter2").into();
        assert_ne!(a.digest("hunter2"), plain);
    }
}
