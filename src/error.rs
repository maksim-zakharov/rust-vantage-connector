//! Ошибки клиента Vantage Web Trading.

use thiserror::Error;

/// Результат операций крейта.
pub type Result<T> = std::result::Result<T, Error>;

/// Ошибка клиента.
#[derive(Debug, Error)]
pub enum Error {
    /// Не задана торговая сессия (account / crm / trade-token).
    #[error("vantage: не задана сессия (account/crmUserId/trade-token)")]
    MissingSession,
    /// Не задан userToken для account/login.
    #[error("vantage: не задан userToken")]
    MissingUserToken,
    /// Не заданы email/password для portal login.
    #[error("vantage: не заданы email/password")]
    MissingPortalCredentials,
    /// Upstream вернул code != 0.
    #[error("vantage: api code={code} msg={msg}")]
    Api {
        /** Код ответа. */
        code: i64,
        /** Сообщение. */
        msg: String,
    },
    /// HTTP статус вне 2xx.
    #[error("vantage: HTTP {status}: {body}")]
    Http {
        /** Статус. */
        status: u16,
        /** Тело (усечённое). */
        body: String,
    },
    /// Пустой symbol / period.
    #[error("vantage: пустой symbol или period")]
    InvalidParams,
    /// Неподдерживаемый TF.
    #[error("vantage: неподдерживаемый tf {0:?}")]
    UnsupportedTf(String),
    /// Символ не найден.
    #[error("vantage: символ {0:?} не найден")]
    SymbolNotFound(String),
    /// Ошибка парсинга / протокола.
    #[error("vantage: {0}")]
    Protocol(String),
    /// WebSocket.
    #[error("vantage ws: {0}")]
    WebSocket(String),
    /// HTTP client.
    #[error("vantage http: {0}")]
    Reqwest(#[from] reqwest::Error),
    /// JSON.
    #[error("vantage json: {0}")]
    Json(#[from] serde_json::Error),
    /// URL.
    #[error("vantage url: {0}")]
    Url(#[from] url::ParseError),
    /// I/O.
    #[error("vantage io: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    /// Короткое сообщение протокола.
    pub(crate) fn protocol(msg: impl Into<String>) -> Self {
        Self::Protocol(msg.into())
    }

    /// WS-ошибка.
    pub(crate) fn ws(msg: impl Into<String>) -> Self {
        Self::WebSocket(msg.into())
    }
}
