//! A small HTTP/1.1 server with switches for everything a real site can do wrong.
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Default)]
pub struct Site {
    pub file: Arc<Vec<u8>>,
    pub etag: String,
    pub no_ranges: bool,
    /// The next this many file answers break off after `cut_after` bytes.
    pub cuts: usize,
    pub cut_after: usize,
    /// Wait this long after each 16 KiB.
    pub slow: Option<Duration>,
    /// Only the answer starting at this byte is slow.
    pub slow_from: Option<u64>,
    /// More answers at once than this get 429.
    pub max_connections: Option<usize>,
    /// The next this many requests get 429.
    pub busy: usize,
    /// This path answers 403.
    pub expired: Option<&'static str>,
    /// The next this many file answers claim another start.
    pub wrong_range: usize,
    pub no_length: bool,
    /// Requests for `/go`, which are sent on to the file.
    pub redirects: usize,
    pub disposition: Option<&'static str>,
    /// Where `/go` leads, if not to the file here.
    pub elsewhere: Option<String>,
    /// Where `/hop` leads, if not to the file here.
    pub back: Option<String>,
    /// The file comes only with this sign-in.
    pub wants: Option<&'static str>,
    /// Sign-in, referrer and name of the program of each request.
    pub told: Vec<[Option<String>; 3]>,

    /// Each request for more than the first byte: (start, end).
    pub asked: Vec<(u64, u64)>,
    pub sent: u64,
    pub serving: usize,
    pub refused: usize,
}

#[derive(Clone)]
pub struct Server {
    pub address: String,
    site: Arc<Mutex<Site>>,
}

/// Bytes that differ everywhere, so a piece in the wrong place shows.
pub fn data(len: usize) -> Vec<u8> {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

impl Server {
    pub async fn start(len: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let site = Site { file: Arc::new(data(len)), etag: "\"one\"".into(), ..Site::default() };
        let site = Arc::new(Mutex::new(site));
        let shared = site.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, shared.clone()));
            }
        });
        Self { address, site }
    }

    pub fn site(&self) -> MutexGuard<'_, Site> {
        self.site.lock().unwrap()
    }

    pub fn url(&self) -> String {
        format!("{}/files/big%20file.bin", self.address)
    }

    pub fn file(&self) -> Arc<Vec<u8>> {
        self.site().file.clone()
    }
}

async fn serve(mut stream: TcpStream, site: Arc<Mutex<Site>>) {
    let mut seen = Vec::new();
    loop {
        let end = loop {
            if let Some(at) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            let mut buffer = [0; 4096];
            match stream.read(&mut buffer).await {
                Ok(0) | Err(_) => return,
                Ok(n) => seen.extend_from_slice(&buffer[..n]),
            }
        };
        let request = String::from_utf8_lossy(&seen[..end]).into_owned();
        seen.drain(..end);
        if !answer(&mut stream, &site, &request).await {
            return;
        }
    }
}

/// Answers one request; false closes the connection.
async fn answer(stream: &mut TcpStream, site: &Mutex<Site>, request: &str) -> bool {
    let path = request.split(' ').nth(1).unwrap_or_default();
    let header = |name: &str| {
        request.lines().find_map(|l| {
            let (key, value) = l.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim().to_owned())
        })
    };
    let (head, body, cut, slow) = {
        let mut s = site.lock().unwrap();
        let len = s.file.len() as u64;
        let asked = header("range").and_then(|r| {
            let (a, b) = r.strip_prefix("bytes=")?.split_once('-')?;
            Some((a.parse::<u64>().ok()?, b.parse::<u64>().map_or(len, |b| (b + 1).min(len))))
        });
        s.told.push(["cookie", "referer", "user-agent"].map(header));
        let probe = header("range").as_deref() == Some("bytes=0-0");
        // A changed file is sent whole when If-Range no longer matches.
        let current = header("if-range").is_none_or(|v| v == s.etag);
        let range = asked.filter(|_| !s.no_ranges && current);
        let stranger =
            path != "/go" && s.wants.is_some_and(|wants| header("cookie").as_deref() != Some(wants));
        let onward;
        let refusal = if s.expired == Some(path) || stranger {
            Some("403 Forbidden")
        } else if path == "/hop" {
            onward =
                format!("302 Found\r\nLocation: {}", s.back.as_deref().unwrap_or("/files/big%20file.bin"));
            Some(onward.as_str())
        } else if path == "/go" {
            s.redirects += 1;
            let to = s.elsewhere.as_deref().unwrap_or("/files/big%20file.bin");
            onward = format!("302 Found\r\nLocation: {to}");
            Some(onward.as_str())
        } else if s.busy > 0 {
            s.busy -= 1;
            Some("429 Too Many Requests\r\nRetry-After: 1")
        } else if !probe && s.max_connections.is_some_and(|max| s.serving >= max) {
            Some("429 Too Many Requests\r\nRetry-After: 0")
        } else {
            None
        };
        if let Some(status) = refusal {
            s.refused += usize::from(!matches!(path, "/go" | "/hop"));
            (format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n"), None, None, None)
        } else {
            let (start, end) = range.unwrap_or((0, len));
            let mut head = format!(
                "HTTP/1.1 {}\r\nETag: {}\r\n",
                if range.is_some() { "206 Partial Content" } else { "200 OK" },
                s.etag
            );
            if let Some(name) = s.disposition {
                head += &format!("Content-Disposition: {name}\r\n");
            }
            if range.is_some() {
                let claimed = if !probe && s.wrong_range > 0 {
                    s.wrong_range -= 1;
                    start + 1
                } else {
                    start
                };
                head += &format!("Content-Range: bytes {claimed}-{}/{len}\r\n", end - 1);
            }
            head += &if s.no_length {
                "Connection: close\r\n\r\n".to_owned()
            } else {
                format!("Content-Length: {}\r\n\r\n", end - start)
            };
            let mut cut = None;
            let mut slow = None;
            if !probe {
                s.asked.push((start, end));
                s.serving += 1;
                if s.cuts > 0 {
                    s.cuts -= 1;
                    cut = Some(s.cut_after);
                }
                slow = s.slow.filter(|_| s.slow_from.is_none_or(|from| from == start));
            }
            (head, Some((s.file.clone(), start as usize, end as usize, probe)), cut, slow)
        }
    };
    if stream.write_all(head.as_bytes()).await.is_err() {
        finish(site, &body);
        return false;
    }
    let Some((file, start, end, probe)) = body else { return true };
    let stop = cut.map_or(end, |cut| end.min(start + cut));
    let mut alive = true;
    for piece in file[start..stop].chunks(16 * 1024) {
        if stream.write_all(piece).await.is_err() {
            alive = false;
            break;
        }
        if !probe {
            site.lock().unwrap().sent += piece.len() as u64;
        }
        if let Some(wait) = slow {
            tokio::time::sleep(wait).await;
        }
    }
    finish(site, &Some((file, start, end, probe)));
    let no_length = head.contains("Connection: close");
    alive && stop == end && !no_length
}

fn finish(site: &Mutex<Site>, body: &Option<(Arc<Vec<u8>>, usize, usize, bool)>) {
    if matches!(body, Some((.., false))) {
        site.lock().unwrap().serving -= 1;
    }
}
