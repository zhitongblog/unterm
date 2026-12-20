//! Which engine this window drives.
//!
//! `Local` is the pre-M1 arrangement: sessions live in this process,
//! inside `unterm-engine`'s global runtime. `Core` is where issue #12
//! is taking the product: sessions live in the per-user `unterm-core`
//! process and survive this window closing.
//!
//! `Core` is opt-in via `UNTERM_CORE_CLIENT=1` while M1-04 lands
//! piecewise. Known gaps behind the flag, tracked in the development
//! plan: the in-GUI MCP server and the statsbar/cockpit refresh
//! threads still address the process-local engine, and the scrollback
//! size global set at startup does not reach the Core process.

use anyhow::Result;
use unterm_core::{CoreEngineClient, FrameCache};
use unterm_engine::next_core::mouse_encoding::MouseEvent;
use unterm_engine::next_core::NextCoreEngine;
use unterm_engine::{
    CaptureEngine, CreateSessionRequest, CursorSnapshot, EngineHealthSnapshot, HealthEngine,
    HostEngine, InputEngine, PaneLocation, PaneModesSnapshot, RecordingEngine,
    RecordingExportResult, RecordingStartResult, RecordingStatusSnapshot, RecordingStopResult,
    RenderFrameSnapshot, ScreenEngine, ScreenLine, ScreenSearchMatch, ScreenSnapshot,
    ScrollbackTextRequest, ScrollbackTextSnapshot, SearchMode, SessionActivitySnapshot,
    SessionEngine, SessionSnapshot, ShellSnapshot, SplitSessionRequest, StyledScreenSnapshot,
    StyledScrollbackSnapshot, ViewportScrollResult, WindowEngine, WindowFocusResult,
};

#[derive(Debug)]
pub(crate) enum QueuedInput {
    Write { pane_id: usize, text: String },
    Paste { pane_id: usize, text: String },
}

fn spawn_input_worker(
    client: std::sync::Arc<CoreEngineClient>,
) -> std::sync::mpsc::Sender<QueuedInput> {
    let (tx, rx) = std::sync::mpsc::channel::<QueuedInput>();
    let _ = std::thread::Builder::new()
        .name("unterm-input-tx".into())
        .spawn(move || {
            let mut pending: Option<QueuedInput> = None;
            loop {
                let first = match pending.take() {
                    Some(item) => item,
                    None => match rx.recv() {
                        Ok(item) => item,
                        Err(_) => break,
                    },
                };
                match first {
                    QueuedInput::Write { pane_id, mut text } => {
                        // Coalesce consecutive keystrokes targeting the same pane
                        // while the previous ConPTY/IPC write was in flight.
                        while let Ok(next) = rx.try_recv() {
                            match next {
                                QueuedInput::Write {
                                    pane_id: next_pane,
                                    text: next_text,
                                } if next_pane == pane_id && text.len() + next_text.len() <= 4096 => {
                                    text.push_str(&next_text);
                                }
                                other => {
                                    pending = Some(other);
                                    break;
                                }
                            }
                        }
                        if let Err(err) = client.write_input(pane_id, &text) {
                            log::debug!("async write_input failed for pane {pane_id}: {err:#}");
                        }
                    }
                    QueuedInput::Paste { pane_id, text } => {
                        if let Err(err) = client.paste_input(pane_id, &text) {
                            log::debug!("async paste_input failed for pane {pane_id}: {err:#}");
                        }
                    }
                }
            }
        });
    tx
}

pub(crate) enum ControlRpc {
    Focus(usize),
    Resize {
        pane_id: usize,
        cols: usize,
        rows: usize,
    },
    Colors(unterm_engine::next_core::color::TerminalColors),
    CellSize(u32, u32),
}

/// Persistent coalescing worker for non-blocking Core control RPCs (tab focus,
/// layout resize, theme colors, cell pixel size). Using a dedicated TCP
/// connection keeps clicking tabs, resizing windows, and housekeeping off the
/// GUI thread and off `ui_client` so a slow or wedged ConPTY resize can never
/// freeze the window.
fn spawn_control_worker(
    client: std::sync::Arc<CoreEngineClient>,
) -> std::sync::mpsc::Sender<ControlRpc> {
    let (tx, rx) = std::sync::mpsc::channel::<ControlRpc>();
    let _ = std::thread::Builder::new()
        .name("unterm-control-rpc".into())
        .spawn(move || {
            let mut focus: Option<usize> = None;
            let mut resizes: std::collections::HashMap<usize, (usize, usize)> =
                std::collections::HashMap::new();
            let mut colors: Option<unterm_engine::next_core::color::TerminalColors> = None;
            let mut cell_size: Option<(u32, u32)> = None;
            loop {
                let first = match rx.recv() {
                    Ok(item) => item,
                    Err(_) => break,
                };
                let mut apply = |item: ControlRpc| match item {
                    ControlRpc::Focus(pane_id) => focus = Some(pane_id),
                    ControlRpc::Resize {
                        pane_id,
                        cols,
                        rows,
                    } => {
                        resizes.insert(pane_id, (cols, rows));
                    }
                    ControlRpc::Colors(value) => colors = Some(value),
                    ControlRpc::CellSize(width, height) => cell_size = Some((width, height)),
                };
                apply(first);
                while let Ok(next) = rx.try_recv() {
                    apply(next);
                }
                if let Some(pane_id) = focus.take() {
                    if let Err(err) = client.focus_session(pane_id) {
                        log::debug!("async focus_session failed for pane {pane_id}: {err:#}");
                    }
                }
                for (pane_id, (cols, rows)) in resizes.drain() {
                    if let Err(err) = client.resize_session_settled(pane_id, cols, rows) {
                        log::debug!(
                            "async resize_session failed for pane {pane_id} ({cols}x{rows}): {err:#}"
                        );
                    }
                }
                if let Some(value) = colors.take() {
                    if let Err(err) = client.set_terminal_colors(value) {
                        log::debug!("could not report terminal colours: {err:#}");
                    }
                }
                if let Some((width, height)) = cell_size.take() {
                    if let Err(err) = client.set_cell_pixel_size(width, height) {
                        log::debug!("could not report the cell size: {err:#}");
                    }
                }
            }
        });
    tx
}

