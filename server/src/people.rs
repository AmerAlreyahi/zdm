//! The people of a server, and what each may see. The owner makes them; there are no accounts anywhere else.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::jellyfin::Jellyfin;
use crate::transmission::Transmission;

const WEEK: u64 = 7 * 24 * 60 * 60;
/// Longer words only cost time.
const LONGEST_PASSWORD: usize = 256;
pub const SHORTEST_PASSWORD: usize = 10;

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Right {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    /// What people see. Where it lies is nobody's business.
    pub name: String,
    pub path: PathBuf,
}

/// A computer of somebody, known by its key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Invitation {
    /// Only its trace is kept: who reads this file can't use it.
    trace: String,
    until: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: u32,
    /// How they sign in.
    pub login: String,
    pub name: String,
    /// Sees everything, and makes the others.
    #[serde(default)]
    pub owner: bool,
    /// By the number of the folder. What isn't here is invisible.
    #[serde(default)]
    pub rights: BTreeMap<u32, Right>,
    /// May not delete or replace, also where they may write.
    #[serde(default)]
    pub keeps_all: bool,
    /// Seconds since 1970. After that they are nobody.
    #[serde(default)]
    pub until: Option<u64>,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    invitation: Option<Invitation>,
}

impl Person {
    pub fn is_invited(&self) -> bool {
        self.invitation.as_ref().is_some_and(|i| i.until > now())
    }

    pub fn has_password(&self) -> bool {
        self.password.is_some()
    }

    pub fn is_over(&self, now: u64) -> bool {
        self.until.is_some_and(|until| until <= now)
    }

    pub fn right(&self, folder: u32) -> Option<Right> {
        if self.owner { Some(Right::Write) } else { self.rights.get(&folder).copied() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// Letters, digits, and `.`, `-`, `_` in between.
    Login,
    Name,
    Taken,
    /// Fewer than ten characters, or far too many.
    Password,
    NotFound,
    /// Somebody has to be the owner.
    LastOwner,
    /// Used, too old, or never made.
    Invitation,
    Key,
    /// It couldn't be written down, so it isn't so.
    NotSaved,
}

/// Everybody and all folders, as they stand in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    pub folders: Vec<Folder>,
    pub people: Vec<Person>,
    /// The last number that was given to anybody or anything. None comes a second time: an old right, or somebody who is
    /// still connected, would belong to something new.
    #[serde(default)]
    last: u32,
    /// Whether people may come with a password, for programs like FileZilla.
    #[serde(default)]
    pub passwords: bool,
    /// What the server is called, and how people reach it from where they are.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub jellyfin: Option<Jellyfin>,
    #[serde(default)]
    pub transmission: Option<Transmission>,
}

fn is_a_login(login: &str) -> bool {
    let ends = |c: Option<u8>| c.is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let bytes = login.as_bytes();
    login.len() <= 32
        && ends(bytes.first().copied())
        && ends(bytes.last().copied())
        && bytes.iter().all(|c| ends(Some(*c)) || b"._-".contains(c))
}

fn is_shown(name: &str) -> bool {
    !name.trim().is_empty() && name.trim() == name && name.len() <= 100 && !name.contains(char::is_control)
}

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Without it no secret is one.
    getrandom::fill(&mut bytes).expect("this computer gives no random numbers");
    bytes
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn trace(code: &str) -> String {
    hex(&Sha256::digest(code.trim().as_bytes()))
}

fn seal(password: &str) -> Result<String, Wrong> {
    if password.chars().count() < SHORTEST_PASSWORD || password.len() > LONGEST_PASSWORD {
        return Err(Wrong::Password);
    }
    let salt = SaltString::encode_b64(&random::<16>()).map_err(|_| Wrong::Password)?;
    let sealed = Argon2::default().hash_password(password.as_bytes(), &salt).map_err(|_| Wrong::Password)?;
    Ok(sealed.to_string())
}

/// Of a password nobody knows.
const NOBODY: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

/// Takes the same time whether there is such a person or not, or somebody could find out who is here.
pub(crate) fn fits(password: &str, sealed: Option<&str>) -> bool {
    if password.len() > LONGEST_PASSWORD {
        return false;
    }
    let Ok(sealed_one) = PasswordHash::new(sealed.unwrap_or(NOBODY)) else { return false };
    Argon2::default().verify_password(password.as_bytes(), &sealed_one).is_ok() && sealed.is_some()
}

impl Book {
    pub fn load(file: &Path) -> std::io::Result<Self> {
        match std::fs::read(file) {
            // Nothing is guessed from a broken file: it says who may see what.
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let new = file.with_extension("new");
        let _ = std::fs::remove_file(&new);
        let mut open = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&new)?;
        open.write_all(&serde_json::to_vec_pretty(self)?)?;
        open.sync_all()?;
        std::fs::rename(new, file)
    }

