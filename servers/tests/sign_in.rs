//! Signing in, against a server made here. It writes down what it was told, so that a test sees what got out.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::keys::key::safe_rng;
use russh::keys::{Algorithm, PrivateKey};
use russh::server::{Auth, ChannelOpenHandle, Msg, Response, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use russh_sftp::protocol::{
    File, FileAttributes, Handle, Name, SftpHandle, SftpString, Status, StatusCode, Version,
};
use zdm_protocol::door::Hidden;
use zdm_servers::{Address, Kind, Problem, Sftp, SignIn};

/// How the server wants the password.
#[derive(Clone, Copy, PartialEq)]
enum Wants {
    Password,
    /// As the answer to a hidden question.
    Answer,
    /// As the answer to a question whose answer is shown.
    OpenAnswer,
    /// And a code after it.
    Code,
}

struct Practice {
    wants: Wants,
    heard: Arc<Mutex<Vec<String>>>,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

fn refused(then: MethodKind) -> Auth {
    Auth::Reject { proceed_with_methods: Some(MethodSet::from([then].as_slice())), partial_success: false }
}

impl russh::server::Handler for Practice {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        self.heard.lock().unwrap().push(format!("{user}:{password}"));
        Ok(match self.wants {
            Wants::Password if password == "right" => Auth::Accept,
            Wants::Password => refused(MethodKind::Password),
            _ => refused(MethodKind::KeyboardInteractive),
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        _: &str,
        _: &str,
        answers: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let ask = |words: &'static str, shown| Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: vec![(words.into(), shown)].into(),
        };
        let Some(mut answers) = answers else { return Ok(ask("Password:", self.wants == Wants::OpenAnswer)) };
        let answer = answers.next().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        self.heard.lock().unwrap().push(format!("answer:{answer}"));
        Ok(match self.wants {
            Wants::Code => ask("Code:", false),
            _ if answer == "right" => Auth::Accept,
            _ => refused(MethodKind::KeyboardInteractive),
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        _: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(channel) = self.channels.remove(&id) {
            session.channel_success(id)?;
            russh_sftp::server::run(channel.into_stream(), Files::default()).await;
        }
        Ok(())
    }
}

/// One folder with honest and dishonest names in it.
#[derive(Default)]
struct Files {
    told: bool,
}

impl russh_sftp::server::Handler for Files {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn init(&mut self, _: u32, _: HashMap<String, String>) -> Result<Version, StatusCode> {
        Ok(Version::new())
    }

    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, StatusCode> {
        Ok(Status {
            id,
            status_code: StatusCode::Ok,
            error_message: String::new(),
            language_tag: String::new(),
        })
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, StatusCode> {
        self.told = false;
        match path.as_bytes() {
            b"/home" => Ok(Handle { id, handle: "h".to_string().into() }),
            b"/secret" => Err(StatusCode::PermissionDenied),
            _ => Err(StatusCode::NoSuchFile),
        }
    }

    async fn readdir(&mut self, id: u32, _: SftpHandle) -> Result<Name, StatusCode> {
        if std::mem::replace(&mut self.told, true) {
            return Err(StatusCode::Eof);
        }
        let of = |mode: u32| FileAttributes {
            size: Some(7),
            permissions: Some(mode),
            mtime: Some(1_700_000_000),
            ..FileAttributes::empty()
        };
        let mut files: Vec<File> = [
            ("b.txt", 0o100_644),
            ("Zoo", 0o040_755),
            ("a.txt", 0o100_600),
            ("link", 0o120_777),
            (".", 0o040_755),
            ("..", 0o040_755),
            ("../../.bashrc", 0o100_644),
            ("/etc/passwd", 0o100_644),
            ("", 0o100_644),
        ]
        .map(|(name, mode)| File::new(name, of(mode)))
        .into();
        let mut old = SftpString::default();
        old.push_str(b"caf\xe9.txt");
        files.push(File::new(old, of(0o100_644)));
        Ok(Name { id, files })
    }

    async fn realpath(&mut self, id: u32, _: SftpString) -> Result<Name, StatusCode> {
        Ok(Name { id, files: vec![File::dummy("/home")] })
    }
}

type Heard = Arc<Mutex<Vec<String>>>;

/// Runs until the test ends.
async fn server(key: &PrivateKey, wants: Wants) -> (Address, Heard) {
    let mut config = russh::server::Config::default();
    config.auth_rejection_time = Duration::ZERO;
    config.keys = vec![key.clone()];
    let config = Arc::new(config);
    let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = door.local_addr().unwrap().port();
    let heard = Heard::default();
    let ears = heard.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = door.accept().await {
            let one = Practice { wants, heard: ears.clone(), channels: HashMap::new() };
            let config = config.clone();
            tokio::spawn(async move {
                if let Ok(running) = russh::server::run_stream(config, stream, one).await {
                    let _ = running.await;
                }
            });
        }
    });
    (Address { host: "127.0.0.1".into(), port, user: "me".into(), ..Address::default() }, heard)
}

fn new_key() -> PrivateKey {
    PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap()
}

fn line(key: &PrivateKey) -> String {
    key.public_key().to_openssh().unwrap()
}

fn password(words: &str) -> SignIn {
    SignIn::Password(Hidden(words.into()))
}

async fn problem(to: &Address, known: Option<&str>, with: &SignIn) -> Problem {
    match Sftp::connect(to, known, with).await {
        Ok(_) => panic!("signed in"),
        Err(why) => why,
    }
}

#[tokio::test]
async fn z22_nothing_is_said_to_a_server_nobody_has_checked() {
    let (key, other) = (new_key(), new_key());
    let (to, heard) = server(&key, Wants::Password).await;
    let Problem::NewKey { key: shown, fingerprint } = problem(&to, None, &password("right")).await else {
        panic!("not asked")
    };
    assert!(fingerprint.starts_with("SHA256:"), "{fingerprint}");
    // The key of another server, and one that can't be read.
    for known in [line(&other), "nonsense".into()] {
        let why = problem(&to, Some(&known), &password("right")).await;
        assert!(matches!(&why, Problem::KeyChanged { fingerprint: f, .. } if *f == fingerprint), "{why:?}");
    }
    assert!(heard.lock().unwrap().is_empty(), "the password got out: {heard:?}");
    // What was shown is what has to be remembered.
    Sftp::connect(&to, Some(&shown), &password("right")).await.unwrap().close().await;
    assert_eq!(*heard.lock().unwrap(), ["me:right"]);
}

#[tokio::test]
async fn z22_passwords() {
    let key = new_key();
    let (known, all) = (line(&key), [Wants::Password, Wants::Answer]);
    for wants in all {
        let (to, _) = server(&key, wants).await;
        assert!(Sftp::connect(&to, Some(&known), &password("right")).await.unwrap().is_open());
        assert_eq!(problem(&to, Some(&known), &password("wrong")).await, Problem::Refused);
    }
    // A question whose answer everybody sees is not one for a password.
    let (to, heard) = server(&key, Wants::OpenAnswer).await;
    assert_eq!(problem(&to, Some(&known), &password("right")).await, Problem::SecondStep);
    assert_eq!(*heard.lock().unwrap(), ["me:right"], "only the usual way");
    let (to, heard) = server(&key, Wants::Code).await;
    assert_eq!(problem(&to, Some(&known), &password("right")).await, Problem::SecondStep);
    assert_eq!(heard.lock().unwrap().iter().filter(|h| h.starts_with("answer")).count(), 1, "said once");
}

#[tokio::test]
async fn z22_folders_and_names_that_lead_out() {
    let key = new_key();
    let (to, _) = server(&key, Wants::Password).await;
    let on = Sftp::connect(&to, Some(&line(&key)), &password("right")).await.unwrap();
    assert_eq!(on.home().await.unwrap(), "/home");
    let all = on.list("/home").await.unwrap();
    let names: Vec<&str> = all.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Zoo", "a.txt", "b.txt", "caf\u{fffd}.txt", "link"]);
    assert_eq!((all[0].kind, all[0].size, all[0].mode), (Kind::Folder, None, Some(0o755)));
    assert_eq!((all[1].kind, all[1].size, all[1].changed), (Kind::File, Some(7), Some(1_700_000_000)));
    assert_eq!(all[4].kind, Kind::Link);
    assert_eq!(on.list("/secret").await, Err(Problem::NotAllowed));
    assert_eq!(on.list("/gone").await, Err(Problem::NotFound));
}

#[tokio::test]
async fn z22_nobody_there() {
    let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let to = Address {
        host: "127.0.0.1".into(),
        port: door.local_addr().unwrap().port(),
        user: "me".into(),
        ..Address::default()
    };
    drop(door);
    assert!(matches!(problem(&to, None, &password("x")).await, Problem::Unreachable(_)));
}
