//! Hand a directory or new-window launch to the instance that is already open.
//!
//! The Explorer context menu's "Open in Unterm tab" (`--tab`) and "Open Unterm
//! here" / "Open in Unterm" (new window): this binary is the GUI-subsystem one,
//! so it can run from a right-click without flashing a console -- and when a
//! live GUI instance is already running, forwarding to it keeps all windows in
//! one process (sharing the GPU adapter, `FrameCache`, and window-to-pane
//! ownership so two GUI processes never adopt the same Core tabs or fight over
//! PTY resizes). Only when nobody is there does the caller fall through to
//! opening a window itself.
//!
//! A deliberately minimal MCP client: connect, `auth.login`, one create/open,
//! one focus. `unterm-cli` carries the full-featured one, but a binary cannot
//! depend on another binary, and pulling a shared client crate into existence
//! for four calls would be scaffolding for its own sake.

use anyhow::{anyhow, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

struct ForwardClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
    next_id: u64,
}

impl ForwardClient {
    fn connect_registered() -> Result<Self> {
        let mut candidates: Vec<unterm_services::server_info::InstanceInfo> = Vec::new();
        let primary = unterm_services::server_info::read();
        if primary.mcp_port != 0 && !primary.auth_token.is_empty() {
            candidates.push(primary);
        }
        // Also try every other registered live instance (newest first): on
        // Windows, a stale `active.json` whose PID was recycled by an unrelated
        // process makes `server_info::read()` hand back a dead port even while
        // a real Unterm instance is running under `instances/<name>.json`.
        let mut others = unterm_services::server_info::list_live_instances();
        others.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        for inst in others {
            if inst.mcp_port == 0 || inst.auth_token.is_empty() {
                continue;
            }
            if !candidates
                .iter()
                .any(|c| c.pid == inst.pid && c.mcp_port == inst.mcp_port)
            {
                candidates.push(inst);
            }
        }
        if candidates.is_empty() {
            return Err(anyhow!("no instance is registered"));
        }
        let mut last_err = anyhow!("no live instance accepted the connection");
        for info in candidates {
            if !unterm_services::server_info::pid_alive(info.pid) {
                last_err = anyhow!("the registered instance {} is no longer running", info.id);
                continue;
            }
            match Self::connect_addr(("127.0.0.1", info.mcp_port), &info.auth_token) {
                Ok(client) => return Ok(client),
                Err(err) => last_err = err,
            }
        }
        Err(last_err)
    }

    fn connect_addr(addr: (&str, u16), auth_token: &str) -> Result<Self> {
        let stream = TcpStream::connect(addr).context("connect to the running instance")?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
        stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
        let reader = BufReader::new(stream.try_clone().context("clone stream")?);
        let mut client = Self {
            reader,
            writer: stream,
            next_id: 1,
        };
        let handshake = unterm_protocol::BuildHandshake::current(
            unterm_protocol::ProcessRole::Gui,
            std::process::id(),
            chrono::Utc::now().to_rfc3339(),
        );
        let login = client.call(
            "auth.login",
            serde_json::json!({ "token": auth_token, "client": handshake }),
        )?;
        if login.get("status").and_then(|status| status.as_str()) != Some("ok") {
            return Err(anyhow!("auth.login rejected: {login}"));
        }
        Ok(client)
    }

    fn call(&mut self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "id": self.next_id,
            "method": method,
            "params": params,
        });
        self.next_id += 1;
        let mut line = serde_json::to_string(&request)?;
        line.push('\n');
        self.writer.write_all(line.as_bytes())?;
        self.writer.flush().ok();
        let mut buf = String::new();
        self.reader.read_line(&mut buf)?;
        let reply: serde_json::Value =
            serde_json::from_str(&buf).with_context(|| format!("parse {method} reply"))?;
        if let Some(error) = reply.get("error") {
            return Err(anyhow!("{method} failed: {error}"));
        }
        Ok(reply.get("result").cloned().unwrap_or(serde_json::Value::Null))
    }
}

