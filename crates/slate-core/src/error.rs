//! Error type shared by all core operations. Messages are user-presentable and
//! never include task titles or notes (privacy: errors end up in logs).
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("invalid input: {0}")]
    Invalid(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("data format error: {0}")]
    Format(String),
    #[error("database is not usable: {0}")]
    Unavailable(String),
}

impl CoreError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::Invalid(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }
    /// Stable machine-readable code for the frontend.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Db(e) if is_disk_full(e) => "disk_full",
            Self::Db(_) => "database",
            Self::Invalid(_) => "invalid",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
            Self::Io(e) if is_io_disk_full(e) => "disk_full",
            Self::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => "permission",
            Self::Io(_) => "io",
            Self::Format(_) => "format",
            Self::Unavailable(_) => "unavailable",
        }
    }
}

fn is_disk_full(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::DiskFull)
}

fn is_io_disk_full(e: &std::io::Error) -> bool {
    // ENOSPC (28) / EDQUOT (122 Linux, 69 macOS) on Unix; ERROR_DISK_FULL (112) / ERROR_HANDLE_DISK_FULL (39) on Windows.
    e.kind() == std::io::ErrorKind::StorageFull
        || e.kind() == std::io::ErrorKind::QuotaExceeded
        || matches!(e.raw_os_error(), Some(c) if if cfg!(windows) { c == 112 || c == 39 } else { c == 28 })
}

impl From<serde_json::Error> for CoreError {
    fn from(e: serde_json::Error) -> Self {
        Self::Format(e.to_string())
    }
}

/// Serialized form sent to the frontend.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}

impl From<&CoreError> for ErrorPayload {
    fn from(e: &CoreError) -> Self {
        Self {
            code: e.code().into(),
            message: e.to_string(),
        }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