pub enum AppEngine {
    Local(NextCoreEngine),
    Core {
        client: std::sync::Arc<CoreEngineClient>,
        /// Dedicated non-blocking input sender so interactive typing on the
        /// GUI thread never stalls waiting for a TCP round-trip or ConPTY write.
        input_tx: std::sync::mpsc::Sender<QueuedInput>,
        /// Dedicated non-blocking control sender (focus, resize, colors, cell
        /// size) with its own Core connection so tab switches never block UI.
        control_tx: std::sync::mpsc::Sender<ControlRpc>,
        /// Serves every styled read from local memory. The benchmark
        /// that mandates this: a full styled screen over IPC costs
        /// ~5ms and this window reads 20+ per frame.
        cache: FrameCache,
    },
}

/// The one Core connection this process shares between the window, the
/// MCP surface and background threads. Set once by
/// `init_from_environment` before the MCP server starts; never set in
/// Local mode.
struct CoreShared {
    client: std::sync::Arc<CoreEngineClient>,
    endpoint: String,
    token: String,
}

static CORE_SHARED: std::sync::OnceLock<CoreShared> = std::sync::OnceLock::new();

/// Why this process fell back to keeping sessions in-process, when it did.
///
/// The fallback itself is right -- a user whose Core will not come up still
/// gets a terminal. What was wrong is that the reason went to stderr, which
/// for a GUI launched from the Dock is nowhere at all: a window can run for
/// days in the arrangement the user did not choose, losing the one thing the
/// Core is for -- sessions that outlive it -- without ever saying so. Kept
/// here so the window can put it on the bar, where standing state belongs.
static CORE_FALLBACK: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The reason sessions are in-process, or `None` when the Core is attached.
pub fn core_fallback_reason() -> Option<&'static str> {
    CORE_FALLBACK.get().map(String::as_str)
}

/// Decide the engine backend for this whole process, and install the
/// matching MCP engine provider. Must run before the MCP server
/// starts: the provider slot is set-once, and an MCP surface that
/// came up on the local engine while the window talks to a Core
/// would split the world in two.
pub fn init_from_environment() -> Backend {
    // Core by default: the agent surface lives there now, so sessions
    // survive closing the window and an agent's connection survives
    // with them. `UNTERM_CORE_CLIENT=0` opts back out for anyone who
    // needs the old single-process arrangement.
    //
    // Known wart, cosmetic: reopening onto a Core that kept its
    // sessions puts the adopted-active session in the first tab, so tab
    // *order* is not preserved across a restart even though every
    // session, its scrollback and its splits are. The focused pane and
    // its contents are correct either way.
    let wants_core = !std::env::var("UNTERM_CORE_CLIENT").is_ok_and(|value| value == "0");
    if wants_core {
        match connect_core_shared() {
            Ok(()) => {
                unterm_engine::set_engine_provider(|| Box::new(CoreHostEngine));
                return Backend::Core;
            }
            Err(err) => {
                // Falling back rather than refusing to start: a user
                // whose Core will not come up still gets a terminal,
                // and the one thing they lose is said out loud.
                eprintln!(
                    "unterm: unterm-core is unavailable ({err:#}); this window keeps its \
                     sessions in-process, and they will not outlive it"
                );
                // ...but stderr is not "out loud" for a window the user
                // double-clicked, so hand the reason to the bar as well.
                let _ = CORE_FALLBACK.set(format!("{err:#}"));
            }
        }
    }
    unterm_engine::install_next_core_provider();
    Backend::Local
}

/// Which arrangement `init_from_environment` settled on.
///
/// `main` needs it to decide whether to start an MCP server of its own:
/// in Core mode the Core is already serving one, and a second would give
/// agents two different answers about the same sessions.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Local,
    Core,
}

/// What the user chose when they quit, which decides what becomes of the Core.
///
/// Set by the quit path just before it runs; read once by
/// [`stop_core_if_ours`]. The default is the plain quit -- the last window
/// closing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum QuitIntent {
    /// This front end is leaving. The Core goes too unless another front end
    /// is still attached to it, or it was started `--headless`.
    Release = 0,
    /// "Cancel and exit", "Quit all": end everything, whoever else is
    /// attached. A headless Core is still left running -- it is not a
    /// window's to end; `unterm-cli quit --all` is.
    Everything = 1,
    /// "Drain, then exit": the Core was asked to stop once its sessions end,
    /// so stopping it now would be the opposite of what was chosen. Its
    /// orphan watchdog puts a ceiling on how long that can take.
    Drain = 2,
}

static QUIT_INTENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_quit_intent(intent: QuitIntent) {
    QUIT_INTENT.store(intent as u8, std::sync::atomic::Ordering::Release);
}

fn quit_intent() -> QuitIntent {
    match QUIT_INTENT.load(std::sync::atomic::Ordering::Acquire) {
        1 => QuitIntent::Everything,
        2 => QuitIntent::Drain,
        _ => QuitIntent::Release,
    }
}

/// Set when something outside the window -- `unterm-cli quit` -- asked this
/// process to quit. The event loop reads it; see [`request_external_quit`].
static EXTERNAL_QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Ask the event loop to quit the ordinary way, from any thread.
///
/// A fuse follows: a loop that cannot get to the request within ten seconds
/// is not going to, and the caller asked for the process to be gone.
pub fn request_external_quit() {
    EXTERNAL_QUIT.store(true, std::sync::atomic::Ordering::Release);
    crate::mcp_host::wake_loop();
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(10));
        log::warn!("quit request not handled in 10s; exiting");
        stop_core_if_ours();
        std::process::exit(0);
    });
}

/// Take an external quit request, if there is one.
pub fn take_external_quit() -> bool {
    EXTERNAL_QUIT.swap(false, std::sync::atomic::Ordering::AcqRel)
}

