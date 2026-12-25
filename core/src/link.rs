//! Talking to a site: the client, what a link says about its file, and what can go wrong.
use crate::{Problem, Visit, names};
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use reqwest::{Response, StatusCode, Url};
use std::time::{Duration, SystemTime};

/// A longer wait than this is treated as this long.
const MAX_WAIT: Duration = Duration::from_secs(300);

pub(crate) fn client(read_timeout: Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        // One HTTP/2 connection would carry every part, and splitting would gain nothing.
        .http1_only()
        .user_agent(concat!("ZDM/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(read_timeout)
        .redirect(redirects(https))
        // A link can hold a token; don't hand it to the next site.
        .referer(false)
        .build()
}

fn https(url: &Url) -> bool {
    url.scheme() == "https"
}

/// reqwest's own rules (ten hops), except that a protected link never goes on unprotected.
/// The test of what counts as protected is passed in, as the tests have no TLS site.
fn redirects(protected: fn(&Url) -> bool) -> Policy {
    Policy::custom(move |attempt| {
        let lost = attempt.previous().last().is_some_and(protected) && !protected(attempt.url());
        if lost { attempt.error(Unprotected) } else { Policy::default().redirect(attempt) }
    })
}

const UNPROTECTED: &str =
    "This link moves from a protected address (https) to an unprotected one (http), so ZDM didn't follow it.";

/// The redirect that was refused.
#[derive(Debug)]
struct Unprotected;

impl std::fmt::Display for Unprotected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(UNPROTECTED)
    }
}

impl std::error::Error for Unprotected {}

/// The link if it is one ZDM downloads.
pub(crate) fn web(url: &str) -> Option<Url> {
    let url = Url::parse(url.trim()).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// A request for the bytes as they are on the site.
///
/// `link` is the address the person gave: the sign-in goes only there, never to where a redirect led.
pub(crate) fn get(client: &reqwest::Client, url: Url, link: &Url, visit: &Visit) -> reqwest::RequestBuilder {
    let mut headers = HeaderMap::new();
    headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let same_site = url.origin() == link.origin();
    let told = [
        (header::REFERER, visit.referrer.as_deref()),
        (header::USER_AGENT, visit.user_agent.as_deref()),
        (header::COOKIE, visit.cookies.as_deref().filter(|_| same_site)),
    ];
    for (name, value) in told {
        // What can't stand in a header is left out, so nothing can be smuggled in.
        if let Some(mut value) = value.and_then(|v| HeaderValue::from_str(v).ok()) {
            value.set_sensitive(name == header::COOKIE);
            headers.insert(name, value);
        }
    }
    client.get(url).headers(headers)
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
}

impl Fail {
    pub fn of(response: &Response) -> Self {
        Self::Status(response.status(), retry_after(response.headers()))
    }

    /// Why a request got no answer.
    pub fn unanswered(error: &reqwest::Error) -> Self {
        let mut cause = std::error::Error::source(error);
        while let Some(inner) = cause {
            if inner.is::<Unprotected>() {
                return Self::Unprotected;
            }
            cause = inner.source();
        }
        Self::Network
    }

    /// Trying again can't help.
    pub fn hopeless(&self) -> bool {
        self.expired() || matches!(self, Self::Unprotected)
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
            Self::Network => Problem::Unreachable,
            Self::Status(s, _) if s.is_server_error() || s.as_u16() == 429 => Problem::Unreachable,
            Self::Status(..) => Problem::Other { message: "The site refused the download.".into() },
            Self::BadReply => {
                Problem::Other { message: "The site keeps sending the wrong piece of the file.".into() }
            }
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            _ if self.expired() => "This link no longer works. Get a new one from the site.",
            Self::Network => "The site didn't answer. Check the link and your connection.",
            Self::Unprotected => UNPROTECTED,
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
    pub name: String,
    pub size: Option<u64>,
    pub ranges: bool,
    pub validator: Option<String>,
}

/// Asks for the first byte, which shows the size and whether the site sends pieces.
pub(crate) async fn probe(client: &reqwest::Client, url: Url, visit: &Visit) -> Result<Info, Fail> {
    let request = get(client, url.clone(), &url, visit).header(header::RANGE, "bytes=0-0");
    let response = request.send().await.map_err(|e| Fail::unanswered(&e))?;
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
        url: response.url().clone(),
        name: name(headers, response.url()),
        size,
        ranges,
        validator: validator(headers),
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

    #[tokio::test]
    async fn z04_a_protected_link_is_never_followed_to_an_unprotected_one() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let site = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buffer = [0; 4096];
                let n = stream.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
                let path = request.split(' ').nth(1).unwrap().to_owned();
                // /a moves to /b, which moves to /c, and so on.
                let next = char::from(path.as_bytes()[1] + 1);
                seen.lock().unwrap().push(path);
                let answer = format!(
                    "HTTP/1.1 302 Found\r\nLocation: /{next}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        let follow = async |protected: fn(&Url) -> bool| {
            let client = reqwest::Client::builder().redirect(redirects(protected)).build().unwrap();
            asked.lock().unwrap().clear();
            let error = client.get(format!("{site}/a")).send().await.unwrap_err();
            (Fail::unanswered(&error), asked.lock().unwrap().len())
        };

        // Here /a and /b stand for https: the step between them is taken, the one to /c is not.
        let (fail, requests) = follow(|url| matches!(url.path(), "/a" | "/b")).await;
        assert!(matches!(fail, Fail::Unprotected), "{fail:?}");
        assert_eq!(requests, 2);
        assert!(fail.hopeless(), "asking again can't help");
        assert_eq!(fail.problem(), Problem::Other { message: UNPROTECTED.into() });
        // Towards protection is fine, and ten hops are still the most.
        let (fail, requests) = follow(|url| url.path() != "/a").await;
        assert!(matches!(fail, Fail::Network), "{fail:?}");
        assert_eq!(requests, 11);

        assert!(https(&web("https://example.com").unwrap()));
        assert!(!https(&web("http://example.com").unwrap()));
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
