//! Connectors: the person's online services (GitHub, Linear, Notion...) as
//! tools for governed agents, with the key kept out of the agents' reach.
//!
//! A connector is an MCP server plus one secret (a token or API key) kept in
//! the system credential store. Agents never get the secret: they mount
//! `unterm-cli connector-stdio <id>` ([`run_stdio`]), which reads it here and
//! either
//!
//! - bridges stdio to the service's hosted MCP endpoint, adding the
//!   `Authorization` header on the way out ([`Kind::Remote`]), or
//! - starts the service's local MCP server with the secret in that server's
//!   own environment ([`Kind::Local`]).
//!
//! Either way the secret is in no agent's configuration, arguments or prompt.
//!
//! Each tool has a risk word (`read`, `send`, `pay`, `delete`, ...) read by
//! [`unterm_services::tool_risk`] from [`CONNECTOR_RISKS_FILE`]: reading
//! runs, anything that changes the service asks the person (standing rules
//! apply), paying and deleting always ask.
//!
//! The catalog is short on purpose: services whose hosted MCP takes a key,
//! or whose official local server does. Anything else is added as a custom
//! connector (a hosted MCP address, optionally with a key), whose tools all
//! ask until the person makes a standing rule.

use crate::server::Response;
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use unterm_services::tool_risk::CONNECTOR_RISKS_FILE;

const CONFIG_FILE: &str = "connectors/connectors.json";
const SECRET_PROFILE: &str = "connectors";
/// How long a connection test may take: a local server started through
/// `npx`/`uvx` may download its package the first time.
const CHECK_TIMEOUT: Duration = Duration::from_secs(120);
const PROTOCOL_VERSION: &str = "2025-06-18";

// ---- the catalog -------------------------------------------------------------

/// How the connector's MCP server is reached.
#[derive(Clone, Copy)]
pub enum Kind {
    /// A hosted MCP endpoint (streamable HTTP). Header values may use
    /// `{secret}` and `{<field>}`.
    Remote { url: &'static str, headers: &'static [(&'static str, &'static str)] },
    /// A local stdio server. Environment values may use `{secret}` and
    /// `{<field>}`.
    Local { command: &'static [&'static str], env: &'static [(&'static str, &'static str)] },
}

/// A non-secret value the person fills in (a site address, an email).
#[derive(Clone, Copy)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub placeholder: &'static str,
}

#[derive(Clone, Copy)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    /// What the secret is called on the service ("Personal access token").
    pub secret_label: &'static str,
    /// Where to make one.
    pub secret_url: &'static str,
    /// What to tick when making it.
    pub secret_help: &'static str,
    pub fields: &'static [Field],
    /// Risk words by tool-name pattern (`get_*`, `*_read`, or an exact name),
    /// first match wins.
    pub patterns: &'static [(&'static str, &'static str)],
    /// The word for a tool no pattern matches.
    pub default: &'static str,
    /// The program a local server needs, to say so when it is missing.
    pub needs: Option<&'static str>,
}

const READS: &[(&str, &str)] = &[
    ("delete_*", "delete"),
    ("get_*", "read"),
    ("list_*", "read"),
    ("search_*", "read"),
    ("*_read", "read"),
];

