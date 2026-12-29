use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;

/// The result of a call.
pub type Result<T, E = Error> = std::result::Result<T, E>;

type Cause = Box<dyn std::error::Error + Send + Sync>;

/// Why a call failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The server said no.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// The server could not be reached, or its answer did not arrive whole.
    #[error("the server gave no answer")]
    Transport(#[source] Cause),
    /// The answer makes no sense, so it is likely not from a short server.
    #[error("the answer is not from a short server")]
    Answer(#[source] Cause),
    /// The client cannot be made this way.
    #[error("{0}")]
    Config(String),
}

impl Error {
    /// The kind of failure, when the server said no.
    #[must_use]
    pub fn code(&self) -> Option<Code> {
        match self {
            Error::Api(e) => Some(e.code),
            _ => None,
        }
    }
}

/// An answer that says a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ApiError {
    /// The HTTP status.
    pub status: u16,
    /// The kind of failure.
    pub code: Code,
    /// What went wrong, in words fit to show people.
    pub message: String,
    /// The problem with each field that had one, such as `alias`.
    pub fields: BTreeMap<String, String>,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (HTTP {})", self.message, self.status)
    }
}

impl std::error::Error for ApiError {}

/// A kind of failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Code {
    /// Something in the request is wrong. [`ApiError::fields`] says what.
    Invalid,
    /// The API key is wrong or was turned off.
    Unauthorized,
    /// The key may not do this.
    Forbidden,
    /// There is no such link or user.
    NotFound,
    /// The alias or a user's address is taken, or that user cannot be
    /// changed this way.
    Conflict,
    /// There were too many calls. Wait a minute.
    RateLimited,
    /// The server is busy.
    Unavailable,
    /// The server took too long.
    Timeout,
    /// The server failed.
    Internal,
    /// Another one, or an answer from something else, such as a proxy.
    #[serde(other)]
    Unknown,
}

impl ApiError {
    pub(crate) fn read(status: u16, location: Option<&str>, body: &[u8]) -> Self {
        #[derive(Deserialize)]
        struct Answer {
            error: Inner,
        }
        #[derive(Deserialize)]
        struct Inner {
            code: Code,
            message: String,
            #[serde(default)]
            fields: BTreeMap<String, String>,
        }
        if let Ok(Answer { error: e }) = serde_json::from_slice(body) {
            return ApiError {
                status,
                code: e.code,
                message: e.message,
                fields: e.fields,
            };
        }
        let message = match location {
            Some(to) => {
                format!("the server's address redirects to {to}; use the address it leads to")
            }
            None => "the answer is not from a short server".to_owned(),
        };
        ApiError {
            status,
            code: Code::Unknown,
            message,
            fields: BTreeMap::new(),
        }
    }
}
