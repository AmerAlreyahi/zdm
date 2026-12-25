//! Putting a checked file in the place of this program.
use crate::list::{File, hex};
use crate::{Error, list};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

/// How this copy came onto the computer, which decides how it is renewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Our installer, for this person only.
    WindowsSetup,
    AppImage(PathBuf),
    /// The `.app` folder.
    MacApp(PathBuf),
    /// The package system, a store, or a build of one's own: ZDM only says that there is something new.
    Managed,
}

/// How this running copy was installed.
pub fn kind() -> Kind {
    let Ok(program) = std::env::current_exe() else { return Kind::Managed };
    if cfg!(windows) {
        let mine = std::env::var_os("LOCALAPPDATA").is_some_and(|d| program.starts_with(d));
        if mine && program.with_file_name("unins000.exe").is_file() {
            return Kind::WindowsSetup;
        }
    }
    if cfg!(target_os = "linux")
        && let (Some(image), Some(inside)) = (std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"))
        // The variables are inherited; they count only if this program lies in that image.
        && program.starts_with(inside)
    {
        return Kind::AppImage(image.into());
    }
    if cfg!(target_os = "macos")
        && let Some(app) = program.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))
        // A copy opened straight from the disk image can't be replaced.
        && !app.starts_with("/Volumes") && !app.to_string_lossy().contains("/AppTranslocation/")
    {
        return Kind::MacApp(app.to_owned());
    }
    Kind::Managed
}

impl Kind {
    /// The name of the fitting file in the list. None when ZDM can't renew itself.
    pub fn target(&self) -> Option<String> {
        let system = match self {
            Self::WindowsSetup => "windows",
            Self::AppImage(_) => "linux",
            Self::MacApp(_) => "macos",
            Self::Managed => return None,
        };
        Some(format!("{system}-{}", std::env::consts::ARCH))
    }
}

/// A checked file. It stays open, so that on Windows nobody can change it before it is started.
#[derive(Debug)]
pub struct Ready {
    path: PathBuf,
    held: fs::File,
}

fn hold(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    // Others may read it, not write or replace it.
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1);
    options.open(path)
}

impl Ready {
    /// Accepts the file only if it is the one in the list.
    pub(crate) fn check(path: &Path, file: &File) -> Result<Self, Error> {
        let mut held = hold(path)?;
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 1 << 16];
        loop {
            match held.read(&mut buffer)? {
                0 => break,
                n => digest.update(&buffer[..n]),
            }
        }
        if hex(&digest.finalize()) != file.sha256 {
            drop(held);
            let _ = fs::remove_file(path);
            return Err(Error::NotOurs);
        }
        Ok(Self { path: path.to_owned(), held })
    }

    /// Installs the update. When this returns Ok, close ZDM: the new one starts by itself.
    pub fn install(self, kind: &Kind) -> Result<(), Error> {
        match kind {
            Kind::WindowsSetup => {
                Command::new(&self.path)
                    .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CURRENTUSER", "/RELAUNCH=1"])
                    .spawn()?;
                // The setup is running and Windows keeps its file from here on.
                drop(self.held);
                Ok(())
            }
            Kind::AppImage(image) => {
                self.replace_file(image)?;
                Command::new(image).spawn()?;
                Ok(())
            }
            Kind::MacApp(app) => {
                self.replace_app(app)?;
                Command::new("/usr/bin/open").arg("-n").arg(app).spawn()?;
                Ok(())
            }
            Kind::Managed => Err(Error::NotForThisSystem),
        }
    }

    /// Puts the file in the place of `old` in one step: a crash leaves the old one or the new one, never half.
    #[doc(hidden)]
    pub fn replace_file(&self, old: &Path) -> Result<(), Error> {
        let beside = old.with_extension(format!("zdm-new-{}", std::process::id()));
        let done = (|| {
            // From the open file, which is the one that was checked.
            let mut from = &self.held;
            io::Seek::rewind(&mut from)?;
            let mut to = fs::File::create_new(&beside)?;
            io::copy(&mut from, &mut to)?;
            to.set_permissions(fs::metadata(old)?.permissions())?;
            to.sync_all()?;
            fs::rename(&beside, old)
        })();
        if done.is_err() {
            let _ = fs::remove_file(&beside);
        }
        Ok(done?)
    }

    /// Unpacks the `.tar.gz` beside `app` and swaps the two. The old one comes back if the swap fails.
    #[doc(hidden)]
    pub fn replace_app(&self, app: &Path) -> Result<(), Error> {
        let folder = app.parent().ok_or(Error::NotForThisSystem)?;
        let work = folder.join(format!(".zdm-update-{}", std::process::id()));
        fs::create_dir(&work)?;
        let done = (|| -> Result<(), Error> {
            let mut from = &self.held;
            io::Seek::rewind(&mut from)?;
            let mut tar = Command::new("tar");
            tar.arg("-xzf").arg("-").arg("-C").arg(&work).stdin(self.held.try_clone()?);
            let unpacked = tar.status()?.success();
            // The person may have given the installed one another name.
            let is_app = |p: &PathBuf| p.is_dir() && p.extension().is_some_and(|e| e == "app");
            let new = fs::read_dir(&work)?.flatten().map(|e| e.path()).find(is_app);
            let Some(new) = new.filter(|_| unpacked) else { return Err(Error::NotOurs) };
            let old = work.join("old");
            fs::rename(app, &old)?;
            if let Err(e) = fs::rename(&new, app) {
                fs::rename(&old, app)?;
                return Err(e.into());
            }
            Ok(())
        })();
        // Never while it still holds the only copy.
        if app.exists() {
            let _ = fs::remove_dir_all(&work);
        }
        done
    }
}

/// Describes a finished file for the list.
pub fn describe(path: &Path) -> io::Result<list::File> {
    let mut from = fs::File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut size = 0;
    loop {
        match from.read(&mut buffer)? {
            0 => break,
            n => {
                size += n as u64;
                digest.update(&buffer[..n]);
            }
        }
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Ok(list::File { name, size, sha256: hex(&digest.finalize()) })
}
