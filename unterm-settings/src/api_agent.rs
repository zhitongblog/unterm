//! Built-in API Agent configuration (OpenAI-compatible & Anthropic-compatible).
//!
//! Stores non-secret settings (`protocol`, `preset`, `base_url`, `model`) in
//! `<state_dir>/api_agent.json` and the API key in the system credential store.
//! Earlier versions kept the key in a plain file, `<state_dir>/api_agent.secret`;
//! it is moved into the store the first time it is read. Secret values are
//! NEVER returned by GET endpoints.

use crate::server::Response;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use unterm_profile::{SecretKey, SecretStore};

const SECRET_PROFILE: &str = "api-agent";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiAgentConfig {
    /// `"openai"` (Chat Completions) or `"anthropic"` (Messages API).
    #[serde(default = "default_protocol")]
    pub protocol: String,
    /// Preset id (`deepseek`, `qwen`, `kimi`, `glm`, `minimax`, `doubao`,
    /// `siliconflow`, `openai`, `anthropic`, `openrouter`, `ollama`, `custom`).
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_model")]
    pub model: String,
}

fn default_protocol() -> String {
    "openai".to_string()
}
fn default_preset() -> String {
    "deepseek".to_string()
}
fn default_base_url() -> String {
    "https://api.deepseek.com/v1".to_string()
}
fn default_model() -> String {
    "deepseek-chat".to_string()
}

impl Default for ApiAgentConfig {
    fn default() -> Self {
        Self {
            protocol: default_protocol(),
            preset: default_preset(),
            base_url: default_base_url(),
            model: default_model(),
        }
    }
}

fn config_path() -> PathBuf {
    unterm_protocol::state_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("api_agent.json")
}

/// Where earlier versions kept the key, in the clear.
fn legacy_secret_path() -> PathBuf {
    unterm_protocol::state_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("api_agent.secret")
}

/// The credential store is one per user, state directories are not: naming the
/// entry after the directory keeps an isolated or second install from reading
/// or clearing another's key.
fn secret_key() -> SecretKey {
    let dir = unterm_protocol::state_dir().unwrap_or_else(|| PathBuf::from("."));
    let digest = hex::encode(Sha256::digest(dir.to_string_lossy().as_bytes()));
    SecretKey::new(SECRET_PROFILE, format!("key-{}", &digest[..16]))
}

pub fn load_config() -> ApiAgentConfig {
    let path = config_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<ApiAgentConfig>(&raw).ok())
        .unwrap_or_default()
}

pub fn load_api_key() -> Option<String> {
    if let Ok(env_key) = std::env::var("UNTERM_API_AGENT_KEY") {
        let trimmed = env_key.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let store = unterm_profile::default_store().ok();
    load_key_from(store.as_deref(), &secret_key(), &legacy_secret_path())
}

/// A plain file left by an earlier version is moved into the store, and
/// deleted only once the store gives the same key back. Without a working
/// store the file keeps being read, so an upgrade never loses the key.
fn load_key_from(store: Option<&dyn SecretStore>, key: &SecretKey, legacy: &Path) -> Option<String> {
    let stored = store.and_then(|s| s.get(key).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if stored.is_some() {
        // Saving a key removes the file; one still here is a leftover.
        let _ = std::fs::remove_file(legacy);
        return stored;
    }
    let old = std::fs::read_to_string(legacy).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
    if let Some(store) = store {
        match save_key_to(store, key, legacy, &old) {
            Ok(()) => log::info!("moved the API agent key into the system credential store"),
            Err(e) => log::warn!("the API agent key stays in its old file: {e}"),
        }
    }
    Some(old)
}

fn is_local_http_url(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1"
}

/// Local providers like Ollama do not require an API key.
fn key_optional(cfg: &ApiAgentConfig) -> bool {
    cfg.preset == "ollama" || is_local_http_url(&cfg.base_url)
}

pub fn is_configured() -> bool {
    let cfg = load_config();
    !cfg.base_url.trim().is_empty()
        && !cfg.model.trim().is_empty()
        && (key_optional(&cfg) || load_api_key().is_some())
}

fn save_config(cfg: &ApiAgentConfig) -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(cfg).unwrap_or_else(|_| "{}".to_string());
    std::fs::write(path, body)
}

/// Keep the key in the system credential store; an empty one clears it. There
/// is no falling back to a file: a key that cannot be kept safely is not kept.
fn save_api_key(key: &str) -> Result<(), String> {
    let store = unterm_profile::default_store().map_err(|e| e.to_string())?;
    save_key_to(store.as_ref(), &secret_key(), &legacy_secret_path(), key)
}

fn save_key_to(store: &dyn SecretStore, key: &SecretKey, legacy: &Path, value: &str) -> Result<(), String> {
    let value = value.trim();
    if value.is_empty() {
        store.delete(key).map_err(|e| e.to_string())?;
    } else {
        store.set(key, value).map_err(|e| e.to_string())?;
        if store.get(key).map_err(|e| e.to_string())? != value {
            return Err("the system credential store did not keep the key".to_string());
        }
    }
    match std::fs::remove_file(legacy) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("could not delete the old key file {}: {e}", legacy.display()))
        }
        _ => Ok(()),
    }
}