/// Stop the Core as this process quits, if the quit calls for it.
///
/// The Core is spawned detached so that closing a window does not end the
/// shells behind it. That is right for a window, and wrong for the process
/// ending: nothing else ever stopped it, so every quit left one behind. They
/// accumulated invisibly on macOS, and on Windows they held `unterm-core.exe`
/// open, which is what made an installer ask the user to close a program that
/// has no window.
///
/// The Core makes the decision, not this process: it knows whether it was
/// started `--headless` and which front ends are attached *right now*. This
/// used to be decided here from the instance registry, where a window that
/// had been killed stayed listed and vetoed every later quit -- the Core was
/// left running with nobody to end it. An attachment is an open socket, which
/// the kernel closes when its process dies, however it dies.
///
/// The user has already been asked about live sessions by this point --
/// `close_needs_confirmation` counts them before the last window closes -- so
/// this is a plain shutdown, not a drain.
pub fn stop_core_if_ours() {
    use std::sync::atomic::Ordering;

    // Both callers are quit paths, so this is the moment the rest of the
    // process learns it is going away. It has to be said before the Core is
    // stopped, not after: the frame worker notices a dropped connection
    // within a poll interval and would start a replacement Core -- an orphan
    // that outlives us -- unless it already knows we are leaving.
    unterm_core::begin_shutdown();

    // Two paths reach a quit -- winit's `exiting`, and the explicit teardown
    // that ends this process with `exit` -- and which one runs depends on how
    // the user left. Both call this; only the first may act.
    static ALREADY_STOPPED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if ALREADY_STOPPED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(shared) = CORE_SHARED.get() else {
        return;
    };
    let intent = quit_intent();
    if intent == QuitIntent::Drain {
        log::info!("leaving unterm-core to drain; it exits once its sessions end");
        return;
    }
    let request = unterm_core::lifetime::ShutdownRequest {
        requester_pid: Some(std::process::id()),
        unless_shared: intent == QuitIntent::Release,
        unless_headless: true,
    };
    match shared.client.shutdown_when(request) {
        Ok(answer) => match answer.get("status").and_then(|status| status.as_str()) {
            Some("stopping") => log::info!("stopped unterm-core on quit"),
            _ => log::info!("left unterm-core running: {answer}"),
        },
        // Worth a line but not a failure: the Core may have exited already,
        // and there is nothing left to do about it either way.
        Err(err) => log::warn!("could not stop unterm-core on exit: {err:#}"),
    }
}

fn connect_core_shared() -> Result<()> {
    let info = unterm_core::ensure_running()?;
    let client = CoreEngineClient::connect(&info.endpoint, info.token.clone())?;
    // The config file is this process's to read; the Core just
    // applies whatever the connecting client was configured with.
    // main() stored the value in the local engine global before any
    // window opened, so it is current here.
    client.set_new_session_scrollback_lines(NextCoreEngine::new_session_scrollback_lines())?;
    CORE_SHARED
        .set(CoreShared {
            client: std::sync::Arc::new(client),
            endpoint: info.endpoint,
            token: info.token,
        })
        .map_err(|_| anyhow::anyhow!("core backend initialized twice"))
}

/// Held for the process's lifetime once attached; dropping it tells the Core
/// this front end is gone and it should go back to answering headless.
///
/// A lock rather than a `OnceLock` so `attach_host_channel` can see whether
/// one is already held: a window returning from the tray runs the same setup
/// path a first window does, and attaching twice would leave the Core
/// reasoning about a detach that means nothing.
static HOST_CHANNEL: std::sync::Mutex<Option<unterm_core::HostChannelClient>> =
    std::sync::Mutex::new(None);

/// Offer this window to the Core as the front end it can call back into.
///
/// Separate from `init_from_environment` and called later on purpose:
/// the channel is only useful once there is a window to answer with, and
/// `AppMcpHost` reads a window handle that `main` has not filled in yet
/// when the backend is chosen.
///
/// Failure is not fatal. A window that cannot attach simply leaves the
/// Core headless, which is a state the whole surface already handles --
/// worth a log line, not worth refusing to start.
pub fn attach_host_channel() {
    let Some(shared) = CORE_SHARED.get() else {
        return;
    };
    // A window returning from the tray runs `start` again, and `start`
    // attaches. The channel it would replace is the one still carrying this
    // process's answers, so a second connection would gain nothing and cost
    // the Core a detach it has to reason about.
    if HOST_CHANNEL
        .lock()
        .is_ok_and(|held| held.as_ref().is_some_and(|channel| channel.is_alive()))
    {
        return;
    }
    match unterm_core::HostChannelClient::attach(
        &shared.endpoint,
        shared.token.clone(),
        std::sync::Arc::new(crate::mcp_host::AppHostResponder),
    ) {
        Ok(channel) => {
            if let Ok(mut held) = HOST_CHANNEL.lock() {
                *held = Some(channel);
            }
            eprintln!("unterm: attached to unterm-core as its front end");
        }
        Err(err) => {
            eprintln!("unterm: could not attach to unterm-core ({err:#}); it stays headless");
        }
    }
}

/// Keep this window attached to whichever Core is running now.
///
/// The channel ends when its Core does. A Core that crashed and was replaced
/// has a new port and token, and nothing reattached: the new Core counted no
/// front end here, so another window quitting -- or its orphan watchdog --
/// stopped it and every session this window had rebuilt on it. A first attach
/// that failed left the window just as invisible. Checked from the event
/// loop's housekeeping; the reattach itself runs off it, because dropping a
/// channel waits for its thread, and that thread may be waiting for the loop.
pub fn keep_host_channel() {
    static TRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if CORE_SHARED.get().is_none()
        || unterm_core::is_shutting_down()
        || HOST_CHANNEL
            .lock()
            .is_ok_and(|held| held.as_ref().is_some_and(|channel| channel.is_alive()))
        || TRYING.swap(true, std::sync::atomic::Ordering::AcqRel)
    {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("core-host-reattach".into())
        .spawn(|| {
            let stale = HOST_CHANNEL.lock().ok().and_then(|mut held| {
                if held.as_ref().is_some_and(|channel| channel.is_alive()) {
                    None
                } else {
                    held.take()
                }
            });
            drop(stale);
            match unterm_core::read_discovery() {
                Ok(Some(info)) => match unterm_core::HostChannelClient::attach(
                    &info.endpoint,
                    info.token.clone(),
                    std::sync::Arc::new(crate::mcp_host::AppHostResponder),
                ) {
                    Ok(channel) => {
                        if let Ok(mut held) = HOST_CHANNEL.lock() {
                            if held.is_none() {
                                *held = Some(channel);
                                log::info!("reattached to unterm-core as its front end");
                            }
                        }
                    }
                    Err(err) => log::debug!("could not reattach to unterm-core yet: {err:#}"),
                },
                Ok(None) => {}
                Err(err) => log::debug!("no unterm-core to reattach to: {err:#}"),
            }
            TRYING.store(false, std::sync::atomic::Ordering::Release);
        });
    if spawned.is_err() {
        TRYING.store(false, std::sync::atomic::Ordering::Release);
    }
}

fn core_client() -> &'static std::sync::Arc<CoreEngineClient> {
    &CORE_SHARED
        .get()
        .expect("CoreHostEngine used before init_from_environment connected the core")
        .client
}

