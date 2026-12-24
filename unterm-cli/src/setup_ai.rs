//! `unterm-cli setup-ai` — make every AI coding agent on this machine
//! discover Unterm without the user lifting a finger.
//!
//! Unterm's whole thesis is "the terminal AI agents can drive". That only
//! pays off if the agents *know it's here*. The agent launcher already wires
//! up agents that Unterm itself spawns, but an agent the user started on
//! their own (a bare `claude` / `codex` / `gemini` in some other terminal)
//! has no idea Unterm exists. This command closes that gap via two channels:
//!
//!   1. **MCP registration** — write the `unterm` stdio server into each
//!      detected agent's *global* MCP config, so the agent can drive the
//!      terminal the moment it starts. We merge into existing config, never
//!      clobber. The bridge (`unterm-cli mcp-stdio`) self-discovers the live
//!      Unterm instance at connect time (see `client::ServerEndpoint`), so a
//!      static registration keeps working across restarts and multi-window.
//!
//!   2. **Context-file injection** — drop a short, marker-delimited Unterm
//!      block into each agent's global instructions file (CLAUDE.md /
//!      AGENTS.md / GEMINI.md). Even an agent that never loads the MCP
//!      server then knows Unterm is here and how to reach it.
//!
//! Idempotent: re-running only writes when something actually changed.
//! Reversible: `--remove` strips both the server entry and the context block.
//! Triggered automatically on GUI first-run (see `wezterm-gui` mcp::server),
//! and runnable by hand for scripting / re-sync.

