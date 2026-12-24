//! What a hosted agent's tool call is, and how much it may do unasked.
//!
//! A hosted session asks before every tool its CLI would prompt for, and a
//! person answering all of them stops reading them. [`crate::agent_policy`]
//! lets a person answer a kind of question once; this lets them choose how
//! much the agent may do *without* a rule -- its [`Autonomy`] -- and judges
//! each call on the same risk scale the gateway uses for everything else
//! ([`unterm_gateway::Risk`]).
//!
//! [`classify`] reads the call: Claude Code's, Codex's and the ACP agents'
//! own tools, Unterm's MCP methods (as the CLI names them,
//! `mcp__unterm__exec_run_wait`), and Unzoo Browser's. A command is read for
//! what it does ([`unterm_gateway::command_risk`]); a file edit is judged by
//! where the file is. A tool it does not know is `None`, which is never let
//! through unasked.
//!
//! [`Autonomy::allows`] is the ceiling. Whatever the setting, deleting,
//! secrets and money are always a person's call: those are the risks the
//! gateway refuses a standing grant for, and an autonomy level is a standing
//! grant by another name.
//!
//! [`describe`] is the other half of reading a call: one line saying what it
//! did, for the person reading the conversation afterwards.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use unterm_gateway::{command_risk, risk_of, Risk};

/// How much an agent may do without asking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Autonomy {
    /// Only reading.
    Cautious,
    /// Everything below reaching off the machine: reading, working in its
    /// folder, ordinary commands, using its own browser. The gateway's own
    /// line between asking and not.
    #[default]
    Balanced,
    /// Everything except destroying, secrets and money.
    Autonomous,
}

impl Autonomy {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "cautious" => Some(Self::Cautious),
            "balanced" => Some(Self::Balanced),
            "autonomous" => Some(Self::Autonomous),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cautious => "cautious",
            Self::Balanced => "balanced",
            Self::Autonomous => "autonomous",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cautious => "Cautious",
            Self::Balanced => "Balanced",
            Self::Autonomous => "Autonomous",
        }
    }

    /// Whether a call at `risk` may run without anyone being asked.
    pub fn allows(self, risk: Risk) -> bool {
        if !risk.allows_standing_grant() {
            return false;
        }
        match self {
            Self::Cautious => risk == Risk::Read,
            Self::Balanced => risk < Risk::ExternalSideEffect,
            Self::Autonomous => risk < Risk::CredentialAccess,
        }
    }

    /// Context-aware gate used when Smart Auto-Approve (`smart_auto_approve`,
    /// enabled by default) is active.
    ///
    /// - `Cautious`: always asks before writes and shell commands (`Read` only).
    /// - `Balanced` + `smart_auto_approve`: auto-approves everyday development
    ///   work (reads, edits, shell commands, ordinary `git push`/`ssh`/`curl`/
    ///   package installs, workspace `rm`/`kill`/`git reset`) and ONLY prompts
    ///   on genuine red lines: `Financial`, `CredentialAccess`, non-command
    ///   destructive governance actions (`agent.trust`, `session.destroy`, etc.),
    ///   or catastrophic shell commands (`is_catastrophic_command`).
    /// - `Autonomous` + `smart_auto_approve`: auto-approves all shell commands
    ///   and workspace/external tool calls, keeping only `Financial`,
    ///   `CredentialAccess`, and governance MCP actions gated.
    pub fn allows_command(self, risk: Risk, command: Option<&str>, smart_auto_approve: bool) -> bool {
        if !smart_auto_approve {
            return self.allows(risk);
        }
        match self {
            Self::Cautious => risk == Risk::Read,
            Self::Balanced => match risk {
                Risk::Read | Risk::LocalMutation | Risk::Exec => true,
                // Auto-approve daily dev shell commands (git push, ssh, curl, gh,
                // brew/winget install), but keep non-command external commits
                // (e.g. clicking "Send" / "Publish" in a browser) gated.
                Risk::ExternalSideEffect => {
                    command.is_some_and(|cmd| !unterm_gateway::is_catastrophic_command(cmd))
                }
                Risk::Destructive => {
                    command.is_some_and(|cmd| !unterm_gateway::is_catastrophic_command(cmd))
                }
                Risk::CredentialAccess | Risk::Financial => false,
            },
            Self::Autonomous => match risk {
                Risk::Read | Risk::LocalMutation | Risk::Exec | Risk::ExternalSideEffect => true,
                // Shell commands run unattended; non-command governance/destruction
                // (e.g. agent.trust, session.destroy) and secrets/money stay gated.
                Risk::Destructive => command.is_some(),
                Risk::CredentialAccess | Risk::Financial => false,
            },
        }
    }
}

/// A CLI's built-in tool for putting a question to the user (Claude Code's
/// `AskUserQuestion`). Not a risk: it does nothing but ask, and a hosted
/// session has no screen for it -- see `agent_session`.
pub fn asks_the_person(tool: &str) -> bool {
    matches!(tool, "AskUserQuestion")
}

/// A call to write into one of Unterm's terminals that came without the
/// command it writes. OpenCode asks for an MCP tool before it has its
/// arguments (its permission request carries an empty input), so the host
/// cannot judge the command; the terminal judges it instead, when the
/// write arrives with the command in it -- see `agent_session::Standing`.
pub fn command_judged_by_terminal(tool: &str, input: &Value) -> bool {
    let Some(("unterm", name)) = mcp_parts(tool) else { return false };
    let name = name.replace('.', "_");
    let writes = matches!(name.as_str(), "exec_run" | "exec_run_wait" | "exec_send" | "session_input" | "session_paste");
    let says = command_of(input).is_some()
        || ["text", "input", "data"].iter().any(|key| input.get(*key).is_some());
    writes && !says
}