/// What the MCP surface drives in Core mode: sessions and screens from
/// the Core process, window and capture questions from this front end
/// (those never left this process -- the window lives here).
pub struct CoreHostEngine;

/// Route a call to whichever engine is live. Trait methods on both
/// sides share names and signatures, so the arms stay symmetrical.
macro_rules! route {
    ($self:ident, $engine:ident => $call:expr) => {
        match $self {
            AppEngine::Local($engine) => $call,
            AppEngine::Core { client: $engine, .. } => $call,
        }
    };
}

impl AppEngine {
    /// The backend `init_from_environment` decided on. Local is the
    /// default; a Core that connected then but cannot start a frame
    /// cache now falls back loudly rather than refusing to open a
    /// terminal -- the flag is experimental, the user's shell is not.
    pub fn from_environment() -> Self {
        if let Some(shared) = CORE_SHARED.get() {
            // The cache's update thread wakes the event loop, so a
            // screen change becomes a redraw now rather than at the
            // next timer tick -- the Core-mode replacement for the
            // engine sharing this process's memory.
            match FrameCache::start_with_notify(
                shared.endpoint.as_str(),
                shared.token.clone(),
                crate::mcp_host::request_repaint,
            ) {
                Ok(cache) => {
                    // Dedicated client connection for the GUI window thread so
                    // interactive keystrokes (`write_input` / `paste_input`)
                    // never queue behind background `stats-facts` threads
                    // calling `session.activity` on `shared.client`.
                    let ui_client = CoreEngineClient::connect(
                        shared.endpoint.as_str(),
                        shared.token.clone(),
                    )
                    .map(std::sync::Arc::new)
                    .unwrap_or_else(|_| shared.client.clone());
                    let input_client = CoreEngineClient::connect(
                        shared.endpoint.as_str(),
                        shared.token.clone(),
                    )
                    .map(std::sync::Arc::new)
                    .unwrap_or_else(|_| ui_client.clone());
                    let control_client = CoreEngineClient::connect(
                        shared.endpoint.as_str(),
                        shared.token.clone(),
                    )
                    .map(std::sync::Arc::new)
                    .unwrap_or_else(|_| ui_client.clone());
                    let input_tx = spawn_input_worker(input_client);
                    let control_tx = spawn_control_worker(control_client);
                    return AppEngine::Core {
                        client: ui_client,
                        input_tx,
                        control_tx,
                        cache,
                    };
                }
                Err(err) => {
                    eprintln!(
                        "unterm: core frame cache unavailable ({err:#}); \
                         window falls back to the in-process engine"
                    );
                }
            }
        }
        AppEngine::Local(NextCoreEngine)
    }

    /// Whether the process holding the sessions is still there.
    ///
    /// Always true in Local mode -- the engine is this process, and if
    /// it were gone there would be nobody to ask. In Core mode it goes
    /// false when the Core dies, which is the difference between a
    /// terminal that has nothing new to show and one that will never
    /// show anything again.
    pub fn sessions_reachable(&self) -> bool {
        match self {
            Self::Local(_) => true,
            Self::Core { cache, .. } => cache.is_live(),
        }
    }

    /// How many times the sessions behind this window have been replaced
    /// wholesale.
    ///
    /// Only a Core-backed window can see this change: it counts the
    /// Cores this process has outlived. A holder of pane ids that sees a
    /// new value is holding ids from a process that no longer exists.
    /// In Local mode the engine dies with the window, so it is always 0.
    pub fn session_epoch(&self) -> u64 {
        match self {
            Self::Local(_) => 0,
            Self::Core { cache, .. } => cache.epoch(),
        }
    }

    /// Whether the sessions outlive this window.
    ///
    /// What the close prompt hangs on: only a Core-backed window can
    /// honestly offer to keep running in the background, because only
    /// there do the shells belong to another process.
    pub fn sessions_outlive_this_window(&self) -> bool {
        matches!(self, Self::Core { .. })
    }

    // `drain_core` and `shutdown_core` used to live here. Both waited on the
    // Core from the UI thread, so every caller had already stopped using them
    // in favour of cloning the client and asking off-thread -- leaving two
    // spellings of the same request, one of which could freeze the window.

    pub fn pane_modes(&self, pane_id: usize) -> Result<PaneModesSnapshot> {
        match self {
            Self::Local(engine) => engine.pane_modes(pane_id),
            Self::Core { client, cache, .. } => {
                use std::collections::HashMap;
                use std::sync::{Mutex, OnceLock};
                use std::time::{Duration, Instant};

                static MODES_CACHE: OnceLock<
                    Mutex<HashMap<usize, (u64, Instant, PaneModesSnapshot)>>,
                > = OnceLock::new();
                let store = MODES_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
                let gen = cache.generation();
                if let Ok(guard) = store.lock() {
                    if let Some((cached_gen, at, modes)) = guard.get(&pane_id) {
                        if *cached_gen == gen || at.elapsed() < Duration::from_millis(120) {
                            return Ok(*modes);
                        }
                    }
                }
                let modes = client.pane_modes(pane_id)?;
                if let Ok(mut guard) = store.lock() {
                    guard.insert(pane_id, (gen, Instant::now(), modes));
                }
                Ok(modes)
            }
        }
    }

    /// One number that changes whenever anything drawn has.
    ///
    /// The idle loop asks this on every tick. In Local mode that is a
    /// revision read per pane against process memory -- cheap. Over
    /// IPC it would be a round trip per pane per tick, twenty of them
    /// on a twenty-pane window, purely to ask whether anything moved.
    /// The cache already knows, because the Core told it: answering
    /// from its counter is one atomic load and no wire at all, and it
    /// is what makes the event-driven path actually pay.
    pub fn render_generation(&self, panes: &[usize]) -> u64 {
        match self {
            Self::Local(engine) => panes
                .iter()
                .filter_map(|pane| engine.screen_revision(*pane).ok())
                .fold(0u64, |sum, value| sum.wrapping_add(value)),
            Self::Core { cache, .. } => cache.generation(),
        }
    }

    pub fn refresh_cached_frame(&self, pane_id: usize) {
        if let Self::Core { cache, .. } = self {
            cache.refresh_pane(pane_id);
        }
    }

    pub fn set_primary_pane(&self, pane_id: usize) {
        if let Self::Core { cache, .. } = self {
            cache.set_primary_pane(pane_id);
        }
    }

    pub fn set_visible_panes(&self, panes: &[usize]) {
        if let Self::Core { cache, .. } = self {
            cache.set_visible_panes(panes);
        }
    }

