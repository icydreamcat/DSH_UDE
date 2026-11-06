//! UDE core errors.

/// Result alias used across the engine.
pub type Result<T> = std::result::Result<T, UdeError>;

/// Errors that can be reported through MCP as structured tool errors.
#[derive(Debug, thiserror::Error)]
pub enum UdeError {
    #[error("invalid colour: {0}")]
    InvalidColor(String),

    #[error("invalid document: {0}")]
    InvalidDocument(String),

    #[error("gpu error: {0}")]
    Gpu(String),

    #[error("encode error: {0}")]
    Encode(String),

    #[error("asset error: {0}")]
    Asset(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("UDE_WORKSPACE is not set")]
    WorkspaceNotSet,

    #[error("path must stay inside the workspace: {0}")]
    PathEscape(String),

    #[error("unsupported: {0}")]
    Unsupported(String),
}

impl UdeError {
    /// Stable error code for MCP / logs.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidColor(_) => "invalid_color",
            Self::InvalidDocument(_) => "invalid_document",
            Self::Gpu(_) => "gpu_error",
            Self::Encode(_) => "encode_error",
            Self::Asset(_) => "asset_error",
            Self::Io(_) => "io_error",
            Self::Json(_) => "json_error",
            Self::WorkspaceNotSet => "workspace_not_set",
            Self::PathEscape(_) => "path_escape",
            Self::Unsupported(_) => "unsupported",
        }
    }
}
