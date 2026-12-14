//! Saved SSH secrets and AI API keys in the OS credential store: Keychain (macOS, iOS),
//! Credential Manager (Windows) and the Keystore-backed store (Android).
//! Other platforms (Linux, only used for CI) have no store, and saving is
//! reported as unavailable.

use serde::{Deserialize, Serialize};

const SERVICE: &str = "id.go.tabalongkab.nettools.ssh";
/// AI provider API keys: account = provider id, value = JSON `{ key, origin }`.
const AI_SERVICE: &str = "id.go.tabalongkab.nettools.ai";

/// What is stored per credential, as one JSON string.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Secret {
    pub password: Option<String>,
    pub private_key: Option<String>,
    pub passphrase: Option<String>,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Installs the platform store. Returns whether secrets can be saved.
pub fn init() -> bool {
    match platform_store() {
        Ok(Some(store)) => {
            keyring_core::set_default_store(store);
            true
        }
        Ok(None) => false,
        Err(e) => {
            eprintln!("keychain unavailable: {e}");
            false
        }
    }
}

#[cfg(target_os = "macos")]
fn platform_store() -> keyring_core::Result<Option<std::sync::Arc<keyring_core::CredentialStore>>> {
    Ok(Some(apple_native_keyring_store::keychain::Store::new()?))
}

#[cfg(target_os = "ios")]
fn platform_store() -> keyring_core::Result<Option<std::sync::Arc<keyring_core::CredentialStore>>> {
    Ok(Some(apple_native_keyring_store::protected::Store::new()?))
}

#[cfg(target_os = "windows")]
fn platform_store() -> keyring_core::Result<Option<std::sync::Arc<keyring_core::CredentialStore>>> {
    Ok(Some(windows_native_keyring_store::Store::new()?))
}

#[cfg(target_os = "android")]
fn platform_store() -> keyring_core::Result<Option<std::sync::Arc<keyring_core::CredentialStore>>> {
    Ok(Some(android_native_keyring_store::Store::new()?))
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows", target_os = "android")))]
fn platform_store() -> keyring_core::Result<Option<std::sync::Arc<keyring_core::CredentialStore>>> {
    Ok(None)
}

fn entry(id: &str) -> Result<keyring_core::Entry, String> {
    entry_in(SERVICE, id)
}

fn entry_in(service: &str, id: &str) -> Result<keyring_core::Entry, String> {
    // iOS: readable only while unlocked, and never in backups or iCloud Keychain.
    #[cfg(target_os = "ios")]
    let entry = keyring_core::Entry::new_with_modifiers(
        service,
        id,
        &std::collections::HashMap::from([("access-policy", "when-unlocked-this-device-only")]),
    );
    #[cfg(not(target_os = "ios"))]
    let entry = keyring_core::Entry::new(service, id);
    entry.map_err(|e| format!("keychain: {e}"))
}

pub fn put(id: &str, secret: &Secret) -> Result<(), String> {
    let json = serde_json::to_string(secret).map_err(|e| e.to_string())?;
    entry(id)?.set_password(&json).map_err(|e| format!("keychain: {e}"))
}

pub fn get(id: &str) -> Result<Secret, String> {
    let json = entry(id)?.get_password().map_err(|e| match e {
        keyring_core::Error::NoEntry => {
            "the saved secret is missing from the system keychain; save the credential again".to_string()
        }
        e => format!("keychain: {e}"),
    })?;
    serde_json::from_str(&json).map_err(|e| format!("keychain: {e}"))
}

/// Deletes the secret; a missing entry is not an error.
pub fn delete(id: &str) -> Result<(), String> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("keychain: {e}")),
    }
}

pub fn ai_put(id: &str, key: &str) -> Result<(), String> {
    entry_in(AI_SERVICE, id)?
        .set_password(key)
        .map_err(|e| format!("keychain: {e}"))
}

/// `None` when no key is stored for this provider.
pub fn ai_get(id: &str) -> Result<Option<String>, String> {
    match entry_in(AI_SERVICE, id)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("keychain: {e}")),
    }
}

pub fn ai_delete(id: &str) -> Result<(), String> {
    match entry_in(AI_SERVICE, id)?.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("keychain: {e}")),
    }
}