    /// Shared styled screen for renderers. Core mode serves an `Arc` straight
    /// from the frame cache with no grid clone; Local mode builds one snapshot
    /// per read as before and wraps it.
    pub fn styled_screen(&self, pane_id: usize) -> Result<std::sync::Arc<StyledScreenSnapshot>> {
        match self {
            Self::Local(engine) => Ok(std::sync::Arc::new(engine.read_styled_screen(pane_id)?)),
            Self::Core { client, cache, .. } => match cache.styled_screen_arc(pane_id) {
                Some(screen) => Ok(screen),
                // A genuine cache miss (a pane the cache has not seen yet):
                // fetch once. Steady-state reads never come here.
                None => Ok(std::sync::Arc::new(client.read_styled_screen(pane_id)?)),
            },
        }
    }

    /// Report kernel colors without blocking the GUI thread on a Core RPC.
    pub fn report_terminal_colors_async(
        &self,
        colors: unterm_engine::next_core::color::TerminalColors,
    ) -> Result<()> {
        match self {
            Self::Local(engine) => engine.set_terminal_colors(colors),
            Self::Core { control_tx, .. } => control_tx
                .send(ControlRpc::Colors(colors))
                .map_err(|_| anyhow::anyhow!("control worker stopped")),
        }
    }

    /// Report the cell pixel size without blocking the GUI thread on a Core RPC.
    pub fn report_cell_size_async(&self, width: u32, height: u32) -> Result<()> {
        match self {
            Self::Local(engine) => engine.set_cell_pixel_size(width, height),
            Self::Core { control_tx, .. } => control_tx
                .send(ControlRpc::CellSize(width, height))
                .map_err(|_| anyhow::anyhow!("control worker stopped")),
        }
    }

    pub fn scroll_viewport_to(&self, pane_id: usize, target: isize) -> Result<()> {
        match self {
            Self::Local(engine) => engine.scroll_viewport_to(pane_id, target),
            Self::Core { client, cache, .. } => {
                if target == isize::MAX && cache.is_viewport_at_bottom(pane_id) == Some(true) {
                    return Ok(());
                }
                client.scroll_viewport_to(pane_id, target)
            }
        }
    }

    pub fn scroll_viewport_by(&self, pane_id: usize, delta: isize) -> Result<()> {
        route!(self, engine => engine.scroll_viewport_by(pane_id, delta))
    }

    pub fn scroll_viewport_to_prompt(&self, pane_id: usize, amount: isize) -> Result<()> {
        route!(self, engine => engine.scroll_viewport_to_prompt(pane_id, amount))
    }

    pub fn report_mouse(&self, pane_id: usize, event: MouseEvent) -> Result<()> {
        route!(self, engine => engine.report_mouse(pane_id, event))
    }
}

impl SessionEngine for AppEngine {
    fn list_sessions(&self) -> Result<Vec<SessionSnapshot>> {
        match self {
            Self::Local(engine) => engine.list_sessions(),
            Self::Core { cache, .. } => Ok(cache.list_sessions()),
        }
    }

    fn get_session(&self, pane_id: usize) -> Result<SessionSnapshot> {
        route!(self, engine => engine.get_session(pane_id))
    }

    fn create_session(&self, request: CreateSessionRequest) -> Result<SessionSnapshot> {
        match self {
            Self::Local(engine) => engine.create_session(request),
            Self::Core { client, cache, .. } => {
                let session = client.create_session(request)?;
                cache.upsert_session(session.clone());
                Ok(session)
            }
        }
    }

    fn split_session(&self, request: SplitSessionRequest) -> Result<SessionSnapshot> {
        match self {
            Self::Local(engine) => engine.split_session(request),
            Self::Core { client, cache, .. } => {
                let session = client.split_session(request)?;
                cache.upsert_session(session.clone());
                Ok(session)
            }
        }
    }

    fn focus_session(&self, pane_id: usize) -> Result<()> {
        match self {
            Self::Local(engine) => engine.focus_session(pane_id),
            Self::Core {
                control_tx, cache, ..
            } => {
                // Prioritise this pane in the frame cache immediately and send
                // the Core RPC off-thread so clicking tabs never blocks the GUI.
                cache.set_primary_pane(pane_id);
                control_tx
                    .send(ControlRpc::Focus(pane_id))
                    .map_err(|_| anyhow::anyhow!("control worker stopped"))
            }
        }
    }

    fn shell(&self, pane_id: usize) -> Result<ShellSnapshot> {
        route!(self, engine => engine.shell(pane_id))
    }

    fn activity(&self, pane_id: usize) -> Result<SessionActivitySnapshot> {
        route!(self, engine => engine.activity(pane_id))
    }

    /// Every resize this front end makes is a window laying itself out, so
    /// every one of them settles: a shrink that is taken back a moment later
    /// -- a provisional window size, a backlog of events after a stall --
    /// never reaches the pane. See `NextCoreEngine::resize_session_settled`.
    fn resize_session(&self, pane_id: usize, cols: usize, rows: usize) -> Result<()> {
        match self {
            Self::Local(engine) => engine.resize_session_settled(pane_id, cols, rows),
            Self::Core { control_tx, .. } => control_tx
                .send(ControlRpc::Resize {
                    pane_id,
                    cols,
                    rows,
                })
                .map_err(|_| anyhow::anyhow!("control worker stopped")),
        }
    }

    fn destroy_session(&self, pane_id: usize) -> Result<()> {
        match self {
            Self::Local(engine) => engine.destroy_session(pane_id),
            Self::Core { client, cache, .. } => {
                let res = client.destroy_session(pane_id);
                cache.remove_session(pane_id);
                res
            }
        }
    }

    fn set_terminal_colors(
        &self,
        colors: unterm_engine::next_core::color::TerminalColors,
    ) -> Result<()> {
        route!(self, engine => engine.set_terminal_colors(colors))
    }

    fn set_cell_pixel_size(&self, width: u32, height: u32) -> Result<()> {
        route!(self, engine => engine.set_cell_pixel_size(width, height))
    }

    fn set_split_ratio(&self, pane_id: usize, first_ratio: f64) -> Result<()> {
        route!(self, engine => engine.set_split_ratio(pane_id, first_ratio))
    }
}

impl ScreenEngine for AppEngine {
    fn read_screen(&self, pane_id: usize) -> Result<ScreenSnapshot> {
        route!(self, engine => engine.read_screen(pane_id))
    }

