//! `unterm-cli instance ...` — inspect and label live Unterm GUI instances.

use super::client::McpClient;
use super::output::{print_json, print_kv};
use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

#[derive(Debug, Parser, Clone)]
pub struct InstanceCommand {
    #[command(subcommand)]
    pub sub: InstanceSubCommand,
}

#[derive(Debug, Subcommand, Clone)]
pub enum InstanceSubCommand {
    /// List live Unterm windows/instances on this machine.
    List,
    /// Show metadata for the target instance.
    Info,
    /// Pin or clear the target instance's display title.
    SetTitle {
        /// Title to show in instance lists. Omit with --clear.
        title: Option<String>,
        /// Clear the custom title and resume automatic titles.
        #[arg(long)]
        clear: bool,
    },
    /// Bring the target instance to the foreground when supported.
    Focus,
}

pub fn run(cmd: InstanceCommand, json_out: bool) -> Result<()> {
    // Naming an instance and asking what it is needs no server at all: the
    // answer is its registry record, which is also what `instance.list`
    // reads. Answered before connecting, for two reasons. Since 0.68 every
    // front end serves through the Core's one MCP port, so the server cannot
    // tell which of them the question was about and answers for whichever it
    // considers current -- `--instance bravo` came back describing alpha.
    // And a front end of another version refuses the handshake outright,
    // which turned "what is this instance" into an error about bridges when
    // the answer was sitting in a file.
    if matches!(cmd.sub, InstanceSubCommand::Info) {
        if let Some(record) = crate::client::target_instance()
            .filter(|id| id != "core")
            .and_then(|id| crate::client::instance_record(&id))
        {
            if json_out {
                print_json(&record);
            } else {
                print_instance_info(&record);
            }
            return Ok(());
        }
    }
    let mut client = McpClient::connect()?;
    match cmd.sub {
        InstanceSubCommand::List => {
            let mut result = client.call("instance.list", json!({}))?;
            let instances = result
                .get("instances")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let listed_pids: Vec<u64> = instances
                .iter()
                .filter_map(|i| i.get("pid").and_then(|v| v.as_u64()))
                .collect();
            let elevated_pids = detect_unlisted_elevated_unterm_pids(&listed_pids);
            if !elevated_pids.is_empty() {
                let pid_list = elevated_pids
                    .iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                let note = format!(
                    "Detected {} additional Unterm process(es) (PID {}) likely running elevated (Administrator). \
                     Windows privilege isolation prevents a non-elevated CLI/MCP session from controlling an elevated instance; \
                     run the command or agent inside that elevated Unterm window instead.",
                    elevated_pids.len(),
                    pid_list
                );
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("elevated_unlisted_pids".to_string(), json!(elevated_pids));
                    obj.insert("note".to_string(), json!(note));
                }
            }
            if json_out {
                print_json(&result);
            } else {
                if instances.is_empty() {
                    println!("No live Unterm instances.");
                } else {
                    println!(
                        "{:<9} {:<8} {:<7} {:<7} {:<24} {}",
                        "ID", "PID", "MCP", "HTTP", "CWD", "TITLE"
                    );
                    for instance in &instances {
                        println!(
                            "{:<9} {:<8} {:<7} {:<7} {:<24} {}",
                            instance.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                            instance.get("pid").and_then(|v| v.as_u64()).unwrap_or(0),
                            instance
                                .get("mcp_port")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0),
                            instance
                                .get("http_port")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0),
                            instance.get("cwd").and_then(|v| v.as_str()).unwrap_or(""),
                            instance.get("title").and_then(|v| v.as_str()).unwrap_or("")
                        );
                    }
                }
                if let Some(note) = result.get("note").and_then(|v| v.as_str()) {
                    println!("\nNote: {note}");
                }
            }
        }
        InstanceSubCommand::Info => {
            let result = client.call("instance.info", json!({}))?;
            if json_out {
                print_json(&result);
            } else {
                print_instance_info(&result);
            }
        }
        InstanceSubCommand::SetTitle { title, clear } => {
            let params = if clear {
                json!({ "title": null })
            } else {
                json!({ "title": title.unwrap_or_default() })
            };
            let result = client.call("instance.set_title", params)?;
            if json_out {
                print_json(&result);
            } else {
                let title = result
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("(automatic)");
                print_kv("Title", title);
            }
        }
        InstanceSubCommand::Focus => {
            let result = client.call("instance.focus", json!({}))?;
            if json_out {
                print_json(&result);
            } else {
                print_kv(
                    "Focused",
                    if result.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                        "true"
                    } else {
                        "false"
                    },
                );
                if let Some(note) = result.get("note").and_then(|v| v.as_str()) {
                    print_kv("Note", note);
                }
            }
        }
    }
    Ok(())
}

/// On Windows, an elevated (Administrator) Unterm window intentionally stays
/// isolated from unelevated processes (UIPI / separate state), so it does not
/// appear in `instance.list`. Detect live `unterm.exe` PIDs that are absent
/// from the listed instances via Toolhelp32 so `instance list` can explain why.
#[cfg(windows)]
fn detect_unlisted_elevated_unterm_pids(listed_pids: &[u64]) -> Vec<u32> {
    use winapi::um::handleapi::{CloseHandle, INVALID_HANDLE_VALUE};
    use winapi::um::tlhelp32::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if exe.eq_ignore_ascii_case("unterm.exe")
                    && !listed_pids.contains(&(entry.th32ProcessID as u64))
                {
                    out.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    out.sort_unstable();
    out
}

#[cfg(not(windows))]
fn detect_unlisted_elevated_unterm_pids(_listed_pids: &[u64]) -> Vec<u32> {
    Vec::new()
}

fn print_instance_info(result: &serde_json::Value) {
    for key in [
        "id",
        "pid",
        "mcp_port",
        "http_port",
        "started_at",
        "title",
        "cwd",
        "version",
        "platform",
    ] {
        let value = result.get(key).map(format_value).unwrap_or_default();
        print_kv(key, &value);
    }
}

fn format_value(value: &serde_json::Value) -> String {
    value
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| value.to_string())
}
