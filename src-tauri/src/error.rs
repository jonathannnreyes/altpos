//! Application-wide error type. Serialized to the frontend as `{ code, message }`.

use serde::Serialize;
use serde::ser::SerializeStruct;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Validation(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("not allowed: {0}")]
    Forbidden(String),
    #[error("internal error: {0}")]
    Internal(String),
    /// Wrong PIN / credentials. Message is safe to show to the user.
    #[error("{0}")]
    Auth(String),
    /// Account temporarily locked after too many failed PIN attempts.
    #[error("{0}")]
    Locked(String),
    /// No one is signed in.
    #[error("please sign in first")]
    Unauthenticated,
    /// No valid license: AltPOS is read-only. Message is safe to show.
    #[error("{0}")]
    Unlicensed(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Db(_) => "DB",
            AppError::Io(_) => "IO",
            AppError::Validation(_) => "VALIDATION",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Forbidden(_) => "FORBIDDEN",
            AppError::Internal(_) => "INTERNAL",
            AppError::Auth(_) => "AUTH",
            AppError::Locked(_) => "LOCKED",
            AppError::Unauthenticated => "UNAUTHENTICATED",
            AppError::Unlicensed(_) => "UNLICENSED",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("code", self.code())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

pub type AppResult<T> = Result<T, AppError>;