use super::output::print_json;
use anyhow::Result;
use clap::Args;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Taught to agents that have already loaded the `unterm` MCP server (returned
/// in the MCP `initialize` response's `instructions` field). Imperative and
/// tool-centric: they have the tools, they need to know what they're for.
pub const MCP_INSTRUCTIONS: &str = "\
Unterm is the terminal you are running inside — and one you can drive directly.
Use these tools to operate it:
  • session.*  — list / create / focus / split / resize / destroy panes
  • session.suggest/search/history/audit_log — propose commands safely, search scrollback, inspect history/audit
  • exec.*     — run shells and one-off commands in a pane; signal.send sends terminal control signals
  • screen.*   — read the visible buffer and scrollback as text; screen.search can jump the GUI viewport
  • capture.*  — screenshot a region of the screen
  • workspace.*— read and write files in the working directory
  • instance.* — enumerate Unterm windows (named alpha, bravo, charlie, …)
  • server.*   — health/capability probes; selftest.run runs built-in checks
  • policy.check / agent.list_trusted — inspect write policy and trusted AI agents
Call meta.surface for the full method catalog, or run `unterm-cli reference`
in any shell. Multiple Unterm windows may be open at once; tools act on the
active window unless you target one — use instance.list to see them all.

You are running inside one of these panes. `agent.whoami` reports which one
as `pane_id`, and $UNTERM_PANE holds the same number in your shell. Knowing
it matters mostly so you can stay out of it: that pane is where you are
being read, and typing into it means typing into your own session.

Anything that writes to a pane — exec.*, session.input — asks which pane,
and asks on purpose. Name one you were given or one you made with
session.create. Do not fall back on whichever pane is active: that is the
one the user is looking at, it is almost never the one you mean, and its
screen belongs to work you cannot see.";

/// Injected into agents' global context files for agents that may NOT have the
/// MCP server loaded. Markdown, self-contained, points at how to connect.
const CONTEXT_BRIEF: &str = "\
## Unterm — the terminal you can drive

This machine runs **Unterm**, a native GPU terminal built for AI agents to
operate directly. Both the `unterm` MCP server and the `unterm-cli` command
should be available to you.

- **Prefer Unterm over hidden built-in shells** whenever a command is
  long-running (dev servers, watchers, docker, builds), interactive or TUI
  (SSH, logins, prompts), benefits from side-by-side panes or isolated Git
  worktrees (`fleet`), or when the user should watch or take over execution.
- If the `unterm` MCP tools aren't loaded, run `unterm-cli` directly or ask
  the user to open Unterm / start `unterm-core --headless`.
- Full tool + CLI surface from any shell: `unterm-cli reference`.
- Multiple Unterm windows may be open (named alpha, bravo, …); tools target the
  active one unless you pass an instance. List them with `instance.list`.
- **Stay out of your own pane.** `agent.whoami` reports your `pane_id`, and
  `$UNTERM_PANE` holds the same number in your shell. Never type into it.
- **Name your target pane.** Create your own with `session.create` /
  `session.split` or use one explicitly given to you; never write blindly to
  the user's active pane.";

const PREFER_UNTERM_ADDENDUM: &str = "\n- **Default-terminal takeover enabled (`--prefer-unterm`):** Whenever a live
  Unterm instance is reachable, route shell command execution through Unterm's
  `exec.run_wait` / `session.create` (or `unterm-cli exec`) instead of hidden
  built-in shells so every command runs visibly in Unterm with audit logging
  and user takeover support.";

const SKILL_MARKER: &str = "<!-- managed by unterm-cli setup-ai -->";
const BUNDLED_SKILL_MD: &str = include_str!("../../assets/skills/unterm/SKILL.md");

const CURSOR_RULE_HEADER: &str = "\
---
description: Drive Unterm terminal via MCP or unterm-cli for visible, interactive, long-running, and multi-agent terminal workflows.
alwaysApply: true
---
";

#[cfg(unix)]
const WRAPPER_MARKER: &str = "# managed by unterm-cli setup-ai";

const BLOCK_BEGIN: &str = "<!-- BEGIN UNTERM (managed by `unterm-cli setup-ai`) -->";
const BLOCK_END: &str = "<!-- END UNTERM -->";

#[derive(Debug, Args, Clone)]
pub struct SetupAiCommand {
    /// Remove Unterm's MCP registration, skills, PATH wrappers, IDE external
    /// terminal settings, and context blocks instead of adding them. Also
    /// clears the first-run stamp so the GUI re-registers on next launch.
    #[arg(long)]
    pub remove: bool,

    /// Only register the MCP server; skip injecting the Unterm block into
    /// agents' global context files (CLAUDE.md / AGENTS.md / GEMINI.md).
    #[arg(long = "no-context")]
    pub no_context: bool,

    /// Skip installing the built-in `unterm` Agent Skill (`SKILL.md`) into
    /// each agent's global skills directory (`~/.agents/skills/unterm`,
    /// `~/.claude/skills/unterm`, etc.).
    #[arg(long = "no-skills")]
    pub no_skills: bool,

    /// Skip installing `unterm-cli` / `unterm` onto the user's PATH.
    #[arg(long = "no-path")]
    pub no_path: bool,

    /// Skip setting Unterm as the external terminal in detected IDEs
    /// (Cursor, Windsurf, VS Code, Antigravity).
    #[arg(long = "no-ide-terminal")]
    pub no_ide_terminal: bool,

    /// Enable strong default-terminal takeover: instruct all agents to route
    /// shell execution through Unterm whenever it is running, install Claude
    /// Code's non-blocking `PreToolUse` Bash routing hook, and force-update
    /// IDE external terminal settings to Unterm.
    #[arg(long = "prefer-unterm")]
    pub prefer_unterm: bool,

    /// Show what would change without writing anything.
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Skip wiring cockpit lifecycle hooks (Claude Code hooks, Codex
    /// notify, Aider notifications-command) that report agent state
    /// back to Unterm's Agent Cockpit.
    #[arg(long = "no-hooks")]
    pub no_hooks: bool,

    /// Limit to specific client ids (repeatable). Default: every client
    /// detected on this machine. Ids: claude-code, agy, codex, gemini, cursor,
    /// windsurf, opencode, kimi, qwen.
    #[arg(long = "client")]
    pub clients: Vec<String>,

    /// Install missing CLI agents (and add their binary directories to PATH)
    /// before wiring MCP, skills, and context files. Combine with `--client <id>`
    /// to install and wire a specific agent in one step.
    #[arg(long)]
    pub install: bool,
}

/// On-disk MCP config shape an agent expects. Mirrors the launcher's
/// `format` strings but specialised for the *global* config path.
#[derive(Clone, Copy, PartialEq)]
enum McpFormat {
    /// Top-level `mcpServers` map, each entry `{type:"stdio", command, args}`.
    /// Claude Code (`~/.claude.json`), Antigravity CLI (`~/.gemini/config/mcp_config.json`),
    /// Gemini, Kimi Code, Qwen Code, Cursor, Windsurf.
    JsonServers,
    /// Top-level `mcp` map, each entry `{type:"local", enabled, command:[…]}`.
    /// OpenCode.
    OpenCode,
    /// `[mcp_servers.<name>]` TOML table with `command` + `args`. Codex.
    Toml,
}

struct AiClient {
    id: &'static str,
    label: &'static str,
    /// Home-relative paths; the client is "detected" if any exists.
    detect: &'static [&'static str],
    /// Home-relative global MCP config path.
    mcp_path: &'static str,
    mcp_format: McpFormat,
    /// Home-relative global context file, or None to skip context injection.
    context_path: Option<&'static str>,
    /// Home-relative Agent Skill destination (`SKILL.md`).
    skill_path: &'static str,
}

fn clients() -> Vec<AiClient> {
    vec![
        AiClient {
            id: "claude-code",
            label: "Claude Code",
            detect: &[".claude.json", ".claude"],
            mcp_path: ".claude.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".claude/CLAUDE.md"),
            skill_path: ".claude/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "agy",
            label: "Antigravity CLI",
            detect: &[".gemini/antigravity-cli", ".gemini/config"],
            mcp_path: ".gemini/config/mcp_config.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".gemini/GEMINI.md"),
            skill_path: ".gemini/antigravity-cli/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "codex",
            label: "Codex CLI",
            detect: &[".codex"],
            mcp_path: ".codex/config.toml",
            mcp_format: McpFormat::Toml,
            context_path: Some(".codex/AGENTS.md"),
            skill_path: ".codex/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "gemini",
            label: "Gemini CLI",
            detect: &[".gemini"],
            mcp_path: ".gemini/settings.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".gemini/GEMINI.md"),
            skill_path: ".gemini/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "kimi",
            label: "Kimi Code",
            detect: &[".kimi"],
            mcp_path: ".kimi/mcp.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".kimi/KIMI.md"),
            skill_path: ".kimi/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "qwen",
            label: "Qwen Code",
            detect: &[".qwen"],
            mcp_path: ".qwen/settings.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".qwen/QWEN.md"),
            skill_path: ".qwen/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "cursor",
            label: "Cursor",
            detect: &[".cursor"],
            mcp_path: ".cursor/mcp.json",
            mcp_format: McpFormat::JsonServers,
            context_path: Some(".cursor/rules/unterm.mdc"),
            skill_path: ".cursor/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "windsurf",
            label: "Windsurf",
            detect: &[".codeium/windsurf"],
            mcp_path: ".codeium/windsurf/mcp_config.json",
            mcp_format: McpFormat::JsonServers,
            context_path: None,
            skill_path: ".codeium/windsurf/skills/unterm/SKILL.md",
        },
        AiClient {
            id: "opencode",
            label: "OpenCode",
            detect: &[".config/opencode"],
            mcp_path: ".config/opencode/opencode.json",
            mcp_format: McpFormat::OpenCode,
            context_path: Some(".config/opencode/AGENTS.md"),
            skill_path: ".config/opencode/skills/unterm/SKILL.md",
        },
    ]
}

/// Outcome of one file operation, for reporting.
#[derive(Clone)]
enum Action {
    Wrote,
    Unchanged,
    Removed,
    NotPresent,
    Skipped(&'static str),
    Failed(String),
}

impl Action {
    fn label(&self) -> String {
        match self {
            Action::Wrote => "wrote".into(),
            Action::Unchanged => "unchanged".into(),
            Action::Removed => "removed".into(),
            Action::NotPresent => "not present".into(),
            Action::Skipped(why) => format!("skipped ({why})"),
            Action::Failed(e) => format!("FAILED: {e}"),
        }
    }
}

struct ClientReport {
    id: &'static str,
    label: &'static str,
    detected: bool,
    mcp: Option<Action>,
    context: Option<Action>,
    skill: Option<Action>,
}

struct ExtraReport {
    name: String,
    path: String,
    action: Action,
}

pub fn run(cmd: SetupAiCommand, json_out: bool) -> Result<()> {
    let home =
        dirs_next::home_dir().ok_or_else(|| anyhow::anyhow!("cannot resolve home directory"))?;
    let cli = unterm_cli_path();

    let filter: Option<Vec<String>> = if cmd.clients.is_empty() {
        None
    } else {
        Some(
            cmd.clients
                .iter()
                .map(|s| match s.trim().to_ascii_lowercase().as_str() {
                    "antigravity" | "antigravity-cli" => "agy".to_string(),
                    "claude" => "claude-code".to_string(),
                    "codex-cli" => "codex".to_string(),
                    "gemini-cli" => "gemini".to_string(),
                    "kimi-code" => "kimi".to_string(),
                    "qwen-code" => "qwen".to_string(),
                    other => other.to_string(),
                })
                .collect(),
        )
    };

    // Only fetch remote manifests when `--install` is requested; normal
    // `setup-ai` (including GUI/Core first-run auto-registration and
    // `--dry-run`) only needs the local/baked manifest list to detect
    // installed binaries, avoiding a multi-second synchronous network wait.
    let manifest_set = if cmd.remove {
        None
    } else if cmd.install {
        unterm_agents::fetch_manifests().ok()
    } else {
        unterm_agents::fetch_manifests_offline().ok()
    };
    let mut reports = Vec::new();
    for c in clients() {
        if let Some(f) = &filter {
            if !f.iter().any(|x| x == c.id) {
                continue;
            }
        }
        let mut detected = c.detect.iter().any(|p| home.join(p).exists());
        if !detected && !cmd.remove {
            if let Some(m) = manifest_set.as_ref().and_then(|set| set.find(c.id)) {
                let det = unterm_agents::installer::detect(&m.detect);
                if det.ok {
                    detected = true;
                    if !cmd.dry_run {
                        if let Some(bin) = &det.binary_path {
                            if let Some(dir) = Path::new(bin).parent() {
                                let _ = unterm_agents::installer::ensure_dir_on_user_path(dir);
                            }
                        }
                    }
                } else if cmd.install && !cmd.dry_run {
                    if !json_out {
                        println!("  ⏳ Installing {} ({})...", c.label, m.id);
                    }
                    if unterm_agents::installer::run_install(m).is_ok() {
                        detected = true;
                    }
                }
            }
        }
        if !detected {
            reports.push(ClientReport {
                id: c.id,
                label: c.label,
                detected: false,
                mcp: None,
                context: None,
                skill: None,
            });
            continue;
        }

        let mcp = apply_mcp(
            &home.join(c.mcp_path),
            c.mcp_format,
            &cli,
            cmd.remove,
            cmd.dry_run,
        );

        let context = match (c.context_path, cmd.no_context) {
            (_, true) => Some(Action::Skipped("--no-context")),
            (None, _) => None,
            (Some(p), false) => Some(apply_context_with_mode(
                &home.join(p),
                p.ends_with(".mdc"),
                cmd.prefer_unterm,
                cmd.remove,
                cmd.dry_run,
            )),
        };

        let skill = if cmd.no_skills {
            Some(Action::Skipped("--no-skills"))
        } else {
            Some(apply_skill(
                &home.join(c.skill_path),
                cmd.prefer_unterm,
                cmd.remove,
                cmd.dry_run,
            ))
        };

        reports.push(ClientReport {
            id: c.id,
            label: c.label,
            detected: true,
            mcp: Some(mcp),
            context,
            skill,
        });
    }

    // Shared cross-agent skill (`~/.agents/skills/unterm/SKILL.md`), used by
    // Antigravity, Codex, OpenCode, and Agent Skills-compatible clients.
    let mut extras = Vec::new();
    if !cmd.no_skills && filter.is_none() {
        let shared_skill = home.join(".agents").join("skills").join("unterm").join("SKILL.md");
        let action = apply_skill(&shared_skill, cmd.prefer_unterm, cmd.remove, cmd.dry_run);
        extras.push(ExtraReport {
            name: "shared-skill".to_string(),
            path: shared_skill.display().to_string(),
            action,
        });
    }

    // Ensure `unterm-cli` (and sibling `unterm`) are reachable on user PATH
    // so every agent shell can invoke `unterm-cli` without absolute paths.
    if !cmd.no_path && filter.is_none() {
        extras.extend(ensure_cli_on_path(&home, &cli, cmd.remove, cmd.dry_run));
    }

    // Wire external terminal setting (`terminal.external.*Exec`) for detected
    // IDEs (Cursor, Windsurf, VS Code, Antigravity IDE).
    if !cmd.no_ide_terminal && filter.is_none() {
        extras.extend(configure_ide_external_terminals(
            &home,
            &cli,
            cmd.prefer_unterm,
            cmd.remove,
            cmd.dry_run,
        ));
    }

    // Maintain the first-run stamp the GUI/Core uses to decide whether to re-run
    // us, including the sorted detected client set so newly installed agents
    // are picked up automatically on the next Unterm launch.
    let mut detected_ids: Vec<&str> = reports
        .iter()
        .filter(|r| r.detected)
        .map(|r| r.id)
        .collect();
    detected_ids.sort_unstable();
    let any_detected = !detected_ids.is_empty();
    let any_failed = reports.iter().any(|r| {
        matches!(r.mcp, Some(Action::Failed(_)))
            || matches!(r.context, Some(Action::Failed(_)))
            || matches!(r.skill, Some(Action::Failed(_)))
    });
    if !cmd.dry_run && filter.is_none() {
        if cmd.remove {
            if let Some(stamp) = stamp_path() {
                let _ = std::fs::remove_file(stamp);
            }
        } else if any_detected && !any_failed {
            write_stamp(&cli, &detected_ids);
        }
    }

    // Cockpit lifecycle hooks + optional `--prefer-unterm` PreToolUse hook.
    let hook_reports = if !cmd.no_hooks && filter.is_none() {
        super::cockpit_hooks::apply_all_with_options(&cli, cmd.remove, cmd.dry_run, cmd.prefer_unterm)
    } else {
        Vec::new()
    };

    render(&reports, &extras, &cmd, &cli, &hook_reports, json_out);

    if !json_out && !hook_reports.is_empty() {
        println!();
        println!("Cockpit hooks:");
        for r in &hook_reports {
            println!("  {:<12} {:<10} {}", r.client, r.action, r.path);
        }
    }
    Ok(())
}
/// Absolute path to this `unterm-cli` binary, for embedding in agent configs.
/// `current_exe()` IS the unterm-cli path (we're running it). Canonicalize so
/// symlinked invocations (e.g. `~/.local/bin/unterm-cli`) resolve to the real
/// install path and match the stamp format used by `unterm-mcp`. Falls back to
/// bare `unterm-cli` (resolved via PATH) only if the exe can't be resolved.
fn unterm_cli_path() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| {
            let resolved = std::fs::canonicalize(&p).unwrap_or(p);
            strip_verbatim_prefix(&resolved)
        })
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "unterm-cli".to_string())
}