pub const CATALOG: &[Spec] = &[
    Spec {
        id: "github",
        name: "GitHub",
        about: "Repositories, issues, pull requests and Actions.",
        kind: Kind::Remote {
            url: "https://api.githubcopilot.com/mcp/",
            headers: &[
                ("Authorization", "Bearer {secret}"),
                // Fewer tools, fewer tokens on every request.
                ("X-MCP-Toolsets", "context,repos,issues,pull_requests,actions"),
            ],
        },
        secret_label: "Personal access token",
        secret_url: "https://github.com/settings/personal-access-tokens/new",
        secret_help: "A fine-grained token for the repositories you choose, with read and write access to contents, issues, pull requests and actions as you need.",
        fields: &[],
        patterns: &[
            ("delete_*", "delete"),
            ("get_*", "read"),
            ("list_*", "read"),
            ("search_*", "read"),
            ("download_*", "read"),
            ("*_read", "read"),
            ("actions_get", "read"),
            ("actions_list", "read"),
        ],
        default: "send",
        needs: None,
    },
    Spec {
        id: "linear",
        name: "Linear",
        about: "Issues, projects, cycles and comments.",
        kind: Kind::Remote { url: "https://mcp.linear.app/mcp", headers: &[("Authorization", "Bearer {secret}")] },
        secret_label: "API key",
        secret_url: "https://linear.app/settings/account/security",
        secret_help: "Settings › Account › Security & access › Personal API keys.",
        fields: &[],
        patterns: READS,
        default: "send",
        needs: None,
    },
    Spec {
        id: "stripe",
        name: "Stripe",
        about: "Customers, payments, subscriptions and invoices.",
        kind: Kind::Remote { url: "https://mcp.stripe.com", headers: &[("Authorization", "Bearer {secret}")] },
        secret_label: "Restricted API key",
        secret_url: "https://dashboard.stripe.com/apikeys",
        secret_help: "A restricted key (tagged for agents) with only what you want done. Try it with a test-mode key first.",
        fields: &[],
        patterns: &[
            ("delete_*", "delete"),
            ("get_*", "read"),
            ("list_*", "read"),
            ("retrieve_*", "read"),
            ("search_*", "read"),
            ("fetch_*", "read"),
        ],
        // Anything else may move money.
        default: "pay",
        needs: None,
    },
    Spec {
        id: "notion",
        name: "Notion",
        about: "Pages, databases and comments in the pages you share with it.",
        kind: Kind::Local {
            command: &["npx", "-y", "@notionhq/notion-mcp-server"],
            env: &[("NOTION_TOKEN", "{secret}")],
        },
        secret_label: "Internal integration secret",
        secret_url: "https://www.notion.so/profile/integrations",
        secret_help: "Make an internal integration, copy its secret, then share the pages it may use with it (••• › Connections).",
        fields: &[],
        patterns: &[
            ("API-delete-*", "delete"),
            ("API-get-*", "read"),
            ("API-retrieve-*", "read"),
            ("API-query-*", "read"),
            ("API-post-search", "read"),
            ("API-post-database-query", "read"),
        ],
        default: "send",
        needs: Some("npx"),
    },
    Spec {
        id: "atlassian",
        name: "Jira & Confluence",
        about: "Jira issues and Confluence pages on your Atlassian Cloud site.",
        kind: Kind::Local {
            command: &["uvx", "mcp-atlassian"],
            env: &[
                ("JIRA_URL", "{site}"),
                ("JIRA_USERNAME", "{email}"),
                ("JIRA_API_TOKEN", "{secret}"),
                ("CONFLUENCE_URL", "{site}/wiki"),
                ("CONFLUENCE_USERNAME", "{email}"),
                ("CONFLUENCE_API_TOKEN", "{secret}"),
            ],
        },
        secret_label: "API token",
        secret_url: "https://id.atlassian.com/manage-profile/security/api-tokens",
        secret_help: "Create an API token for the account below.",
        fields: &[
            Field { key: "site", label: "Site address", placeholder: "https://your-team.atlassian.net" },
            Field { key: "email", label: "Account email", placeholder: "you@example.com" },
        ],
        patterns: &[
            ("jira_delete_*", "delete"),
            ("confluence_delete_*", "delete"),
            ("jira_get_*", "read"),
            ("jira_search*", "read"),
            ("jira_batch_get_*", "read"),
            ("confluence_get_*", "read"),
            ("confluence_search*", "read"),
        ],
        default: "send",
        needs: Some("uvx"),
    },
];

pub fn spec(id: &str) -> Option<&'static Spec> {
    CATALOG.iter().find(|s| s.id == id)
}

/// The MCP server name agents see: `conn_<id>`, tools `mcp__conn_<id>__*`.
pub fn server_name(id: &str) -> String {
    let id: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("conn_{id}")
}

// ---- what the person set up --------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub id: String,
    pub enabled: bool,
    pub fields: Map<String, Value>,
    /// A custom connector: its name and hosted MCP address.
    pub custom: Option<Custom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
    pub name: String,
    pub url: String,
}

