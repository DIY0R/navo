/// Error type shared by providers, the engine and the UI.
///
/// Messages are user facing (Russian), keep them short.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("нужно войти в аккаунт")]
    NotLoggedIn,
    #[error("нужна настройка: {0}")]
    NeedsSetup(String),
    #[error("нужна подписка: {0}")]
    SubscriptionRequired(String),
    #[error("не поддерживается")]
    Unsupported,
    #[error("не найдено")]
    NotFound,
    #[error("трек недоступен")]
    Unavailable,
    #[error("сеть: {0}")]
    Network(String),
    #[error("сервис ответил ошибкой: {0}")]
    Api(String),
    #[error("слишком много запросов, попробуйте позже")]
    RateLimited,
    #[error("ошибка воспроизведения: {0}")]
    Playback(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn other(msg: impl std::fmt::Display) -> Self {
        Self::Other(msg.to_string())
    }
    pub fn api(msg: impl std::fmt::Display) -> Self {
        Self::Api(msg.to_string())
    }
    pub fn network(msg: impl std::fmt::Display) -> Self {
        Self::Network(msg.to_string())
    }
    /// True when re-trying the same request later could succeed.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Network(_) | Self::RateLimited)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