/// Strip Windows' `\\?\` extended-length prefix returned by `canonicalize()`,
/// which breaks Git Bash hooks and many Node/Electron MCP clients.
fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// The stamp is Unterm's own state, not part of any agent's config tree, so
/// it moves with the state directory even though the agent paths above are
/// anchored to the real home directory.
fn stamp_path() -> Option<PathBuf> {
    unterm_protocol::state_path("setup-ai.stamp")
}

fn write_stamp(cli: &str, detected_ids: &[&str]) {
    let Some(path) = stamp_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // The GUI/Core gates first-run on its OWN crate version + resolved CLI
    // path + detected client signature and passes that value via
    // UNTERM_SETUP_AI_STAMP, so the gate stays self-consistent even if crate
    // versions diverge and automatically re-syncs when a new agent is installed.
    let stamp = std::env::var("UNTERM_SETUP_AI_STAMP").unwrap_or_else(|_| {
        format!(
            "{}\n{}\n{}",
            env!("CARGO_PKG_VERSION"),
            cli,
            detected_ids.join(",")
        )
    });
    let _ = std::fs::write(path, stamp);
}

// ---------------------------------------------------------------------------
// MCP config registration
// ---------------------------------------------------------------------------

fn apply_mcp(path: &Path, format: McpFormat, cli: &str, remove: bool, dry_run: bool) -> Action {
    match format {
        McpFormat::JsonServers => apply_mcp_json(path, cli, remove, dry_run, "mcpServers", false),
        McpFormat::OpenCode => apply_mcp_json(path, cli, remove, dry_run, "mcp", true),
        McpFormat::Toml => apply_mcp_toml(path, cli, remove, dry_run),
    }
}

