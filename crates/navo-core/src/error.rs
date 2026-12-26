use crate::tr;
use std::fmt;

/// Error type shared by providers, the engine and the UI.
///
/// Messages are user facing, in the interface language ([`crate::i18n`]);
/// keep them short.
#[derive(Debug)]
pub enum Error {
    NotLoggedIn,
    NeedsSetup(String),
    SubscriptionRequired(String),
    Unsupported,
    NotFound,
    Unavailable,
    Network(String),
    Api(String),
    RateLimited,
    Playback(String),
    Io(std::io::Error),
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (head, detail): (&str, Option<&dyn fmt::Display>) = match self {
            Self::NotLoggedIn => {
                (tr!("нужно войти в аккаунт", "sign-in needed", "akkauntga kiriş kerak"), None)
            }
            Self::NeedsSetup(m) => (tr!("нужна настройка", "setup needed", "sozlaş kerak"), Some(m)),
            Self::SubscriptionRequired(m) => {
                (tr!("нужна подписка", "subscription needed", "obuna kerak"), Some(m))
            }
            Self::Unsupported => (tr!("не поддерживается", "not supported", "qöllab-quvvatlanmaydi"), None),
            Self::NotFound => (tr!("не найдено", "not found", "topilmadi"), None),
            Self::Unavailable => (tr!("трек недоступен", "track unavailable", "trek mavjud emas"), None),
            Self::Network(m) => (tr!("сеть", "network", "tarmoq"), Some(m)),
            Self::Api(m) => (
                tr!("сервис ответил ошибкой", "the service returned an error", "servis xato qaytardi"),
                Some(m),
            ),
            Self::RateLimited => (
                tr!(
                    "слишком много запросов, попробуйте позже",
                    "too many requests, try again later",
                    "sörövlar juda köp, keyinroq urinib köring"
                ),
                None,
            ),
            Self::Playback(m) => (tr!("ошибка воспроизведения", "playback error", "ijro xatosi"), Some(m)),
            Self::Io(e) => return e.fmt(f),
            Self::Other(m) => return f.write_str(m),
        };
        match detail {
            Some(d) => write!(f, "{head}: {d}"),
            None => f.write_str(head),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => e.source(),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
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