    pub fn person(&self, id: u32) -> Option<&Person> {
        self.people.iter().find(|p| p.id == id)
    }

    fn number(&mut self) -> u32 {
        let used = self.people.iter().map(|p| p.id).chain(self.folders.iter().map(|f| f.id));
        self.last = used.max().unwrap_or(0).max(self.last) + 1;
        self.last
    }

    fn person_mut(&mut self, id: u32) -> Result<&mut Person, Wrong> {
        self.people.iter_mut().find(|p| p.id == id).ok_or(Wrong::NotFound)
    }

    pub fn by_login(&self, login: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.login == login)
    }

    pub(crate) fn sealed(person: &Person) -> Option<&str> {
        person.password.as_deref()
    }

    /// Adds somebody who sees nothing yet. The very first one is the owner.
    pub fn add_person(&mut self, login: &str, name: &str) -> Result<u32, Wrong> {
        if !is_a_login(login) {
            return Err(Wrong::Login);
        }
        if !is_shown(name) {
            return Err(Wrong::Name);
        }
        if self.by_login(login).is_some() {
            return Err(Wrong::Taken);
        }
        let id = self.number();
        self.people.push(Person {
            id,
            login: login.into(),
            name: name.into(),
            owner: self.people.is_empty(),
            rights: BTreeMap::new(),
            keeps_all: false,
            until: None,
            devices: Vec::new(),
            password: None,
            invitation: None,
        });
        Ok(id)
    }

    pub fn remove_person(&mut self, id: u32) -> Result<(), Wrong> {
        let gone = self.person(id).ok_or(Wrong::NotFound)?;
        if gone.owner && self.people.iter().filter(|p| p.owner).count() == 1 {
            return Err(Wrong::LastOwner);
        }
        self.people.retain(|p| p.id != id);
        Ok(())
    }

    pub fn add_folder(&mut self, name: &str, path: &Path) -> Result<u32, Wrong> {
        if !is_shown(name) || !crate::share::is_a_name(name) {
            return Err(Wrong::Name);
        }
        if self.folders.iter().any(|f| f.name.to_lowercase() == name.to_lowercase()) {
            return Err(Wrong::Taken);
        }
        let id = self.number();
        self.folders.push(Folder { id, name: name.into(), path: path.into() });
        Ok(id)
    }

    pub fn remove_folder(&mut self, id: u32) -> Result<(), Wrong> {
        self.folders
            .iter()
            .position(|f| f.id == id)
            .map(|at| self.folders.remove(at))
            .ok_or(Wrong::NotFound)?;
        for person in &mut self.people {
            person.rights.remove(&id);
        }
        Ok(())
    }

    /// None hides the folder.
    pub fn allow(&mut self, person: u32, folder: u32, right: Option<Right>) -> Result<(), Wrong> {
        if !self.folders.iter().any(|f| f.id == folder) {
            return Err(Wrong::NotFound);
        }
        let person = self.person_mut(person)?;
        match right {
            Some(right) => drop(person.rights.insert(folder, right)),
            None => drop(person.rights.remove(&folder)),
        }
        Ok(())
    }