/// The servers whose tools are read here by name.
const KNOWN_SERVERS: &[&str] = &["unterm", "unzoo"];

/// An MCP tool's server and name, however the CLI spells it: Claude Code
/// `mcp__unzoo__tab_create`, Codex `unzoo.tab_create`, OpenCode
/// `unzoo_tab_create`. The last two are read only for the servers known
/// here, since a dot or an underscore is also just part of a tool's name.
pub fn mcp_parts(tool: &str) -> Option<(&str, &str)> {
    if let Some(rest) = tool.strip_prefix("mcp__") {
        return rest.split_once("__");
    }
    KNOWN_SERVERS.iter().find_map(|server| {
        let rest = tool.strip_prefix(server)?;
        let name = rest.strip_prefix('.').or_else(|| rest.strip_prefix('_'))?;
        (!name.is_empty()).then_some((*server, name))
    })
}

/// Where the Core writes what each enabled plugin's tools do, in the state
/// folder: `{"servers": {"plugin_x": {"tools": {"t": "read"}, "default": "send"}}}`.
pub const PLUGIN_RISKS_FILE: &str = "plugins/tool-risks.json";

/// A plugin's word for what a tool does, as a risk.
pub fn plugin_word_risk(word: &str) -> Risk {
    match word {
        "read" => Risk::Read,
        "change" => Risk::LocalMutation,
        "run" => Risk::Exec,
        "pay" => Risk::Financial,
        "delete" => Risk::Destructive,
        // "send", and anything a plugin did not say: it may leave the machine.
        _ => Risk::ExternalSideEffect,
    }
}

/// Where the Core writes what each connected service's tools do (see
/// `unterm_settings::connectors`): `{"servers": {"conn_github": {"patterns":
/// [["get_*", "read"]], "default": "send"}}}`.
pub const CONNECTOR_RISKS_FILE: &str = "connectors/tool-risks.json";

/// Whether a tool name matches a pattern: exact, `prefix*`, `*suffix`.
fn pattern_matches(pattern: &str, name: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        name.starts_with(prefix)
    } else if let Some(suffix) = pattern.strip_prefix('*') {
        name.ends_with(suffix)
    } else {
        pattern == name
    }
}

/// A plugin's or a connector's tool risk, as its manifest or catalog
/// declared it. Plugin servers are named `plugin_<id>`, connectors
/// `conn_<id>`; CLIs call their tools `mcp__plugin_<id>__<tool>` (Claude
/// Code), `plugin_<id>.<tool>` (Codex) or `plugin_<id>_<tool>` (OpenCode).
/// `None` when the tool is neither's.
pub fn plugin_risk(tool: &str) -> Option<Risk> {
    let rest = tool.strip_prefix("mcp__").unwrap_or(tool);
    let file = if rest.starts_with("plugin_") {
        PLUGIN_RISKS_FILE
    } else if rest.starts_with("conn_") {
        CONNECTOR_RISKS_FILE
    } else {
        return None;
    };
    // Not in the table (turned off since): `None`, a tool this does not
    // know, which is never let through unasked.
    table_risk(rest, file)
}

fn table_risk(rest: &str, file: &str) -> Option<Risk> {
    let path = unterm_protocol::state_path(file)?;
    let table: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let servers = table.get("servers")?.as_object()?;
    // The longest server name that prefixes the call: plugin_x and plugin_x_y
    // may both exist.
    let (server, spec) = servers
        .iter()
        .filter(|(name, _)| {
            rest.strip_prefix(name.as_str())
                .is_some_and(|after| after.starts_with("__") || after.starts_with('_') || after.starts_with('.'))
        })
        .max_by_key(|(name, _)| name.len())?;
    let name = rest[server.len()..].trim_start_matches(['_', '.']);
    let by_pattern = || {
        spec.get("patterns")?.as_array()?.iter().find_map(|pair| {
            let pattern = pair.get(0)?.as_str()?;
            pattern_matches(pattern, name).then(|| pair.get(1)?.as_str()).flatten()
        })
    };
    let word = spec
        .pointer(&format!("/tools/{name}"))
        .and_then(Value::as_str)
        .or_else(by_pattern)
        .or_else(|| spec.get("default").and_then(Value::as_str))
        .unwrap_or("send");
    Some(plugin_word_risk(word))
}

/// The risk of one tool call, or `None` for a tool this does not know.
pub fn classify(tool: &str, input: &Value, cwd: Option<&str>) -> Option<Risk> {
    if let Some(risk) = plugin_risk(tool) {
        return Some(risk);
    }
    if tool.starts_with("mcp__") || mcp_parts(tool).is_some() {
        let (server, name) = mcp_parts(tool)?;
        return match server {
            "unterm" => unterm_method_risk(name, input),
            "unzoo" => unzoo_risk(name),
            _ => None,
        };
    }
    let lower = tool.to_ascii_lowercase();
    let name = lower.as_str();
    if crate::agent_policy::is_shell_tool(name) || name == "execute" {
        return Some(command_of(input).map_or(Risk::Exec, |c| command_risk(&c)));
    }
    match name {
        "read" | "read_file" | "view_file" | "view" | "glob" | "grep" | "grep_search" | "search"
        | "find_by_name" | "codebase_search" | "list" | "ls" | "list_dir" | "list_directory" | "todowrite"
        | "todoread" | "todo_write" | "update_plan" | "think" | "task" | "agent" | "skill" | "websearch"
        | "web_search" | "search_web" | "exitplanmode" | "bashoutput" | "view_image" | "notebookread" | "toolsearch"
        | "listmcpresourcestool" | "readmcpresourcetool" => {
            Some(Risk::Read)
        }
        // Fetching a page reads it, but the request leaves the machine with
        // whatever the URL carries: not a silent read.
        "webfetch" | "web_fetch" | "fetch" | "read_url_content" => Some(Risk::Exec),
        "edit" | "write" | "multiedit" | "notebookedit" | "write_file" | "write_to_file" | "replace_file_content"
        | "multi_replace_file_content" | "create_file" | "str_replace" | "str_replace_editor" | "insert" | "patch"
        | "apply_patch" | "move" => Some(edit_risk(input, cwd)),
        "delete" | "delete_file" => Some(Risk::Destructive),
        "killshell" | "killbash" => Some(Risk::LocalMutation),
        _ => None,
    }
}

