use serde::{Deserialize, Serialize};
use std::fmt;

pub mod codes {
    pub const INVALID_ARGUMENT: &str = "INVALID_ARGUMENT";
    pub const WORKSPACE_NOT_FOUND: &str = "WORKSPACE_NOT_FOUND";
    pub const NOT_FOUND: &str = "NOT_FOUND";
    pub const PATH_ESCAPE: &str = "PATH_ESCAPE";
    pub const INVALID_MOUNT_NAME: &str = "INVALID_MOUNT_NAME";
    pub const CONFLICT: &str = "CONFLICT";
    pub const SCAN_RUNNING: &str = "SCAN_RUNNING";
    pub const CANCELLED: &str = "CANCELLED";
    pub const IO: &str = "IO";
    pub const DB: &str = "DB";
    pub const INTERNAL: &str = "INTERNAL";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl AppError {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(codes::INVALID_ARGUMENT, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(codes::NOT_FOUND, message)
    }

    pub fn workspace(message: impl Into<String>) -> Self {
        Self::new(codes::WORKSPACE_NOT_FOUND, message)
    }

    pub fn path_escape(message: impl Into<String>) -> Self {
        Self::new(codes::PATH_ESCAPE, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(codes::CONFLICT, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(codes::IO, message)
    }

    pub fn db(message: impl Into<String>) -> Self {
        Self::new(codes::DB, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(codes::INTERNAL, message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::new(codes::IO, format!("文件系统操作失败：{err}"))
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        AppError::new(codes::DB, format!("数据库操作失败：{err}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        AppError::new(codes::INTERNAL, format!("JSON 处理失败：{err}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;
