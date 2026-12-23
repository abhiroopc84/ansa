//! Vault-sealed AI configuration, credentials and chat history.
//!
//! Layout under `<data_dir>/ai/` (created lazily; never written while AI is
//! disabled):
//!
//! * `config.sealed.json` — sealed `AiConfig`
//! * `chats/<id>.sealed.json` — sealed `Chat`, one file per conversation
//!
//! API keys, search keys and MCP credentials are stored as vault secrets under
//! `ansa-ai-*` aliases. Secrets are bound to the base URL they were entered
//! for; changing the base URL invalidates the stored key until it is re-entered.
//! None of this lives in `ansa.sqlite`, so database backups exclude it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ansa_vault::{SealedPayload, Vault};
use serde::{Deserialize, Serialize};

use crate::chat::{Chat, is_expired};
use crate::config::{
    AiConfig, McpServerConfig, ProviderConfig, SearchConfig, base_url_fingerprint, is_slug,
    validate_config,
};
use crate::error::{AiError, AiResult};

/// Directory (under the data directory) holding AI state.
pub const AI_DIR: &str = "ai";
/// Sealed configuration file.
pub const CONFIG_FILE: &str = "config.sealed.json";
/// Subdirectory holding sealed chat files.
pub const CHATS_DIR: &str = "chats";
/// Prefix for API key secret aliases.
pub const PROVIDER_KEY_PREFIX: &str = "ansa-ai-key-";
/// Alias for the web-search API key.
pub const SEARCH_KEY_ALIAS: &str = "ansa-ai-search";
/// Prefix for MCP credential aliases.
pub const MCP_SECRET_PREFIX: &str = "ansa-ai-mcp-";

const CONFIG_CONTEXT: &str = "ai-config";

/// Status of a provider's stored API key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    /// No key stored.
    Missing,
    /// Key present and bound to the provider's current base URL.
    Bound,
    /// Key present but entered for a different base URL.
    BaseUrlMismatch,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SecretRecord {
    /// Base URL fingerprint this secret is bound to (`None` = unbound).
    fingerprint: Option<String>,
    value: String,
}

/// Handle to vault-sealed AI state.
pub struct AiStore {
    data_dir: PathBuf,
    vault: Vault,
}