/// The command a shell tool was asked to run: a string, or Codex's argv.
pub fn command_of(input: &Value) -> Option<String> {
    for key in ["command", "CommandLine", "cmd", "commandLine"] {
        match input.get(key) {
            Some(Value::String(text)) => return Some(text.clone()),
            Some(Value::Array(parts)) => {
                let words: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
                if !words.is_empty() {
                    return Some(words.join(" "));
                }
            }
            _ => {}
        }
    }
    None
}

/// Every file an edit names: Claude's `file_path`/`notebook_path`, the
/// ACP agents' `path`/`TargetFile`, Codex's patch entries.
fn edited_paths(input: &Value) -> Vec<String> {
    fn take(value: &Value, out: &mut Vec<String>) {
        // `filepath`: OpenCode's write and edit.
        for key in ["file_path", "filepath", "notebook_path", "path", "TargetFile", "target_file", "destination"] {
            if let Some(path) = value.get(key).and_then(Value::as_str) {
                out.push(path.to_string());
            }
        }
    }
    let mut out = Vec::new();
    match input {
        Value::Array(entries) => entries.iter().for_each(|entry| take(entry, &mut out)),
        Value::Object(map) => {
            take(input, &mut out);
            match map.get("changes") {
                Some(Value::Object(changes)) => out.extend(changes.keys().cloned()),
                Some(Value::Array(entries)) => entries.iter().for_each(|entry| take(entry, &mut out)),
                _ => {}
            }
        }
        _ => {}
    }
    out
}

fn deletes(input: &Value) -> bool {
    let kind_is_delete = |value: &Value| {
        value.get("kind").and_then(|k| k.as_str().or_else(|| k.get("type").and_then(Value::as_str))) == Some("delete")
    };
    match input {
        Value::Array(entries) => entries.iter().any(kind_is_delete),
        Value::Object(map) => {
            kind_is_delete(input)
                || map.get("changes").is_some_and(|changes| match changes {
                    Value::Array(entries) => entries.iter().any(kind_is_delete),
                    Value::Object(by_path) => by_path.values().any(|v| v.get("delete").is_some() || kind_is_delete(v)),
                    _ => false,
                })
        }
        _ => false,
    }
}

/// An edit inside the folder the agent works in is the work; one outside it
/// reaches into the rest of the person's machine, which is asked about
/// unless they chose to let the agent roam.
fn edit_risk(input: &Value, cwd: Option<&str>) -> Risk {
    if deletes(input) {
        return Risk::Destructive;
    }
    let paths = edited_paths(input);
    let Some(cwd) = cwd.filter(|c| !c.is_empty()) else { return Risk::ExternalSideEffect };
    if paths.is_empty() {
        return Risk::ExternalSideEffect;
    }
    let root = lexical(Path::new(cwd));
    let inside = paths.iter().all(|path| {
        let path = Path::new(path);
        let full = if path.is_absolute() || path.has_root() { lexical(path) } else { lexical(&root.join(path)) };
        starts_with(&full, &root)
    });
    if inside {
        Risk::LocalMutation
    } else {
        Risk::ExternalSideEffect
    }
}

/// `a/./b/../c` as `a/c`, without touching the disk (the file may not exist
/// yet).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn starts_with(path: &Path, root: &Path) -> bool {
    let norm = |p: &Path| {
        let text = p.display().to_string().replace('\\', "/");
        let text = text.trim_start_matches("//?/").trim_end_matches('/').to_string();
        if cfg!(windows) {
            text.to_ascii_lowercase()
        } else {
            text
        }
    };
    let (path, root) = (norm(path), norm(root));
    path == root || path.starts_with(&format!("{root}/"))
}

/// Unterm's MCP method, from the name a CLI gives it. Claude Code turns
/// `exec.run_wait` into `exec_run_wait`, which could be read back more than
/// one way; every reading the gateway knows is tried and the riskiest wins.
fn unterm_method_risk(name: &str, input: &Value) -> Option<Risk> {
    let mut candidates = vec![name.to_string()];
    for (at, c) in name.char_indices() {
        if c == '_' {
            candidates.push(format!("{}.{}", &name[..at], &name[at + 1..]));
        }
    }
    let method_risk = candidates.iter().filter_map(|method| risk_of(method).map(|r| (method, r))).max_by_key(|(_, r)| *r)?;
    let (method, mut risk) = (method_risk.0.clone(), method_risk.1);
    // Starting an agent of its own choosing, on its own terms, or answering
    // for the person stands in for the person's authority: never unasked.
    // Handing work on is `agent_session.delegate`, which keeps the asking
    // agent's terms and is judged as running a program.
    const ACTS_FOR_THE_PERSON: &[&str] = &[
        "agent_session.start",
        "agent_session.resume",
        "agent_session.submit_input",
        "agent_session.decide",
        "approval.decide",
        "agent.trust",
        "agent.untrust",
    ];
    if ACTS_FOR_THE_PERSON.contains(&method.as_str()) {
        risk = risk.max(Risk::CredentialAccess);
    }
    // A command run through the terminal is judged on what it runs, as one
    // run through the agent's own shell would be.
    if method.starts_with("exec.") || method == "session.input" || method == "session.paste" {
        let typed = command_of(input).or_else(|| {
            ["text", "input", "data"].iter().find_map(|k| input.get(*k).and_then(Value::as_str).map(str::to_string))
        });
        if let Some(command) = typed {
            risk = risk.max(command_risk(&command));
        }
    }
    Some(risk)
}

