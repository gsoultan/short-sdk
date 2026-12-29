use std::fmt;
use std::time::SystemTime;

use serde::{Deserialize, Serialize, Serializer};

use crate::time;

/// The most links one import takes.
pub const MAX_IMPORT: usize = 200;

/// A short link.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Link {
    /// Its id.
    pub id: i64,
    /// The part after the slash.
    pub code: String,
    /// The domain it is on.
    pub host: String,
    /// The whole short address.
    pub short_url: String,
    /// Where it leads.
    pub url: String,
    /// Whether it works.
    pub status: Status,
    /// Every click so far.
    pub clicks: i64,
    /// When it stops working; `None` for never.
    #[serde(deserialize_with = "time::read_optional")]
    pub expires_at: Option<SystemTime>,
    /// Whether it asks for a password.
    pub has_password: bool,
    /// When it was made.
    #[serde(deserialize_with = "time::read")]
    pub created_at: SystemTime,
    /// The share of `url` in an A/B split.
    pub weight: i32,
    /// Country and device rules, and the other sides of an A/B split.
    pub targets: Vec<Target>,
    /// Clicks on each of the last 14 days (UTC), oldest first. Only links
    /// from a list have it.
    pub recent: Vec<i64>,
}

/// Whether a link works.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Status {
    /// It works.
    Active,
    /// Its end has passed.
    Expired,
    /// It leads somewhere unsafe, or the admin blocked it.
    Blocked,
    /// One this version does not know.
    #[serde(other)]
    Unknown,
}

/// A kind of device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Device {
    /// A phone.
    Phone,
    /// A tablet.
    Tablet,
    /// A laptop or desktop.
    Computer,
    /// One this version does not know.
    #[serde(other)]
    Unknown,
}

/// Another address a link can lead to. With a country or device it is a
/// rule: visitors who match go there. With neither it is a side of an A/B
/// split.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Target {
    /// Its id; `None` for a new one. Keep it in an update to keep the
    /// target's click counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    /// Where it leads.
    pub url: String,
    /// A country code such as `ID`; `None` for any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// `None` for any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<Device>,
    /// Its share of an A/B split, from 1 to 1,000; `None` is 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<i32>,
}

impl Target {
    /// A side of an A/B split, until it gets a country or device.
    pub fn new(url: impl Into<String>) -> Target {
        Target {
            id: None,
            url: url.into(),
            country: None,
            device: None,
            weight: None,
        }
    }

    /// Only for visitors from this country, a code such as `ID`.
    #[must_use]
    pub fn country(mut self, code: impl Into<String>) -> Target {
        self.country = Some(code.into());
        self
    }

    /// Only for visitors on this device.
    #[must_use]
    pub fn device(mut self, device: Device) -> Target {
        self.device = Some(device);
        self
    }

    /// Its share of an A/B split, from 1 to 1,000.
    #[must_use]
    pub fn weight(mut self, weight: i32) -> Target {
        self.weight = Some(weight);
        self
    }
}

#[allow(clippy::ref_option)] // what serde calls it with
fn write_targets<S: Serializer>(targets: &Option<Vec<Target>>, s: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct List<'a> {
        items: &'a [Target],
    }
    List {
        items: targets.as_deref().unwrap_or_default(),
    }
    .serialize(s)
}

/// A link to make.
#[derive(Clone, PartialEq, Serialize)]
pub struct NewLink {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    alias: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "time::write_optional"
    )]
    expires_at: Option<SystemTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<i32>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_targets"
    )]
    targets: Option<Vec<Target>>,
    pub(crate) request_id: Option<String>,
}

impl NewLink {
    /// A link to `url` with a random ending.
    pub fn new(url: impl Into<String>) -> NewLink {
        NewLink {
            url: url.into(),
            alias: None,
            host: None,
            expires_at: None,
            password: None,
            weight: None,
            targets: None,
            request_id: None,
        }
    }

    /// An ending of your own.
    #[must_use]
    pub fn alias(mut self, alias: impl Into<String>) -> NewLink {
        self.alias = Some(alias.into());
        self
    }

    /// One of your verified domains, in place of the main one.
    #[must_use]
    pub fn host(mut self, host: impl Into<String>) -> NewLink {
        self.host = Some(host.into());
        self
    }

    /// When it stops working.
    #[must_use]
    pub fn expires_at(mut self, at: SystemTime) -> NewLink {
        self.expires_at = Some(at);
        self
    }

    /// A password visitors must enter.
    #[must_use]
    pub fn password(mut self, password: impl Into<String>) -> NewLink {
        self.password = Some(password.into());
        self
    }

    /// The share of its own address in an A/B split, from 1 to 1,000.
    #[must_use]
    pub fn weight(mut self, weight: i32) -> NewLink {
        self.weight = Some(weight);
        self
    }

    /// Country and device rules, and the other sides of an A/B split.
    #[must_use]
    pub fn targets(mut self, targets: impl Into<Vec<Target>>) -> NewLink {
        self.targets = Some(targets.into());
        self
    }

