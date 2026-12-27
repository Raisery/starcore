use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error, Clone, Serialize, Deserialize)]
pub enum CoreError {
    #[error("{0}")]
    Message(String),
    #[error("not implemented: {0}")]
    NotImplemented(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("invalid config: {0}")]
    Invalid(String),
}

impl CoreError {
    pub fn msg(m: impl Into<String>) -> Self {
        Self::Message(m.into())
    }
}