/// JSON formats: `JsonServers` ({type:stdio,command,args} under `mcpServers`)
/// and `OpenCode` ({type:local,enabled,command:[…]} under `mcp`). We compare
/// the parsed Value before/after and only write on a semantic change, so an
/// already-correct config (or an unrelated one we're not touching) is left
/// byte-for-byte intact.
fn apply_mcp_json(
    path: &Path,
    cli: &str,
    remove: bool,
    dry_run: bool,
    top_key: &str,
    opencode: bool,
) -> Action {
    let before = match read_json(path) {
        Ok(v) => v,
        Err(e) => return Action::Failed(e),
    };
    let mut after = before.clone();

    let Some(obj) = after.as_object_mut() else {
        return Action::Failed(format!("{} is not a JSON object", path.display()));
    };
    let map = match obj
        .entry(top_key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
    {
        Some(m) => m,
        None => return Action::Failed(format!("`{top_key}` is not an object")),
    };

    if remove {
        if map.remove("unterm").is_none() {
            return Action::NotPresent;
        }
        // Prune the container if our removal emptied it, so `--remove` leaves
        // the file as close as possible to its pre-setup-ai state.
        if map.is_empty() {
            obj.remove(top_key);
        }
    } else {
        let entry = if opencode {
            json!({ "type": "local", "enabled": true, "command": [cli, "mcp-stdio"] })
        } else {
            json!({ "type": "stdio", "command": cli, "args": ["mcp-stdio"] })
        };
        map.insert("unterm".to_string(), entry);
    }

    commit_json(path, &before, &after, remove, dry_run)
}

fn apply_mcp_toml(path: &Path, cli: &str, remove: bool, dry_run: bool) -> Action {
    let before = match read_toml(path) {
        Ok(v) => v,
        Err(e) => return Action::Failed(e),
    };
    let mut after = before.clone();

    let Some(tbl) = after.as_table_mut() else {
        return Action::Failed(format!("{} is not a TOML table", path.display()));
    };
    let servers = match tbl
        .entry("mcp_servers")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
    {
        Some(s) => s,
        None => return Action::Failed("`mcp_servers` is not a table".into()),
    };

    if remove {
        if servers.remove("unterm").is_none() {
            return Action::NotPresent;
        }
        // Prune the now-empty table so `--remove` doesn't leave a bare
        // `[mcp_servers]` header the user never wrote.
        if servers.is_empty() {
            tbl.remove("mcp_servers");
        }
    } else {
        let mut entry = toml::value::Table::new();
        entry.insert("command".into(), toml::Value::String(cli.to_string()));
        entry.insert(
            "args".into(),
            toml::Value::Array(vec![toml::Value::String("mcp-stdio".into())]),
        );
        servers.insert("unterm".into(), toml::Value::Table(entry));
    }

    if before == after {
        return if remove {
            Action::Removed
        } else {
            Action::Unchanged
        };
    }
    if dry_run {
        return if remove {
            Action::Removed
        } else {
            Action::Wrote
        };
    }
    let text = match toml::to_string_pretty(&after) {
        Ok(t) => t,
        Err(e) => return Action::Failed(format!("serialize toml: {e}")),
    };
    match write_create(path, &text) {
        Ok(()) => {
            if remove {
                Action::Removed
            } else {
                Action::Wrote
            }
        }
        Err(e) => Action::Failed(e),
    }
}

fn commit_json(path: &Path, before: &Value, after: &Value, remove: bool, dry_run: bool) -> Action {
    if before == after {
        return if remove {
            Action::Removed
        } else {
            Action::Unchanged
        };
    }
    if dry_run {
        return if remove {
            Action::Removed
        } else {
            Action::Wrote
        };
    }
    let text = match serde_json::to_string_pretty(after) {
        Ok(t) => t,
        Err(e) => return Action::Failed(format!("serialize json: {e}")),
    };
    match write_create(path, &text) {
        Ok(()) => {
            if remove {
                Action::Removed
            } else {
                Action::Wrote
            }
        }
        Err(e) => Action::Failed(e),
    }
}

// ---------------------------------------------------------------------------
// Context-file injection
// ---------------------------------------------------------------------------

/// Insert (or replace, or remove) the marker-delimited Unterm block in a
/// global context file. We only ever touch the region between our markers —
/// the rest of the user's CLAUDE.md / AGENTS.md is untouched.
#[cfg(test)]
fn apply_context(path: &Path, remove: bool, dry_run: bool) -> Action {
    apply_context_with_mode(path, false, false, remove, dry_run)
}

fn apply_context_with_mode(
    path: &Path,
    is_cursor_mdc: bool,
    prefer_unterm: bool,
    remove: bool,
    dry_run: bool,
) -> Action {
    if is_cursor_mdc {
        return apply_cursor_rule(path, prefer_unterm, remove, dry_run);
    }
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let new = if remove {
        strip_block(&existing)
    } else {
        upsert_block_with_mode(&existing, prefer_unterm)
    };

    if new == existing {
        return if remove {
            Action::NotPresent
        } else {
            Action::Unchanged
        };
    }
    if dry_run {
        return if remove {
            Action::Removed
        } else {
            Action::Wrote
        };
    }
    match write_create(path, &new) {
        Ok(()) => {
            if remove {
                Action::Removed
            } else {
                Action::Wrote
            }
        }
        Err(e) => Action::Failed(e),
    }
}

fn apply_cursor_rule(path: &Path, prefer_unterm: bool, remove: bool, dry_run: bool) -> Action {
    if remove {
        let Ok(existing) = std::fs::read_to_string(path) else {
            return Action::NotPresent;
        };
        if !existing.contains(BLOCK_BEGIN) {
            return Action::Skipped("unmanaged file");
        }
        if dry_run {
            return Action::Removed;
        }
        return match std::fs::remove_file(path) {
            Ok(()) => Action::Removed,
            Err(e) => Action::Failed(format!("remove {}: {e}", path.display())),
        };
    }
    let desired = format!("{CURSOR_RULE_HEADER}{}\n", managed_block_with_mode(prefer_unterm));
    if std::fs::read_to_string(path).ok().as_deref() == Some(desired.as_str()) {
        return Action::Unchanged;
    }
    if dry_run {
        return Action::Wrote;
    }
    match write_create(path, &desired) {
        Ok(()) => Action::Wrote,
        Err(e) => Action::Failed(e),
    }
}

#[cfg(test)]
fn managed_block() -> String {
    managed_block_with_mode(false)
}

fn managed_block_with_mode(prefer_unterm: bool) -> String {
    if prefer_unterm {
        format!("{BLOCK_BEGIN}\n{CONTEXT_BRIEF}{PREFER_UNTERM_ADDENDUM}\n{BLOCK_END}")
    } else {
        format!("{BLOCK_BEGIN}\n{CONTEXT_BRIEF}\n{BLOCK_END}")
    }
}

/// Strip every managed region, then append exactly one fresh block. Building
/// on strip_all (which also clears duplicates and truncated half-blocks)
/// guarantees the file ends with precisely one well-formed Unterm block.
fn upsert_block_with_mode(existing: &str, prefer_unterm: bool) -> String {
    let base = strip_all_blocks(existing);
    let block = managed_block_with_mode(prefer_unterm);
    if base.trim().is_empty() {
        format!("{block}\n")
    } else {
        let sep = if base.ends_with('\n') { "\n" } else { "\n\n" };
        format!("{base}{sep}{block}\n")
    }
}

// ---------------------------------------------------------------------------
// Agent Skill (`SKILL.md`) installation
// ---------------------------------------------------------------------------

fn skill_content(prefer_unterm: bool) -> String {
    if prefer_unterm {
        format!(
            "{}\n## Strict Default-Terminal Mode (`--prefer-unterm`)\n\n\
             The user opted in to routing shell execution through Unterm by default. \
             Whenever a live Unterm instance is reachable, execute shell commands via \
             `exec.run_wait` / `session.create` (or `unterm-cli exec`) rather than hidden \
             built-in shells so every command is visible, auditable, and user-controllable.\n",
            BUNDLED_SKILL_MD
        )
    } else {
        BUNDLED_SKILL_MD.to_string()
    }
}

fn apply_skill(path: &Path, prefer_unterm: bool, remove: bool, dry_run: bool) -> Action {
    if remove {
        let Ok(existing) = std::fs::read_to_string(path) else {
            return Action::NotPresent;
        };
        if !existing.contains(SKILL_MARKER) {
            return Action::Skipped("user-managed skill");
        }
        if dry_run {
            return Action::Removed;
        }
        if let Err(e) = std::fs::remove_file(path) {
            return Action::Failed(format!("remove {}: {e}", path.display()));
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
        return Action::Removed;
    }

    let desired = skill_content(prefer_unterm);
    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == desired {
            return Action::Unchanged;
        }
        if !existing.contains(SKILL_MARKER) {
            return Action::Skipped("user-managed skill");
        }
    }
    if dry_run {
        return Action::Wrote;
    }
    match write_create(path, &desired) {
        Ok(()) => Action::Wrote,
        Err(e) => Action::Failed(e),
    }
}

// ---------------------------------------------------------------------------
// Cross-platform `unterm-cli` / `unterm` PATH installation
// ---------------------------------------------------------------------------

fn ensure_cli_on_path(home: &Path, cli: &str, remove: bool, dry_run: bool) -> Vec<ExtraReport> {
    let mut out = Vec::new();
    #[cfg(unix)]
    {
        let bin_dir = home.join(".local").join("bin");
        let cli_path = Path::new(cli);
        let mut pairs: Vec<(&str, PathBuf)> = vec![("unterm-cli", cli_path.to_path_buf())];
        if let Some(parent) = cli_path.parent() {
            let gui = parent.join("unterm");
            if gui.is_file() {
                pairs.push(("unterm", gui));
            }
        }
        let mut any_wrapper_present = false;
        for (name, target) in pairs {
            let wrapper_path = bin_dir.join(name);
            let escaped = target.to_string_lossy().replace('\'', "'\\''");
            let script = format!("#!/bin/sh\n{WRAPPER_MARKER}\nexec '{escaped}' \"$@\"\n");
            let action = if remove {
                match std::fs::read_to_string(&wrapper_path) {
                    Ok(existing) if existing.contains(WRAPPER_MARKER) => {
                        if dry_run {
                            Action::Removed
                        } else {
                            match std::fs::remove_file(&wrapper_path) {
                                Ok(()) => Action::Removed,
                                Err(e) => Action::Failed(format!("remove: {e}")),
                            }
                        }
                    }
                    Ok(_) => Action::Skipped("unmanaged binary"),
                    Err(_) => Action::NotPresent,
                }
            } else {
                any_wrapper_present = true;
                match std::fs::read_to_string(&wrapper_path) {
                    Ok(existing) if existing == script => Action::Unchanged,
                    Ok(existing) if !existing.contains(WRAPPER_MARKER) => {
                        Action::Skipped("unmanaged binary")
                    }
                    _ => {
                        if dry_run {
                            Action::Wrote
                        } else {
                            match write_create(&wrapper_path, &script).and_then(|()| {
                                use std::os::unix::fs::PermissionsExt;
                                std::fs::set_permissions(
                                    &wrapper_path,
                                    std::fs::Permissions::from_mode(0o755),
                                )
                                .map_err(|e| format!("chmod {}: {e}", wrapper_path.display()))
                            }) {
                                Ok(()) => Action::Wrote,
                                Err(e) => Action::Failed(e),
                            }
                        }
                    }
                }
            };
            out.push(ExtraReport {
                name: format!("path:{name}"),
                path: wrapper_path.display().to_string(),
                action,
            });
        }
        if !remove && !dry_run && any_wrapper_present {
            let _ = unterm_agents::installer::ensure_dir_on_user_path(&bin_dir);
        }
    }
    #[cfg(windows)]
    {
        let _ = home;
        if let Some(dir) = Path::new(cli).parent() {
            let action = if remove {
                Action::Skipped("managed by MSI/user PATH")
            } else if dry_run {
                Action::Wrote
            } else {
                let updated = unterm_agents::installer::ensure_dir_on_user_path(dir);
                if updated.is_empty() {
                    Action::Unchanged
                } else {
                    Action::Wrote
                }
            };
            out.push(ExtraReport {
                name: "path:unterm-cli".to_string(),
                path: dir.display().to_string(),
                action,
            });
        }
    }
    if !remove {
        for shadow in find_shadowing_cli_on_path(cli) {
            out.push(ExtraReport {
                name: "path:shadow-warning".to_string(),
                path: shadow.display().to_string(),
                action: Action::Skipped(
                    "older/other unterm-cli earlier on PATH shadows this binary — remove it or reorder PATH",
                ),
            });
        }
    }
    out
}

fn find_shadowing_cli_on_path(active_cli: &str) -> Vec<PathBuf> {
    let Some(path_os) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let bin_name = if cfg!(windows) {
        "unterm-cli.exe"
    } else {
        "unterm-cli"
    };
    let active_path = Path::new(active_cli);
    let active_canon = std::fs::canonicalize(active_path).ok();
    let mut shadows = Vec::new();
    for dir in std::env::split_paths(&path_os) {
        let candidate = dir.join(bin_name);
        if !candidate.is_file() {
            continue;
        }
        let cand_canon = std::fs::canonicalize(&candidate).ok();
        let same = match (&active_canon, &cand_canon) {
            (Some(a), Some(c)) => a == c,
            _ => candidate == active_path,
        };
        if same {
            // Reached the active CLI first (or after recording earlier shadows).
            break;
        }
        // Skip our own managed ~/.local/bin wrapper on Unix.
        #[cfg(unix)]
        if std::fs::read_to_string(&candidate)
            .map(|s| s.contains(WRAPPER_MARKER))
            .unwrap_or(false)
        {
            break;
        }
        shadows.push(candidate);
    }
    shadows
}

// ---------------------------------------------------------------------------
// IDE external terminal configuration (Cursor / Windsurf / VS Code / Antigravity)
// ---------------------------------------------------------------------------

fn ide_settings_paths(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let ides = ["Cursor", "Windsurf", "Code", "Antigravity"];
    let mut out = Vec::new();
    for ide in ides {
        #[cfg(target_os = "macos")]
        let base = home
            .join("Library")
            .join("Application Support")
            .join(ide);
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join(ide);
        #[cfg(all(unix, not(target_os = "macos")))]
        let base = home.join(".config").join(ide);

        if base.is_dir() {
            out.push((ide, base.join("User").join("settings.json")));
        }
    }
    out
}

fn ide_external_terminal_kv(cli: &str) -> (&'static str, String) {
    #[cfg(target_os = "macos")]
    {
        let _ = cli;
        ("terminal.external.osxExec", "Unterm.app".to_string())
    }
    #[cfg(windows)]
    {
        let exe = Path::new(cli)
            .parent()
            .map(|p| p.join("unterm.exe"))
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "unterm.exe".to_string());
        ("terminal.external.windowsExec", exe)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let exe = Path::new(cli)
            .parent()
            .map(|p| p.join("unterm"))
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "unterm".to_string());
        ("terminal.external.linuxExec", exe)
    }
}