fn config_path() -> Option<std::path::PathBuf> {
    unterm_protocol::state_path(CONFIG_FILE)
}

fn load() -> Vec<Entry> {
    let Some(path) = config_path() else { return Vec::new() };
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(value) = serde_json::from_str::<Value>(&text) else { return Vec::new() };
    value
        .get("connectors")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|raw| {
                    let id = raw.get("id")?.as_str()?.to_string();
                    let custom = raw.get("custom").and_then(|c| {
                        Some(Custom {
                            name: c.get("name")?.as_str()?.to_string(),
                            url: c.get("url")?.as_str()?.to_string(),
                        })
                    });
                    if custom.is_none() && spec(&id).is_none() {
                        return None;
                    }
                    Some(Entry {
                        id,
                        enabled: raw.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                        fields: raw.get("fields").and_then(Value::as_object).cloned().unwrap_or_default(),
                        custom,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn save(entries: &[Entry]) -> Result<(), String> {
    let path = config_path().ok_or("there is no state directory to keep connectors in")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let list: Vec<Value> = entries
        .iter()
        .map(|e| {
            let mut v = json!({"id": e.id, "enabled": e.enabled, "fields": e.fields});
            if let Some(c) = &e.custom {
                v["custom"] = json!({"name": c.name, "url": c.url});
            }
            v
        })
        .collect();
    std::fs::write(&path, serde_json::to_string_pretty(&json!({"connectors": list})).unwrap_or_default())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    write_tool_risks(entries);
    Ok(())
}

fn secret_key(id: &str) -> unterm_profile::SecretKey {
    unterm_profile::SecretKey::new(SECRET_PROFILE, id)
}

fn secret(id: &str) -> Option<String> {
    let store = unterm_profile::default_store().ok()?;
    store.get(&secret_key(id)).ok().filter(|s| !s.trim().is_empty())
}

/// The key of a connected service that is on, for the runtime's own calls to
/// it (`dev_work`). Never handed to an agent or a page.
pub(crate) fn key_of(id: &str) -> Option<String> {
    load().iter().any(|e| e.id == id && e.enabled).then(|| secret(id)).flatten()
}

fn set_secret(id: &str, value: &str) -> Result<(), String> {
    let store = unterm_profile::default_store().map_err(|e| e.to_string())?;
    store.set(&secret_key(id), value.trim()).map_err(|e| e.to_string())
}

fn forget_secret(id: &str) {
    if let Ok(store) = unterm_profile::default_store() {
        let _ = store.delete(&secret_key(id));
    }
}

/// The risk table [`unterm_services::tool_risk`] reads for connector tools.
fn write_tool_risks(entries: &[Entry]) {
    let mut servers = Map::new();
    for entry in entries.iter().filter(|e| e.enabled) {
        let (patterns, default): (Vec<Value>, &str) = match spec(&entry.id) {
            Some(s) => (s.patterns.iter().map(|(p, w)| json!([p, w])).collect(), s.default),
            // A custom server's tool names say nothing we can trust: all ask.
            None => (Vec::new(), "send"),
        };
        servers.insert(server_name(&entry.id), json!({"patterns": patterns, "default": default}));
    }
    if let Some(path) = unterm_protocol::state_path(CONNECTOR_RISKS_FILE) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, serde_json::to_string_pretty(&json!({"servers": servers})).unwrap_or_default());
    }
}

// ---- how to reach a connector ------------------------------------------------

/// A connector made ready to start: everything filled in, secret included.
/// Lives only in the bridge and in a connection test.
enum Target {
    Remote { url: String, headers: Vec<(String, String)> },
    Local { command: Vec<String>, env: Vec<(String, String)> },
}

fn fill(template: &str, secret: &str, fields: &Map<String, Value>) -> String {
    let mut out = template.replace("{secret}", secret);
    for (key, value) in fields {
        if let Some(text) = value.as_str() {
            out = out.replace(&format!("{{{key}}}"), text.trim().trim_end_matches('/'));
        }
    }
    out
}

fn target(entry: &Entry, secret: &str) -> Result<Target, String> {
    if let Some(custom) = &entry.custom {
        let mut headers = Vec::new();
        if !secret.is_empty() {
            headers.push(("Authorization".to_string(), format!("Bearer {secret}")));
        }
        return Ok(Target::Remote { url: custom.url.clone(), headers });
    }
    let spec = spec(&entry.id).ok_or_else(|| format!("no connector called {}", entry.id))?;
    for field in spec.fields {
        let given = entry.fields.get(field.key).and_then(Value::as_str).map(str::trim).unwrap_or("");
        if given.is_empty() {
            return Err(format!("{} needs {}", spec.name, field.label));
        }
    }
    Ok(match spec.kind {
        Kind::Remote { url, headers } => Target::Remote {
            url: url.to_string(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), fill(v, secret, &entry.fields))).collect(),
        },
        Kind::Local { command, env } => Target::Local {
            command: command.iter().map(|w| w.to_string()).collect(),
            env: env.iter().map(|(k, v)| (k.to_string(), fill(v, secret, &entry.fields))).collect(),
        },
    })
}

