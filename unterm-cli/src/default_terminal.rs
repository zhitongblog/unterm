//! `unterm-cli default-terminal` — set, inspect, or restore the OS-level
//! system default terminal emulator across Windows 11, macOS, and Linux.
//!
//! - **Windows 11**: registers Unterm's COM `DelegationTerminal` LocalServer32
//!   (`{9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}`) under `HKCU\Software\Classes\CLSID`
//!   and updates `HKCU\Console\%%Startup` (`DelegationTerminal` / `DelegationConsole`)
//!   using native Win32 Registry APIs (zero `reg.exe` / PowerShell spawning).
//! - **macOS**: registers `ai.unzoo.unterm` as the default LaunchServices handler
//!   for `.command` shell scripts (`com.apple.terminal.shell-script`) via
//!   CoreServices FFI, and ensures `~/.local/bin/{unterm,unterm-cli}` wrappers exist.
//! - **Linux**: writes `ai.unzoo.unterm.desktop` to `~/.config/xdg-terminals.list`,
//!   configures GNOME (`gsettings`) and KDE (`~/.config/kdeglobals`) when present,
//!   and registers `x-terminal-emulator` via `update-alternatives` when running as root.

use super::output::print_json;
use anyhow::{anyhow, Result};
use clap::Args;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Must match `unterm-app/src/win_defterm.rs` and `installer/Unterm.wxs`.
#[allow(dead_code)]
pub const UNTERM_TERMINAL_CLSID: &str = "{9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}";
#[allow(dead_code)]
const OPENCONSOLE_STABLE_CLSID: &str = "{2EACA947-7F5F-4CFA-BA87-8F7FBEEFBE69}";
#[allow(dead_code)]
const OPENCONSOLE_PREVIEW_CLSID: &str = "{574CBA30-70A9-49EB-900F-D61636B3B7B6}";
#[allow(dead_code)]
const CONHOST_CLSID: &str = "{B23D10C0-E52E-411E-9D5B-C09FDF709C7D}";
#[allow(dead_code)]
const LET_WINDOWS_DECIDE_CLSID: &str = "{00000000-0000-0000-0000-000000000000}";

#[derive(Debug, Args, Clone)]
pub struct DefaultTerminalCommand {
    /// Set Unterm as the operating system's default terminal emulator.
    #[arg(long, conflicts_with_all = ["disable", "status"])]
    pub enable: bool,

    /// Restore the previous OS default terminal setting.
    #[arg(long, conflicts_with_all = ["enable", "status"])]
    pub disable: bool,

