use thiserror::Error;

#[derive(Debug, Error)]
pub enum MeerkatError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("database: {0}")]
    Db(String),
    #[error("path outside project root: {0}")]
    PathEscape(String),
    #[error("command not allowed: {0}")]
    CommandNotAllowed(String),
    #[error("locked: PIN unlock required")]
    Locked,
    #[error("invalid PIN")]
    InvalidPin,
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("AI provider: {0}")]
    Ai(String),
    #[error("network: {0}")]
    Network(String),
    #[error("serialization: {0}")]
    Serde(String),
}

pub type Result<T> = std::result::Result<T, MeerkatError>;

impl From<serde_json::Error> for MeerkatError {
    fn from(e: serde_json::Error) -> Self {
        MeerkatError::Serde(e.to_string())
    }
}
impl From<sqlx::Error> for MeerkatError {
    fn from(e: sqlx::Error) -> Self {
        MeerkatError::Db(e.to_string())
    }
}
