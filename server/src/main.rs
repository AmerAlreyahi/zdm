//! Starts ZDM Server.
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("ZDM Server runs on Linux.");
    std::process::exit(1);
}

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match linux::main() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("ZDM Server can't run: {why}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io;
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::net::TcpListener;
    use tokio::signal::unix::{SignalKind, signal};
    use zdm_server::downloads::Downloads;
    use zdm_server::house::House;
    use zdm_server::{sftp, web};

    const HELP: &str = "\
ZDM Server: folders for several people, on a server of one's own.

  zdm-server            runs it
  zdm-server page       shows the address of its page
  zdm-server new-key    makes a new key for the page; start the server again afterwards

  ZDM_HOME              where it keeps its own things (/var/lib/zdm-server)
  ZDM_PAGE              where its page is (127.0.0.1:7420)
  ZDM_DOOR              where ZDM connects (0.0.0.0:7422)
  ZDM_SFTP              where FileZilla connects, once it is switched on (0.0.0.0:7423)
  ZDM_BEHIND_SIGN_IN=1  the page may be elsewhere than on this computer, because something with https and a
                        sign-in stands before it, as in ZerOS. Its key is still needed, once in each browser";

    fn at(name: &str, usual: &str) -> io::Result<SocketAddr> {
        let words = std::env::var(name).unwrap_or_else(|_| usual.into());
        words.parse().map_err(|_| io::Error::other(format!("{name} is no address with a port: {words}")))
    }

    fn only_root(why: io::Error) -> io::Error {
        let denied = why.kind() == io::ErrorKind::PermissionDenied;
        if denied { io::Error::other("only root or its own user may do this. Try it with sudo") } else { why }
    }

    pub fn main() -> io::Result<()> {
        let own = PathBuf::from(std::env::var("ZDM_HOME").unwrap_or_else(|_| "/var/lib/zdm-server".into()));
        let page = at("ZDM_PAGE", "127.0.0.1:7420")?;
        let behind = std::env::var("ZDM_BEHIND_SIGN_IN").is_ok_and(|v| v == "1");
        match std::env::args().nth(1).as_deref() {
            None => {}
            Some("--version") => {
                println!("zdm-server {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Some("new-key") => {
                web::new_page_key(&own).map_err(only_root)?;
                println!("Done. Start ZDM Server again: the old key opens the page until then.");
                return Ok(());
            }
            Some("page") => {
                let Some(key) = web::read_page_key(&own).map_err(only_root)? else {
                    return Err(io::Error::other("start it once before"));
                };
                println!(
                    "{}",
                    if behind {
                        format!("The key of the page: {key}")
                    } else {
                        format!("http://{page}/#{key}")
                    }
                );
                return Ok(());
            }
            Some(_) => {
                println!("{HELP}");
                return Ok(());
            }
        }
        // The key in the address would go over the network in the open.
        if !behind && !page.ip().is_loopback() {
            return Err(io::Error::other(
                "the page may only be on this computer (127.0.0.1), or behind another sign-in (ZDM_BEHIND_SIGN_IN=1)",
            ));
        }
        let house = House::open(&own)?;
        tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(house, own, page))
    }

    /// Lets people in with a password for as long as the owner wants that.
    async fn with_passwords(
        house: Arc<House>,
        downloads: Arc<Downloads>,
        at: SocketAddr,
        key: russh::keys::PrivateKey,
    ) {
        let mut runs: Option<tokio::task::JoinHandle<io::Result<()>>> = None;
        loop {
            let (wanted, is) = (house.book().passwords, runs.as_ref().is_some_and(|r| !r.is_finished()));
            if wanted && !is {
                match TcpListener::bind(at).await {
                    Ok(door) => {
                        runs = Some(tokio::spawn(sftp::serve(
                            house.clone(),
                            downloads.clone(),
                            door,
                            key.clone(),
                            true,
                        )))
                    }
                    Err(why) => eprintln!("Nobody can connect with a password: {at}: {why}"),
                }
            } else if !wanted && let Some(runs) = runs.take() {
                runs.abort();
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn run(house: Arc<House>, own: PathBuf, page: SocketAddr) -> io::Result<()> {
        let key = sftp::key(&own)?;
        let (door, with_password) = (at("ZDM_DOOR", "0.0.0.0:7422")?, at("ZDM_SFTP", "0.0.0.0:7423")?);
        let downloads = Downloads::open(house.clone())?;
        let shown = web::Page {
            house: house.clone(),
            downloads: downloads.clone(),
            key: web::page_key(&own)?,
            port: door.port(),
            sftp_port: with_password.port(),
            fingerprint: sftp::fingerprint(&key),
        };
        let page_door = TcpListener::bind(page).await?;
        let door = TcpListener::bind(door).await?;
        println!("ZDM Server {} runs. Its key is {}", env!("CARGO_PKG_VERSION"), sftp::fingerprint(&key));
        // Never the key itself: logs are copied and sent around.
        println!(
            "Its page asks for a key: `zdm-server page` shows it, and it stands in {}",
            own.join("page_key").display()
        );
        tokio::spawn(with_passwords(house.clone(), downloads.clone(), with_password, key.clone()));
        let (coming, tells) = (downloads.clone(), house.clone());
        tokio::spawn(async move {
            loop {
                let coming = coming.clone();
                let new = tokio::task::spawn_blocking(move || coming.tidy()).await.unwrap_or(false);
                let jellyfin = tells.book().jellyfin.clone().filter(|_| new);
                if let Some(jellyfin) = jellyfin
                    && let Err(why) = jellyfin.look().await
                {
                    eprintln!("{why}");
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        let bins = house.clone();
        tokio::spawn(async move {
            loop {
                let house = bins.clone();
                let _ = tokio::task::spawn_blocking(move || house.empty_bins()).await;
                tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
            }
        });
        let mut end = signal(SignalKind::terminate())?;
        // What is dropped at the end also takes away what is only half there.
        let done = tokio::select! {
            done = axum::serve(page_door, web::router(shown)).into_future() => done,
            done = sftp::serve(house, downloads.clone(), door, key, false) => done,
            _ = end.recv() => Ok(()),
            _ = tokio::signal::ctrl_c() => Ok(()),
        };
        // They go on at the next start.
        let _ = tokio::time::timeout(Duration::from_secs(8), downloads.close()).await;
        done
    }
}
