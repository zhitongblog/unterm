//! Internal raw-VT relay client (`unterm-cli _defterm-bridge`) paired with
//! `unterm-app/src/win_defterm.rs` for Windows 11 Default Terminal handoff.

use anyhow::Result;
#[cfg(not(windows))]
use anyhow::bail;
#[cfg(windows)]
use anyhow::Context;
use clap::Args;

#[derive(Debug, Args, Clone)]
pub struct DeftermBridgeCommand {
    #[arg(long)]
    pub port: u16,
    #[arg(long)]
    pub token: String,
}

pub fn run(cmd: DeftermBridgeCommand) -> Result<()> {
    #[cfg(not(windows))]
    {
        let _ = cmd;
        bail!("_defterm-bridge is only used for Windows 11 Default Terminal handoff");
    }
    #[cfg(windows)]
    {
        run_windows(cmd)
    }
}

#[cfg(windows)]
fn run_windows(cmd: DeftermBridgeCommand) -> Result<()> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use winapi::shared::minwindef::DWORD;
    use winapi::um::consoleapi::{GetConsoleMode, SetConsoleMode};
    use winapi::um::handleapi::INVALID_HANDLE_VALUE;
    use winapi::um::processenv::GetStdHandle;
    use winapi::um::winbase::{STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use winapi::um::wincon::{
        GetConsoleScreenBufferInfo, CONSOLE_SCREEN_BUFFER_INFO, ENABLE_ECHO_INPUT,
        ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, ENABLE_PROCESSED_OUTPUT,
        ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    };

    struct ConsoleModeGuard {
        h_in: winapi::shared::ntdef::HANDLE,
        h_out: winapi::shared::ntdef::HANDLE,
        old_in: Option<DWORD>,
        old_out: Option<DWORD>,
    }
    impl Drop for ConsoleModeGuard {
        fn drop(&mut self) {
            unsafe {
                if let Some(m) = self.old_in {
                    SetConsoleMode(self.h_in, m);
                }
                if let Some(m) = self.old_out {
                    SetConsoleMode(self.h_out, m);
                }
            }
        }
    }

    let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let h_out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let mut old_in = None;
    let mut old_out = None;
    unsafe {
        if !h_in.is_null() && h_in != INVALID_HANDLE_VALUE {
            let mut mode: DWORD = 0;
            if GetConsoleMode(h_in, &mut mode) != 0 {
                old_in = Some(mode);
                let raw = (mode & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
                    | ENABLE_VIRTUAL_TERMINAL_INPUT;
                let _ = SetConsoleMode(h_in, raw);
            }
        }
        if !h_out.is_null() && h_out != INVALID_HANDLE_VALUE {
            let mut mode: DWORD = 0;
            if GetConsoleMode(h_out, &mut mode) != 0 {
                old_out = Some(mode);
                let vt = mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
                let _ = SetConsoleMode(h_out, vt);
            }
        }
    }
    let _guard = ConsoleModeGuard {
        h_in,
        h_out,
        old_in,
        old_out,
    };

    let mut stream = TcpStream::connect(("127.0.0.1", cmd.port))
        .with_context(|| format!("connect defterm handoff relay on 127.0.0.1:{}", cmd.port))?;
    let _ = stream.set_nodelay(true);
    writeln!(stream, "{}", cmd.token)?;
    stream.flush()?;

    let mut reader = stream.try_clone()?;
    let writer = Arc::new(Mutex::new(stream));

    fn send_frame(writer: &Arc<Mutex<TcpStream>>, tag: u8, payload: &[u8]) -> std::io::Result<()> {
        let mut guard = writer.lock().unwrap_or_else(|e| e.into_inner());
        let len = payload.len().min(u16::MAX as usize) as u16;
        let mut hdr = [0u8; 3];
        hdr[0] = tag;
        hdr[1..3].copy_from_slice(&len.to_le_bytes());
        guard.write_all(&hdr)?;
        if len > 0 {
            guard.write_all(&payload[..len as usize])?;
        }
        guard.flush()
    }

    fn console_size(h_out: winapi::shared::ntdef::HANDLE) -> Option<(u16, u16)> {
        if h_out.is_null() || h_out == INVALID_HANDLE_VALUE {
            return None;
        }
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
            if GetConsoleScreenBufferInfo(h_out, &mut info) != 0 {
                let cols = (info.srWindow.Right - info.srWindow.Left + 1).max(1) as u16;
                let rows = (info.srWindow.Bottom - info.srWindow.Top + 1).max(1) as u16;
                return Some((cols, rows));
            }
        }
        None
    }

    // Send initial terminal dimensions right away.
    let mut last_size = console_size(h_out).unwrap_or((120, 30));
    {
        let mut sz = [0u8; 4];
        sz[0..2].copy_from_slice(&last_size.0.to_le_bytes());
        sz[2..4].copy_from_slice(&last_size.1.to_le_bytes());
        let _ = send_frame(&writer, 1, &sz);
    }

    // Background resize watcher (polls current console size every 120ms).
    let resize_writer = writer.clone();
    let h_out_raw = h_out as usize;
    let _resize_thread = std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(120));
        if let Some(now) = console_size(h_out_raw as winapi::shared::ntdef::HANDLE) {
            if now != last_size {
                last_size = now;
                let mut sz = [0u8; 4];
                sz[0..2].copy_from_slice(&now.0.to_le_bytes());
                sz[2..4].copy_from_slice(&now.1.to_le_bytes());
                if send_frame(&resize_writer, 1, &sz).is_err() {
                    break;
                }
            }
        }
    });

    // Background stdin -> relay frame writer.
    let input_writer = writer.clone();
    let _in_thread = std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut buf = [0u8; 4096];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if send_frame(&input_writer, 0, &buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Main thread: relay stdout -> console stdout until the handed-off process exits.
    let mut stdout = std::io::stdout().lock();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stdout.write_all(&buf[..n]).is_err() {
                    break;
                }
                let _ = stdout.flush();
            }
        }
    }
    Ok(())
}
