//! The page of the server, for its owner. It always needs its key, which the program shows on the server itself. A sign-in
//! before the page, such as that of ZerOS, comes on top: whether a question really came through it can't be seen here.
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use russh::keys::{HashAlg, PublicKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::downloads::Downloads;
use crate::house::{House, Refused};
use crate::jellyfin::Jellyfin;
use crate::people::{Book, Right, Wrong, hex, now, random};
use crate::share::No;
use crate::transmission::{Transmission, is_magnet};

/// Lines of the log on the page.
const LINES: usize = 500;
/// The key of the page, in what it asks.
const KEY: &str = "x-zdm-key";

/// What the page has to know about how the server runs.
pub struct Page {
    pub house: Arc<House>,
    pub downloads: Arc<Downloads>,
    pub key: String,
    pub port: u16,
    pub sftp_port: u16,
    pub fingerprint: String,
}

/// The key of the page. Only who may read this file on the server can open the page. None before the first start.
pub fn read_page_key(own: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(own.join("page_key")) {
        Ok(key) => Ok(Some(key.trim().to_string()).filter(|k| k.len() >= 32)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// The same, made the first time.
pub fn page_key(own: &Path) -> std::io::Result<String> {
    read_page_key(own)?.map_or_else(|| new_page_key(own), Ok)
}

/// The one from before opens nothing any more, once the server was started again.
pub fn new_page_key(own: &Path) -> std::io::Result<String> {
    use std::io::Write as _;
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _, fchown};
    let (file, new) = (own.join("page_key"), own.join("page_key.new"));
    let key = hex(&random::<24>());
    let _ = std::fs::remove_file(&new);
    let mut open = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&new)?;
    // It may be root who asks for it, and then the server couldn't read it.
    let folder = std::fs::metadata(own)?;
    if open.metadata()?.uid() != folder.uid() {
        fchown(&open, Some(folder.uid()), Some(folder.gid()))?;
    }
    open.write_all(key.as_bytes())?;
    std::fs::rename(new, file)?;
    Ok(key)
}

pub fn router(page: Page) -> Router {
    let page = Arc::new(page);
    let api = Router::new()
        .route("/api/all", get(all))
        .route("/api/log", get(log))
        .route("/api/folders", post(folders))
        .route("/api/do", post(change))
        .layer(axum::middleware::from_fn_with_state(page.clone(), only_with_key));
    let file = |kind: &'static str, words: &'static str| {
        get(move || async move { ([(header::CONTENT_TYPE, kind)], words) })
    };
    Router::new()
        .route("/", file("text/html; charset=utf-8", include_str!("../page/index.html")))
        .route("/app.js", file("text/javascript; charset=utf-8", include_str!("../page/app.js")))
        .route("/zdm.css", file("text/css; charset=utf-8", include_str!("../../design/source/zdm.css")))
        .route("/page.css", file("text/css; charset=utf-8", include_str!("../page/page.css")))
        .route("/logo.svg", file("image/svg+xml", include_str!("../../assets/logo.svg")))
        .merge(api)
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::from_fn(guarded))
        .with_state(page)
}

/// Nothing from elsewhere runs in the page, and no other page can hold it in a frame.
async fn guarded(request: Request, next: Next) -> Response {
    let mut answer = next.run(request).await;
    let set = [
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
             form-action 'none'; base-uri 'none'; frame-ancestors 'none'",
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
    ];
    for (name, value) in set {
        answer.headers_mut().insert(HeaderName::from_static(name), HeaderValue::from_static(value));
    }
    answer
}

/// Compares without telling by its time how much was right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// Another page in the same browser can't send this header, so it can't order anything here either.
async fn only_with_key(State(page): State<Arc<Page>>, request: Request, next: Next) -> Response {
    let said = request.headers().get(KEY).and_then(|v| v.to_str().ok());
    if said.is_some_and(|said| same(&page.key, said)) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

async fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, StatusCode> {
    tokio::task::spawn_blocking(work).await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

fn finger(key: &str) -> String {
    PublicKey::from_openssh(key).map(|k| k.fingerprint(HashAlg::Sha256).to_string()).unwrap_or_default()
}

/// Everything the page shows. Never a password or a code.
fn everything(page: &Page) -> Value {
    let house = &page.house;
    let book = house.book();
    let folders: Vec<_> = book
        .folders
        .iter()
        .map(|f| {
            let room = house.room(f.id);
            json!({ "id": f.id, "name": f.name, "path": f.path, "free": room.map(|r| r.0), "all": room.map(|r| r.1) })
        })
        .collect();
    let people: Vec<_> = book
        .people
        .iter()
        .map(|p| {
            let devices: Vec<_> =
                p.devices.iter().map(|d| json!({ "name": d.name, "key": d.key, "finger": finger(&d.key) })).collect();
            json!({
                "id": p.id, "login": p.login, "name": p.name, "owner": p.owner, "rights": p.rights,
                "keepsAll": p.keeps_all, "until": p.until, "over": p.is_over(now()), "password": p.has_password(),
                "invited": p.is_invited(), "devices": devices,
            })
        })
        .collect();
    let (down, at_once) = page.downloads.limits();
    json!({
        "downloads": page.downloads.list(), "speed": page.downloads.speed(), "limit": down, "atOnce": at_once,
        "name": book.name, "address": book.address, "folders": folders, "people": people, "here": house.here(),
        "jellyfin": book.jellyfin.as_ref().map(|j| &j.address), "passwords": book.passwords, "port": page.port, "sftpPort": page.sftp_port,
        "fingerprint": page.fingerprint, "version": env!("CARGO_PKG_VERSION"),
    })
}

async fn all(State(page): State<Arc<Page>>) -> Result<Json<Value>, StatusCode> {
    let transmission = page.house.book().transmission.clone();
    let torrents = match &transmission {
        Some(transmission) => transmission.list().await,
        None => Ok(Vec::new()),
    };
    let mut all = aside(move || everything(&page)).await?;
    all["transmission"] = transmission.map(|t| t.address).into();
    match torrents {
        Ok(torrents) => all["torrents"] = json!(torrents),
        Err(why) => (all["torrents"], all["torrentsMissing"]) = (json!([]), why.into()),
    }
    Ok(Json(all))
}

async fn log(State(page): State<Arc<Page>>) -> Result<Json<Value>, StatusCode> {
    aside(move || Json(page.house.log(LINES).into())).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    path: Option<String>,
}

/// The folders in a folder of the server, where the owner looks for one to share.
async fn folders(State(page): State<Arc<Page>>, Json(look): Json<Look>) -> Result<Response, StatusCode> {
    let house = page.house.clone();
    let (found, known) =
        aside(move || (house.look_around(look.path.as_deref()), house.book().folders.clone())).await?;
    let (path, all) = match found {
        Ok(found) => found,
        Err(why) => return Ok((StatusCode::CONFLICT, words(Refused::Folder(why))).into_response()),
    };
    let shared = |name: &str| known.iter().any(|f| f.path == Path::new(&path).join(name));
    let folders: Vec<_> = all
        .iter()
        .map(|f| json!({ "name": f.name, "shared": shared(&f.name), "may": f.may_be_shared && f.opens, "opens": f.opens }))
        .collect();
    Ok(Json(json!({ "path": path, "folders": folders })).into_response())
}

/// What the owner can do on the page.
#[derive(Deserialize)]
#[serde(tag = "what", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
enum Order {
    AddPerson {
        name: String,
        login: String,
        rights: Vec<(u32, Right)>,
    },
    RemovePerson {
        person: u32,
    },
    Allow {
        person: u32,
        folder: u32,
        right: Option<Right>,
    },
    Limit {
        person: u32,
        keeps_all: bool,
        until: Option<u64>,
    },
    Invite {
        person: u32,
    },
    Password {
        person: u32,
        on: bool,
    },
    RemoveDevice {
        person: u32,
        key: String,
    },
    Share {
        name: String,
        path: PathBuf,
    },
    RemoveFolder {
        folder: u32,
    },
    Server {
        name: String,
        address: String,
    },
    Passwords {
        on: bool,
    },
    /// Links, one on each line.
    Download {
        links: String,
        folder: u32,
        inside: String,
        tonight: bool,
    },
    Pause {
        number: u64,
        on: bool,
    },
    PauseAll {
        on: bool,
    },
    Forget {
        number: u64,
    },
    Limits {
        down: u64,
        at_once: u8,
    },
    /// An empty address takes it away.
    Jellyfin {
        address: String,
        key: String,
    },
    /// An empty address takes it away.
    Transmission {
        address: String,
        login: String,
        password: String,
    },
    PauseTorrent {
        torrent: String,
        on: bool,
    },
    ForgetTorrent {
        torrent: String,
    },
}

#[derive(Default, Serialize)]
struct Done {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<u32>,
    /// Shown once.
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    password: Option<String>,
}

fn words(why: Refused) -> &'static str {
    match why {
        Refused::Wrong(Wrong::Login) => "Use small letters and digits for the sign-in name.",
        Refused::Wrong(Wrong::Name) => "This name can’t be used.",
        Refused::Wrong(Wrong::Taken) => "This name is taken.",
        Refused::Wrong(Wrong::Password) => "This password can’t be used.",
        Refused::Wrong(Wrong::NotFound) => "This is no longer here.",
        Refused::Wrong(Wrong::LastOwner) => "The owner can’t be removed or limited.",
        Refused::Wrong(Wrong::Invitation) => "This invitation no longer works.",
        Refused::Wrong(Wrong::Key) => "This key can’t be used.",
        Refused::Wrong(Wrong::NotSaved) => "It couldn’t be saved. Is the disk full?",
        Refused::Folder(No::Forbidden) => {
            "This folder can’t be shared: whole disks, folders of the system, and whole or hidden folders of a person."
        }
        Refused::Folder(No::NotFound | No::Kind) => "There is no such folder.",
        Refused::Folder(No::NotAllowed) => "ZDM Server may not open this folder.",
        Refused::Folder(No::Unsafe) => {
            "This Linux can’t keep a shared folder closed. It has to be 5.6 or newer, and nothing may switch off openat2."
        }
        Refused::Folder(_) => "This folder can’t be opened.",
    }
}

/// The host somebody has written in their browser is the best guess for how people reach the server.
fn host_of(headers: &HeaderMap) -> String {
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or_default();
    let end = if host.ends_with(']') { host.len() } else { host.rfind(':').unwrap_or(host.len()) };
    let host = &host[..end];
    let good = |c: char| c.is_ascii_alphanumeric() || ".-:[]".contains(c);
    if !host.is_empty() && host.chars().all(good) { host.into() } else { Ipv4Addr::LOCALHOST.to_string() }
}

/// All ZDM needs to come in, in one line: the code, where the server is, and by what it knows that it is the right one.
fn invitation(page: &Page, person: u32, code: &str, host: &str) -> String {
    let book = page.house.book();
    let login = book.person(person).map_or("", |p| p.login.as_str());
    let host = match book.address.as_str() {
        "" => host.to_string(),
        address => address.to_string(),
    };
    let host = if host.parse::<IpAddr>().is_ok_and(|ip| ip.is_ipv6()) { format!("[{host}]") } else { host };
    let finger = page.fingerprint.trim_start_matches("SHA256:");
    format!("{code}@{host}:{}#{finger}?{login}", page.port)
}

/// Kept only if it is there and takes the key.
async fn jellyfin(page: &Page, address: &str, key: &str) -> Result<(), String> {
    let new = if address.trim().is_empty() {
        None
    } else {
        let new = Jellyfin::new(address, key);
        let new = new.ok_or("Write the address as http://… and the key as Jellyfin shows it.")?;
        new.is_there().await?;
        Some(new)
    };
    keep(page, move |b| b.set_jellyfin(new)).await
}

async fn keep(
    page: &Page,
    change: impl FnOnce(&mut Book) -> Result<(), Wrong> + Send + 'static,
) -> Result<(), String> {
    let house = page.house.clone();
    let saved = tokio::task::spawn_blocking(move || house.change(change)).await;
    saved.is_ok_and(|s| s.is_ok()).then_some(()).ok_or_else(|| words(Refused::Wrong(Wrong::NotSaved)).into())
}

/// Kept only if it is there and lets this server in.
async fn transmission(page: &Page, address: &str, login: &str, password: &str) -> Result<(), String> {
    let new = if address.trim().is_empty() {
        None
    } else {
        let new = Transmission::new(address, login, password);
        let new = new.ok_or("Write the address as http://… and the name and password as in Transmission.")?;
        new.is_there().await?;
        Some(new)
    };
    keep(page, move |b| b.set_transmission(new)).await
}

fn torrents(page: &Page) -> Result<Transmission, String> {
    page.house.book().transmission.clone().ok_or_else(|| "First connect Transmission in the settings.".into())
}

/// Magnet links go to Transmission. They go first: when something is wrong and everything is sent again, it knows them.
async fn links(page: &Page, all: &str, folder: u32, inside: &str, tonight: bool) -> Result<(), String> {
    let (magnets, links): (Vec<&str>, Vec<&str>) =
        all.lines().map(str::trim).filter(|l| !l.is_empty()).partition(|l| is_magnet(l));
    if !magnets.is_empty() {
        let transmission = torrents(page)?;
        for magnet in &magnets {
            transmission.add(magnet).await?;
        }
        if links.is_empty() {
            return Ok(());
        }
    }
    page.downloads.add(&links.join("\n"), folder, inside, tonight).await
}

/// What has to do with downloads. None if it is something else.
async fn download(page: &Page, order: &Order) -> Option<Result<(), String>> {
    let all = &page.downloads;
    Some(match order {
        Order::Jellyfin { address, key } => jellyfin(page, address, key).await,
        Order::Download { links, folder, inside, tonight } => {
            self::links(page, links, *folder, inside, *tonight).await
        }
        Order::Transmission { address, login, password } => {
            transmission(page, address, login, password).await
        }
        Order::PauseTorrent { torrent, on } => match torrents(page) {
            Ok(transmission) => transmission.pause(torrent, *on).await,
            Err(why) => Err(why),
        },
        Order::ForgetTorrent { torrent } => match torrents(page) {
            Ok(transmission) => transmission.forget(torrent).await,
            Err(why) => Err(why),
        },
        Order::Forget { number } => all.remove(*number),
        Order::Pause { number, on } => {
            all.pause(*number, *on);
            Ok(())
        }
        Order::PauseAll { on } => {
            all.pause_all(*on);
            Ok(())
        }
        Order::Limits { down, at_once } => {
            all.set_limits(*down, *at_once);
            Ok(())
        }
        _ => return None,
    })
}

fn follow(page: &Page, order: Order, host: &str) -> Result<Done, Refused> {
    let house = &page.house;
    let wrong = Refused::Wrong;
    let nothing = |done: Result<(), Wrong>| done.map(|()| Done::default()).map_err(wrong);
    match order {
        // Done before.
        Order::Download { .. }
        | Order::Forget { .. }
        | Order::Pause { .. }
        | Order::PauseAll { .. }
        | Order::Limits { .. }
        | Order::Jellyfin { .. }
        | Order::Transmission { .. }
        | Order::PauseTorrent { .. }
        | Order::ForgetTorrent { .. } => Ok(Done::default()),
        Order::AddPerson { name, login, rights } => {
            let id = house.change(|b| {
                let id = b.add_person(&login, &name)?;
                rights.iter().try_for_each(|(folder, right)| b.allow(id, *folder, Some(*right)))?;
                Ok(id)
            });
            Ok(Done { id: Some(id.map_err(wrong)?), ..Done::default() })
        }
        Order::RemovePerson { person } => nothing(house.change(|b| b.remove_person(person))),
        Order::Allow { person, folder, right } => nothing(house.change(|b| b.allow(person, folder, right))),
        Order::Limit { person, keeps_all, until } => {
            nothing(house.change(|b| b.limit(person, keeps_all, until)))
        }
        Order::Invite { person } => {
            let code = house.change(|b| b.invite(person)).map_err(wrong)?;
            Ok(Done { code: Some(invitation(page, person, &code, host)), ..Done::default() })
        }
        Order::Password { person, on: true } => {
            let password = house.change(|b| b.make_password(person)).map_err(wrong)?;
            Ok(Done { password: Some(password), ..Done::default() })
        }
        Order::Password { person, on: false } => nothing(house.change(|b| b.set_password(person, None))),
        Order::RemoveDevice { person, key } => nothing(house.change(|b| b.remove_device(person, &key))),
        Order::Share { name, path } => {
            Ok(Done { id: Some(house.share(name.trim(), &path)?), ..Done::default() })
        }
        Order::RemoveFolder { folder } => nothing(house.change(|b| b.remove_folder(folder))),
        Order::Server { name, address } => nothing(house.change(|b| b.set_server(&name, &address))),
        Order::Passwords { on } => nothing(house.change(|b| b.let_passwords(on))),
    }
}

async fn change(
    State(page): State<Arc<Page>>,
    headers: HeaderMap,
    Json(order): Json<Order>,
) -> Result<Response, StatusCode> {
    if let Some(done) = download(&page, &order).await {
        return Ok(match done {
            Ok(()) => Json(Done::default()).into_response(),
            Err(why) => (StatusCode::CONFLICT, why).into_response(),
        });
    }
    let host = host_of(&headers);
    let done = aside(move || follow(&page, order, &host)).await?;
    Ok(match done {
        Ok(done) => Json(done).into_response(),
        Err(why) => (StatusCode::CONFLICT, words(why)).into_response(),
    })
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::net::{TcpListener, TcpStream};

    use super::*;

    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn place(name: &str) -> (Place, Arc<House>, u16) {
        let dir = std::env::temp_dir().join(format!("zdm-page-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("films")).unwrap();
        let house = House::open(&dir.join("own")).unwrap();
        let page = Page {
            house: house.clone(),
            downloads: Downloads::open(house.clone()).unwrap(),
            key: "right".into(),
            port: 7422,
            sftp_port: 7423,
            fingerprint: "SHA256:abc".into(),
        };
        let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = door.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(door, router(page)).await });
        (Place(dir), house, port)
    }

    /// The number of the answer, and all of it.
    async fn ask(port: u16, head: &str, body: &str) -> (u16, String) {
        let mut line = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let length = body.len();
        let all = format!("{head}\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n{body}");
        line.write_all(all.as_bytes()).await.unwrap();
        let mut answer = String::new();
        line.read_to_string(&mut answer).await.unwrap();
        (answer[9..12].parse().unwrap(), answer)
    }

    async fn order(port: u16, body: Value) -> (u16, String) {
        let head = "POST /api/do HTTP/1.1\r\nHost: nas.local:7420\r\nx-zdm-key: right\r\nContent-Type: application/json";
        let (code, answer) = ask(port, head, &body.to_string()).await;
        (code, answer.split_once("\r\n\r\n").unwrap().1.to_string())
    }

    #[test]
    fn z34_the_recipe_for_zeros_is_of_this_version() {
        let recipe = include_str!("../../packaging/zeros/docker-compose.yml");
        assert!(recipe.contains(concat!("/zdm-server:", env!("CARGO_PKG_VERSION"), "\n")));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z33_only_with_the_key() {
        let (_on, house, port) = place("key").await;
        let add = json!({ "what": "add-person", "name": "Evil", "login": "evil", "rights": [] }).to_string();
        for key in ["", "x-zdm-key: wrong\r\n", "x-zdm-key: righ\r\n", "Cookie: x-zdm-key=right\r\n"] {
            for path in ["GET /api/all", "GET /api/log", "POST /api/do", "POST /api/folders"] {
                let head = format!("{path} HTTP/1.1\r\n{key}Content-Type: application/json\r\nHost: x");
                assert_eq!(ask(port, &head, &add).await.0, 401, "{path} {key}");
            }
        }
        assert!(house.book().people.is_empty());
        let (code, page) = ask(port, "GET / HTTP/1.1\r\nHost: x", "").await;
        assert!(code == 200 && page.contains("frame-ancestors 'none'") && page.contains("no-store"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z37_the_owner_looks_for_a_folder() {
        let (on, house, port) = place("look").await;
        let dir = on.0.canonicalize().unwrap();
        std::fs::create_dir(dir.join("music")).unwrap();
        house.share("Films", &dir.join("films")).unwrap();
        let head =
            "POST /api/folders HTTP/1.1\r\nHost: x\r\nx-zdm-key: right\r\nContent-Type: application/json";
        let look = async |path: Value| ask(port, head, &json!({ "path": path }).to_string()).await;
        let (code, answer) = look(json!(dir)).await;
        assert_eq!(code, 200, "{answer}");
        let found: Value = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
        let folders = json!([
            { "name": "films", "shared": true, "may": true, "opens": true },
            { "name": "music", "shared": false, "may": true, "opens": true },
        ]);
        assert_eq!(found, json!({ "path": dir, "folders": folders }), "its own folder isn't told");
        for bad in [json!("/etc"), json!("/srv/../etc"), json!(dir.join("own")), json!("films")] {
            assert_eq!(look(bad.clone()).await.0, 409, "{bad}");
        }
        assert_eq!(look(Value::Null).await.0, 200, "it begins somewhere");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn z33_what_the_owner_does() {
        let (on, house, port) = place("owner").await;
        let good = async |body: Value| {
            let (code, answer) = order(port, body.clone()).await;
            assert_eq!(code, 200, "{body} {answer}");
            serde_json::from_str::<Value>(&answer).unwrap()
        };
        let films = on.0.join("films");
        good(json!({ "what": "add-person", "name": "Amer", "login": "amer", "rights": [] })).await;
        let folder = good(json!({ "what": "share", "name": "Films", "path": films })).await["id"].clone();
        let sara = good(
            json!({ "what": "add-person", "name": "Sara", "login": "sara", "rights": [[folder, "read"]] }),
        )
        .await["id"]
            .clone();
        // Nobody is half made: with a folder that isn't there nobody is added.
        let (code, _) =
            order(port, json!({ "what": "add-person", "name": "O", "login": "o", "rights": [[99, "read"]] }))
                .await;
        assert!(code == 409 && house.book().people.len() == 2);
        let code = good(json!({ "what": "invite", "person": sara })).await["code"].clone();
        let code = code.as_str().unwrap();
        assert!(code.starts_with("zdm1-") && code.ends_with("@nas.local:7422#abc?sara"), "{code}");
        // A new server has no name yet, and its address can be written all the same.
        good(json!({ "what": "server", "name": "", "address": "nas.example" })).await;
        let again = good(json!({ "what": "invite", "person": sara })).await["code"].clone();
        assert!(again.as_str().unwrap().contains("@nas.example:7422#"));
        good(json!({ "what": "passwords", "on": true })).await;
        let password =
            good(json!({ "what": "password", "person": sara, "on": true })).await["password"].clone();
        let password = password.as_str().unwrap();
        assert!(house.sign_in("sara", password, IpAddr::from([10, 0, 0, 1])).is_ok(), "{password}");
        for (bad, says) in [
            (json!({ "what": "share", "name": "Etc", "path": "/etc" }), "can’t be shared"),
            (json!({ "what": "share", "name": "Films", "path": films }), "taken"),
            (json!({ "what": "remove-person", "person": 1 }), "owner"),
            (json!({ "what": "server", "name": "Home", "address": "a b" }), "can’t be used"),
        ] {
            let (code, answer) = order(port, bad.clone()).await;
            assert!(code == 409 && answer.contains(says), "{bad} {answer}");
        }
        let (refused, says) = order(port, json!({ "what": "download", "links": "file:///etc/passwd", "folder": folder, "inside": "", "tonight": false })).await;
        assert!(refused == 409 && !says.is_empty(), "{says}");
        good(json!({ "what": "limits", "down": 1_000_000, "atOnce": 2 })).await;
        assert!(order(port, json!({ "what": "run", "command": "id" })).await.0 >= 400);
        // What the page gets has no secret in it.
        let head = "GET /api/all HTTP/1.1\r\nHost: x\r\nx-zdm-key: right";
        let (_, shown) = ask(port, head, "").await;
        assert!(shown.contains("\"Sara\"") && shown.contains("\"invited\":true"));
        for secret in [password, "argon2", "trace", &code[5..20]] {
            assert!(!shown.contains(secret), "{secret}");
        }
        let (_, log) = ask(port, "GET /api/log HTTP/1.1\r\nHost: x\r\nx-zdm-key: right", "").await;
        assert!(log.contains("connected"), "{log}");
        let own = on.0.join("own");
        let key = page_key(&own).unwrap();
        assert_eq!(page_key(&own).unwrap(), key);
        assert_ne!(new_page_key(&own).unwrap(), key);
        assert_ne!(page_key(&own).unwrap(), key);
    }
}