    fn read_inline_image(
        &self,
        pane_id: usize,
        image: &str,
    ) -> Result<Option<unterm_engine::InlineImageData>> {
        route!(self, engine => engine.read_inline_image(pane_id, image))
    }

    fn read_inline_images(
        &self,
        pane_id: usize,
    ) -> Result<Vec<unterm_engine::ImagePlacementSnapshot>> {
        route!(self, engine => engine.read_inline_images(pane_id))
    }

    fn erase_scrollback(&self, pane_id: usize, include_viewport: bool) -> Result<()> {
        route!(self, engine => engine.erase_scrollback(pane_id, include_viewport))
    }

    /// The hottest call in the window. In Core mode it must stay off
    /// the wire: cache first, one direct fetch only on a genuine miss
    /// (a pane the cache has not seen yet).
    fn read_styled_screen(&self, pane_id: usize) -> Result<StyledScreenSnapshot> {
        self.styled_screen(pane_id).map(|screen| (*screen).clone())
    }

    /// Build the Cockpit pulse from the local frame cache in Core mode so
    /// `feed_cockpit` never stalls the GUI thread on per-pane IPC or
    /// deep-clones the entire styled screen grid when only the revision or
    /// last few lines are needed.
    fn read_pane_pulse(
        &self,
        pane_id: usize,
        since_revision: Option<u64>,
        tail_rows: usize,
    ) -> Result<unterm_engine::PanePulse> {
        match self {
            Self::Local(engine) => engine.read_pane_pulse(pane_id, since_revision, tail_rows),
            Self::Core { cache, .. } => cache
                .pane_pulse(pane_id, since_revision, tail_rows)
                // A frame still in flight is a miss for this poll only. Never
                // block the GUI thread on a synchronous pulse RPC.
                .ok_or_else(|| anyhow::anyhow!("pane {pane_id} frame not cached yet")),
        }
    }

    fn read_render_frame(
        &self,
        pane_id: usize,
        since_revision: Option<u64>,
    ) -> Result<RenderFrameSnapshot> {
        route!(self, engine => engine.read_render_frame(pane_id, since_revision))
    }

    fn read_visible_text(&self, pane_id: usize) -> Result<String> {
        route!(self, engine => engine.read_visible_text(pane_id))
    }

    fn read_lines(&self, pane_id: usize, start: i64, count: usize) -> Result<Vec<ScreenLine>> {
        route!(self, engine => engine.read_lines(pane_id, start, count))
    }

    fn read_scrollback(&self, pane_id: usize, limit: usize) -> Result<Vec<String>> {
        route!(self, engine => engine.read_scrollback(pane_id, limit))
    }

    fn read_scrollback_text(
        &self,
        pane_id: usize,
        request: ScrollbackTextRequest,
    ) -> Result<ScrollbackTextSnapshot> {
        route!(self, engine => engine.read_scrollback_text(pane_id, request))
    }

    fn read_styled_scrollback(
        &self,
        pane_id: usize,
        request: ScrollbackTextRequest,
    ) -> Result<StyledScrollbackSnapshot> {
        route!(self, engine => engine.read_styled_scrollback(pane_id, request))
    }

    fn search(
        &self,
        pane_id: usize,
        pattern: &str,
        mode: SearchMode,
        max_results: usize,
    ) -> Result<Vec<ScreenSearchMatch>> {
        route!(self, engine => engine.search(pane_id, pattern, mode, max_results))
    }

    fn cursor(&self, pane_id: usize) -> Result<CursorSnapshot> {
        route!(self, engine => engine.cursor(pane_id))
    }
}

impl InputEngine for AppEngine {
    fn write_input(&self, pane_id: usize, input: &str) -> Result<()> {
        match self {
            AppEngine::Local(engine) => engine.write_input(pane_id, input),
            AppEngine::Core {
                client, input_tx, ..
            } => {
                if input_tx
                    .send(QueuedInput::Write {
                        pane_id,
                        text: input.to_string(),
                    })
                    .is_ok()
                {
                    Ok(())
                } else {
                    client.write_input(pane_id, input)
                }
            }
        }
    }

    fn paste_input(&self, pane_id: usize, text: &str) -> Result<()> {
        match self {
            AppEngine::Local(engine) => engine.paste_input(pane_id, text),
            AppEngine::Core {
                client, input_tx, ..
            } => {
                if input_tx
                    .send(QueuedInput::Paste {
                        pane_id,
                        text: text.to_string(),
                    })
                    .is_ok()
                {
                    Ok(())
                } else {
                    client.paste_input(pane_id, text)
                }
            }
        }
    }
}

impl RecordingEngine for AppEngine {
    fn start_recording(&self, pane_id: usize) -> Result<RecordingStartResult> {
        route!(self, engine => engine.start_recording(pane_id))
    }

    fn stop_recording(&self, pane_id: usize) -> Result<RecordingStopResult> {
        route!(self, engine => engine.stop_recording(pane_id))
    }

    fn recording_status(&self, pane_id: usize) -> Result<RecordingStatusSnapshot> {
        route!(self, engine => engine.recording_status(pane_id))
    }

    fn attach_recording_trace(&self, pane_id: usize, trace_id: String) -> Result<Vec<String>> {
        route!(self, engine => engine.attach_recording_trace(pane_id, trace_id))
    }

    fn export_markdown(
        &self,
        pane_id: usize,
        target_path: Option<String>,
    ) -> Result<RecordingExportResult> {
        route!(self, engine => engine.export_markdown(pane_id, target_path))
    }
}

impl HealthEngine for AppEngine {
    fn health(&self) -> Result<EngineHealthSnapshot> {
        route!(self, engine => engine.health())
    }
}

impl SessionEngine for CoreHostEngine {
    fn list_sessions(&self) -> Result<Vec<SessionSnapshot>> {
        core_client().list_sessions()
    }

    fn get_session(&self, pane_id: usize) -> Result<SessionSnapshot> {
        core_client().get_session(pane_id)
    }

    fn create_session(&self, request: CreateSessionRequest) -> Result<SessionSnapshot> {
        core_client().create_session(request)
    }

    fn split_session(&self, request: SplitSessionRequest) -> Result<SessionSnapshot> {
        core_client().split_session(request)
    }

    fn focus_session(&self, pane_id: usize) -> Result<()> {
        core_client().focus_session(pane_id)
    }

    fn shell(&self, pane_id: usize) -> Result<ShellSnapshot> {
        core_client().shell(pane_id)
    }