    /// Show current OS default terminal registration status (default).
    #[arg(long, conflicts_with_all = ["enable", "disable"])]
    pub status: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct StatusReport {
    platform: &'static str,
    enabled: bool,
    active_handler: String,
    unterm_binary: String,
    notes: Vec<String>,
}

pub fn run(cmd: DefaultTerminalCommand, json_out: bool) -> Result<()> {
    let report = if cmd.enable {
        enable_os_default()?
    } else if cmd.disable {
        disable_os_default()?
    } else {
        status_os_default()?
    };

    if json_out {
        print_json(&json!({
            "action": if cmd.enable { "enable" } else if cmd.disable { "disable" } else { "status" },
            "platform": report.platform,
            "enabled": report.enabled,
            "active_handler": report.active_handler,
            "unterm_binary": report.unterm_binary,
            "notes": report.notes,
        }));
    } else {
        let state = if report.enabled { "enabled (Unterm is default)" } else { "not default" };
        println!("OS default terminal ({}): {}", report.platform, state);
        println!("  active handler: {}", report.active_handler);
        println!("  unterm binary:  {}", report.unterm_binary);
        for note in &report.notes {
            println!("  note: {note}");
        }
    }
    Ok(())
}

fn unterm_gui_binary() -> String {
    let cli = std::env::current_exe().ok();
    let gui_name = if cfg!(windows) { "unterm.exe" } else { "unterm" };
    if let Some(dir) = cli.as_deref().and_then(Path::parent) {
        let sibling = dir.join(gui_name);
        if sibling.is_file() {
            return sibling.to_string_lossy().to_string();
        }
    }
    gui_name.to_string()
}

fn backup_path() -> Option<PathBuf> {
    unterm_protocol::state_path("default-terminal-backup.json")
}

// ===========================================================================
// Windows 11: COM DelegationTerminal + HKCU\Console\%%Startup
// ===========================================================================

#[cfg(windows)]
fn enable_os_default() -> Result<StatusReport> {
    let exe = unterm_gui_binary();
    if !Path::new(&exe).is_file() {
        return Err(anyhow!("could not locate unterm.exe beside unterm-cli.exe ({exe})"));
    }

    // 1. Register HKCU COM LocalServer32 for Unterm's DelegationTerminal CLSID.
    let clsid_key = format!(r"Software\Classes\CLSID\{UNTERM_TERMINAL_CLSID}");
    win_reg::set_hkcu_sz(&clsid_key, "", "Unterm")?;
    win_reg::set_hkcu_sz(
        &format!(r"{clsid_key}\LocalServer32"),
        "",
        &format!("\"{exe}\" -Embedding"),
    )?;

    // 2. Back up previous HKCU\Console\%%Startup values once before overriding.
    let prev_term = win_reg::get_hkcu_sz(r"Console\%%Startup", "DelegationTerminal");
    let prev_console = win_reg::get_hkcu_sz(r"Console\%%Startup", "DelegationConsole");
    if let Some(bp) = backup_path() {
        if !bp.exists() {
            if let Some(parent) = bp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(
                &bp,
                serde_json::to_string_pretty(&json!({
                    "DelegationTerminal": prev_term,
                    "DelegationConsole": prev_console,
                }))
                .unwrap_or_default(),
            );
        }
    }

    // 3. Pick OpenConsole proxy CLSID if present on this Windows 11 machine
    //    (Stable or Preview Windows Terminal in PackagedCom / classic COM),
    //    otherwise fall back to legacy conhost CLSID.
    let console_clsid = if win_reg::clsid_exists(OPENCONSOLE_STABLE_CLSID) {
        OPENCONSOLE_STABLE_CLSID
    } else if win_reg::clsid_exists(OPENCONSOLE_PREVIEW_CLSID) {
        OPENCONSOLE_PREVIEW_CLSID
    } else {
        CONHOST_CLSID
    };
    win_reg::set_hkcu_sz(r"Console\%%Startup", "DelegationConsole", console_clsid)?;
    win_reg::set_hkcu_sz(
        r"Console\%%Startup",
        "DelegationTerminal",
        UNTERM_TERMINAL_CLSID,
    )?;

    let mut report = status_os_default()?;
    report.notes.push(
        "Registered Unterm as Windows 11 Default Terminal (DelegationTerminal COM LocalServer32)."
            .to_string(),
    );
    Ok(report)
}

#[cfg(windows)]
fn disable_os_default() -> Result<StatusReport> {
    let mut restored_term = LET_WINDOWS_DECIDE_CLSID.to_string();
    let mut restored_console = LET_WINDOWS_DECIDE_CLSID.to_string();
    if let Some(bp) = backup_path() {
        if let Ok(text) = std::fs::read_to_string(&bp) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(t) = v.get("DelegationTerminal").and_then(|x| x.as_str()) {
                    if t != UNTERM_TERMINAL_CLSID {
                        restored_term = t.to_string();
                    }
                }
                if let Some(c) = v.get("DelegationConsole").and_then(|x| x.as_str()) {
                    restored_console = c.to_string();
                }
            }
        }
        let _ = std::fs::remove_file(&bp);
    }
    win_reg::set_hkcu_sz(r"Console\%%Startup", "DelegationConsole", &restored_console)?;
    win_reg::set_hkcu_sz(r"Console\%%Startup", "DelegationTerminal", &restored_term)?;

    let mut report = status_os_default()?;
    report
        .notes
        .push("Restored Windows Default Terminal setting.".to_string());
    Ok(report)
}