impl AiStore {
    /// Open the vault under `<data_dir>/vault` and return a store handle.
    pub fn open(data_dir: impl AsRef<Path>) -> AiResult<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        let vault_dir = data_dir.join("vault");
        let vault = Vault::open_existing(&vault_dir, false).or_else(|_| Vault::open(&vault_dir))?;
        Ok(Self { data_dir, vault })
    }

    /// Memory-only vault, for tests and disposable sessions.
    pub fn open_memory(data_dir: impl AsRef<Path>) -> AiResult<Self> {
        let vault = Vault::memory_only()?;
        Ok(Self {
            data_dir: data_dir.as_ref().to_path_buf(),
            vault,
        })
    }

    /// Build a store around an existing vault handle.
    pub fn with_vault(data_dir: impl AsRef<Path>, vault: Vault) -> Self {
        Self {
            data_dir: data_dir.as_ref().to_path_buf(),
            vault,
        }
    }

    /// Root directory for AI state.
    pub fn ai_dir(&self) -> PathBuf {
        self.data_dir.join(AI_DIR)
    }

    fn config_path(&self) -> PathBuf {
        self.ai_dir().join(CONFIG_FILE)
    }

    fn chats_dir(&self) -> PathBuf {
        self.ai_dir().join(CHATS_DIR)
    }

    fn chat_path(&self, id: &str) -> AiResult<PathBuf> {
        if !is_slug(id, 64) {
            return Err(AiError::InvalidConfig(format!("invalid chat id {id:?}")));
        }
        Ok(self.chats_dir().join(format!("{id}.sealed.json")))
    }

    /// Whether any AI state directory exists on disk.
    pub fn state_exists(&self) -> bool {
        self.ai_dir().exists()
    }

    /// Whether a chat history directory exists on disk.
    pub fn chat_history_exists(&self) -> bool {
        self.chats_dir().exists()
    }

    /// Load the sealed configuration. Returns defaults when no file exists;
    /// does not create the directory or file.
    pub fn load_config(&self) -> AiResult<AiConfig> {
        let path = self.config_path();
        if !path.exists() {
            return Ok(AiConfig::default());
        }
        let payload = read_sealed_payload(&path)?;
        let bytes = self.vault.open_payload(&payload, CONFIG_CONTEXT)?;
        let config: AiConfig = serde_json::from_slice(&bytes).map_err(|error| {
            AiError::InvalidConfig(format!("stored AI configuration is corrupt: {error}"))
        })?;
        validate_config(&config)?;
        Ok(config)
    }

    /// Validate and seal the configuration to disk.
    pub fn save_config(&self, config: &AiConfig) -> AiResult<()> {
        validate_config(config)?;
        let directory = self.ai_dir();
        fs::create_dir_all(&directory)?;
        let bytes = serde_json::to_vec(config)?;
        let payload = self.vault.seal(&bytes, CONFIG_CONTEXT)?;
        write_sealed_payload(&directory, &self.config_path(), &payload)
    }

    /// Store a provider API key bound to the provider's current base URL.
    ///
    /// Updates `provider.key_base_url_fingerprint`; the caller saves the config.
    pub fn set_provider_key(
        &self,
        config: &mut AiConfig,
        provider_id: &str,
        key: &str,
    ) -> AiResult<String> {
        let provider = config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
            .ok_or_else(|| AiError::NotFound(format!("provider {provider_id:?}")))?;
        if key.trim().is_empty() {
            return Err(AiError::InvalidConfig(
                "API key must not be empty".to_owned(),
            ));
        }
        let fingerprint = base_url_fingerprint(&provider.base_url)?;
        let record = SecretRecord {
            fingerprint: Some(fingerprint.clone()),
            value: key.to_owned(),
        };
        let encoded = serde_json::to_vec(&record)?;
        self.vault
            .put_secret(&provider_secret_alias(&provider.id)?, &encoded)?;
        provider.key_base_url_fingerprint = Some(fingerprint.clone());
        Ok(fingerprint)
    }

    /// Delete a provider API key and clear its fingerprint.
    pub fn remove_provider_key(&self, config: &mut AiConfig, provider_id: &str) -> AiResult<()> {
        let provider = config
            .providers
            .iter_mut()
            .find(|provider| provider.id == provider_id)
            .ok_or_else(|| AiError::NotFound(format!("provider {provider_id:?}")))?;
        let alias = provider_secret_alias(&provider.id)?;
        match self.vault.delete_secret(&alias) {
            Ok(_) => {}
            Err(ansa_vault::VaultError::SecretNotFound) => {}
            Err(error) => return Err(error.into()),
        }
        provider.key_base_url_fingerprint = None;
        Ok(())
    }

    /// Check whether a provider key exists and matches the provider's base URL.
    pub fn provider_key_status(&self, provider: &ProviderConfig) -> KeyStatus {
        let Ok(alias) = provider_secret_alias(&provider.id) else {
            return KeyStatus::Missing;
        };
        let Ok(bytes) = self.vault.get_secret(&alias) else {
            return KeyStatus::Missing;
        };
        let Ok(record) = serde_json::from_slice::<SecretRecord>(&bytes) else {
            return KeyStatus::BaseUrlMismatch;
        };
        let Ok(current) = base_url_fingerprint(&provider.base_url) else {
            return KeyStatus::BaseUrlMismatch;
        };
        if record.fingerprint.as_deref() == Some(current.as_str()) {
            KeyStatus::Bound
        } else {
            KeyStatus::BaseUrlMismatch
        }
    }

    /// Retrieve the provider API key if present and bound to the current URL.
    pub fn provider_key(&self, provider: &ProviderConfig) -> AiResult<Option<String>> {
        match self.provider_key_status(provider) {
            KeyStatus::Missing => Ok(None),
            KeyStatus::BaseUrlMismatch => Err(AiError::InvalidConfig(format!(
                "the API key for {:?} is bound to a different base URL; re-enter it",
                provider.id
            ))),
            KeyStatus::Bound => {
                let alias = provider_secret_alias(&provider.id)?;
                let bytes = self.vault.get_secret(&alias)?;
                let record: SecretRecord = serde_json::from_slice(&bytes)?;
                Ok(Some(record.value))
            }
        }
    }

    /// Store the web-search API key bound to the configured endpoint.
    pub fn set_search_key(&self, config: &mut AiConfig, key: &str) -> AiResult<String> {
        if key.trim().is_empty() {
            return Err(AiError::InvalidConfig(
                "search key must not be empty".to_owned(),
            ));
        }
        let fingerprint = base_url_fingerprint(&config.search.endpoint)?;
        let record = SecretRecord {
            fingerprint: Some(fingerprint.clone()),
            value: key.to_owned(),
        };
        self.vault
            .put_secret(SEARCH_KEY_ALIAS, &serde_json::to_vec(&record)?)?;
        config.search.key_base_url_fingerprint = Some(fingerprint.clone());
        Ok(fingerprint)
    }

    /// Remove the web-search API key.
    pub fn remove_search_key(&self, config: &mut AiConfig) -> AiResult<()> {
        match self.vault.delete_secret(SEARCH_KEY_ALIAS) {
            Ok(_) | Err(ansa_vault::VaultError::SecretNotFound) => {}
            Err(error) => return Err(error.into()),
        }
        config.search.key_base_url_fingerprint = None;
        Ok(())
    }

    /// Status of the web-search key.
    pub fn search_key_status(&self, search: &SearchConfig) -> KeyStatus {
        let Ok(bytes) = self.vault.get_secret(SEARCH_KEY_ALIAS) else {
            return KeyStatus::Missing;
        };
        let Ok(record) = serde_json::from_slice::<SecretRecord>(&bytes) else {
            return KeyStatus::BaseUrlMismatch;
        };
        match (
            record.fingerprint.as_deref(),
            base_url_fingerprint(&search.endpoint).ok(),
        ) {
            (Some(stored), Some(current)) if stored == current => KeyStatus::Bound,
            _ => KeyStatus::BaseUrlMismatch,
        }
    }

    /// Retrieve the bound web-search key.
    pub fn search_key(&self, search: &SearchConfig) -> AiResult<Option<String>> {
        match self.search_key_status(search) {
            KeyStatus::Missing => Ok(None),
            KeyStatus::BaseUrlMismatch => Err(AiError::InvalidConfig(
                "the search API key is bound to a different endpoint; re-enter it".to_owned(),
            )),
            KeyStatus::Bound => {
                let bytes = self.vault.get_secret(SEARCH_KEY_ALIAS)?;
                let record: SecretRecord = serde_json::from_slice(&bytes)?;
                Ok(Some(record.value))
            }
        }
    }

    /// Alias used for an MCP server credential.
    pub fn mcp_secret_alias(server: &McpServerConfig) -> String {
        format!("{MCP_SECRET_PREFIX}{}", server.id)
    }

    /// Store a plain credential for an MCP server (or OAuth token JSON).
    pub fn set_mcp_secret(&self, server: &McpServerConfig, value: &str) -> AiResult<()> {
        if value.trim().is_empty() {
            return Err(AiError::InvalidConfig(
                "MCP credential must not be empty".to_owned(),
            ));
        }
        let fingerprint = match &server.transport {
            crate::config::McpTransport::Http { url } => base_url_fingerprint(url).ok(),
            _ => None,
        };
        let record = SecretRecord {
            fingerprint,
            value: value.to_owned(),
        };
        self.vault.put_secret(
            &Self::mcp_secret_alias(server),
            &serde_json::to_vec(&record)?,
        )?;
        Ok(())
    }

    /// Retrieve an MCP credential bound to the server's current URL.
    pub fn mcp_secret(&self, server: &McpServerConfig) -> AiResult<Option<String>> {
        let alias = Self::mcp_secret_alias(server);
        let bytes = match self.vault.get_secret(&alias) {
            Ok(bytes) => bytes,
            Err(ansa_vault::VaultError::SecretNotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let record: SecretRecord = serde_json::from_slice(&bytes)?;
        if let crate::config::McpTransport::Http { url } = &server.transport
            && let (Some(stored), Ok(current)) =
                (record.fingerprint.as_deref(), base_url_fingerprint(url))
            && stored != current
        {
            return Err(AiError::InvalidConfig(format!(
                "the credential for MCP server {:?} is bound to a different URL; re-enter it",
                server.id
            )));
        }
        Ok(Some(record.value))
    }

    /// Delete an MCP credential.
    pub fn remove_mcp_secret(&self, server: &McpServerConfig) -> AiResult<()> {
        match self.vault.delete_secret(&Self::mcp_secret_alias(server)) {
            Ok(_) | Err(ansa_vault::VaultError::SecretNotFound) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Save one chat. Empty chats are never written; AI must be enabled.
    ///
    /// Returns `true` when a file was written.
    pub fn save_chat(&self, config: &AiConfig, chat: &Chat) -> AiResult<bool> {
        if !config.enabled {
            return Err(AiError::Disabled);
        }
        let path = self.chat_path(&chat.id)?;
        if chat.is_empty() {
            if path.exists() {
                let _ = fs::remove_file(&path);
            }
            return Ok(false);
        }
        let mut stored = chat.clone();
        stored.refresh_title();
        let directory = self.chats_dir();
        fs::create_dir_all(&directory)?;
        let context = format!("ai-chat:{}", stored.id);
        let bytes = serde_json::to_vec(&stored)?;
        let payload = self.vault.seal(&bytes, &context)?;
        write_sealed_payload(&directory, &path, &payload)?;
        Ok(true)
    }

    /// Load one chat by id (without applying retention).
    pub fn load_chat(&self, config: &AiConfig, id: &str) -> AiResult<Option<Chat>> {
        if !config.enabled {
            return Ok(None);
        }
        let path = self.chat_path(id)?;
        if !path.exists() {
            return Ok(None);
        }
        let payload = read_sealed_payload(&path)?;
        let context = format!("ai-chat:{id}");
        let bytes = self.vault.open_payload(&payload, &context)?;
        let chat: Chat = serde_json::from_slice(&bytes)?;
        if chat.id != id {
            return Err(AiError::InvalidConfig(format!(
                "chat file {id:?} contains a different chat id"
            )));
        }
        Ok(Some(chat))
    }

    /// List chats, applying the configured retention preset and deleting
    /// expired unpinned chats. Returns an empty list while AI is disabled and
    /// never creates the history directory.
    pub fn list_chats(&self, config: &AiConfig) -> AiResult<Vec<Chat>> {
        if !config.enabled {
            return Ok(Vec::new());
        }
        let directory = self.chats_dir();
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let now = now_ms();
        let mut chats = Vec::new();
        let mut scanned = 0usize;
        for entry in fs::read_dir(&directory)? {
            scanned += 1;
            if scanned > 4096 {
                return Err(AiError::Limit("too many chat files".to_owned()));
            }
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let file_name = entry.file_name();
            let Some(file_name) = file_name.to_str() else {
                continue;
            };
            let Some(id) = file_name.strip_suffix(".sealed.json") else {
                continue;
            };
            if !is_slug(id, 64) {
                continue;
            }
            let Ok(Some(chat)) = self.load_chat(config, id) else {
                continue;
            };
            if is_expired(&chat, config.retention, now) {
                let _ = fs::remove_file(entry.path());
                continue;
            }
            chats.push(chat);
        }
        chats.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(chats)
    }

    /// Delete one chat file.
    pub fn delete_chat(&self, id: &str) -> AiResult<bool> {
        let path = self.chat_path(id)?;
        if !path.exists() {
            return Ok(false);
        }
        fs::remove_file(path)?;
        Ok(true)
    }

    /// Delete every chat file.
    pub fn clear_chats(&self) -> AiResult<u64> {
        let directory = self.chats_dir();
        if !directory.exists() {
            return Ok(0);
        }
        let mut removed = 0;
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.ends_with(".sealed.json"))
                && fs::remove_file(entry.path()).is_ok()
            {
                removed += 1;
            }
        }
        Ok(removed)
    }
}

fn provider_secret_alias(provider_id: &str) -> AiResult<String> {
    if !is_slug(provider_id, 48) {
        return Err(AiError::InvalidConfig(format!(
            "invalid provider id {provider_id:?}"
        )));
    }
    Ok(format!("{PROVIDER_KEY_PREFIX}{provider_id}"))
}

fn read_sealed_payload(path: &Path) -> AiResult<SealedPayload> {
    let bytes = fs::read(path)?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(AiError::Limit(
            "sealed payload file is too large".to_owned(),
        ));
    }
    serde_json::from_slice(&bytes).map_err(|error| {
        AiError::InvalidConfig(format!(
            "sealed file {} is corrupt: {error}",
            path.display()
        ))
    })
}