    /// Whether they may only add, and until when they are somebody.
    pub fn limit(&mut self, person: u32, keeps_all: bool, until: Option<u64>) -> Result<(), Wrong> {
        let person = self.person_mut(person)?;
        if person.owner && (keeps_all || until.is_some()) {
            return Err(Wrong::LastOwner);
        }
        (person.keeps_all, person.until) = (keeps_all, until);
        Ok(())
    }

    /// A password somebody can read out on the phone. Only this once: afterwards not even the server knows it.
    pub fn make_password(&mut self, person: u32) -> Result<String, Wrong> {
        /// Without those that look alike.
        const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
        let words: Vec<char> = random::<16>().iter().map(|b| LETTERS[usize::from(b % 32)] as char).collect();
        let password = words.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-");
        self.set_password(person, Some(&password))?;
        Ok(password)
    }

    pub fn set_jellyfin(&mut self, to: Option<Jellyfin>) -> Result<(), Wrong> {
        self.jellyfin = to;
        Ok(())
    }

    pub fn set_transmission(&mut self, to: Option<Transmission>) -> Result<(), Wrong> {
        self.transmission = to;
        Ok(())
    }

    pub fn let_passwords(&mut self, on: bool) -> Result<(), Wrong> {
        self.passwords = on;
        Ok(())
    }

    /// Without a name the page is called ZDM Server.
    pub fn set_server(&mut self, name: &str, address: &str) -> Result<(), Wrong> {
        let host = |c: char| c.is_ascii_alphanumeric() || ".-:[]".contains(c);
        if !(name.is_empty() || is_shown(name)) || address.len() > 255 || !address.chars().all(host) {
            return Err(Wrong::Name);
        }
        (self.name, self.address) = (name.into(), address.into());
        Ok(())
    }

    /// None takes it away.
    pub fn set_password(&mut self, person: u32, password: Option<&str>) -> Result<(), Wrong> {
        let sealed = password.map(seal).transpose()?;
        self.person_mut(person)?.password = sealed;
        Ok(())
    }

    /// A code that sets up one computer of this person, once, within a week. An older one no longer works.
    pub fn invite(&mut self, person: u32) -> Result<String, Wrong> {
        let code = format!("zdm1-{}", hex(&random::<20>()));
        self.person_mut(person)?.invitation = Some(Invitation { trace: trace(&code), until: now() + WEEK });
        Ok(code)
    }

    /// Whoever has the code brings the key of their computer. The answer is who they are.
    pub fn accept(&mut self, code: &str, device: &str, key: &str) -> Result<u32, Wrong> {
        let (trace, now) = (trace(code), now());
        let is_this =
            |p: &&mut Person| p.invitation.as_ref().is_some_and(|i| i.trace == trace && i.until > now);
        let taken = self.people.iter().any(|p| p.devices.iter().any(|d| d.key == key));
        let person = self.people.iter_mut().find(is_this).ok_or(Wrong::Invitation)?;
        if person.is_over(now) {
            return Err(Wrong::Invitation);
        }
        if taken || key.is_empty() || key.contains(char::is_control) {
            return Err(Wrong::Key);
        }
        let device = if is_shown(device) { device } else { "Computer" };
        person.devices.push(Device { name: device.into(), key: key.into() });
        person.invitation = None;
        Ok(person.id)
    }