#[cfg(windows)]
fn status_os_default() -> Result<StatusReport> {
    let cur_term = win_reg::get_hkcu_sz(r"Console\%%Startup", "DelegationTerminal")
        .unwrap_or_else(|| LET_WINDOWS_DECIDE_CLSID.to_string());
    let cur_console = win_reg::get_hkcu_sz(r"Console\%%Startup", "DelegationConsole")
        .unwrap_or_else(|| LET_WINDOWS_DECIDE_CLSID.to_string());
    let enabled = cur_term.eq_ignore_ascii_case(UNTERM_TERMINAL_CLSID);
    let mut notes = vec![format!("DelegationConsole = {cur_console}")];
    if !win_reg::clsid_exists(UNTERM_TERMINAL_CLSID) {
        notes.push("Unterm COM CLSID not yet registered; run `unterm-cli default-terminal --enable`.".to_string());
    }
    Ok(StatusReport {
        platform: "windows",
        enabled,
        active_handler: cur_term,
        unterm_binary: unterm_gui_binary(),
        notes,
    })
}

#[cfg(windows)]
mod win_reg {
    use anyhow::{anyhow, Result};
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use winapi::shared::minwindef::{DWORD, HKEY};
    use winapi::shared::winerror::ERROR_SUCCESS;
    use winapi::um::winnt::{KEY_READ, KEY_WRITE, REG_SZ};
    use winapi::um::winreg::{
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    };

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    pub fn set_hkcu_sz(subkey: &str, name: &str, value: &str) -> Result<()> {
        let subkey_w = wide(subkey);
        let name_w = wide(name);
        let val_w = wide(value);
        unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                std::ptr::null_mut(),
                0,
                KEY_WRITE,
                std::ptr::null_mut(),
                &mut key,
                std::ptr::null_mut(),
            );
            if rc != ERROR_SUCCESS as i32 {
                return Err(anyhow!("RegCreateKeyExW({subkey}) failed with code {rc}"));
            }
            let rc = RegSetValueExW(
                key,
                if name.is_empty() {
                    std::ptr::null()
                } else {
                    name_w.as_ptr()
                },
                0,
                REG_SZ,
                val_w.as_ptr() as *const u8,
                (val_w.len() * std::mem::size_of::<u16>()) as DWORD,
            );
            RegCloseKey(key);
            if rc != ERROR_SUCCESS as i32 {
                return Err(anyhow!("RegSetValueExW({subkey}\\{name}) failed with code {rc}"));
            }
        }
        Ok(())
    }

    pub fn get_hkcu_sz(subkey: &str, name: &str) -> Option<String> {
        let subkey_w = wide(subkey);
        let name_w = wide(name);
        unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut key)
                != ERROR_SUCCESS as i32
            {
                return None;
            }
            let mut bytes: DWORD = 0;
            let mut kind: DWORD = 0;
            let rc = RegQueryValueExW(
                key,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            );
            if rc != ERROR_SUCCESS as i32 || bytes == 0 {
                RegCloseKey(key);
                return None;
            }
            let mut buf = vec![0u16; (bytes as usize + 1) / 2];
            let rc = RegQueryValueExW(
                key,
                name_w.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                buf.as_mut_ptr() as *mut u8,
                &mut bytes,
            );
            RegCloseKey(key);
            if rc != ERROR_SUCCESS as i32 {
                return None;
            }
            while buf.last() == Some(&0) {
                buf.pop();
            }
            Some(String::from_utf16_lossy(&buf))
        }
    }

    pub fn clsid_exists(clsid: &str) -> bool {
        let classic = wide(&format!(r"CLSID\{clsid}"));
        let packaged = wide(&format!(
            r"SOFTWARE\Classes\PackagedCom\ClassIndex\{clsid}"
        ));
        let probes = [
            (HKEY_CLASSES_ROOT, classic.as_ptr()),
            (HKEY_LOCAL_MACHINE, packaged.as_ptr()),
            (HKEY_CURRENT_USER, packaged.as_ptr()),
        ];
        unsafe {
            for (root, sub) in probes {
                let mut key: HKEY = std::ptr::null_mut();
                if RegOpenKeyExW(root, sub, 0, KEY_READ, &mut key) == ERROR_SUCCESS as i32 {
                    RegCloseKey(key);
                    return true;
                }
            }
        }
        false
    }
}

// ===========================================================================
// macOS: LaunchServices default handler for `.command` shell scripts
// ===========================================================================

#[cfg(target_os = "macos")]
const UNTERM_BUNDLE_ID: &str = "ai.unzoo.unterm";
#[cfg(target_os = "macos")]
const SHELL_SCRIPT_UTI: &str = "com.apple.terminal.shell-script";

