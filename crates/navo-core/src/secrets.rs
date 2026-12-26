//! Token storage.
//!
//! Windows: Windows Credential Manager (service `navo`).
//! Elsewhere (or with `NAVO_HOME` set): a JSON file with 0600 permissions in
//! the data dir. That includes macOS on purpose: the Keychain ties an item to
//! the code signature of the app that wrote it, and navo is only ad-hoc
//! signed, so every `navo update` would make the Keychain ask again.

use crate::{Error, Result};
use std::collections::BTreeMap;

#[cfg(windows)]
const SERVICE: &str = "navo";

/// Read a secret, e.g. `get("yandex.token")`.
pub fn get(key: &str) -> Result<Option<String>> {
    if use_keyring() {
        #[cfg(windows)]
        return keyring_get(key);
    }
    Ok(file_load()?.get(key).cloned())
}

pub fn set(key: &str, value: &str) -> Result<()> {
    if use_keyring() {
        #[cfg(windows)]
        return keyring_set(key, value);
    }
    let mut m = file_load()?;
    m.insert(key.to_string(), value.to_string());
    file_save(&m)
}

pub fn delete(key: &str) -> Result<()> {
    if use_keyring() {
        #[cfg(windows)]
        return keyring_delete(key);
    }
    let mut m = file_load()?;
    if m.remove(key).is_some() {
        file_save(&m)?;
    }
    Ok(())
}

fn use_keyring() -> bool {
    cfg!(windows) && std::env::var_os("NAVO_HOME").is_none()
}

#[cfg(windows)]
fn entry(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, key).map_err(|e| {
        Error::other(crate::trf!("хранилище паролей: {e}", "credential store: {e}", "parollar ombori: {e}"))
    })
}

#[cfg(windows)]
fn keyring_get(key: &str) -> Result<Option<String>> {
    match entry(key)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::other(crate::trf!(
            "хранилище паролей: {e}",
            "credential store: {e}",
            "parollar ombori: {e}"
        ))),
    }
}

#[cfg(windows)]
fn keyring_set(key: &str, value: &str) -> Result<()> {
    entry(key)?.set_password(value).map_err(|e| {
        Error::other(crate::trf!("хранилище паролей: {e}", "credential store: {e}", "parollar ombori: {e}"))
    })
}

#[cfg(windows)]
fn keyring_delete(key: &str) -> Result<()> {
    match entry(key)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(Error::other(crate::trf!(
            "хранилище паролей: {e}",
            "credential store: {e}",
            "parollar ombori: {e}"
        ))),
    }
}

fn file_path() -> std::path::PathBuf {
    crate::paths::data_dir().join("secrets.json")
}

fn file_load() -> Result<BTreeMap<String, String>> {
    match std::fs::read_to_string(file_path()) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| Error::other(format!("secrets.json: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e.into()),
    }
}

fn file_save(m: &BTreeMap<String, String>) -> Result<()> {
    let path = file_path();
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(m).map_err(Error::other)?;
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f =
            std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(body.as_bytes())?;
    }
    #[cfg(not(unix))]
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_roundtrip() {
        let dir = std::env::temp_dir().join(format!("navo-secrets-{}", std::process::id()));
        // SAFETY: tests in this crate don't read NAVO_HOME concurrently with other env mutation.
        unsafe { std::env::set_var("NAVO_HOME", &dir) };
        super::set("k", "v1").unwrap();
        assert_eq!(super::get("k").unwrap().as_deref(), Some("v1"));
        super::delete("k").unwrap();
        assert_eq!(super::get("k").unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
