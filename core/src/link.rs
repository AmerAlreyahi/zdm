//! Talking to a site: the client, what a link says about its file, and what can go wrong.
use crate::guard::{Guard, Http, Inside};
use crate::remote::{Refused, Remote};
use crate::{Problem, Visit, names};
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Response, StatusCode, Url};
use std::time::{Duration, SystemTime};

/// A longer wait than this is treated as this long.
const MAX_WAIT: Duration = Duration::from_secs(300);

pub(crate) fn client(read_timeout: Duration, guard: Guard) -> reqwest::Result<Http> {
    Http::new(guard, || {
        reqwest::Client::builder()
            // One HTTP/2 connection would carry every part, and splitting would gain nothing.
            .http1_only()
            .user_agent(concat!("ZDM/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(read_timeout)
            // `fetch` follows them itself: at each step it has to decide anew what a site may be told.
            .redirect(Policy::none())
            // A link can hold a token; don't hand it to the next site.
            .referer(false)
    })
}

/// Whether nobody was asked, because the name leads to an address inside of the network.
fn leads_inside(e: &reqwest::Error) -> bool {
    let first = std::error::Error::source(e);
    std::iter::successors(first, |e| e.source()).any(|e| e.is::<Inside>())
}

/// More steps than this lead nowhere.
const HOPS: usize = 10;

const UNPROTECTED: &str =
    "This link moves from a protected address (https) to an unprotected one (http), so ZDM didn't follow it.";

const INSIDE: &str = "This link leads into the network of the server, so ZDM didn't follow it.";

/// The link if it is one ZDM downloads.
pub(crate) fn web(url: &str) -> Option<Url> {
    let url = Url::parse(url.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// The link if it is for a file on a server that somebody signs in to.
pub(crate) fn on_a_server(url: &str) -> Option<Url> {
    let url = Url::parse(url.trim()).ok()?;
    (crate::remote::is_server(url.scheme()) && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// Asks for a file and follows where the site sends it. The sign-in goes only to the site of `link`, the address the
/// person gave, and no more once the way has left it: `at_home` says whether it was still there so far, and the answer
/// says so again.
pub(crate) async fn fetch(
    http: &Http,
    start: Url,
    link: &Url,
    visit: &Visit,
    extra: &HeaderMap,
    mut at_home: bool,
) -> Result<(Response, bool), Fail> {
    let mut url = start;
    for _ in 0..=HOPS {
        at_home &= url.origin() == link.origin();
        let mut headers = extra.clone();
        // The bytes as they are on the site.
        headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        let told = [
            (header::REFERER, referrer(visit, &url, at_home)),
            (header::USER_AGENT, visit.user_agent.clone()),
            (header::COOKIE, visit.cookies.clone().filter(|_| at_home)),
        ];
        for (name, value) in told {
            // What can't stand in a header is left out, so nothing can be smuggled in.
            if let Some(mut value) = value.and_then(|v| HeaderValue::from_str(&v).ok()) {
                value.set_sensitive(name == header::COOKIE);
                headers.insert(name, value);
            }
        }
        let client = http.for_step(&url, link).map_err(|_| Fail::Inside)?;
        let response = client.get(url.clone()).headers(headers).send().await;
        let response = response.map_err(|e| if leads_inside(&e) { Fail::Inside } else { Fail::Network })?;
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Ok((response, at_home));
        }
        let next = text(response.headers(), &header::LOCATION).and_then(|to| url.join(to).ok());
        let next = next.filter(|next| matches!(next.scheme(), "http" | "https")).ok_or(Fail::BadReply)?;
        if lost_protection(&url, &next) {
            return Err(Fail::Unprotected);
        }
        url = next;
    }
    Err(Fail::Network)
}

fn lost_protection(from: &Url, to: &Url) -> bool {
    from.scheme() == "https" && to.scheme() != "https"
}

/// Another site only learns which site the person came from, and an unprotected one nothing of a protected one.
fn referrer(visit: &Visit, to: &Url, at_home: bool) -> Option<String> {
    let whole = visit.referrer.as_ref()?;
    let from = web(whole)?;
    if lost_protection(&from, to) {
        return None;
    }
    Some(if at_home { whole.clone() } else { format!("{}/", from.origin().ascii_serialization()) })
}

/// Why one try didn't work.
#[derive(Debug)]
pub(crate) enum Fail {
    /// No answer, or it broke off.
    Network,
    /// The site said no. The wait is what it asked for.
    Status(StatusCode, Option<Duration>),
    /// The answer doesn't match the question.
    BadReply,
    Changed,
    /// A redirect from https to http.
    Unprotected,
    /// A site led a server to a place inside of its own network.
    Inside,
    /// Nobody is signed in to the server.
    SignIn,
    /// What a server said, in words for a person.
    Said(String),
}

impl From<Refused> for Fail {
    fn from(why: Refused) -> Self {
        match why {
            Refused::Unreachable => Self::Network,
            Refused::SignIn => Self::SignIn,
            Refused::Said(words) => Self::Said(words),
        }
    }
}

impl Fail {
    pub fn of(response: &Response) -> Self {
        Self::Status(response.status(), retry_after(response.headers()))
    }

    /// Trying again can't help.
    pub fn hopeless(&self) -> bool {
        self.expired() || matches!(self, Self::Unprotected | Self::Inside | Self::SignIn | Self::Said(_))
    }

    pub fn expired(&self) -> bool {
        matches!(self, Self::Status(s, _) if matches!(s.as_u16(), 401 | 403 | 404 | 410))
    }

    pub fn wait(&self) -> Option<Duration> {
        match self {
            Self::Status(_, wait) => *wait,
            _ => None,
        }
    }

    /// What the list says once trying again has stopped.
    pub fn problem(&self) -> Problem {
        match self {
            _ if self.expired() => Problem::LinkExpired,
            Self::Changed => Problem::Changed,
            Self::Unprotected => Problem::Other { message: UNPROTECTED.into() },
            Self::Inside => Problem::Other { message: INSIDE.into() },
            Self::SignIn => Problem::SignIn,
            Self::Said(words) => Problem::Other { message: words.clone() },
            Self::Network => Problem::Unreachable,
            Self::Status(s, _) if s.is_server_error() || s.as_u16() == 429 => Problem::Unreachable,
            Self::Status(..) => Problem::Other { message: "The site refused the download.".into() },
            Self::BadReply => {
                Problem::Other { message: "The site keeps sending the wrong piece of the file.".into() }
            }
        }
    }

    pub fn message(&self) -> &str {
        match self {
            _ if self.expired() => "This link no longer works. Get a new one from the site.",
            Self::Network => "The site didn't answer. Check the link and your connection.",
            Self::Unprotected => UNPROTECTED,
            Self::Inside => INSIDE,
            Self::SignIn => "Connect to this server first.",
            Self::Said(words) => words,
            Self::Status(s, _) if s.as_u16() == 429 || s.as_u16() == 503 => {
                "The site is busy. Try again in a moment."
            }
            _ => "The site didn't send the file.",
        }
    }
}

fn text<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// `Retry-After`, as seconds or as a date.
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let value = text(headers, &header::RETRY_AFTER)?.trim();
    let wait = match value.parse() {
        Ok(seconds) => Duration::from_secs(seconds),
        Err(_) => httpdate::parse_http_date(value).ok()?.duration_since(SystemTime::now()).ok()?,
    };
    Some(wait.min(MAX_WAIT))
}

/// Something that changes when the file does: a strong ETag, else Last-Modified.
fn validator(headers: &HeaderMap) -> Option<String> {
    text(headers, &header::ETAG)
        .filter(|tag| tag.starts_with('"'))
        .or_else(|| text(headers, &header::LAST_MODIFIED))
        .map(str::to_owned)
}

/// Whether an answer is about the same file as `stored`. An answer that doesn't say is believed.
pub(crate) fn same_file(stored: &str, headers: &HeaderMap) -> bool {
    let name = if stored.starts_with('"') { header::ETAG } else { header::LAST_MODIFIED };
    text(headers, &name).is_none_or(|now| now == stored)
}

/// (start, end) of the bytes sent, and the size of the whole file.
type ContentRange = (Option<(u64, u64)>, Option<u64>);

/// `Content-Range: bytes a-b/size`; the end returned is the one after b.
pub(crate) fn content_range(headers: &HeaderMap) -> Option<ContentRange> {
    let value = text(headers, &header::CONTENT_RANGE)?.trim().strip_prefix("bytes ")?;
    let (range, size) = value.split_once('/')?;
    let size = match size {
        "*" => None,
        n => Some(n.parse().ok()?),
    };
    let range = match range {
        "*" => None,
        r => {
            let (a, b) = r.split_once('-')?;
            let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
            Some((a, b.checked_add(1).filter(|end| *end > a)?))
        }
    };
    Some((range, size))
}

pub(crate) struct Info {
    /// Where redirects ended.
    pub url: Url,
    /// The way there never left the site of the link.
    pub at_home: bool,
    pub name: String,
    pub size: Option<u64>,
    pub ranges: bool,
    pub validator: Option<String>,
}

/// Asks for the first byte, which shows the size and whether the site sends pieces.
pub(crate) async fn probe(http: &Http, url: Url, visit: &Visit) -> Result<Info, Fail> {
    let first_byte = HeaderMap::from_iter([(header::RANGE, HeaderValue::from_static("bytes=0-0"))]);
    let (response, at_home) = fetch(http, url.clone(), &url, visit, &first_byte, true).await?;
    let headers = response.headers();
    let (size, ranges) = match response.status().as_u16() {
        206 => {
            let (_, size) = content_range(headers).ok_or(Fail::BadReply)?;
            (size, size.is_some())
        }
        200 => (response.content_length(), false),
        // An empty file has no first byte.
        416 if content_range(headers) == Some((None, Some(0))) => (Some(0), false),
        _ => return Err(Fail::of(&response)),
    };
    Ok(Info {
        at_home,
        url: response.url().clone(),
        name: name(headers, response.url()),
        size,
        ranges,
        validator: validator(headers),
    })
}

/// The same for a file on a server.
pub(crate) async fn probe_server(remote: &dyn Remote, url: Url) -> Result<Info, Fail> {
    let found = remote.open(url.as_str(), 0).await?;
    let name = names::safe(&name_in(&url));
    Ok(Info {
        url,
        at_home: true,
        name,
        size: found.size,
        ranges: found.size.is_some(),
        validator: found.version,
    })
}

/// The name the site gives, else the last piece of the address.
fn name(headers: &HeaderMap, url: &Url) -> String {
    let given = headers.get(header::CONTENT_DISPOSITION).and_then(|v| disposition(v.as_bytes()));
    names::safe(&given.unwrap_or_else(|| name_in(url)))
}

pub(crate) fn name_in(url: &Url) -> String {
    let last = url.path_segments().and_then(|mut s| s.rfind(|s| !s.is_empty())).unwrap_or_default();
    percent_encoding::percent_decode_str(last).decode_utf8_lossy().into_owned()
}

/// The file name in a `Content-Disposition` header; `filename*` wins (RFC 6266).
fn disposition(value: &[u8]) -> Option<String> {
    // Plain names are often sent as raw UTF-8, else they are Latin-1.
    let value = match std::str::from_utf8(value) {
        Ok(s) => s.to_owned(),
        Err(_) => value.iter().map(|&b| char::from(b)).collect(),
    };
    let mut plain = None;
    let mut rest = value.split_once(';')?.1;
    while let Some((key, after)) = rest.split_once('=') {
        let (mut word, mut quoted, mut escaped, mut used) = (String::new(), false, false, after.len());
        for (i, c) in after.char_indices() {
            match c {
                _ if escaped => {
                    word.push(c);
                    escaped = false;
                }
                '\\' if quoted => escaped = true,
                '"' => quoted = !quoted,
                ';' if !quoted => {
                    used = i + 1;
                    break;
                }
                c => word.push(c),
            }
        }
        rest = &after[used..];
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => {
                let mut pieces = word.trim().splitn(3, '\'');
                if let (Some(charset), Some(_), Some(encoded)) = (pieces.next(), pieces.next(), pieces.next())
                {
                    let bytes: Vec<u8> = percent_encoding::percent_decode_str(encoded).collect();
                    if charset.eq_ignore_ascii_case("utf-8") {
                        return Some(String::from_utf8_lossy(&bytes).into_owned());
                    }
                    if charset.eq_ignore_ascii_case("iso-8859-1") {
                        return Some(bytes.into_iter().map(char::from).collect());
                    }
                }
            }
            "filename" => plain = Some(word.trim().to_owned()),
            _ => {}
        }
    }
    plain.filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z04_a_protected_link_is_never_followed_to_an_unprotected_one() {
        let url = |s: &str| web(s).unwrap();
        assert!(lost_protection(&url("https://a.example"), &url("http://a.example")));
        assert!(!lost_protection(&url("http://a.example"), &url("https://a.example")));
        assert!(!lost_protection(&url("https://a.example"), &url("https://b.example")));
        assert!(Fail::Unprotected.hopeless(), "asking again can't help");
        assert_eq!(Fail::Unprotected.problem(), Problem::Other { message: UNPROTECTED.into() });
    }

    #[tokio::test]
    async fn z38_a_name_that_leads_inside_is_not_asked() {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let link = Url::parse(&format!("http://localhost:{}/x", door.local_addr().unwrap().port())).unwrap();
        let ask = async |guard| {
            let http = client(Duration::from_secs(1), guard).unwrap();
            probe(&http, link.clone(), &Visit::default()).await.err()
        };
        let no = ask(Guard::On).await.unwrap();
        assert!(matches!(no, Fail::Inside) && no.hopeless() && no.message() == INSIDE);
        let nobody = tokio::time::timeout(Duration::from_millis(50), door.accept()).await;
        assert!(nobody.is_err(), "somebody knocked");
        // On the computer of a person it is theirs to decide.
        let (asked, came) = tokio::join!(ask(Guard::Off), door.accept());
        assert!(came.is_ok() && !matches!(asked, Some(Fail::Inside)));
    }

    #[test]
    fn z12_what_a_site_learns_about_the_page_before() {
        let visit = Visit { referrer: Some("https://a.example/inbox?token=1".into()), ..Visit::default() };
        let told = |to: &str, at_home| referrer(&visit, &web(to).unwrap(), at_home);
        assert_eq!(told("https://a.example/f", true).as_deref(), Some("https://a.example/inbox?token=1"));
        assert_eq!(told("https://b.example/f", false).as_deref(), Some("https://a.example/"));
        assert_eq!(told("http://b.example/f", false), None);
    }

    #[test]
    fn z04_content_disposition_names() {
        let table: [(&str, Option<&str>); 6] = [
            ("attachment; filename=a.zip", Some("a.zip")),
            ("attachment; filename=\"a;b \\\"c\\\".zip\"; size=3", Some("a;b \"c\".zip")),
            ("attachment; filename=\"plain\"; filename*=UTF-8''%e2%82%ac%20x.txt", Some("€ x.txt")),
            ("attachment; filename*=iso-8859-1'en'%a3.txt", Some("£.txt")),
            ("inline", None),
            ("attachment; filename=\"\"", None),
        ];
        for (header, want) in table {
            assert_eq!(disposition(header.as_bytes()).as_deref(), want, "{header}");
        }
    }
}
