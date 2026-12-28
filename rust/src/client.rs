use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use reqwest::header::{LOCATION, RETRY_AFTER};
use reqwest::{StatusCode, Url};

use crate::call::{self, Call};
use crate::{ApiError, Changes, Error, ImportResult, Link, ListOptions, NewLink, Page};
use crate::{Result, Stats};

const FIRST_WAIT: Duration = Duration::from_millis(500);
/// A server that asks for a longer wait than this gets no second try.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// Makes a client with other settings than the usual ones.
pub struct Builder {
    base_url: String,
    key: String,
    timeout: Duration,
    retry: Retry,
}

// Without the key.
impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl Builder {
    /// A client for the server at `base_url`, such as `https://sho.rt`, that
    /// uses an API key.
    pub fn new(base_url: impl Into<String>, key: impl Into<String>) -> Builder {
        Builder {
            base_url: base_url.into(),
            key: key.into(),
            timeout: Duration::from_secs(30),
            retry: Retry {
                times: 3,
                wait: FIRST_WAIT,
            },
        }
    }

    /// How long one try may take; 30 seconds unless set.
    #[must_use]
    pub fn timeout(mut self, timeout: Duration) -> Builder {
        self.timeout = timeout;
        self
    }

    /// How often a call is tried again, 3 times unless set; 0 turns it off.
    ///
    /// A call is tried again when the server is busy or cannot be reached,
    /// after a wait that doubles each time. That never makes a link twice.
    /// Deleting is tried again only when the server has said that it did
    /// nothing.
    #[must_use]
    pub fn retries(mut self, times: u32) -> Builder {
        self.retry.times = times;
        self
    }

    /// Make the client.
    ///
    /// # Errors
    /// [`Error::Config`] when the address or the key cannot be right.
    pub fn build(self) -> Result<Client> {
        let http = reqwest::Client::builder()
            .default_headers(self.headers()?)
            .timeout(self.timeout)
            // Following one would turn a POST into a GET.
            .redirect(reqwest::redirect::Policy::none())
            .build();
        Ok(Client {
            base: self.base()?,
            http: http.map_err(|e| Error::Config(e.to_string()))?,
            retry: self.retry,
        })
    }

    /// Make a client that needs no async runtime.
    ///
    /// # Errors
    /// [`Error::Config`] when the address or the key cannot be right.
    #[cfg(feature = "blocking")]
    pub fn build_blocking(self) -> Result<blocking::Client> {
        let http = reqwest::blocking::Client::builder()
            .default_headers(self.headers()?)
            .timeout(self.timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build();
        Ok(blocking::Client {
            base: self.base()?,
            http: http.map_err(|e| Error::Config(e.to_string()))?,
            retry: self.retry,
        })
    }

    fn base(&self) -> Result<Url> {
        let wrong = || Error::Config(format!("{:?} is not like https://sho.rt", self.base_url));
        let mut url = Url::parse(&self.base_url).map_err(|_| wrong())?;
        let web = matches!(url.scheme(), "https" | "http");
        if !web || url.query().is_some() || url.fragment().is_some() {
            return Err(wrong());
        }
        url.set_path(&format!("{}/api/v1/", url.path().trim_end_matches('/')));
        Ok(url)
    }

    fn headers(&self) -> Result<HeaderMap> {
        if self.key.is_empty() {
            return Err(Error::Config("the API key is empty".to_owned()));
        }
        let key = HeaderValue::from_str(&format!("Bearer {}", self.key));
        let mut key =
            key.map_err(|_| Error::Config("the API key has a character no key has".to_owned()))?;
        key.set_sensitive(true);
        Ok(HeaderMap::from_iter([
            (AUTHORIZATION, key),
            (ACCEPT, HeaderValue::from_static("application/json")),
            (
                reqwest::header::USER_AGENT,
                HeaderValue::from_static("short-sdk-rust"),
            ),
        ]))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Retry {
    times: u32,
    wait: Duration,
}

impl Retry {
    /// How long to wait before the next try; `None` to give up.
    fn after(self, tries: u32, failure: &Failure, repeatable: bool) -> Option<Duration> {
        if tries >= self.times || !failure.is_worth_retrying(repeatable) {
            return None;
        }
        let wait = self.wait.saturating_mul(1 << tries.min(10));
        let wait = wait.min(LONGEST_WAIT);
        // Up to half of it at random, so that clients do not all come back
        // at once.
        let wait = wait.mul_f64(1.0 - fastrand::f64() / 2.0);
        let wait = wait.max(failure.asked);
        (wait <= LONGEST_WAIT).then_some(wait)
    }
}

/// A failed try.
struct Failure {
    error: Error,
    /// How long the server asked to wait.
    asked: Duration,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure {
            error,
            asked: Duration::ZERO,
        }
    }
}

impl Failure {
    fn is_worth_retrying(&self, repeatable: bool) -> bool {
        match &self.error {
            Error::Api(e) => match e.status {
                429 | 503 => true,
                502 | 504 => repeatable,
                _ => false,
            },
            Error::Transport(_) => repeatable,
            Error::Answer(_) | Error::Config(_) => false,
        }
    }
}

fn lost(e: reqwest::Error) -> Error {
    Error::Transport(e.into())
}

fn read<T>(
    call: &Call<T>,
    status: StatusCode,
    headers: &HeaderMap,
    body: &[u8],
) -> Result<T, Failure> {
    if status.is_success() {
        return (call.read)(body).map_err(|e| Error::Answer(e.into()).into());
    }
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let seconds = text(RETRY_AFTER).and_then(|s| s.parse().ok()).unwrap_or(0);
    Err(Failure {
        error: ApiError::read(status, text(LOCATION), body).into(),
        asked: Duration::from_secs(seconds),
    })
}

/// Writes a client twice: `async` with `.await`, and without them.
macro_rules! client {
    ($(#[$doc:meta])* $http:ty, $sleep:path, [$($async:tt)?], [$($wait:tt)*]) => {
        $(#[$doc])*
        #[derive(Clone)]
        pub struct Client {
            pub(super) base: Url,
            pub(super) http: $http,
            pub(super) retry: Retry,
        }

        // Without the key.
        impl fmt::Debug for Client {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct("Client").field("base", &self.base.as_str()).finish_non_exhaustive()
            }
        }

        impl Client {
            /// A builder, to change the time limit or the retries.
            pub fn builder(base_url: impl Into<String>, key: impl Into<String>) -> Builder {
                Builder::new(base_url, key)
            }

            /// Make a short link.
            ///
            /// # Errors
            /// When the server refuses it or cannot be reached.
            pub $($async)? fn shorten(&self, link: NewLink) -> Result<Link> {
                self.send(call::shorten(link)?)$($wait)*
            }

            /// Make up to [`MAX_IMPORT`](crate::MAX_IMPORT) links. The
            /// results are in the order of `links`, and one that fails does
            /// not stop the others, so look at each.
            ///
            /// # Errors
            /// When the server refuses all of them or cannot be reached.
            pub $($async)? fn import(&self, links: Vec<NewLink>) -> Result<Vec<ImportResult>> {
                self.send(call::import(links)?)$($wait)*
            }

            /// Read a link.
            ///
            /// # Errors
            /// When there is no such link, or the server cannot be reached.
            pub $($async)? fn get(&self, id: i64) -> Result<Link> {
                self.send(call::get(id))$($wait)*
            }

            /// Change a link, and return it as it is now.
            ///
            /// # Errors
            /// When the server refuses it or cannot be reached.
            pub $($async)? fn update(&self, id: i64, changes: Changes) -> Result<Link> {
                self.send(call::update(id, &changes)?)$($wait)*
            }

            /// Delete a link. It can be brought back in the app for a day.
            ///
            /// # Errors
            /// When there is no such link, or the server cannot be reached.
            pub $($async)? fn delete(&self, id: i64) -> Result<()> {
                self.send(call::delete(id))$($wait)*
            }

            /// Read one page of the account's links. [`Client::all`] reads
            /// them all.
            ///
            /// # Errors
            /// When the server refuses it or cannot be reached.
            pub $($async)? fn list(&self, options: ListOptions) -> Result<Page> {
                self.send(call::list(options))$($wait)*
            }

            /// Read the clicks of a link over some days, ending today (UTC):
            /// 1 to 730. The period is shorter if the account keeps clicks
            /// for less long.
            ///
            /// # Errors
            /// When there is no such link, or the server cannot be reached.
            pub $($async)? fn stats(&self, id: i64, days: u32) -> Result<Stats> {
                self.send(call::stats(id, days))$($wait)*
            }

            /// Draw the QR code of a link, as an SVG document. Without a
            /// host it is for the main domain.
            ///
            /// # Errors
            /// When no link can be there, or the server cannot be reached.
            pub $($async)? fn qr_code(&self, code: &str, host: Option<&str>) -> Result<String> {
                self.send(call::qr_code(code, host))$($wait)*
            }

            $($async)? fn send<T>(&self, call: Call<T>) -> Result<T> {
                let mut tries = 0;
                loop {
                    let failure = match self.once(&call)$($wait)* {
                        Ok(answer) => return Ok(answer),
                        Err(failure) => failure,
                    };
                    let Some(wait) = self.retry.after(tries, &failure, call.repeatable) else {
                        return Err(failure.error);
                    };
                    $sleep(wait)$($wait)*;
                    tries += 1;
                }
            }

            $($async)? fn once<T>(&self, call: &Call<T>) -> Result<T, Failure> {
                let mut url = self.base.clone();
                url.set_path(&format!("{}{}", url.path(), call.path));
                if !call.query.is_empty() {
                    url.query_pairs_mut().extend_pairs(&call.query);
                }
                let mut request = self.http.request(call.method.clone(), url);
                if let Some(body) = &call.body {
                    request = request.header(CONTENT_TYPE, "application/json").body(body.clone());
                }
                let answer = request.send()$($wait)*.map_err(lost)?;
                let (status, headers) = (answer.status(), answer.headers().clone());
                let body = answer.bytes()$($wait)*.map_err(lost)?;
                read(call, status, &headers, &body)
            }
        }
    };
}

client! {
    /// Calls one short server with one API key. Use one for the whole
    /// program: clones share its connections. It needs a Tokio runtime.
    reqwest::Client, tokio::time::sleep, [async], [.await]
}

impl Client {
    /// A client for the server at `base_url`, such as `https://sho.rt`, that
    /// uses an API key.
    ///
    /// # Errors
    /// [`Error::Config`] when the address or the key cannot be right.
    pub fn new(base_url: impl Into<String>, key: impl Into<String>) -> Result<Client> {
        Builder::new(base_url, key).build()
    }

    /// Go through the account's links, reading pages as they are needed.
    ///
    /// ```no_run
    /// # async fn example(client: short_sdk::Client) -> short_sdk::Result<()> {
    /// let mut links = client.all(short_sdk::ListOptions::new());
    /// while let Some(link) = links.next().await? {
    ///     println!("{} {}", link.short_url, link.clicks);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn all(&self, options: ListOptions) -> Links<'_> {
        Links {
            client: self,
            pages: Pages::new(options),
        }
    }
}

/// The account's links, one after another. From [`Client::all`].
#[derive(Debug)]
#[must_use]
pub struct Links<'a> {
    client: &'a Client,
    pages: Pages,
}

impl Links<'_> {
    /// The next link; `None` after the last.
    ///
    /// # Errors
    /// When a page cannot be read. Calling it again tries that page again.
    pub async fn next(&mut self) -> Result<Option<Link>> {
        while self.pages.links.is_empty() {
            let Some(options) = self.pages.wanted.clone() else {
                break;
            };
            self.pages.add(self.client.list(options).await?);
        }
        Ok(self.pages.links.pop_front())
    }
}