pub fn open_tab_in_live_window(cwd: &std::path::Path) -> Result<()> {
    let mut client = ForwardClient::connect_registered()?;
    client.call(
        "session.create",
        serde_json::json!({ "cwd": cwd.to_string_lossy() }),
    )?;
    // Raising the window is a courtesy, not a condition: the tab exists
    // either way, and a platform that refuses to yield foreground focus
    // should not turn a successful open into a reported failure.
    let _ = client.call("instance.focus", serde_json::json!({}));
    Ok(())
}

/// Ask the running GUI instance to open a second window in the same process
/// via `instance.new_window`, carrying `cwd`, `profile`, and `command`.
pub fn open_window_in_live_instance(
    cwd: Option<&std::path::Path>,
    profile: Option<&str>,
    command: &[String],
) -> Result<()> {
    let mut client = ForwardClient::connect_registered()?;
    open_window_via_client(&mut client, cwd, profile, command)
}

fn open_window_via_client(
    client: &mut ForwardClient,
    cwd: Option<&std::path::Path>,
    profile: Option<&str>,
    command: &[String],
) -> Result<()> {
    let mut params = serde_json::Map::new();
    if let Some(dir) = cwd {
        params.insert(
            "cwd".to_string(),
            serde_json::Value::String(dir.to_string_lossy().into_owned()),
        );
    }
    if let Some(profile) = profile {
        params.insert(
            "profile".to_string(),
            serde_json::Value::String(profile.to_string()),
        );
    }
    if !command.is_empty() {
        params.insert(
            "command".to_string(),
            serde_json::Value::Array(
                command
                    .iter()
                    .map(|arg| serde_json::Value::String(arg.clone()))
                    .collect(),
            ),
        );
    }
    let reply = client.call("instance.new_window", serde_json::Value::Object(params))?;
    let focus_params = match reply.get("window_id").and_then(|v| v.as_u64()) {
        Some(window_id) => serde_json::json!({ "window_id": window_id }),
        None => serde_json::json!({}),
    };
    let _ = client.call("instance.focus", focus_params);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn open_window_forwards_cwd_command_and_focuses_returned_window_id() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().expect("accept client");
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut writer = stream;
            let mut seen = Vec::new();
            for _ in 0..3 {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                let req: serde_json::Value = serde_json::from_str(&line).unwrap();
                let id = req["id"].clone();
                let method = req["method"].as_str().unwrap().to_string();
                let params = req["params"].clone();
                seen.push((method.clone(), params));
                let result = match method.as_str() {
                    "auth.login" => serde_json::json!({ "status": "ok" }),
                    "instance.new_window" => serde_json::json!({ "ok": true, "window_id": 42 }),
                    "instance.focus" => serde_json::json!({ "ok": true }),
                    other => panic!("unexpected method {other}"),
                };
                let mut out = serde_json::to_string(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result,
                }))
                .unwrap();
                out.push('\n');
                writer.write_all(out.as_bytes()).unwrap();
                writer.flush().unwrap();
            }
            seen
        });

        let mut client = ForwardClient::connect_addr(("127.0.0.1", port), "test-token")
            .expect("connect and login");
        open_window_via_client(
            &mut client,
            Some(std::path::Path::new("C:\\work\\demo")),
            None,
            &["pwsh".to_string(), "-NoLogo".to_string()],
        )
        .expect("open window via client");

        let seen = server.join().expect("server thread");
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0].0, "auth.login");
        assert_eq!(seen[1].0, "instance.new_window");
        assert_eq!(seen[1].1["cwd"], "C:\\work\\demo");
        assert_eq!(seen[1].1["command"], serde_json::json!(["pwsh", "-NoLogo"]));
        assert_eq!(seen[2].0, "instance.focus");
        assert_eq!(seen[2].1["window_id"], 42);
    }
}