    pub fn remove_device(&mut self, person: u32, key: &str) -> Result<(), Wrong> {
        self.person_mut(person)?.devices.retain(|d| d.key != key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z32_people_and_what_they_see() {
        let mut book = Book::default();
        let amer = book.add_person("amer", "Amer").unwrap();
        let sara = book.add_person("sara", "Sara").unwrap();
        for bad in ["", "Sara", "a b", "../x", ".a", "a-", "ü", &"a".repeat(33)] {
            assert_eq!(book.add_person(bad, "X"), Err(Wrong::Login), "{bad}");
        }
        assert_eq!(book.add_person("sara", "Another"), Err(Wrong::Taken));
        let media = book.add_folder("Media", Path::new("/srv/media")).unwrap();
        assert_eq!(book.add_folder("media", Path::new("/srv/x")), Err(Wrong::Taken));
        for bad in ["a/b", "..", "", " x", ".zdm-bin"] {
            assert_eq!(book.add_folder(bad, Path::new("/srv/x")), Err(Wrong::Name), "{bad}");
        }
        let right = |book: &Book, who| book.person(who).unwrap().right(media);
        assert_eq!(
            (right(&book, amer), right(&book, sara)),
            (Some(Right::Write), None),
            "nothing until it is given"
        );
        book.allow(sara, media, Some(Right::Read)).unwrap();
        assert_eq!(right(&book, sara), Some(Right::Read));
        // The right goes with the folder, and its number never comes back while somebody holds it.
        book.remove_folder(media).unwrap();
        assert_eq!(right(&book, sara), None);
        assert_eq!(book.allow(sara, media, Some(Right::Write)), Err(Wrong::NotFound));
        assert_eq!(book.remove_person(amer), Err(Wrong::LastOwner));
        assert_eq!(book.limit(amer, false, Some(1)), Err(Wrong::LastOwner));
        book.remove_person(sara).unwrap();
        assert!(book.person(sara).is_none());
        assert!(book.add_person("omar", "Omar").unwrap() > media, "no number comes twice");
    }

    #[test]
    fn z32_secrets_are_not_in_the_file() {
        let mut book = Book::default();
        let me = book.add_person("me", "Me").unwrap();
        assert_eq!(book.set_password(me, Some("short")), Err(Wrong::Password));
        book.set_password(me, Some("correct horse battery")).unwrap();
        let code = book.invite(me).unwrap();
        let file = std::env::temp_dir().join(format!("zdm-book-{}.json", std::process::id()));
        book.save(&file).unwrap();
        let words = std::fs::read_to_string(&file).unwrap();
        assert!(!words.contains("horse") && !words.contains(&code[5..]));
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(Book::load(&file).unwrap(), book);
        std::fs::write(&file, "{ half").unwrap();
        assert!(Book::load(&file).is_err(), "a broken one opens nothing");
        std::fs::remove_file(file).unwrap();
        let sealed = Book::sealed(book.person(me).unwrap());
        assert!(fits("correct horse battery", sealed) && !fits("correct horse", sealed));
        assert!(PasswordHash::new(NOBODY).is_ok(), "or it would answer faster");
        assert!(!fits("correct horse battery", None) && !fits("", None));
    }

    #[test]
    fn z32_an_invitation_works_once() {
        let mut book = Book::default();
        let me = book.add_person("me", "Me").unwrap();
        let old = book.invite(me).unwrap();
        let code = book.invite(me).unwrap();
        assert_eq!(book.accept(&old, "PC", "key a"), Err(Wrong::Invitation), "a newer one was made");
        assert_eq!(book.accept("", "PC", "key a"), Err(Wrong::Invitation));
        assert_eq!(book.accept(&code, "PC", "key\na"), Err(Wrong::Key));
        assert_eq!(book.accept(&format!(" {code}\n"), "PC", "key a"), Ok(me));
        assert_eq!(book.accept(&code, "PC", "key b"), Err(Wrong::Invitation), "a second time");
        let again = book.invite(me).unwrap();
        assert_eq!(book.accept(&again, "PC", "key a"), Err(Wrong::Key), "one key is one person");
        book.people[0].invitation.as_mut().unwrap().until = now();
        assert_eq!(book.accept(&again, "PC", "key c"), Err(Wrong::Invitation), "too old");
        assert_eq!(book.people[0].devices.len(), 1);
    }
}
