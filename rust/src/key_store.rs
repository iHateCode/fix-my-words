//! The OpenRouter key in the system's own store, under names of this program only, so the key of the
//! current app is never read.

use keyring_core::api::CredentialStoreApi;
use keyring_core::{Entry, Error};

use crate::types::*;

#[cfg(target_os = "macos")]
const SERVICE: &str = "com.ihatecode.FixMyWordsPOC";
#[cfg(target_os = "windows")]
const SERVICE: &str = "FixMyWordsPOC";
const ACCOUNT: &str = "openrouter-api-key";

pub struct SystemKeyStore;

/// The login keychain, which does not sync.
#[cfg(target_os = "macos")]
fn entry() -> Result<Entry, Error> {
    apple_native_keyring_store::keychain::Store::new()?.build(SERVICE, ACCOUNT, None)
}

/// Kept on this PC: the library's default can roam to other machines.
#[cfg(target_os = "windows")]
fn entry() -> Result<Entry, Error> {
    let modifiers = std::collections::HashMap::from([
        ("target", "FixMyWordsPOC/OpenRouterKey"),
        ("persistence", "local"),
    ]);
    windows_native_keyring_store::Store::new()?.build(SERVICE, ACCOUNT, Some(&modifiers))
}

/// The library's error is dropped here: it can hold the bytes of the stored value.
fn kind(error: Error) -> KeyStoreError {
    match error {
        Error::NoStorageAccess(_) => KeyStoreError::Locked,
        _ => KeyStoreError::Failed,
    }
}

impl KeyStore for SystemKeyStore {
    fn read(&self) -> Result<Option<ApiKey>, KeyStoreError> {
        match entry().and_then(|entry| entry.get_password()) {
            Ok(stored) => Ok(ApiKey::new(&stored)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(kind(error)),
        }
    }

    fn save(&self, key: &ApiKey) -> Result<(), KeyStoreError> {
        entry()
            .and_then(|entry| entry.set_password(key.expose()))
            .map_err(kind)
    }

    fn remove(&self) -> Result<(), KeyStoreError> {
        match entry().and_then(|entry| entry.delete_credential()) {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(kind(error)),
        }
    }
}
