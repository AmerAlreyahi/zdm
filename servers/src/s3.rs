//! Files in S3, as Amazon, Backblaze, Hetzner, MinIO and others have them. The first folder of a path is the bucket.
//!
//! The secret key is never sent. Each question is signed with it (Signature Version 4).
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use hmac::{Hmac, KeyInit as _, Mac as _};
use reqwest::{Body, Client, Method, Response, Url, header};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncSeekExt as _};
use zdm_core::remote::Bytes;

use crate::change::{Seen, Target, Way, Who};
use crate::xml::{self, Step, strange};
use crate::{Address, Entry, Kind, Problem, SignIn, dav, is_a_name, shelf};

const PATIENCE: Duration = Duration::from_secs(120);
/// Larger files are sent in parts of this size, each of which can be sent again by itself.
const PART: u64 = 16 << 20;
const MOST_PARTS: u64 = 10_000;
const TRIES: u32 = 5;
const LONGEST: usize = 32 << 20;
/// Answers of a thousand names each.
const MOST_PAGES: usize = 100;
const USUAL: &str = "us-east-1";

pub struct S3 {
    http: Client,
    to: Address,
    secret: String,
    /// Where the buckets are. The server tells when it is another one.
    region: std::sync::Mutex<String>,
}

fn sign(key: &[u8], words: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any length is good for HMAC");
    mac.update(words.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What is signed, apart from who and when.
struct Question<'a> {
    method: &'a str,
    /// Written out as in an address.
    path: &'a str,
    /// In the order of their names, written out.
    query: &'a str,
    /// In the order of their names, in small letters.
    headers: &'a [(&'a str, String)],
}

/// The words for the header `Authorization`.
fn authorization(q: &Question<'_>, key: &str, secret: &str, region: &str, time: &str) -> String {
    let headers: String =
        q.headers.iter().map(|(name, value)| format!("{name}:{}\n", value.trim())).collect();
    let names = q.headers.iter().map(|h| h.0).collect::<Vec<_>>().join(";");
    let body = q.headers.iter().find(|h| h.0 == "x-amz-content-sha256").map_or("", |h| &h.1);
    let whole = format!("{}\n{}\n{}\n{headers}\n{names}\n{body}", q.method, q.path, q.query);
    let day = &time[..8];
    let scope = format!("{day}/{region}/s3/aws4_request");
    let words = format!("AWS4-HMAC-SHA256\n{time}\n{scope}\n{}", hex(&Sha256::digest(whole)));
    let mut signed = format!("AWS4{secret}").into_bytes();
    for step in [day, region, "s3", "aws4_request"] {
        signed = sign(&signed, step);
    }
    let signature = hex(&sign(&signed, &words));
    format!("AWS4-HMAC-SHA256 Credential={key}/{scope},SignedHeaders={names},Signature={signature}")
}

/// `/bucket/a/b` is the bucket and `a/b`.
fn split(path: &str) -> (&str, &str) {
    let path = path.trim_start_matches('/');
    path.split_once('/').unwrap_or((path, ""))
}

/// `2026-12-23T21:30:00.000Z`
fn date(words: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(words).ok().map(|d| d.timestamp())
}

/// Between two answers: what an answer that isn't a yes means. S3 says it in its words.
async fn refusal(answer: Response) -> Problem {
    let status = answer.status();
    let mut code = String::new();
    if let Ok(xml) = words_of(answer).await {
        let _ = xml::read(&xml, |step| {
            if let Step::Close("Code", said) = step {
                code = said.to_string();
            }
        });
    }
    match (code.as_str(), status.as_u16()) {
        ("InvalidAccessKeyId" | "SignatureDoesNotMatch", _) | (_, 401) => Problem::Refused,
        ("RequestTimeTooSkewed", _) => Problem::Other("The clock of this computer is wrong.".into()),
        (_, 403) => Problem::NotAllowed,
        (_, 404) => Problem::NotFound,
        // Another one is just being written there.
        ("ConditionalRequestConflict", _) | (_, 412) => Problem::Exists,
        ("NotImplemented", _) | (_, 501) => Problem::Other("NotImplemented".into()),
        (_, 300..=399) => Problem::Other("Its buckets are at another address.".into()),
        (_, 500..=599) => Problem::Unreachable(status.to_string()),
        ("", _) => Problem::Other(status.to_string()),
        (code, _) => Problem::Other(code.chars().filter(char::is_ascii_alphanumeric).take(80).collect()),
    }
}

