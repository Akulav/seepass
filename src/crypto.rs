//! On-disk vault encryption.
//!
//! File layout (all integers little-endian):
//!
//! ```text
//! offset len  field
//! 0      8    magic  "SEEPASS\0"
//! 8      2    format version (currently 1)
//! 10     4    argon2id memory cost, KiB
//! 14     4    argon2id time cost (passes)
//! 18     4    argon2id parallelism
//! 22     16   argon2id salt
//! 38     24   XChaCha20-Poly1305 nonce
//! 62     ..   ciphertext || 16-byte Poly1305 tag
//! ```
//!
//! The whole 62-byte header is passed as associated data, so tampering with
//! the KDF parameters, salt or version is detected exactly like tampering with
//! the ciphertext.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

pub const MAGIC: &[u8; 8] = b"SEEPASS\0";
pub const FORMAT_VERSION: u16 = 1;
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
pub const HEADER_LEN: usize = 8 + 2 + 4 * 3 + SALT_LEN + NONCE_LEN;

/// Upper bounds accepted when *reading* a header, so a crafted file cannot
/// make us allocate gigabytes or spin forever before the tag is checked.
const MAX_M_COST_KIB: u32 = 2 * 1024 * 1024;
const MAX_T_COST: u32 = 64;
const MAX_P_COST: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl KdfParams {
    /// ~64 MiB, 3 passes: roughly 0.3-0.8 s on a typical desktop.
    pub const STANDARD: KdfParams = KdfParams { m_cost_kib: 64 * 1024, t_cost: 3, p_cost: 1 };
    /// ~256 MiB, 4 passes: for people who don't mind a couple of seconds at unlock.
    pub const STRONG: KdfParams = KdfParams { m_cost_kib: 256 * 1024, t_cost: 4, p_cost: 1 };
    /// Only for tests: the cheapest parameters argon2 accepts.
    #[doc(hidden)]
    pub const INSECURE_FAST: KdfParams = KdfParams { m_cost_kib: 8, t_cost: 1, p_cost: 1 };

    fn validate(self) -> Result<()> {
        if self.m_cost_kib > MAX_M_COST_KIB || self.t_cost > MAX_T_COST || self.p_cost > MAX_P_COST {
            return Err(Error::BadKdfParams);
        }
        Ok(())
    }
}

impl Default for KdfParams {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// Unlock time aimed for by [`KdfParams::recommended`].
pub const TARGET_STANDARD: std::time::Duration = std::time::Duration::from_millis(750);
/// Unlock time aimed for by [`KdfParams::strong`] ("extra strong").
pub const TARGET_STRONG: std::time::Duration = std::time::Duration::from_millis(2000);

impl KdfParams {
    /// Parameters tuned to this computer for new vaults and new master passwords: as much
    /// memory as fits the time budget (more memory is what makes GPU guessing expensive), at
    /// least 3 passes, never weaker than [`KdfParams::STANDARD`], and at most 1/8 of the RAM.
    /// Existing vaults keep the parameters stored in their header, so they open as before.
    pub fn recommended() -> KdfParams {
        Self::tuned(TARGET_STANDARD)
    }

    /// Like [`KdfParams::recommended`] for a ~2 s unlock, never weaker than [`KdfParams::STRONG`].
    pub fn strong() -> KdfParams {
        let t = Self::tuned(TARGET_STRONG);
        let s = Self::STRONG;
        if t.m_cost_kib >= s.m_cost_kib {
            t
        } else {
            s
        }
    }

    fn tuned(target: std::time::Duration) -> KdfParams {
        let ms_per_mib_pass = calibration_ms_per_mib_pass();
        let ram_cap_mib = total_ram_bytes().map(|b| (b / 8 / (1024 * 1024)) as u32).unwrap_or(256).max(64);
        choose_params(target.as_secs_f64() * 1000.0, ms_per_mib_pass, ram_cap_mib)
    }

    /// "64 MiB, 3 passes" style description for the UI.
    pub fn describe(self) -> String {
        format!("{} MiB, {} pass{}", self.m_cost_kib / 1024, self.t_cost, if self.t_cost == 1 { "" } else { "es" })
    }

