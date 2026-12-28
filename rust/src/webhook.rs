use std::time::SystemTime;

use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;

use crate::time;

/// The header of a webhook message with its signature.
pub const SIGNATURE_HEADER: &str = "X-Short-Signature";

/// How many seconds a message's time may be from ours.
const SIGNATURE_AGE: u64 = 5 * 60;

/// A webhook message.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Event {
    /// The same when a message is sent again, so remember it to handle each
    /// only once.
    pub id: i64,
    /// What happened.
    #[serde(rename = "event")]
    pub kind: EventKind,
    /// When it happened.
    #[serde(deserialize_with = "time::read")]
    pub created_at: SystemTime,
    /// The link it is about; `None` for a test.
    #[serde(default)]
    pub link: Option<EventLink>,
    /// The milestone; 0 for a test.
    #[serde(default)]
    pub clicks: i64,
}

/// What a webhook message is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[non_exhaustive]
pub enum EventKind {
    /// A link reached 100, 1,000, 10,000 or 100,000 clicks.
    #[serde(rename = "link.milestone")]
    Milestone,
    /// A test sent from the app.
    #[serde(rename = "test")]
    Test,
    /// One this version does not know, to be ignored.
    #[serde(other)]
    Unknown,
}

/// The link a webhook message is about.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct EventLink {
    /// Its id.
    pub id: i64,
    /// The part after the slash.
    pub code: String,
    /// The whole short address.
    pub short_url: String,
}

/// Why a webhook message was refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WebhookError {
    /// It is not from the server, or is old.
    #[error("the webhook signature is wrong or old")]
    Signature,
    /// The secret is empty, so anyone could have signed it.
    #[error("the webhook secret is empty")]
    NoSecret,
    /// It is signed, but makes no sense.
    #[error("the webhook message makes no sense")]
    Body(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Check that a webhook message came from the server, and read it.
///
/// Give it the webhook's signing secret, the message's
/// [`SIGNATURE_HEADER`] and its body as it arrived.
///
/// # Errors
/// [`WebhookError::Signature`] when the message is not signed with the
/// secret, or was not in the last five minutes.
pub fn parse(secret: &str, signature: &str, body: &[u8]) -> Result<Event, WebhookError> {
    parse_at(secret, signature, body, time::to_unix(SystemTime::now()))
}

fn parse_at(secret: &str, signature: &str, body: &[u8], now: i64) -> Result<Event, WebhookError> {
    if secret.is_empty() {
        return Err(WebhookError::NoSecret);
    }
    if !is_signed(secret, signature, body, now) {
        return Err(WebhookError::Signature);
    }
    serde_json::from_slice(body).map_err(|e| WebhookError::Body(e.into()))
}

fn is_signed(secret: &str, signature: &str, body: &[u8], now: i64) -> bool {
    let part = |name: &str| {
        let mut parts = signature
            .split(',')
            .filter_map(|p| p.trim().split_once('='));
        parts.find(|(n, _)| *n == name).map(|(_, value)| value)
    };
    let (Some(at), Some(sum)) = (part("t"), part("v1").and_then(unhex)) else {
        return false;
    };
    let Ok(sent) = at.parse::<i64>() else {
        return false;
    };
    let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(at.as_bytes());
    mac.update(b".");
    mac.update(body);
    // In constant time.
    mac.verify_slice(&sum).is_ok() && now.abs_diff(sent) <= SIGNATURE_AGE
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let digit = |b: u8| char::from(b).to_digit(16);
    let pairs = s.as_bytes().chunks(2);
    pairs
        .map(|p| match *p {
            [a, b] => u8::try_from(digit(a)? * 16 + digit(b)?).ok(),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_700_000_000;
    /// The signature the server's own test has for "{}".
    const KNOWN: &str =
        "t=1700000000,v1=be8cb8325f2202445260a855532f967e30ad2a9394ce28da66ee02880ddcb661";

    #[test]
    fn signatures() {
        assert!(is_signed("whsec_x", KNOWN, b"{}", AT + 299));
        let later = KNOWN.replace("t=1700000000", "t=1700000001");
        for (secret, signature, body, now) in [
            ("whsec_y", KNOWN, "{}", AT),
            ("whsec_x", KNOWN, "{ }", AT),
            ("whsec_x", &later, "{}", AT),
            ("whsec_x", KNOWN, "{}", AT + 301),
            ("whsec_x", KNOWN, "{}", AT - 301),
            ("whsec_x", "", "{}", AT),
            ("whsec_x", "t=1700000000", "{}", AT),
            ("whsec_x", "t=1700000000,v1=", "{}", AT),
            ("whsec_x", "t=1700000000,v1=zz", "{}", AT),
            ("whsec_x", "t=1700000000,v1=é", "{}", AT),
        ] {
            let e = parse_at(secret, signature, body.as_bytes(), now).unwrap_err();
            assert!(matches!(e, WebhookError::Signature), "{signature} {now}");
        }
        assert!(matches!(
            parse("", KNOWN, b"{}"),
            Err(WebhookError::NoSecret)
        ));
    }

    #[test]
    fn messages() {
        let read = |s: &str| serde_json::from_str::<Event>(s).unwrap();
        let e = read(
            r#"{"id":7,"event":"link.milestone","created_at":1700000000,"link":{"id":3,"code":"launch","short_url":"https://sho.rt/launch"},"clicks":1000}"#,
        );
        assert_eq!((e.id, e.kind, e.clicks), (7, EventKind::Milestone, 1000));
        assert_eq!(e.link.unwrap().code, "launch");
        let e = read(r#"{"id":8,"event":"test","created_at":1700000000}"#);
        assert_eq!((e.kind, e.link), (EventKind::Test, None));
        let e = read(r#"{"id":9,"event":"link.new","created_at":1700000000}"#);
        assert_eq!(e.kind, EventKind::Unknown);
    }
}
