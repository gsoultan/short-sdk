use std::collections::VecDeque;
use std::fmt;
use std::time::{Duration, SystemTime};

use kinetio_http::client::{Client as Http, ClientError, ClientResponse, Proxies};
use kinetio_http::codec::h1::Url;

use crate::call::{self, Call};
use crate::{AddedUser, Metrics, Result, Role, Stats, User, UserListOptions, UserPage};
use crate::{ApiError, Changes, Error, ImportResult, Link, ListOptions, NewLink, Page};

const FIRST_WAIT: Duration = Duration::from_millis(500);
/// A server that asks for a longer wait than this gets no second try.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// A page of 200 links with 20 long addresses each may be large.
const LARGEST_ANSWER: usize = 64 * 1024 * 1024;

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

    /// Make the client. It goes through the proxies that `HTTPS_PROXY`,
    /// `HTTP_PROXY` and `NO_PROXY` name.
    ///
    /// # Errors
    /// [`Error::Config`] when the address, the key or a proxy cannot be
    /// right.
    pub fn build(self) -> Result<Client> {
        let wrong = |what: String| Err(Error::Config(what));
        let base = self.base_url.trim_end_matches('/');
        if Url::parse(base).is_none() || base.contains(['?', '#']) {
            return wrong(format!("{:?} is not like https://sho.rt", self.base_url));
        }
        if self.key.is_empty() {
            return wrong("the API key is empty".to_owned());
        }
        if !self.key.bytes().all(|b| b.is_ascii_graphic()) {
            return wrong("the API key has a character no key has".to_owned());
        }
        let proxies = match Proxies::from_env() {
            Ok(proxies) => proxies,
            Err(name) => return wrong(format!("{name} is not the address of a proxy")),
        };
        Ok(Client {
            base: format!("{base}/api/v1/"),
            authorization: format!("Bearer {}", self.key),
            http: Http::builder()
                .timeout(self.timeout)
                .max_response_size(LARGEST_ANSWER)
                .proxies(proxies)
                .build(),
            retry: self.retry,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Retry {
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

impl From<ClientError> for Failure {
    fn from(e: ClientError) -> Failure {
        match e {
            ClientError::InvalidRequest(why) => Error::Config(why.to_owned()),
            ClientError::InvalidResponse | ClientError::TooLarge => Error::Answer(e.into()),
            _ => Error::Transport(e.into()),
        }
        .into()
    }
}

fn read<T>(call: &Call<T>, answer: &ClientResponse) -> Result<T, Failure> {
    let status = answer.status().as_u16();
    if (200..300).contains(&status) {
        return (call.read)(answer.body()).map_err(|e| Error::Answer(e.into()).into());
    }
    let seconds = answer.header("retry-after").and_then(|s| s.parse().ok());
    Err(Failure {
        error: ApiError::read(status, answer.header("location"), answer.body()).into(),
        asked: Duration::from_secs(seconds.unwrap_or(0)),
    })
}

/// Percent-encodes everything but what never needs it.
fn encode(url: &mut String, value: &str) {
    use fmt::Write;
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            url.push(b.into());
        } else {
            let _ = write!(url, "%{b:02X}");
        }
    }
}

/// Calls one short server with one API key. Cloning it is cheap, and the
/// clones share their connections.
///
/// It runs on kinetio and stays on the core that made it: make one for each
/// core, and keep it.
#[derive(Clone)]
pub struct Client {
    base: String,
    authorization: String,
    http: Http,
    retry: Retry,
}

// Without the key.
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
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

    /// A builder, to change the time limit or the retries.
    pub fn builder(base_url: impl Into<String>, key: impl Into<String>) -> Builder {
        Builder::new(base_url, key)
    }

    /// Make a short link.
    ///
    /// # Errors
    /// When the server refuses it or cannot be reached.
    pub async fn shorten(&self, link: NewLink) -> Result<Link> {
        self.send(call::shorten(link)?).await
    }

    /// Make up to [`MAX_IMPORT`](crate::MAX_IMPORT) links. The
    /// results are in the order of `links`, and one that fails does
    /// not stop the others, so look at each.
    ///
    /// # Errors
    /// When the server refuses all of them or cannot be reached.
    pub async fn import(&self, links: Vec<NewLink>) -> Result<Vec<ImportResult>> {
        self.send(call::import(links)?).await
    }

    /// Read a link.
    ///
    /// # Errors
    /// When there is no such link, or the server cannot be reached.
    pub async fn get(&self, id: i64) -> Result<Link> {
        self.send(call::get(id)).await
    }

    /// Change a link, and return it as it is now.
    ///
    /// # Errors
    /// When the server refuses it or cannot be reached.
    pub async fn update(&self, id: i64, changes: Changes) -> Result<Link> {
        self.send(call::update(id, &changes)?).await
    }

    /// Delete a link. It can be brought back in the app for a day.
    ///
    /// # Errors
    /// When there is no such link, or the server cannot be reached.
    pub async fn delete(&self, id: i64) -> Result<()> {
        self.send(call::delete(id)).await
    }

    /// Read one page of the account's links. [`Client::all`] reads
    /// them all.
    ///
    /// # Errors
    /// When the server refuses it or cannot be reached.
    pub async fn list(&self, options: ListOptions) -> Result<Page> {
        self.send(call::list(options)).await
    }

    /// Read the clicks of a link over some days, ending today (UTC):
    /// 1 to 730. The period is shorter if the account keeps clicks
    /// for less long.
    ///
    /// # Errors
    /// When there is no such link, or the server cannot be reached.
    pub async fn stats(&self, id: i64, days: u32) -> Result<Stats> {
        self.send(call::stats(id, days)).await
    }

    /// Draw the QR code of a link, as an SVG document. Without a
    /// host it is for the main domain.
    ///
    /// # Errors
    /// When no link can be there, or the server cannot be reached.
    pub async fn qr_code(&self, code: &str, host: Option<&str>) -> Result<String> {
        self.send(call::qr_code(code, host)).await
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
            page: VecDeque::new(),
            wanted: Some(options),
        }
    }

    /// Read one page of the server's users. [`Client::all_users`] reads them
    /// all.
    ///
    /// # Errors
    /// When the key may not manage users, or the server cannot be reached.
    pub async fn list_users(&self, options: UserListOptions) -> Result<UserPage> {
        self.send(call::list_users(options)).await
    }

    /// Go through the server's users, reading pages as they are needed.
    pub fn all_users(&self, options: UserListOptions) -> Users<'_> {
        Users {
            client: self,
            page: VecDeque::new(),
            wanted: Some(options),
        }
    }

    /// Make an account for someone, and return their first password.
    ///
    /// If the connection breaks, the account may have been made without its
    /// password reaching you. Then find it with [`Client::list_users`] and
    /// give it a new one with [`Client::reset_password`].
    ///
    /// # Errors
    /// [`Code::Conflict`](crate::Code::Conflict) when the address has an
    /// account. Also when the server refuses it or cannot be reached.
    pub async fn add_user(&self, email: &str, role: Role) -> Result<AddedUser> {
        self.send(call::add_user(email, role)?).await
    }

    /// Change what someone may do, and return them as they are now.
    ///
    /// # Errors
    /// When the server refuses it or cannot be reached.
    pub async fn set_role(&self, id: i64, role: Role) -> Result<User> {
        self.send(call::set_role(id, role)?).await
    }

    /// Remove someone from the team, which keeps their links.
    /// [`Client::restore_user`] brings them back within a day.
    ///
    /// # Errors
    /// [`Code::Conflict`](crate::Code::Conflict) for a [`Role::Member`],
    /// whose links are their own: give them another role first. Also when there is no such user, or the server cannot be reached.
    pub async fn remove_user(&self, id: i64) -> Result<()> {
        self.send(call::remove_user(id)).await
    }

    /// Bring back someone who was removed less than a day ago.
    ///
    /// # Errors
    /// When there is no such user, or the server cannot be reached.
    pub async fn restore_user(&self, id: i64) -> Result<()> {
        self.send(call::restore_user(id)).await
    }

    /// Give someone a new password, and return it. The server does not show
    /// it again.
    ///
    /// # Errors
    /// When there is no such user, or the server cannot be reached.
    pub async fn reset_password(&self, id: i64) -> Result<String> {
        self.send(call::reset_password(id)).await
    }

    /// Read what the server uses of its machine. It has the samples after a
    /// moment, or all the server still has for `None`. To follow them live,
    /// call it once every [`Metrics::interval`] with the
    /// [`at`](crate::Sample::at) of the newest sample you have.
    ///
    /// It needs the key of an administrator, with the permission for metrics.
    ///
    /// # Errors
    /// When the key may not read them, or the server cannot be reached.
    pub async fn metrics(&self, after: Option<SystemTime>) -> Result<Metrics> {
        self.send(call::metrics(after)).await
    }

    async fn send<T>(&self, call: Call<T>) -> Result<T> {
        let mut tries = 0;
        loop {
            let failure = match self.once(&call).await {
                Ok(answer) => return Ok(answer),
                Err(failure) => failure,
            };
            let Some(wait) = self.retry.after(tries, &failure, call.repeatable) else {
                return Err(failure.error);
            };
            kinetio::time::sleep(wait).await;
            tries += 1;
        }
    }

    async fn once<T>(&self, call: &Call<T>) -> Result<T, Failure> {
        let mut url = format!("{}{}", self.base, call.path);
        for (i, (name, value)) in call.query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(name);
            url.push('=');
            encode(&mut url, value);
        }
        let mut request = self
            .http
            .request(call.method, &url)
            .header("authorization", &self.authorization)
            .header("accept", "application/json")
            .header("user-agent", "short-sdk-rust");
        if let Some(body) = &call.body {
            request = request
                .header("content-type", "application/json")
                .body(body.clone());
        }
        read(call, &request.send().await?)
    }
}