/// A local server's command as this system starts it: `npx` is a batch file
/// on Windows, which `CreateProcess` does not run by itself.
fn local_command(words: &[String]) -> Command {
    let mut command = if cfg!(windows) && matches!(words[0].as_str(), "npx" | "npm") {
        let mut c = Command::new("cmd");
        c.arg("/C").args(words);
        c
    } else {
        let mut c = Command::new(&words[0]);
        c.args(&words[1..]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The hosted endpoint, spoken to as MCP's streamable HTTP transport.
struct Remote {
    url: String,
    headers: Vec<(String, String)>,
    name: String,
    session: Mutex<Option<String>>,
    protocol: Mutex<Option<String>>,
    client: reqwest::blocking::Client,
}

impl Remote {
    fn new(url: String, headers: Vec<(String, String)>, name: String) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(15 * 60))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { url, headers, name, session: Mutex::new(None), protocol: Mutex::new(None), client })
    }

    /// Send one message; each message that comes back goes to `out`.
    fn send(&self, body: &str, out: &mut dyn FnMut(Value)) -> Result<(), String> {
        let mut request = self
            .client
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        for (key, value) in &self.headers {
            request = request.header(key.as_str(), value.as_str());
        }
        if let Some(id) = self.session.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            request = request.header("Mcp-Session-Id", id);
        }
        if let Some(version) = self.protocol.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            request = request.header("MCP-Protocol-Version", version);
        }
        let response = request.body(body.to_string()).send().map_err(|e| format!("could not reach {}: {e}", self.name))?;
        if let Some(id) = response.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()) {
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
        }
        let status = response.status();
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(format!(
                "{} refused the key (HTTP {}). Reconnect {} in Settings › Connectors with a valid key.",
                self.name,
                status.as_u16(),
                self.name
            ));
        }
        if status.as_u16() == 404 && self.session.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Err(format!("{} ended the session; try again", self.name));
        }
        if !status.is_success() {
            let text = response.text().unwrap_or_default();
            let text: String = text.chars().take(300).collect();
            return Err(format!("{} answered HTTP {}: {}", self.name, status.as_u16(), text.trim()));
        }
        if status.as_u16() == 202 || status.as_u16() == 204 {
            return Ok(());
        }
        let event_stream = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.starts_with("text/event-stream"));
        let mut deliver = |value: Value| {
            if let Some(version) = value.pointer("/result/protocolVersion").and_then(Value::as_str) {
                *self.protocol.lock().unwrap_or_else(|e| e.into_inner()) = Some(version.to_string());
            }
            out(value);
        };
        let mut deliver_text = |text: &str| {
            match serde_json::from_str::<Value>(text.trim()) {
                Ok(Value::Array(batch)) => batch.into_iter().for_each(&mut deliver),
                Ok(value) => deliver(value),
                Err(_) => {}
            }
        };
        if !event_stream {
            let text = response.text().map_err(|e| e.to_string())?;
            if !text.trim().is_empty() {
                deliver_text(&text);
            }
            return Ok(());
        }
        // Server-sent events: `data:` lines up to a blank line make one message.
        let mut data = String::new();
        let mut event = String::new();
        for line in BufReader::new(response).lines() {
            let line = line.map_err(|e| e.to_string())?;
            let line = line.trim_end_matches('\r');
            if line.is_empty() {
                if !data.is_empty() && (event.is_empty() || event == "message") {
                    deliver_text(&data);
                }
                data.clear();
                event.clear();
            } else if let Some(rest) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            } else if let Some(rest) = line.strip_prefix("event:") {
                event = rest.trim().to_string();
            }
        }
        if !data.is_empty() && (event.is_empty() || event == "message") {
            deliver_text(&data);
        }
        Ok(())
    }
}