async fn words_of(mut answer: Response) -> Result<String, Problem> {
    let mut all = Vec::new();
    while let Some(piece) = answer.chunk().await? {
        all.extend_from_slice(&piece);
        if all.len() > LONGEST {
            return Err(Problem::Other("Its answer is too long.".into()));
        }
    }
    Ok(String::from_utf8_lossy(&all).into_owned())
}

/// One page of a folder.
#[derive(Default)]
struct Page {
    /// Whole keys, with size and date.
    files: Vec<(String, Option<u64>, Option<i64>)>,
    folders: Vec<String>,
    next: Option<String>,
}

fn page(xml: &str) -> Result<Page, Problem> {
    let mut page = Page::default();
    let (mut file, mut common, mut known) = (None, false, false);
    xml::read(xml, |step| match step {
        Step::Open("ListBucketResult") => known = true,
        Step::Open("Contents") => file = Some((String::new(), None, None)),
        Step::Open("CommonPrefixes") => common = true,
        Step::Close("Key", words) => file.iter_mut().for_each(|f| f.0 = words.to_string()),
        Step::Close("Size", words) => file.iter_mut().for_each(|f| f.1 = words.trim().parse().ok()),
        Step::Close("LastModified", words) => file.iter_mut().for_each(|f| f.2 = date(words.trim())),
        Step::Close("Contents", _) => page.files.extend(file.take()),
        Step::Close("Prefix", words) if common => page.folders.push(words.to_string()),
        Step::Close("CommonPrefixes", _) => common = false,
        Step::Close("NextContinuationToken", words) => page.next = Some(words.to_string()),
        _ => {}
    })?;
    if known { Ok(page) } else { Err(strange()) }
}

impl S3 {
    pub async fn connect(to: &Address, known: Option<&str>, with: &SignIn) -> Result<Self, Problem> {
        let SignIn::Password(secret) = with else {
            return Err(Problem::Other("S3 takes only an access key and its secret.".into()));
        };
        let (check, http) = dav::client(known)?;
        // `s3.eu-central-1.amazonaws.com` says it itself.
        let region = to.host.strip_suffix(".amazonaws.com").and_then(|h| h.strip_prefix("s3."));
        let on = Self {
            http: http.build()?,
            to: to.clone(),
            secret: secret.0.clone(),
            region: std::sync::Mutex::new(region.unwrap_or(USUAL).into()),
        };
        match on.list(&on.home()).await {
            Ok(_) => Ok(on),
            Err(why) => Err(check.question().unwrap_or(why)),
        }
    }

    pub fn home(&self) -> String {
        if self.to.start.is_empty() { "/".into() } else { self.to.start.clone() }
    }

