//! Files over WebDAV, as Nextcloud and many storage boxes have them.
//!
//! Every request carries the password, so it goes to nobody but the address the person gave: ZDM follows no redirect.
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use futures_util::stream;
use percent_encoding::percent_decode_str;
use quick_xml::events::Event;
use reqwest::{Body, Client, Method, Response, StatusCode, Url, header};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use tokio::net::TcpStream;
use zdm_core::remote::Bytes;

use crate::cert::Check;
use crate::change::{Target, Way, Who};
use crate::{Address, Entry, Kind, Problem, Protocol, SignIn, is_a_name, shelf};

const PIECE: usize = 256 * 1024;
/// A folder that needs more words than this is not one a person can look through.
const LONGEST: usize = 32 << 20;
/// For everything but files: a server may take long to move or delete a large folder.
const PATIENCE: Duration = Duration::from_secs(120);
/// After this long without a word a connection in the open is over. The computer may have slept, and be elsewhere now.
const QUIET: Duration = Duration::from_secs(5 * 60);
const ASK: &str = r#"<?xml version="1.0"?><propfind xmlns="DAV:"><prop><resourcetype/><getcontentlength/><getlastmodified/></prop></propfind>"#;

pub struct Dav {
    http: Client,
    to: Address,
    password: String,
    /// Only for an address without https, where nothing proves who answers.
    watch: Option<Arc<Watch>>,
}

/// Ends a connection in the open when it breaks or this computer is in another network: the same address may belong to
/// somebody else there, who would be told the password with the next question.
struct Watch {
    /// The one address of the server that is used, and the one this computer had on the way there when a person pressed
    /// Connect.
    peer: SocketAddr,
    here: IpAddr,
    /// When the server last said or took something, by the clock on the wall: others stand still while a computer sleeps.
    heard: Mutex<SystemTime>,
    over: AtomicBool,
}

impl Watch {
    fn end(&self) {
        self.over.store(true, Ordering::Relaxed);
    }

    /// Something went through the connection. After too long a silence that comes too late.
    fn hears(&self, now: SystemTime) {
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        // A clock that was set back says nothing, and nothing counts as too long.
        if now.duration_since(*heard).unwrap_or(QUIET) >= QUIET {
            self.end();
        }
        *heard = now;
    }

    /// Whether this is still the network, and the time, in which a person pressed Connect.
    fn look(&self, here: Option<IpAddr>, now: SystemTime) {
        let heard = *self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        if here != Some(self.here) || now.duration_since(heard).unwrap_or(QUIET) >= QUIET {
            self.end();
        }
    }

    /// The address this computer has on the way to the server now. Nothing is sent.
    fn here(&self) -> Option<IpAddr> {
        let own = if self.peer.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let socket = UdpSocket::bind(own).ok()?;
        socket.connect(self.peer).ok()?;
        Some(socket.local_addr().ok()?.ip())
    }
}

