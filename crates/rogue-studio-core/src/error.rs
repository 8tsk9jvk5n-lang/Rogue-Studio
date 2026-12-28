use serde::Serialize;

pub type CoreResult<T> = Result<T, CoreError>;

/// Errors surfaced by the core. Every variant maps to a stable machine code
/// (see [`CoreError::code`]) and a message that is safe to show to users:
/// messages never contain secrets.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("The settings data is corrupted and could not be read: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error(
        "This database was created by a newer version of Rogue Studio (schema {found}, this build supports up to {supported}). Update Rogue Studio to open it."
    )]
    SchemaTooNew { found: i64, supported: i64 },

    #[error("Migration {version} has been modified after it was applied. Refusing to continue.")]
    MigrationChecksumMismatch { version: i64 },

    #[error("{0}")]
    Validation(String),

    #[error("{0} was not found.")]
    NotFound(String),

    #[error("{0}")]
    Conflict(String),

    #[error("Secure credential storage is unavailable: {0}")]
    SecretStore(String),

    #[error("{0}")]
    Engine(String),

    #[error("System information is unavailable: {0}")]
    System(String),

    #[error("File system error: {0}")]
    Io(#[from] std::io::Error),
}

impl CoreError {
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::Database(_) => "database",
            CoreError::Serialization(_) => "serialization",
            CoreError::SchemaTooNew { .. } => "schema_too_new",
            CoreError::MigrationChecksumMismatch { .. } => "migration_checksum",
            CoreError::Validation(_) => "validation",
            CoreError::NotFound(_) => "not_found",
            CoreError::Conflict(_) => "conflict",
            CoreError::SecretStore(_) => "secret_store",
            CoreError::Engine(_) => "engine",
            CoreError::System(_) => "system",
            CoreError::Io(_) => "io",
        }
    }

    pub fn validation(msg: impl Into<String>) -> Self {
        CoreError::Validation(msg.into())
    }
}

/// Serializable error shape sent across the IPC boundary.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorPayload {
    pub code: String,
    pub message: String,
}

impl From<&CoreError> for ErrorPayload {
    fn from(e: &CoreError) -> Self {
        ErrorPayload {
            code: e.code().to_string(),
            message: e.to_string(),
        }
    }
}
