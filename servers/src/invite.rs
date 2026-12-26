//! An invitation of a ZDM Server: `zdm1-CODE@HOST:PORT#FINGERPRINT?LOGIN`. Whoever has it makes a key for this computer and
//! shows it to the server, once. No password goes anywhere.
use std::path::Path;

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey};

use crate::{Address, Problem, Sftp, SignIn};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    code: String,
    /// Where the server is, and as whom this computer signs in from then on.
    pub to: Address,
    /// Without it anybody on the way could be the server.
    fingerprint: String,
}

/// None if this is no invitation, or not all of one.
pub fn read(words: &str) -> Option<Invitation> {
    let (code, rest) = words.trim().split_once('@')?;
    let (place, rest) = rest.split_once('#')?;
    let (fingerprint, login) = rest.split_once('?')?;
    let (host, port) = place.rsplit_once(':')?;
    let is_code =
        code.strip_prefix("zdm1-").is_some_and(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()));
    let is_host = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c));
    let is_finger = fingerprint.len() == 43
        && fingerprint.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'));
    let is_login = (1..=32).contains(&login.len())
        && login.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
    if !(is_code && is_host && is_finger && is_login) {
        return None;
    }
    let to = Address {
        host: host.into(),
        port: port.parse().ok().filter(|p| *p > 0)?,
        user: login.into(),
        ..Address::default()
    };
    Some(Invitation { code: code.into(), to, fingerprint: format!("SHA256:{fingerprint}") })
}

/// Makes a key for this computer in `file`, which must not be there yet, and brings it to the server. The answer is the key
/// of the server. If it doesn't work nothing is left behind.
pub async fn accept(with: Invitation, file: &Path, computer: &str) -> Result<String, Problem> {
    let mut to = with.to;
    // The server says who it is before anything secret is said to it.
    let key = match Sftp::connect(&to, None, &SignIn::Agent).await {
        Err(Problem::NewKey { key, fingerprint }) if fingerprint == with.fingerprint => key,
        Err(Problem::NewKey { .. }) => {
            return Err(Problem::Other("This isn’t the server the invitation is for".into()));
        }
        Err(why) => return Err(why),
        Ok(_) => return Err(Problem::Refused),
    };
    make_key(file).map_err(|e| Problem::Here(e.to_string()))?;
    let computer: String = computer.chars().filter(|c| !c.is_control() && *c != '+').take(60).collect();
    let login = std::mem::replace(&mut to.user, format!("{}+{computer}", with.code));
    let mine = SignIn::Key { file: file.display().to_string(), words: None };
    match Sftp::connect(&to, Some(&key), &mine).await {
        Ok(on) => {
            on.close().await;
            Ok(key)
        }
        Err(why) => {
            // Only the answer may have been lost, and then the server knows this key already.
            to.user = login;
            if let (Problem::Unreachable(_), Ok(on)) = (&why, Sftp::connect(&to, Some(&key), &mine).await) {
                on.close().await;
                return Ok(key);
            }
            let _ = std::fs::remove_file(file);
            Err(why)
        }
    }
}

fn make_key(file: &Path) -> std::io::Result<()> {
    use std::io::Write as _;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut chance = russh::keys::key::safe_rng();
    let key = PrivateKey::random(&mut chance, Algorithm::Ed25519).map_err(std::io::Error::other)?;
    let words = key.to_openssh(LineEnding::LF).map_err(std::io::Error::other)?;
    let mut new = std::fs::File::options();
    new.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    let mut open = new.open(file)?;
    open.write_all(words.as_bytes())?;
    open.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z36_invitations() {
        let code = "zdm1-c1ead4665388c214b613557b32b3f31e4b99b56f";
        let finger = "9W98nsE7lUragYeKcmYnq2eUkRIIwnrVgC+YffFDvm/";
        let good = read(&format!(" {code}@nas.example:7422#{finger}?sara\n")).unwrap();
        assert_eq!(
            (good.to.host.as_str(), good.to.port, good.to.user.as_str()),
            ("nas.example", 7422, "sara")
        );
        assert_eq!(read(&format!("{code}@[fd00::1]:7422#{finger}?sara")).unwrap().to.host, "[fd00::1]");
        for bad in [
            code.to_string(),
            format!("{code}@nas.example:7422"),
            format!("{code}@nas.example:7422#{finger}"),
            format!("{code}@nas.example:0#{finger}?sara"),
            format!("{code}@nas/x:7422#{finger}?sara"),
            format!("{code}@nas.example:7422#short?sara"),
            format!("{code}@nas.example:7422#{finger}?../x"),
            format!("zdm1-xyz@nas.example:7422#{finger}?sara"),
            "me@nas.example:22".into(),
        ] {
            assert_eq!(read(&bad), None, "{bad}");
        }
    }
}