    fn activity(&self, pane_id: usize) -> Result<SessionActivitySnapshot> {
        core_client().activity(pane_id)
    }

    fn resize_session(&self, pane_id: usize, cols: usize, rows: usize) -> Result<()> {
        core_client().resize_session(pane_id, cols, rows)
    }

    fn destroy_session(&self, pane_id: usize) -> Result<()> {
        core_client().destroy_session(pane_id)
    }

    fn set_terminal_colors(
        &self,
        colors: unterm_engine::next_core::color::TerminalColors,
    ) -> Result<()> {
        core_client().set_terminal_colors(colors)
    }

    fn set_cell_pixel_size(&self, width: u32, height: u32) -> Result<()> {
        core_client().set_cell_pixel_size(width, height)
    }

    fn set_split_ratio(&self, pane_id: usize, first_ratio: f64) -> Result<()> {
        core_client().set_split_ratio(pane_id, first_ratio)
    }
}

impl ScreenEngine for CoreHostEngine {
    fn read_screen(&self, pane_id: usize) -> Result<ScreenSnapshot> {
        core_client().read_screen(pane_id)
    }

    fn read_inline_image(
        &self,
        pane_id: usize,
        image: &str,
    ) -> Result<Option<unterm_engine::InlineImageData>> {
        core_client().read_inline_image(pane_id, image)
    }

    fn read_inline_images(
        &self,
        pane_id: usize,
    ) -> Result<Vec<unterm_engine::ImagePlacementSnapshot>> {
        core_client().read_inline_images(pane_id)
    }

    fn erase_scrollback(&self, pane_id: usize, include_viewport: bool) -> Result<()> {
        core_client().erase_scrollback(pane_id, include_viewport)
    }

    fn read_styled_screen(&self, pane_id: usize) -> Result<StyledScreenSnapshot> {
        core_client().read_styled_screen(pane_id)
    }

    fn read_render_frame(
        &self,
        pane_id: usize,
        since_revision: Option<u64>,
    ) -> Result<RenderFrameSnapshot> {
        core_client().read_render_frame(pane_id, since_revision)
    }

    fn read_visible_text(&self, pane_id: usize) -> Result<String> {
        core_client().read_visible_text(pane_id)
    }

    fn read_lines(&self, pane_id: usize, start: i64, count: usize) -> Result<Vec<ScreenLine>> {
        core_client().read_lines(pane_id, start, count)
    }

    fn read_scrollback(&self, pane_id: usize, limit: usize) -> Result<Vec<String>> {
        core_client().read_scrollback(pane_id, limit)
    }

    fn read_scrollback_text(
        &self,
        pane_id: usize,
        request: ScrollbackTextRequest,
    ) -> Result<ScrollbackTextSnapshot> {
        core_client().read_scrollback_text(pane_id, request)
    }

    fn read_styled_scrollback(
        &self,
        pane_id: usize,
        request: ScrollbackTextRequest,
    ) -> Result<StyledScrollbackSnapshot> {
        core_client().read_styled_scrollback(pane_id, request)
    }

    fn search(
        &self,
        pane_id: usize,
        pattern: &str,
        mode: SearchMode,
        max_results: usize,
    ) -> Result<Vec<ScreenSearchMatch>> {
        core_client().search(pane_id, pattern, mode, max_results)
    }

    fn cursor(&self, pane_id: usize) -> Result<CursorSnapshot> {
        core_client().cursor(pane_id)
    }
}

impl InputEngine for CoreHostEngine {
    fn write_input(&self, pane_id: usize, input: &str) -> Result<()> {
        core_client().write_input(pane_id, input)
    }

    fn paste_input(&self, pane_id: usize, text: &str) -> Result<()> {
        core_client().paste_input(pane_id, text)
    }
}

impl RecordingEngine for CoreHostEngine {
    fn start_recording(&self, pane_id: usize) -> Result<RecordingStartResult> {
        core_client().start_recording(pane_id)
    }

    fn stop_recording(&self, pane_id: usize) -> Result<RecordingStopResult> {
        core_client().stop_recording(pane_id)
    }

    fn recording_status(&self, pane_id: usize) -> Result<RecordingStatusSnapshot> {
        core_client().recording_status(pane_id)
    }

    fn attach_recording_trace(&self, pane_id: usize, trace_id: String) -> Result<Vec<String>> {
        core_client().attach_recording_trace(pane_id, trace_id)
    }

    fn export_markdown(
        &self,
        pane_id: usize,
        target_path: Option<String>,
    ) -> Result<RecordingExportResult> {
        core_client().export_markdown(pane_id, target_path)
    }
}

impl HealthEngine for CoreHostEngine {
    fn health(&self) -> Result<EngineHealthSnapshot> {
        core_client().health()
    }
}

// Window and capture questions never left this process: the window
// lives here, and next-core's impls of these already route to the
// front end via `mcp_host()` without touching session state.
impl WindowEngine for CoreHostEngine {
    fn focus_current_instance_window(&self, window_id: Option<u64>) -> Result<WindowFocusResult> {
        WindowEngine::focus_current_instance_window(&NextCoreEngine, window_id)
    }

    fn active_pane_id(&self) -> Result<Option<u64>> {
        WindowEngine::active_pane_id(&NextCoreEngine)
    }

    fn pane_locations(&self) -> Result<std::collections::HashMap<u64, PaneLocation>> {
        WindowEngine::pane_locations(&NextCoreEngine)
    }

    fn scroll_viewport_to(&self, pane_id: usize, target: isize) -> Result<ViewportScrollResult> {
        WindowEngine::scroll_viewport_to(&NextCoreEngine, pane_id, target)
    }

    /// This process has a window, so it can have another.
    ///
    /// The request is left for the event loop rather than served here: a
    /// window can only be made where winit hands out an `ActiveEventLoop`,
    /// and this call arrives on an MCP thread. The id is settled now
    /// regardless, because the caller is waiting to be told which window it
    /// just asked for.
    fn open_window_on(
        &self,
        cwd: Option<std::path::PathBuf>,
        profile: Option<String>,
        command: Vec<String>,
    ) -> Result<u64> {
        Ok(unterm_engine::request_window_on(cwd, profile, command))
    }
}

impl CaptureEngine for CoreHostEngine {
    fn capture_screen_image(&self, include_base64: bool) -> Result<serde_json::Value> {
        CaptureEngine::capture_screen_image(&NextCoreEngine, include_base64)
    }