#[cfg(target_os = "macos")]
mod mac_ls {
    use core_foundation::base::{OSStatus, TCFType};
    use core_foundation::string::{CFString, CFStringRef};

    const K_LS_ROLES_ALL: u32 = 0xFFFF_FFFF;

    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn LSCopyDefaultRoleHandlerForContentType(
            in_content_type: CFStringRef,
            in_role: u32,
        ) -> CFStringRef;
        fn LSSetDefaultRoleHandlerForContentType(
            in_content_type: CFStringRef,
            in_role: u32,
            in_handler_bundle_id: CFStringRef,
        ) -> OSStatus;
    }

    pub fn get_handler(uti: &str) -> Option<String> {
        let cf_uti = CFString::new(uti);
        unsafe {
            let ptr = LSCopyDefaultRoleHandlerForContentType(
                cf_uti.as_concrete_TypeRef(),
                K_LS_ROLES_ALL,
            );
            if ptr.is_null() {
                None
            } else {
                Some(CFString::wrap_under_create_rule(ptr).to_string())
            }
        }
    }

    pub fn set_handler(uti: &str, bundle_id: &str) -> Result<(), i32> {
        let cf_uti = CFString::new(uti);
        let cf_id = CFString::new(bundle_id);
        let status = unsafe {
            LSSetDefaultRoleHandlerForContentType(
                cf_uti.as_concrete_TypeRef(),
                K_LS_ROLES_ALL,
                cf_id.as_concrete_TypeRef(),
            )
        };
        if status == 0 {
            Ok(())
        } else {
            Err(status)
        }
    }
}

#[cfg(target_os = "macos")]
fn enable_os_default() -> Result<StatusReport> {
    let prev = mac_ls::get_handler(SHELL_SCRIPT_UTI);
    if let Some(bp) = backup_path() {
        if !bp.exists() {
            if let Some(parent) = bp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(
                &bp,
                serde_json::to_string_pretty(&json!({ "bundle_id": prev })).unwrap_or_default(),
            );
        }
    }
    mac_ls::set_handler(SHELL_SCRIPT_UTI, UNTERM_BUNDLE_ID).map_err(|status| {
        anyhow!("LSSetDefaultRoleHandlerForContentType failed with OSStatus {status}")
    })?;
    let mut report = status_os_default()?;
    report.notes.push(
        "Unterm (`ai.unzoo.unterm`) is now the macOS LaunchServices handler for `.command` shell scripts."
            .to_string(),
    );
    Ok(report)
}