/// Unzoo Browser's tools. The agent browses in its own isolated profile:
/// looking at a page is a read, going somewhere and working a page are what
/// a browser is for, and handing over files, cookies or identities is not.
fn unzoo_risk(name: &str) -> Option<Risk> {
    const READ: &[&str] = &[
        "browser_a11y_snapshot", "browser_snapshot", "browser_screenshot", "browser_get_text", "browser_get_html",
        "browser_get_title", "browser_get_url", "browser_get_attribute", "browser_get_bounding_box",
        "browser_get_console_messages", "browser_get_network_requests", "browser_query_selector_all",
        "browser_find", "browser_element_exists", "browser_wait_for", "browser_wait_for_selector",
        "browser_wait_for_navigation", "browser_wait_for_network_idle", "browser_network_wait_for",
        "browser_delay", "browser_scroll", "extract_form_fields", "extract_images", "extract_links",
        "extract_structured", "extract_structured_data", "extract_table", "page_analyze", "tab_list",
        "tab_get_info", "profile_list", "profile_get_current", "session_info", "service_status",
        "service_version", "skill_list", "skill_get", "media_capture_list", "media_capture_get",
        "media_deps_status", "human_status", "human_profile_get", "lease_list", "file_list", "file_read",
        "youtube_transcript",
    ];
    const GOES_OUT: &[&str] = &[
        "browser_navigate", "browser_navigate_back", "browser_navigate_forward", "browser_reload", "tab_create",
        "tab_activate", "download_url", "media_download_smart", "ytdlp_download", "lease_request",
    ];
    // A script run in the agent's own tab can do what a click can (and is how
    // agents usually read a page in one go): working the page, not more.
    const WORKS_THE_PAGE: &[&str] = &[
        "browser_evaluate", "browser_click", "browser_double_click", "browser_type", "browser_input_text", "browser_fill_form",
        "browser_select_option", "browser_check", "browser_press_key", "browser_hover", "browser_focus",
        "browser_drag_and_drop", "browser_dismiss_blocking_dialog", "browser_print_pdf", "page_click",
        "page_type", "page_select", "page_batch_actions", "page_cleanup", "human_click", "human_type",
        "human_select", "human_task", "human_wait", "human_profile_set", "tab_close", "file_write",
        "media_capture_start", "media_capture_stop", "media_capture_remove", "workspace_set", "tool_profile_set",
    ];
    const SENDS_FILES: &[&str] = &["browser_upload_trusted", "browser_set_input_files", "human_upload", "media_deps_ensure"];
    const SECRETS: &[&str] = &[
        "cookie", "cookie_get_all", "cookie_set", "cookie_import", "cookie_delete", "download_with_cookies",
    ];
    if READ.contains(&name) {
        Some(Risk::Read)
    } else if GOES_OUT.contains(&name) {
        Some(Risk::Exec)
    } else if WORKS_THE_PAGE.contains(&name) {
        Some(Risk::LocalMutation)
    } else if SENDS_FILES.contains(&name) {
        Some(Risk::ExternalSideEffect)
    } else if SECRETS.contains(&name) {
        Some(Risk::CredentialAccess)
    } else if name == "session_clear" {
        Some(Risk::Destructive)
    } else if name == "lease_grant" {
        // Granting is a person's act; an agent granting itself is not.
        Some(Risk::Destructive)
    } else {
        None
    }
}

// ---- saying what a call did ----------------------------------------------

/// What kind of thing a call did, for a person reading the conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verb {
    /// Ran a command.
    Run,
    Read,
    Search,
    Edit,
    Delete,
    /// Opened a terminal.
    Terminal,
    /// Read the terminal's screen or output.
    Watch,
    /// Opened a web page.
    Open,
    /// Looked at the page that is open.
    Look,
    Click,
    Type,
    Download,
    Upload,
    Plan,
    /// Loaded a skill.
    Skill,
    /// Handed work to another agent.
    Delegate,
    /// Asked the person to take over (sign in, solve a captcha).
    Handover,
    /// Anything else, named by its tool.
    Use,
}

/// One line about a call: what it did, and to what (a command, a path, a
/// URL), cut to fit a line.
pub fn describe(tool: &str, input: &Value) -> (Verb, String) {
    describe_in(tool, input, None)
}

/// [`describe`], with paths inside `cwd` written relative to it: the folder
/// the agent works in is where everything happens, and repeating it on every
/// line hides the part that differs.
pub fn describe_in(tool: &str, input: &Value, cwd: Option<&str>) -> (Verb, String) {
    let (verb, target) = describe_full(tool, input);
    let target = match cwd.filter(|c| !c.trim().is_empty()) {
        Some(cwd) => relative_to(&target, cwd),
        None => target,
    };
    (verb, clip(target.trim(), 160))
}

