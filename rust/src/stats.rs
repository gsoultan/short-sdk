use std::time::SystemTime;

use serde::Deserialize;

use crate::time;

/// The clicks of one link over a period.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Stats {
    /// Clicks in the period.
    pub clicks: i64,
    /// Different visitors in the period.
    pub visitors: i64,
    /// Every day of the period, oldest first.
    pub days: Vec<Day>,
    /// Sites the clicks came from, most first.
    pub referrers: Vec<Share>,
    /// Country codes such as `ID`, most first.
    pub countries: Vec<Share>,
    /// `phone`, `tablet` and `computer`, most first.
    pub devices: Vec<Share>,
    /// Browsers, most first.
    pub browsers: Vec<Share>,
    /// The link's addresses, most first.
    pub targets: Vec<TargetClicks>,
}

/// The clicks on one day.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Day {
    /// The start of the day in UTC.
    #[serde(deserialize_with = "time::read")]
    pub start: SystemTime,
    /// Its clicks.
    pub clicks: i64,
}

/// How many clicks had one value, such as one country.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Share {
    /// The value; empty when it is not known.
    pub name: String,
    /// Its clicks.
    pub clicks: i64,
}

/// How many clicks went to one address of a link.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct TargetClicks {
    /// The target's id; 0 for the link's own address.
    pub target_id: i64,
    /// Its clicks.
    pub clicks: i64,
    /// Its different visitors.
    pub visitors: i64,
}