    /// Your own name for this request, at most 64 characters. Sending it
    /// again returns the link it made before. Set it to repeat a call after
    /// your program restarts; without one, each call makes a new link.
    #[must_use]
    pub fn request_id(mut self, id: impl Into<String>) -> NewLink {
        self.request_id = Some(id.into());
        self
    }
}

// Without the password.
impl fmt::Debug for NewLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewLink")
            .field("url", &self.url)
            .field("alias", &self.alias)
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// What to change about a link. What is not set stays as it is.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Changes {
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    weight: Option<i32>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_targets"
    )]
    targets: Option<Vec<Target>>,
}

impl Changes {
    /// No changes yet.
    #[must_use]
    pub fn new() -> Changes {
        Changes::default()
    }

    /// Lead somewhere else.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Changes {
        self.url = Some(url.into());
        self
    }

    /// Stop working at this time, or never.
    #[must_use]
    pub fn expires_at(mut self, at: impl Into<Option<SystemTime>>) -> Changes {
        self.expires_at = Some(at.into().map_or(0, time::to_unix));
        self
    }

    /// Ask for this password.
    #[must_use]
    pub fn password(mut self, password: impl Into<String>) -> Changes {
        self.password = Some(password.into());
        self
    }

    /// Ask for no password.
    #[must_use]
    pub fn no_password(self) -> Changes {
        self.password("")
    }

    /// The new share of its own address in an A/B split.
    #[must_use]
    pub fn weight(mut self, weight: i32) -> Changes {
        self.weight = Some(weight);
        self
    }

    /// The new targets, in place of all it has; none to remove them.
    #[must_use]
    pub fn targets(mut self, targets: impl Into<Vec<Target>>) -> Changes {
        self.targets = Some(targets.into());
        self
    }
}

// Without the password.
impl fmt::Debug for Changes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Changes")
            .field("url", &self.url)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

/// The order of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Sort {
    /// The newest first.
    #[default]
    Newest,
    /// The most clicked first.
    Clicks,
}

/// Which links to list, and in what order. The default is all, newest
/// first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListOptions {
    query: Option<String>,
    status: Option<Status>,
    sort: Sort,
    limit: Option<u32>,
    pub(crate) cursor: Option<String>,
}

impl ListOptions {
    /// All links, newest first.
    #[must_use]
    pub fn new() -> ListOptions {
        ListOptions::default()
    }

    /// Only links whose code or address contains this.
    #[must_use]
    pub fn query(mut self, query: impl Into<String>) -> ListOptions {
        self.query = Some(query.into());
        self
    }

    /// Only links with this status.
    #[must_use]
    pub fn status(mut self, status: Status) -> ListOptions {
        self.status = Some(status);
        self
    }

    /// The order.
    #[must_use]
    pub fn sort(mut self, sort: Sort) -> ListOptions {
        self.sort = sort;
        self
    }

    /// How many links a page has, at most 200; 50 unless set.
    #[must_use]
    pub fn limit(mut self, limit: u32) -> ListOptions {
        self.limit = Some(limit);
        self
    }

    /// Go on after the page that had this as its [`Page::next`].
    #[must_use]
    pub fn cursor(mut self, cursor: impl Into<String>) -> ListOptions {
        self.cursor = Some(cursor.into());
        self
    }

    pub(crate) fn pairs(self) -> Vec<(&'static str, String)> {
        let status = self.status.map(|s| {
            match s {
                Status::Active => "active",
                Status::Expired => "expired",
                Status::Blocked => "blocked",
                Status::Unknown => "unknown",
            }
            .to_owned()
        });
        let sort = (self.sort == Sort::Clicks).then(|| "clicks".to_owned());
        [
            ("query", self.query),
            ("status", status),
            ("sort", sort),
            ("limit", self.limit.map(|l| l.to_string())),
            ("cursor", self.cursor),
        ]
        .into_iter()
        .filter_map(|(k, v)| Some((k, v?)))
        .collect()
    }
}

/// A part of a list.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[non_exhaustive]
pub struct Page {
    /// The links.
    pub links: Vec<Link>,
    /// The cursor of the next page; `None` on the last.
    #[serde(deserialize_with = "read_text")]
    pub next: Option<String>,
}

/// What became of one imported link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportResult {
    /// It worked, and this is its short address.
    Made(String),
    /// It did not, for this reason.
    Failed(String),
}

impl<'de> Deserialize<'de> for ImportResult {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Row {
            short_url: String,
            error: String,
        }
        let row = Row::deserialize(d)?;
        Ok(if row.error.is_empty() {
            ImportResult::Made(row.short_url)
        } else {
            ImportResult::Failed(row.error)
        })
    }
}

pub(crate) fn read_text<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    Ok(Some(String::deserialize(d)?).filter(|s| !s.is_empty()))
}