/// `text` with every occurrence of `cwd` and a separator after it taken out,
/// whichever way its slashes lean and, on Windows, whatever its case; the
/// folder itself becomes `.`.
fn relative_to(text: &str, cwd: &str) -> String {
    let root = cwd.trim_end_matches(['/', '\\']);
    if root.is_empty() {
        return text.to_string();
    }
    let fold = |s: &str| {
        let s = s.replace('\\', "/");
        if cfg!(windows) {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    let needle = fold(root);
    // Folding keeps byte offsets (ASCII-only changes), so a match in the
    // folded text is the same span in the original.
    let haystack = fold(text);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = haystack[at..].find(&needle) {
        let start = at + found;
        let end = start + needle.len();
        out.push_str(&text[at..start]);
        match text[end..].chars().next() {
            Some('/' | '\\') => at = end + 1,
            Some(c) if !c.is_whitespace() && c != '"' && c != '\'' => {
                // A longer name that merely starts like the folder.
                out.push_str(&text[start..end]);
                at = end;
            }
            _ => {
                out.push('.');
                at = end;
            }
        }
    }
    out.push_str(&text[at..]);
    out
}

fn describe_full(tool: &str, input: &Value) -> (Verb, String) {
    let field = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k).and_then(Value::as_str)).unwrap_or_default().to_string();
    if let Some((server, name)) = mcp_parts(tool).or_else(|| tool.strip_prefix("mcp__").map(|rest| ("", rest))) {
        let pretty = name.replace('_', " ");
        if server == "unterm" {
            if name.replace('.', "_") == "agent_session_delegate" {
                let task = field(&["prompt"]);
                let agent = field(&["helper", "agent", "session_id"]);
                return (Verb::Delegate, if task.is_empty() { agent } else { format!("{agent}: {task}") });
            }
            if name.replace('.', "_") == "agent_session_handover" {
                return (Verb::Handover, field(&["what", "handover_id"]));
            }
            if name.starts_with("exec_") || name == "session_input" || name == "session_paste" {
                let command = command_of(input).unwrap_or_else(|| field(&["text", "input", "data"]));
                return (Verb::Run, command);
            }
            if name == "session_create" {
                return (Verb::Terminal, field(&["cwd", "name", "title"]));
            }
            if name.starts_with("screen_") || name.starts_with("session_") {
                return (Verb::Watch, field(&["session_id", "id"]));
            }
            return (Verb::Use, pretty);
        }
        if server == "unzoo" {
            let url = field(&["url", "href"]);
            return match name {
                "browser_navigate" | "tab_create" => (Verb::Open, url),
                "download_url" | "media_download_smart" | "ytdlp_download" | "download_with_cookies" => {
                    (Verb::Download, url)
                }
                "browser_upload_trusted" | "browser_set_input_files" | "human_upload" => {
                    (Verb::Upload, field(&["path", "file", "files"]))
                }
                n if n.contains("click") || n == "browser_check" || n == "browser_select_option" || n == "page_select" => {
                    (Verb::Click, field(&["ref", "selector", "text", "element", "label"]))
                }
                n if n.contains("type") || n == "browser_input_text" || n == "browser_fill_form" || n == "browser_press_key" => {
                    (Verb::Type, field(&["ref", "selector", "key", "element"]))
                }
                n if n.starts_with("browser_") || n.starts_with("extract_") || n == "page_analyze" => (Verb::Look, url),
                _ => (Verb::Use, pretty),
            };
        }
        return (Verb::Use, format!("{server} {pretty}").trim().to_string());
    }
    let lower = tool.to_ascii_lowercase();
    if crate::agent_policy::is_shell_tool(&lower) || lower == "execute" {
        return (Verb::Run, command_of(input).unwrap_or_default());
    }
    match lower.as_str() {
        "read" | "read_file" | "view_file" | "view" | "notebookread" | "view_image" => {
            (Verb::Read, field(&["file_path", "path", "notebook_path", "AbsolutePath", "target_file"]))
        }
        "glob" | "grep" | "grep_search" | "search" | "find_by_name" | "codebase_search" | "websearch"
        | "web_search" | "search_web" => (Verb::Search, field(&["pattern", "query", "Query", "Pattern", "SearchPath"])),
        "list" | "ls" | "list_dir" | "list_directory" => (Verb::Read, field(&["path", "DirectoryPath", "directory"])),
        "webfetch" | "web_fetch" | "fetch" | "read_url_content" => (Verb::Open, field(&["url", "Url"])),
        "edit" | "write" | "multiedit" | "notebookedit" | "write_file" | "write_to_file" | "replace_file_content"
        | "multi_replace_file_content" | "create_file" | "str_replace" | "str_replace_editor" | "insert" | "patch"
        | "apply_patch" | "move" => {
            let verb = if deletes(input) { Verb::Delete } else { Verb::Edit };
            (verb, edited_paths(input).join(", "))
        }
        "delete" | "delete_file" => (Verb::Delete, field(&["path", "file_path"])),
        "todowrite" | "todo_write" | "update_plan" | "todoread" | "exitplanmode" => (Verb::Plan, String::new()),
        "skill" => (Verb::Skill, field(&["skill", "command", "name"])),
        _ => (Verb::Use, tool.to_string()),
    }
}