/// This very computer needs no protection from a network.
fn stays_here(to: &Address) -> bool {
    let host = to.host.trim_start_matches('[').trim_end_matches(']');
    host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

impl From<reqwest::Error> for Problem {
    fn from(e: reqwest::Error) -> Self {
        // Without the address: it may hold more than somebody wants to see in a picture of the screen.
        let e = e.without_url();
        let mut why = e.to_string();
        let mut inner = std::error::Error::source(&e);
        while let Some(cause) = inner {
            why = cause.to_string();
            inner = cause.source();
        }
        Self::Unreachable(why)
    }
}

fn method(name: &str) -> Method {
    Method::from_bytes(name.as_bytes()).unwrap_or(Method::GET)
}

/// What an answer that isn't a yes means.
fn refusal(answer: &Response) -> Problem {
    match answer.status().as_u16() {
        401 => Problem::Refused,
        403 => Problem::NotAllowed,
        404 | 410 => Problem::NotFound,
        412 => Problem::Exists,
        507 => Problem::Other("Its disk is full.".into()),
        300..=399 => {
            Problem::Other("It sends ZDM to another address. Write that one, if you trust it.".into())
        }
        500..=599 => Problem::Unreachable(answer.status().to_string()),
        _ => Problem::Other(answer.status().to_string()),
    }
}

fn good(answer: Response) -> Result<Response, Problem> {
    if answer.status() == StatusCode::MULTI_STATUS || !answer.status().is_success() {
        return Err(refusal(&answer));
    }
    Ok(answer)
}

/// One thing a server tells of: its whole path, and what it is.
struct Told {
    path: String,
    folder: bool,
    size: Option<u64>,
    changed: Option<i64>,
}

/// Reads the answer to `ASK`. Knows nothing of entities a document defines itself, which could grow without end.
fn read(xml: &str) -> Result<Vec<Told>, Problem> {
    let strange = || Problem::Other("ZDM doesn’t understand its answer. Is this a WebDAV address?".into());
    let mut reader = quick_xml::Reader::from_str(xml);
    let (mut all, mut one, mut words): (Vec<Told>, Option<Told>, String) = (Vec::new(), None, String::new());
    loop {
        match reader.read_event().map_err(|_| strange())? {
            Event::Start(tag) => {
                words.clear();
                match tag.local_name().as_ref() {
                    b"response" => {
                        one = Some(Told { path: String::new(), folder: false, size: None, changed: None });
                    }
                    b"collection" => one.iter_mut().for_each(|o| o.folder = true),
                    _ => {}
                }
            }
            Event::Empty(tag) if tag.local_name().as_ref() == b"collection" => {
                one.iter_mut().for_each(|o| o.folder = true);
            }
            Event::Text(text) => words += &text.decode().map_err(|_| strange())?,
            Event::CData(text) => words += &text.decode().map_err(|_| strange())?,
            Event::GeneralRef(what) => {
                let name = what.decode().map_err(|_| strange())?;
                if let Ok(Some(c)) = what.resolve_char_ref() {
                    words.push(c);
                } else {
                    words += quick_xml::escape::resolve_predefined_entity(&name).ok_or_else(strange)?;
                }
            }
            Event::End(tag) => {
                let said = words.trim();
                match (tag.local_name().as_ref(), &mut one) {
                    (b"href", Some(one)) if one.path.is_empty() => {
                        // A whole address, or only its path.
                        let path = match said.split_once("://") {
                            Some((_, rest)) => rest.find('/').map_or("/", |at| &rest[at..]),
                            None => said,
                        };
                        let path = path.split(['?', '#']).next().unwrap_or_default();
                        one.path = percent_decode_str(path).decode_utf8_lossy().into_owned();
                    }
                    (b"getcontentlength", Some(one)) => one.size = said.parse().ok(),
                    (b"getlastmodified", Some(one)) => one.changed = date(said),
                    (b"response", _) => all.extend(one.take().filter(|o| !o.path.is_empty())),
                    _ => {}
                }
                words.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if all.is_empty() { Err(strange()) } else { Ok(all) }
}

fn date(words: &str) -> Option<i64> {
    let since = httpdate::parse_http_date(words).ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

fn bare(path: &str) -> &str {
    path.trim_end_matches('/')
}

impl Dav {
    /// `known` is the certificate a person has said yes to. Without it, or with another one, the password isn't sent if
    /// the system doesn't vouch for the server.
    pub async fn connect(to: &Address, known: Option<&str>, with: &SignIn) -> Result<Self, Problem> {
        let SignIn::Password(password) = with else {
            return Err(Problem::Other("WebDAV takes only a password.".into()));
        };
        let in_the_open = to.kind == Protocol::OpenDav && !stays_here(to);
        let host = to.host.trim_start_matches('[').trim_end_matches(']').to_string();
        let watch = if in_the_open {
            // Looked up once, and only the address that answers is used from then on: a name may lead somewhere else in
            // another network.
            let far = |e: std::io::Error| Problem::Unreachable(e.to_string());
            let knock = TcpStream::connect((host.as_str(), to.port));
            let knock = tokio::time::timeout(Duration::from_secs(20), knock).await;
            let knock = knock.map_err(|_| Problem::Unreachable("No answer.".into()))?.map_err(far)?;
            let (peer, here) = (knock.peer_addr().map_err(far)?, knock.local_addr().map_err(far)?.ip());
            let heard = Mutex::new(SystemTime::now());
            Some(Arc::new(Watch { peer, here, heard, over: AtomicBool::new(false) }))
        } else {
            None
        };
        let (check, tls) = Check::new(known)?;
        let mut http = Client::builder()
            .tls_backend_preconfigured(tls)
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .user_agent(concat!("ZDM/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60));
        if to.kind == Protocol::OpenDav {
            // A proxy of the system would read the password, and lead past the address that is watched.
            http = http.no_proxy();
        }
        if let Some(watch) = &watch {
            http = http.resolve(&host, watch.peer);
        }
        let http = http.build()?;
        let on = Self { http, to: to.clone(), password: password.0.clone(), watch };
        let home = on.home();
        let answer = on.ask(&home, "0").await;
        let all = answer.map_err(|why| check.question().unwrap_or(why))?;
        match all.iter().any(|t| t.folder) {
            true => Ok(on),
            false => Err(Problem::Other("This address is not a folder.".into())),
        }
    }

    /// Over for good: only a person may begin again.
    pub(crate) fn is_over(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.over.load(Ordering::Relaxed))
    }

    /// Asked before each question that carries the password.
    async fn may_ask(&self) -> Result<(), Problem> {
        let Some(watch) = &self.watch else { return Ok(()) };
        watch.look(watch.here(), SystemTime::now());
        if self.is_over() { Err(Problem::Unreachable("The network has changed.".into())) } else { Ok(()) }
    }

    fn hears(&self) {
        self.watch.iter().for_each(|w| w.hears(SystemTime::now()));
    }

    /// An answer that broke off.
    fn broke(&self, e: reqwest::Error) -> Problem {
        if let Some(watch) = &self.watch {
            watch.end();
        }
        e.into()
    }

    /// The folder of the address.
    pub fn home(&self) -> String {
        if self.to.start.is_empty() { "/".into() } else { self.to.start.clone() }
    }

    fn url(&self, path: &str) -> Result<Url, Problem> {
        let scheme = if self.to.kind == Protocol::Dav { "https" } else { "http" };
        let url = format!("{scheme}://{}{}", shelf::host(&self.to), shelf::path(path));
        Url::parse(&url).map_err(|_| Problem::Other("This address isn’t valid.".into()))
    }

    fn request(&self, name: &str, path: &str) -> Result<reqwest::RequestBuilder, Problem> {
        let request = self.http.request(method(name), self.url(path)?);
        Ok(request.basic_auth(&self.to.user, Some(&self.password)))
    }

    async fn send_it(&self, request: reqwest::RequestBuilder) -> Result<Response, Problem> {
        self.may_ask().await?;
        match tokio::time::timeout(PATIENCE, request.send()).await {
            Ok(answer) => {
                let answer = answer.map_err(|e| self.broke(e))?;
                self.hears();
                Ok(answer)
            }
            Err(_) => Err(Problem::Unreachable("No answer.".into())),
        }
    }

    async fn ask(&self, path: &str, depth: &str) -> Result<Vec<Told>, Problem> {
        let request = self.request("PROPFIND", path)?.header("Depth", depth);
        let request = request.header(header::CONTENT_TYPE, "application/xml; charset=utf-8").body(ASK);
        let mut answer = self.send_it(request).await?;
        if answer.status() != StatusCode::MULTI_STATUS {
            return Err(refusal(&answer));
        }
        let mut xml = Vec::new();
        while let Some(piece) = answer.chunk().await.map_err(|e| self.broke(e))? {
            xml.extend_from_slice(&piece);
            if xml.len() > LONGEST {
                return Err(Problem::Other("This folder is too large.".into()));
            }
        }
        read(&String::from_utf8_lossy(&xml))
    }

    /// What is at a path. Folders are asked for with a slash at the end: some servers would send ZDM there.
    async fn about(&self, path: &str) -> Result<Option<Told>, Problem> {
        let answer = match self.ask(path, "0").await {
            Err(Problem::Other(_)) if !path.ends_with('/') => self.ask(&format!("{path}/"), "0").await,
            answer => answer,
        };
        match answer {
            Ok(all) => Ok(all.into_iter().next()),
            Err(Problem::NotFound) => Ok(None),
            Err(problem) => Err(problem),
        }
    }

    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>, Problem> {
        let folder = bare(folder);
        let told = self.ask(&format!("{folder}/"), "1").await?;
        let entry = |t: Told| {
            // Only what lies in this very folder, whatever else the server tells of.
            let name = bare(&t.path).strip_prefix(folder)?.strip_prefix('/')?.to_string();
            let kind = if t.folder { Kind::Folder } else { Kind::File };
            let size = t.size.filter(|_| !t.folder);
            is_a_name(&name).then_some(Entry { name, kind, size, changed: t.changed, mode: None })
        };
        let mut all: Vec<Entry> = told.into_iter().filter_map(entry).collect();
        all.sort_by_cached_key(|e| (e.kind != Kind::Folder, e.name.to_lowercase(), e.name.clone()));
        Ok(all)
    }

    /// The file from `from` on, its size, and something that changes when it does. A server that sends only whole files
    /// gives no size: then nobody asks it for pieces.
    pub async fn read(
        self: &Arc<Self>,
        path: &str,
        from: u64,
    ) -> Result<(Reading, Option<u64>, Option<String>), Problem> {
        let request = self.request("GET", path)?.header(header::RANGE, format!("bytes={from}-"));
        // The bytes as they are on the server.
        let answer = self.send_it(request.header(header::ACCEPT_ENCODING, "identity")).await?;
        let word = |name| answer.headers().get(name).and_then(|v| v.to_str().ok());
        let range = word(header::CONTENT_RANGE).and_then(|r| r.strip_prefix("bytes "));
        let whole = range.and_then(|r| r.rsplit_once('/')).and_then(|(_, all)| all.parse::<u64>().ok());
        let tag = word(header::ETAG).filter(|t| t.starts_with('"'));
        let version = tag.or_else(|| word(header::LAST_MODIFIED)).map(str::to_string);
        match answer.status().as_u16() {
            206 if range.is_some_and(|r| r.starts_with(&format!("{from}-"))) => {
                Ok((Reading { answer: Some(answer), on: self.clone() }, whole, version))
            }
            200 if from == 0 => Ok((Reading { answer: Some(answer), on: self.clone() }, None, None)),
            // An empty file has no first byte.
            416 if from == 0 => Ok((Reading { answer: None, on: self.clone() }, Some(0), version)),
            200..=299 | 416 => Err(Problem::Other("It sent another piece than it was asked for.".into())),
            _ => Err(refusal(&answer)),
        }
    }

    pub(crate) async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        match self.about(path).await? {
            Some(there) if !replace || there.folder => Err(Problem::Exists),
            _ => Ok(Target { path: path.into(), who: Some(Who::Server) }),
        }
    }

    /// Sends the whole file. WebDAV can't go on in the middle.
    pub(crate) async fn send(
        &self,
        file: &mut tokio::fs::File,
        size: u64,
        part: &str,
        begun: &mut bool,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        file.seek(std::io::SeekFrom::Start(0)).await.map_err(|e| Problem::Here(e.to_string()))?;
        let held = file.try_clone().await.map_err(|e| Problem::Here(e.to_string()))?;
        way.sent.store(0, Ordering::Relaxed);
        // ZDM itself has ended it, because somebody pressed Stop.
        let ours = Arc::new(AtomicBool::new(false));
        let pieces = stream::try_unfold(
            (held, size, way.clone(), ours.clone(), self.watch.clone()),
            |(mut file, left, way, ours, watch)| async move {
                if left == 0 {
                    return Ok(None);
                }
                if way.stop.load(Ordering::Relaxed) {
                    ours.store(true, Ordering::Relaxed);
                    return Err(std::io::Error::other("stopped"));
                }
                let most = usize::try_from(left).unwrap_or(PIECE).min(PIECE);
                let mut piece = vec![0; most];
                // Never fewer than were announced.
                let n = file.read(&mut piece).await?;
                if n == 0 {
                    return Err(std::io::ErrorKind::UnexpectedEof.into());
                }
                piece.truncate(n);
                way.sent.fetch_add(n as u64, Ordering::Relaxed);
                // It takes them, so it is there. A long upload is no silence.
                watch.iter().for_each(|w: &Arc<Watch>| w.hears(SystemTime::now()));
                Ok(Some((Bytes::from(piece), (file, left - n as u64, way, ours, watch))))
            },
        );
        self.may_ask().await?;
        *begun = true;
        let request = self.request("PUT", part)?.header(header::CONTENT_LENGTH, size);
        let answer = request.body(Body::wrap_stream(pieces)).send().await;
        if ours.load(Ordering::Relaxed) {
            return Err(Problem::Stopped);
        }
        // Any other end is one of the connection, also if somebody pressed Stop meanwhile.
        good(answer.map_err(|e| self.broke(e))?)?;
        self.hears();
        match self.about(part).await? {
            Some(there) if there.size.is_none_or(|there| there == size) => Ok(()),
            _ => Err(Problem::Other("The file didn’t arrive whole.".into())),
        }
    }

    async fn move_to(&self, from: &str, to: &str, replace: bool) -> Result<(), Problem> {
        let request = self.request("MOVE", from)?.header("Destination", self.url(to)?.as_str());
        let request = request.header("Overwrite", if replace { "T" } else { "F" });
        good(self.send_it(request).await?).map(drop)
    }

    pub(crate) async fn settle(&self, part: &str, target: &str, replace: bool) -> Result<(), Problem> {
        self.move_to(part, target, replace).await
    }

    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Problem> {
        // Not every server keeps to `Overwrite`.
        if self.about(to).await?.is_some() {
            return Err(Problem::Exists);
        }
        self.move_to(from, to, false).await
    }

    pub async fn make_new_folder(&self, path: &str) -> Result<(), Problem> {
        let answer = self.send_it(self.request("MKCOL", &format!("{}/", bare(path)))?).await?;
        if answer.status().is_success() {
            return Ok(());
        }
        // Servers refuse one that is there in many ways, some with an error of their own.
        match self.about(path).await {
            Ok(Some(_)) => Err(Problem::Exists),
            _ => Err(refusal(&answer)),
        }
    }

    pub async fn make_folder(&self, path: &str) -> Result<(), Problem> {
        match self.make_new_folder(path).await {
            Err(Problem::Exists) if self.about(path).await?.is_some_and(|t| t.folder) => Ok(()),
            made => made,
        }
    }

    /// The server itself deletes what is in a folder.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        let answer = self.send_it(self.request("DELETE", path)?).await?;
        if answer.status() == StatusCode::MULTI_STATUS {
            return Err(Problem::Other("Some of it couldn’t be deleted.".into()));
        }
        good(answer).map(drop)
    }
}

pub struct Reading {
    /// None for an empty file.
    answer: Option<Response>,
    on: Arc<Dav>,
}

impl Reading {
    pub async fn next(&mut self) -> Result<Option<Bytes>, Problem> {
        match &mut self.answer {
            Some(answer) => {
                let piece = answer.chunk().await.map_err(|e| self.on.broke(e))?;
                self.on.hears();
                Ok(piece)
            }
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z27_a_connection_in_the_open_ends_elsewhere_and_after_a_while() {
        let home: IpAddr = "192.168.1.7".parse().unwrap();
        let begun = SystemTime::now();
        let watch = || Watch {
            peer: "192.168.1.5:80".parse().unwrap(),
            here: home,
            heard: Mutex::new(begun),
            over: AtomicBool::new(false),
        };
        let is_over = |watch: &Watch| watch.over.load(Ordering::Relaxed);
        let over = |here: Option<&str>, later: Duration| {
            let watch = watch();
            watch.look(here.map(|h| h.parse().unwrap()), begun + later);
            is_over(&watch)
        };
        let soon = Duration::from_secs(5);
        assert!(!over(Some("192.168.1.7"), soon));
        assert!(over(Some("10.0.0.7"), soon), "another network");
        assert!(over(None, soon), "nobody knows which");
        assert!(over(Some("192.168.1.7"), QUIET), "it has slept");
        // A word that comes after the sleep doesn't make it good again.
        let late = watch();
        late.hears(begun + QUIET);
        late.look(Some(home), begun + QUIET);
        assert!(is_over(&late));
        // Hours of work are no silence.
        let long = watch();
        (1..200).for_each(|minutes| long.hears(begun + Duration::from_secs(60 * minutes)));
        long.look(Some(home), begun + Duration::from_secs(60 * 200));
        assert!(!is_over(&long));
    }

    #[test]
    fn z27_the_answer_of_a_folder() {
        let xml = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:" xmlns:o="x">
            <d:response><d:href>/dav/me/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response>
            <d:response><d:href>https://nas.example/dav/me/My%20films/</d:href><d:propstat><d:prop><d:resourcetype><d:collection></d:collection></d:resourcetype></d:prop></d:propstat></d:response>
            <d:response><d:href>/dav/me/a&amp;b&#46;txt</d:href><d:propstat><d:prop><d:resourcetype/><d:getcontentlength> 12 </d:getcontentlength><d:getlastmodified>Wed, 23 Dec 2026 21:30:00 GMT</d:getlastmodified></d:prop></d:propstat></d:response>
            </d:multistatus>"#;
        let all = read(xml).unwrap();
        let seen: Vec<_> = all.iter().map(|t| (t.path.as_str(), t.folder, t.size)).collect();
        let is = [
            ("/dav/me/", true, None),
            ("/dav/me/My films/", true, None),
            ("/dav/me/a&b.txt", false, Some(12)),
        ];
        assert_eq!(seen, is);
        assert_eq!(all[2].changed, Some(1_798_061_400));
        for bad in ["", "<html><body>Sign in</body></html>", "<d:response>", "<a>&bomb;</a>"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
