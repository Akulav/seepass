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
    /// How often another program was holding the clipboard when it was to be cleared.
    tries: u32,
}

/// Another program can hold the clipboard for a moment: try again this much later, this many times.
const RETRY: Duration = Duration::from_millis(250);
const MAX_TRIES: u32 = 240;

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
        self.pending = Some(Pending { digest, clear_at: clear_after.map(|d| Instant::now() + d), tries: 0 });
        Ok(())
    }

    /// Call regularly. Clears when due; returns how long until the next scheduled clear.
    pub fn tick(&mut self) -> Option<Duration> {
        let at = self.pending.as_ref()?.clear_at?;
        let now = Instant::now();
        if now >= at {
            self.clear_if_ours();
            // Still there when the clipboard was busy: come back for it.
            self.pending.as_ref()?.clear_at.map(|at| at.saturating_duration_since(now))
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

    /// Clear the clipboard if it still holds what was copied here. When another program is holding the
    /// clipboard right now, this stays pending and [`ClipboardGuard::tick`] tries again.
    pub fn clear_if_ours(&mut self) {
        let Some(mut p) = self.pending.take() else { return };
        let salt = self.salt;
        let Some(cb) = self.inner.as_mut() else { return };
        let done = match cb.get_text() {
            Ok(t) => salted(&salt, &zeroize::Zeroizing::new(t)) != p.digest || cb.clear().is_ok(),
            Err(e) => !worth_retrying(&e),
        };
        if !done && p.tries < MAX_TRIES {
            p.tries += 1;
            p.clear_at = Some(Instant::now() + RETRY);
            self.pending = Some(p);
        }
    }

    fn digest(&self, text: &str) -> [u8; 32] {
        salted(&self.salt, text)
    }
}

/// Whether reading failed because the clipboard was busy, not because something else is on it.
fn worth_retrying(e: &arboard::Error) -> bool {
    !matches!(e, arboard::Error::ContentNotAvailable | arboard::Error::ConversionFailure)
}

fn salted(salt: &[u8; 32], text: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(salt);
    h.update(text.as_bytes());
    h.finalize().into()
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // Last chance: wait for a busy clipboard, but not for long.
        for _ in 0..10 {
            self.clear_if_ours();
            if self.pending.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}

#[cfg(windows)]
fn set_text(cb: &mut arboard::Clipboard, text: &str) -> Result<(), arboard::Error> {
    // Keep secrets out of Win+V history and cloud clipboard sync.
    use arboard::SetExtWindows;
    cb.set().exclude_from_history().exclude_from_cloud().text(text)
}

#[cfg(target_os = "linux")]
fn set_text(cb: &mut arboard::Clipboard, text: &str) -> Result<(), arboard::Error> {
    // Tells clipboard managers (Klipper and others) not to remember it.
    use arboard::SetExtLinux;
    cb.set().exclude_from_history().text(text)
}

#[cfg(not(any(windows, target_os = "linux")))]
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

    #[test]
    fn a_busy_clipboard_is_tried_again() {
        assert!(worth_retrying(&arboard::Error::ClipboardOccupied));
        assert!(!worth_retrying(&arboard::Error::ContentNotAvailable));
    }
}
