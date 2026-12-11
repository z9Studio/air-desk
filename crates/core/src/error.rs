use thiserror::Error;
use vexel_proto::ProtoError;

/// Domain and infrastructure errors shared across Vexel crates.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("resource not found: {0}")]
    NotFound(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("protocol error: {0}")]
    Protocol(#[from] ProtoError),

    #[error("network error: {0}")]
    Network(String),

    #[error("media error: {0}")]
    Media(String),
}