fn public_json(cfg: &ApiAgentConfig) -> Value {
    let key_set = load_api_key().is_some();
    json!({
        "protocol": cfg.protocol,
        "preset": cfg.preset,
        "base_url": cfg.base_url,
        "model": cfg.model,
        "api_key_set": key_set,
        "configured": !cfg.base_url.trim().is_empty()
            && !cfg.model.trim().is_empty()
            && (key_optional(cfg) || key_set),
    })
}

/// GET /api/console/api-agent
pub(crate) fn api_get() -> Response {
    Response::ok_json(public_json(&load_config()))
}

/// POST /api/console/api-agent
pub(crate) fn api_set(body: &[u8]) -> Response {
    let raw: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let mut cfg = load_config();
    if let Some(v) = raw.get("protocol").and_then(Value::as_str) {
        if matches!(v, "openai" | "anthropic") {
            cfg.protocol = v.to_string();
        }
    }
    if let Some(v) = raw.get("preset").and_then(Value::as_str) {
        cfg.preset = v.trim().to_string();
    }
    if let Some(v) = raw.get("base_url").and_then(Value::as_str) {
        cfg.base_url = v.trim().trim_end_matches('/').to_string();
    }
    if let Some(v) = raw.get("model").and_then(Value::as_str) {
        cfg.model = v.trim().to_string();
    }
    if let Err(e) = save_config(&cfg) {
        return Response::err(500, "Internal Server Error", &format!("failed to save api_agent.json: {e}"));
    }
    if raw.get("clear_key").and_then(Value::as_bool) == Some(true) {
        if let Err(e) = save_api_key("") {
            return Response::err(500, "Internal Server Error", &format!("failed to clear API key: {e}"));
        }
    } else if let Some(key) = raw.get("api_key").and_then(Value::as_str) {
        if !key.trim().is_empty() {
            if let Err(e) = save_api_key(key) {
                return Response::err(500, "Internal Server Error", &format!("failed to save API key: {e}"));
            }
        }
    }
    Response::ok_json(public_json(&cfg))
}

/// POST /api/console/api-agent/test — verify connectivity & credentials.
pub(crate) fn api_test(body: &[u8]) -> Response {
    let raw: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let mut cfg = load_config();
    if let Some(v) = raw.get("protocol").and_then(Value::as_str) {
        if matches!(v, "openai" | "anthropic") {
            cfg.protocol = v.to_string();
        }
    }
    if let Some(v) = raw.get("base_url").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        cfg.base_url = v.trim().trim_end_matches('/').to_string();
    }
    if let Some(v) = raw.get("model").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
        cfg.model = v.trim().to_string();
    }
    let key = raw
        .get("api_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(load_api_key);

    if cfg.base_url.trim().is_empty() || cfg.model.trim().is_empty() {
        return Response::err(400, "Bad Request", "base_url and model are required");
    }
    if !key_optional(&cfg) && key.is_none() {
        return Response::err(400, "Bad Request", "API key is required");
    }

    let started = Instant::now();
    match probe_endpoint(&cfg, key.as_deref()) {
        Ok(reply) => Response::ok_json(json!({
            "ok": true,
            "latency_ms": started.elapsed().as_millis() as u64,
            "reply": reply,
        })),
        Err(err) => Response::err(400, "Bad Request", &err),
    }
}