/// The account's links, one after another. From [`Client::all`].
#[derive(Debug)]
#[must_use]
pub struct Links<'a> {
    client: &'a Client,
    page: VecDeque<Link>,
    /// The page to read next.
    wanted: Option<ListOptions>,
}

impl Links<'_> {
    /// The next link; `None` after the last.
    ///
    /// # Errors
    /// When a page cannot be read. Calling it again tries that page again.
    pub async fn next(&mut self) -> Result<Option<Link>> {
        while self.page.is_empty() {
            let Some(options) = self.wanted.clone() else {
                break;
            };
            let page = self.client.list(options.clone()).await?;
            self.page.extend(page.links);
            self.wanted = page.next.map(|next| options.cursor(next));
        }
        Ok(self.page.pop_front())
    }
}

/// The server's users, one after another. From [`Client::all_users`].
#[derive(Debug)]
#[must_use]
pub struct Users<'a> {
    client: &'a Client,
    page: VecDeque<User>,
    /// The page to read next.
    wanted: Option<UserListOptions>,
}

impl Users<'_> {
    /// The next user; `None` after the last.
    ///
    /// # Errors
    /// When a page cannot be read. Calling it again tries that page again.
    pub async fn next(&mut self) -> Result<Option<User>> {
        while self.page.is_empty() {
            let Some(options) = self.wanted.clone() else {
                break;
            };
            let page = self.client.list_users(options.clone()).await?;
            self.page.extend(page.users);
            self.wanted = page.next.map(|next| options.cursor(next));
        }
        Ok(self.page.pop_front())
    }
}

#[cfg(test)]
mod tests;
