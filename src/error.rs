use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("wrong master password, or the vault file is corrupted")]
    Decrypt,
    #[error("this file is not a SeePass vault")]
    BadMagic,
    #[error("vault format version {0} is newer than this SeePass build supports")]
    UnsupportedVersion(u16),
    #[error("the vault file is truncated")]
    Truncated,
    #[error("the vault header requests unreasonable key-derivation parameters")]
    BadKdfParams,
    #[error("a vault already exists at {0}")]
    AlreadyExists(String),
    #[error("that is not the current master password")]
    WrongPassword,
    #[error(
        "the vault file was changed outside this window and can no longer be opened with this password; \
         lock SeePass and unlock it again"
    )]
    ChangedElsewhere,
    #[error("the password was changed, but the old copy {0} still opens with the previous one: delete it yourself")]
    OldCopyLeft(String),
    #[error("key derivation failed: {0}")]
    Kdf(String),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("vault data is malformed: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
