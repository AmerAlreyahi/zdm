//! Passwords in the store of the system: Credential Manager, Keychain, or the keyring of the desktop. Where there is
//! none a password is asked for each time. It is never written to a file.
use keyring::Entry;
use zdm_protocol::door::Hidden;

const SERVICE: &str = "Zero Download Manager";

/// Called off the main thread and outside of tokio: the system may ask the person to unlock the store.
async fn aside<T: Send + 'static>(work: impl FnOnce() -> keyring::Result<T> + Send + 'static) -> Option<T> {
    let (tell, answer) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().name("secrets".into()).spawn(move || tell.send(work())).ok()?;
    answer.await.ok()?.ok()
}

/// `name` says which server it belongs to. False if this computer has no store, or the person said no.
pub async fn keep(name: String, secret: Hidden) -> bool {
    aside(move || Entry::new(SERVICE, &name)?.set_password(&secret.0)).await.is_some()
}

pub async fn find(name: String) -> Option<Hidden> {
    aside(move || Entry::new(SERVICE, &name)?.get_password()).await.map(Hidden)
}

/// True when nothing is left of it.
pub async fn forget(name: String) -> bool {
    aside(move || match Entry::new(SERVICE, &name)?.delete_credential() {
        Err(keyring::Error::NoEntry) => Ok(()),
        done => done,
    })
    .await
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Uses the real store of this computer, and clears up. On Linux: `cargo test -p zdm-servers secret -- --ignored`
    #[tokio::test]
    #[cfg_attr(target_os = "linux", ignore = "many Linux computers have no store")]
    async fn z22_a_password_is_kept_and_forgotten() {
        let name = format!("zdm-test-{}", std::process::id());
        assert_eq!(find(name.clone()).await, None);
        assert!(keep(name.clone(), Hidden("pass wörd".into())).await, "no store here");
        assert_eq!(find(name.clone()).await, Some(Hidden("pass wörd".into())));
        assert!(forget(name.clone()).await);
        assert_eq!(find(name.clone()).await, None);
        assert!(forget(name).await, "twice does no harm");
    }
}