#[derive(Debug)]
struct Pages {
    links: VecDeque<Link>,
    /// The page to read next.
    wanted: Option<ListOptions>,
}

impl Pages {
    fn new(options: ListOptions) -> Pages {
        Pages {
            links: VecDeque::new(),
            wanted: Some(options),
        }
    }

    fn add(&mut self, page: Page) {
        self.links.extend(page.links);
        self.wanted = match (self.wanted.take(), page.next) {
            (Some(options), Some(next)) => Some(options.cursor(next)),
            _ => None,
        };
    }
}

/// The same client without async, for programs that have no Tokio runtime.
/// Do not use it inside one: it would block it, and panics.
#[cfg(feature = "blocking")]
pub mod blocking {
    use super::*;

    client! {
        /// Calls one short server with one API key, and waits for the
        /// answers. Use one for the whole program: clones share its
        /// connections.
        reqwest::blocking::Client, std::thread::sleep, [], []
    }

    impl Client {
        /// A client for the server at `base_url`, such as `https://sho.rt`,
        /// that uses an API key.
        ///
        /// # Errors
        /// [`Error::Config`] when the address or the key cannot be right.
        pub fn new(base_url: impl Into<String>, key: impl Into<String>) -> Result<Client> {
            Builder::new(base_url, key).build_blocking()
        }

