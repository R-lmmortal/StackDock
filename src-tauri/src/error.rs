use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Unauthorized(String),

    #[error("{prefix}{0}", prefix = crate::i18n::tr("数据库错误：", "Database error: "))]
    Db(#[from] rusqlite::Error),

    #[error("{prefix}{0}", prefix = crate::i18n::tr("JSON 解析失败：", "JSON parse error: "))]
    Json(#[from] serde_json::Error),

    #[error("{0}")]
    Internal(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
