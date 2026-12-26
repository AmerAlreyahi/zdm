//! The sites somebody has saved in FileZilla. Only read, never changed.
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zdm_protocol::door::Hidden;

use crate::xml::{self, Step};
use crate::{Problem, Protocol};

/// One site as it stands there.
#[derive(Debug, Default)]
pub struct Site {
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    /// The folder it opens with. Empty lets the server say.
    pub start: String,
    pub user: String,
    pub password: Option<Hidden>,
    pub key_file: Option<String>,
    /// Its password is there, but only FileZilla can open it.
    pub locked: bool,
    protocol: String,
}

impl Site {
    /// None for a kind ZDM doesn't have, or one without encryption.
    pub fn kind(&self) -> Option<Protocol> {
        match self.protocol.as_str() {
            // "Encryption if there is some" becomes "only with".
            "0" | "4" => Some(Protocol::Ftps),
            "1" => Some(Protocol::Sftp),
            "7" => Some(Protocol::S3),
            "9" => Some(Protocol::Dav),
            _ => None,
        }
    }
}

/// `1 0 3 var 3 www` is /var/www: the system, a beginning, then each folder after its length.
fn folder(words: &str) -> Option<String> {
    if words == "1 0" {
        return Some("/".into());
    }
    let rest = words.strip_prefix("1 0 ").or_else(|| words.strip_prefix("0 0 "))?;
    let (mut path, mut rest) = (String::new(), rest);
    while !rest.is_empty() {
        let (length, after) = rest.split_once(' ')?;
        let length: usize = length.parse().ok()?;
        let end = after.char_indices().nth(length).map_or(after.len(), |(at, _)| at);
        let name = &after[..end];
        if name.chars().count() != length || !crate::is_a_name(name) || name.contains(char::is_control) {
            return None;
        }
        path = format!("{path}/{name}");
        rest = &after[end..];
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    Some(path)
}

/// Every site in a `sitemanager.xml`, also those in folders.
pub fn read(xml: &str) -> Result<Vec<Site>, Problem> {
    let (mut all, mut one, mut is_filezilla) = (Vec::new(), None::<Site>, false);
    // A site may have bookmarks, with names and folders of their own.
    let (mut in_bookmark, mut coding, mut sign_in) = (false, String::new(), String::new());
    xml::read(xml.trim_start_matches('\u{feff}'), |step| match (step, &mut one) {
        (Step::Open("Servers"), _) => is_filezilla = true,
        (Step::Open("Server"), _) => {
            one = Some(Site::default());
            (in_bookmark, sign_in) = (false, String::new());
        }
        (Step::Open("Bookmark"), _) => in_bookmark = true,
        (Step::Close("Bookmark", _), _) => in_bookmark = false,
        (Step::Open("Pass"), _) => coding.clear(),
        (Step::With("encoding", how), _) => coding = how.into(),
        (Step::Close(tag, said), Some(site)) if !in_bookmark => match tag {
            "Name" => site.name = said.trim().into(),
            "Host" => site.host = said.trim().into(),
            "Port" => site.port = said.trim().parse().ok().filter(|p| *p > 0),
            "Protocol" => site.protocol = said.trim().into(),
            "User" => site.user = said.into(),
            "Logontype" => sign_in = said.trim().into(),
            "Keyfile" => site.key_file = Some(said.trim().to_string()).filter(|f| !f.is_empty()),
            "RemoteDir" => site.start = folder(said).unwrap_or_default(),
            "Pass" if !said.is_empty() => match coding.as_str() {
                "base64" => {
                    let words = STANDARD.decode(said.trim()).ok().and_then(|b| String::from_utf8(b).ok());
                    site.password = words.map(Hidden);
                }
                "" => site.password = Some(Hidden(said.into())),
                _ => site.locked = true,
            },
            "Server" => {
                if let Some(mut site) = one.take() {
                    match sign_in.as_str() {
                        // A key instead of a password.
                        "5" => site.password = None,
                        "0" => site.user = "anonymous".into(),
                        _ => site.key_file = None,
                    }
                    all.push(site);
                }
            }
            _ => {}
        },
        _ => {}
    })
    .map_err(|_| Problem::Here("This isn’t a file with FileZilla’s sites".into()))?;
    if is_filezilla {
        Ok(all)
    } else {
        Err(Problem::Here("This isn’t a file with FileZilla’s sites".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z26_sites_of_filezilla() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<FileZilla3 version="3.67.0" platform="*nix"><Servers>
  <Server><Host>files.example.org</Host><Port>2222</Port><Protocol>1</Protocol><Type>0</Type><User>me &amp; you</User>
    <Pass encoding="base64">b3BlbiBzZXNhbWUgw7w=</Pass><Logontype>1</Logontype><Name>Studio</Name>
    <RemoteDir>1 0 3 var 7 my site</RemoteDir>
    <Bookmark><Name>Pictures</Name><RemoteDir>1 0 3 pic</RemoteDir></Bookmark></Server>
  <Folder expanded="1">Work
    <Folder expanded="0">Old<Server><Host>key.example.org</Host><Port>22</Port><Protocol>1</Protocol><User>root</User>
      <Keyfile>/home/me/.ssh/id</Keyfile><Logontype>5</Logontype><Name>Key</Name></Server></Folder>
    <Server><Host>web.example.org</Host><Port>21</Port><Protocol>0</Protocol><User>web12</User>
      <Pass encoding="crypt" pubkey="abc">c2VjcmV0</Pass><Logontype>1</Logontype><Name>Web</Name><RemoteDir /></Server>
  </Folder>
  <Server><Host>open.example.org</Host><Port>21</Port><Protocol>6</Protocol><Logontype>0</Logontype><Name>Open</Name></Server>
</Servers></FileZilla3>"#;
        let all = read(xml).unwrap();
        let says: Vec<_> =
            all.iter().map(|s| (s.name.as_str(), s.kind(), s.port, s.start.as_str())).collect();
        assert_eq!(
            says,
            [
                ("Studio", Some(Protocol::Sftp), Some(2222), "/var/my site"),
                ("Key", Some(Protocol::Sftp), Some(22), ""),
                ("Web", Some(Protocol::Ftps), Some(21), ""),
                ("Open", None, Some(21), ""),
            ]
        );
        assert_eq!(all[0].user, "me & you");
        assert_eq!(all[0].password.as_ref().unwrap().0, "open sesame ü");
        assert_eq!((all[1].key_file.as_deref(), all[1].password.is_none()), (Some("/home/me/.ssh/id"), true));
        assert!(all[2].locked && all[2].password.is_none());
        assert_eq!(all[3].user, "anonymous");
        for other in ["", "<html></html>", "not xml <", "<FileZilla3><Servers><Server>"] {
            let read = read(other);
            assert!(read.as_ref().map_or(true, Vec::is_empty), "{other}");
        }
        assert!(read("<html></html>").is_err());
    }

    #[test]
    fn z26_folders_of_filezilla() {
        assert_eq!(folder("1 0 4 home 2 me").as_deref(), Some("/home/me"));
        assert_eq!(folder("1 0").as_deref(), Some("/"));
        assert_eq!(folder("1 0 4 a  b").as_deref(), Some("/a  b"));
        for bad in ["", "1 0 9 home", "1 0 2 ..", "1 0 x home", "1 0 3 a/b", "8 0 2 C:"] {
            assert_eq!(folder(bad), None, "{bad}");
        }
    }
}
