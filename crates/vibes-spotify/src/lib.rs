//! Read-only Spotify checks. The caller owns consent and terminal interaction.
//! Dropping the attempt or session ends the local operation.
#![forbid(unsafe_code)]

mod api;
mod oauth;

pub use api::{Check, EXPIRED, SCOPE, Session};
pub use oauth::{Attempt, Grant};

/// Fixed, display-safe failure. Never expose provider responses or credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(&'static str);

impl Error {
    pub fn message(self) -> &'static str {
        self.0
    }
}

type Result<T> = std::result::Result<T, Error>;