    /// True when `self` costs an attacker at least as much as `other` per guess.
    pub fn at_least(self, other: KdfParams) -> bool {
        self.m_cost_kib >= other.m_cost_kib
            && (self.m_cost_kib as u64 * self.t_cost as u64) >= (other.m_cost_kib as u64 * other.t_cost as u64)
    }
}

/// Pick memory (largest first, within the RAM cap) and passes (3..=8) for a time budget, given
/// how long one pass over one MiB takes here. Never below [`KdfParams::STANDARD`].
fn choose_params(target_ms: f64, ms_per_mib_pass: f64, ram_cap_mib: u32) -> KdfParams {
    let standard = KdfParams::STANDARD;
    if !(ms_per_mib_pass.is_finite() && ms_per_mib_pass > 0.0) {
        return standard;
    }
    for m_mib in [1024u32, 512, 256, 128, 64] {
        if m_mib > ram_cap_mib {
            continue;
        }
        let passes = (target_ms / (ms_per_mib_pass * m_mib as f64)).floor();
        if passes >= 3.0 {
            return KdfParams { m_cost_kib: m_mib * 1024, t_cost: (passes as u32).min(8), p_cost: 1 };
        }
    }
    standard
}

/// Milliseconds one Argon2id pass over one MiB takes on this machine (measured once per run on a
/// 32 MiB, 1-pass derivation of a throwaway password, about 20-80 ms).
fn calibration_ms_per_mib_pass() -> f64 {
    static CACHE: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        let Ok(p) = Params::new(32 * 1024, 1, 1, Some(32)) else { return f64::NAN };
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, p);
        let mut out = Zeroizing::new([0u8; 32]);
        let start = std::time::Instant::now();
        if argon.hash_password_into(b"seepass calibration", b"calibration-salt", out.as_mut()).is_err() {
            return f64::NAN;
        }
        start.elapsed().as_secs_f64() * 1000.0 / 32.0
    })
}

/// Physical memory of this computer, when we can tell.
fn total_ram_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct MemoryStatusEx {
            length: u32,
            memory_load: u32,
            total_phys: u64,
            avail_phys: u64,
            total_page_file: u64,
            avail_page_file: u64,
            total_virtual: u64,
            avail_virtual: u64,
            avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        }
        let mut s = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        // SAFETY: a correctly sized MEMORYSTATUSEX with dwLength set, valid for the call.
        (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.total_phys)
    }
    #[cfg(target_os = "linux")]
    {
        let info = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kib: u64 = info.lines().find(|l| l.starts_with("MemTotal:"))?.split_whitespace().nth(1)?.parse().ok()?;
        Some(kib * 1024)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let out = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }
}

/// A derived 256-bit vault key together with the salt/params it came from.
/// The key bytes are wiped from memory when this is dropped.
pub struct MasterKey {
    key: Zeroizing<[u8; 32]>,
    salt: [u8; SALT_LEN],
    params: KdfParams,
}

impl MasterKey {
    /// Derive a key for a brand-new vault (fresh random salt).
    pub fn derive_new(password: &str, params: KdfParams) -> Result<Self> {
        let mut salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut salt);
        Self::derive(password, salt, params)
    }

    fn derive(password: &str, salt: [u8; SALT_LEN], params: KdfParams) -> Result<Self> {
        params.validate()?;
        let argon_params = Params::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(32))
            .map_err(|e| Error::Kdf(e.to_string()))?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
        let mut key = Zeroizing::new([0u8; 32]);
        argon.hash_password_into(password.as_bytes(), &salt, key.as_mut()).map_err(|e| Error::Kdf(e.to_string()))?;
        Ok(Self { key, salt, params })
    }

    pub fn params(&self) -> KdfParams {
        self.params
    }

    fn header(&self, nonce: &[u8; NONCE_LEN]) -> [u8; HEADER_LEN] {
        let mut h = [0u8; HEADER_LEN];
        h[0..8].copy_from_slice(MAGIC);
        h[8..10].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        h[10..14].copy_from_slice(&self.params.m_cost_kib.to_le_bytes());
        h[14..18].copy_from_slice(&self.params.t_cost.to_le_bytes());
        h[18..22].copy_from_slice(&self.params.p_cost.to_le_bytes());
        h[22..38].copy_from_slice(&self.salt);
        h[38..62].copy_from_slice(nonce);
        h
    }

    /// Encrypt `plaintext` into a complete vault file. A fresh random nonce is
    /// used for every call, which is safe with XChaCha20's 192-bit nonces.
    pub fn seal(&self, plaintext: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce);
        let header = self.header(&nonce);
        let cipher = XChaCha20Poly1305::new(self.key.as_ref().into());
        let ct = cipher
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: plaintext, aad: &header })
            .expect("XChaCha20-Poly1305 encryption cannot fail for in-memory buffers");
        let mut out = Vec::with_capacity(HEADER_LEN + ct.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&ct);
        out
    }
}

struct Header {
    params: KdfParams,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
}