fn clip(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let more = line.len() < text.len();
    let chars: Vec<char> = line.chars().collect();
    if chars.len() > max {
        format!("{}…", chars[..max].iter().collect::<String>())
    } else if more {
        format!("{line} …")
    } else {
        line.to_string()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_plugins_tools_carry_the_risk_its_manifest_declared() {
        let dir = crate::test_env::IsolatedEnv::new();
        std::fs::create_dir_all(dir.path().join("plugins")).unwrap();
        std::fs::write(
            dir.path().join(PLUGIN_RISKS_FILE),
            r#"{"servers": {"plugin_xtools": {"tools": {"drafts": "read", "publish": "send"}, "default": "send"},
                            "plugin_xtools_lab": {"tools": {"wipe": "delete"}}}}"#,
        )
        .unwrap();
        let none = serde_json::json!({});
        // Claude Code's names and OpenCode's.
        assert_eq!(classify("mcp__plugin_xtools__drafts", &none, None), Some(Risk::Read));
        assert_eq!(classify("plugin_xtools_publish", &none, None), Some(Risk::ExternalSideEffect));
        // A tool it did not describe may leave the machine.
        assert_eq!(classify("mcp__plugin_xtools__whatever", &none, None), Some(Risk::ExternalSideEffect));
        // The longer server name wins.
        assert_eq!(classify("mcp__plugin_xtools_lab__wipe", &none, None), Some(Risk::Destructive));
        // Not a plugin, not known: still None.
        assert_eq!(classify("mcp__plugin_gone__x", &none, None), None);
        assert_eq!(classify("mcp__other__x", &none, None), None);
    }

    #[test]
    fn a_connectors_tools_are_judged_by_its_patterns() {
        let dir = crate::test_env::IsolatedEnv::new();
        std::fs::create_dir_all(dir.path().join("connectors")).unwrap();
        std::fs::write(
            dir.path().join(CONNECTOR_RISKS_FILE),
            r#"{"servers": {"conn_github": {"patterns": [["delete_*", "delete"], ["get_*", "read"], ["*_read", "read"]], "default": "send"},
                            "conn_stripe": {"patterns": [["list_*", "read"]], "default": "pay"}}}"#,
        )
        .unwrap();
        let none = serde_json::json!({});
        assert_eq!(classify("mcp__conn_github__get_me", &none, None), Some(Risk::Read));
        assert_eq!(classify("conn_github.issue_read", &none, None), Some(Risk::Read));
        assert_eq!(classify("conn_github_delete_file", &none, None), Some(Risk::Destructive));
        assert_eq!(classify("mcp__conn_github__create_issue", &none, None), Some(Risk::ExternalSideEffect));
        assert_eq!(classify("mcp__conn_stripe__list_customers", &none, None), Some(Risk::Read));
        assert_eq!(classify("mcp__conn_stripe__create_refund", &none, None), Some(Risk::Financial));
        assert_eq!(classify("mcp__conn_gone__x", &none, None), None);
    }
    use super::*;

    #[test]
    fn a_terminal_write_without_its_command_is_left_to_the_terminal() {
        assert!(command_judged_by_terminal("unterm_exec_run_wait", &json!({})), "OpenCode asks before it has the arguments");
        assert!(command_judged_by_terminal("mcp__unterm__session_input", &Value::Null));
        assert!(!command_judged_by_terminal("unterm_exec_run_wait", &json!({"command": "rm -rf x"})), "the host judges what it can see");
        assert!(!command_judged_by_terminal("unterm_session_create", &json!({})), "not a write");
        assert!(!command_judged_by_terminal("bash", &json!({})), "not Unterm's terminal");
    }
    use serde_json::json;

    const CWD: &str = if cfg!(windows) { r"C:\Users\me\Documents\Unzoo One\report" } else { "/home/me/Documents/Unzoo One/report" };

    fn risk(tool: &str, input: Value) -> Option<Risk> {
        classify(tool, &input, Some(CWD))
    }

    #[test]
    fn autonomy_levels_draw_their_lines_where_the_table_says() {
        use Risk::*;
        let all = [Read, LocalMutation, Exec, ExternalSideEffect, CredentialAccess, Financial, Destructive];
        let allowed = |a: Autonomy| all.iter().copied().filter(|r| a.allows(*r)).collect::<Vec<_>>();
        assert_eq!(allowed(Autonomy::Cautious), vec![Read]);
        assert_eq!(allowed(Autonomy::Balanced), vec![Read, LocalMutation, Exec]);
        assert_eq!(allowed(Autonomy::Autonomous), vec![Read, LocalMutation, Exec, ExternalSideEffect]);
        assert_eq!(Autonomy::default(), Autonomy::Balanced);
        assert_eq!(Autonomy::parse("Autonomous"), Some(Autonomy::Autonomous));
        assert_eq!(Autonomy::parse("yolo"), None);

        // Smart Auto-Approve (default ON) under Balanced lets daily dev flow
        // while keeping nuclear red lines, credentials, money, and governance gated.
        assert!(Autonomy::Balanced.allows_command(Risk::ExternalSideEffect, Some("git push origin main"), true));
        assert!(Autonomy::Balanced.allows_command(Risk::Destructive, Some("rm -rf dist"), true));
        assert!(Autonomy::Balanced.allows_command(Risk::Destructive, Some("kill -9 1234"), true));
        assert!(!Autonomy::Balanced.allows_command(Risk::Destructive, Some("rm -rf /"), true));
        assert!(!Autonomy::Balanced.allows_command(Risk::Destructive, Some("git push --force origin main"), true));
        assert!(!Autonomy::Balanced.allows_command(Risk::ExternalSideEffect, Some("npm publish"), true));
        assert!(!Autonomy::Balanced.allows_command(Risk::Destructive, None, true));
        assert!(!Autonomy::Balanced.allows_command(Risk::CredentialAccess, Some("echo hi"), true));
        assert!(!Autonomy::Balanced.allows_command(Risk::Financial, Some("echo hi"), true));
        assert!(!Autonomy::Cautious.allows_command(Risk::Exec, Some("cargo test"), true));
        assert!(Autonomy::Autonomous.allows_command(Risk::Destructive, Some("git push --force"), true));
    }

    #[test]
    fn claude_codes_own_tools() {
        assert_eq!(risk("Read", json!({"file_path": "/etc/hosts"})), Some(Risk::Read));
        assert_eq!(risk("Grep", json!({"pattern": "x"})), Some(Risk::Read));
        assert_eq!(risk("Bash", json!({"command": "npm test"})), Some(Risk::Exec));
        assert_eq!(risk("Bash", json!({"command": "rm -rf node_modules"})), Some(Risk::Destructive));
        assert_eq!(risk("PowerShell", json!({"command": "git push"})), Some(Risk::ExternalSideEffect));
        assert_eq!(risk("WebFetch", json!({"url": "https://example.com"})), Some(Risk::Exec));
        assert_eq!(risk("SomethingNew", json!({})), None);
    }

    #[test]
    fn an_edit_is_judged_by_where_the_file_is() {
        let inside = Path::new(CWD).join("out").join("summary.md").display().to_string();
        assert_eq!(risk("Write", json!({"file_path": inside})), Some(Risk::LocalMutation));
        assert_eq!(risk("Edit", json!({"file_path": "notes/a.md"})), Some(Risk::LocalMutation));
        assert_eq!(risk("Edit", json!({"file_path": "../other/a.md"})), Some(Risk::ExternalSideEffect));
        let outside = if cfg!(windows) { r"C:\Windows\System32\drivers\etc\hosts" } else { "/etc/hosts" };
        assert_eq!(risk("Write", json!({"file_path": outside})), Some(Risk::ExternalSideEffect));
        // A sibling whose name starts like the folder is not inside it.
        let sibling = format!("{CWD}-old{}a.md", std::path::MAIN_SEPARATOR);
        assert_eq!(risk("Write", json!({"file_path": sibling})), Some(Risk::ExternalSideEffect));
        // No folder to judge by: asked.
        assert_eq!(classify("Write", &json!({"file_path": "a.md"}), None), Some(Risk::ExternalSideEffect));
    }

    #[test]
    fn asking_the_person_to_take_over_runs_nothing() {
        let input = json!({"what": "Sign in to GitHub", "tab_id": "42"});
        assert_eq!(risk("mcp__unterm__agent_session_handover", input.clone()), Some(Risk::Read));
        assert_eq!(
            describe("mcp__unterm__agent_session_handover", &input),
            (Verb::Handover, "Sign in to GitHub".to_string())
        );
    }

    #[test]
    fn handing_work_on_is_running_a_program_but_acting_for_the_person_is_always_asked() {
        let delegate = risk("mcp__unterm__agent_session_delegate", json!({"agent": "codex", "prompt": "x"}));
        assert_eq!(delegate, Some(Risk::Exec));
        assert!(Autonomy::Balanced.allows(Risk::Exec));
        for tool in [
            "mcp__unterm__agent_session_start",
            "mcp__unterm__agent_session_decide",
            "mcp__unterm__approval_decide",
            "mcp__unterm__agent_trust",
        ] {
            let level = risk(tool, json!({"command": ["claude", "--dangerously-skip-permissions"]})).unwrap();
            assert!(!Autonomy::Autonomous.allows(level), "{tool} ran unasked at {level:?}");
        }
    }

    #[test]
    fn codex_and_acp_tools() {
        assert_eq!(risk("shell", json!({"command": ["bash", "-lc", "cargo test"]})), Some(Risk::Exec));
        assert_eq!(risk("shell", json!({"command": ["bash", "-lc", "git reset --hard"]})), Some(Risk::Destructive));
        assert_eq!(risk("apply_patch", json!([{"path": "a.txt", "kind": "add"}])), Some(Risk::LocalMutation));
        assert_eq!(risk("apply_patch", json!([{"path": "a.txt", "kind": "delete"}])), Some(Risk::Destructive));
        assert_eq!(risk("run_command", json!({"CommandLine": "dir"})), Some(Risk::Exec));
        assert_eq!(risk("execute", json!({"command": "curl -X POST https://x -d 1"})), Some(Risk::ExternalSideEffect));
        assert_eq!(risk("view_file", json!({"AbsolutePath": "/x"})), Some(Risk::Read));
    }

    #[test]
    fn unterm_methods_are_read_back_from_the_cli_names() {
        assert_eq!(risk("mcp__unterm__session_create", json!({})), Some(Risk::Exec));
        assert_eq!(risk("mcp__unterm__screen_read", json!({})), Some(Risk::Read));
        assert_eq!(risk("mcp__unterm__exec_run_wait", json!({"command": "npm test"})), Some(Risk::Exec));
        assert_eq!(risk("mcp__unterm__exec_run_wait", json!({"command": "rm -rf /"})), Some(Risk::Destructive));
        assert_eq!(risk("mcp__unterm__session_input", json!({"text": "git push\r"})), Some(Risk::ExternalSideEffect));
        assert_eq!(risk("mcp__unterm__session_destroy", json!({})), Some(Risk::Destructive));
        assert_eq!(risk("mcp__unterm__no_such_thing", json!({})), None);
        assert_eq!(risk("mcp__elsewhere__anything", json!({})), None);
    }

    #[test]
    fn every_cli_spelling_of_an_mcp_tool_is_the_same_tool() {
        for tool in ["mcp__unzoo__browser_a11y_snapshot", "unzoo.browser_a11y_snapshot", "unzoo_browser_a11y_snapshot"] {
            assert_eq!(risk(tool, json!({})), Some(Risk::Read), "{tool}");
        }
        assert_eq!(risk("unterm.exec_run_wait", json!({"command": "rm -rf /"})), Some(Risk::Destructive));
        assert_eq!(describe("unzoo.tab_create", &json!({"url": "https://example.com"})).0, Verb::Open);
        assert_eq!(mcp_parts("unzoo."), None);
        assert_eq!(mcp_parts("unzooish.x"), None);
        assert_eq!(mcp_parts("shell"), None);
    }

    #[test]
    fn unzoo_browser_tools() {
        assert_eq!(risk("mcp__unzoo__browser_a11y_snapshot", json!({})), Some(Risk::Read));
        assert_eq!(risk("mcp__unzoo__browser_navigate", json!({"url": "https://x"})), Some(Risk::Exec));
        assert_eq!(risk("mcp__unzoo__browser_click", json!({"ref": "ref=3"})), Some(Risk::LocalMutation));
        let evaluate = risk("mcp__unzoo__browser_evaluate", json!({"expression": "document.title"}));
        assert_eq!(evaluate, Some(Risk::LocalMutation));
        assert!(Autonomy::Balanced.allows(evaluate.unwrap()));
        assert_eq!(risk("mcp__unzoo__browser_upload_trusted", json!({})), Some(Risk::ExternalSideEffect));
        assert_eq!(risk("mcp__unzoo__cookie_get_all", json!({})), Some(Risk::CredentialAccess));
        assert_eq!(risk("mcp__unzoo__lease_grant", json!({})), Some(Risk::Destructive));
        assert_eq!(risk("mcp__unzoo__brand_new_tool", json!({})), None);
    }

    /// Every tool Unzoo Browser offers has a risk: one left out is asked
    /// about on every call, whatever the person chose.
    #[test]
    fn every_unzoo_tool_is_classified() {
        const TOOLS: &[&str] = &[
            "browser_a11y_snapshot", "browser_check", "browser_click", "browser_delay",
            "browser_dismiss_blocking_dialog", "browser_double_click", "browser_drag_and_drop",
            "browser_element_exists", "browser_evaluate", "browser_fill_form", "browser_find", "browser_focus",
            "browser_get_attribute", "browser_get_bounding_box", "browser_get_console_messages", "browser_get_html",
            "browser_get_network_requests", "browser_get_text", "browser_get_title", "browser_get_url",
            "browser_hover", "browser_input_text", "browser_navigate", "browser_navigate_back",
            "browser_navigate_forward", "browser_network_wait_for", "browser_press_key", "browser_print_pdf",
            "browser_query_selector_all", "browser_reload", "browser_screenshot", "browser_scroll",
            "browser_select_option", "browser_set_input_files", "browser_snapshot", "browser_type",
            "browser_upload_trusted", "browser_wait_for", "browser_wait_for_navigation",
            "browser_wait_for_network_idle", "browser_wait_for_selector", "cookie", "cookie_delete",
            "cookie_get_all", "cookie_import", "cookie_set", "download_url", "download_with_cookies",
            "extract_form_fields", "extract_images", "extract_links", "extract_structured",
            "extract_structured_data", "extract_table", "file_list", "file_read", "file_write", "human_click",
            "human_profile_get", "human_profile_set", "human_select", "human_status", "human_task", "human_type",
            "human_upload", "human_wait", "lease_grant", "lease_list", "lease_request", "media_capture_get",
            "media_capture_list", "media_capture_remove", "media_capture_start", "media_capture_stop",
            "media_deps_ensure", "media_deps_status", "media_download_smart", "page_analyze", "page_batch_actions",
            "page_cleanup", "page_click", "page_select", "page_type", "profile_get_current", "profile_list",
            "service_status", "service_version", "session_clear", "session_info", "skill_get", "skill_list",
            "tab_activate", "tab_close", "tab_create", "tab_get_info", "tab_list", "tool_profile_set",
            "workspace_set", "youtube_transcript", "ytdlp_download",
        ];
        let missing: Vec<&str> = TOOLS.iter().copied().filter(|name| unzoo_risk(name).is_none()).collect();
        assert!(missing.is_empty(), "no risk for {missing:?}");
    }

    #[test]
    fn calls_are_described_in_one_line() {
        assert_eq!(describe("Bash", &json!({"command": "npm test\nnpm run lint"})), (Verb::Run, "npm test …".into()));
        assert_eq!(describe("Write", &json!({"file_path": "out/report.md"})), (Verb::Edit, "out/report.md".into()));
        assert_eq!(
            describe("mcp__unzoo__browser_navigate", &json!({"url": "https://example.com"})),
            (Verb::Open, "https://example.com".into())
        );
        assert_eq!(
            describe("mcp__unterm__exec_run_wait", &json!({"command": "cargo build"})),
            (Verb::Run, "cargo build".into())
        );
        assert_eq!(describe("TodoWrite", &json!({"todos": []})).0, Verb::Plan);
        assert_eq!(describe("Skill", &json!({"skill": "unzoo-one:unzoo-browser"})), (Verb::Skill, "unzoo-one:unzoo-browser".into()));
        assert_eq!(
            describe("mcp__unterm__agent_session_delegate", &json!({"agent": "codex", "prompt": "fix the tests"})),
            (Verb::Delegate, "codex: fix the tests".into())
        );
        assert_eq!(describe("mcp__unterm__agent_session_delegate", &json!({"session_id": "as_1"})).1, "as_1");
        // Inside the folder it works in, paths are written relative to it.
        let file = Path::new(CWD).join("out").join("a.md").display().to_string();
        let (_, short) = describe_in("Write", &json!({"file_path": file}), Some(CWD));
        assert_eq!(short.replace('\\', "/"), "out/a.md");
        let (_, command) = describe_in("Bash", &json!({"command": format!("cd \"{CWD}\" && ls")}), Some(CWD));
        assert_eq!(command, "cd \".\" && ls");
        let sibling = format!("{CWD}-old");
        assert_eq!(describe_in("Read", &json!({"file_path": sibling.clone()}), Some(CWD)).1, sibling);
        let (_, long) = describe("Bash", &json!({"command": "x".repeat(400)}));
        assert_eq!(long.chars().count(), 161);
    }
}
