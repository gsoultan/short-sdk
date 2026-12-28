//! What each call sends and how its answer is read, whichever client sends
//! it.

use reqwest::Method;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{Changes, Error, ImportResult, Link, ListOptions, NewLink, Page, Result, Stats};

type Read<T> = fn(&[u8]) -> serde_json::Result<T>;

pub struct Call<T> {
    pub method: Method,
    pub path: String,
    pub query: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    /// Whether sending it twice does the same as sending it once.
    pub repeatable: bool,
    pub read: Read<T>,
}

fn json<T: DeserializeOwned>(body: &[u8]) -> serde_json::Result<T> {
    serde_json::from_slice(body)
}

impl<T> Call<T> {
    fn new(method: Method, path: impl Into<String>, read: Read<T>) -> Call<T> {
        Call {
            method,
            path: path.into(),
            query: Vec::new(),
            body: None,
            repeatable: true,
            read,
        }
    }

    fn body(mut self, body: &impl Serialize) -> Result<Call<T>> {
        let body = serde_json::to_vec(body).map_err(|e| Error::Config(e.to_string()))?;
        self.body = Some(body);
        Ok(self)
    }
}

/// Gives a link a request id, which makes it safe to send again.
fn named(mut link: NewLink) -> NewLink {
    let random = || format!("{:016x}{:016x}", fastrand::u64(..), fastrand::u64(..));
    link.request_id.get_or_insert_with(random);
    link
}

pub fn shorten(link: NewLink) -> Result<Call<Link>> {
    Call::new(Method::POST, "links", json).body(&named(link))
}

pub fn import(links: Vec<NewLink>) -> Result<Call<Vec<ImportResult>>> {
    #[derive(Serialize)]
    struct Links {
        links: Vec<NewLink>,
    }
    #[derive(Deserialize)]
    struct Rows {
        rows: Vec<ImportResult>,
    }
    let read = |body: &[u8]| Ok(json::<Rows>(body)?.rows);
    Call::new(Method::POST, "links/import", read).body(&Links {
        links: links.into_iter().map(named).collect(),
    })
}

pub fn get(id: i64) -> Call<Link> {
    Call::new(Method::GET, format!("links/{id}"), json)
}

pub fn update(id: i64, changes: &Changes) -> Result<Call<Link>> {
    Call::new(Method::PATCH, format!("links/{id}"), json).body(changes)
}

pub fn delete(id: i64) -> Call<()> {
    let mut call = Call::new(Method::DELETE, format!("links/{id}"), |_| Ok(()));
    call.repeatable = false;
    call
}

pub fn list(options: ListOptions) -> Call<Page> {
    let mut call = Call::new(Method::GET, "links", json);
    call.query = options.pairs();
    call
}

pub fn stats(id: i64, days: u32) -> Call<Stats> {
    let mut call = Call::new(Method::GET, format!("links/{id}/stats"), json);
    call.query = vec![("days", days.to_string())];
    call
}

pub fn qr_code(code: &str, host: Option<&str>) -> Call<String> {
    #[derive(Deserialize)]
    struct QrCode {
        svg: String,
    }
    let mut call = Call::new(Method::GET, "qr", |body| Ok(json::<QrCode>(body)?.svg));
    call.query = vec![("code", code.to_owned())];
    call.query.extend(host.map(|h| ("host", h.to_owned())));
    call
}