fn parse_header(file: &[u8]) -> Result<Header> {
    if file.len() < 8 || &file[0..8] != MAGIC {
        return Err(Error::BadMagic);
    }
    if file.len() < HEADER_LEN + 16 {
        return Err(Error::Truncated);
    }
    let version = u16::from_le_bytes([file[8], file[9]]);
    if version != FORMAT_VERSION {
        return Err(Error::UnsupportedVersion(version));
    }
    let u32_at = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap());
    let params = KdfParams { m_cost_kib: u32_at(10), t_cost: u32_at(14), p_cost: u32_at(18) };
    params.validate()?;
    Ok(Header { params, salt: file[22..38].try_into().unwrap(), nonce: file[38..62].try_into().unwrap() })
}

/// Derive the key from `password` and decrypt a vault file.
pub fn open(password: &str, file: &[u8]) -> Result<(MasterKey, Zeroizing<Vec<u8>>)> {
    let header = parse_header(file)?;
    let key = MasterKey::derive(password, header.salt, header.params)?;
    let cipher = XChaCha20Poly1305::new(key.key.as_ref().into());
    let plaintext = cipher
        .decrypt(XNonce::from_slice(&header.nonce), Payload { msg: &file[HEADER_LEN..], aad: &file[..HEADER_LEN] })
        .map_err(|_| Error::Decrypt)?;
    Ok((key, Zeroizing::new(plaintext)))
}

/// Decrypt a vault file with a key that is already derived. Fails when the file was sealed with another
/// password, salt or key-derivation settings.
pub fn open_with(key: &MasterKey, file: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let header = parse_header(file)?;
    if header.salt != key.salt || header.params != key.params {
        return Err(Error::Decrypt);
    }
    XChaCha20Poly1305::new(key.key.as_ref().into())
        .decrypt(XNonce::from_slice(&header.nonce), Payload { msg: &file[HEADER_LEN..], aad: &file[..HEADER_LEN] })
        .map(Zeroizing::new)
        .map_err(|_| Error::Decrypt)
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: KdfParams = KdfParams::INSECURE_FAST;

    #[test]
    fn roundtrip() {
        let key = MasterKey::derive_new("correct horse", P).unwrap();
        let file = key.seal(b"hello vault");
        let (_, pt) = open("correct horse", &file).unwrap();
        assert_eq!(&pt[..], b"hello vault");
    }

    #[test]
    fn nonces_differ_between_saves() {
        let key = MasterKey::derive_new("pw", P).unwrap();
        assert_ne!(key.seal(b"x"), key.seal(b"x"));
    }

    #[test]
    fn wrong_password_rejected() {
        let file = MasterKey::derive_new("right", P).unwrap().seal(b"data");
        assert!(matches!(open("wrong", &file), Err(Error::Decrypt)));
    }

    #[test]
    fn tampered_ciphertext_rejected() {
        let mut file = MasterKey::derive_new("pw", P).unwrap().seal(b"data");
        let last = file.len() - 1;
        file[last] ^= 1;
        assert!(matches!(open("pw", &file), Err(Error::Decrypt)));
    }

    #[test]
    fn tampered_header_rejected() {
        let mut file = MasterKey::derive_new("pw", P).unwrap().seal(b"data");
        file[40] ^= 1; // inside the nonce
        assert!(matches!(open("pw", &file), Err(Error::Decrypt)));
    }

    #[test]
    fn hostile_kdf_params_rejected_before_derivation() {
        let mut file = MasterKey::derive_new("pw", P).unwrap().seal(b"data");
        file[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(open("pw", &file), Err(Error::BadKdfParams)));
    }

    #[test]
    fn tuning_picks_memory_first_and_never_goes_below_standard() {
        // A fast machine: 1 ms per MiB-pass, 750 ms budget -> 128 MiB x 5 passes.
        assert_eq!(choose_params(750.0, 1.0, 4096), KdfParams { m_cost_kib: 128 * 1024, t_cost: 5, p_cost: 1 });
        // Very fast: 0.2 ms -> 1 GiB x 3, unless RAM is small.
        assert_eq!(choose_params(750.0, 0.2, 4096).m_cost_kib, 1024 * 1024);
        assert_eq!(choose_params(750.0, 0.2, 300).m_cost_kib, 256 * 1024);
        // A slow machine never drops below the old default.
        assert_eq!(choose_params(750.0, 50.0, 4096), KdfParams::STANDARD);
        assert_eq!(choose_params(750.0, f64::NAN, 4096), KdfParams::STANDARD);
        // Passes are capped.
        assert_eq!(choose_params(10_000.0, 1.0, 64).t_cost, 8);
        let r = KdfParams::recommended();
        assert!(r.at_least(KdfParams::STANDARD) && r.validate().is_ok(), "{r:?}");
        assert!(KdfParams::strong().at_least(KdfParams::STRONG));
    }

    #[test]
    fn garbage_rejected() {
        assert!(matches!(open("pw", b"not a vault at all"), Err(Error::BadMagic)));
        assert!(matches!(open("pw", MAGIC), Err(Error::Truncated)));
    }
}
