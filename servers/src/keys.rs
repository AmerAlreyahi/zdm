//! Signing in, and the keys of both sides.
use std::path::PathBuf;
use std::sync::Arc;

use russh::client::{AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{
    Error as KeyError, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey, load_secret_key,
};
use russh::{MethodKind, MethodSet};
use zdm_protocol::door::Hidden;

use crate::sftp::Guard;
use crate::{Problem, SignIn};

/// Servers end the connection after a few keys that don't fit, usually six.
const KEYS_TRIED: usize = 5;

pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// Compares the key a server shows with the one remembered for it.
pub fn check(known: Option<&str>, shown: &PublicKey) -> Result<(), Problem> {
    let mut plain = shown.clone();
    plain.set_comment("");
    let key = plain.to_openssh().map_err(|e| Problem::Other(e.to_string()))?;
    let fingerprint = fingerprint(shown);
    let Some(known) = known else { return Err(Problem::NewKey { key, fingerprint }) };
    match PublicKey::from_openssh(known) {
        Ok(known) if known.key_data() == shown.key_data() => Ok(()),
        // One that can't be read is not a reason to trust the server.
        before => Err(Problem::KeyChanged {
            before: before.map_or_else(|_| known.to_string(), |k| self::fingerprint(&k)),
            key,
            fingerprint,
        }),
    }
}

pub async fn sign_in(ssh: &mut Handle<Guard>, user: &str, with: &SignIn) -> Result<(), Problem> {
    match with {
        SignIn::Password(password) => by_password(ssh, user, &password.0).await,
        SignIn::Key { file, words } => {
            let key = read_key(file.clone(), words.clone()).await?;
            let hash = rsa_hash(ssh).await?;
            let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
            done(ssh.authenticate_publickey(user, key).await?)
        }
        SignIn::Agent => by_agent(ssh, user).await,
    }
}

fn done(answer: AuthResult) -> Result<(), Problem> {
    match answer {
        AuthResult::Success => Ok(()),
        AuthResult::Failure { partial_success: true, .. } => Err(Problem::SecondStep),
        AuthResult::Failure { .. } => Err(Problem::Refused),
    }
}

async fn by_password(ssh: &mut Handle<Guard>, user: &str, password: &str) -> Result<(), Problem> {
    let asks = |left: &MethodSet| left.contains(&MethodKind::KeyboardInteractive);
    match ssh.authenticate_password(user, password).await? {
        // Many servers take the password only as the answer to a question.
        AuthResult::Failure { remaining_methods, partial_success: false } if asks(&remaining_methods) => {}
        answer => return done(answer),
    }
    let mut answer = ssh.authenticate_keyboard_interactive_start(user, None::<String>).await?;
    let mut told = false;
    // A server that never stops asking gets no more than this.
    for _ in 0..4 {
        let given = match answer {
            KeyboardInteractiveAuthResponse::Success => return Ok(()),
            KeyboardInteractiveAuthResponse::Failure { partial_success: true, .. } => {
                return Err(Problem::SecondStep);
            }
            KeyboardInteractiveAuthResponse::Failure { .. } => return Err(Problem::Refused),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => match prompts.as_slice() {
                [] => Vec::new(),
                // The password goes only into a hidden field, and only once.
                [one] if !one.echo && !told => {
                    told = true;
                    vec![password.to_string()]
                }
                _ => return Err(Problem::SecondStep),
            },
        };
        answer = ssh.authenticate_keyboard_interactive_respond(given).await?;
    }
    Err(Problem::SecondStep)
}

/// How to sign with an RSA key. Never with SHA-1.
async fn rsa_hash(ssh: &Handle<Guard>) -> Result<Option<HashAlg>, Problem> {
    Ok(ssh.best_supported_rsa_hash().await?.flatten().or(Some(HashAlg::Sha256)))
}

async fn read_key(file: String, words: Option<Hidden>) -> Result<PrivateKey, Problem> {
    let path = match (file.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(file),
    };
    // Opening a locked key takes a while on purpose.
    let read = tokio::task::spawn_blocking(move || match (load_secret_key(&path, None), words) {
        (Err(KeyError::KeyIsEncrypted), None) => Err(Problem::KeyLocked { wrong: false }),
        (Err(KeyError::KeyIsEncrypted), Some(words)) => {
            load_secret_key(&path, Some(&words.0)).map_err(|_| Problem::KeyLocked { wrong: true })
        }
        (read, _) => read.map_err(|e| Problem::KeyUnreadable(e.to_string())),
    });
    read.await.map_err(|e| Problem::Other(e.to_string()))?
}

type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

#[cfg(unix)]
async fn agent() -> Option<Agent> {
    AgentClient::connect_env().await.ok().map(AgentClient::dynamic)
}

#[cfg(windows)]
async fn agent() -> Option<Agent> {
    match AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
        Ok(agent) => Some(agent.dynamic()),
        // The one of PuTTY.
        Err(_) => AgentClient::connect_pageant().await.ok().map(AgentClient::dynamic),
    }
}

async fn by_agent(ssh: &mut Handle<Guard>, user: &str) -> Result<(), Problem> {
    let mut agent = agent().await.ok_or(Problem::NoAgent)?;
    let keys = agent.request_identities().await.map_err(|_| Problem::NoAgent)?;
    let hash = rsa_hash(ssh).await?;
    for key in keys.into_iter().take(KEYS_TRIED) {
        let AgentIdentity::PublicKey { key, .. } = key else { continue };
        let hash = hash.filter(|_| key.algorithm().is_rsa());
        match ssh.authenticate_publickey_with(user, key, hash, &mut agent).await {
            Ok(AuthResult::Failure { partial_success: false, .. }) => {}
            Ok(answer) => return done(answer),
            Err(e) => return Err(Problem::Other(e.to_string())),
        }
    }
    Err(Problem::Refused)
}