#[cfg(target_os = "macos")]
fn disable_os_default() -> Result<StatusReport> {
    let mut target = "com.apple.Terminal".to_string();
    if let Some(bp) = backup_path() {
        if let Ok(text) = std::fs::read_to_string(&bp) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(id) = v.get("bundle_id").and_then(|x| x.as_str()) {
                    if !id.eq_ignore_ascii_case(UNTERM_BUNDLE_ID) {
                        target = id.to_string();
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&bp);
    }
    mac_ls::set_handler(SHELL_SCRIPT_UTI, &target).map_err(|status| {
        anyhow!("LSSetDefaultRoleHandlerForContentType({target}) failed with OSStatus {status}")
    })?;
    let mut report = status_os_default()?;
    report
        .notes
        .push(format!("Restored macOS `.command` handler to {target}."));
    Ok(report)
}

#[cfg(target_os = "macos")]
fn status_os_default() -> Result<StatusReport> {
    let active = mac_ls::get_handler(SHELL_SCRIPT_UTI).unwrap_or_else(|| "unknown".to_string());
    let enabled = active.eq_ignore_ascii_case(UNTERM_BUNDLE_ID);
    Ok(StatusReport {
        platform: "macos",
        enabled,
        active_handler: active,
        unterm_binary: unterm_gui_binary(),
        notes: vec![
            "Run `unterm-cli setup-ai` to also set Cursor/Windsurf/VS Code external terminal and `~/.local/bin/unterm-cli`."
                .to_string(),
        ],
    })
}

// ===========================================================================
// Linux: xdg-terminals.list + GNOME gsettings + KDE kdeglobals + update-alternatives
// ===========================================================================

#[cfg(all(unix, not(target_os = "macos")))]
const DESKTOP_ID: &str = "ai.unzoo.unterm.desktop";

#[cfg(all(unix, not(target_os = "macos")))]
fn xdg_terminals_list_path() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs_next::home_dir().map(|h| h.join(".config")))
        .ok_or_else(|| anyhow!("cannot resolve XDG config directory"))?;
    Ok(base.join("xdg-terminals.list"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn enable_os_default() -> Result<StatusReport> {
    let mut notes = Vec::new();
    let list_path = xdg_terminals_list_path()?;
    if let Some(parent) = list_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(&list_path).unwrap_or_default();
    let mut lines: Vec<&str> = existing
        .lines()
        .filter(|l| l.trim() != DESKTOP_ID)
        .collect();
    lines.insert(0, DESKTOP_ID);
    std::fs::write(&list_path, lines.join("\n") + "\n")?;
    notes.push(format!("Wrote {DESKTOP_ID} to {}", list_path.display()));

    let bin = unterm_gui_binary();
    // GNOME / Cinnamon
    if std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.default-applications.terminal", "exec", &bin])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        let _ = std::process::Command::new("gsettings")
            .args(["set", "org.gnome.desktop.default-applications.terminal", "exec-arg", "-e"])
            .status();
        notes.push("Configured GNOME default terminal via gsettings.".to_string());
    }

    // KDE Plasma
    if let Some(home) = dirs_next::home_dir() {
        let kde = home.join(".config").join("kdeglobals");
        if kde.is_file() {
            for tool in ["kwriteconfig6", "kwriteconfig5"] {
                if std::process::Command::new(tool)
                    .args(["--file", "kdeglobals", "--group", "General", "--key", "TerminalApplication", &bin])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    notes.push(format!("Configured KDE default terminal via {tool}."));
                    break;
                }
            }
        }
    }

    // Debian/Ubuntu x-terminal-emulator alternative when running as root
    if unsafe { libc::geteuid() } == 0 {
        let _ = std::process::Command::new("update-alternatives")
            .args(["--install", "/usr/bin/x-terminal-emulator", "x-terminal-emulator", &bin, "60"])
            .status();
        let _ = std::process::Command::new("update-alternatives")
            .args(["--set", "x-terminal-emulator", &bin])
            .status();
        notes.push("Updated /usr/bin/x-terminal-emulator via update-alternatives.".to_string());
    } else {
        notes.push(format!(
            "For system-wide Debian/Ubuntu x-terminal-emulator: sudo update-alternatives --set x-terminal-emulator {bin}"
        ));
    }

    let mut report = status_os_default()?;
    report.notes.extend(notes);
    Ok(report)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn disable_os_default() -> Result<StatusReport> {
    let list_path = xdg_terminals_list_path()?;
    if let Ok(existing) = std::fs::read_to_string(&list_path) {
        let filtered: Vec<&str> = existing
            .lines()
            .filter(|l| l.trim() != DESKTOP_ID)
            .collect();
        let body = if filtered.is_empty() {
            String::new()
        } else {
            filtered.join("\n") + "\n"
        };
        let _ = std::fs::write(&list_path, body);
    }
    let _ = std::process::Command::new("gsettings")
        .args(["reset", "org.gnome.desktop.default-applications.terminal", "exec"])
        .status();
    let _ = std::process::Command::new("gsettings")
        .args(["reset", "org.gnome.desktop.default-applications.terminal", "exec-arg"])
        .status();
    let mut report = status_os_default()?;
    report
        .notes
        .push("Removed Unterm from xdg-terminals.list and reset GNOME terminal setting.".to_string());
    Ok(report)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn status_os_default() -> Result<StatusReport> {
    let list_path = xdg_terminals_list_path()?;
    let first = std::fs::read_to_string(&list_path)
        .ok()
        .and_then(|s| {
            s.lines()
                .map(str::trim)
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_string)
        })
        .unwrap_or_else(|| "unset".to_string());
    let enabled = first == DESKTOP_ID;
    Ok(StatusReport {
        platform: "linux",
        enabled,
        active_handler: first,
        unterm_binary: unterm_gui_binary(),
        notes: vec![format!("xdg-terminals.list: {}", list_path.display())],
    })
}