fn error_reply(id: &Value, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": message}})
}

fn display_name(entry: &Entry) -> String {
    entry
        .custom
        .as_ref()
        .map(|c| c.name.clone())
        .or_else(|| spec(&entry.id).map(|s| s.name.to_string()))
        .unwrap_or_else(|| entry.id.clone())
}

/// `unterm-cli connector-stdio <id>`: the connector as a stdio MCP server
/// for an agent's CLI to start. Holds the secret; the agent never sees it.
pub fn run_stdio(id: &str) -> anyhow::Result<()> {
    let entry = load()
        .into_iter()
        .find(|e| e.id == id && e.enabled)
        .ok_or_else(|| anyhow::anyhow!("connector {id} is not set up or is turned off"))?;
    let key = secret(id).unwrap_or_default();
    if key.is_empty() && entry.custom.is_none() {
        anyhow::bail!("connector {id} has no key; connect it in Settings › Connectors");
    }
    match target(&entry, &key).map_err(anyhow::Error::msg)? {
        Target::Local { command, env } => {
            let status = local_command(&command)
                .envs(env)
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit())
                .status()
                .map_err(|e| anyhow::anyhow!("starting {}: {e}", command[0]))?;
            std::process::exit(status.code().unwrap_or(1));
        }
        Target::Remote { url, headers } => {
            let remote = Arc::new(Remote::new(url, headers, display_name(&entry)).map_err(anyhow::Error::msg)?);
            let stdout = Arc::new(Mutex::new(std::io::stdout()));
            let write = {
                let stdout = stdout.clone();
                move |value: Value| {
                    let mut out = stdout.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = writeln!(out, "{value}");
                    let _ = out.flush();
                }
            };
            let mut workers = Vec::new();
            let mut first = true;
            for line in std::io::stdin().lock().lines() {
                let line = line?;
                let text = line.trim_start_matches('\u{feff}').trim().to_string();
                if text.is_empty() {
                    continue;
                }
                let id = serde_json::from_str::<Value>(&text).ok().and_then(|m| m.get("id").cloned());
                let (remote, write) = (remote.clone(), write.clone());
                let job = move || {
                    let mut out = write.clone();
                    if let Err(problem) = remote.send(&text, &mut out) {
                        if let Some(id) = &id {
                            write(error_reply(id, &problem));
                        } else {
                            eprintln!("{problem}");
                        }
                    }
                };
                // `initialize` first and alone: the session it opens is needed by everything after.
                if first {
                    first = false;
                    job();
                } else {
                    workers.push(std::thread::spawn(job));
                }
                workers.retain(|w| !w.is_finished());
            }
            for worker in workers {
                let _ = worker.join();
            }
            Ok(())
        }
    }
}

// ---- testing a connection ----------------------------------------------------

fn initialize_message() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": {"name": "connector-check", "version": env!("CARGO_PKG_VERSION")}
    }})
}

fn tool_names(reply: &Value) -> Result<Vec<String>, String> {
    if let Some(error) = reply.get("error") {
        return Err(error.get("message").and_then(Value::as_str).unwrap_or("the server refused").to_string());
    }
    Ok(reply
        .pointer("/result/tools")
        .and_then(Value::as_array)
        .map(|tools| tools.iter().filter_map(|t| t.get("name")?.as_str().map(str::to_string)).collect())
        .unwrap_or_default())
}