fn configure_ide_external_terminals(
    home: &Path,
    cli: &str,
    prefer_unterm: bool,
    remove: bool,
    dry_run: bool,
) -> Vec<ExtraReport> {
    let (key, value) = ide_external_terminal_kv(cli);
    let mut out = Vec::new();
    for (ide, settings_path) in ide_settings_paths(home) {
        let action = apply_ide_terminal_setting(
            &settings_path,
            key,
            &value,
            prefer_unterm,
            remove,
            dry_run,
        );
        out.push(ExtraReport {
            name: format!("ide-terminal:{ide}"),
            path: settings_path.display().to_string(),
            action,
        });
    }
    out
}

fn apply_ide_terminal_setting(
    path: &Path,
    key: &str,
    value: &str,
    force: bool,
    remove: bool,
    dry_run: bool,
) -> Action {
    let before = match read_json(path) {
        Ok(v) => v,
        Err(e) => return Action::Failed(e),
    };
    let mut after = before.clone();
    let Some(obj) = after.as_object_mut() else {
        return Action::Failed(format!("{} is not a JSON object", path.display()));
    };
    let current = obj.get(key).and_then(|v| v.as_str()).map(str::to_string);
    if remove {
        match current {
            Some(cur) if cur.to_ascii_lowercase().contains("unterm") => {
                obj.remove(key);
            }
            Some(_) => return Action::Skipped("custom user terminal"),
            None => return Action::NotPresent,
        }
    } else {
        if let Some(cur) = current.as_deref() {
            if cur == value {
                return Action::Unchanged;
            }
            if !force && !cur.to_ascii_lowercase().contains("unterm") {
                return Action::Skipped("user configured another terminal");
            }
        }
        obj.insert(key.to_string(), Value::String(value.to_string()));
    }
    commit_json(path, &before, &after, remove, dry_run)
}

