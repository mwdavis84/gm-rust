//! Remembered sign-in. The GroupMe access token lives only in the OS credential
//! store: Credential Manager on Windows, the login Keychain on macOS and the
//! Secret Service (GNOME Keyring, KWallet) elsewhere on Unix. Nothing is
//! written to the cache directory or logs. Without a usable store, sign-in still
//! works for the session and is simply not remembered.
use std::sync::Arc;

const SERVICE: &str = "CrabMe";
const ACCOUNT: &str = "groupme-token";

/// Where the access token is kept between launches. Calls block, so callers run
/// them on a blocking thread.
pub(crate) trait TokenStore: Send + Sync {
    /// `Err` means the store could not be read; `Ok(None)` means it holds no token.
    fn load(&self) -> Result<Option<String>, ()>;
    fn save(&self, token: &str);
    fn delete(&self);
}

/// The platform credential store.
pub(crate) struct Keychain;

impl Keychain {
    fn entry() -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, ACCOUNT).ok()
    }
}

impl TokenStore for Keychain {
    fn load(&self) -> Result<Option<String>, ()> {
        match Self::entry().ok_or(())?.get_password() {
            Ok(token) if !token.trim().is_empty() => Ok(Some(token)),
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(()),
        }
    }
    fn save(&self, token: &str) {
        if let Some(entry) = Self::entry() {
            let _ = entry.set_password(token);
        }
    }
    fn delete(&self) {
        if let Some(entry) = Self::entry() {
            let _ = entry.delete_credential();
        }
    }
}

pub(crate) type Store = Arc<dyn TokenStore>;

pub(crate) fn keychain() -> Store {
    Arc::new(Keychain)
}

pub(crate) async fn load(store: &Store) -> Result<Option<String>, ()> {
    let store = store.clone();
    tokio::task::spawn_blocking(move || store.load())
        .await
        .unwrap_or(Err(()))
}

pub(crate) async fn save(store: &Store, token: String) {
    let store = store.clone();
    let _ = tokio::task::spawn_blocking(move || store.save(&token)).await;
}

pub(crate) async fn delete(store: &Store) {
    let store = store.clone();
    let _ = tokio::task::spawn_blocking(move || store.delete()).await;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// An in-memory store for tests. `broken` simulates a missing keyring.
    #[derive(Default)]
    pub(crate) struct Memory {
        pub token: Mutex<Option<String>>,
        pub broken: bool,
    }
    impl TokenStore for Memory {
        fn load(&self) -> Result<Option<String>, ()> {
            if self.broken {
                return Err(());
            }
            Ok(self.token.lock().unwrap().clone())
        }
        fn save(&self, token: &str) {
            if !self.broken {
                *self.token.lock().unwrap() = Some(token.into());
            }
        }
        fn delete(&self) {
            *self.token.lock().unwrap() = None;
        }
    }

    #[test]
    #[ignore = "writes to the real OS credential store"]
    fn keychain_round_trip() {
        let store = Keychain;
        let before = store.load().unwrap();
        store.save("crabme-test-token");
        assert_eq!(store.load().unwrap().as_deref(), Some("crabme-test-token"));
        store.delete();
        assert_eq!(store.load().unwrap(), None);
        if let Some(token) = before {
            store.save(&token);
        }
    }
}