/// Start the connector the way an agent would, and list its tools.
fn check(entry: &Entry, key: &str) -> Result<Vec<String>, String> {
    let name = display_name(entry);
    match target(entry, key)? {
        Target::Remote { url, headers } => {
            let remote = Remote::new(url, headers, name.clone())?;
            let mut replies = Vec::new();
            remote.send(&initialize_message().to_string(), &mut |v| replies.push(v))?;
            if let Some(error) = replies.iter().find_map(|r| r.get("error")) {
                return Err(format!("{name}: {}", error.get("message").and_then(Value::as_str).unwrap_or("refused")));
            }
            remote.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}).to_string(), &mut |_| {})?;
            let mut listed = Vec::new();
            remote.send(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).to_string(), &mut |v| listed.push(v))?;
            let reply = listed.into_iter().find(|r| r.get("id") == Some(&json!(2))).ok_or(format!("{name} did not list its tools"))?;
            tool_names(&reply)
        }
        Target::Local { command, env } => {
            if let Some(needs) = spec(&entry.id).and_then(|s| s.needs) {
                if !on_path(needs) {
                    return Err(format!(
                        "{name} runs through {needs}, which is not installed on this computer ({})",
                        if needs == "uvx" { "install uv: https://docs.astral.sh/uv/" } else { "install Node.js: https://nodejs.org/" }
                    ));
                }
            }
            let mut child = local_command(&command)
                .envs(env)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("starting {}: {e}", command[0]))?;
            let mut input = child.stdin.take().ok_or("no stdin")?;
            let output = child.stdout.take().ok_or("no stdout")?;
            let (tx, rx) = std::sync::mpsc::channel::<Value>();
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                        if tx.send(v).is_err() {
                            break;
                        }
                    }
                }
            });
            let deadline = std::time::Instant::now() + CHECK_TIMEOUT;
            let mut wait_for = |id: i64| -> Result<Value, String> {
                loop {
                    let left = deadline.saturating_duration_since(std::time::Instant::now());
                    let v = rx.recv_timeout(left).map_err(|_| format!("{name} did not answer in time"))?;
                    if v.get("id") == Some(&json!(id)) && v.get("method").is_none() {
                        return Ok(v);
                    }
                }
            };
            let result = (|| {
                writeln!(input, "{}", initialize_message()).map_err(|e| e.to_string())?;
                let init = wait_for(1)?;
                if let Some(error) = init.get("error") {
                    return Err(format!("{name}: {}", error.get("message").and_then(Value::as_str).unwrap_or("refused")));
                }
                writeln!(input, "{}", json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).map_err(|e| e.to_string())?;
                writeln!(input, "{}", json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).map_err(|e| e.to_string())?;
                tool_names(&wait_for(2)?)
            })();
            let _ = child.kill();
            let _ = child.wait();
            result
        }
    }
}

fn on_path(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    let suffixes: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    std::env::split_paths(&path).any(|dir| suffixes.iter().any(|s| dir.join(format!("{program}{s}")).is_file()))
}

// ---- what agents see -------------------------------------------------------

/// The connected, enabled connectors, mounted for governed agents through
/// `cli connector-stdio <id>`.
pub fn mcp_servers(cli: &str) -> Vec<super::plugins::McpMount> {
    load()
        .into_iter()
        .filter(|e| e.enabled && (e.custom.is_some() || secret(&e.id).is_some()))
        .map(|e| super::plugins::McpMount {
            name: server_name(&e.id),
            command: cli.to_string(),
            args: vec!["connector-stdio".to_string(), e.id.clone()],
            env: Vec::new(),
        })
        .collect()
}

/// One sentence for the governed prompt.
pub fn prompt() -> String {
    let named: Vec<String> = load()
        .into_iter()
        .filter(|e| e.enabled && (e.custom.is_some() || secret(&e.id).is_some()))
        .map(|e| format!("{} (tools {}__*)", display_name(&e), server_name(&e.id)))
        .collect();
    if named.is_empty() {
        return String::new();
    }
    format!(
        "Services the person connected are available as tools: {}. Use these tools for those services instead of their websites; \
reading runs at once, changes wait for the person's approval.",
        named.join("; ")
    )
}