/// Remove all managed regions (and tidy trailing whitespace).
fn strip_block(existing: &str) -> String {
    strip_all_blocks(existing)
}

/// Remove every `BEGIN..END` region. Also removes a dangling `BEGIN` with no
/// matching `END` (a block truncated by a crash mid-write) by treating it as
/// extending to end-of-file — our blocks always close with END, so an unclosed
/// BEGIN is ours and orphaned. Idempotent and handles duplicates: a file the
/// tool never touched (no markers) comes back unchanged.
fn strip_all_blocks(existing: &str) -> String {
    let mut s = existing.to_string();
    while let Some(start) = s.find(BLOCK_BEGIN) {
        let end = match s[start..].find(BLOCK_END) {
            Some(rel) => start + rel + BLOCK_END.len(),
            None => s.len(), // dangling BEGIN — drop through EOF
        };
        let mut out = String::with_capacity(s.len());
        out.push_str(s[..start].trim_end());
        let tail = s[end..].trim_start();
        if !out.is_empty() && !tail.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(tail);
        s = out;
    }
    // Preserve a single trailing newline if any content remains.
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

// ---------------------------------------------------------------------------
// IO helpers
// ---------------------------------------------------------------------------

/// Read a config file for merging. CRITICAL distinction: a *missing* file is
/// fine (start from empty and create it), but a file that EXISTS yet fails to
/// read or parse must NOT be treated as empty — doing so would make us
/// overwrite the user's real config (their entire `~/.claude.json`, etc.) with
/// just the unterm entry. So missing → Ok(empty); present-but-unreadable or
/// present-but-unparseable → Err, and the caller bails without writing.
fn read_json(path: &Path) -> std::result::Result<Value, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(format!("read {}: {e}", path.display())),
        Ok(s) if s.trim().is_empty() => Ok(json!({})),
        Ok(s) => serde_json::from_str(&s).map_err(|e| {
            format!(
                "{} exists but is not valid JSON ({e}); refusing to overwrite",
                path.display()
            )
        }),
    }
}

fn read_toml(path: &Path) -> std::result::Result<toml::Value, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok(toml::Value::Table(Default::default()))
        }
        Err(e) => Err(format!("read {}: {e}", path.display())),
        Ok(s) if s.trim().is_empty() => Ok(toml::Value::Table(Default::default())),
        Ok(s) => s.parse::<toml::Value>().map_err(|e| {
            format!(
                "{} exists but is not valid TOML ({e}); refusing to overwrite",
                path.display()
            )
        }),
    }
}

/// Write atomically: stream to a sibling temp file, then rename(2) over the
/// target. A crash / full disk / concurrent reader can never observe a
/// truncated config (rename is atomic on the same filesystem). Mirrors
/// `server_info::write_atomic`. The temp lives in the same dir so the rename
/// stays on one filesystem.
fn write_create(path: &Path, text: &str) -> std::result::Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let tmp = path.with_file_name(format!(
        "{}.unterm-tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config")
    ));
    std::fs::write(&tmp, text).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), path.display())
    })
}

// ---------------------------------------------------------------------------
// Reporting
// ---------------------------------------------------------------------------

fn render(
    reports: &[ClientReport],
    extras: &[ExtraReport],
    cmd: &SetupAiCommand,
    cli: &str,
    hook_reports: &[super::cockpit_hooks::HookReport],
    json_out: bool,
) {
    if json_out {
        print_json(&render_json_value(reports, extras, cmd, cli, hook_reports));
        return;
    }

    let verb = if cmd.remove {
        "Removing Unterm from"
    } else {
        "Registering Unterm with"
    };
    let dry = if cmd.dry_run {
        "  (dry run — nothing written)"
    } else {
        ""
    };
    println!("{verb} AI agents on this machine{dry}");
    println!("  unterm-cli: {cli}\n");

    let mut any = false;
    for r in reports {
        if !r.detected {
            println!("  ◦ {:<13} not detected — skipped", r.label);
            continue;
        }
        any = true;
        let mcp = r.mcp.as_ref().map(|a| a.label()).unwrap_or_default();
        let skill = r.skill.as_ref().map(|a| a.label()).unwrap_or_default();
        match &r.context {
            Some(c) => println!(
                "  ✓ {:<13} mcp: {:<12} skill: {:<12} context: {}",
                r.label,
                mcp,
                skill,
                c.label()
            ),
            None => println!("  ✓ {:<13} mcp: {:<12} skill: {}", r.label, mcp, skill),
        }
    }

    if !extras.is_empty() {
        println!();
        println!("Skills, CLI PATH & IDE external terminals:");
        for e in extras {
            println!("  {:<24} {:<16} {}", e.name, e.action.label(), e.path);
        }
    }

    if !any {
        println!("\nNo supported AI agents detected. Install one (Claude Code, Codex,");
        println!("Gemini CLI, Cursor, Windsurf, OpenCode) then re-run `unterm-cli setup-ai`.");
    } else if !cmd.remove {
        println!("\nDone. Agents now have the `unterm` MCP server, `unterm` SKILL.md,");
        println!("and `unterm-cli` on PATH. Run `unterm-cli default-terminal --enable`");
        println!("to also set Unterm as your OS default terminal; `--remove` to undo.");
    }
}

