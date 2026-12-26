//! Hands magnet links to a Transmission of one's own, and shows how far it is with them.
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::jellyfin::web_address;

/// An answer that is larger isn't a list of torrents.
const MOST: usize = 8 * 1024 * 1024;
const SESSION: &str = "X-Transmission-Session-Id";

/// Where it is, and how ZDM Server signs in there. Both empty if it asks for nothing.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transmission {
    pub address: String,
    login: String,
    password: String,
}

impl std::fmt::Debug for Transmission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Transmission at {}", self.address)
    }
}

/// One torrent, as the page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Torrent {
    /// Its hash. Transmission's own numbers change when it starts again.
    pub torrent: String,
    pub name: String,
    pub goes: String,
    pub state: &'static str,
    pub size: Option<u64>,
    pub done: u64,
    pub speed: u64,
    pub trouble: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Told {
    hash_string: String,
    name: String,
    download_dir: String,
    status: i64,
    size_when_done: u64,
    left_until_done: u64,
    metadata_percent_complete: f64,
    rate_download: u64,
    error: i64,
    error_string: String,
}

impl From<Told> for Torrent {
    fn from(t: Told) -> Self {
        // Until others have told what is in it, a magnet link has no size.
        let known = t.metadata_percent_complete >= 1.0 && t.size_when_done > 0;
        let stuck = t.error == 3;
        let state = match t.status {
            _ if known && t.left_until_done == 0 => "done",
            _ if stuck => "stuck",
            0 => "paused",
            4 => "running",
            _ => "waiting",
        };
        Self {
            torrent: t.hash_string,
            name: t.name,
            goes: t.download_dir,
            state,
            size: known.then_some(t.size_when_done),
            done: if known { t.size_when_done.saturating_sub(t.left_until_done) } else { 0 },
            speed: t.rate_download,
            trouble: stuck.then_some(t.error_string),
        }
    }
}

pub fn is_magnet(link: &str) -> bool {
    link.get(..8).is_some_and(|start| start.eq_ignore_ascii_case("magnet:?"))
}