fn write_sealed_payload(directory: &Path, target: &Path, payload: &SealedPayload) -> AiResult<()> {
    let encoded = serde_json::to_vec(payload)?;
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AiError::InvalidConfig("target path has no file name".to_owned()))?;
    let temp = directory.join(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| -> AiResult<()> {
        fs::write(&temp, &encoded)?;
        fs::rename(&temp, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Current wall-clock time in milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Generate a unique, slug-safe chat id.
pub fn new_chat_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("c{:x}{:x}{:x}", now_ms(), nanos & 0xffff_ffff, count)
}

/// Create an MCP server config with defaults, useful for tests and UI.
pub fn new_mcp_server(
    id: &str,
    handle: &str,
    transport: crate::config::McpTransport,
) -> McpServerConfig {
    McpServerConfig {
        id: id.to_owned(),
        handle: handle.to_owned(),
        name: handle.to_owned(),
        enabled: true,
        transport,
        auth: crate::config::McpAuthConfig::None,
        timeout_secs: 30,
        start_timeout_secs: 30,
    }
}

/// Empty per-chat tool selection map.
pub fn empty_tool_selection() -> BTreeMap<String, Vec<String>> {
    BTreeMap::new()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::chat::Message;
    use crate::config::{ModelRef, RetentionPreset};

    fn store() -> (tempfile::TempDir, AiStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AiStore::open_memory(dir.path()).unwrap();
        (dir, store)
    }

    #[test]
    fn default_config_is_off_and_creates_no_files() {
        let (dir, store) = store();
        let config = store.load_config().unwrap();
        assert!(!config.enabled);
        assert!(!store.state_exists());
        assert!(!store.chat_history_exists());
        assert!(store.list_chats(&config).unwrap().is_empty());
        assert!(!store.save_chat(&config, &Chat::new("c1", 1)).is_ok());
        assert!(!store.chat_history_exists());
        let _ = dir;
    }

    #[test]
    fn config_round_trips_sealed() {
        let (dir, store) = store();
        let mut config = AiConfig::default();
        config.enabled = true;
        config.providers[0].enabled = true;
        config.default_model = Some(ModelRef::new("openai", "gpt-4.1"));
        config.custom_instructions = "Answer briefly.".to_owned();
        store.save_config(&config).unwrap();
        let raw = fs::read_to_string(dir.path().join("ai/config.sealed.json")).unwrap();
        assert!(!raw.contains("Answer briefly."));
        assert!(!raw.contains("gpt-4.1"));
        let loaded = store.load_config().unwrap();
        assert_eq!(loaded, config);
    }

    #[test]
    fn provider_key_is_bound_to_base_url() {
        let (dir, store) = store();
        let mut config = AiConfig::default();
        config.enabled = true;
        config.providers[0].enabled = true;
        let id = config.providers[0].id.clone();
        store
            .set_provider_key(&mut config, &id, "sk-test-secret")
            .unwrap();
        assert_eq!(
            store.provider_key_status(&config.providers[0]),
            KeyStatus::Bound
        );
        assert_eq!(
            store.provider_key(&config.providers[0]).unwrap().as_deref(),
            Some("sk-test-secret")
        );
        // Key lives in the vault, not the config file.
        store.save_config(&config).unwrap();
        let raw = fs::read_to_string(dir.path().join("ai/config.sealed.json")).unwrap();
        assert!(!raw.contains("sk-test-secret"));
        // Changing the base URL invalidates the key until re-entered.
        config.providers[0].base_url = "https://proxy.example.com/v1".to_owned();
        assert_eq!(
            store.provider_key_status(&config.providers[0]),
            KeyStatus::BaseUrlMismatch
        );
        assert!(store.provider_key(&config.providers[0]).is_err());
        store.remove_provider_key(&mut config, &id).unwrap();
        assert_eq!(
            store.provider_key_status(&config.providers[0]),
            KeyStatus::Missing
        );
    }

    #[test]
    fn chats_are_saved_sealed_listed_and_retained() {
        let (_dir, store) = store();
        let mut config = AiConfig::default();
        config.enabled = true;
        let now = now_ms();
        let mut chat = Chat::new("chat1", now);
        chat.messages.push(Message::user("u", "hello", now));
        assert!(store.save_chat(&config, &chat).unwrap());
        assert!(store.chat_history_exists());
        let raw = fs::read_to_string(store.chat_path("chat1").unwrap()).unwrap();
        assert!(!raw.contains("hello"));
        let chats = store.list_chats(&config).unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].messages[0].content, "hello");
        // Empty chats are not saved.
        assert!(!store.save_chat(&config, &Chat::new("empty", now)).unwrap());
        // Retention: old unpinned chat is pruned, pinned survives.
        let mut old = Chat::new("old", 1);
        old.messages.push(Message::user("u", "old", 1));
        old.updated_at = 1;
        let mut pinned = Chat::new("pinned", 1);
        pinned.messages.push(Message::user("u", "pinned", 1));
        pinned.updated_at = 1;
        pinned.pinned = true;
        // Bypass retention on save by writing directly then listing.
        let _ = old;
        let _ = pinned;
        config.retention = RetentionPreset::Forever;
        store.save_chat(&config, &old).unwrap();
        store.save_chat(&config, &pinned).unwrap();
        config.retention = RetentionPreset::ThirtyDays;
        let listed = store.list_chats(&config).unwrap();
        let ids: Vec<&str> = listed.iter().map(|chat| chat.id.as_str()).collect();
        assert!(ids.contains(&"pinned"));
        assert!(!ids.contains(&"old"));
        assert!(store.delete_chat("chat1").unwrap());
        assert!(!store.delete_chat("chat1").unwrap());
    }

    #[test]
    fn disabled_config_hides_chats_without_touching_disk() {
        let (_dir, store) = store();
        let mut config = AiConfig::default();
        config.enabled = true;
        let now = now_ms();
        let mut chat = Chat::new("c", now);
        chat.messages.push(Message::user("u", "hi", now));
        store.save_chat(&config, &chat).unwrap();
        config.enabled = false;
        assert!(store.list_chats(&config).unwrap().is_empty());
        assert!(store.load_chat(&config, "c").unwrap().is_none());
        assert!(store.chat_history_exists());
    }

    #[test]
    fn mcp_secret_round_trip_and_binding() {
        let (_dir, store) = store();
        let mut server = new_mcp_server(
            "srv",
            "srv",
            crate::config::McpTransport::Http {
                url: "https://mcp.example.com/rpc".to_owned(),
            },
        );
        store.set_mcp_secret(&server, "Bearer abc").unwrap();
        assert_eq!(
            store.mcp_secret(&server).unwrap().as_deref(),
            Some("Bearer abc")
        );
        server.transport = crate::config::McpTransport::Http {
            url: "https://other.example.com/rpc".to_owned(),
        };
        assert!(store.mcp_secret(&server).is_err());
        store.remove_mcp_secret(&server).unwrap();
        assert!(store.mcp_secret(&server).unwrap().is_none());
    }
}