// ---- the console's API -----------------------------------------------------

fn body_str(body: &Value, key: &str) -> Option<String> {
    body.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn view_spec(spec: &Spec, entry: Option<&Entry>) -> Value {
    let kind = match spec.kind {
        Kind::Remote { .. } => "remote",
        Kind::Local { .. } => "local",
    };
    json!({
        "id": spec.id,
        "name": spec.name,
        "about": spec.about,
        "kind": kind,
        "custom": false,
        "secret_label": spec.secret_label,
        "secret_url": spec.secret_url,
        "secret_help": spec.secret_help,
        "needs": spec.needs,
        "fields": spec.fields.iter().map(|f| json!({"key": f.key, "label": f.label, "placeholder": f.placeholder})).collect::<Vec<_>>(),
        "values": entry.map(|e| Value::Object(e.fields.clone())).unwrap_or(json!({})),
        "connected": entry.is_some() && secret(spec.id).is_some(),
        "enabled": entry.is_some_and(|e| e.enabled),
        "server": server_name(spec.id),
    })
}

fn view_custom(entry: &Entry, custom: &Custom) -> Value {
    json!({
        "id": entry.id,
        "name": custom.name,
        "about": custom.url,
        "kind": "remote",
        "custom": true,
        "secret_label": "Key (optional)",
        "fields": [],
        "values": {},
        "connected": true,
        "has_key": secret(&entry.id).is_some(),
        "enabled": entry.enabled,
        "server": server_name(&entry.id),
    })
}

pub(crate) fn api_list() -> Response {
    let entries = load();
    let mut list: Vec<Value> = CATALOG.iter().map(|s| view_spec(s, entries.iter().find(|e| e.id == s.id))).collect();
    list.extend(entries.iter().filter_map(|e| e.custom.as_ref().map(|c| view_custom(e, c))));
    Response::ok_json(json!({"connectors": list}))
}

/// Connect (or reconnect) one: test with what was given, keep it only when
fn is_allowed_connector_url(raw: &str) -> bool {
    if raw.starts_with("https://") {
        return true;
    }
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

/// the test lists tools. `{id, secret, fields}`; a custom one is
/// `{id: "custom", name, url, secret?}`.
pub(crate) fn api_connect(body: &Value) -> Response {
    let Some(id) = body_str(body, "id") else {
        return Response::err(400, "Bad Request", "id is required");
    };
    let given_secret = body_str(body, "secret").unwrap_or_default();
    let mut entries = load();
    let entry = if id == "custom" {
        let (Some(name), Some(url)) = (body_str(body, "name"), body_str(body, "url")) else {
            return Response::err(400, "Bad Request", "a custom connector needs a name and the address of its MCP server");
        };
        if !is_allowed_connector_url(&url) {
            return Response::err(400, "Bad Request", "the address must start with https:// (or be on this computer)");
        }
        let slug: String = name
            .chars()
            .filter_map(|c| if c.is_ascii_alphanumeric() { Some(c.to_ascii_lowercase()) } else if c == ' ' || c == '-' { Some('_') } else { None })
            .take(24)
            .collect();
        let slug = if slug.is_empty() { "server".to_string() } else { slug };
        let mut id = format!("custom_{slug}");
        let mut n = 2;
        while entries.iter().any(|e| e.id == id) || spec(&id).is_some() {
            id = format!("custom_{slug}_{n}");
            n += 1;
        }
        Entry { id, enabled: true, fields: Map::new(), custom: Some(Custom { name, url }) }
    } else {
        let Some(spec) = spec(&id) else {
            return Response::err(404, "Not Found", &format!("no connector called {id}"));
        };
        let mut fields = Map::new();
        for field in spec.fields {
            if let Some(value) = body.pointer(&format!("/fields/{}", field.key)).and_then(Value::as_str) {
                fields.insert(field.key.to_string(), json!(value.trim()));
            }
        }
        Entry { id: id.clone(), enabled: true, fields, custom: None }
    };
    // Reconnecting with the fields only keeps the key already kept.
    let key = if given_secret.is_empty() { secret(&entry.id).unwrap_or_default() } else { given_secret.clone() };
    if key.is_empty() && entry.custom.is_none() {
        return Response::err(400, "Bad Request", "paste the key first");
    }
    let tools = match check(&entry, &key) {
        Ok(tools) => tools,
        Err(problem) => return Response::err(422, "Unprocessable Entity", &problem),
    };
    if !key.is_empty() {
        if let Err(problem) = set_secret(&entry.id, &key) {
            return Response::err(500, "Internal Error", &format!("could not keep the key in the credential store: {problem}"));
        }
    }
    let id = entry.id.clone();
    entries.retain(|e| e.id != id);
    entries.push(entry);
    if let Err(problem) = save(&entries) {
        return Response::err(500, "Internal Error", &problem);
    }
    Response::ok_json(json!({"ok": true, "id": id, "tools": tools}))
}

/// List the tools of a connected connector again.
pub(crate) fn api_test(body: &Value) -> Response {
    let Some(id) = body_str(body, "id") else {
        return Response::err(400, "Bad Request", "id is required");
    };
    let Some(entry) = load().into_iter().find(|e| e.id == id) else {
        return Response::err(404, "Not Found", "this connector is not set up");
    };
    match check(&entry, &secret(&id).unwrap_or_default()) {
        Ok(tools) => Response::ok_json(json!({"ok": true, "tools": tools})),
        Err(problem) => Response::err(422, "Unprocessable Entity", &problem),
    }
}

pub(crate) fn api_enable(body: &Value) -> Response {
    let Some(id) = body_str(body, "id") else {
        return Response::err(400, "Bad Request", "id is required");
    };
    let enabled = body.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let mut entries = load();
    let Some(entry) = entries.iter_mut().find(|e| e.id == id) else {
        return Response::err(404, "Not Found", "connect it first");
    };
    entry.enabled = enabled;
    match save(&entries) {
        Ok(()) => Response::ok_json(json!({"ok": true})),
        Err(problem) => Response::err(500, "Internal Error", &problem),
    }
}

/// Forget a connector and its key. The key itself stays valid at the
/// service: the page says to revoke it there too.
pub(crate) fn api_disconnect(body: &Value) -> Response {
    let Some(id) = body_str(body, "id") else {
        return Response::err(400, "Bad Request", "id is required");
    };
    let mut entries = load();
    entries.retain(|e| e.id != id);
    forget_secret(&id);
    match save(&entries) {
        Ok(()) => Response::ok_json(json!({"ok": true})),
        Err(problem) => Response::err(500, "Internal Error", &problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_fill_secret_and_fields() {
        let mut fields = Map::new();
        fields.insert("site".into(), json!("https://acme.atlassian.net/ "));
        assert_eq!(fill("{site}/wiki", "k", &fields), "https://acme.atlassian.net/wiki");
        assert_eq!(fill("Bearer {secret}", "abc", &fields), "Bearer abc");
    }

    #[test]
    fn missing_fields_are_named() {
        let entry = Entry { id: "atlassian".into(), enabled: true, fields: Map::new(), custom: None };
        assert!(matches!(target(&entry, "k"), Err(e) if e.contains("Site address")));
    }

    #[test]
    fn remote_keys_go_in_headers_only() {
        let entry = Entry { id: "github".into(), enabled: true, fields: Map::new(), custom: None };
        let Ok(Target::Remote { url, headers }) = target(&entry, "ghp_x") else { panic!("github is remote") };
        assert!(!url.contains("ghp_x"));
        assert!(headers.iter().any(|(k, v)| k == "Authorization" && v == "Bearer ghp_x"));
    }

    #[test]
    fn server_names_suit_tool_names() {
        assert_eq!(server_name("github"), "conn_github");
        assert_eq!(server_name("custom_my-server"), "conn_custom_my_server");
    }

    #[test]
    fn catalog_ids_are_unique_and_patterns_use_known_words() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|s| s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for spec in CATALOG {
            for (_, word) in spec.patterns {
                assert!(["read", "change", "run", "send", "pay", "delete"].contains(word), "{}: {word}", spec.id);
            }
        }
    }
}