fn probe_endpoint(cfg: &ApiAgentConfig, api_key: Option<&str>) -> Result<String, String> {
    let base = cfg.base_url.trim_end_matches('/');
    let (url, payload) = if cfg.protocol == "anthropic" {
        let u = if base.ends_with("/messages") {
            base.to_string()
        } else if base.ends_with("/v1") {
            format!("{base}/messages")
        } else {
            format!("{base}/v1/messages")
        };
        let body = json!({
            "model": cfg.model,
            "max_tokens": 16,
            "messages": [{"role": "user", "content": "Reply with OK"}]
        });
        (u, body)
    } else {
        let u = if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        };
        let body = json!({
            "model": cfg.model,
            "max_tokens": 16,
            "messages": [{"role": "user", "content": "Reply with OK"}]
        });
        (u, body)
    };

    // reqwest, as everywhere in the workspace since `http_req` was dropped.
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|e| format!("request failed: {e}"))?;
    let mut req = client
        .post(&url)
        .header("Content-Type", "application/json")
        .body(payload.to_string());
    if cfg.protocol == "anthropic" {
        req = req.header("anthropic-version", "2023-06-01");
        if let Some(k) = api_key {
            req = req.header("x-api-key", k);
        }
    } else if let Some(k) = api_key {
        req = req.header("Authorization", format!("Bearer {k}"));
    }

    let resp = req.send().map_err(|e| format!("request failed: {e}"))?;
    let status = resp.status().as_u16();
    let out = resp.bytes().map_err(|e| format!("request failed: {e}"))?;
    let text = String::from_utf8_lossy(&out).to_string();
    if status >= 400 {
        let snippet: String = text.chars().take(240).collect();
        return Err(format!("HTTP {status}: {snippet}"));
    }
    let val: Value = serde_json::from_slice(&out).unwrap_or(Value::Null);
    let reply = if cfg.protocol == "anthropic" {
        val.pointer("/content/0/text").and_then(Value::as_str).unwrap_or("OK").to_string()
    } else {
        val.pointer("/choices/0/message/content").and_then(Value::as_str).unwrap_or("OK").to_string()
    };
    Ok(reply.trim().chars().take(80).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeStore {
        keys: Mutex<HashMap<String, String>>,
        broken: bool,
    }

    impl SecretStore for FakeStore {
        fn get(&self, key: &SecretKey) -> anyhow::Result<String> {
            self.keys.lock().unwrap().get(&key.to_url()).cloned().ok_or_else(|| anyhow::anyhow!("not found"))
        }
        fn set(&self, key: &SecretKey, value: &str) -> anyhow::Result<()> {
            anyhow::ensure!(!self.broken, "no vault");
            self.keys.lock().unwrap().insert(key.to_url(), value.to_string());
            Ok(())
        }
        fn delete(&self, key: &SecretKey) -> anyhow::Result<()> {
            anyhow::ensure!(!self.broken, "no vault");
            self.keys.lock().unwrap().remove(&key.to_url());
            Ok(())
        }
        fn list_for_profile(&self, _: &str) -> anyhow::Result<Vec<SecretKey>> {
            Ok(Vec::new())
        }
    }

    fn setup() -> (tempfile::TempDir, PathBuf, SecretKey) {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join("api_agent.secret");
        (dir, legacy, SecretKey::new(SECRET_PROFILE, "test"))
    }

    #[test]
    fn a_key_in_the_old_file_moves_into_the_store() {
        let (_dir, legacy, key) = setup();
        let store = FakeStore::default();
        std::fs::write(&legacy, "sk-old\n").unwrap();
        assert_eq!(load_key_from(Some(&store), &key, &legacy).as_deref(), Some("sk-old"));
        assert!(!legacy.exists(), "the plain file must be gone");
        assert_eq!(load_key_from(Some(&store), &key, &legacy).as_deref(), Some("sk-old"));
    }

    #[test]
    fn without_a_working_store_the_old_key_still_works_and_new_ones_are_refused() {
        let (_dir, legacy, key) = setup();
        let store = FakeStore { broken: true, ..Default::default() };
        std::fs::write(&legacy, "sk-old").unwrap();
        assert_eq!(load_key_from(Some(&store), &key, &legacy).as_deref(), Some("sk-old"));
        assert_eq!(load_key_from(None, &key, &legacy).as_deref(), Some("sk-old"));
        assert!(save_key_to(&store, &key, &legacy, "sk-new").is_err());
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), "sk-old");
    }

    #[test]
    fn saving_and_clearing_leave_no_plain_file() {
        let (_dir, legacy, key) = setup();
        let store = FakeStore::default();
        std::fs::write(&legacy, "sk-old").unwrap();
        save_key_to(&store, &key, &legacy, " sk-new ").unwrap();
        assert!(!legacy.exists());
        assert_eq!(load_key_from(Some(&store), &key, &legacy).as_deref(), Some("sk-new"));

        std::fs::write(&legacy, "sk-old").unwrap();
        save_key_to(&store, &key, &legacy, "").unwrap();
        assert_eq!(load_key_from(Some(&store), &key, &legacy), None);
    }
}
