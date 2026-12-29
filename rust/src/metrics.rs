use std::time::{Duration, SystemTime};

use serde::{Deserialize, Deserializer};

use crate::time;

/// What the server uses of its machine. A field that is `None` is one that
/// the server cannot tell, as is common outside Linux.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Metrics {
    /// The last few minutes, oldest first.
    pub samples: Vec<Sample>,
    /// The time between two samples.
    #[serde(rename = "interval_ms", deserialize_with = "read_interval")]
    pub interval: Duration,
    /// When the server started.
    #[serde(deserialize_with = "time::read")]
    pub started_at: SystemTime,
    /// How many processor cores the machine has.
    pub cores: u32,
    /// The machine's memory in bytes.
    pub memory_total: Option<u64>,
    /// Free bytes of the disk with the server's data.
    pub disk_free: Option<u64>,
    /// All bytes of that disk.
    pub disk_total: Option<u64>,
    /// The size of the links on disk, in bytes.
    pub database_bytes: u64,
    /// The size of the click history on disk, in bytes.
    pub history_bytes: u64,
    /// How many clicks were not recorded since the start, because there were
    /// too many at once.
    pub clicks_dropped: u64,
}

/// What the server used at one moment. A field that is `None` is one that
/// the server cannot tell.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Sample {
    /// When it was taken.
    #[serde(deserialize_with = "time::read_millis")]
    pub at: SystemTime,
    /// How many visits there were each second.
    pub visits: f64,
    /// The server's share of all cores, in percent.
    pub cpu: Option<f64>,
    /// The share that everything on the machine uses.
    pub machine_cpu: Option<f64>,
    /// The bytes the server uses.
    pub memory: Option<u64>,
    /// The bytes that everything on the machine uses.
    pub machine_memory: Option<u64>,
}

fn read_interval<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
    Ok(Duration::from_millis(u64::deserialize(d)?))
}