    fn capture_window_image(
        &self,
        title_filter: Option<&str>,
        pid_filter: Option<u32>,
        include_base64: bool,
    ) -> Result<serde_json::Value> {
        CaptureEngine::capture_window_image(&NextCoreEngine, title_filter, pid_filter, include_base64)
    }

    fn capture_region_image(
        &self,
        left: i32,
        top: i32,
        width: usize,
        height: usize,
        include_base64: bool,
    ) -> Result<serde_json::Value> {
        CaptureEngine::capture_region_image(&NextCoreEngine, left, top, width, height, include_base64)
    }
}

impl HostEngine for CoreHostEngine {
    fn name(&self) -> &'static str {
        "unterm-core"
    }
}

/// The agent-facing state this window draws but does not own.
///
/// Suggestions, the Insights numbers and the audit trail all live
/// wherever the MCP surface does. That used to be this process always;
/// with the surface in a Core it is over there, and a window reading its
/// own empty copy would draw an empty Inbox next to a Core full of work.
///
/// Named exactly like the `unterm_mcp::handler` functions they stand in
/// for, so the call sites read the same and the only thing that changed
/// is which process answers.
pub mod mcp_state {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use unterm_mcp::handler::{InsightsMcpSnapshot, Suggestion};

    const MCP_POLL_TTL: Duration = Duration::from_millis(250);

    static SUGGESTIONS_CACHE: OnceLock<Mutex<HashMap<u64, (Instant, Vec<Suggestion>)>>> =
        OnceLock::new();
    static INSIGHTS_CACHE: OnceLock<Mutex<HashMap<usize, (Instant, InsightsMcpSnapshot)>>> =
        OnceLock::new();

    fn invalidate_mcp_caches() {
        if let Some(lock) = SUGGESTIONS_CACHE.get() {
            if let Ok(mut map) = lock.lock() {
                map.clear();
            }
        }
        if let Some(lock) = INSIGHTS_CACHE.get() {
            if let Ok(mut map) = lock.lock() {
                map.clear();
            }
        }
    }

    pub fn pending_suggestions_for_pane(pane_id: u64) -> Vec<Suggestion> {
        static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        match super::CORE_SHARED.get() {
            // A Core that cannot answer is reported as "nothing
            // pending" rather than as an error: this is drawn every
            // frame, and a failed fetch must not become a dialog.
            Some(shared) => {
                let cache = SUGGESTIONS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
                let mut current = Vec::new();
                if let Ok(guard) = cache.lock() {
                    if let Some((at, cached)) = guard.get(&pane_id) {
                        current = cached.clone();
                        if at.elapsed() < MCP_POLL_TTL {
                            return current;
                        }
                    }
                }
                if !REFRESHING.swap(true, std::sync::atomic::Ordering::AcqRel) {
                    let client = shared.client.clone();
                    if std::thread::Builder::new()
                        .name("mcp-suggestions-refresh".into())
                        .spawn(move || {
                            let fresh = client.pending_suggestions(pane_id).unwrap_or_default();
                            let mut changed = false;
                            if let Some(lock) = SUGGESTIONS_CACHE.get() {
                                if let Ok(mut guard) = lock.lock() {
                                    changed = guard.get(&pane_id).map_or(!fresh.is_empty(), |(_, old)| {
                                        old.len() != fresh.len()
                                            || old.iter().zip(fresh.iter()).any(|(a, b)| a.id != b.id)
                                    });
                                    guard.insert(pane_id, (Instant::now(), fresh));
                                }
                            }
                            REFRESHING.store(false, std::sync::atomic::Ordering::Release);
                            if changed {
                                crate::mcp_host::request_repaint();
                            }
                        })
                        .is_err()
                    {
                        REFRESHING.store(false, std::sync::atomic::Ordering::Release);
                    }
                }
                current
            }
            None => unterm_mcp::handler::pending_suggestions_for_pane(pane_id),
        }
    }

    pub fn accept_suggestion(id: &str, run_immediately: bool) -> Result<String, String> {
        invalidate_mcp_caches();
        match super::CORE_SHARED.get() {
            Some(shared) => shared
                .client
                .accept_suggestion(id, run_immediately)
                .map_err(|err| format!("{err:#}")),
            None => unterm_mcp::handler::accept_suggestion(id, run_immediately),
        }
    }

    pub fn dismiss_suggestion(id: &str) -> Result<(), String> {
        invalidate_mcp_caches();
        match super::CORE_SHARED.get() {
            Some(shared) => shared
                .client
                .dismiss_suggestion(id)
                .map_err(|err| format!("{err:#}")),
            None => unterm_mcp::handler::dismiss_suggestion(id),
        }
    }

    pub fn insights_mcp_snapshot(recent_audit_limit: usize) -> InsightsMcpSnapshot {
        static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        match super::CORE_SHARED.get() {
            Some(shared) => {
                let cache = INSIGHTS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
                let mut current = InsightsMcpSnapshot::default();
                if let Ok(guard) = cache.lock() {
                    if let Some((at, cached)) = guard.get(&recent_audit_limit) {
                        current = cached.clone();
                        if at.elapsed() < MCP_POLL_TTL {
                            return current;
                        }
                    }
                }
                if !REFRESHING.swap(true, std::sync::atomic::Ordering::AcqRel) {
                    let client = shared.client.clone();
                    if std::thread::Builder::new()
                        .name("mcp-insights-refresh".into())
                        .spawn(move || {
                            let fresh = client.insights(recent_audit_limit).unwrap_or_default();
                            if let Some(lock) = INSIGHTS_CACHE.get() {
                                if let Ok(mut guard) = lock.lock() {
                                    guard.insert(recent_audit_limit, (Instant::now(), fresh));
                                }
                            }
                            REFRESHING.store(false, std::sync::atomic::Ordering::Release);
                        })
                        .is_err()
                    {
                        REFRESHING.store(false, std::sync::atomic::Ordering::Release);
                    }
                }
                current
            }
            None => unterm_mcp::handler::insights_mcp_snapshot(recent_audit_limit),
        }
    }

    pub fn audit_gui_write(method: &str, pane_id: u64, detail: &str) {
        match super::CORE_SHARED.get() {
            // Best-effort, as it always was: an audit line that cannot
            // be written must not stop the action it describes.
            Some(shared) => {
                let _ = shared.client.audit_gui_write(method, pane_id, detail);
            }
            None => unterm_mcp::handler::audit_gui_write(method, pane_id, detail),
        }
    }
}