/// Only what it is asked to do with a torrent, never `recently-active` or an empty list, which means all of them.
fn is_hash(torrent: &str) -> bool {
    matches!(torrent.len(), 40 | 64) && torrent.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Transmission {
    /// None if the address or the sign-in can't be right.
    pub fn new(address: &str, login: &str, password: &str) -> Option<Self> {
        let short = |s: &str| s.len() <= 200 && !s.contains(char::is_control);
        // A name with a colon would be read as another name.
        let good = short(login) && short(password) && !login.contains(':');
        let address = web_address(address).filter(|_| good)?;
        // People copy it from their browser.
        let address = address.trim_end_matches("/transmission/web").to_string();
        Some(Self { address, login: login.into(), password: password.into() })
    }

    async fn ask(&self, method: &str, arguments: Value, wait: Duration) -> Result<Value, String> {
        static CLIENT: OnceLock<Client> = OnceLock::new();
        // The password goes to this address and nowhere else.
        let made = || Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build();
        let client = match CLIENT.get() {
            Some(client) => client,
            None => {
                let new = made().map_err(|_| "ZDM Server can’t ask Transmission.")?;
                CLIENT.get_or_init(|| new)
            }
        };
        let silent = |_: reqwest::Error| "Transmission doesn’t answer at this address.";
        let mut session = None;
        // The first answer says which number to send along. It keeps other web pages out.
        for _ in 0..2 {
            let mut ask = client.post(format!("{}/transmission/rpc", self.address)).timeout(wait);
            if !self.login.is_empty() || !self.password.is_empty() {
                ask = ask.basic_auth(&self.login, Some(&self.password));
            }
            if let Some(session) = session.take() {
                ask = ask.header(SESSION, session);
            }
            let body = json!({ "method": method, "arguments": arguments });
            let ask = ask.header("Content-Type", "application/json").body(body.to_string());
            let mut answer = ask.send().await.map_err(silent)?;
            match answer.status() {
                StatusCode::CONFLICT => {
                    session = answer.headers().get(SESSION).cloned();
                    if session.is_none() {
                        break;
                    }
                }
                StatusCode::OK => {
                    let mut words = Vec::new();
                    while let Some(more) = answer.chunk().await.map_err(silent)? {
                        words.extend_from_slice(&more);
                        if words.len() > MOST {
                            return Err("Transmission’s answer is too long.".into());
                        }
                    }
                    let mut told: Value = serde_json::from_slice(&words).unwrap_or_default();
                    return match told["result"].as_str() {
                        Some("success") => Ok(told["arguments"].take()),
                        Some(why) => {
                            Err(format!("Transmission says: {}", why.chars().take(200).collect::<String>()))
                        }
                        None => break,
                    };
                }
                StatusCode::UNAUTHORIZED => {
                    return Err("Transmission doesn’t take this name and password.".into());
                }
                StatusCode::FORBIDDEN | StatusCode::MISDIRECTED_REQUEST => {
                    return Err(
                        "Transmission lets only some computers in. Add this server to its whitelist.".into(),
                    );
                }
                _ => break,
            }
        }
        Err("This doesn’t look like Transmission.".into())
    }

    async fn order(&self, method: &str, arguments: Value) -> Result<Value, String> {
        self.ask(method, arguments, Duration::from_secs(20)).await
    }

    /// Whether it is there and lets ZDM Server in.
    pub async fn is_there(&self) -> Result<(), String> {
        let about = self.order("session-get", json!({ "fields": ["version"] })).await?;
        about["version"]
            .is_string()
            .then_some(())
            .ok_or_else(|| "This doesn’t look like Transmission.".into())
    }

    /// One that is there already stays as it is.
    pub async fn add(&self, magnet: &str) -> Result<(), String> {
        self.order("torrent-add", json!({ "filename": magnet })).await.map(drop)
    }

    /// The page asks often, so it isn't kept waiting for long.
    pub async fn list(&self) -> Result<Vec<Torrent>, String> {
        let fields = [
            "hashString",
            "name",
            "downloadDir",
            "status",
            "sizeWhenDone",
            "leftUntilDone",
            "metadataPercentComplete",
            "rateDownload",
            "error",
            "errorString",
        ];
        let mut told =
            self.ask("torrent-get", json!({ "fields": fields }), Duration::from_millis(1500)).await?;
        let all: Vec<Told> = serde_json::from_value(told["torrents"].take())
            .map_err(|_| "ZDM Server doesn’t understand this Transmission.")?;
        Ok(all.into_iter().map(Torrent::from).collect())
    }

    async fn with(&self, method: &str, torrent: &str) -> Result<(), String> {
        if !is_hash(torrent) {
            return Err("This is no longer here.".into());
        }
        self.order(method, json!({ "ids": [torrent] })).await.map(drop)
    }

    pub async fn pause(&self, torrent: &str, on: bool) -> Result<(), String> {
        self.with(if on { "torrent-stop" } else { "torrent-start" }, torrent).await
    }

    /// Its files stay.
    pub async fn forget(&self, torrent: &str) -> Result<(), String> {
        self.with("torrent-remove", torrent).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::Json;
    use axum::http::HeaderMap;
    use axum::response::IntoResponse as _;

    use super::*;

    #[tokio::test]
    async fn z36_transmission_gets_magnet_links() {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let ears = heard.clone();
        let hash = "ab".repeat(20);
        let one = json!({ "hashString": hash, "name": "debian", "downloadDir": "/downloads", "status": 4, "sizeWhenDone": 1000,
            "leftUntilDone": 250, "metadataPercentComplete": 1, "rateDownload": 7, "error": 0, "errorString": "" });
        let rpc = move |headers: HeaderMap, Json(asked): Json<Value>| async move {
            // amer:secret
            if headers.get("authorization").is_none_or(|a| a != "Basic YW1lcjpzZWNyZXQ=") {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            if headers.get(SESSION).is_none_or(|s| s != "seven") {
                return (StatusCode::CONFLICT, [(SESSION, "seven")]).into_response();
            }
            ears.lock().unwrap().push(asked.clone());
            let arguments = match asked["method"].as_str().unwrap() {
                "session-get" => json!({ "version": "4.0.6" }),
                "torrent-get" => json!({ "torrents": [one] }),
                "torrent-add" if asked["arguments"]["filename"] == "magnet:?bad" => {
                    return Json(json!({ "result": "invalid or corrupt torrent file" })).into_response();
                }
                _ => json!({}),
            };
            Json(json!({ "result": "success", "arguments": arguments })).into_response()
        };
        let app = axum::Router::new().route("/transmission/rpc", axum::routing::post(rpc)).route(
            "/moved/transmission/rpc",
            axum::routing::post(|| async { axum::response::Redirect::temporary("/transmission/rpc") }),
        );
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", door.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(door, app).await });

        let good = Transmission::new(&format!("{address}/transmission/web/"), "amer", "secret").unwrap();
        good.is_there().await.unwrap();
        good.add("magnet:?xt=urn:btih:x").await.unwrap();
        assert!(good.add("magnet:?bad").await.unwrap_err().contains("corrupt"));
        let list = good.list().await.unwrap();
        assert_eq!(
            (list[0].state, list[0].size, list[0].done, list[0].speed),
            ("running", Some(1000), 750, 7)
        );
        good.pause(&hash, true).await.unwrap();
        good.forget(&hash).await.unwrap();
        assert_eq!(
            heard.lock().unwrap().last().unwrap()["arguments"],
            json!({ "ids": [hash] }),
            "files stay"
        );
        // Words that mean more than one torrent never get there.
        let before = heard.lock().unwrap().len();
        for many in ["", "recently-active", "1"] {
            assert!(good.forget(many).await.is_err());
        }
        assert_eq!(heard.lock().unwrap().len(), before);

        let wrong = Transmission::new(&address, "amer", "wrong").unwrap();
        assert!(wrong.is_there().await.unwrap_err().contains("name and password"));
        let moved = Transmission::new(&format!("{address}/moved"), "amer", "secret").unwrap();
        assert!(moved.is_there().await.unwrap_err().contains("look like"));
        assert!(!format!("{good:?}").contains("secret"));
        assert!(
            Transmission::new("file:///x", "", "").is_none()
                && Transmission::new(&address, "a:b", "").is_none()
        );
    }

    #[test]
    fn z36_a_magnet_without_its_list_has_no_size() {
        let told = |status, size, left, part, error| {
            Torrent::from(Told {
                status,
                size_when_done: size,
                left_until_done: left,
                metadata_percent_complete: part,
                error,
                error_string: "No room".into(),
                ..Told::default()
            })
        };
        let new = told(4, 0, 0, 0.0, 0);
        assert_eq!((new.state, new.size), ("running", None));
        assert_eq!(told(6, 9, 0, 1.0, 0).state, "done");
        assert_eq!(told(0, 9, 4, 1.0, 0).state, "paused");
        assert_eq!(told(0, 9, 4, 1.0, 3).trouble.as_deref(), Some("No room"));
        // A tracker that doesn't answer isn't the end: there are others.
        assert_eq!(told(4, 9, 4, 1.0, 2).trouble, None);
        assert!(is_magnet("MAGNET:?xt=1") && !is_magnet("https://x/magnet:?") && !is_magnet("é"));
    }
}