    fn region(&self) -> String {
        self.region.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// A signed question. `query` in the order of its names.
    fn request(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        more: &[(&'static str, String)],
    ) -> Result<reqwest::RequestBuilder, Problem> {
        let time = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        let host = shelf::host(&self.to);
        // A usual port isn't in the header, so it mustn't be in the signature.
        let host = host.strip_suffix(":443").unwrap_or(&host).to_string();
        let written = |w: &str| shelf::written(w);
        let query: Vec<String> =
            query.iter().map(|(k, v)| format!("{}={}", written(k), written(v))).collect();
        let (path, query) = (shelf::path(path), query.join("&"));
        let mut headers = vec![
            ("host", host.clone()),
            // What is sent is protected by TLS already.
            ("x-amz-content-sha256", "UNSIGNED-PAYLOAD".to_string()),
            ("x-amz-date", time.clone()),
        ];
        headers.extend(more.iter().cloned());
        headers.sort();
        let question = Question { method, path: &path, query: &query, headers: &headers };
        let sign_in = authorization(&question, &self.to.user, &self.secret, &self.region(), &time);
        let url = format!("https://{host}{path}{}{query}", if query.is_empty() { "" } else { "?" });
        let url = Url::parse(&url).map_err(|_| Problem::Other("This address isn’t valid.".into()))?;
        let method = Method::from_bytes(method.as_bytes()).unwrap_or(Method::GET);
        let mut request = self.http.request(method, url).header(header::AUTHORIZATION, sign_in);
        for (name, value) in headers.into_iter().filter(|h| h.0 != "host") {
            request = request.header(name, value);
        }
        Ok(request)
    }

    async fn send_it(&self, request: reqwest::RequestBuilder) -> Result<Response, Problem> {
        // To delete what is gone already is fine in S3.
        let work = dav::send_or_again(&self.http, request, &["GET", "HEAD", "DELETE"]);
        match tokio::time::timeout(PATIENCE, work).await {
            Ok(answer) => Ok(answer?),
            Err(_) => Err(Problem::Unreachable("No answer.".into())),
        }
    }

    /// Asks, and once more if the buckets turn out to be in another region.
    async fn ask(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        more: &[(&'static str, String)],
    ) -> Result<Response, Problem> {
        let answer = self.send_it(self.request(method, path, query, more)?).await?;
        if answer.status().is_success() {
            return Ok(answer);
        }
        let told = answer.headers().get("x-amz-bucket-region").and_then(|v| v.to_str().ok());
        let good = |r: &&str| r.len() < 40 && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if let Some(region) = told.filter(good).filter(|r| *r != self.region()) {
            *self.region.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = region.to_string();
            let answer = self.send_it(self.request(method, path, query, more)?).await?;
            return if answer.status().is_success() { Ok(answer) } else { Err(refusal(answer).await) };
        }
        Err(refusal(answer).await)
    }

    async fn buckets(&self) -> Result<Vec<Entry>, Problem> {
        let xml = words_of(self.ask("GET", "/", &[], &[]).await?).await?;
        let (mut all, mut one, mut known) = (Vec::new(), None::<(String, Option<i64>)>, false);
        xml::read(&xml, |step| match step {
            Step::Open("ListAllMyBucketsResult") => known = true,
            Step::Open("Bucket") => one = Some((String::new(), None)),
            Step::Close("Name", words) => one.iter_mut().for_each(|b| b.0 = words.to_string()),
            Step::Close("CreationDate", words) => one.iter_mut().for_each(|b| b.1 = date(words.trim())),
            Step::Close("Bucket", _) => {
                if let Some((name, changed)) = one.take().filter(|b| is_a_name(&b.0)) {
                    all.push(Entry { name, kind: Kind::Folder, size: None, changed, mode: None });
                }
            }
            _ => {}
        })?;
        all.sort_by_cached_key(|b| b.name.to_lowercase());
        if known { Ok(all) } else { Err(strange()) }
    }

    /// Everything that begins with these letters: in one folder only, or in all below as well.
    async fn keys(&self, bucket: &str, prefix: &str, below: bool) -> Result<Page, Problem> {
        let mut all = Page::default();
        for _ in 0..MOST_PAGES {
            let next = all.next.take();
            let mut query = Vec::new();
            query.extend(next.as_deref().map(|token| ("continuation-token", token)));
            query.extend((!below).then_some(("delimiter", "/")));
            query.extend([("list-type", "2"), ("prefix", prefix)]);
            let xml = words_of(self.ask("GET", &format!("/{bucket}"), &query, &[]).await?).await?;
            let page = page(&xml)?;
            all.files.extend(page.files);
            all.folders.extend(page.folders);
            all.next = page.next;
            if all.next.is_none() {
                return Ok(all);
            }
        }
        Err(Problem::Other("This folder is too large.".into()))
    }

    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>, Problem> {
        let (bucket, inside) = split(folder);
        if bucket.is_empty() {
            return self.buckets().await;
        }
        let inside = inside.trim_matches('/');
        let prefix = if inside.is_empty() { String::new() } else { format!("{inside}/") };
        let page = self.keys(bucket, &prefix, false).await?;
        if page.files.is_empty() && page.folders.is_empty() && !prefix.is_empty() {
            return Err(Problem::NotFound);
        }
        // A key may hold anything. Only plain names right in this folder are shown.
        let name = |key: &str| key.strip_prefix(&prefix).filter(|n| is_a_name(n)).map(str::to_string);
        let folders = page.folders.iter().filter_map(|key| name(key.strip_suffix('/')?));
        let mut all: Vec<Entry> = folders
            .map(|name| Entry { name, kind: Kind::Folder, size: None, changed: None, mode: None })
            .collect();
        all.extend(page.files.iter().filter_map(|(key, size, changed)| {
            Some(Entry { name: name(key)?, kind: Kind::File, size: *size, changed: *changed, mode: None })
        }));
        all.sort_by_cached_key(|e| (e.kind != Kind::Folder, e.name.to_lowercase(), e.name.clone()));
        Ok(all)
    }

    pub async fn read(
        &self,
        path: &str,
        from: u64,
    ) -> Result<(Option<Response>, Option<u64>, Option<String>), Problem> {
        let answer = self.request("GET", path, &[], &[])?.header(header::RANGE, format!("bytes={from}-"));
        let answer = self.send_it(answer).await?;
        let word = |name| answer.headers().get(name).and_then(|v| v.to_str().ok());
        let version = word(header::ETAG).map(str::to_string);
        let range = word(header::CONTENT_RANGE).and_then(|r| r.strip_prefix("bytes "));
        let whole = range.and_then(|r| r.rsplit_once('/')).and_then(|(_, all)| all.parse::<u64>().ok());
        match answer.status().as_u16() {
            206 if range.is_some_and(|r| r.starts_with(&format!("{from}-"))) => {
                Ok((Some(answer), whole, version))
            }
            // An empty file has no first byte.
            416 if from == 0 => Ok((None, Some(0), version)),
            200..=299 => Err(Problem::Other("It sent another piece than it was asked for.".into())),
            _ => Err(refusal(answer).await),
        }
    }

    /// What is there: a file, or a folder, which in S3 is only a common beginning.
    async fn about(&self, path: &str) -> Result<Option<Kind>, Problem> {
        let (bucket, key) = split(path);
        let key = key.trim_end_matches('/');
        let page = self.keys_once(bucket, key).await?;
        let folder = format!("{key}/");
        if page.files.iter().any(|f| f.0 == key) {
            return Ok(Some(Kind::File));
        }
        // Names such as `a.txt` stand before `a/`, so the first answer may not show it.
        let inside = self.keys_once(bucket, &folder).await?;
        Ok((!inside.files.is_empty()).then_some(Kind::Folder))
    }

    async fn keys_once(&self, bucket: &str, prefix: &str) -> Result<Page, Problem> {
        let query = [("list-type", "2"), ("max-keys", "2"), ("prefix", prefix)];
        page(&words_of(self.ask("GET", &format!("/{bucket}"), &query, &[]).await?).await?)
    }

    /// Asked right before, where a server doesn't know the condition.
    async fn is_free(&self, path: &str) -> Result<(), Problem> {
        if self.about(path).await?.is_some() { Err(Problem::Exists) } else { Ok(()) }
    }

    fn in_a_bucket(path: &str) -> Result<(), Problem> {
        if split(path).1.is_empty() {
            return Err(Problem::Other("Buckets are made and deleted where you rent them.".into()));
        }
        Ok(())
    }

    pub(crate) async fn target(&self, path: &str, replace: bool) -> Result<Target, Problem> {
        Self::in_a_bucket(path)?;
        match self.about(path).await? {
            Some(Kind::File) if replace => {}
            Some(_) => return Err(Problem::Exists),
            None => {}
        }
        Ok(Target { path: path.into(), who: Some(Who::Server) })
    }

    /// S3 shows a file only when it is whole, so it is sent under its own name.
    pub(crate) async fn send(
        &self,
        file: &mut tokio::fs::File,
        seen: &Seen,
        path: &str,
        replace: bool,
        way: &Arc<Way>,
    ) -> Result<(), Problem> {
        way.sent.store(0, Ordering::Relaxed);
        let size = seen.size;
        if size <= PART {
            let bytes = piece(file, 0, size).await?;
            seen.is_the_same().await?;
            if replace {
                return self.put(path, &[], &[], bytes, way).await.map(drop);
            }
            return match self.put(path, &[], &[nothing_there()], bytes.clone(), way).await {
                Err(why) if is_unknown(&why) => {
                    self.is_free(path).await?;
                    self.put(path, &[], &[], bytes, way).await.map(drop)
                }
                sent => sent.map(drop),
            };
        }
        let xml = words_of(self.ask("POST", path, &[("uploads", "")], &[]).await?).await?;
        let mut upload = String::new();
        xml::read(&xml, |step| {
            if let Step::Close("UploadId", words) = step {
                upload = words.trim().to_string();
            }
        })?;
        if upload.is_empty() {
            return Err(strange());
        }
        let done = async {
            let parts = self.send_parts(file, size, path, &upload, way).await?;
            // Until now nobody can see it.
            seen.is_the_same().await?;
            self.join_parts(path, &upload, parts, replace).await
        };
        let done = done.await;
        if done.is_err() {
            // Parts that nobody wants any more would cost money.
            let _ = self.ask("DELETE", path, &[("uploadId", &upload)], &[]).await;
        }
        done
    }

    async fn send_parts(
        &self,
        file: &mut tokio::fs::File,
        size: u64,
        path: &str,
        upload: &str,
        way: &Arc<Way>,
    ) -> Result<String, Problem> {
        let each = PART.max(size.div_ceil(MOST_PARTS));
        let (mut at, mut number, mut parts) = (0, 1, String::new());
        while at < size {
            let bytes = piece(file, at, each.min(size - at)).await?;
            let count = bytes.len() as u64;
            let name = number.to_string();
            let tag = self.put(path, &[("partNumber", &name), ("uploadId", upload)], &[], bytes, way).await?;
            let tag = tag.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
            parts += &format!("<Part><PartNumber>{number}</PartNumber><ETag>{tag}</ETag></Part>");
            (at, number) = (at + count, number + 1);
        }
        Ok(parts)
    }

    /// Makes one file of the parts.
    async fn join_parts(
        &self,
        path: &str,
        upload: &str,
        parts: String,
        replace: bool,
    ) -> Result<(), Problem> {
        let all = format!("<CompleteMultipartUpload>{parts}</CompleteMultipartUpload>");
        let ask = async |more: &[(&'static str, String)]| {
            let request = self.request("POST", path, &[("uploadId", upload)], more)?.body(all.clone());
            let answer = self.send_it(request).await?;
            if answer.status().is_success() { Ok(answer) } else { Err(refusal(answer).await) }
        };
        let answer = if replace {
            ask(&[]).await?
        } else {
            match ask(&[nothing_there()]).await {
                Err(why) if is_unknown(&why) => {
                    self.is_free(path).await?;
                    ask(&[]).await?
                }
                answer => answer?,
            }
        };
        // It may say yes at first, and no in its words after a while.
        let mut whole = false;
        xml::read(&words_of(answer).await?, |step| {
            whole |= matches!(step, Step::Open("CompleteMultipartUploadResult"));
        })?;
        if whole { Ok(()) } else { Err(Problem::Unreachable("The parts weren’t put together.".into())) }
    }

    /// Sends one piece, again if the connection breaks. Answers with its tag.
    async fn put(
        &self,
        path: &str,
        query: &[(&str, &str)],
        more: &[(&'static str, String)],
        bytes: Bytes,
        way: &Arc<Way>,
    ) -> Result<String, Problem> {
        let size = bytes.len() as u64;
        let mut tries = 0;
        loop {
            if way.stop.load(Ordering::Relaxed) {
                return Err(Problem::Stopped);
            }
            let request = self.request("PUT", path, query, more)?.body(Body::from(bytes.clone()));
            let answer = match self.send_it(request).await {
                Ok(answer) if answer.status().is_success() => {
                    way.sent.fetch_add(size, Ordering::Relaxed);
                    let tag = answer.headers().get(header::ETAG).and_then(|v| v.to_str().ok());
                    return Ok(tag.unwrap_or_default().to_string());
                }
                Ok(answer) => refusal(answer).await,
                Err(problem) => problem,
            };
            // The answer to an earlier try was lost: what is there now may be this very file, or that of somebody else.
            if answer == Problem::Exists && tries > 0 {
                return Err(Problem::Other(
                    "The connection broke just then. Look whether the file is there".into(),
                ));
            }
            tries += 1;
            if !matches!(answer, Problem::Unreachable(_)) || tries >= TRIES {
                return Err(answer);
            }
            tokio::time::sleep(Duration::from_millis(300) * 2u32.pow(tries)).await;
        }
    }

    /// A folder is only a name that ends with a slash.
    pub async fn make_new_folder(&self, path: &str) -> Result<(), Problem> {
        Self::in_a_bucket(path)?;
        if self.about(path).await?.is_some() {
            return Err(Problem::Exists);
        }
        let request = self.request("PUT", &format!("{}/", path.trim_end_matches('/')), &[], &[])?;
        let answer = self.send_it(request.header(header::CONTENT_LENGTH, 0)).await?;
        if answer.status().is_success() { Ok(()) } else { Err(refusal(answer).await) }
    }

    pub async fn make_folder(&self, path: &str) -> Result<(), Problem> {
        match self.about(path).await? {
            Some(Kind::Folder) => Ok(()),
            Some(_) => Err(Problem::Exists),
            None => self.make_new_folder(path).await,
        }
    }

    /// S3 can only copy and delete. Not for folders: that would be thousands of copies, and half of them after a break.
    pub async fn rename(&self, from: &str, to: &str) -> Result<(), Problem> {
        Self::in_a_bucket(from)?;
        Self::in_a_bucket(to)?;
        if self.about(to).await?.is_some() {
            return Err(Problem::Exists);
        }
        if self.about(from).await? != Some(Kind::File) {
            return Err(Problem::Other("S3 can’t rename folders.".into()));
        }
        let source = || ("x-amz-copy-source", shelf::path(from));
        let answer = match self.ask("PUT", to, &[], &[source(), nothing_there()]).await {
            Err(why) if is_unknown(&why) => {
                self.is_free(to).await?;
                self.ask("PUT", to, &[], &[source()]).await?
            }
            answer => answer?,
        };
        // Nothing is deleted before the copy is there for sure: it may say no in its words after a yes.
        let mut copied = false;
        xml::read(&words_of(answer).await?, |step| copied |= matches!(step, Step::Open("CopyObjectResult")))?;
        if !copied || self.about(to).await? != Some(Kind::File) {
            return Err(Problem::Other("It couldn’t be copied.".into()));
        }
        self.ask("DELETE", from, &[], &[]).await.map(drop)
    }

    // ponytail: one after the other; S3 also takes a thousand names at once, if large folders are too slow.
    pub async fn delete(&self, path: &str) -> Result<(), Problem> {
        Self::in_a_bucket(path)?;
        let (bucket, key) = split(path);
        let key = key.trim_end_matches('/');
        match self.about(path).await? {
            None => Err(Problem::NotFound),
            Some(Kind::File) => self.ask("DELETE", path, &[], &[]).await.map(drop),
            Some(_) => {
                for (key, ..) in self.keys(bucket, &format!("{key}/"), true).await?.files {
                    self.ask("DELETE", &format!("/{bucket}/{key}"), &[], &[]).await?;
                }
                Ok(())
            }
        }
    }
}

/// Only if nothing has this name: decided by the server itself, at the moment the file would appear.
fn nothing_there() -> (&'static str, String) {
    ("if-none-match", "*".into())
}

/// An answer of servers that don't know this condition.
fn is_unknown(why: &Problem) -> bool {
    matches!(why, Problem::Other(code) if code == "NotImplemented")
}

async fn piece(file: &mut tokio::fs::File, at: u64, size: u64) -> Result<Bytes, Problem> {
    let here = |e: std::io::Error| Problem::Here(e.to_string());
    file.seek(std::io::SeekFrom::Start(at)).await.map_err(here)?;
    let mut bytes = vec![0; usize::try_from(size).map_err(|_| Problem::Here("It is too large.".into()))?];
    file.read_exact(&mut bytes).await.map_err(here)?;
    Ok(bytes.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z28_the_signature_of_amazons_own_example() {
        // "GET Object" in "Authenticating Requests: Using the Authorization Header".
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let headers = [
            ("host", "examplebucket.s3.amazonaws.com".to_string()),
            ("range", "bytes=0-9".into()),
            ("x-amz-content-sha256", empty.into()),
            ("x-amz-date", "20130524T000000Z".into()),
        ];
        let q = Question { method: "GET", path: "/test.txt", query: "", headers: &headers };
        let secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
        let words = authorization(&q, "AKIAIOSFODNN7EXAMPLE", secret, "us-east-1", "20130524T000000Z");
        let is = "Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41";
        assert!(words.ends_with(is), "{words}");
        assert!(!words.contains(secret));
    }

    #[test]
    fn z28_a_page_of_a_folder() {
        let xml = r#"<?xml version="1.0"?><ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>b</Name>
            <Prefix>a/</Prefix><NextContinuationToken>more==</NextContinuationToken>
            <Contents><Key>a/x &amp; y</Key><LastModified>2026-12-23T21:30:00.000Z</LastModified><Size>5</Size></Contents>
            <CommonPrefixes><Prefix>a/deep/</Prefix></CommonPrefixes></ListBucketResult>"#;
        let page = page(xml).unwrap();
        assert_eq!(page.files, [("a/x & y".to_string(), Some(5), Some(1_798_061_400))]);
        assert_eq!((page.folders, page.next.as_deref()), (vec!["a/deep/".to_string()], Some("more==")));
        assert!(super::page("<html/>").is_err());
        assert_eq!((split("/b/a/c"), split("/b"), split("/")), (("b", "a/c"), ("b", ""), ("", "")));
    }
}
