//! A client for the API of a [short](https://github.com/gsoultan/short)
//! server, the URL shortener you run yourself.
//!
//! Make a key under API keys in the app, then:
//!
//! ```no_run
//! # async fn example() -> short_sdk::Result<()> {
//! use short_sdk::{Client, NewLink};
//!
//! let client = Client::new("https://sho.rt", "sk_…")?;
//! let link = client.shorten(NewLink::new("https://example.com/a/long/address").alias("launch")).await?;
//! println!("{}", link.short_url);
//! # Ok(())
//! # }
//! ```
//!
//! It runs on [kinetio](https://github.com/gsoultan/kinetio), without Tokio.
//! Code that is not async can wait for a call with `kinetio::block_on`.
//!
//! Calls that fail in passing are tried again; see [`Builder::retries`].
//! [`parse_webhook`] checks and reads what a server's webhooks send.

mod call;
mod client;
mod error;
mod link;
mod metrics;
mod stats;
mod time;
mod user;
mod webhook;

pub use client::{Builder, Client, Links, Users};
pub use error::{ApiError, Code, Error, Result};
pub use link::{
    Changes, Device, ImportResult, Link, ListOptions, MAX_IMPORT, NewLink, Page, Sort, Status,
    Target,
};
pub use metrics::{Metrics, Sample};
pub use stats::{Day, Share, Stats, TargetClicks};
pub use user::{AddedUser, Role, User, UserListOptions, UserPage};
pub use webhook::{
    Event, EventKind, EventLink, SIGNATURE_HEADER, WebhookError, parse as parse_webhook,
};

/// Compiles the examples in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
