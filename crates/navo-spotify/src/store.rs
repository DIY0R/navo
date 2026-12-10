//! Persistence of tokens and the Soloist key (navo secret store), with an
//! in-memory variant for tests.

use navo_core::Result;
use std::collections::HashMap;
use std::sync::Mutex;

pub const REFRESH_TOKEN: &str = "spotify.refresh_token";
pub const ACCESS_TOKEN: &str = "spotify.access_token";
pub const EXPIRES_AT: &str = "spotify.expires_at";
pub const SOLOIST_KEY: &str = "spotify.soloist_key";

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
}

/// `navo_core::secrets` (Credential Manager on Windows, 0600 file elsewhere).
pub struct SystemStore;

impl SecretStore for SystemStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        navo_core::secrets::get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<()> {
        navo_core::secrets::set(key, value)
    }
    fn delete(&self, key: &str) -> Result<()> {
        navo_core::secrets::delete(key)
    }
}

#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl MemoryStore {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.map().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.map().insert(key.to_string(), value.to_string());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.map().remove(key);
        Ok(())
    }
}
