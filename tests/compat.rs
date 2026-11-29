//! Vaults written by older SeePass versions must keep opening.
//!
//! `fixtures/vault-8.4.0.seepass` was written by the unmodified 8.4.0 code (format version 1,
//! Argon2id 64 MiB / 3 passes / 1 lane). It is a throwaway vault with made-up data.

use std::path::PathBuf;

use seepass::crypto::KdfParams;
use seepass::vault::Vault;

const PASSWORD: &str = "fixture: correct horse battery staple";

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault-8.4.0.seepass")
}

#[test]
fn a_vault_from_8_4_0_opens_and_keeps_its_data() {
    let v = Vault::unlock(fixture(), PASSWORD).expect("the 8.4.0 vault opens");
    assert_eq!(v.kdf_params(), KdfParams::STANDARD, "its own KDF parameters are used, not today's tuned ones");
    let e = &v.entries()[0];
    assert_eq!(v.entries().len(), 1);
    assert_eq!(e.id, "0123456789abcdef0123456789abcdef");
    assert_eq!(e.title, "Example login");
    assert_eq!(e.username, "jane@example.com");
    assert_eq!(e.password, "Tr0ub4dor&3-not-real");
    assert_eq!(e.notes, "line one\nline two — ünïcödé");
    assert!(e.favorite);
    assert_eq!(e.created, 1_762_128_000);
    assert!(Vault::unlock(fixture(), "wrong password").is_err());
}

#[test]
fn saving_an_old_vault_keeps_the_format_and_its_parameters() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("vault.seepass");
    std::fs::copy(fixture(), &copy).unwrap();
    let mut v = Vault::unlock(&copy, PASSWORD).unwrap();
    let mut e = v.entries()[0].clone();
    e.notes.push_str("\nedited by this version");
    v.upsert(e).unwrap();
    drop(v);

    let bytes = std::fs::read(&copy).unwrap();
    assert_eq!(&bytes[0..8], b"SEEPASS\0");
    assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 1, "still format version 1");
    let v = Vault::unlock(&copy, PASSWORD).unwrap();
    assert_eq!(v.kdf_params(), KdfParams::STANDARD);
    assert!(v.entries()[0].notes.ends_with("edited by this version"));
    // The previous generation was kept, and it is the untouched 8.4.0 file.
    assert_eq!(std::fs::read(seepass::vault::backup_path(&copy)).unwrap(), std::fs::read(fixture()).unwrap());
}

#[test]
fn debug_output_never_contains_secrets() {
    let v = Vault::unlock(fixture(), PASSWORD).unwrap();
    let shown = format!("{:?} {:?}", v.entries()[0], v.snapshot());
    for secret in ["Tr0ub4dor", "jane@example.com", "line one", "Example login"] {
        assert!(!shown.contains(secret), "{secret} leaked into Debug output: {shown}");
    }
}
