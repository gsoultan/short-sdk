use std::fmt;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::link::read_text;
use crate::time;

/// What someone may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Role {
    /// Everything.
    Administrator,
    /// Change the team's links.
    Operator,
    /// Only read the team's links.
    Viewer,
    /// Have only links of their own, as people who signed up by themselves.
    Member,
    /// One this version does not know.
    #[serde(other)]
    Unknown,
}

/// Someone with an account on the server.
///
/// The calls for users need the key of an administrator, with the permission
/// for users. No key can add, change or remove an administrator.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct User {
    /// Their id.
    pub id: i64,
    /// What they sign in with.
    pub email: String,
    /// What they may do.
    pub role: Role,
    /// How many links they made.
    pub links: i64,
    /// When the account was made.
    #[serde(deserialize_with = "time::read")]
    pub created_at: SystemTime,
    /// Whether an administrator has shut them out.
    pub suspended: bool,
}

/// A new user with their first password.
#[derive(Clone, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct AddedUser {
    /// The user.
    pub user: User,
    /// What they sign in with. The server does not show it again.
    pub password: String,
}

// Without the password.
impl fmt::Debug for AddedUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddedUser")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// Which users to list; all of them unless narrowed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserListOptions {
    query: Option<String>,
    limit: Option<u32>,
    cursor: Option<String>,
}

impl UserListOptions {
    /// All users.
    pub fn new() -> UserListOptions {
        UserListOptions::default()
    }

    /// Only users whose address contains this.
    #[must_use]
    pub fn query(mut self, text: impl Into<String>) -> UserListOptions {
        self.query = Some(text.into());
        self
    }

    /// How many users a page has.
    #[must_use]
    pub fn limit(mut self, limit: u32) -> UserListOptions {
        self.limit = Some(limit);
        self
    }

    /// Start at [`UserPage::next`] of the page before.
    #[must_use]
    pub fn cursor(mut self, cursor: impl Into<String>) -> UserListOptions {
        self.cursor = Some(cursor.into());
        self
    }

    pub(crate) fn pairs(self) -> Vec<(&'static str, String)> {
        [
            ("query", self.query),
            ("limit", self.limit.map(|l| l.to_string())),
            ("cursor", self.cursor),
        ]
        .into_iter()
        .filter_map(|(k, v)| Some((k, v?)))
        .collect()
    }
}

/// A part of a list of users.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct UserPage {
    /// The users.
    pub users: Vec<User>,
    /// The cursor of the next page; `None` on the last.
    #[serde(deserialize_with = "read_text")]
    pub next: Option<String>,
}