fn render_json_value(
    reports: &[ClientReport],
    extras: &[ExtraReport],
    cmd: &SetupAiCommand,
    cli: &str,
    hook_reports: &[super::cockpit_hooks::HookReport],
) -> Value {
    let clients: Vec<Value> = reports
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "label": r.label,
                "detected": r.detected,
                "mcp": r.mcp.as_ref().map(|a| a.label()),
                "context": r.context.as_ref().map(|a| a.label()),
                "skill": r.skill.as_ref().map(|a| a.label()),
            })
        })
        .collect();
    let extra_vals: Vec<Value> = extras
        .iter()
        .map(|e| json!({ "name": e.name, "path": e.path, "action": e.action.label() }))
        .collect();
    let hooks: Vec<Value> = hook_reports
        .iter()
        .map(|r| json!({ "client": r.client, "path": r.path, "action": r.action }))
        .collect();
    json!({
        "action": if cmd.remove { "remove" } else { "register" },
        "dry_run": cmd.dry_run,
        "prefer_unterm": cmd.prefer_unterm,
        "unterm_cli": cli,
        "clients": clients,
        "extras": extra_vals,
        "cockpit_hooks": hooks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("unterm-setupai-{}-{}", name, std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rj(p: &Path) -> Value {
        read_json(p).expect("valid json")
    }

    #[test]
    fn json_servers_register_merge_idempotent_remove() {
        let dir = tmp("json");
        let path = dir.join(".claude.json");
        // Pre-existing unrelated config must survive.
        std::fs::write(
            &path,
            r#"{"mcpServers":{"other":{"command":"x","args":[]}},"numHistory":7}"#,
        )
        .unwrap();

        let a = apply_mcp_json(&path, "/opt/unterm-cli", false, false, "mcpServers", false);
        assert!(matches!(a, Action::Wrote));
        let v = rj(&path);
        assert_eq!(
            v["mcpServers"]["other"]["command"], "x",
            "clobbered sibling"
        );
        assert_eq!(v["mcpServers"]["unterm"]["type"], "stdio");
        assert_eq!(v["mcpServers"]["unterm"]["command"], "/opt/unterm-cli");
        assert_eq!(v["mcpServers"]["unterm"]["args"][0], "mcp-stdio");
        assert_eq!(v["numHistory"], 7, "unrelated key dropped");

        // Second run = no change.
        let b = apply_mcp_json(&path, "/opt/unterm-cli", false, false, "mcpServers", false);
        assert!(
            matches!(b, Action::Unchanged),
            "second run should be a no-op"
        );

        // Remove pulls our entry, leaves the sibling.
        let c = apply_mcp_json(&path, "/opt/unterm-cli", true, false, "mcpServers", false);
        assert!(matches!(c, Action::Removed));
        let v = rj(&path);
        assert!(v["mcpServers"].get("unterm").is_none());
        assert_eq!(v["mcpServers"]["other"]["command"], "x");

        // Remove again = nothing to do.
        let d = apply_mcp_json(&path, "/opt/unterm-cli", true, false, "mcpServers", false);
        assert!(matches!(d, Action::NotPresent));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn opencode_shape() {
        let dir = tmp("oc");
        let path = dir.join("opencode.json");
        apply_mcp_json(&path, "/opt/unterm-cli", false, false, "mcp", true);
        let v = rj(&path);
        assert!(
            v.get("mcpServers").is_none(),
            "opencode must not use mcpServers"
        );
        assert_eq!(v["mcp"]["unterm"]["type"], "local");
        assert_eq!(v["mcp"]["unterm"]["enabled"], true);
        assert_eq!(v["mcp"]["unterm"]["command"][0], "/opt/unterm-cli");
        assert_eq!(v["mcp"]["unterm"]["command"][1], "mcp-stdio");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn codex_toml_shape_and_remove() {
        let dir = tmp("codex");
        let path = dir.join("config.toml");
        std::fs::write(&path, "model = \"gpt-5\"\n").unwrap();
        apply_mcp_toml(&path, "/opt/unterm-cli", false, false);
        let doc: toml::Value = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        assert_eq!(doc["model"].as_str(), Some("gpt-5"), "preserved user key");
        assert_eq!(
            doc["mcp_servers"]["unterm"]["command"].as_str(),
            Some("/opt/unterm-cli")
        );
        assert_eq!(
            doc["mcp_servers"]["unterm"]["args"][0].as_str(),
            Some("mcp-stdio")
        );

        assert!(matches!(
            apply_mcp_toml(&path, "/opt/unterm-cli", false, false),
            Action::Unchanged
        ));
        assert!(matches!(
            apply_mcp_toml(&path, "/opt/unterm-cli", true, false),
            Action::Removed
        ));
        let doc: toml::Value = std::fs::read_to_string(&path).unwrap().parse().unwrap();
        assert!(doc
            .get("mcp_servers")
            .and_then(|s| s.get("unterm"))
            .is_none());
        assert_eq!(doc["model"].as_str(), Some("gpt-5"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn context_inject_idempotent_and_preserves_user_text() {
        let dir = tmp("ctx");
        let path = dir.join("CLAUDE.md");
        std::fs::write(&path, "# My rules\n\nUse tabs.\n").unwrap();

        assert!(matches!(apply_context(&path, false, false), Action::Wrote));
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(
            body.starts_with("# My rules"),
            "user content preserved at top"
        );
        assert!(body.contains("## Unterm — the terminal you can drive"));
        assert!(body.contains(BLOCK_BEGIN) && body.contains(BLOCK_END));

        // Idempotent.
        assert!(matches!(
            apply_context(&path, false, false),
            Action::Unchanged
        ));

        // Editing the brief re-syncs in place (simulate drift by mangling block).
        let mangled = body.replace("the terminal you can drive", "OUTDATED");
        std::fs::write(&path, &mangled).unwrap();
        assert!(matches!(apply_context(&path, false, false), Action::Wrote));
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(!body.contains("OUTDATED"), "stale block not re-synced");
        // exactly one block
        assert_eq!(body.matches(BLOCK_BEGIN).count(), 1);

        // Remove restores user content cleanly.
        assert!(matches!(apply_context(&path, true, false), Action::Removed));
        let body = std::fs::read_to_string(&path).unwrap();
        assert!(!body.contains(BLOCK_BEGIN));
        assert!(body.contains("# My rules") && body.contains("Use tabs."));
        assert!(matches!(
            apply_context(&path, true, false),
            Action::NotPresent
        ));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn refuses_to_clobber_unparseable_config() {
        // A real config that exists but doesn't parse must NEVER be overwritten
        // — that would destroy the user's whole agent config.
        let dir = tmp("corrupt");
        let json = dir.join(".claude.json");
        std::fs::write(&json, "{ this is not json, trailing comma, }").unwrap();
        let a = apply_mcp_json(&json, "/opt/unterm-cli", false, false, "mcpServers", false);
        assert!(matches!(a, Action::Failed(_)), "must refuse, not clobber");
        assert_eq!(
            std::fs::read_to_string(&json).unwrap(),
            "{ this is not json, trailing comma, }",
            "file left byte-for-byte intact"
        );

        let toml_path = dir.join("config.toml");
        std::fs::write(&toml_path, "model = \"x\"\n[unterminated").unwrap();
        let b = apply_mcp_toml(&toml_path, "/opt/unterm-cli", false, false);
        assert!(matches!(b, Action::Failed(_)));
        assert_eq!(
            std::fs::read_to_string(&toml_path).unwrap(),
            "model = \"x\"\n[unterminated",
            "toml left intact"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn context_block_repairs_truncated_and_duplicate() {
        let dir = tmp("blockfix");
        let path = dir.join("AGENTS.md");

        // Truncated: a BEGIN marker with no END (crash mid-write).
        std::fs::write(
            &path,
            format!("# rules\n\n{BLOCK_BEGIN}\n## Unterm\nhalf written"),
        )
        .unwrap();
        assert!(matches!(apply_context(&path, false, false), Action::Wrote));
        let body = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            body.matches(BLOCK_BEGIN).count(),
            1,
            "exactly one block after repair"
        );
        assert_eq!(
            body.matches(BLOCK_END).count(),
            1,
            "dangling block got an END"
        );
        assert!(body.starts_with("# rules"), "user text preserved");
        assert!(!body.contains("half written"), "truncated remnant cleared");

        // Duplicate: two full blocks → collapse to one, no orphan markers left.
        let two = format!("{}\n\n{}", managed_block(), managed_block());
        std::fs::write(&path, format!("# rules\n\n{two}\n")).unwrap();
        assert!(matches!(apply_context(&path, true, false), Action::Removed));
        let body = std::fs::read_to_string(&path).unwrap();
        assert_eq!(body.matches(BLOCK_BEGIN).count(), 0, "all blocks removed");
        assert!(body.contains("# rules"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn remove_prunes_empty_containers() {
        let dir = tmp("prune");
        // JSON: unterm is the only server → mcpServers pruned entirely on remove.
        let json = dir.join(".cursor-mcp.json");
        apply_mcp_json(&json, "/opt/unterm-cli", false, false, "mcpServers", false);
        apply_mcp_json(&json, "/opt/unterm-cli", true, false, "mcpServers", false);
        assert!(
            rj(&json).get("mcpServers").is_none(),
            "empty mcpServers pruned"
        );
        // TOML: same for [mcp_servers].
        let toml_path = dir.join("config.toml");
        apply_mcp_toml(&toml_path, "/opt/unterm-cli", false, false);
        apply_mcp_toml(&toml_path, "/opt/unterm-cli", true, false);
        let doc: toml::Value = std::fs::read_to_string(&toml_path)
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            doc.get("mcp_servers").is_none(),
            "empty [mcp_servers] pruned"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dry_run_writes_nothing() {
        let dir = tmp("dry");
        let path = dir.join(".claude.json");
        let a = apply_mcp_json(&path, "/opt/unterm-cli", false, true, "mcpServers", false);
        assert!(matches!(a, Action::Wrote));
        assert!(!path.exists(), "dry-run must not create the file");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn json_report_contains_clients_and_hooks_in_one_document() {
        let cmd = SetupAiCommand {
            remove: false,
            no_context: false,
            no_skills: false,
            no_path: false,
            no_ide_terminal: false,
            prefer_unterm: false,
            dry_run: true,
            no_hooks: false,
            clients: Vec::new(),
            install: false,
        };
        let reports = vec![ClientReport {
            id: "claude-code",
            label: "Claude Code",
            detected: true,
            mcp: Some(Action::Wrote),
            context: Some(Action::Unchanged),
            skill: Some(Action::Wrote),
        }];
        let hooks = vec![super::super::cockpit_hooks::HookReport {
            client: "claude-code",
            path: ".claude/settings.json".to_string(),
            action: "written".to_string(),
        }];

        let value = render_json_value(&reports, &[], &cmd, "/opt/unterm-cli", &hooks);

        assert_eq!(value["action"], "register");
        assert_eq!(value["dry_run"], true);
        assert_eq!(value["clients"].as_array().unwrap().len(), 1);
        assert_eq!(value["clients"][0]["mcp"], "wrote");
        assert_eq!(value["clients"][0]["context"], "unchanged");
        assert_eq!(value["clients"][0]["skill"], "wrote");
        assert_eq!(value["cockpit_hooks"].as_array().unwrap().len(), 1);
        assert_eq!(value["cockpit_hooks"][0]["client"], "claude-code");
    }

    #[test]
    fn skill_install_is_idempotent_and_preserves_user_skills() {
        let dir = tmp("skill");
        let managed = dir.join("unterm").join("SKILL.md");
        assert!(matches!(apply_skill(&managed, false, false, false), Action::Wrote));
        assert!(std::fs::read_to_string(&managed).unwrap().contains(SKILL_MARKER));
        assert!(matches!(apply_skill(&managed, false, false, false), Action::Unchanged));
        assert!(matches!(apply_skill(&managed, true, false, false), Action::Wrote));
        assert!(std::fs::read_to_string(&managed).unwrap().contains("Strict Default-Terminal Mode"));
        assert!(matches!(apply_skill(&managed, false, true, false), Action::Removed));
        assert!(!managed.exists());

        // Never overwrite a user-authored SKILL.md without our marker.
        std::fs::create_dir_all(managed.parent().unwrap()).unwrap();
        std::fs::write(&managed, "# custom user skill\n").unwrap();
        assert!(matches!(
            apply_skill(&managed, false, false, false),
            Action::Skipped(_)
        ));
        assert!(matches!(
            apply_skill(&managed, false, true, false),
            Action::Skipped(_)
        ));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ide_external_terminal_respects_user_choice_unless_forced() {
        let dir = tmp("ide");
        let settings = dir.join("settings.json");
        std::fs::write(&settings, r#"{"terminal.external.osxExec":"iTerm.app"}"#).unwrap();
        assert!(matches!(
            apply_ide_terminal_setting(&settings, "terminal.external.osxExec", "Unterm.app", false, false, false),
            Action::Skipped(_)
        ));
        assert!(matches!(
            apply_ide_terminal_setting(&settings, "terminal.external.osxExec", "Unterm.app", true, false, false),
            Action::Wrote
        ));
        assert_eq!(rj(&settings)["terminal.external.osxExec"], "Unterm.app");
        assert!(matches!(
            apply_ide_terminal_setting(&settings, "terminal.external.osxExec", "Unterm.app", false, true, false),
            Action::Removed
        ));
        assert!(rj(&settings).get("terminal.external.osxExec").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
