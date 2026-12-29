//! The API's times, which are Unix seconds, with 0 for none. The metrics
//! have milliseconds.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serializer, de::Error};

pub fn from_unix(seconds: i64) -> Option<SystemTime> {
    let d = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 {
        UNIX_EPOCH.checked_sub(d)
    } else {
        UNIX_EPOCH.checked_add(d)
    }
}

pub fn to_unix(t: SystemTime) -> i64 {
    let seconds = |d: Duration| i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => seconds(d),
        Err(e) => -seconds(e.duration()),
    }
}

pub fn to_millis(t: SystemTime) -> u128 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

pub fn read<'de, D: Deserializer<'de>>(d: D) -> Result<SystemTime, D::Error> {
    from_unix(i64::deserialize(d)?).ok_or_else(|| D::Error::custom("a time out of range"))
}

pub fn read_millis<'de, D: Deserializer<'de>>(d: D) -> Result<SystemTime, D::Error> {
    UNIX_EPOCH
        .checked_add(Duration::from_millis(u64::deserialize(d)?))
        .ok_or_else(|| D::Error::custom("a time out of range"))
}

pub fn read_optional<'de, D: Deserializer<'de>>(d: D) -> Result<Option<SystemTime>, D::Error> {
    Ok(match i64::deserialize(d)? {
        0 => None,
        s => from_unix(s),
    })
}

#[allow(clippy::ref_option)] // what serde calls it with
pub fn write_optional<S: Serializer>(t: &Option<SystemTime>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_i64(t.map_or(0, to_unix))
}