        /// Go through the account's links, reading pages as they are needed.
        /// It ends after the first error.
        ///
        /// ```no_run
        /// # fn example(client: short_sdk::blocking::Client) -> short_sdk::Result<()> {
        /// for link in client.all(short_sdk::ListOptions::new()) {
        ///     let link = link?;
        ///     println!("{} {}", link.short_url, link.clicks);
        /// }
        /// # Ok(())
        /// # }
        /// ```
        pub fn all(&self, options: ListOptions) -> Links<'_> {
            Links {
                client: self,
                pages: Pages::new(options),
            }
        }
    }

    /// The account's links, one after another. From [`Client::all`].
    #[derive(Debug)]
    #[must_use]
    pub struct Links<'a> {
        client: &'a Client,
        pages: Pages,
    }

    impl Iterator for Links<'_> {
        type Item = Result<Link>;

        fn next(&mut self) -> Option<Result<Link>> {
            while self.pages.links.is_empty() {
                match self.client.list(self.pages.wanted.clone()?) {
                    Ok(page) => self.pages.add(page),
                    Err(e) => {
                        self.pages.wanted = None;
                        return Some(Err(e));
                    }
                }
            }
            self.pages.links.pop_front().map(Ok)
        }
    }
}

#[cfg(test)]
mod tests;
