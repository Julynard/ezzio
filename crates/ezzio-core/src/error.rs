use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file has no user or assistant messages")]
    NotASession,
    #[error("settings.json can't be changed safely: {0}")]
    InvalidSettings(String),
    #[error("settings.json changed since the plan was made")]
    Changed,
    /// A request that can't be done, with a message for the person.
    #[error("{0}")]
    Invalid(String),
}
