//! Tells Jellyfin that there is something new to look at.
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Where it is, and the key somebody made for ZDM Server there.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jellyfin {
    pub address: String,
    key: String,
}

impl std::fmt::Debug for Jellyfin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Jellyfin at {}", self.address)
    }
}

/// The address of a program on the web, without anything that belongs to a sign-in or a question.
pub(crate) fn web_address(address: &str) -> Option<String> {
    let address = address.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(address).ok()?;
    let good = matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    good.then(|| address.into())
}

impl Jellyfin {
    /// None if the address or the key can't be right.
    pub fn new(address: &str, key: &str) -> Option<Self> {
        let key = key.trim();
        let good = (16..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric());
        Some(Self { address: web_address(address).filter(|_| good)?, key: key.into() })
    }

    async fn ask(&self, method: reqwest::Method, path: &str) -> Result<reqwest::Response, String> {
        // The key goes to this address and nowhere else.
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "ZDM Server can’t ask Jellyfin.")?;
        let ask = client.request(method, format!("{}{path}", self.address));
        let answer = ask.header("Authorization", format!("MediaBrowser Token=\"{}\"", self.key)).send().await;
        let answer = answer.map_err(|_| "Jellyfin doesn’t answer at this address.")?;
        match answer.status().as_u16() {
            200..=299 => Ok(answer),
            401 | 403 => Err("Jellyfin doesn’t take this key.".into()),
            _ => Err("This doesn’t look like Jellyfin.".into()),
        }
    }

    /// Whether it is there and takes the key.
    pub async fn is_there(&self) -> Result<(), String> {
        let answer = self.ask(reqwest::Method::GET, "/System/Info").await?;
        let words = answer.bytes().await.map_err(|_| "Jellyfin doesn’t answer at this address.")?;
        let about: serde_json::Value = serde_json::from_slice(&words).unwrap_or_default();
        if about.get("ServerName").is_some() {
            Ok(())
        } else {
            Err("This doesn’t look like Jellyfin.".into())
        }
    }

    /// Lets it look through its folders.
    pub async fn look(&self) -> Result<(), String> {
        self.ask(reqwest::Method::POST, "/Library/Refresh").await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    use super::*;

    #[tokio::test]
    async fn z36_jellyfin_is_told() {
        // Made up here, so that nobody takes it for a real one.
        let key: &'static str = Box::leak("a1".repeat(16).into_boxed_str());
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", door.local_addr().unwrap());
        let heard = Arc::new(Mutex::new(Vec::new()));
        let ears = heard.clone();
        tokio::spawn(async move {
            while let Ok((mut line, _)) = door.accept().await {
                let mut asked = vec![0; 2048];
                let n = line.read(&mut asked).await.unwrap_or(0);
                let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                let first = asked.lines().next().unwrap_or_default().to_string();
                let answer = match () {
                    () if !asked.contains(&format!("MediaBrowser Token=\"{key}\"")) => {
                        "401 Unauthorized\r\nContent-Length: 0"
                    }
                    () if first.starts_with("GET /System/Info ") => {
                        "200 OK\r\nContent-Length: 21\r\n\r\n{\"ServerName\":\"Home\"}"
                    }
                    () if first.starts_with("POST /Library/Refresh ") => "204 No Content",
                    () => "302 Found\r\nLocation: http://elsewhere.example/\r\nContent-Length: 0",
                };
                ears.lock().unwrap().push(first);
                let _ = line.write_all(format!("HTTP/1.1 {answer}\r\n\r\n").as_bytes()).await;
            }
        });
        let good = Jellyfin::new(&format!("{address}/"), key).unwrap();
        assert_eq!((good.is_there().await, good.look().await), (Ok(()), Ok(())));
        assert_eq!(heard.lock().unwrap().last().unwrap(), "POST /Library/Refresh HTTP/1.1");
        let wrong = Jellyfin::new(&address, &"f".repeat(32)).unwrap().is_there().await;
        assert!(wrong.unwrap_err().contains("this key"));
        // It never goes along to where somebody else sends it.
        let moved = Jellyfin::new(&format!("{address}/other"), key).unwrap().is_there().await;
        assert!(moved.unwrap_err().contains("look like"));
        assert!(!format!("{good:?}").contains(key));
        for (address, key) in [
            ("ftp://x", key),
            ("http://a:b@x", key),
            ("nonsense", key),
            ("http://x", "short"),
            ("http://x", "letters-and-a-quote\"\r\n"),
        ] {
            assert!(Jellyfin::new(address, key).is_none(), "{address}");
        }
    }
}
