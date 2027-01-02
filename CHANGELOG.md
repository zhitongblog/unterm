# Changelog

## v0.76.7 — 2027-01-02

### Fixed

- **Eliminate Silent Windows Memory & Kernel Pool Creep (`unterm-app/src/git.rs`, `statsbar.rs`, `unterm-render/src/gpu.rs`, `unterm-services/src/cockpit/review.rs`, `unterm-engine/src/next_core/process_tree.rs`).**
  - **Adaptive Git Polling (#91 + panel backoff):** backs off idle status-bar `git status` polling from 2 s up to 30 s (and 10 s while the Git side panel is open), watching `.git/HEAD`, `.git/index`, and `.git/logs/HEAD` mtimes (including worktrees) to catch commits, checkouts, amends, resets, and `git add` without spawning Windows `git` + child + `conhost.exe` triples — stopping drivers that leak kernel pool per process start from consuming gigabytes over days.
  - **Reusable DX12/GPU Buffers:** `unterm-render` now reuses a persistent uniform buffer, a grow-only vertex buffer, a cached `blank_image_view`, and a CPU vertex scratch vector via `queue.write_buffer` instead of allocating and destroying fresh DX12 buffers on every frame.
  - **Idle Auto-Checkpoint Deduplication & Backoff:** `cockpit::review::record_auto_checkpoint` resolves repository roots in pure Rust without spawning `git`, deduplicates by **tree SHA** (fixing the bug where timestamped commit SHAs never matched and wrote a fresh dangling commit + 6 `git` spawns every 60 s on idle agent panes), and backs off up to 5 minutes while unchanged.
  - **Persistent Background Worker Threads:** replaced per-second / per-2 s OS thread creation in `statsbar`, `process_tree`, and `git` polling with single persistent channel-fed worker threads, eliminating ~100k daily OS thread creations (`DLL_THREAD_ATTACH/DETACH` churn on Windows) and keeping `procinfo`'s thread-local Windows process snapshot cache warm.
- **API Agent Key Storage (`unterm-settings/src/api_agent.rs`, #89).**
  - Stores API agent credentials in the OS credential store instead of plain config files.

### Added

- **Automated Dev Maintenance Workflow (`unterm-settings/src/dev_work.rs`, #90).**
  - Collects feedback, runs coding agents in isolated branches, and opens draft PRs automatically.

## v0.76.6 — 2026-12-26

### Fixed

- **Eliminate Repeated High-Risk Approval Prompts From External `agent.trust` / `agent.untrust` Calls (`unterm-mcp/src/handler.rs`).**
  - Refuses `agent.trust` and `agent.untrust` from self-identified external MCP clients *before* entering `gate_risky`, logging the refusal to the audit trail instead of popping up a pointless `Risk::Destructive` confirmation card that would still be rejected even after the user clicked Allow (preventing background polling clients from triggering minute-by-minute approval storms).

## v0.76.5 — 2026-12-26

### Fixed

- **1-Click Clear Input Now Clears Full Multi-Line Prompts (`unterm-app/src/window.rs`).**
  - Upgraded `clear_input_box` (both the hover-reveal `⌫ 清空输入` pill and the `ClearInput` command/shortcut) from a single-line `Ctrl+U`/`Ctrl+K` to a safe, screen-height-adaptive multi-line sweep (`Down` → `Ctrl+E` → `Ctrl+K` → `Ctrl+U` + `Backspace`) that clears every line of multi-line pastes, `Shift+Enter` prompts, and soft-wrapped CJK paragraphs regardless of cursor row — without sending `Ctrl+C` (never aborts running commands/generations), `Ctrl+D` (never exits empty shells), or bare `Delete` (never prints `~` in default `zsh`).
  - Automatically adapts to Kitty keyboard protocol (`CSI u`, used by `agy` and modern AI CLIs) and `application_cursor_keys` (`DECCKM`), while preserving single-key `Esc` (`RevertLine`) for plain Windows PowerShell / `cmd.exe` and preventing AI CLIs running inside PowerShell from being misclassified as plain shells.
- **Windows IME Stale `GCS_RESULTSTR` Replay & Duplicate Commit Fix (`unterm-app/src/win_chrome.rs`, `window.rs`).**
  - Eliminated the Windows IMM32 / `winit-0.30` bug where cancelling a pinyin composition (`Backspace` / `Esc` / `Shift` / focus change) or ending a partial composition (`GCS_RESULTSTR | GCS_COMPSTR` in WeType / Sogou) caused `WM_IME_ENDCOMPOSITION` to re-read IMM32's uncleared `GCS_RESULTSTR` buffer and re-insert previously processed Chinese text into the input box.
  - Added a unified `ImeDedupState` state machine in the Win32 subclass that snapshots `GCS_RESULTSTR` at `WM_IME_STARTCOMPOSITION`, tracks active commits, suppresses stale `WM_IME_ENDCOMPOSITION` replays (while preserving intentional repeat phrases and genuine Hangul end-only commits), and deduplicates trailing `WM_IME_CHAR` and orphan `WM_IME_COMPOSITION` messages.

## v0.76.4 — 2026-12-25

### Improved

- **Smart Auto-Approve On by Default & Unified Across All Surfaces (`unterm-gateway`, `unterm-services`, `unterm-mcp`, `unterm-settings`, `unterm-app`).**
  - Enabled Smart Auto-Approve (`auto_approve = true` under `Balanced`) by default across external MCP clients, native GUI, Web Settings, and hosted Console sessions (fixing the gap where Unterm itself did not wire `set_client_autonomy` for external MCP clients).
  - Separated everyday development commands (workspace `rm`/`del`/`Remove-Item`, `kill`/`pkill`/`taskkill`, non-force `git push`/`git reset`/`git checkout`/`git clean`, `ssh`, `curl -X POST`, `gh pr/issue`, `brew`/`winget`/`apt` installs) from genuine catastrophic red lines (`is_catastrophic_command`: root/home/system deletion, disk format/shutdown, `sudo`/`runas`/`curl | sh`/`reg delete`, `git push --force`/`--delete`, `terraform destroy`, `kubectl delete`, cloud deletions, `npm`/`cargo` publish, credentials, payments, and browser send/publish commits).
  - Made `[A] Auto (session)` (`本会话自动批`) genuinely suppress repeat shell prompts for that agent during the current session, and fixed Web Settings `/api/console/run-settings` reading `.settings` so autonomy changes persist cleanly on refresh.
- **High-Contrast Alert Card, Auto-Switch to Asking Agent & Clickable Waiting-Agent Jump Pill (`unterm-app/src/window.rs`, `confirm.rs`, `unterm-mcp/src/handler.rs`).**
  - Replaced the thin monochrome confirmation strip with a prominent 2-row floating ember/amber alert card featuring an outer glow, 5px warning stripe, risk badge (`⚠ 高危破坏拦截` / `🔐 敏感凭证审批` / `💳 资金操作审批` / `🌐 外部发布审批`), explicit agent + Tab/Pane location, highlighted monospace command box, and pixel-accurate colored action pills (`Enter 允许` / `A 本会话自动批` / `Esc 拒绝`).
  - Automatically switches focus to the asking agent's Tab & Pane (resolving `pane_id` directly or via connection caller pane / Cockpit agent snapshot) and triggers OS attention (`UserAttentionType::Critical`) so users never confuse which agent is asking.
  - Added a clickable amber floating jump pill when a background tab's CLI agent enters `WaitingForUser`, jumping straight to that agent's tab and pane on click.

### Fixed

- **Windows Elevated Instance Visibility & Stale `PATH` Shadowing Diagnostics (`unterm-cli/src/instance.rs`, `client.rs`, `setup_ai.rs`, #88).**
  - `unterm-cli instance list` on Windows now inspects live `unterm.exe` processes via native Win32 Toolhelp32 and reports a clear note whenever an elevated (Administrator) Unterm instance is running outside non-elevated UIPI reach.
  - `product_version_mismatch` errors now display both the active CLI path and any detected official install path, and `unterm-cli setup-ai` explicitly warns when an older `unterm-cli` earlier on `PATH` (such as `~/.cargo/bin`) shadows the installed binary.

## v0.76.3 — 2026-12-23

### Added

- **Built-In Agent Skill Auto-Distribution (`assets/skills/unterm/SKILL.md`, `unterm-cli/src/setup_ai.rs`).**
  - Ships a canonical `SKILL.md` teaching AI agents when and how to drive Unterm via MCP and the 18 core `unterm-cli` commands, including `$UNTERM_PANE` self-pane safety rules.
  - `unterm-cli setup-ai` automatically installs it into the shared standard path (`~/.agents/skills/unterm/SKILL.md`) and into every detected agent's skills directory across all 9 supported agents (Claude Code, Antigravity CLI, Codex CLI, Gemini CLI, Kimi Code, Qwen Code, Cursor `.cursor/skills` + `.cursor/rules/unterm.mdc`, Windsurf, and OpenCode). Managed files are idempotent, never overwrite user-authored skills, and uninstall cleanly with `--remove`.
- **Automatic Cross-Platform CLI `PATH` Setup & One-Line Installer Readiness (`unterm-cli/src/setup_ai.rs`, `web/public/install.sh`, `web/public/install.ps1`).**
  - On macOS and Linux, `setup-ai` generates managed `~/.local/bin/{unterm-cli,unterm}` wrappers and ensures `~/.local/bin` is on login shell `PATH` (`~/.zshrc`, `~/.bashrc`, `~/.profile`); on Windows, it ensures the `unterm-cli.exe` directory is on user `HKCU\Environment\Path` (covering portable ZIP installs as well as MSI).
  - `install.sh` and `install.ps1` automatically run `unterm-cli setup-ai` at the end of installation so MCP, Skills, and CLI `PATH` are ready immediately.
  - Upgraded `setup-ai.stamp` in `unterm-mcp/src/server.rs` with a fast detected-agent fingerprint so newly installed agents auto-sync on the next Unterm launch.
- **IDE External Terminal Integration & `--prefer-unterm` Agent Takeover Mode (`unterm-cli/src/setup_ai.rs`, `cockpit_hooks.rs`, `agent.rs`).**
  - Automatically wires `terminal.external.*Exec` to Unterm for Cursor, Windsurf, VS Code, and Antigravity IDE (respecting existing custom user terminals unless `--prefer-unterm` is passed).
  - Adds `unterm-cli setup-ai --prefer-unterm` for stronger agent routing instructions plus an optional non-blocking Claude Code `PreToolUse(Bash)` hook (`unterm-cli agent prefer-unterm-hook`) that nudges Bash calls to Unterm while Unterm is running, supports `UNTERM_STRICT_TAKEOVER=1` for strict blocking, and passes through transparently whenever Unterm is offline.
- **OS-Level Default Terminal Across Windows 11, macOS & Linux (`unterm-cli/src/default_terminal.rs`, `defterm_bridge.rs`, `unterm-app/src/win_defterm.rs`, `args.rs`, `installer/Unterm.wxs`, `ci/deploy.sh`).**
  - **Windows 11**: Full Microsoft `ITerminalHandoff` / `ITerminalHandoff2` / `ITerminalHandoff3` COM `LocalServer32` (`CLSID {9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}`) with 256-bit authenticated localhost raw-VT/resize bridge (`_defterm-bridge`), native Win32 Registry `HKCU\Console\%%Startup` (`DelegationTerminal` + `PackagedCom`-aware `OpenConsole` `DelegationConsole`) with backup/restore, and MSI CLSID + `App Paths` pre-registration.
  - **macOS**: Direct CoreServices LaunchServices FFI registering `ai.unzoo.unterm` as the default handler for `.command` shell scripts (`com.apple.terminal.shell-script`) with backup/restore.
  - **Linux**: Writes `~/.config/xdg-terminals.list` (`ai.unzoo.unterm.desktop`), updates GNOME `gsettings` and KDE `kdeglobals`, registers `/usr/bin/x-terminal-emulator` via `.deb` `DEBIAN/postinst` & `prerm` (`update-alternatives`), and adds `-e` / `-x` / `--working-directory` / `-Embedding` CLI compatibility in `unterm`.

## v0.76.2 — 2026-12-21

### Fixed

- **Windows WeType (微信输入法) Multi-Character Chinese Drop & Directory-Click Freeze (`unterm-app/src/win_chrome.rs`, `links.rs`, `window.rs`, `ime.rs`, `crash_report.rs`).**
  - Recovers orphan `WM_IME_COMPOSITION (GCS_RESULTSTR)` and `WM_IME_CHAR` surrogate pairs in `win_chrome.rs` plus multi-character `Unidentified` key bursts in `window.rs` so long Chinese sentences committed by third-party IMEs like WeType (微信输入法) past 20+ characters are never silently dropped by `winit-0.30`.
  - Decouples Windows folder/file path `ShellExecuteW` opens onto a background worker thread with `CoInitializeEx(COINIT_APARTMENTTHREADED)` and strips Windows `file:///` leading slashes, eliminating UI-thread freezes when clicking local document or directory paths.
- **Full-Product Security Hardening (`unterm-settings`, `unterm-mcp`, `unterm-gateway`, `unterm-services`, `unterm-profile`, `unterm-cli`, `unterm-app`).**
  - Replaced non-cryptographic `fastrand` in `remote.rs` with OS CSPRNG (`getrandom`) for Ed25519 keys, 6-digit pairing codes, and device bearer tokens; enforced `0o600` atomic file writes; removed wildcard `Access-Control-Allow-Origin: *`; restricted `/preview/<port>` to likely dev ports (excluding all live Unterm ports) and `GET`/`HEAD` for `readonly` devices.
  - Blocked DNS rebinding on Web Settings (`server.rs` loopback `Host` header check), tightened loopback URL host validation in `connectors.rs` & `api_agent.rs`, capped preview proxy bodies at 16 MiB, restricted git checkpoints to `refs/unterm/checkpoints/*`, and fixed UTF-8 slicing panics in `harness.rs` & `installer.rs`.
  - Upgraded `agent.trust`/`agent.untrust` to `Risk::Destructive`, added constant-time MCP token comparison + 8 MiB line cap, gated `session.create` (`command`/`argv`/`profile`), enforced fail-closed anonymous TCP handling on destructive MCP calls, added process locking around the audit hash chain, and included SQLite `-wal`/`-shm` sidecars in upgrade snapshots.
  - Removed Windows `cmd /C start` shell-injection fallback in `links.rs`, safely shell-quoted dropped file paths in `window.rs`, redacted tokens and added `--` SSH argument separation in `remote_core.rs`, and hardened SSH config generation (`0o600` + control-char rejection).
- **Core Engine, PTY & GUI Reliability (`pty`, `unterm-core`, `unterm-engine`, `unterm-render`, `unterm-app`).**
  - Fixed inverted `TerminateProcess` error checks and `Future::poll` HANDLE use-after-close in `pty/src/win/mod.rs`; made Unix `close_random_fds()` zero-allocation async-signal-safe (`SYS_close_range` on Linux).
  - Preserved `CoreClient`'s `BufReader` across `core.host` protocol upgrades to prevent first-frame drops; cleaned all auxiliary maps on `FrameCache::evict()`; bounded CSI/OSC parser buffers; fixed split UTF-8 recovery in `pty_io.rs`; moved PTY teardown off-thread to prevent blocking & zombies.
  - Bounded `GlyphAtlas` growth (`MAX_ATLAS_DIM = 4096`) and validated `upload_image` dimensions; fixed split-pane focus desync (`split_in`), CJK preedit overlay z-order, multi-pane mouse coordinates & click-to-focus order, macOS `Cmd+<key>` literal leakage, `Live::configure` preserving Windows `Mailbox` present mode, visible parked-window redraws, Linux X11/Wayland clipboard persistence, emoji font selection by filename, and `catch_unwind` + poison-safe locks + `WM_NCDESTROY` cleanup across macOS/Windows FFI callbacks.

### Improved

- **~6 MB Binary Slimming & Focused CLI (`unterm-app`, `unterm-render`, `unterm-cli`).**
  - Replaced the 140k-line static `unicode_names.rs` table with a curated developer symbol set (removing ~6 MB of binary bloat while keeping full Emoji and Nerd Font pickers) and removed 4.5k lines of unused `unterm-render/src/{backend,consumer}.rs` dead code.
  - Decluttered `unterm-cli --help` from 47 subcommands down to 18 core daily/agent commands (legacy and secondary commands remain 100% functional and listed in `unterm-cli reference`).
- **AtomGit Auto-Update Fallback, Persistent Update Pill & Windows MSI Polish (`unterm-settings`, `unterm-services`, `unterm-app`, `packaging`, `installer`).**
  - Added automatic AtomGit mirror fallback with `SHA256SUMS` verification in both `update_check.rs` and `updater.rs` (also supports `UNTERM_MIRROR=atomgit`).
  - Added a persistent clickable `↑ vX.Y.Z` update pill in the status bar.
  - Removed `auto_updates true` from the Homebrew cask so `brew upgrade --cask unterm` works without `--greedy`.
  - Replaced hidden PowerShell actions in `installer/Unterm.wxs` with native `taskkill.exe /F /T` (zero AV/EDR heuristic trigger) and automatically added `[INSTALLFOLDER]` to the system `PATH`.

## v0.76.1 — 2026-12-20

### Fixed

- **Windows ConPTY Freeze & Unresponsive Tab Clicking (`unterm-engine`, `unterm-app`).**
  - Moved `ResizePseudoConsole()` (`ResizeSession`) and `ClosePseudoConsole()` (`DestroySession`, dropped off-thread on `pty-teardown`) out from under the global `NextCoreRuntime::write()` lock so a blocked `conhost.exe` pipe on one pane can no longer deadlock the entire `unterm-core` process.
  - Decoupled PTY terminal-query replies from `handles.screen.lock()` and the PTY output reader thread via a bounded non-blocking channel (`sync_channel(64)` → `next-core-pty-reply`), eliminating ConPTY reader/writer pipe deadlocks.
  - Moved Core-mode `focus_session`, `resize_session`, terminal colors, and cell pixel-size RPCs onto a dedicated coalescing `unterm-control-rpc` worker with its own Core connection, making tab clicks instant and non-blocking on the GUI thread.
  - Cleared any stuck `occluded` state upon direct mouse clicks or keyboard input so Windows restore/lock transitions can never silently suppress tab-switch redraws.
- **IME Candidate Selection Failure After >2s Pause or Paging (`unterm-app/src/window.rs`).**
  - Handled Windows `VK_PROCESSKEY` (`NamedKey::Process`) before any preedit sweep so active IME candidate selection is never torn down.
  - Removed the unconditional 2-second preedit timeout that called `set_ime_allowed(false)` mid-selection whenever a user paused or paged through CJK candidates; on macOS, orphan preedit cleanup now runs only after an actual `ime_watch` input-source switch followed by 300ms of IME silence.

## v0.76.0 — 2026-12-20

### Added

- **Plugins Runtime (`unterm-settings/src/plugins.rs`, `unterm-services/src/tool_risk.rs`, `unterm-core`, #77 / #87).**
  - Run companion plugin processes alongside Core with manifest-declared control pages, i18n-aware settings & role bindings, stable port reuse on restart, and risk-annotated MCP tools automatically wired into managed agents.
- **Connectors with Agent-Isolated Secrets (`unterm-settings/src/connectors.rs`, `unterm-cli`, #78 / #87).**
  - Connect online services (GitHub, Linear, Stripe, Notion, Jira, and custom MCP servers) to managed agents via `unterm-cli connector-stdio`, keeping credentials in the OS credential store so secrets never enter agent prompts or environments.
- **Built-in API Agent, Qwen Code & Kimi Code CLI Management, and Model Discovery (`unterm-settings/src/api_agent.rs`, `agent_models.rs`, `unterm-cli/src/api_agent.rs`, #79 / #87).**
  - Added a built-in OpenAI/Anthropic-compatible API agent (including domestic coding-plan presets), managed Qwen Code & Kimi Code CLI support, and a `/api/agents/models` discovery endpoint.
- **Event-Driven Watchers, Flexible Schedules & Long-Lived Helpers (`unterm-settings/src/console_watch.rs`, `watch_mail.rs`, `watch_calendar.rs`, `console_tasks.rs`, `helpers.rs`, #80 / #87).**
  - Trigger tasks automatically on webpage, folder, IMAP mail, or calendar changes; added weekday, interval, and one-shot schedules; added long-lived helper delegation (`agent_session.delegate` / `agent_session.handover`) and per-agent scoped tool filtering.
- **Browser Consequence Reviewer & Learned Notification Rules (`unterm-services/src/consequence.rs`, `reviewer.rs`, `unterm-settings/src/tell_rules.rs`, #81 / #87).**
  - Intercepts high-consequence browser actions (sending, publishing, paying, deleting) for reviewer authorization with single-use submission approval, and learns user notification preferences from replies.
- **Mobile Remote Cockpit over LAN / Tailscale (`unterm-settings/src/mobile_one.rs`, `assets/mobile/product.html`, #82 / #87).**
  - View live conversations, approve actions, take over handovers, and launch tasks directly from a phone over LAN or Tailscale without cloud relays.

### Performance & Polish

- **Stable Scrollback During Claude Code / Ink Repaints & 38% Faster Full Repaints (`unterm-engine/src/next_core/history.rs`, `next_core.rs`, #86).**
  - Application-initiated `CSI 3 J` now preserves a scrolled-back reader's viewport via `clear_keeping_viewport()` and holds replaced lines (`HistoryBuffer::held`) across chunked ConPTY repaint frames so scrolling back never jumps or snaps to the tail.
  - Recycles cleared scrollback row buffers (up to 4,096 rows) during repaints, cutting 3,000-line repaint p50 from 7.8 ms to 4.8 ms (~38% faster).
- **Liquid Obsidian Chrome Polish & Ghost Completion De-ghosting (`unterm-app/src/chrome.rs`, `ghost.rs`, `window.rs`, #86).**
  - Refined dark smoked-glass shell surface, neutral row hover/selection stops, top-bar indicator dot (amber only when attention is needed), and agent icon accenting.
  - Ghost predictions now yield when the shell already renders its own prediction (PSReadLine / fish / zsh-autosuggestions) and wait for keystroke echo before drawing, eliminating double-text and ghost-letter artifacts.

### Fixed

- **Windows Antivirus False-Positive Elimination (`unterm-mcp/src/win_capture.rs`, `unterm-services/src/i18n/detect.rs`, `unterm-cli/src/i18n/mod.rs`, `unterm-protocol`, #74 / #83).**
  - Replaced hidden `-EncodedCommand` PowerShell screenshots with direct Win32 GDI capture (`BitBlt` / `PrintWindow`), replaced hidden `reg.exe` locale probes with direct Win32 registry APIs, and disabled background self-updates when embedded inside another product.
- **Clean Launch Environment for New Terminals (`unterm-services/src/process_env.rs`, #76 / #84).**
  - Core now strips launcher-inherited session markers (`NO_COLOR`, `CLAUDECODE`, `CLAUDE_CODE_*`) before spawning panes so colors work and nested `claude` sessions are no longer rejected.
- **Windows Benchmarks, UTF-8 Slicing & CRLF Branding (`unterm-engine/bench-next-core.ps1`, `unterm-settings/src/assets.rs`, `unterm-settings/src/tell_rules.rs`).**
  - Forced UTF-8 decoding in `bench-next-core.ps1` for CJK Windows locales, fixed multi-byte UTF-8 boundary slicing on Chinese replies, and made settings page palette replacement tolerate Windows CRLF checkouts.

## v0.75.6 — 2026-12-17

### Fixed

- **Periodic Stutter & Typing Lag Under Multi-Session / Heavy Output (`unterm-engine`, `unterm-core`, `unterm-app`, `unterm-services`).**
  - Replaced hot-path full session snapshots and styled-screen cloning with lightweight `SessionWatchSnapshot` watch probes, phased cursor/scrollback/title/cwd resolution, shared `Arc` styled-screen reads (`read_styled_screen_if_changed`), direct `pane_pulse` reads, compact style serde, and throttled (`200ms`) child-liveness probing.
  - Coalesced Core `FrameCache` updates and events, with shorter background batching (`96ms`) and throttled hidden-pane refresh (`800ms`) driven by GUI visibility hints; Core's event watcher now tracks only lightweight revision/dead transitions.
  - Moved GUI housekeeping off the UI thread with coalescing workers: color/cell-size reporting, last-session saves, agent publishing, server-info reads, and throttled (`1500ms`) cockpit peer-status scanning; the cockpit feed no longer issues duplicate pulse/title RPCs per frame.
- **Release Update-Check Crash on Transient Network Failures (`unterm-settings`).**
  - Replaced `http_req 0.11` — whose spawned reader thread panics on `recv()` network failure, aborting the whole release GUI under `panic = "abort"` — with the workspace `reqwest` blocking client in both the GitHub update check and Unzoo Browser calls, and removed the unused `http_req` dependency.
  - Added bounded connect/total timeouts (`5s`/`15s` for the GitHub update check, `2s`/`12s` for Unzoo Browser requests) and HTTP error-status checks.

## v0.75.5 — 2026-12-13

### Fixed

- **Windows PID-Reuse Resilience for Single-Process Multi-Window Forwarding (`unterm-services/src/server_info.rs`, `unterm-app/src/forward.rs`).**
  - Verified `127.0.0.1:<mcp_port>` reachability in `claim_compat_files_if_needed()` so a stale `active.json` whose PID was recycled by Windows for an unrelated process is reclaimed instead of blocking new instances forever.
  - Updated `ForwardClient::connect_registered()` to fall through across `list_live_instances()` when `active.json` points to an unreachable recycled-PID port.
- **Windows MSI `OpenConsole.exe` Cleanup Escaping (`installer/Unterm.wxs`).**
  - Replaced `[System.StringComparison]` / `{ try { ... } }` in `WixQuietExec` PowerShell command lines with brace-free `Where-Object Path -like ($dir + '*')` so Windows Installer's `Formatted` string parser no longer strips the filter block.

## v0.75.4 — 2026-12-13

### Fixed

- **Single-Process Multi-Window Forwarding for "Open in Unterm" (`unterm-app/src/forward.rs`, `unterm-app/src/lib.rs`, `unterm-app/src/window.rs`).**
  - Forwarded non-`--tab` launches (such as Windows Explorer's "Open in Unterm" / "Open Unterm here" or re-launching `unterm.exe`) to the running GUI instance via `instance.new_window` (carrying `cwd` and `command`) and brought the newly opened window to the foreground.
  - Eliminated duplicate GUI processes attaching to the same `unterm-core`, which previously caused both windows to adopt identical copies of every tab, fight over PTY resizes, lag, and disrupt input in the original window when the second window closed.
- **CI Gate Sync (`ci/next-core-gui-pane.ps1`).**
  - Updated `sidebar::tests::` gate count to 38 and registered the new `fit_subtitle` and `custom_title` tests as required checks.

## v0.75.3 — 2026-12-08

### Fixed & Polished

- **Folder-First Sidebar Tabs & Subtitle Layout (`unterm-app/src/sidebar.rs`, `unterm-app/src/window.rs`).**
  - Made lone-project sidebar tabs lead with their folder name on line one (putting agent/task + branch on line two) so multiple projects running the same AI agent no longer collapse into identical rows, while preserving user-renamed tab titles (`custom_title`) with highest priority.
  - Rewrote `fit_subtitle` to preserve the `·` separator when truncating long left segments and budget branch width dynamically, eliminating `…⎇` collisions and wasted right-side space.
  - Reserved a consistent `agent_icon_gutter` when agent rows are present so plain shell tabs align vertically with agent tabs.
- **Windows MSI Upgrade `OpenConsole.exe` Cleanup (`installer/Unterm.wxs`).**
  - Added path-scoped `WixQuietExec` custom actions before `InstallValidate` and `InstallFiles` to stop Unterm processes and only Unterm's bundled `[INSTALLFOLDER]OpenConsole.exe` (never touching Windows Terminal's `OpenConsole.exe`), preventing Restart Manager "unable to close OpenConsole" upgrade prompts.
- **Website Release-Window Download Links (`web/functions/api/download.ts`, `web/src/lib/release.ts`).**
  - Pinned GitHub download URLs to `/releases/download/${tag}` instead of `/releases/latest/download` so site builds during a release window never 404.

## v0.75.2 — 2026-12-05

### Fixed

- **AI Agent Auto-Registration in Core Mode & Path Sync (`unterm-mcp`, `unterm-cli`).**
  - Completed `setup-ai` automatic registration when running in standalone/Core mode, synced `unterm-cli` path changes across installations by canonicalizing executables and stripping Windows `\\?\` verbatim prefixes, and switched non-`--install` `setup-ai` runs to offline manifest detection to eliminate multi-second network waits.
  - Updated Cockpit hooks and stamp comparison so moving or reinstalling `Unterm.app` automatically re-wires agent MCP configs.
- **Windows Console `Ctrl+C` Protection Order (`unterm-services/src/interrupt.rs`).**
  - Re-registered the `SetConsoleCtrlHandler` swallow handler after `AttachConsole` so `FreeConsole` + `AttachConsole` cannot reset handler protection before `GenerateConsoleCtrlEvent`.
- **CI & macOS Build Hygiene (`unterm-app`, `.github/workflows/ci.yml`, `ci/`).**
  - Switched retired `macos-14` runner to `macos-latest`, synchronized next-core gate test counts, and removed macOS `objc_class` deprecation warnings.

## v0.75.1 — 2026-12-01

### Fixed

- **Unclickable Window After Minimize/Restore (`unterm-app/src/window.rs`).**
  - Subclassed macOS `NSVisualEffectView` (`UntermBackdropView`) with a `hitTest:` override returning `nil` so AppKit subview reordering on minimize/deminiaturize or Space switches can never intercept mouse clicks.
  - Reset stale pointer drags, held mouse buttons, quick menus, and modifier keys on `WindowEvent::Focused(false)`, and cleared `occluded` + synced swapchain size to `inner_size()` on `WindowEvent::Focused(true)`.
  - Accepted valid `>= 200×80` `WindowEvent::Resized` restore events on Windows even if `is_minimized()` lags by a frame.
- **Comfortable Default & Minimum Window Size (`unterm-app/src/window.rs`).**
  - Raised default initial window floor to `1120 × 700` logical pixels, added `with_min_inner_size(560 × 360)`, and ignored corrupted `< 560 × 360` saved restore geometries.

## v0.75.0 — 2026-11-30

### Added & Redesigned

- **Liquid Obsidian × SoloMD Warm Ember Orange Design System (`DESIGN.md`, `unterm-app`, `unterm-settings`, `web`).**
  - **Real macOS Behind-Window Smoked-Glass Vibrancy (`unterm-app/src/window.rs`):** enabled native `NSVisualEffectView` (`NSVisualEffectMaterialHUDWindow` + `BehindWindow` + Metal `PostMultiplied` alpha) across the top bar, left sidebar, right Git dock, file tree, and 7pt inset margin, framing an independent rounded `#0E0E0C` floating obsidian terminal canvas with a 1px specular glass rim and SoloMD warm ember orange (`#FF9F40`) cursor.
  - **High-Contrast Twin Glass Panes Brand Logo (`assets/icon/`, `unterm-app/src/brand.rs`, `unterm-settings`, `web`):** shipped the new warm-orange back pane + porcelain-white `>_` front pane icon across macOS `.icns`, Windows `.ico`, Linux `hicolor`, macOS menu bar tray template, Web Settings, and official website.
  - **Refined Top Bar & Minimalist Sidebar (`unterm-app/src/window.rs`, `topbar.rs`, `ui_tokens.rs`):** added pixel-centered obsidian Dynamic Island title pill with glowing orange halo, removed boxy toolbar containers, moved `+` New Session cleanly into the `[Logo] UNTERM  +` sidebar header (right-click for Shell Selector), removed footer clutter and boxy `>_` icons on plain shell rows, and fixed Windows top-bar Dynamic Island overlap & split-pane inset edge clipping.
  - **Unified Secondary Surfaces (`unterm-app/src/window.rs`, `unterm-settings`, `web`):** upgraded Shell Selector, Command Palette, Search Bar (`Cmd+F`), Mobile QR Modal, Web Settings (5-group nav + mini terminal theme preview cards), Mobile Pocket Cockpit, and the official `unterm.app` website to the Liquid Obsidian × SoloMD Warm Ember Orange aesthetic.

## v0.74.1 — 2026-11-29

### Fixed

- **Windows Web Settings Launch Parity (`unterm-app/src/links.rs`, `window.rs`, `unterm-settings/src/server.rs`, `lib.rs`).**
  - Replaced `cmd /C start` browser launch on Windows with native Win32 `ShellExecuteW(..., "open", uri, ..., SW_SHOWNORMAL)` (keeping `cmd /C start` only as fallback), eliminating `cmd.exe` quoting quirks and console flashes so clicking Settings opens the browser Web Settings reliably just like macOS.
  - Exported in-process `unterm_settings::served_port()` for `resolve_settings_http_port()`, and added lazy on-demand startup of the local Web Settings HTTP server in `open_settings()` when a non-admin window has not recorded an HTTP port yet.
- **Mobile Pocket Cockpit Terminal Screen Sync (`unterm-settings/src/remote.rs`, `assets/mobile/index.html`).**
  - Fixed terminal screen synchronization returning empty output on mobile: `screen.text` returns a `lines` array rather than a `text` field; added `extract_screen_text` in both Rust backend and mobile frontend (trimming trailing empty viewport rows) and fixed `fetch_pane_scrollback_for_handoff` to pass `tail_lines`.
  - Fixed `pane_id === 0` being overwritten by `!state.watchedPane`, and switched periodic WebSocket snapshots on the Terminal tab to update `#termScreenPre` in place so typing in `#cmdInput` is never interrupted.

## v0.74.0 — 2026-11-28

### Added

- **IDE-Grade Input Line Editing (`unterm-app/src/select.rs`, `window.rs`).**
  - **Retained active selection after mouse release:** dragging to select text keeps the highlight visible after releasing the mouse button so pressing `Backspace`, `Delete`, or `Cmd+X` / `Ctrl+Shift+X` immediately edits the selection cleanly.
  - **Click-to-move cursor inside active input lines:** clicking any character on the active shell or AI Coding CLI input line (Claude Code, Codex, Agy) moves the cursor directly to that column (handling CJK wide characters and soft-wrapped multi-line inputs while ignoring links, historical scrollback, and alternate-screen apps).
  - **Type-to-replace & paste-to-replace selection:** typing printable characters or pasting (`Cmd+V` / `Ctrl+Shift+V`) while an input-line selection is active automatically deletes the selected span and inserts the new text.
- **Daily Cost Budget Alerts in Telemetry HUD (`unterm-app/src/telemetry.rs`, `window.rs`).**
  - Wired `UNTERM_DAILY_BUDGET_USD` and `DailyTelemetrySummary::budget_alert()` directly into the Cross-Session Daily Telemetry Summary palette, surfacing live normal (`✓`), 80% warning (`⚠`), and 100% exceeded (`⛔`) budget status rows.
- **AI Prompt Template Library (`unterm-app/src/prompts.rs`, `palette.rs`, `window.rs`).**
  - Added Command Palette `✨ AI Prompt Templates` with 6 built-in bilingual developer templates (Git Diff Code Review, Regression Tests, Root-Cause Debug, Performance Audit, Security Audit, PR Summary) plus custom user templates loaded from `~/.unterm/prompts.json`.

## v0.73.1 — 2026-11-27

### Added

- **Direct Selection Delete & Cut Inside Active Input Lines (`unterm-app/src/select.rs`, `window.rs`).**
  - Drag-selecting text inside the active shell or AI Coding CLI input line (Claude Code, Codex, Agy) and pressing `Backspace` or `Delete` now deletes only the selected span directly (computing exact cursor moves and backspaces, handling CJK wide-character cells and soft-wrapped multi-line inputs cleanly).
  - Added `Cmd+X` (macOS) / `Ctrl+Shift+X` (Windows & Linux) to cut the selected input span to the clipboard and delete it in one step.
  - Automatically ignores selections in historical scrollback output or alternate-screen apps (`vim`, `less`, `htop`, `tmux`) so prompts are never accidentally edited.

## v0.73.0 — 2026-11-27

### Added

- **Global 16-Language Support Across Desktop, CLI, Web Settings & Website (`unterm-services`, `unterm-cli`, `web`).**
  - Expanded desktop UI, CLI, Web Settings, OS locale auto-detection, and website from 9 to **16 global languages**: English (`en-US`), 简体中文 (`zh-CN`), 繁體中文 (`zh-TW`), 日本語 (`ja-JP`), 한국어 (`ko-KR`), Español (`es-ES`), Português (Brasil) (`pt-BR`), Deutsch (`de-DE`), Français (`fr-FR`), Italiano (`it-IT`), Русский (`ru-RU`), العربية (`ar-SA`, with RTL layout on web), हिन्दी (`hi-IN`), Tiếng Việt (`vi-VN`), Bahasa Indonesia (`id-ID`), and Türkçe (`tr-TR`).
  - All 7 newly added desktop locale dictionaries (`es.json`, `pt-BR.json`, `ru.json`, `ar.json`, `vi.json`, `id.json`, `tr.json`) maintain 100% key and placeholder parity (683 keys) with `en.json`.
- **Daily Cost Budget Alerts (`unterm-app/src/telemetry.rs`).**
  - Added configurable daily USD spend budget evaluation (`UNTERM_DAILY_BUDGET_USD`, `DailyTelemetrySummary::budget_alert`, `BudgetLevel::Warning` at 80%, `BudgetLevel::Exceeded` at 100%) with concise HUD badges (`⚠ $8.50 / $10.00 (85%)`, `⛔ $10.50 / $10.00 (105%)`).
- **Website Positioning, Agent Landing Pages & SEO/GEO Upgrade (`web`, `README.md`).**
  - Repositioned Unterm around **Claude Code · Codex · Agy CLI** with an 8-item Native Terminal Pain Points section translated across all 16 languages.
  - Added dedicated landing pages (`/for/claude-code`, `/for/codex`, `/for/agy`) and `/compare/windows-terminal` across all 16 languages, dynamic build-time `sitemap.xml` (262 URLs with `hreflang`), and refreshed `llms.txt` / `llms-full.txt`.

## v0.72.1 — 2026-11-26

### Fixed

- **Eliminated Windows typing latency & UI-thread stalls (`unterm-app`, `unterm-core`).**
  - Enabled 1ms OS timer resolution on Windows (`winmm::timeBeginPeriod(1)` with RAII `timeEndPeriod(1)` on exit) in both `unterm-app` and `unterm-core`, removing Windows' default 15.6ms timer quantization across `EventHub`, input echo wakeups, and `winit::ControlFlow::WaitUntil`.
  - Moved `AppEngine::Core` `write_input` / `paste_input` onto a dedicated non-blocking coalescing worker thread (`unterm-input-tx`), preventing Win32 keyboard input from blocking on TCP round-trips or ConPTY stalls and coalescing rapid consecutive keystrokes into a single IPC write.
  - Lowered DX12 swapchain `desired_maximum_frame_latency` from `2` to `1`, preferred tear-free `PresentMode::Mailbox` on Windows when supported, and dropped active-typing `frame_due` throttling from `8ms` to `1ms`.
- **Eliminated Windows console black-box flashes (`unterm-cli`, `unterm-services`, `unterm-core`).**
  - Added `CREATE_NO_WINDOW` (`0x0800_0000`) to `unterm-cli`'s Windows `reg query` locale detection (`i18n/mod.rs`), `mcp-trim`, `remote-core`, and `update` version probes so launching `agy` / MCP hosts never flashes a `cmd.exe` / `reg.exe` window.
  - Cherry-picked hidden-console `Ctrl+C` helper fix (`#73` `6163702`, `interrupt.rs`, `unterm-core`, `unterm-cli`) so `unterm-core` no longer drops its hidden console on `Ctrl+C` (which previously caused subsequent `OpenConsole.exe` launches to flash black windows or crash the background Core).
- **Hardened `process_e2e` parallel isolation (`unterm-core/tests/process_e2e.rs`).**
  - Added a `Mutex` guard to `StateDirEnv` so `a_killed_core_is_replaced_without_restarting_the_client` no longer races with sibling tests under parallel `cargo test`.

## v0.72.0 — 2026-11-24

### Added

- **Native Fleet Arena (`unterm-app/src/arena.rs`, `palette.rs`, `window.rs`).**
  - Launch 2–3 AI coding agents (`Claude`, `Codex`, `Agy`) simultaneously in isolated Git worktrees from the native Command Palette, monitor live `+added -deleted` diff stats per branch, and 1-click **Pick Winner & Squash-Merge** with automatic cleanup of losing worktrees and temporary branches.
- **Cross-Session Daily Agent Telemetry Summary (`unterm-app/src/telemetry.rs`, `window.rs`).**
  - Aggregates token usage, estimated USD cost, peak context occupancy, and task success rate across all active agent panes into a native Daily Telemetry HUD.
- **OSC 133 Command Block Navigation & Search-to-AI Context Feed (`command_block.rs`, `search.rs`, `window.rs`).**
  - Added 1-click **Jump to Last Failed Command Block** and **Command Blocks Overview & Jump** in the Command Palette.
  - Upgraded the terminal search bar with `Ctrl+S` and a `✦AI` action button to send the current search match and surrounding context lines directly into the active AI Agent pane.
- **Remote Core over SSH MVP (`unterm-cli/src/remote_core.rs`, `window.rs`).**
  - Added `unterm-cli remote-core attach / list / detach` to establish keepalive `ssh -N -L` port-forwarding tunnels to a remote `unterm-core --headless` (with automatic remote `core.json` probing), plus a native Command Palette tunnel viewer.
- **Release Automation & Package Manifest Consistency (`ci/check-pkg-manifests.sh`, `ci/release-mac.sh`, `release-linux.yml`, `release-windows.yml`).**
  - Added optional `CF_PAGES_DEPLOY_HOOK` website rebuild triggers to release scripts/workflows and a version-consistency gate across workspace crates, Windows MSI, website endpoints, and Homebrew/Scoop/winget templates.

### Fixed

- **100% Parallel Workspace Test Isolation (`unterm-services`, `unterm-settings`, `unterm-core`).**
  - Introduced crate-wide RAII environment isolation (`test_env::IsolatedEnv` / `test_env::EnvGuard`) and `Send`-safe `TestServerWorker` gating so `cargo test --workspace` passes 100% in default multi-threaded mode without `--test-threads=1`.
- **Windows CI & Build Cleanliness (`unterm-engine/verify-next-core-size-budget.ps1`, `unterm-settings/src/agent_run.rs`).**
  - Recalibrated `MaxCoreSourceLines` to `18100` to reflect `v0.71.22`–`v0.71.32` ECMA-48/reflow/OSC-133 kernel additions, and removed the unused `skill_env` dead-code warning in `unterm-settings`.

## v0.71.32 — 2026-11-23

### Fixed

- **Eliminated GUI UI-thread stalls across `unterm-app`, `unterm-core`, `unterm-engine`, and `unterm-services`.**
  - Removed blocking process-tree and IPC `SessionEngine::activity` probes from the render, session-restore, and status hot paths, and hardened background cache refresh coalescing in `unterm-core`.
- **Headless MCP E2E verification (`unterm-core/tests/process_e2e.rs`).**
  - Updated `headless_mcp_serves_sessions_without_any_gui` to assert immediate fail-closed denial on above-ceiling destructive commands (`git push --force`) under the default `Balanced` autonomy policy.

### Added

- **1-Click Clear Input & Polished UI Overlays (`window.rs`, `palette.rs`, `keys.rs`, `i18n/locales/*.json`).**
  - Added a 1-click **Clear Input** floating pane micro-pill and Command Palette action (`command.clear_input`) localized across all 9 supported languages, along with refined overlay hit-testing and visual polish.

## v0.71.31 — 2026-11-20

### Added

- **MCP Protocol & CLI Expansion for Worktree Studio, Agent Telemetry, Command Blocks, and Unzoo Synergy (165 MCP methods / 38 CLI commands).**
  - Added 9 new MCP tools (`worktree.list`, `worktree.create`, `worktree.merge`, `worktree.remove`, `telemetry.status`, `screen.last_command`, `unzoo.status`, `unzoo.preview`, `unzoo.bridge_errors`) with full gateway risk-band classification in `unterm-gateway`.
  - Added `unterm-cli worktree {list, create, merge, remove}`, `unterm-cli telemetry status`, and `unterm-cli unzoo {status, preview, bridge-errors}`.
- **`OSC 133` Command Block Actions & Elapsed Duration Micro-Pills (`command_block.rs`, `window.rs`).**
  - Extracts the most recent executed command and its clean stdout/stderr output between shell prompts (POSIX / Zsh / Starship / PowerShell) for 1-click **Copy Last Command Clean Output** and **Send Last Command & Output to Active AI Agent Pane**.
  - Upgraded the corner failure diagnosis micro-pill to display command execution duration alongside exit status (`● AI 诊断 · exit 1 · 4.2s`).
- **Unterm × Unzoo Full-Stack Self-Healing Workflow (`unzoo_hub.rs`, `window.rs`).**
  - Live dev-server URL auto-sniffer surfaces a floating corner micro-pill (`🦁 Unzoo 预览 :5173`) whenever a pane starts a localhost server (`localhost`, `127.0.0.1`, `0.0.0.0`), opening the Unzoo Browser Synergy Hub on click.
  - Added 1-click **Bridge Unzoo Browser Errors to Terminal AI Agent (Self-Heal)** to feed frontend console/network errors directly into the active terminal AI coding agent pane.

## v0.71.30 — 2026-11-19

### Fixed

- **Eliminated repeated background console/terminal window popups (`worktree.rs`, `git.rs`, `review.rs`, `window.rs`, `links.rs`, `remote.rs`, `server.rs`, `agent_run.rs`, `updater.rs`, `verification.rs`, `records.rs`, `gcloud.rs`, `runtime.rs`).**
  - Replaced the sidebar's 3-second background `git diff --numstat` / `git ls-files` polling thread (`worktree::cached_diff_stat`) with a zero-process read from `git::cached_dirty_count`, and gated `git::branch_hint`'s `request_repaint()` on actual status changes so idle windows never enter a self-perpetuating repaint-and-spawn loop.
  - Fixed a debounce gap in `cockpit::review::record_auto_checkpoint` where unchanged working trees (`sha == latest.sha`) returned early without updating the debounce timestamp, causing `statsbar` to spawn 6 `git` processes per second after the first 60 seconds.
  - Added `CREATE_NO_WINDOW` (`0x0800_0000`), `Stdio::null()`, `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `GIT_OPTIONAL_LOCKS=0`, and `--no-pager --no-ext-diff --no-textconv` across all background subprocess invocations on Windows.

## v0.71.29 — 2026-11-19

### Added

- **Native Git Worktree Parallel Studio (`worktree.rs`).**
  - Create isolated Git worktrees (`<repo>.worktrees/<slug>` on branch `wt/<slug>`) in one click from the `+ New Session ▾` menu, Command Palette, or `⚡` Agent Inbox (`W`), optionally auto-launching `claude`, `agy`, `codex`, or `gemini`.
  - Non-blocking background `git diff --numstat` sampling displays live `+added -deleted` change badges next to branch names in the left sidebar (` branch +42 -12`).
  - Supports 1-click Squash-Merge back into the main repository worktree with automatic worktree cleanup.
- **Interactive Inline Git Diff Review & Single-File Actions (`git.rs`).**
  - Upgrades the right-docked Git panel (`Cmd+Shift+G`) with color-coded status glyphs (`M`, `A`, `??`, `D`), hover highlights, and click-to-inspect unified diff hunks (also reachable via `D` in the `⚡` Agent Inbox).
  - Supports 1-click **Send File Diff to Active AI Agent**, **Revert Single File to HEAD** (with an automatic pre-revert safety checkpoint), and **Open File in Editor at First Changed Line**.
- **AI Agent Telemetry, Context Pressure & Cost HUD (`telemetry.rs`).**
  - Extracts live context-window occupancy (`ctx %` and `% context left`), token counts, and session cost (`$X.XX`) from active CLI agent screens (`T` in the `⚡` Agent Inbox), grading pressure (`Normal`, `Elevated 70%+`, `Critical 85%+`) and offering 1-click `/compact` or Cross-Agent Handoff.
- **SSH Remote Agent Roaming & Same-Directory Session Clone (`ssh_roam.rs`).**
  - Detects active `ssh [-p PORT] user@host` sessions and remote prompt titles (`user@host: ~/path`), displaying `🌐 host · ~/remote/path` in the sidebar and offering 1-click remote session cloning into the same remote working directory (`S` in the `⚡` Agent Inbox).
- **Unzoo Browser Synergy Hub & Guided Onboarding (`unzoo_hub.rs`).**
  - Sniffs live local dev-server URLs (`http://localhost:3000`, `http://localhost:5173`, etc.) from terminal panes for 1-click managed preview in **Unzoo Browser** (`U` in the `⚡` Agent Inbox or top-right `▾` menu).
  - Surfaces live local MCP binding and capability lease controls (Bind, Pause/Resume Leases, Unbind & Revoke), plus a guided download and onboarding flow (`https://unzoo.com`) when Unzoo Browser is not yet installed.
- **Refined Window Chrome Hierarchy & 110ms GPU Micro-Animations (`chrome.rs`, `topbar.rs`, `sidebar.rs`, `ui_tokens.rs`, `window.rs`).**
  - Unified top-bar right action capsule (removing the duplicate `⚙` gear in quiet mode), centered title pill container, high-contrast active sidebar cards with `3pt × 16pt` selection pills, first-party accent coloring for all AI agent icons (`✦`, `✻`, `󰋘`, `◇`), expanded sidebar footer breathing room, and 110ms `ease_out_cubic` flyout entrance & selection pill glide animations.

## v0.71.28 — 2026-11-17

### Fixed

- **Real-time cross-process Appearance theme switching between Web Settings (`unterm-core`) and GUI windows (`unterm-app`).**
  - Polls `~/.unterm/theme.json` modification time (`remembered_mtime`) every 180ms in `unterm-app`'s event loop so theme changes saved by `unterm-core` (`POST /api/theme`) or `unterm-cli theme` in a separate process immediately apply to all active and parked native windows (`apply_theme` + `sync_frame` + `report_terminal_colors` + `request_redraw`).
  - Prevents the bundled default `assets/unterm.conf` `[colors]` block (`#111315` / `#e8eaed`) from overriding light or custom themes (`Daylight`, `Notion Light`, `Midnight`, `Classic`, `Agent Inbox`) persisted in `~/.unterm/theme.json`.
  - Synchronizes Web Settings CSS custom properties (`--unterm-bg`, `--unterm-surface`, `--unterm-ink`, `--unterm-accent`, etc.) via `syncDocumentTheme(id)` in `app.js` so the Web Settings UI itself switches between dark and light palettes immediately upon clicking a theme card.
- **Separated primary GitHub Release download button from dedicated AtomGit mainland China mirror button on `unterm.app`.**
  - Ensures `/api/download?v=<tag>` always redirects to GitHub Releases while only `/api/download?v=<tag>&mirror=atomgit` routes to AtomGit CDN.

## v0.71.27 — 2026-11-16

### Added

- **Central multi-agent delegation (`agent_session.delegate`), human terminal takeover (`agent_session.handover`), live ANSI Console terminal & `mcp-trim` token optimization (#73).**
  - Adds `agent_session.delegate` so a lead AI agent can dispatch subtasks to other configured agents (`claude`, `codex`, `agy`, `opencode`, `gemini`), wait for completion, and collect structured file artifacts while automatically closing temporary tabs and worktrees on completion or cancellation.
  - Adds `agent_session.handover` so an agent can pause on login, 2FA, or CAPTCHA gates, notify the user in the Console/terminal, and resume automatically once the user completes the step.
  - Streams colorized ANSI terminal output history and incremental deltas to the Console UI with direct keyboard forwarding so users can watch and operate agent terminals in real time.
  - Adds `--mcp-trim` for governed agent sessions (`claude`, `codex`, `opencode`), exposing only the core orchestration MCP tools and saving ~30,000 prompt tokens per request.
  - Applies risk-graded `Autonomy` (`PauseOnWrite`, `PauseOnDestructive`, `Autonomous`) per command when external MCP clients write to terminals, plus one-click error diagnosis when a terminal command exits non-zero.
- **Refined 7-theme native UI craft, high-contrast split-pane focus rings & one-screen Quick Start.**
  - Ships 7 curated native themes (**Obsidian**, **Carbon**, **Solarized Dark**, **Dracula**, **Nord**, **Daylight**, **Paper Light**) with full palette synchronization across the unified 36px top bar, pill tabs, split panes, command palette, and 26px bottom status bar.
  - Enhances multi-pane split visibility with a high-contrast `2px` active focus border, glowing top accent bar, `✦ ACTIVE` pill indicator, and dimmed inactive pane backdrop.
  - Redesigned the first-run onboarding into a concise, single-screen Quick Start card.

### Fixed

- **Eliminated typing stutter under multi-session load (`SessionActivity` lock contention & main-thread IPC stalls).**
  - Moves `process_tree::snapshot` outside `unterm-core`'s global runtime mutex (`read_snapshot_concurrent`) and adds a 500ms per-PID process-tree cache (`snapshot_cached`), preventing `ps` subprocess calls from blocking `WriteInput` across active sessions.
  - Releases `session.screen.lock()` before resolving working directories in `session_snapshots`, avoids cloning `StyledScreenSnapshot` when the viewport is already at the bottom, and skips redundant `FrameCache::bump()` when session metadata is unchanged.
  - Adds a 650ms active-typing window (`note_user_input` / `user_typing_recently`) that pauses background process-table sweeps and status housekeeping while the user is typing, paired with 1ms fast polling in `EventHub::wake_for_input`.

## v0.71.26 — 2026-11-12

### Added

- **Zero-stall input pipeline (`ui_client` dedicated IPC channel, condvar wakeup & memory caches).**
  - Separates high-priority keyboard/mouse input (`write_input`, `resize_pane`, `send_mouse`) onto a dedicated persistent IPC connection (`ui_client`) in `EngineBackend`, completely isolating typing from background status, inbox, and sidebar polling on `client`.
  - Adds a `Condvar`-backed wakeup (`EventHub::wake` / `EventHub::wait_timeout`) in `unterm-core`, lowers active event cadence from `16ms` to `6ms` (~165 Hz), and triggers an immediate `2ms` post-write echo wake so TUI agents (`agy`, `claude`, `codex`) reflect typed characters without frame stalls.
  - Caches `pane_modes` (`bracketed_paste`, `app_cursor`, `mouse_mode`, `alt_screen`) and `mcp_state` in memory (updated via `EventHub` push events + 500ms background refresh), removing synchronous IPC round-trips from the keyboard hot path and per-frame status bar rendering.
- **Native in-window Settings Center (`⚙` / `Cmd+,`).**
  - Replaces the external browser redirect on clicking the title-bar `⚙` button or pressing `Cmd+,` with an instant, keyboard-driven native in-window Settings Center (`open_native_settings`), grouping Appearance, Font & Cursor, Opacity & Blur, AI Agent one-click MCP setup (`Command::SetupAiAgents`), Keybindings, and Config Reload, while keeping **Web Console & Advanced Settings** one keystroke away.
- **Active Agent Inspection, cross-pane `Y/N` Quick Approve & Sidebar Hover Peek.**
  - Upgrades `Ctrl+Shift+I` into an **Agent & Task Inspection (`智能体与任务巡检`)** overlay that scans all background panes across tabs/splits, attaches a live 2-line terminal tail preview to every active agent (`agy`, `claude`, `codex`, `gemini`, `opencode`, `qwen`, `kimi`), and highlights panes waiting for `[y/n]` confirmation with amber badges.
  - Supports pressing `Y` or `N` directly inside the inspection overlay to send `y\r` / `n\r` to a background agent pane without switching tabs, and adds hover preview cards (`append_sidebar_peek`) when hovering background tabs in the left sidebar.
  - Adds a bespoke 4-point sparkle vector icon (`✦`) for Antigravity (`agy`) in the sidebar and status bar, and refines tab, status-bar, and inspection-card geometry against Windows Terminal Fluent 2 and macOS HIG specifications.
- **Risk-graded autonomy, multi-turn Console task threads, dedicated managed browser, local agent sign-in & skill plugins (#68–#72).**
  - Adds risk-graded `Autonomy` (`PauseOnWrite`, `PauseOnDestructive`, `Autonomous`) with unified `tool_risk` and shell `command_risk` classification across hosted sessions and Console tasks (#68).
  - Adds multi-turn conversation threads (`follow_up`), structured outputs (`extract_outputs`), and explicit stop endpoints for Console tasks (#69).
  - Launches a dedicated managed browser profile (`~/.unterm/browser-profile`) for Unterm tasks so users can log in once without CDP conflicts with their daily browser (#70).
  - Supports starting local CLI sign-in flows (`claude`, `codex`, `gemini`, `agy`) directly from Web Settings (`POST /api/agents/<id>/sign-in`) and installing curated skill plugins (`~/.unterm/skills/<id>/SKILL.md`) into agent prompts (#71).
  - Keeps `unterm-core` alive while hosted sessions, Console task runs, or task schedules are active even after the last GUI window closes (#72).

### Fixed

- **Windows Git checkpoint test (`core.autocrlf`) in `unterm-settings`.**
  - Forces `core.autocrlf = false` in `hidden_git_checkpoint_creates_lists_diffs_and_restores_without_touching_branch` so Windows CI restores LF fixtures byte-for-byte identically.

## v0.71.25 — 2026-11-11

### Added

- **Hosted & governed agent sessions (`agent_session.*`), resumption & standing approval policies (#50–#61).**
  - Adds structured `unterm-brain` adapters for Gemini CLI, OpenCode, and Antigravity (`agy`), emitting `contracts/v0` (`brain_event.v0`) events (#50).
  - Drives headless and multi-turn **hosted sessions** across Claude Code (`stream-json` + `--permission-prompt-tool stdio`), Codex (`codex app-server`), OpenCode (`opencode acp`), and Antigravity (`agy acp`), routing every tool permission prompt into `approval.requested` events and the Console inbox (`agent_session.decide` / `agent_session.approvals`, #51–#54).
  - Adds standing approval rules (`agent_policy`, #55, #59, #60) that unify shell tool names across CLIs and enforce safe command prefix boundaries (never crossing single `&`, compound operators, or quoted subshells).
  - Adds **governed sessions** (`governed: true`, #56) with `UNTERM_HOSTED_GRANT` so agents execute commands exclusively through Unterm's MCP server without double-prompting already-approved calls, and supports resuming conversations after process exit (`agent_session.resume`, #57, #58).
- **Runtime-managed console tasks, Core-hosted Settings/Console server & custom product branding (#62–#67).**
  - Supports caller-supplied task and run IDs plus task renaming in `unterm-tasks` (#62), and moves Console task storage, execution, scheduling, and runtime termination reason codes into the Unterm runtime (`/api/console/tasks/*`, #63, #66).
  - Hosts the Settings UI, Console UI, and REST API directly from `unterm-core` so attached windows reuse Core's server (#64), enables CORS for packaged desktop origins (`tauri://localhost`, #65), and allows host launchers to customize the terminal window product name via `UNTERM_PRODUCT_NAME` (#67).

## v0.71.24 — 2026-11-10

### Added

- **First-party `agy` (Google Antigravity CLI) & `qwen-code` (Alibaba Qwen Code CLI) manifests, plus China Coding Plan modes.**
  - Ships signed manifests (`unterm-2026-5`) for `agy` (v2) and `qwen-code` (v1), and adds first-class China Coding Plan (`cn_coding_plan`) authentication modes for `claude-code` (v4), `kimi-code` (v3), `opencode` (v3), and `trae-agent` (v2) covering Zhipu GLM, Aliyun Bailian / DashScope, Volcengine Ark, DeepSeek, MiniMax, and Moonshot Kimi endpoints.
  - Supports headless execution (`unterm-cli agent run` / `agent_session.start`) and MCP auto-wiring (`~/.gemini/antigravity/mcp_config.json`, `~/.qwen/settings.json`), plus `agy` lifecycle hooks (`~/.gemini/settings.json`) and process detection across `unterm-services`, `unterm-cli`, and `unterm-settings`.
- **Guided AI agent installation & one-click PATH repair (`unterm-cli agent repair-path` / `fix-path`).**
  - `unterm-cli agent launch <id> [--install]`, `unterm-cli agent run <id> [--install]`, and `unterm-cli setup-ai [--install <id|all>]` now detect missing agent binaries, prompt or auto-run the official platform installer, handle Unix `npm install -g` `EACCES` fallback to `~/.local/bin`, and automatically persist the binary directory to the user's shell RC files (`.zshrc`, `.bashrc`, `.bash_profile`, `config.fish`) or Windows `HKCU\Environment\Path`.
  - Adds `unterm-cli agent repair-path [id]` (alias `fix-path`), `POST /api/agents/repair-path`, `POST /api/agents/<id>/repair-path`, and **Repair PATH / 修复 PATH** actions in the Web Settings AI Agents tab.
- **AtomGit mainland China mirror & high-speed release downloads.**
  - Mirrors repository and release artifacts to `https://atomgit.com/zhitongblog/unterm`, adds `make release-atomgit` (`ci/release-to-atomgit.sh`), and routes mainland China downloads and `--cn` / `--mirror=atomgit` install scripts through AtomGit CDN links.

### Fixed

- **macOS & cross-platform ghost command completion history.**
  - Preloads recent commands from `~/.zsh_history`, `~/.bash_history`, Fish history, and PowerShell PSReadLine history on startup, persists Unterm's own command history across restarts (`~/.unterm/command_history.json`), and adds built-in command/flag completion for `agy` (`antigravity`).

## v0.71.23 — 2026-11-09

### Fixed

- **Windows borderless maximize & taskbar visibility.**
  - Handles `WM_GETMINMAXINFO` on borderless custom-caption windows (`win_chrome.rs`)
    to constrain OS maximize (`Win+Up`, Snap Layouts) to the monitor's `rcWork` area,
    leaving 1px at the bottom when `rcWork == rcMonitor` so auto-hide taskbars can
    still be triggered by moving the cursor to the bottom edge.
  - Routes custom title-bar double-click through `toggle_maximize()` and preserves
    unmaximized geometry across session restore.
- **MCP write confirmation visibility & interaction (#45).**
  - Dispatches each incoming `HostCall` on its own worker thread in
    `HostChannelClient::attach` so blocking `ask_confirmation` requests never
    head-of-line block `request_repaint`, `list_windows`, or `focus_window`.
  - Wakes parked tray instances, unminimizes and raises the target window owning
    `pane_id`, switches to the target tab/pane, and requests critical taskbar
    attention when a confirmation banner arrives.
  - Adds mouse hit-testing (`decision_at_column` / `click_confirmation_banner`) so
    `[Enter] Allow`, `[A] Always allow`, and `[Esc] Block` can be clicked directly.
  - Syncs `AlwaysAllow` decisions back to `unterm-core`'s `confirmed_agents` and
    `grant_agent_trust`, and surfaces `pending_input_confirmations` /
    `recent_input_confirmations` (`cfm_<id>`) in `approval.list` and `approval.decide`.
- **`contracts/v0` provider manifest & agent session stream alignment (#30).**
  - Publishes per-method risk and capability declarations (`tools` list and
    `method_map` lookup with all 7 risk fields) in `terminal_provider::manifest()`.
  - Emits both `text` and `message` on `output.delta` stream events in
    `agent_session.rs`.
- **Screenshots & scrollback capture.**
  - Sets `DWMWA_CLOAK` and `DWMWA_TRANSITIONS_FORCEDISABLED` alongside `LWA_ALPHA=0`
    in `set_capture_cloak` across all open Unterm windows so hidden region captures
    leave no DWM shadow or Mica backdrop behind, and guards against premature
    uncloaking while `ms-screenclip:` is starting.
  - Launches `ms-screenclip:` via `ShellExecuteW` and retries clipboard image reads
    across transient `OpenClipboard` lock contention with `SnippingTool.exe`.
  - Skips DWM-cloaked, minimized, and zero-area helper windows in
    `window_capture::find_window`, and includes `CAPTUREBLT` in `screen_under`.
  - Uses `FontIndex::cached()` in `FontStack::system`, renders combining marks,
    underlines, and strikethroughs in scrollback PNGs, and copies quick-menu
    scrollback screenshots to the clipboard as images.

## v0.71.22 — 2026-11-05

### Added

- **Unterm Pocket & Mobile Remote Gateway (`unterm-cli remote`).** Pair phones or
  tablets over LAN / Tailscale with a 6-digit single-use pairing code or QR code
  in Web Settings (`Remote / Mobile`). Includes a mobile web cockpit and Flutter
  companion app (`mobile/`) with scoped permissions (`full`, `approve`, `readonly`),
  live terminal streaming, approval decisions, localhost dev-server port discovery
  and reverse-proxy preview (`/preview/<port>/`), zero-pollution hidden Git
  checkpoints (`refs/unterm/checkpoints/<id>`), cross-agent portable handoffs, and
  window + Accessibility (A11y) control tree snapshots.

### Fixed

- **Terminal reflow on resize.** Re-wraps soft-wrapped lines on main-screen width
  changes while preserving hard line breaks, wide characters, and SGR attributes,
  and keeps the cursor line visible when shrinking window height.
- **Terminal grid & xterm/ECMA-48 compliance.**
  - Preserves 8-column default tab stops across narrow resizes and implements
    `DECST8C` (`CSI ? 5 W`).
  - Retains synchronized-output (`?2026`) hold during viewport scroll and keeps
    `?2026` as global state across main/alternate screen switches.
  - `LF` / `VT` / `FF` preserve the cursor column by default and respect Line Feed /
    New Line Mode (`LNM`, `CSI 20 h/l`).
  - Grapheme clusters (`UAX #29`) join only onto the cell immediately preceding the
    active cursor, carrying each cell's full grapheme in `StyledCell`.
  - Soft-wrap flags belong to the row (`ICH`, `DCH`, `ECH`, `SL`, `SR`, `EL 1`,
    `DECERA`, `DECFRA`, `DECSERA` preserve; `EL 0`, `EL 2`, `ED`, `DECSED` clear).
  - Pending-wrap (`C-cursor`) clamps cursor snapshots to the last column and aligns
    `BS` with `CUB 1` (`xterm CursorBack`).
  - Aligns `DECLRMM` left/right margins and top/bottom scroll regions with xterm,
    splits wide characters cleanly on `DECFRA` / `DECERA` / `DECSERA` rectangle
    boundaries, caps repeat counts, ignores `IL` / `DL` outside the scroll region,
    implements `XTSAVE` / `XTRESTORE`, answers `XTSMGRAPHICS`, and ignores unknown
    private-prefix CSI sequences.
  - Fixes `CSI 2 J` viewport scrollback bleed and reports dirty rows in viewport
    coordinates.
- **GPU & scrollback rendering.**
  - Places, inverts, and clips glyphs strictly by the cell they came from, and
    rounds HarfBuzz 26.6 shaping offsets to the nearest pixel.
  - Measures selection, clickable links, and IME preedit/caret geometry from each
    pane's own origin and cell width.
  - Skips width-0 continuation cells in the scrollback PNG renderer so wide CJK
    characters advance 2 columns instead of 3.
- **Windows startup frame flash.** Enforces synchronous `LWA_ALPHA=0` layered
  cloaking and DWM cloaking before `ShowWindow` until the first GPU frame is
  presented, eliminating startup black shadow or white frame flashes.

## v0.71.21 — 2026-10-19

### Fixed

- **Windows: GUI thread stalls during IPC calls.** Session list queries on the
  GUI thread now read directly from a non-blocking local cache (`FrameCache`)
  rather than round-tripping through synchronous Core IPC, eliminating intermittent
  GUI hangs during rapid interactions or frame draws.
- **Windows: lost keystrokes and dropped characters during fast typing or IME commits.**
  Replaced heuristic commit-confirmation swallowing with `recover_unidentified_windows_key`.
  When `winit` posts `WM_CHAR` behind other messages and emits `Key::Unidentified`,
  Unterm explicitly checks for pending `WM_CHAR` messages or falls back to physical
  ASCII keys, ensuring typed characters, digits, and shortcut keys are never eaten.
- **Terminal: ECMA-48 line insertion and deletion column stability.** Removed
  forced cursor column reset to 0 in `insert_lines` (`IL`) and `delete_lines` (`DL`),
  strictly preserving the cursor column as specified by ECMA-48 and preventing
  full-screen horizontal misalignments during partial TUI component redraws.
- **Terminal: DSR 6n / ?6n cursor report bounds.** Clamped reported cursor
  coordinates so they never report positions beyond active terminal screen boundaries
  (`cols` / `rows`).
- **Terminal: VT100 pending-wrap cancellation and backspace off-by-one.** Cursor
  movements and line edits now properly cancel pending-wrap at the right edge without
  skipping the last character on backspace.
- **Windows: screen capture cloaking and reliable window wake.** Switched from
  `set_visible(false)` to native Windows DWM window cloaking (`DWMWA_CLOAK`),
  preventing window focus loss, disappearance, and deadlocks on Windows 11 during
  and after screenshot capture.
- **Performance: process tree working directory probing cache.** Added a 1-second
  TTL cache to process tree CWD resolution, eliminating redundant, high-frequency
  OS process queries.

## v0.71.20 — 2026-10-13

### Fixed

- **Antigravity (`agy`): cursor jumping and input box dislocation.** When
  interactive TUI programs update spinners or status lines in synchronized output
  mode (`CSI ? 2026 h/l`), linefeed (`\n`) now preserves the active cursor column
  instead of resetting to column 0.
- **Bar cursor on wide character continuation cells** no longer snaps back to
  the lead cell, drawing at the exact boundary between characters.
- **Ghost text auto-prediction** is automatically disabled when running `agy` or
  `antigravity` so predictive gray text does not overwrite or disrupt the agent's
  prompt box.
- **Agent detection:** `agy` and `antigravity` are now recognized as first-class
  agents in the sidebar and status bar.
- **Windows: ConPTY passthrough mode** is now attempted first on Windows 11
  (Build 22621+), eliminating translation artifacts and flicker for complex
  TUIs like Charm/Bubble Tea.
- **Windows: MSI same-version upgrades.** The MSI installer now enables
  `AllowSameVersionUpgrades="yes"` to allow reinstalling or updating builds with
  the same version number.
- **Environment: `TERM=dumb` fallback correction.** If Unterm inherits `TERM=dumb`
  from an IDE, agent runner, or background process, it automatically corrects it
  to `xterm-256color` and `COLORTERM=truecolor` so interactive CLI tools don't
  degrade to dumb terminal mode.

## v0.71.19 — 2026-10-08

### Fixed

- **Windows: updates downloaded but never installed.** The helper that runs the
  installer was started without a console and exited before running a line, so
  the MSI sat in a temporary folder and the version never changed. It is
  started so that it runs now. The fault is in the version doing the updating,
  so **on Windows, install 0.71.19 by hand once** from the download page; updates
  from 0.71.19 on install themselves.
- **Windows: PowerShell integration failed to load** under the default
  `Restricted` execution policy, printing a red `UnauthorizedAccess` at the top
  of every new tab. It no longer depends on the policy, and Unterm does not
  change yours. Windows PowerShell 5.1's own PSReadLine is supported too.
- **Windows: the exit status of a failed cmdlet** was reported as the previous
  program's `$LASTEXITCODE`; it is now 1.
- **macOS: Cmd+Q quit without asking** while programs were running, ending
  every shell and agent with it — though the window's close button asked
  first. Cmd+Q, the Dock's Quit and an AppleScript `quit` now ask the same
  question, also with several windows open. With nothing running it still
  quits at once; logging out, restarting and shutting down are not held up.
- **winget manifests** now validate (all four files on schema 1.12.0).

## v0.71.18 — 2026-10-04

### Added

- **Pictures in the terminal.** Unterm draws inline images sent with the kitty
  graphics protocol, iTerm2's `OSC 1337 File=` (and its multipart form) and
  sixel — so `chafa`, `img2sixel`, ImageMagick's `sixel:` output, `viu`,
  `timg` and `unterm-cli imgcat` show the picture itself. Pictures scroll with
  the text beside them, stay in the scrollback, are cut cleanly at a pane's
  edges, keep to the alternate screen they were drawn on, and go when the
  screen is cleared. PNG, JPEG, GIF, WebP and BMP; raw RGB/RGBA and zlib for
  kitty; transmission by file and temporary file; replies to kitty queries.
  Programs that ask for the cell or window size in pixels (`CSI 14 t`,
  `CSI 16 t`, the pty's pixel size) now get the real one, and the device
  attributes report sixel support.
- **`screen.images`** (MCP) and **`unterm-cli session images`**: the pictures in
  a pane — where each sits, its size, protocol and file name. 152 MCP methods.
- **"Share a post you wrote about Unterm"** in the command palette and in Web
  Settings → About, beside the optional **Star on GitHub** entry; both only
  there, never pushed at anyone.

### Fixed

- **`[platform.windows]` / `[platform.macos]` / `[platform.linux]` sections were
  ignored** and reported as unknown keys. They now apply on their platform
  (with `[platform.other]` for the rest).
- **`[window] close_confirmation` did nothing**: the code read only the
  top-level `window_close_confirmation`. Both are read now.
- **`path_append` and `[env]` missed shells started by a Core** that no window
  had launched (the CLI, headless). The Core applies them itself.
- **Settings that do nothing say so.** WezTerm-era keys such as `[tab_bar]`,
  `[title_button]` and `colors.tab_bar_lift` are reported with the reason,
  instead of being silently accepted; a non-boolean `decorations` is flagged.
- **The packaged example `unterm.conf`** no longer carries keys that do nothing.

## v0.71.17 — 2026-10-01

### Added

- **Update from inside Unterm.** `unterm-cli update`, **Install update** in the
  command palette, and a button in Web Settings download the new release,
  check it against the SHA-256 GitHub recorded (and on macOS its signature and
  team), quit Unterm, put the new version in place and start it again. Works
  for the macOS app, the Windows MSI and the AppImage; a `.deb` or a portable
  zip is left to you. A newer release is announced once, in the window.
- **Shell integration, loaded for you.** zsh, bash, fish and PowerShell started
  by Unterm get prompt and command marks without any change to your own
  startup files. A command that fails marks its tab with ▲; output that only
  contains the word "error" no longer does. `shell_integration = false` turns
  it off.
- **Shift+Enter is not Enter.** The kitty keyboard protocol (the level agents
  and modern TUIs ask for) and xterm's modifyOtherKeys: Shift+Enter, Esc and
  Ctrl/Alt chords reach the program as themselves.
- **Programs can ask what colours they are on** (OSC 4/10/11/12), answered
  from the theme you are using, so Claude Code, Codex and Neovim pick the
  right palette. XTVERSION names Unterm.
- **Progress bars in the sidebar.** A program reporting progress (`OSC 9;4`)
  shows it under its tab — normal, paused, failed or indeterminate.
- **Windows: Git Bash and each WSL distribution** in the shell menu, found
  wherever they are installed.
- **"Report on GitHub" after a crash**: a new issue opens with the details
  filled in. Nothing is sent unless you submit it.
- **Homebrew and Scoop**: `brew install --cask zhitongblog/tap/unterm`;
  `scoop bucket add zhitongblog https://github.com/zhitongblog/scoop-bucket`,
  then `scoop install unterm`.

### Fixed

- **Full-screen redraws no longer tear.** Synchronized output (mode 2026) is
  honoured: an update is shown whole or not at all.
- **Dim text was as bright as everything else.** Faint (SGR 2) is drawn dimmer,
  so Claude Code's suggestions no longer look like what you typed.
- **Unterm's own command suggestions leaked between tabs and into agents.**
  Typing in Claude Code's prompt recorded it as a shell command and offered it
  in other tabs; predictions now stay out of panes where an agent runs.
- **A new tab opened in your home folder** instead of where the current one is.
- **`agent_session`: every agent was read as Codex** (#35), so Claude Code's
  events were lost and usage read 0 (#36). The program behind `cmd /c`, `env`,
  `npx`, `node` or `sh -c` now decides; unknown programs get a generic reader;
  Codex's current `exec --json` items and usage are read; usage is `null` when
  an agent never reported it.
- `CSI > 4 ; 2 m` turned on underline and faint instead of a keyboard mode;
  four working config keys were reported as unknown; `unterm-cli imgcat` printed
  nothing inside Unterm without saying why.

## v0.71.16 — 2026-09-30

### Fixed

- **One tab showed up in two windows, and the two never agreed.** A new
  window's first shell is made on a background thread; for those few
  milliseconds it was in the Core but in nobody's tabs, and another window of
  the same Unterm took it in as an orphan. Each window then sized it to its own
  grid, so the two drew different things. It happened most with "New Unterm
  Window Here" from Finder, including while Unterm was parked in the tray. If
  you have such a window now, close one of the two windows (not the tab): its
  tabs fold into the other and the duplicate goes.

## v0.71.15 — 2026-09-29

### Added

- **`unterm-cli quit [--all] [--this-install] [--wait <secs>]`** ends every
  Unterm process of yours the orderly way and checks they are gone: each
  window quits as if its close button were pressed (tabs saved, the tray and
  administrator windows included), then the Core ends its sessions. A
  `--headless` Core is left alone unless `--all`. Typed into an Unterm tab, it
  hands the work to a detached copy of itself so the quit finishes when the tab
  closes around it.

- **The sidebar folds to an icon rail**, the way Windows 11's navigation pane
  does: drag the grip past its minimum, or start in a narrow window. On the
  rail each project is a lettered square in its own colour, and that colour
  stays put while other projects open and close.

### Changed

- **Quitting the last window ends the Core too**, unless the window is parked
  in the tray or the Core was started with `--headless`. A Core whose window
  died no longer lives on as an orphan with nobody to show its shells.

- **On Windows the Core holds its shells in a job**, so a Core killed from Task
  Manager takes its shells with it; an orderly quit still leaves what you
  launched from them (an editor window) running.

- **Chinese text falls back to more system fonts on macOS** (Hiragino Sans GB,
  Heiti SC, Songti SC) when PingFang is missing, and the command palette is
  translated in every language.

### Fixed

- **A window stopped counting as open after its Core was replaced**, so the new
  Core could shut down under it once the window that started it went away.

- **The sidebar remembered a fold nobody asked for** after a nudge of the grip,
  forgot an expanded strip in a narrow window, sized the first shell for the
  wrong width, and let a row picked from the keyboard sit off screen.

- **Ctrl-C on a `--headless` Core skipped the orderly stop**, ending sessions by
  process exit instead of one by one.

- **Upgrading with the MSI** installs the new version before removing the old,
  and bundled fonts are read into memory so they no longer hold their files
  open during an upgrade.

## v0.71.14 — 2026-09-25

### Changed

- **The agent inbox reads at a glance.** Each row is the agent's mark, what it
  is working on, then — quieter — which agent, its state and for how long.
  Rows from this window no longer repeat the window's title, long ones are cut
  to fit, and the card sits over the terminal instead of straddling the strip.

- **Mica, when asked for, works without a GPU too** (Windows software
  rendering), and the title bar stays solid over it so Windows' own caption
  buttons can no longer show through ours.

### Fixed

- **`agent.status` answered “no agents” while the inbox listed three.** The MCP
  server runs in the Core, which sees the panes but not their agents; it now
  reads what each window publishes, as the inbox already did.

- **A progress report marked an agent as waiting for you.** `OSC 9;4` (the
  progress bar Windows Terminal defined, which several CLIs emit) and the other
  numbered `OSC 9` commands were taken for notifications, with a garbled
  “4;1;60” notice to go with them.

- **A task that mentions a path lost its name.** “Add rate limiting to
  /v1/charge” was taken for a path and the row fell back to the agent's name.

- **On Linux, tabs were named “user@host: ~/dir”.** That prompt title is the
  shell saying where it is; the strip now shows the folder, and the window
  title no longer calls it the running program.

- **`review merge` said “no changes” for work the diff showed.** Agents leave
  their edits uncommitted; the merge now takes them, committed on the member's
  own branch in its worktree.

- **A recording made the repo dirty, and a fleet then refused to start.**
  `<project>/.unterm/` now carries a `.gitignore` of its own.

- **`instance set-title` changed nothing anyone could see.** The title now lands
  in the window's instance entry and on the window; `--clear` hands the title
  back to the automatic one.

- `unterm-cli agent inbox` lines its columns up, and `sessions list` prints a
  recording's start as a date.

### Site

- unterm.app is rebuilt around real screenshots, with an advanced guide of
  tested recipes (`/guide`) and the full feature list on `/features`.

## v0.71.13 — 2026-09-25

### Added

- **An administrator window on Windows.** "New Administrator Window" (palette,
  and the new-session menu) asks UAC for an elevated Unterm in the current
  folder. It is a separate process that shares nothing with the normal one --
  no Core, no MCP server, no settings page, its own state under
  `~/.unterm/admin` -- so nothing running as the user can type into an
  elevated shell through it. Its title says "Administrator:".

- **Snap Layouts on the maximise button**, rounded corners, a dark frame and a
  frame edge in the theme's colours on Windows 11.

- **Mica behind the frame on Windows 11, opt-in** with `backdrop = "mica"`
  under `[window]`. The terminal itself stays opaque. It falls back to an
  opaque window wherever Windows offers no Mica.

### Changed

- **The title bar follows the desktop it is on.** Windows gets Fluent caption
  buttons (46px, a hover that fades in, the red close) and the app's mark
  beside the window title; Linux gets GNOME's round buttons and no brand. The
  title names the project, and the program when it is not the shell.

- **The tab strip says what each tab is doing.** A row leads with an agent's
  task or the folder, with the git branch beneath it; a project with a single
  tab no longer gets a header of its own, and rows are only as tall as what
  they hold.

- A scrollbar that stays out of the way until you scroll, a command palette
  with rounded corners and a shadow, more room around the terminal, and text
  outside macOS drawn with the weight DirectWrite gives it.

### Fixed

- **The window could freeze on its last frame for good.** An agent listing
  windows (`session.focus`, `instance.windows`) read a window's title while
  holding the window list, and on macOS reading a title waits for the main
  thread -- which could be waiting for that same list. Titles are now kept by
  the window itself, and background threads that ask for a repaint no longer
  wait for the main thread at all.

- **Many panes made an idle window stutter.** With fifty sessions the window
  paused for a third of a second, sometimes two, every few seconds while the
  status line's per-pane facts refreshed all at once over the one connection
  to the Core. At most four refresh at a time now.

- **Hovering a title-bar button or a tab row showed nothing** until something
  else redrew the window. Moving onto or off one now paints it.

- **A new window could open wider than the screen,** with its window buttons
  out of reach. It is kept within the display it opens on.

## v0.71.12 — 2026-09-23

### Fixed

- **A full-screen program could be left drawing onto a screen that was no
  longer there.** Shrinking a pane cuts every row to the new width and drops
  the rows that no longer fit, and growing it back does not bring them back.
  A pane that went 159x43 -> 69x20 -> 159x43 faster than Claude Code read its
  size looked unchanged to Claude Code, so it never repainted -- it kept
  writing its timer and tool lines into a frame that was now a cut-off
  remnant at the top and blank below, with the caret apparently nowhere near
  the input line. A window's shrink now waits until the size has held for a
  moment; one taken back before then never reaches the pane, and the program
  never hears about it. Grows, and sizes a pane really settles at, apply as
  before; an agent's explicit `session.resize` is not delayed.

- **A pane that grew kept scrolling inside its old height.** Resizing only
  ever narrowed the scroll region, so after a pane grew, a program on the
  alternate screen that scrolled with newlines scrolled a band at the top of
  the pane. A real size change now resets the region to the whole screen, as
  xterm does.

- **Leaving a full-screen program after the pane shrank could leave a shell
  that overwrote its last line.** The main screen waiting behind the program
  kept the scroll region, margins and saved cursor of the size it started at,
  so a newline on the bottom row scrolled nothing. It is fitted to the
  current size now, and rows that no longer fit go to the scrollback instead
  of being dropped.

- **The GUI could sit at 100% of a core while its window was covered.** On
  macOS a redraw request is also a run-loop wake-up, and the frame arrives
  only when AppKit chooses to draw -- which it does not for a window it
  considers hidden. With anything changing on screen (an agent streaming
  output, say), every tick asked again, woke the loop at once, and never got
  the frame. Covered windows no longer ask, and an unanswered request is
  repeated at most ten times a second.

- **Tabs were forgotten after Unterm was killed rather than closed.** The
  restore file was written only on the way out, so a crash, Force Quit or
  SIGTERM brought back whatever was open when the window last closed
  properly. It is kept current while the window is up, written only when
  something changed, and replaced atomically.

- **"New Unterm Window Here" opened some other Unterm.** It started a second
  front end, which adopted every running session and never opened the folder
  it was asked for. It now opens a window in the running process, on the
  folder (or the folder holding the selected file), including when Unterm is
  parked in the background with no window.

- **A pane could be drawn past its own edge** for the moment its screen was
  bigger than the space it was given, onto the status bar and the pane
  beside it. Panes are clipped to their area.

## v0.71.11 — 2026-09-21

### Fixed

- **A full-screen program's caret could end up at the bottom edge while the
  program typed somewhere else.** Resizing told the kernel first and the
  screen second. `master.resize` raises SIGWINCH, and a program like Claude
  Code answers it by repainting immediately — absolute cursor moves and a
  fresh scroll region, in numbers that only mean the right thing at the new
  size. The reader thread hands that to the screen as it arrives, on its own
  thread, so there was a window in which the repaint was parsed against the
  old geometry. The screen is resized first now. Being a race, it showed up
  as "sometimes, in some windows".

- **The screenshot button could do nothing at all on Windows.** The capture
  script looked up our own windows before showing the picker and gave up if
  it found none — but those handles are only used to get out of the way and
  to take focus back afterwards, neither of which is what was asked for. A
  parked window, one on another desktop, or one the shell had not finished
  mapping all counted as none, and the capture was refused before the picker
  ever appeared.

- **A failed screenshot said only that it failed.** PowerShell's own
  explanation was thrown away with the process's output, leaving an exit code
  where the reason had been. Whatever it says now reaches the notice.

## v0.71.10 — 2026-09-20

### Fixed

- **A Windows machine with no usable graphics driver could not open the
  terminal at all.** Startup tried DX12, then OpenGL, and gave up with "no
  working GPU path" -- having never asked for WARP, the software rasteriser
  that ships with D3D12 and needs no driver. Both hardware attempts were
  honest failures (on Windows on ARM in a VM, DX12 finds an adapter but
  cannot configure a surface on the virtual display, and OpenGL has no driver
  to find), so the message read as the terminal being broken rather than the
  machine being unusual. The chain now ends with a software pass. Slow is a
  tradeoff you can live with; not starting is not.

- **`unterm-cli start` fell back to a second process without saying so.** It
  asks the running front end to open the window and becomes one itself only
  if nobody answers -- but a front end that answered and *refused* looked
  exactly like nobody being there. The usual cause is a version mismatch,
  refused at the handshake by design. The fallback is worth knowing about:
  a separate process pays for its own GPU adapter and font stack, and shares
  the Core with the window already open, so closing either reaches for a Core
  that is not only its own. It now says which happened, and what it costs.

- **The sidebar's scroll wheel kept a debt it never settled.** Scrolling past
  the end and then back up moved nothing until the overshoot had been paid
  off, so the list appeared stuck.

- **The provider manifest failed the contract it was being registered
  against.** `provider_id` carried a dotted name the schema rejects,
  `schema_version` held the task store's number rather than the manifest's own
  shape, and five of the contract's seven risk fields were not published at
  all. All five are now derived from the gateway's own tier for the family,
  rather than written down beside it where the two could drift apart.

## v0.71.9 — 2026-09-19

### Fixed

- **An agent could not find out which pane it was living in, so it used the
  one you were looking at.** `agent.whoami` reported a name, an address and a
  role, but never a pane — and every method that types into a pane demands to
  be told which one, rightly, since guessing where to type is how you type
  into someone else's work. With nothing else to go on, an agent would take
  the pane marked active from `session.list`. That is your pane. Work
  belonging to one project landed in a window belonging to another.
  `agent.whoami` now answers with `pane_id`, and the instructions say plainly
  that knowing it is mostly so you can stay out of it.

- **The pane number was never put into the shell at all.** `agent signal` has
  always read `$UNTERM_PANE` to attribute a hook to the pane that raised it,
  and a prompt carried over from WezTerm reads `$WEZTERM_PANE` for the same
  reason. Nothing wrote either of them. Both are written now, so a prompt
  that had been showing nothing shows the pane, and a signal lands where it
  came from.

- **Signals went to whichever Unterm was found first.** The code that routes
  a signal to the instance owning the calling pane read a variable — a socket
  path it could dig a process id out of — that nothing ever set. The
  reasoning was right and the whole block did nothing. It reads the instance
  name directly now, which the front end does write.

## v0.71.8 — 2026-09-18

### Fixed

- **Closing one window closed the whole of Unterm.** This window paints its
  own title bar, and the cross it paints took a different route out than the
  system's close, Ctrl+W and Alt+F4 do. Those ask first whether another
  window is behind — if one is, this is a view going away and nothing needs
  deciding. The painted cross skipped that question, and with nothing to
  decide it went straight on to end every session the window held and take
  the application with it. The comment on the other route had said the two
  went through one function so they could not disagree about whether the
  shells survive. They did not, and they disagreed.

- **A screenshot pasted into a chat window arrived as a line of path.** The
  capture went onto the clipboard with its path beside it as text, and on
  Windows as a file to drop as well. But a program reads the clipboard by
  asking for the flavours it wants in order, and text comes before pictures
  almost everywhere, because almost every paste is text. So the chat window
  took the path. The text was not needed in the first place: a right-click
  paste in the terminal answers a clipboard holding a picture alone by
  writing the picture into the captures folder and pasting that path — the
  same end, reached without spending the clipboard on it.

- **A pane an agent had resized stayed the size the agent gave it.** The
  window skips telling a pane a size it believes it already has, which is
  what keeps a resize from costing a console reflow for nothing. What it
  believed was the last size it had sent itself — true only while nothing
  else touches the pane, and `session.resize` does. So a pane resized from
  the outside was skipped from then on and kept the agent's size, until
  resizing the window itself finally asked for something different. Switching
  themes made it visible rather than caused it: the redraw simply showed a
  size that had been wrong for a while.

## v0.71.7 — 2026-09-12

### Fixed

- **Three commands with "exit" in their name did not exit, on macOS.**
  `CloseOutcome` says what becomes of the *sessions* behind a window, and
  the branch that keeps the process alive for the Dock icon read it as the
  answer to whether the process itself should live. "Drain then exit",
  "cancel and exit" and the indicator's "quit everything" all pass
  `KeepSessions` — they really do leave the shells to the Core, which is
  what that value means — so all three stopped exiting and left behind a
  process with no window and no indicator, which nothing could reach and
  only Force Quit could end. The indicator's row was the worst of them: the
  one control whose whole purpose is to end everything stopped the Core and
  then kept the process. What happens to the window and what happens to the
  application are two questions now, and every caller answers both.

- **With the window closed, the Dock icon, Spotlight and Finder were all
  pressing a button wired to nothing.** Asking a running application for a
  window arrives as `applicationShouldHandleReopen:`, which leaves its
  request in a latch — and that latch had exactly one reader, inside the
  code that runs only while an indicator sits in the tray. Closed rather
  than parked, there was no indicator, so nothing ever looked. `resumed`
  was believed to be the way back and is not one: winit reports it once, at
  launch, and AppKit does not repeat it for an application it already
  considers running.

- **"New Unterm Tab Here" on a folder was read, written down, and thrown
  away.** What macOS delivers is drained on the next tick, and opening a
  tab needs a window; with none, the open returned without a word — after
  the path had already been taken off the queue. The log recorded the
  folder arriving and nothing after it, which is what pressing the item and
  watching nothing happen looked like from the inside. A delivery now asks
  for a window, and the path waits in the queue until there is one to open
  it in.

- **A freeze that never ended could not say where it was.** The stall log
  records how long the interface has been unreachable but never what it is
  inside, because the one thing that names a slow call reports when that
  call finishes — which a thread that never comes back never does. A
  twenty-minute freeze on 2026-09-11 left three thousand lines of "still
  stalled" and not one word about the cause. The watchdog now reads what
  the interface thread is currently inside, so a stall that is still going
  names the call it is stuck in, and the three pieces of work every idle
  tick does are named.

## v0.71.6 — 2026-09-10

### Changed

- **A right press pastes, always.** It used to copy when something was
  selected and paste only when nothing was — two useful things in one
  motion, and defensible until you watch somebody use it. Selecting already
  puts the text on the clipboard the moment the button comes up, so the
  copying half was repeating work just done; what it cost was the other
  half, because a press aimed at pasting would land on a selection nobody
  had cleared and copy instead. On macOS, where a right press *is* the paste
  gesture in muscle memory, that reads as right-click paste being broken.
  Copying is what selecting does; pasting is what the right press does.

## v0.71.5 — 2026-09-10

### Fixed

- **A tab that had been behind another was never told how big the window is.**
  The layout describes the active tab alone, so a pane waiting behind one is
  not resized while it waits — which makes bringing it forward the only
  moment it can be told, and five of the six ways of doing that did not.
  Miss it and the pane keeps the size it last had until something else
  happens to resize the window while that pane is the one in front. A
  full-screen program shows it plainly: it anchors its interface to the
  bottom of the screen it believes it has, so the frame lands short of the
  real bottom and the input line lands somewhere else entirely, with the
  difference in height lying blank in between.

- **Pressing a project in the strip folded it away instead of going to it.**
  The strip alternates project rows and tab rows, and a press on a project
  only ever folded. With one tab to a project — the common shape — that
  folded the very tab being aimed at out of sight, and pressing again put it
  back: two presses, nothing moved. The arrow folds now and the name goes to
  the project, which is the split the file tree already made.

- **Past the eighth, a press in the strip went to the last tab.** The strip
  routed its rows through the number-key path, where nine and above mean
  "the last tab" — right for a keyboard with nine keys, wrong for a strip
  whose ninth row is the ninth tab. It switched, just not to the one under
  the pointer.

- **`--instance` named one front end and answered for another.** Asking an
  instance what it is asked the *server*, and since 0.68 every front end
  answers through the Core's single MCP port, so the server replied for
  whichever one it considered current. The registry record is what tells
  them apart, and it is now what answers — before connecting, so the
  question also survives a front end of a different version, which used to
  turn it into an error about bridges.

## v0.71.4 — 2026-09-07

### Fixed

- **Every glyph only a colour font carries was drawn as its own negative.**
  Claude Code opens each message with `⏺`, and it rendered as a filled block
  with a round hole punched out of it — the photographic negative of a filled
  disc. The character exists in no text font: not JetBrains Mono, FiraCode,
  Menlo, SF Mono or Monaco, only in Noto Color Emoji and Apple Color Emoji.
  So it always came from a colour face, and the rasterizer asked every face
  for monochrome first, retrying in colour only when monochrome drew *nothing*.
  A colour strike loaded without `FT_LOAD_COLOR` neither fails nor comes back
  empty: FreeType flattens it to 8-bit grey, and the grey of a black disc on a
  transparent ground is that disc inverted. Non-empty, so the colour retry was
  never reached. Colour faces are now asked for colour first.

- **A window that could not reach the Core said so only to stderr.** The
  fallback is right — a user whose Core will not come up still gets a terminal
  — but it costs the one thing the Core is for: sessions no longer outlive the
  window, and the MCP surface it serves goes with them. That was announced on
  stderr, which for a window opened from the Dock or the Start menu is nowhere
  at all, so a front end could run for days in an arrangement its user never
  chose. The status bar now leads with a `core:local` chip while it lasts, and
  a press on it gives the handshake's own words, which name the Core and its
  version.

### Changed

- **Risk has seven bands where it had three.** `read`, `local_mutation`,
  `exec`, `external_side_effect`, `credential_access`, `financial`,
  `destructive` — the vocabulary `contracts/v0` defines. The missing one that
  mattered most was `exec`: running a command had to be filed either as a
  local mutation, which is far too loose, or as destruction, which is far too
  tight, and typing into a shell was classified as the same kind of act as
  renaming a tab. Reaching a secret and sending bytes off the machine were
  likewise unsayable, so `profile.*`, `upload.file`, `brain.fetch` and the
  browser capability all travelled under whichever of the three fitted worst.

- **The gate moved with the bands.** Only `destructive` used to be asked
  about; everything else went through in silence, which meant handing an agent
  a token was as quiet as resizing a pane. Anything from
  `external_side_effect` upward now needs a person to say yes. `exec` and
  below stay silent: a terminal runs commands all day, and a prompt on every
  keystroke is a prompt nobody reads.

- **Secrets, money and destruction are answered one call at a time.** They no
  longer accept a permission that outlives the call — only a single-use grant
  naming that very method. Narrowed where grants are *written*, not only where
  they are matched: a grant that is stored, listed, and can never answer is
  worse than no grant, because the user was told they gave one. "Allow for
  this task" on a deletion becomes "allow once", and "always allow" on an
  agent banner is capped at the highest band a standing permission may carry.

- **Brain events carry the contract's names.** `tool_call.requested`,
  `tool_call.result`, `usage.updated`, `turn.completed`, `session.closed`,
  each with its own `schema_version` and the `cursor` it sits at, so an event
  passed on by itself is still locatable. `output.delta` deliberately keeps
  its `assistant`/`reasoning` discriminator rather than splitting reasoning
  into an event of its own: rendering a transcript in order needs the two
  interleaved, and two names make that the reader's problem.

- **Failures come back as `{code, message, retryable}`.** A caller may branch
  on `code` and must never parse `message`. Fifteen codes, each under one of
  the ten categories the contract names, with the list closed and a test that
  says so.

## v0.71.3 — 2026-09-02

### Fixed

- **Quitting stopped the Core, then started another one.** The fix in v0.71.2
  worked; what it could not survive was the window's own reconnection. A front
  end that loses its connection to the Core cannot tell a crash from a
  deliberate shutdown, and it heals a crash the only way it knows — by
  starting a replacement. So a quit read, in the log, as two lines in a row:
  *stopped the unterm-core this process started*, and then *unterm-core
  replaced (now pid N)*. The window went away and left a Core behind anyway.

  Found on a Linux desktop by closing the last window and looking at what was
  still running. The orphan is why an install on Windows could still find
  `unterm-core.exe` in use: it was started *during* the quit, after the
  installer's own close pass had already run.

  Quitting now says so before it stops anything, and both recovery paths —
  the request retry and the frame worker's event feed — leave a Core that is
  gone during a shutdown gone.

## v0.71.2 — 2026-09-01

### Fixed

- **Quitting left the Core running.** Closing a window is not meant to end
  the shells behind it, so the Core is started detached — but nothing ever
  stopped it when the application itself went away, so every quit left one
  behind. On macOS they piled up unseen; on Windows one holds
  `unterm-core.exe` open, which is why the installer asked you to close a
  program that has no window to close.

  Quitting now stops the Core it started. Only the one it started: a Core
  that was already running belongs to whoever started it, including a
  `--headless` one you launched on purpose, and one still serving another
  window is left alone.

- **Opening Unterm twice made two of everything.** `unterm start --cwd`
  became a whole second process — a GPU adapter each time, and a second Core
  to be left behind later — because the call that hands a window to the
  running front end took no arguments, so handing over would have lost the
  directory. The guard was right about that; what was wrong was treating it
  as a trade rather than fixing the call. The request now carries the
  directory, profile and command, so every `start` hands over.

  One consequence worth knowing: with a front end already running, `start`
  no longer creates a second process. Windows share one, as the
  single-process design has intended since v0.68.2 — faster, and no stray
  Core, at the cost of one window's crash taking the others.

- **`unterm-core.exe` reported version 0.1.0.** It carried the crate's
  version rather than the product's. Worse than the blank it replaced: a
  blank is honest, and 0.1.0 looks like an answer.

## v0.71.1 — 2026-08-30

### Fixed

- **Installing over a running Unterm asked you to close something you could
  not see.** An install is interactive, so a file still held open makes
  Restart Manager stop and say "the following applications should be closed".
  The installer declared nothing about its own processes, so clearing that was
  left to the user — and could not be done: `unterm-core.exe` is started
  detached, on purpose, so that closing a window does not end the shells
  behind it, and `unterm-cli.exe` is the MCP bridge an editor holds open for
  an agent. Neither has a window. Quitting Unterm left both running, the
  installer still saw a locked file, and the install failed again.

  The installer now closes all three itself before it copies anything.
  Verified on a Windows 11 ARM machine: with the Core and the bridge running,
  the install log shows the close action completing before the first file
  copy, both processes gone afterwards, exit code 0.

  This is the installer half. The reason those processes are still there when
  you quit is a separate fix, still to come: quitting should take the Core
  with it.

- **`unterm-core.exe` and `unterm-cli.exe` shipped with no version number.**
  Only the front end embedded a version resource, so Explorer's properties
  page and any support tooling reported nothing for the other two. Not the
  cause of the install failure above — `REINSTALLMODE=amus` already forces
  every file onto disk regardless of version — but it is why nobody could
  tell which build was installed by looking.

### Added

- **The settings app can host the Unzoo One console**, reachable from the
  menu, and the installer can bundle it. Merged from `feat/console-hosting`.

## v0.71 — 2026-08-28

### Fixed

- **Anything that shifted a row sideways could tear a wide character in
  half.** The v0.70 fix covered writes and erases; it did not cover the
  operations that *move* cells. `ESC[@` and `ESC[P` — which zsh's line editor
  uses constantly when you type or delete inside a line — plus insert mode and
  `SL`/`SR` all shift, and a shift leaves the orphaned half in the *middle* of
  the row rather than at its edge, where the earlier point-checks were looking.

  Every one of those now repairs the rewritten span afterwards, reaching one
  column past each end because a pair can straddle a boundary, and working
  left to right because blanking a wide cell shrinks it and the continuation
  behind it has to be judged against what the cell has become. The surviving
  half keeps its own colours: nothing was written over it, its neighbour was
  merely carried away.

  This also closed a hole in the v0.70 fix itself — a continuation cell at
  column one owns nothing, and the backward search for its owner used to
  bottom out on the cell itself and quietly do nothing.

- **`SL` and `SR` moved one row instead of the whole scroll region.** What
  shipped as "scroll left/right" was `ESC[P`/`ESC[@` applied to the cursor's
  row, with the left edge taken from the cursor rather than the margin.
  ECMA-48 gives the cursor no part in either, and both act on every row
  between the top and bottom margins. On any full-screen application that
  drew a box, scrolling tore the frame open along one line.

  Two existing tests had pinned the old behaviour and have been rewritten
  against the specification; a multi-row test now covers the case that would
  have caught this. `DECIC`/`DECDC` — the genuinely cursor-relative column
  insert and delete, and the likely source of the original confusion — remain
  unimplemented and are silently dropped.

- **A cycle in the process tree could hang or crash a directory lookup.**
  Windows reuses process ids and does not clear a dead parent's id from its
  children, so the parent/child graph can contain a loop; the walk that built
  the tree had no visited set and would follow it until the stack ran out. The
  same unguarded walk had been written three times, once per platform. It is
  now one walk with a visited set — an edge into a process already in the tree
  is dropped — plus a depth ceiling, since a long chain costs stack even
  without a cycle.

### Changed

- **Writing an `a` no longer consults the Unicode width tables, and a cell no
  longer costs 80 bytes.** Profiling the output path after v0.70 put
  `unicode_column_width` at the top: it ran for every character written,
  almost always to rediscover that a plain ASCII letter occupies one column.
  Printable ASCII now short-circuits, cross-checked against the real tables by
  a test that walks every code point it claims.

  `ScreenCell` went from 80 bytes to 48 — the combining marks it almost never
  carries moved behind a pointer, and two fields were sized to the values they
  actually hold. A pane with a full 10,000-line scrollback now peaks at 24.9 MB
  where it used to reach 35.9, a 31% reduction, and every copy of a cell got
  narrower.

  Parser throughput measured 1.52× on an in-process flood. End-to-end wall
  clock is unchanged, and that is worth stating plainly: since v0.70 removed
  the scrollback's copying, that benchmark spends more than half its time
  blocked reading the pty, so it no longer measures the parser. The gains here
  are processor time and memory, not seconds on that number.

## v0.70.1 — 2026-08-27

### Fixed

- **Windows: reading a pane's directory walked the whole process tree, and
  could exhaust the stack doing it.** v0.70's directory fix re-read the cwd on
  every snapshot, and the call it used built a `LocalProcessInfo` for every
  process on the machine and then recursed over it three times. On Windows,
  where the main thread gets a 1 MiB stack — and where a recycled parent PID
  can make the parent/child graph contain a cycle, which no amount of stack
  survives — that overflowed. It ran on every sidebar refresh.

  The directory now comes from `current_working_dir(pid)`, which asks the one
  process it cares about and does not build or walk a tree at all. It is also
  the more honest answer: a pane's directory is its shell's, and a
  long-running foreground program does not move the shell.

  The recursive tree walk still backs the activity/agent-detection views,
  where it runs far less often; its missing cycle guard is a known gap.

## v0.70 — 2026-08-26

### Fixed

- **A pane opened in a folder showed that folder for the rest of its life.**
  `cd` somewhere else and the sidebar kept naming the directory the pane was
  opened in — jump from `mv` into `story` and the strip still said `mv`.

  Two causes on top of each other. A shell reports where it is with OSC 7,
  but macOS only installs zsh's hook for that by sourcing
  `/etc/zshrc_$TERM_PROGRAM`, and a GUI launched from Finder inherits no
  `TERM_PROGRAM` — the same empty-environment trap that left `TERM` unset and
  turned colour off in v0.69. So that escape never arrives in Unterm, and the
  process-tree walk behind it is not a rare fallback but the only source
  there is. It was guarded by `if cwd.is_none()`: it ran only while nothing
  had been recorded yet. A pane opened *in* a directory starts with one
  recorded, so for those panes it never ran at all.

  The directory is now re-read on every query. A failed read keeps the last
  known answer rather than blanking the label.

- **A TUI that repaints one character at a time could scramble a line of
  Chinese.** Claude Code and Codex redraw by jumping to an absolute column
  and rewriting a single cell — `ESC[3G` then one glyph — which in a
  CJK-heavy interface lands on half of a wide character constantly. Unterm
  wrote the new character and left the other half standing, so the row kept
  either a continuation cell that owned no character, or a two-column glyph
  still painting over the character that had replaced it. Both read on
  screen as characters in the wrong place, and only while an agent was
  redrawing — which is why it looked intermittent.

  Overwriting either half of a wide cell now releases the other, and the
  same rule covers the two erase primitives these interfaces use alongside
  it, `ESC[K` and `ESC[nX`. The half that survives keeps its own colours:
  nothing was written to it. `ESC[@` and `ESC[P`, which shift cells rather
  than overwrite them, can still separate a pair and are not covered here.

- **Every throughput benchmark had been passing without running.** The
  benchmark workloads were written in cmd.exe syntax (`for /L %i in …`), so
  away from Windows the shell rejected the command, the completion marker
  landed in the same millisecond, and the report recorded a pass for work
  that had never happened; three further benchmarks failed outright. macOS
  and Linux therefore had no throughput measurement at all. The workloads
  now come in both dialects — the Windows text byte-for-byte unchanged, so
  its recorded numbers stay comparable — and `bench-next-core.ps1` runs on
  all three platforms from the one definition.

### Changed

- **The default theme's text now stands apart from an agent's grey.** Claude
  Code and Codex mark their hints, token counts and status lines with
  `#999999`. Against Agent Inbox's old `#d6d3cc` foreground that is a
  contrast ratio of 1.91 — under the 3:1 floor where a difference reads at a
  glance, which is why the two were easy to confuse even after colour
  started working in v0.69. It was also the dimmest foreground of any theme
  shipped here, its siblings sitting between 2.28 and 2.46. The same warm
  white now sits at `#f2efe7`, a ratio of 2.48, without going to a clinical
  pure white.

  Unterm reproduces `#999999` accurately — that was measured off the
  rendered pixels, not assumed — so this widens the gap from our side rather
  than rewriting anybody's colours. Worth knowing for anyone tuning
  `colors.foreground` themselves: the macOS coverage curve that gives text
  its native weight also lays down about 19% more ink than the raw glyph
  outline, which makes dim text read bolder than it does elsewhere.

- **A terminal used to get slower the longer it ran.** The scrollback was a
  list that dropped its oldest line by shifting every remaining line up one
  place. At the default 10,000-line limit that is roughly a quarter of a
  megabyte of memory moved for every single line of output — paid forever
  once the buffer fills, which for a build log takes seconds. It accounted
  for 83% of the time the PTY reader thread spent doing anything.

  The scrollback is now a deque, where both ends are free. The row evicted
  from the top is handed straight back as the new blank row at the bottom,
  so a scrolling terminal in steady state stops allocating rows altogether.
  And the raw-output buffer no longer copies itself on every chunk to stay
  under its limit: at the chunk sizes an interactive session produces that
  alone went from 36 µs to 0.04 µs per chunk.

  Half a million lines of output went from 5.5 seconds to 1.0 — 89,000
  lines per second to 497,000, measured on macOS.

## v0.69.1 — 2026-08-24

### Fixed

- **A pane could be resized down to one column, and one column is not a
  narrow terminal — it is a destroyed one.** A codex pane was found
  showing three characters, `=`, `[`, `[`: the first character of each of
  its three lines. Resizing a screen narrower truncates its lines and its
  scrollback in place rather than reflowing them, which is the right
  answer for a window the user is dragging narrower and a catastrophe for
  a width nobody asked for — and one column can only ever come from the
  latter. Every fallback along the way said `.max(1)`, so a window
  reporting no size at all, chrome measured wider than its window, or an
  agent passing `cols: 1` all arrived at the pane as a single column.

  Four paths closed at once: a `Resized(0,0)` event is now ignored rather
  than clamped to one pixel; a window still reporting 0×0 at startup is
  not used to compute a grid, and a session being adopted is not resized
  at all; the grid floor rises from one cell to the engine's minimum, so
  when the sidebar, file tree and git panel together outgrow the window
  it is the chrome that loses room rather than the pane's contents; and
  the engine now refuses any resize below `MIN_SESSION_GRID`, a floor the
  front end and the engine finally share — the same gate covers the GUI,
  Core IPC, and MCP `session.resize`.

## v0.69 — 2026-08-23

Colour. Unterm never had any.

### Fixed

- **The terminal never told programs what it was, so they turned colour
  off.** A GUI launched from Finder or launchd inherits no environment,
  and `TERM` is the one variable no parent will ever supply — announcing
  it is the terminal's own job. We never did. Every pane therefore told
  the programs inside it "I am a blank terminal", and they believed it:
  Node reported a colour depth of 1, so Claude Code and Codex switched
  colour off entirely. Their dim hints, their status lines and the text
  you were typing all arrived in one undifferentiated foreground —
  measurably so, at RGB (235,235,233) for every one of them, with the
  highlighted half and the dimmed half of the same line identical and
  even a `failed` rendered in no red at all. Since dimming its own
  chatter is the only way an agent distinguishes its notices from what
  you just typed, that distinction was gone. `tput` failed outright and
  ncurses programs fell back to their dumbest mode. The palette a theme
  defines had never once been asked for. Panes now announce
  `TERM=xterm-256color` and `COLORTERM=truecolor` — anything already
  present still wins.

- **A pane an agent opened announced itself differently from one you
  opened.** There are two paths to a new pane, and only one of them had
  learned to answer: the MCP surface built its own command and hand-set
  `TERM`, having never heard of `COLORTERM`. On macOS the value is
  usually inherited from the parent and the split stayed invisible; a
  Linux VM, where nothing supplies it, showed the two kinds of pane
  disagreeing outright. Both paths now share one definition.

### Verified

macOS and Ubuntu 24.04 (aarch64), by measuring rendered pixels rather
than trusting that the escape codes were sent: red, green and blue each
render as themselves, and dim sits 26–29 luminance below white on both.
**Windows was not verified** — the test VM needs more memory than the
machine could spare. The code carries no platform branch, so the same
logic Linux proves is what Windows runs; the open question there is not
whether colour works but whether announcing `TERM` changes the
behaviour of MSYS/Git-bash-flavoured tools.

### Internal

- Two CI gates had stopped guarding anything since 0.68. The MCP host
  gate ran `--bin unterm`, which held zero tests after `main.rs` was
  split into `lib.rs` — it was the strict "exactly 4 passed" assertion
  that caught this, where a laxer "at least one" would have gone on
  passing while testing nothing. The GUI pane gate's counts had not
  followed the single-process multi-window work, leaving it red since
  0.68.2.

## v0.68.3 — 2026-08-23

### Fixed

- **A headless Core could not say who it was.** `unterm-core --headless`
  runs, listens, and creates sessions with no window in sight — but
  `instance.list` answered with an empty list and `instance.info` with an
  empty record, `pid_alive: false` and all. An agent was told the Unterm it
  was talking to did not exist, and `unterm-cli instance list` said "No live
  Unterm instances" while the same CLI's `session list` was plainly connected
  to it. Registration is a front end's job — it writes `~/.unterm/instances`
  — and since 0.68 this surface lives in the Core, which publishes itself
  elsewhere. The two records are now joined: with a window open the Core is
  already on the list under that window's name, and with no window it is
  listed as `core`. `unterm-cli --instance core` reaches it.

- **The MCP surface looked for the Core's record in the wrong directory.**
  `state_path("core.json")` is `~/.unterm`; the Core writes to its platform
  data directory. It had never found the record once — invisibly, because the
  caller falls back to this process's own identity, which is right for a Core
  and wrong for anything asking about a different one.

## v0.68.2 — 2026-08-23

Windows are no longer processes. Opening a second one used to launch a
second Unterm — a second GPU adapter, a second Core connection, 587 ms of
waiting. It now opens in the process that is already running, in 31 ms, and
an agent can tell one window from another.

### Added

- **Windows have ids.** `instance.new_window` answers with the id of the
  window it opened, `instance.focus` takes one, and `instance.windows` lists
  every window this front end is showing — with its title, whether it has
  the focus, and which sessions are in it. Naming a window that is not there
  is an error rather than a silent redirect to whichever window was most
  recent. `instance.list` carries the same list for the current instance.

- **`session.focus` raises the window holding the session.** It used to set
  the active session and stop, and the front end only follows the active
  session in the window that is in front — so an agent saying "look at this"
  about a session in the other window changed a flag and the user saw
  nothing. When the platform refuses the foreground, the taskbar is asked
  for attention instead of the request vanishing.

### Changed

- **A second launch hands over to the running front end** instead of
  becoming a second process, and the whole multi-window exit story follows
  the platform: the last window closing ends the process on Windows and
  Linux, while on macOS the application outlives its windows.

- **The default scrollback is 50,000 lines**, down from 100,000.

### Fixed

- **A session belongs to one window.** Every window mirrored the Core's
  whole session list into its own tab bar, so a second window showed the
  first one's shells as well as its own — its title bar said `[1/2]` before
  anything had been run in it — and the two drifted towards the same set.
  A pane now belongs to the window that adopted it; a split belongs beside
  its source, in that source's window, even when the user is looking at a
  different one; and a session no window holds is taken by the window the
  user is in, which is where a session created over MCP lands and where the
  shells of a closed window resurface.

- **A background window keeps up.** Only the window being drawn mirrored the
  Core, so a pane an agent split or closed in a background window did not
  appear or disappear until the user happened to go back to it.

- **Closing one window ends only its own panes.**

- **A dead instance record no longer locks up the CLI.**

- **Audit appends re-read the whole day's log.** The 0.68 hash chain needed
  the previous entry's hash and got it by parsing every entry written that
  day. 0.09 ms and flat, rather than climbing past 3.75 ms.

## v0.68.1 — 2026-08-19

Two fixes for the same complaint: several agent tabs open, content stops
appearing, then the terminal stops responding. Both are 0.68 regressions.

### Fixed

- **Every audit line re-read the whole day's log.** The hash chain added in
  0.68 needs the previous entry's hash, and it got it by reading and parsing
  every entry written that day — to use one of them. Linear per write,
  quadratic over a session: 0.36 ms per append at five hundred entries,
  3.75 ms at four thousand, still climbing. An agent session writes an entry
  per event, so a couple of busy panes walk the terminal into a stall it does
  not come out of. It now reads back one line: **0.09 ms, flat**.

- **The Agent Cockpit asked every pane for its whole screen four hundred
  milliseconds apart** — 4800 cells with colours and attributes, of which it
  kept the characters and discarded the rest. At forty panes that poll cost
  **8.9 seconds** against a 400 ms budget, which is not a slow window but a
  window that never finishes a frame. It now asks for the eight lines it
  actually reads: **67 ms**, and a pane nobody typed in costs an empty
  envelope. 133× faster, and the worst case — every pane writing at once —
  costs the same as idle.

If you saw blank panes rather than a hang, that was the same starvation from
the front: the main thread had no time left to paint.


## v0.68.0 — 2026-08-18

### Added

- **A terminal an agent can be hosted in, rather than shouted at.**
  `agent_session.*` runs a CLI agent — Codex, Claude — and turns what it
  does into events: what it said, what it was thinking, which tool it
  asked for, how it ended. Before this the only way to know what an
  agent was doing was to parse the terminal, which meant screen-scraping
  a program that was already printing structured JSON. The identifiers
  you pass in come back on every event untouched; nothing here invents
  one, because an id we made up would correlate with nothing on your
  side and look like it did.

- **Capabilities that live in another process, used under a key you can
  take back.** Unterm can now find, bind and drive a browser — Unzoo —
  through leases with an expiry, an epoch and a sequence number. A
  recorded exchange cannot be replayed: a repeated number is refused
  before anything is performed, because a replay noticed afterwards has
  already done the thing it was replaying. Every call leaves evidence:
  a hash of what was asked and what came back, not the payloads, which
  can be a page of your mail.

- **Approvals somebody can actually answer.** The gateway has been able
  to ask since 0.62; nothing could answer, so a destructive request from
  an agent sat there until it expired — a refusal with a five-minute
  delay wearing an approval's clothes. Settings now shows what is
  waiting, with "allow once", "allow for this task" and "always". Agents
  can see the queue and cannot empty it.

- **Workspaces that cannot see each other.** A named root, and every
  other root explicitly denied — including archived ones, because
  "nobody works there any more" is not a reason to let a different
  workspace in. Symlinks, `..`, case on a case-folding volume, Windows verbatim
  and UNC prefixes all resolve before anything is compared. A shell that
  `cd`s out stops being inside: the judgement is remade on every call,
  not remembered from when the session started.

- **An audit trail that shows edits.** Every entry carries its own hash
  and the previous one's, so changing a line makes the next line
  disagree. This does not make the trail unalterable — it is a file —
  it makes alteration visible, which is the honest property a local log
  can offer.

- **Evidence bundles.** One task's whole story as plain files with a
  manifest of hashes, for somebody who was not there and has no reason
  to take your word for it. `unterm-cli evidence export` and `verify`.

- **Diagnostics you can send without sending your life.** Versions,
  process health, counts. No tokens, no prompts, no commands, no paths —
  the bundle is built by naming what goes in, so a field nobody thought
  about is absent rather than leaked.

- **`unterm-cli system`** — what is running, whether it can work without
  a window, data snapshots, and an uninstall that describes what it
  would remove before removing anything.

### Changed

- **Waking from sleep re-checks the world.** No platform API involved: a
  monotonic clock does not advance while suspended and a wall clock
  does, so a large gap between them is how long the machine was away.
  Providers are re-found and leases that lapsed overnight are reported —
  "your agent's permission ran out at 3am" is a different sentence from
  "your agent stopped working".

- **The Core hears the machine ask it to stop.** SIGTERM on macOS and
  Linux, a console control event on Windows. It writes down that it is
  going and why, drops its discovery record so nothing connects to a
  corpse, and leaves. Trying to finish work in those seconds is how a
  process gets killed halfway through finishing it.

- **Upgrades can be taken back.** Snapshot the data, stage beside the
  old binary, swap, run the new one, and put *both* back if it does not
  answer. Verified with real binaries on Linux: a broken upgrade leaves
  the working program and the untouched data.

### Fixed

- **Interrupting an agent now reaches what the agent started.** The
  grace period was measured against the agent itself, and a shell dies
  on SIGINT while the background job it launched ignores it — POSIX
  requires exactly that — so the interrupt reported success at the
  moment the survivors were orphaned. It is measured against the whole
  process group now.

- **A model can no longer drive a browser around the front door.**
  Raw CDP, Playwright, Puppeteer, Selenium and browsers started with
  automation flags are refused inside a managed agent session, with the
  supported path named in the refusal. A development workspace can be
  given an exception; it is a grant, so it has a clock on it and shows
  up in the trail when used.

- **149 methods, and every one of them classified.** A contract test now
  fails the build if a published method has no entry in the risk
  registry — previously only the 103 frozen at 0.66.0 were checked, so
  anything added after that was outside the net.


## v0.67.0 — 2026-08-15

### Fixed

- **A TUI opened at startup is no longer drawn wider than the window.**
  Launching Claude Code — or anything that trusts `$COLUMNS` — in a
  freshly opened Unterm cut the right-hand side off until the window
  was maximised. Maximising was not really a workaround: it was the
  first time anything measured the terminal correctly. The startup path
  sized the first shell from the whole window while every later
  measurement subtracted the tab strip and the padding, so the shell was
  told it owned the sidebar's columns as well as its own. Both paths now
  measure the same thing.

### Changed

- **Fleets are stored durably instead of in a JSON file.** The Agent
  Cockpit's record of what ran now lives in a transactional store with a
  state machine and crash recovery, rather than `~/.unterm/fleets.json`
  rewritten whole on every change — where a crash between the write and
  the rename lost the lot. Existing fleets are imported automatically
  the first time this version touches them, and the old file is kept
  (renamed, not deleted) rather than consumed. Nothing about the Review
  page, `fleet.*` or `review.*` changes: same commands, same shapes,
  same behaviour.
- A worker that dies mid-flight now leaves a verdict rather than a row
  stuck at "running" forever, so the Cockpit stops showing work in
  progress that nobody is doing.

### Internal

- The release pipeline now refuses to build a tag that does not match
  the version in the tree, and unpacks each finished artifact to ask the
  binaries inside what version they are — a correctly-named archive full
  of the previous release used to be undetectable.
- Milestones M0, M1 and M2 of the One Core plan are closed; the durable
  task engine (`unterm-tasks`) and the action gateway's vocabulary
  (`unterm-gateway`) are in place.

## v0.66.0 — 2026-08-14

### Added

- **"Keep running in the background" leaves something on screen.**
  Choosing it at the close prompt used to end with the process gone
  and no evidence anywhere that the Core still held your shells — the
  promise was real, but only the dialog you had just dismissed ever
  said so. The window now parks instead of exiting: a menu-bar item on
  macOS, a notification-area icon on Windows and Linux, reporting how
  many sessions are running and how many agents are waiting, with
  "Open Window" and "End everything and quit" behind it. Reopening
  rebuilds the window onto the sessions the Core kept, scrollback and
  split arrangement included. On macOS the Dock tile steps aside while
  parked (the menu bar is where the app lives then) and clicking
  Unterm in Finder or Spotlight brings the window back.
- **An agent can bring a parked window back.** `instance.focus` and
  any confirmation prompt now reopen the window instead of failing for
  as long as Unterm sits in the background — which is exactly when an
  agent has something worth showing you.

  Known limitation on Windows 11: it files every new notification-area
  icon into the overflow flyout behind the `^` chevron, and there is no
  supported way for an application to promote itself out of it. The
  indicator is there and its menu works, but it is one click further
  away than on macOS or GNOME until you drag it onto the taskbar. On
  Linux the indicator needs a StatusNotifier host — Ubuntu ships and
  enables one, bare upstream GNOME does not.

### Fixed

- **The two close buttons no longer disagree about your shells.** The
  title bar's own cross went through one path and the system frame's
  (along with Cmd-W and Alt-F4) through another: one left every Core
  session running with nothing attached, the other destroyed them all,
  for the very same click on the very same window. Both now run one
  function with one argument, so whether your shells survive is
  decided by what you chose, not by which pixel you hit.

## v0.65.0 — 2026-08-13

### Fixed

- **The redraw storm is over.** `needs_redraw` compared the frame
  cache's generation; `draw` recorded a sum of per-pane snapshot
  revisions — a different counter, never equal in Core mode, so every
  idle tick redrew and reshaped the whole window forever. That double
  bookkeeping was the chronic 90%-CPU window, and under heavy agent
  output it grew into multi-second freezes: the content area sat black
  while the GUI thread ground through full-screen HarfBuzz passes and
  queued behind the compositor for drawables. Draw now records the very
  number `needs_redraw` compares, and a flood of output draws at most
  one frame per refresh interval. Idle CPU dropped from ~94% to under
  10%; a 20,000-line CJK flood renders in under a second with zero
  black frames and zero watchdog stalls.

### Added

- **Settings can choose the default shell**, with a per-platform
  install plan for shells that are not there yet (winget on Windows,
  Homebrew on macOS; Linux states plainly that there is no one-line
  official install).
- **`session.create` takes `argv`** — a program argv array launched
  directly, no shell wrapping — alongside the existing `command`
  string that still runs through the platform shell.
- **Split layouts survive a GUI restart.** The arrangement, not just
  the panes, comes back.
- **`fleet retry` and `review verify`** join the Agent Cockpit
  lifecycle, on the CLI and over MCP.
- The startup session draws as soon as it is ready instead of waiting
  out the first housekeeping tick.

### Changed

- **`cli`, `connect`, `record` and `replay` are legacy stubs now**:
  each answers with a machine-readable error naming its replacement
  (`session` / `instance` / `server` commands, `session record` and
  `session export`) instead of dragging half-working mux-era code
  along. MCP stdio startup is hardened for clients that race the
  handshake, and Core-first discovery is documented and covered by
  compatibility tests.

## v0.64.0 — 2026-08-10

Three days of live debugging with CJK as the crash-test dummy. Four
bugs that looked unrelated — garbled typing, spaces appearing in
pasted text, double-click selecting one character, the cursor wedged
between characters — all turned out to be corners of the same debt: a
wide character owns two grid columns, and every consumer had its own
opinion about the second one.

### Fixed

- **Typing CJK no longer shatters into `<009d>` byte junk.** A GUI
  launched from Finder inherits no locale, so shells ran under
  `LC_CTYPE=C` and zle treated every 0x80–0x9F UTF-8 continuation
  byte as a C1 control. Unterm now synthesizes `LANG` from the
  system region (validated against the locales the OS ships), the
  way Terminal.app, iTerm2 and Ghostty do. Anything already set wins.
- **Copied text is the text, not the grid.** The spacer cell behind
  every wide glyph went onto the clipboard as a real space — 你好
  pasted as 你 好. All copy paths now strip it.
- **Double-click selects the CJK word, and keeps it.** The spacer
  posed as a word boundary (one hanzi per double-click), and the
  micro-move inside a real double-click re-extended the drag to the
  pointer cell, shrinking the selection. A held drag now grows by the
  granularity its click streak established: word by word after a
  double-click, row by row after a triple-click.
- **The cursor owns both columns of a wide character.** The block was
  one cell wide, covering half the glyph — cursor movement through
  CJK text looked broken while the position was right all along.
  Block, underline and the unfocused outline now span the character;
  a cursor reported on the continuation cell snaps to the lead.
- **A live IME composition owns its keys.** Keystrokes inside an
  active pinyin composition also arrived as raw letters — 房间里
  landed as "fangjianli房间里". Composition keys no longer reach the
  shell; switching input sources mid-composition no longer strands a
  phantom candidate window.
- **"Open in Unterm" works from every entry point.** The Finder
  extension now deep-links around the sandbox that silently ate its
  open requests, watches every mounted volume (watching /Volumes
  itself watches nothing), refuses App Nap, and leads with the deep
  link instead of a doomed document-open that raised an alarm dialog.
  The two Services menu items, dead buttons since v0.40, are wired.
- **A window opened at a directory starts there.** It used to adopt
  the focused old session and ignore the request.
- **The tab strip holds still.** Rows no longer teleport between a
  pinned section, reorder under the pointer, or start a drag from a
  mere click; a drag ends the instant the button lifts.
- **Quit and close never hang.** Session drain moved off the UI
  thread with a three-second fuse, and an occluded window no longer
  spins 70% CPU waiting for a drawable nobody will show.
- **Right-click follows one rule everywhere**: selection copies,
  no selection pastes — every pane, every platform. A screen capture
  leaves both the image and its file path on the clipboard, and
  pasting an image pastes a shell-quoted path to it.
- **MCP confirmations appear when asked.** The banner was painted by
  the frame loop, and a resting window schedules no frames — every
  agent write died unanswered with nothing on screen. It repaints on
  registration now. `unterm-cli agent trust/untrust` accepts the
  documented parameter name it always printed in its own help.
- **A Windows upgrade leaves a terminal behind**, and a failed one
  leaves a trace; the default font is staged where the MSI actually
  looks.

## v0.63.2 — 2026-08-07

### Fixed

- **"Open in Unterm" reaches a window that is already open.** v0.63.1
  fixed the cold-launch half: right-clicking while Unterm was closed
  opened it at the folder, but doing the same with Unterm already running
  did nothing — AppKit records what a delegate answers at the moment the
  delegate is set, before our handler existed. The delegate is now re-set
  once after the handler is added, and deliveries to the running window
  land as focused tabs. Same cure for folders dropped on the Dock icon.

## v0.63.1 — 2026-08-07

A same-day patch: the fixes a day of hard dogfooding earned.

### Fixed

- **Backspace deletes again.** Switching input sources mid-composition
  stranded the IME's marked text, and macOS fed every Backspace to the
  ghost composition instead of the shell. Two locks now: any key arriving
  while a stale composition lingers clears it on the spot, and an
  input-source-change listener clears it before anyone even types.
- **The title-bar chevron answers corner clicks.** Insetting it from the
  window's rounded corner left ten dead pixels exactly where years of
  muscle memory throw the pointer. The icon stays inset; the target
  reaches the edge again.
- **The folder picker steps in front.** Its dialog belongs to a helper
  process nobody activated, which modern macOS may park behind the
  terminal — reading as "nothing happened". The dialog now activates
  itself, and a start directory the dialog cannot open no longer fails
  the whole picker.
- The Agent Inbox theme shows its name in the theme picker instead of a
  raw localization key, in all nine languages.
- CI's Windows gate woke from a two-day runner outage owing three stale
  entries (a renamed theme test, tests deleted with the dead statsbar
  ladder, and a section pointing at tests that moved into the engine with
  layout plan B); the required lists are reconciled against the codebase
  in full, and the kernel size budget stands at 12800/12800 lines and
  10/10 external dependencies — paid for by deduplicating the raster
  entry points rather than by raising the ceiling.

## v0.63.0 — 2026-08-06

The release the install deserved. 0.62.0's Core architecture was real, but
what a fresh install actually got was quieter: no `unterm-core` in any
package, a settings page whose every request bounced, and an emoji face that
had never drawn a single glyph. A day of dogfooding a clean install found
them all.

### An install now contains the product

- **`unterm-core` ships.** All six release pipelines — macOS DMG and zip,
  Windows MSI and zip, deb, AppImage — packaged the window and the CLI but
  not the engine daemon they both look for beside themselves. Every install
  silently fell back to the in-process engine; none of the Core architecture
  ever reached a user.
- **The settings page works in Core mode.** The window skipped registering
  itself when the Core hosts the agent API, so the page bootstrapped with no
  credentials and every call — including the one that fetches its own title —
  came back 401. The window now registers with the Core's port and token,
  which also revives the stale-registration takeover: a dead instance's
  record no longer squats on `server.json`.
- **macOS finally wears Logo A.** The brand refresh regenerated Windows and
  Linux assets and left the mac `.icns` to "the release process", which had
  no such step. The icns is now generated from the same assets, into the
  bundle template.

### Emoji, for the first time

- **The bundled emoji face never worked.** It was a COLRv1 font, which
  FreeType cannot rasterize — so the face opened, claimed the code points,
  and drew nothing, from the day it was bundled. It is now the CBDT bitmap
  build, the rasterizer picks the nearest strike and scales it, and a colour
  glyph renders as a silhouette the chrome can tint. The sidebar's ✋
  waiting badge exists on macOS for the first time.

### Typing keeps up

- **The pause-then-type lag is gone.** After two quiet seconds the render
  loop relaxed its engine polling to 96ms — and a keystroke did not wake it
  back up, so the first character after a pause could wait most of a tenth
  of a second to appear. Keyboard and IME input now snap the loop back to
  its 8ms cadence before the shell sees the byte.

### The window, straightened

- **The title bar sits on one line.** On macOS the quiet bar was four pixels
  shorter than the height AppKit centres the traffic lights for, and the
  bar's own text was nudged the other way: lights low, title high, chevron
  in the window's rounded corner. The bar now uses the platform's 28 logical
  pixels, the text centres on the lights' optical line, and the chevron has
  the margin the lights get on their side.
- **The shell picker appears when you reach for it.** At rest the sidebar
  footer is two things — new session and settings. Point at the row and the
  dropdown pill shows itself, centred, beside the label it belongs to.
- **A GUI stall leaves a trace again.** The stall watchdog lost in the
  rewrite is back: gaps over two seconds land in `stall.log` with their
  duration, so a frozen window is a diagnosis rather than an argument.

### Windows: open in a tab

- **Explorer's right-click grows "Open in Unterm tab".** macOS has handed
  directories to the running window via Finder all along; Windows always
  opened a new one. `unterm.exe --tab` forwards the directory to the live
  window as a new session and focuses it, and with nobody to take it,
  degrades to a plain open. No console flashes: the forwarding lives in the
  GUI-subsystem binary.

### Fixed

- The macOS folder picker no longer fails outright over a start directory
  it cannot open (an unmounted volume, a cloud placeholder): it asks again
  without the default location, and its error notice now names the cause.
- `assert!` messages in an edition-2018 crate printed their placeholders
  instead of the values; newer compilers rightly refuse.
- The `version_exit` test measures the product's startup rather than
  Gatekeeper's scan of a freshly linked binary.
- 110MB of accidentally committed Windows packaging output removed from the
  repository tip, with ignore rules so it stays out.

## v0.62.0 — 2026-08-05

Your shells stop belonging to the window. A per-user `unterm-core` process
holds the sessions and serves the agent API, so closing the window no longer
ends what was running in it, and an agent connected to Unterm stays connected
across a restart of the window it was watching.

### Sessions outlive the window

- **`unterm-core` owns the terminals.** Sessions, scrollback and split
  arrangements live in a process of their own. Close the window and reopen it
  and they are still there, contents and layout intact. Set
  `UNTERM_CORE_CLIENT=0` to keep the old single-process arrangement.
- **The agent API moved with them.** One MCP server, in the Core, serving the
  sessions it owns. Previously the window hosted it, so quitting the window
  disconnected every agent — even though the shells they were driving had
  nothing to do with that window.
- **A crashed Core no longer means restarting Unterm.** The window notices,
  says so, finds the replacement Core and rebuilds itself onto it. The shells
  the dead Core held are gone — nothing can bring those back — but the window
  recovers by itself and opens a fresh one.

### The confirmation before an agent types into your shell

- **It now shows you the command.** It used to lead with a byte count, so the
  one thing you needed in order to decide was also the first thing cut when
  the row ran out of room: `exec.run: len=22…`.
- **A newline hidden mid-command is flagged.** Approving `ls` and getting
  `rm -rf /` along with it is the shape this catches. An ordinary trailing
  newline is not flagged, because a warning that is always on is not a warning.
- **It is translated, and it fits.** Measured in display columns rather than
  characters — the Chinese labels are twice as wide as they look, and the key
  that refuses used to be the first thing pushed off the edge.
- **Being blocked tells you which kind.** "No window is open to approve this",
  "the user refused" and "nobody answered in time" are three different things
  to do next; all three used to arrive as the word *denied*.

### Fixed

- The CLI no longer reports "Unterm is not running" at an Unterm that is
  running and waiting for you to approve something. Its read timeout now
  outlasts the confirmation it is waiting on, so the real verdict arrives.
- A `unterm.conf` saved by Notepad or `Set-Content -Encoding utf8` is read
  instead of silently ignored — the UTF-8 byte-order mark used to swallow the
  whole file.
- Recordings, exports, trust lists and registries all honour
  `UNTERM_STATE_DIR`. 49 places had each worked out where state lives on their
  own, and most of them ignored it.

## v0.61.1 — 2026-08-02

A hotfix for Windows installs. If v0.61.0 would not open after upgrading,
this is the release that fixes it — install it directly over the broken one.

### Windows

- **Upgrading from 0.57.4 left an install with no terminal in it.** The old
  WezTerm-era `unterm.exe` was stamped file version 1.0.0.0; the next-core one
  is stamped 0.61.x, which Windows Installer reads as *older*, so the upgrade
  skipped copying the new exe and then deleted the old one with the old
  product. The installer now forces every packaged file onto disk
  (`REINSTALLMODE=amus`), which also repairs installs already in that state.
- **Startup failures are no longer silent.** unterm.exe is a GUI-subsystem
  binary; a fatal error used to vanish with the process. Fatal startup errors
  and panics now show a message box and are appended to `~/.unterm/panic.log`.
- **A backend only wins after proving it can present.** Graphics bring-up now
  configures the real surface and takes a first frame before committing to
  DX12; on failure it falls back to GL (ANGLE), and a wgpu error at runtime is
  a logged frame skip — plus a one-shot swapchain reconfigure — instead of a
  process death.

### Packaging, all platforms

- JetBrains Mono Regular — the default terminal font, opened by file name —
  now actually ships in the MSI, the Windows zip, and the macOS DMG. The
  macOS DMG also gains the Symbols Nerd Font and emoji faces it had been
  missing entirely: an installed 0.61.0 drew every chrome icon as an empty box.

## v0.61.0 — 2026-08-02

The first release in which the kernel replacement is *finished*: feature
parity with the WezTerm-based 0.57.4 closed item by item against a
159-requirement ledger and a 29-item interaction audit, on the platform
people actually run it on.

### Performance

- **22ms from launch to a live MCP surface** on macOS, against 7.1s for the
  old kernel on the same machine. Windows installs start in 761ms vs 1349ms.
- **Throughput holds**: 200k lines through the PTY in 0.45s, identical to the
  old kernel. Idle at a prompt stays at 6.6% of a core (was 80% pre-0.60).

### macOS, natively

- The window keeps its real frame: traffic lights, system corners and shadow
  over the custom chrome (`titlebar_transparent` + fullsize content view).
  No brand mark crowding the corner — the Dock already says whose window it is.
- A point is a point: `font_size 13` is 13px, the same number Terminal, iTerm
  and Warp mean. The default face is the bundled JetBrains Mono again, whose
  generous line gap is what made 0.57.4's rows breathe.
- CJK text is finally right, four fixes deep: the spacer cell after a wide
  character no longer counts as a phantom column (TUI boxes aligned, links and
  copy-mode columns correct past any hanzi); font collections are enumerated
  face-by-face so PingFang Regular wins over Hiragino W0 hairline; the
  on-demand font assets directory joins the scan; and glyphs sit centred in
  their double cell at natural size. A macOS coverage curve gives strokes the
  weight CoreText would.
- Interactive screenshots (`screencapture -i`, hidden-window variant included)
  and the system folder picker are real on macOS and Linux, not Windows-only
  stubs. `capture.window` works headlessly via CGWindowList.

### The agent surface

- The MCP write-confirmation banner asks in the status row, wakes an idle
  window to show itself, and answers to Enter — verified end-to-end:
  park → banner → approve → write → audit.
- `allowed_patterns` in the command policy is enforced (blocks always win;
  an empty allowlist means no allowlist). `policy.check` previews exactly
  what execution will decide. (#16)
- The audit trail persists: redacted JSON lines in per-day user-only files,
  thirty days kept, backfilled into `session.audit_log` on restart. (#18)

### Fixed

- Go-to-directory jumps again from every entry point, with the in-app palette
  as the feature and the OS picker as its Ctrl+O row.
- The command palette, tooltips and the quick menu render on their own top
  tier: nothing bleeds through a modal card, file tree open or not.
- Search reads through the same history path as `screen.text`, so a live PTY
  can no longer report zero matches while text is visibly on screen.
- The Git dock only swallows mouse presses; releasing a drag over it no
  longer wedges the selection. A tree directory opens on one click and only
  cds on a double, through POSIX-quoted paths.
- Per-pane scrollbars and the pane close button are back to 0.57.4's exact
  geometry; palette selection clamps instead of wrapping.

## v0.60.0 — 2026-07-30

The version jumps from 0.57 because what is underneath it changed completely.
Unterm was a fork of WezTerm. It is not one any more: WezTerm is gone from the
build and everything it used to do is done by a kernel written for this product.

### Changed

- **The terminal kernel is Unterm's own.** Parsing, the screen model, scrollback,
  Unicode width, selection, panes and sessions are all `next-core` now, held to
  a hard budget of 12,000 source lines and 10 direct dependencies so it stays
  something a person can read. The front end is winit + wgpu.
- **The window is drawn from a design scale rather than the terminal grid.** The
  chrome has its own proportional face at 13pt; it stopped being laid out in
  terminal cells, which is what used to spell the wordmark `u n t e r m`.
- **The left tab strip is the primary navigation again**, with project groups,
  shell and agent icons, count badges, and a jade rail on the active row. The top
  bar is a single row of labelled actions and carries no tabs.

### Fixed

- **An idle window cost most of a CPU core.** The event loop polled as fast as
  the CPU allowed, and every pass re-listed sessions, re-derived the title and
  resized every pane -- a PTY resize syscall per pane, four times a second,
  forever. It now waits between frames, drops to 48ms once nothing has happened
  for two seconds, and only resizes a pane when the pane actually moved.
  Measured idle at a prompt, release build: **80% of a core before, 6.6% after**.
- **Focus reporting never worked.** Two `WindowEvent::Focused` arms, the second
  unreachable, and the unreachable one was the half that sent DEC mode 1004. vim
  and tmux have been showing the wrong focus state the whole time.
- **The chrome had no icons.** The bundled Nerd Font was requested by family
  name, which only works for installed fonts, so every icon resolved to nothing.
  Bundled faces are now loaded by file.
- **The play mark `▶` drew nothing while still advancing the pen.** The bundled
  colour-emoji face sat ahead of the installed families and claims text symbols
  it cannot render under a monochrome pass. It now sorts last, and rasterisation
  skips any face that returns an empty bitmap.
- **`unterm-services` and `unterm-cli` did not build on Linux or macOS**, having
  called `libc::kill` without declaring libc. Nothing caught it because CI was
  still checking crates that the WezTerm removal had already deleted.

## v0.57.4 — 2026-07-25

### Fixed

- **`server.health` now reports the instance's real MCP port.** The response hardcoded 19876, so on multi-instance setups (alpha/bravo/…) every window claimed the same port — an agent probing health on bravo would be told to connect to alpha's port. The port now comes from the instance's own server info.
- CI: the cockpit verification timeout test no longer flakes on busy Windows hosts — process-tree teardown via `taskkill` gets a realistic cleanup deadline, and the timing assertion reports the measured duration on failure.

## v0.57.3 — 2026-07-24

### Fixed

- **The bottom-bar screenshot chips (`capture:exclude` / `capture:include`) are visible again.** The v0.57.2 responsive status bar gated them behind a ≥208-column window — wider than a 13–14" laptop can reach even fullscreen (~150–180 columns), so the chips effectively vanished. They now appear from 128 columns, the same tier as the proxy/mcp chips, with a unit test locking the laptop-fullscreen case.
- **Theme switching no longer transiently corrupts the left tab bar.** Every theme switch reloads the config, which rebuilds the glyph-texture atlas — but the left tab bar's cached element (which stores atlas coordinates) was not invalidated on that path, so it painted stale sprites (wrong colors, or garbled glyphs once the atlas layout shifted) until its 5-second cache TTL expired. Atlas recreation now invalidates the left tab bar in `recreate_texture_atlas()` itself, covering every current and future caller; the local theme-apply path invalidates it too. A/B frame captures confirm the sidebar now switches in the same frame as the pane.

## v0.57.2 — 2026-07-23

### Fixed

- **Right-click copy now works inside mouse-aware TUIs (Claude Code, vim, htop).** Selecting text with the bypass modifier (Shift+drag) and then plain right-clicking used to forward the click to the application — the copy silently never happened, which read as "right-click copy isn't implemented" in exactly the panes agents live in. An Unterm-side selection can only exist in such panes via the bypass drag, so it now proves the gesture: right-click completes the copy. Without a selection the click still belongs to the TUI (no paste hijack). Live-verified on macOS against a mouse-reporting pane.

## v0.57.1 — 2026-07-22

### Fixed

- **macOS: Ctrl+Left-click is treated as a secondary click only when CTRL is the sole modifier.** The v0.57.0 pointing-device workaround matched any CTRL-containing chord, which hijacked the default Ctrl+Shift window-drag gesture and silently shadowed user CTRL mouse bindings — each of them pasting the clipboard instead. A consumed Ctrl+Left press now also swallows the rest of that physical gesture, so a single click can no longer both paste and trigger the default drag/release bindings (extend selection, open link).
- **An empty clipboard no longer shows a "couldn't paste" error.** Right-clicking with nothing on the clipboard is a normal no-op now, on every platform; the red failure notice is reserved for real read failures. (Live-verified on macOS along with copy, paste, and Ctrl+click secondary paste.)
- **Sidebar: the active tab is revealed again when row churn pushes it out of view.** Reordering the active tab or closing tabs above it scrolls it back into the viewport; scrolling away yourself still isn't overridden.
- **Sidebar: duplicate project names always get a parent hint.** When one project path's tail is contained in another's (`/acme/app` vs `/work/acme/app`), the shorter one now falls back to its immediate parent instead of rendering an ambiguous bare name; narrow headers no longer overflow into the count badge by one column.
- **Paste to a closed pane no longer leaks per-pane state**, and the duplicate-name disambiguation search no longer reruns its O(projects²) scan on every paint tick — it's memoized on the actual project set.

### Added

- Unit tests locking the secondary-click modifier matching, the mouse-reporting guard, and the suffix-contained duplicate-name fallback.

## v0.57.0 — 2026-07-21

### Added — Fleet verification loop

- **Automatic verification per Fleet member.** Review can infer and run conventional validation commands for Cargo, Go, npm/pnpm/yarn, Python/uv, Maven, Gradle and .NET projects, or run an explicit command. Results persist locally with status, exit code, duration and a bounded log; timeouts terminate the full process tree.
- **Candidate scoring and ranking.** Review ranks Fleet members using verification status and change size, while showing changed files, line churn, untracked files, commits ahead, elapsed time and worktree health. Git sampling runs off-thread behind a short cache and never blocks the page.
- **Safe member retry.** Failed members can restart in their existing isolated worktree without losing committed, staged, unstaged or untracked changes. Attempts and launch errors are persisted with backward-compatible Fleet data.
- **Verification-gated merge.** A normal squash merge requires the member's latest verification to pass. MCP/CLI can explicitly use `force` to override the gate; the override and verification record are included in the audit response.
- **Web, MCP and CLI parity.** Added `review.verify`, `fleet.retry`, `unterm-cli review verify`, and `unterm-cli fleet retry`, plus Review controls for validation, logs, retry, rank and score.
- **Fast project and window navigation.** The left sidebar now groups tabs by a stable repository root, disambiguates equal project names with their parent directory, and exposes an always-visible fuzzy search. Results include tab number, Agent or foreground command, full project path and split count.

### Fixed

- **Windows checkpoint diffs include untracked files correctly.** The platform now passes exactly one null device when generating synthetic patches. Rollback verifies the restored Git tree, and merge responses include commit and staged-file audit data.
- **Right-click copy and paste target the clicked pane again.** Split-pane clicks no longer re-resolve to a stale active pane, and Windows clipboard reads once again start on the event-loop thread instead of silently failing on a worker.

### Changed

- **New command-loop brand mark.** The app icon and every logo surface (macOS .icns, Windows .ico, Linux hicolor ladder, sidebar / titlebar marks, website favicons and social card) move to the command-loop terminal mark — a metal U-loop with a jade prompt chevron on the dark tile.

## v0.56.0 — 2026-07-21

### Changed

- **The documentation caught up with the product.** README and unterm.app were rebuilt around Agent Cockpit as the headline: the MCP reference now documents the full surface — 97 methods across 21 namespaces (the `agent`, `cockpit`, `fleet`, `review`, `profile`, `meta`, `upload`, and `ghost` namespaces were previously undocumented) — and the CLI reference covers all 32 subcommand families, including the `fleet` and `review` families and the cockpit's `agent status / signal / inbox / enable-hooks`, each verified against the shipping binary. The site's capability map and per-namespace counts were corrected from the stale numbers (65 methods / 11 namespaces / 22 CLI commands).
- **No engine changes since v0.55.3.** This tag exists so the in-app version string, the update poller, and the website all point at the same milestone as the refreshed documentation.

## v0.55.3 — 2026-07-13

### Fixed

- **The "jump to bottom" button now actually scrolls to the bottom when clicked.** The button (added in v0.55) rendered correctly but its click handler was shadowed by an earlier catch-all match arm in the mouse dispatcher, so clicking it did nothing — only the keyboard `ScrollToBottom` worked. The dedicated handler is now reachable. (This also un-breaks the `-D warnings` CI check, which had been failing on the unreachable pattern since v0.55.1.)

## v0.55.2 — 2026-07-13

### Fixed

- **Windows: the minimize / maximize / close buttons no longer disappear when the window is narrowed.** In the top tab bar, the tab cluster carried a higher paint order (`zindex 1`) than the floated window-control cluster (`zindex 0`). A single tab is sized up to `window_width / tab_count`, so on a narrow window it extends across the bar and painted over the window controls, hiding them. The window-control cluster now paints on top (`zindex 2`), and click hit-testing already favors it, so the buttons stay both visible and clickable at any width.
- **Long login URLs (e.g. Claude Code's OAuth link) are now clickable and copyable in full.** Logical-line reconstruction capped a wrapped line at 1024 characters, which split URLs longer than that: clicking opened only the fragment under the cursor, and copying a selection that crossed the split inserted a newline mid-URL, breaking the paste. The cap is raised to 8192 — enough for any real login URL, still guarding the megabyte-JSON pathological case, and only computed on hover / selection.

## v0.55.1 — 2026-07-13

### Fixed

- **Windows: Claude Code no longer errors after every turn.** Claude Code executes its hooks through bash (Git Bash) even on Windows, and the cockpit hook command v0.55.0 wrote — `C:\Program Files\Unterm\unterm-cli.exe …` — was unquoted, so bash split it at the space and ate the backslashes, failing with `/usr/bin/bash: line 1: C:Program: command not found` at the end of every turn. The hook command is now quoted and uses forward slashes (valid in bash, PowerShell, and cmd alike). Re-running `setup-ai` (which the GUI does automatically on a version bump) or `unterm-cli agent enable-hooks` self-heals an existing broken entry in place rather than appending a duplicate. Only Claude Code and Aider were affected; Codex's `notify` is an argv array executed directly and was always fine.

### Added

- **"Jump to bottom" button on scrolled-away panes.** When a pane's viewport is scrolled off the live tail — reading history while an agent keeps streaming output — a small chevron button appears in the pane's bottom-right corner. Click it to return to the bottom and resume following; it disappears once the pane is pinned to the tail again. Keyboard `ScrollToBottom` is unchanged; this is the mouse-flow counterpart.

### Changed

- **The Web Settings page shows the release version, not just the build stamp.** It now reads `v0.55.1 (20260713-…)` — the semantic version you recognize first, the git build stamp (for bug reports) in parentheses — instead of only the raw stamp, which read as "not updated" right after installing a new release.

## v0.55.0 — 2026-07-11

### Added — Agent Cockpit

Unterm is the terminal AI agents can drive. v0.55 adds the other half: the terminal now sees, aggregates, and orchestrates the agents running inside it.

- **Agent state, live, everywhere.** Unterm watches every pane for AI agents (Claude Code / Codex / Gemini CLI / Aider / …) and folds four signal layers — official lifecycle hooks, OSC title/progress/notification parsing, foreground-process detection, and screen-text heuristics — into one state per pane: working, needs-you, done, idle. Zero configuration for Claude Code and Gemini; `unterm-cli agent enable-hooks` (run automatically by setup-ai) wires exact hook reporting for Claude Code, Codex, and Aider, merge-only with `.unterm-bak` backups.
- **You can see it without looking for it.** Sidebar tabs carry a state dot (breathing blue = working, amber = needs you, green = done); the top bar shows a cross-window tally chip that turns amber the moment any agent blocks on you. Click it — or press `Ctrl+Shift+A` — for the **Agent Inbox**: every agent sorted waiting-first, Enter jumps straight to its pane, wherever it lives.
- **Fleet: one task, N agents, N isolated worktrees.** Launch from the Inbox (or `unterm-cli fleet launch --agents claude,claude,codex -- <task>`): each member gets its own git worktree beside the repo (`../<repo>.fleet/…`), its own branch, and its own tab whose badge tracks that member's state. Crew presets are built from the agents actually installed; `claude+codex+gemini` runs the same task through three different models.
- **Review: nothing an agent does is untracked.** The moment an agent starts working in a repo, Unterm takes a non-invasive checkpoint (a dangling commit — HEAD, index, and files untouched). The new **Review** page in Web Settings shows every fleet member and checkpoint with line-level diffs (untracked files included), squash-merges a member's work into your repo as staged changes (the commit stays yours), discards what you don't want, rolls a repo back to any checkpoint, and compares two members' takes side by side.
- **Everything above is also MCP + CLI.** Twelve new methods (`agent.status/signal`, `cockpit.inbox`, `fleet.*`, `review.*`) and matching `unterm-cli agent status/signal/inbox`, `fleet`, and `review` subcommands — external agents can drive the cockpit itself.

### Fixed

- **CJK input methods no longer make palette inputs look dead.** With an IME active, keystrokes enter composition and never arrive as key events — palettes received nothing while the marked text painted at the pane cursor *behind* the card. Composition now previews inline in the palette's input line (tinted until committed) and the IME candidate window anchors to it. Applies to the fleet palette and the directory-jump palette.
- **OSC 9 / OSC 777 notifications now actually reach the window.** They were dropped by the mux-subscription pre-filter before any window-side consumer could see them.
- **MCP methods accept the documented `pane_id` parameter** (previously only `id` / `session_id` worked).
- **`unterm-cli agent signal` routes to the instance that owns the calling pane** (via the instance-unique `gui-sock-<pid>` in the pane's environment) instead of whichever instance registered last — with several windows open, hook events could tag the wrong pane.
- **Sidebar no longer rebuilds on every agent title-spinner frame.** Agents animate a braille spinner in their pane title several times a second, and the raw title sat in the sidebar cache key — every frame forced a full (~44ms) sidebar rebuild for as long as an agent worked. State glyphs are now stripped before the title enters the cache key.

## v0.54.5 — 2026-07-10

### Fixed

- **Ctrl+Shift+O now actually opens the directory-jump palette.** The shortcut was declared on the command definition but the action was never listed in the default-actions table that the key map is generated from, so the binding never existed and the keystroke fell through to the shell as `^O`. The palette was reachable only from the toolbar folder button and the context menu; the documented shortcut now works.
- **macOS/Linux: the bottom bar no longer mislabels the shell as `zsh (wsl)`.** The WSL heuristic was "the foreground process path starts with `/`" — which is true for every shell on unix platforms (`/bin/zsh`), so the `(wsl)` suffix appeared everywhere. The heuristic now applies only on Windows, where it correctly marks shells running inside WSL.

## v0.54.4 — 2026-07-10

### Fixed

- **The top-bar stats (cpu / mem / uptime / git) now update in real time.** They were frozen at whatever the first paint sampled, for two stacked reasons: the periodic status timer only re-arms inside the title-update path, which nothing reaches without a Lua status handler — so the timer died after one tick; and the stats text isn't part of `TabBarState`, so even a live timer never noticed it changing. The status tick now drives the title update directly, and the stats text participates in the chrome invalidation check. The bar repaints only when a value actually changes (~every 2s while values move, never when idle).
- **Windows: CPU% in the top bar shows a real value instead of a permanent 0.0.** The old sampler was a PowerShell `Get-Process` shim (a hidden ~100ms process spawn per refresh) that couldn't compute a percentage at all. It's now native Win32 (`GetProcessTimes` deltas between refreshes + `GetProcessMemoryInfo`), so the value is real and the refresh is effectively free.
- **Thin lines and small chrome text no longer smear or vanish.** Vertically centering an even-height child in an odd-height container produced a half-pixel offset, and the GPU's linear sampling spread every 1px stroke across two rows at ~50% alpha — the maximize button lost its top edge entirely and the stats text read as clipped. Middle-alignment now rounds to whole pixels.
- **Windows: the directory-jump palette's deep-scan rows indent correctly.** Relative paths were built with `\` separators on Windows while the depth indent counts `/`, so every nested row rendered at depth 0. Paths are now normalized to `/` everywhere.
- **The directory-jump palette no longer paints past its right edge on long paths.** Deep-scan labels and the dim path hints aren't clipped by the layout, so an over-long path pushed the text — and the selected-row highlight with it — outside the card. Labels and hints are now ellipsized from the left (`…window/render`) to the card's width.
- **The directory-jump palette shows one cursor, not two.** The mouse-hover highlight and the keyboard selection were independent, so hovering one row while arrowing to another showed both at once. Hover now moves the selection itself (launcher-style), so mouse and keyboard share a single cursor.

### Changed

- **The sidebar↔bottom-bar corner uses the same dark seam as the top chrome.** The bottom bar's top hairline was a light foreground-alpha line that disappeared against the sidebar's grey; it now uses the pane-background tone, matching how the top bar's seam is drawn, so the chrome frame reads consistently.

## v0.54.3 — 2026-07-08

### Fixed

- **No longer crashes on launch on GPU-less hosts (VM / RDP / cloud Windows / old GPUs).** When the OpenGL front end is rejected and Unterm falls back to WebGpu, the initial surface configuration used the window's dimensions verbatim — but configuring a wgpu surface with a 0 width or height panics ("Invalid surface"). On a GPU-less host the window can report 0 dimensions at that moment (the WARP software adapter, an unrealized window), so Unterm aborted before the window appeared. The initial surface size is now clamped to at least 1×1 (matching the existing guard on the resize path); the real size is applied as soon as the window is measured.

## v0.54.2 — 2026-07-06

### Fixed

- **Fullscreen no longer lets the macOS menu bar cover the terminal's top chrome.** In non-native (simple) fullscreen the window covers the whole screen, and the menu bar was set to auto-hide — so moving the mouse to the top revealed it as an overlay that covered Unterm's own top row (stats + toolbar buttons: settings, search, split, …), making them unreadable and unclickable. The menu bar and dock are now fully hidden in fullscreen for a true immersive mode, so they can't reveal on hover. macOS only.

## v0.54.1 — 2026-07-06

### Fixed

- **Pasting no longer freezes the window for up to half a second.** macOS pasteboards are lazy: reading the clipboard makes a synchronous cross-process request to whichever app owns it (a browser, editor, or IM), and that read ran on the GUI thread — so pasting content copied from a busy or slow source app stalled the whole window until that app answered. The clipboard is now read on a background thread. Text copied inside the terminal was already fast and stays fast.
- **Double-clicking a word no longer copies an extra character.** The mouse pixel-to-cell mapping rounded the click position to the nearest cell boundary — a forgiveness meant for drag-selection endpoints that also applied to a fresh click, so double-clicking the right half of a character rounded into the next cell and the word selection grabbed one extra letter (`hello` → `hellow` / `ohello`). A click now resolves to the cell the pointer is actually inside; dragging still rounds so the selection endpoint stays forgiving.

## v0.54.0 — 2026-07-05

### Performance

- **Cold start is 2.8× faster: ~780ms → ~280ms to first frame.** Five startup-path optimizations: config keys are validated against a precomputed key set instead of materializing the whole config per key (Lua eval 297ms → 8ms); the second config load is skipped unless the GUI actually queried screens/appearance before startup (128ms → 0); WSL distros are enumerated from the registry instead of spawning `wsl.exe` (43ms → 4ms); the 1119 built-in color schemes parse in parallel and warm in the background (195ms → 43ms); and the OpenGL context is prewarmed on a helper thread right after argument parsing, then adopted by the real window (GPU setup 222ms → ~110ms, fully overlapped).
- **Sustained output no longer burns a CPU core on the UI thread.** During output floods (hundreds of repaint requests per second), the throttled `WM_PAINT` handler returned without validating the update region, so Windows re-queued `WM_PAINT` continuously and the message loop spun at ~91% of a core. It now validates the region and lets the frame-rate timer re-invalidate; the UI thread drops to ~4% during the same flood.
- **The MCP server stays responsive during output floods.** Same root cause as above: MCP operations that need the main thread were starved by the paint storm, so `unterm-cli` calls timed out after 30s mid-flood. They now answer in tens of milliseconds.

### Fixed

- **The first terminal row is no longer clipped under the top bar.** The reserved chrome height was still the old 1.6× title-cell formula while the quick-action buttons had grown the painted chrome to ~2× + divider, hiding the top ~16px of row one. The reserved height is now derived from the same button-geometry constants the layout uses, so they can't drift apart again.
- **The settings-menu prewarm no longer fails on small glyph atlases.** The menu's codicons/CJK labels could outgrow the startup atlas; the prewarm now grows the atlas in place (like the paint pass does) instead of giving up, which also spares the first real menu open the atlas-growth hitch.
- **CLI commands without `--id` now target the pane you're looking at.** `session.list` exposed an unordered HashMap walk and the CLI picked its first entry, so with several panes open a bare `unterm-cli exec run` could type into a random pane. The list is now sorted with an `is_active` flag and the CLI prefers the active pane.
- **`session.resize` refuses panes that are laid out by the GUI window** instead of silently desyncing the PTY grid from the visible grid (content clipped / wrapped wrong until the next window resize).
- **A mistyped CLI flag can no longer end up typed into your terminal.** Trailing command/text arguments no longer accept unknown flag-like tokens (`--sesion 0 ...` previously flowed into the command string and was sent to the live pane); clap now rejects them with a hint to use `--`. Flags after the first command token (`ping -n 1 ...`) and the documented `-- --flag` escape are unaffected.

## v0.53.2 — 2026-07-04

### Fixed

- **The left sidebar no longer covers the bottom status bar.** The sidebar's trailing `+` / shell-picker row overflowed its surface and dragged the whole panel down over the bottom info bar, hiding the shell name and the start of the working directory. The footer is now reserved inside the sidebar's height so it meets the status bar flush.
- **Double-clicking a directory in the tree opens the right one.** The first click of a double-click expands the directory and repaints, shifting every row below; the second click then hit-tested a shifted row and `cd`'d to the wrong directory (intermittently, as a repaint race). The double-click now acts on the path captured by the first click and undoes that click's expand.
- **The hover/selection highlight no longer lands on two rows at once.** The hover hit test used an inclusive interval, so two vertically-adjacent rows both matched on the pixel they share. It now uses a half-open interval, so each row owns its top edge but not its bottom edge.
- **macOS traffic-light dots are the right size on Retina.** The custom-drawn window buttons were sized in raw device pixels, rendering at half the native cap diameter on 2× displays. They now scale with DPI.
- **The ↔ resize cursor no longer appears over the tab rows on HiDPI.** The sidebar resize hit test compared the physical mouse position against a logical edge coordinate as a fallback, which matched in the middle of a tab row on 2× displays. Only the (correct) physical test remains.

### Changed

- **Clearer chrome across all themes.** The sidebar↔content and bottom-bar↔content edges use a clearly-visible hairline instead of tone-only contrast, and the top-bar action icons are brighter, so divisions and buttons read cleanly on the dark themes.

## v0.53.1 — 2026-07-03

### Fixed

- **Windows no longer crashes on startup on GPU-less / old-GPU machines.** When the initial software OpenGL front end is rejected and Unterm falls back to WebGpu, the render backend is briefly torn down and rebuilt. The background settings-menu prewarm could fire during that window and dereference the absent render state, aborting the process before the window ever appeared (seen on Windows-on-ARM and in VM / RDP sessions). The prewarm now backs off cleanly and the menu builds once the WebGpu backend is live. macOS and Linux were unaffected.

## v0.53.0 — 2026-07-03

### Added

- **Composer — a prompt queue for driving agents (`Ctrl+Shift+J`).** Queue up several prompts and run them into the active pane one after another. In auto-approve mode the Composer smart-advances through an agent's confirmation prompts, so a batch of instructions runs to completion without babysitting each step.
- **Read-only Git panel (`Ctrl+Shift+G`).** A right-docked panel shows the active pane's repository at a glance — branch, upstream tracking, and working-tree status — without shelling out. The terminal reflows around it, and it toggles away just as fast.
- **Distinct left-sidebar tab titles.** Each sidebar row now derives its label from the pane's foreground command, so a window full of shells reads as its actual work (`zhitong@host`, an editor, a build) instead of a column of identical `zsh` entries.
- **`USAGE.md` agent-terminal guide** documenting the Composer / prompt queue, the Git panel, and the tab-title behavior.

### Changed

- **Unified chrome.** The top bar, left sidebar, and bottom status bar now share one continuous frame and tone (top-left Unterm wordmark, frameless top-bar buttons, no redundant dividers), so the window reads as a single surface rather than three stacked strips.
- **Otty-style left tab bar.** The active row gets a rounded accent-colored selection, rows carry quiet activity indicators, and group headers are cleaner.

### Fixed

- **The left sidebar no longer covers the bottom status bar.** The sidebar's trailing `+` / shell-picker row was overflowing its surface and dragging the whole panel down over the bottom info bar, hiding the shell name and the start of the working directory. The footer row is now reserved inside the sidebar's height, so it meets the status bar flush and the info bar shows in full from the left edge.
- **CJK locales no longer garble menu, overlay, and shell-selector cards.** Wide-character width is measured in cells, so cards laid out under a Chinese locale stop showing mojibake.
- **Windows: no console-window flashes at startup**, a **process-lock self-deadlock** that could hang the window from ever showing is resolved, and the status-bar working directory no longer carries a stray remote-host prefix.
- **`Ctrl+Shift+J` reliably opens the Composer** — the toggle is now registered in the command list.
- **Less tofu flash on first paint.** The top-bar wordmark, tree-sidebar glyphs, title font, and directory-jump glyphs are prewarmed so they render immediately instead of flashing missing-glyph boxes.

### Performance

- **Smoother sidebar resize.** Dragging the sidebar edge now throttles the PTY reflow to ~25 fps instead of reflowing on every pixel of the drag.

## v0.52.0 — 2026-06-29

### Added

- **More AI agents recognized out of the box.** The baked agent manifest now ships definitions for **Kimi Code CLI** (Moonshot login or BYO key) and **Trae Agent** (provider / model / config-driven), so they are auto-discovered and registerable like the existing agents without a manifest refresh.

### Fixed

- **Windows windows can always be grown again.** The window minimum size is now clamped so a window can no longer be shrunk to a tiny size that left it impossible to drag back larger.
- **Windows clipboard survives transient contention.** Copy/paste now retries when another process briefly holds the Windows clipboard open, instead of failing the operation outright.

### Performance

- **Fewer GUI stalls.** The left tab bar, status bar, top stats bar, ghost-text, and pane paint paths were reworked to cut per-frame work, keeping the UI responsive under load.

## v0.51.1 — 2026-06-20

### Fixed

- **Directory-jump finder no longer leaves a big empty gap above the results.** When the finder had more than one page of matches, the scrollbar — a tall floated block placed before the rows — pushed every result and the footer down by its full height, so the matches sat at the bottom under a large blank band. The rows now sit directly under the search field with the scrollbar floated alongside them.

## v0.51.0 — 2026-06-20

### Added

- **Native macOS glyph weight (`font_smoothing`).** The CoreText rasterizer now applies the system's grayscale font smoothing by default, so terminal and chrome text pick up the same stem-darkening as Terminal.app instead of rendering thin. New `font_smoothing` option (default on); set it to `false` for the lighter Warp-style HiDPI look. macOS only.

### Changed

- **Sidebar typography breathes.** The chrome UI font is now 13.5pt with looser row leading, so left-tab labels read larger and less cramped. The bottom footer is a single quiet "DO AI PM" caption, with a generous gap above the add-tab `+` row so it is no longer mis-clicked.

### Fixed

- **Split divider draws all the way to the edge; pane close button sits in the corner.** The vertical-split divider now spans the full pane width to the window border instead of stopping a few pixels short, and the per-pane close `×` moved out of the chrome gutter onto the pane's first content row, tucked against the top edge and the divider.

### Performance

- **Left sidebar scales to many tabs.** Per-tab metadata (title / agent / working directory) is gathered only for the visible rows instead of for every tab on every repaint, keeping windows with dozens of sessions responsive.

## v0.50.2 — 2026-06-18

### Fixed

- **Theme switching now repaints the active input row immediately.** Runtime theme changes update the window config, terminal palette, and line render caches together, so the prompt no longer stays in the previous theme until Enter is pressed.
- **Bottom status text is vertically centered.** The status bar now accounts for its own vertical padding in layout and paint, avoiding the old low-sitting text.
- **Terminal appearance polish.** Refined built-in theme palettes, sidebar spacing, active-tab contrast, and the live settings theme switch path so the UI reads more consistently across light and dark skins.

## v0.50.1 — 2026-06-17

### Fixed

- **macOS Chinese / IME input no longer flashes garbled text before settling.** The Cocoa string bridge now reads the actual UTF-8 string instead of truncating by UTF-16 code-unit length, so composed CJK text is rendered with complete bytes from the first frame.

## v0.50.0 — 2026-06-17

### Changed

- **Official site now tracks the current release.** The homepage hero badge, footer version chip, latest download URLs, and release fallback all point at `v0.50.0`, so visitors and build-time fallbacks stay aligned with the published tag.

## v0.44.4 — 2026-06-16

### Fixed

- **Left sidebar selection now reads as one surface instead of stacked overlays.** The active row uses a deeper neutral fill, the cyan marker is inline with the row content, and the outline was removed so the selection no longer looks like layered gray boxes.
- **Scrollbar interaction is reliable again.** The left sidebar scrollbar now sits flush against the edge, the thumb track matches the visible rows, and wheel / drag input stays responsive without fighting the row layout.
- **New tabs activate cleanly.** Spawning a tab no longer does a redundant second activation pass, which keeps focus and scroll position stable.

## v0.44.3 — 2026-06-15

### Fixed

- **Visible seam between the top bar and the left sidebar.** The
  v0.44.1 / v0.44.2 attempts (1.3× / 1.0× chrome height) both broke
  worse than they fixed: shortening the chrome clipped the macOS
  traffic lights and the terminal's first row, and the user's
  recurring complaint ("边栏压住顶栏") wasn't a geometry overflow at
  all — the chrome's background and the sidebar's background both
  resolved to near-identical greys (sidebar bg lifted only 5 % over
  chrome bg), so the boundary between them was invisible and the
  chrome's empty lower region read as a continuation of the sidebar.
  Restored chrome to 1.6× cell_height (the size everything was
  designed around) and added a 1 px divider line at the chrome's
  bottom edge in `bar_fg * 0.12` alpha — matches the divider already
  drawn at the sidebar's right edge, so the chrome / sidebar /
  terminal panels each read as their own surface.

## v0.44.2 — 2026-06-15

### Fixed

- **macOS chrome dead band below the traffic lights.** v0.44.1's chrome
  was still 1.6× cell height (~50 px) — the AppKit native traffic
  lights anchor to a fixed ~14 px y-offset from the window's top edge
  regardless of chrome height, so the lights sat at the top with ~22 px
  of empty bar below that nothing filled. Dropped the multiplier to
  1.0× cell height (~31 px) so the chrome matches the lights' natural
  row; codicons + stats text now share the same row as the lights and
  the sidebar's first tab sits flush against the chrome's bottom edge
  with no visible gap.

### Changed

- **Default `integrated_title_button_style` back to `MacOsNative` on
  macOS.** v0.44.1 had flipped the default to `MacOsCustom` (the new
  custom-drawn dots) to chase pixel-exact centering, but that lost the
  AppKit hover glyphs (X / − / +) and the rendered dots looked flatter
  than the OS lights. Reverted to `MacOsNative`; `MacOsCustom` stays
  available for users who explicitly want it via `unterm.lua`.

## v0.44.1 — 2026-06-15

### Added

- **`IntegratedTitleButtonStyle::MacOsCustom`** — three filled circles
  (Apple-palette red / yellow / green) drawn through our own box-model,
  so `VerticalAlign::Middle` lands them at pixel-exact chrome center.
  AppKit's native NSWindowButton widgets are anchored to a fixed
  y-offset from the window's top edge, not the chrome center, so the
  unified Warp-style top bar always left the lights off-axis (with a
  dead band either above or below depending on chrome height). The
  custom dots route clicks through the existing `TabBarItem::WindowButton`
  handler — close / minimize / zoom work identically. Default on macOS
  flipped from `MacOsNative` → `MacOsCustom`; set
  `integrated_title_button_style = "MacOsNative"` in `unterm.lua` to
  go back to OS-drawn lights (which include the X / − / + hover
  glyphs that the custom dots don't reimplement).

### Fixed

- **Stats segment overlapped the traffic lights on narrow windows.**
  The right-aligned stats text + codicon cluster floats from the right
  edge; as the window shrank past ~900 px the codicons reached the
  traffic-light reservation and the stats text started drawing under
  the lights. The stats composer now early-returns empty when
  `pixel_width < 900` — codicons stay (they're controls, not status)
  and the stats segment re-appears as soon as the window widens past
  the threshold.

## v0.44.0 — 2026-06-15

### Added

- **Per-pane top stats bar.** The tab row now carries an inline status
  strip for the active pane: branch + ahead/behind from `git status`,
  the foreground process name, its CPU / RSS / uptime, and the active
  MCP agent if one is driving the pane. Git and process info refresh
  off the render thread on a short cache so typing isn't slowed; both
  `ps` parsing (Unix) and a PowerShell `Get-Process` shim (Windows)
  feed the same pipeline. Agent detection now walks the pane's full
  process tree, so `claude` / `codex` / `gemini` get picked up even
  when they're spawned underneath a tmux or shell wrapper.
- **Sidebar footer linking to doaipm.com.** A pinned link row at the
  absolute bottom of the left tab bar — `DO AI PM · BY ZHITONG ↗` in
  the platform UI font (SF Pro on macOS) — opens the project's
  marketing site via the system browser. Caption is localized across
  all 9 shipped locales (`sidebar.author_caption`) and rendered as a
  separate, z-pinned element so it doesn't follow the tab scroll.
- **`▾` shell selector in the left tab bar.** Next to the trailing
  `+` row, a discoverable arrow opens the shell picker (login shells,
  registered profiles, AI agents) so new tabs no longer require the
  context menu. Both hit targets sized for comfortable click.
- **`tree '↑ ..' row` for parent navigation.** In tree-sidebar mode
  the first row is now a real "up one directory" entry — click to
  re-anchor the tree at the parent. Previously the only way out was
  to type the parent path manually.

### Changed

- **Chrome height + cluster geometry tightened.** Multiple passes over
  the unified top bar: traffic-light placement reuses `ui_tokens`
  instead of guessing macOS widths, the bar is centered vertically,
  Codicon spacing is even, the duplicate tab-title in sidebar mode is
  dropped, and the overall chrome height comes down ~15% without
  losing finger-target area.
- **Stats / status / tree-sidebar accents derive from the theme's
  palette.** The chrome's teal accent (clickable chips, git ahead/
  behind, process CPU/MEM) now reads from `palette.brights[6]` /
  `palette[14]` so it tracks the active scheme instead of being a
  hard-coded `#6fccb8`. Top-bar background lightens 5% over the
  scheme's bg so the chrome lifts off the pane.
- **`session.create` saved state is per-binary.** Workspace restore
  now keys session JSON on a sha1 of the running binary path, so
  the installed `Unterm.app` and the dev binary at `/tmp/Unterm-dev.app`
  don't trample each other's tabs on simultaneous use.
- **Left vertical tab bar** (`tab_bar_position = "Left"`). Tabs become
  rows in a resizable sidebar (drag the right edge, 200pt–50% window):
  each row shows the tab title over an `agent · directory` subtitle —
  which MCP agent is currently driving that pane (15-minute freshness)
  and the active pane's directory. Click activates, dragging reorders
  live, double-click renames inline (empty resets to auto-title),
  right-click opens the tab context menu, ✕ closes, a trailing `+` row
  spawns, and the wheel scrolls. The top bar stays for window buttons,
  the active title, the menu and quick actions. Toggleable from the
  View / window menus; defaults to the classic top strip.

- **Search button in the tab bar.** A magnifying-glass quick-action button
  next to tree / split / dir-jump / settings opens the scrollback search
  for the active pane — same as `Ctrl+Shift+F` / `Cmd+F`, but
  discoverable. Search was previously reachable only via keybinding or
  the Edit menu.
- **`screen.search` can now jump to its results.** New `goto: true` /
  `goto_match: N` params scroll the user-visible viewport so the match is
  on screen (with a quarter-viewport of context above it) — search-and-
  locate instead of search-and-report. Matches now carry the stable row
  index (same coordinate space as `screen.scrollback_text`) plus the
  match column, so agents can address results even as new output streams
  in. Previously the returned `row` was a bare enumeration index that
  drifted once the scrollback was trimmed, and there was no way to bring
  a match into view. The in-terminal search UI (`Ctrl+Shift+F` /
  `Cmd+F`) already jumped to matches; this brings the MCP surface to
  parity.
- **`unterm-cli screenshot --self`.** Capture only Unterm's own window
  via its CGWindowID — independent of foreground state, never depends
  on what's behind the window. Goes through the existing `capture.window`
  MCP method (defaults pid to the running server) so it works without
  any osascript / activate dance, which lets visual self-tests run
  headlessly. Pairs with the agent-side self-test workflow the global
  CLAUDE.md asks every client project to ship.
- **Workspace restore reopens your tabs, not just the window.**
  Closing Unterm with three tabs no longer comes up with a single
  fresh shell at the default cwd. Tabs beyond the first are spawned
  back into the restored window, each pointing at the cwd they were
  at on shutdown, and any user-set tab titles ride along. Falls back
  to the default cwd if the saved directory has since been deleted
  (no "no such file" bounce). Surfaces per-tab spawn failures via
  log only — one bad tab doesn't abort the rest.

### Changed

- **Unified Warp-style top bar by default.** The split chrome (gray
  native title strip above + dark tab row below) collapses into a
  single panel that adopts the active color scheme — traffic lights
  drop into the tab row, the bar tracks `palette.background` so the
  chrome no longer fights the theme, and height bumps to 2.4× the
  title cell (~60 px @ 144 dpi) to match Warp's chrome rhythm. On the
  right of the bar a six-icon action cluster + `▾` menu lands: command
  palette, tree sidebar, split, dir-jump, search, settings. All icons
  are Codicons rendered through the bundled SymbolsNerdFontMono so
  CoreText/FreeType handles the anti-aliasing — vector-grade crispness
  instead of the previous geometric polylines. Tabs now read
  `[icon] {agent or shell} · {cwd-basename}` (claude / shell / ssh
  glyph, AI agent name preferred over raw process title), and the left
  vertical tab bar's status dot becomes a 16 px circular chip with the
  agent's initial in its accent color. Users who had explicitly
  overridden `window_decorations` or `window_frame.titlebar_*` colors
  keep their overrides — the new defaults only kick in when the field
  is at its hard-coded value.
- **Chrome typography uses the platform system font.** Tab bar, sidebar
  and menu text now renders in SF Pro on macOS (Segoe UI Variable on
  Windows, Noto Sans on Linux) instead of the bundled Roboto, with the
  scale collected into `config::ui_tokens`. macOS text rendering also
  switches from subpixel-LCD to grayscale anti-aliasing — macOS removed
  subpixel AA system-wide in Mojave, so the old default produced visible
  red/blue fringing on Retina panels next to natively rendered text.
- **Search bar UX revamp.** The in-pane search bar (toolbar 🔍 /
  `Ctrl+Shift+F`) is no longer a cryptic English-only one-liner:
  - Localized in all 9 languages, with a dim "type to search…"
    placeholder and the match count + match mode right-aligned so they
    don't jitter while you type.
  - Key hints are shown in the bar itself (`Enter/↑↓ jump · Ctrl+R
    mode · Esc close`) — previously none of the search keys were
    discoverable. Hints degrade gracefully on narrow panes.
  - `Shift+Enter` now jumps in the opposite direction of `Enter`.
  - Interactive search now defaults to **ignore-case** (Ctrl+R still
    cycles exact / regex). Agent-driven `screen.search` is unchanged.
  - Typing latency: the per-keystroke search debounce dropped from
    350 ms to 100 ms, so first highlights appear ~3× sooner.
  - The pattern restored from your last search (or seeded from the
    selection) is replaced wholesale by the first character you type,
    instead of being appended to — backspace/arrows still edit it.
  - The bar now opens instantly: the seeded-pattern re-search is
    deferred off the open path, live pane output re-triggers the scan
    at most twice a second instead of every frame, and the chunked
    scan no longer queues a full window repaint per 1000 rows.
  - Switching matches centers the hit in the viewport (it used to hug
    the screen edge), and the active match is bold + underlined on top
    of its highlight color so it stands apart from the other matches.
  - The search-box cursor blinks, so the typing position is findable
    on the reverse-video bar.
  - **Search opens in one frame, every time.** Two more delays found by
    instrumenting the open path: (1) the copy/search overlay never
    reported its own dirty rows through `get_changed_since`, so the
    renderer's line cache treated the bar, the highlights, and the
    active-match change as "nothing changed" — the search UI literally
    waited for an unrelated repaint; keystrokes now also dirty the bar
    row directly, so typing echoes instantly instead of after the
    search debounce. (2) The localized bar's CJK + ↑ ↓ · glyphs paid
    a few hundred ms of first-time font-fallback resolution exactly on
    first open; those glyphs are now pre-shaped at idle right after the
    window opens. Measured open-to-painted: 33 ms cold (was 230 ms+,
    occasionally seconds).
  - **Overlays paint immediately.** Opening search (or quick select /
    any pane overlay) never requested a repaint, so the bar waited for
    the next incidental one — a cursor blink or pane output — which is
    why it felt slow no matter how fast the search itself got.
  - **Click a match to jump to it.** Left-clicking any highlighted
    match makes it the active one and centers it; previously a click
    silently wiped the match selection. Clicks elsewhere still do
    normal text selection. Inactive matches render dimmed so the
    active one stands apart.

### Fixed

- **`unterm-cli screenshot --self` no longer falls back to a
  full-screen capture right after launch.** Immediately after
  `unterm start`, the NSWindow exists but CGWindowList hasn't yet
  flagged it onScreen, so the lookup returned None and the MCP
  handler silently captured the screen instead — agents doing visual
  self-tests would diff against whatever was behind Unterm. For
  self-targets the lookup now retries 5× with 120 ms gaps (~600 ms
  ceiling). External-pid captures still single-shot so a typo'd pid
  doesn't block.
- **Windows: multi-second freeze at launch (and on every new tab) when the
  proxy toggle is on but the proxy app isn't running.** System-proxy
  auto-detection ran twice on the GUI thread before the first prompt, and
  each pass swept 8 well-known local proxy ports serially — on Windows a
  TCP connect to a closed loopback port only fails after winsock's internal
  retry, so every closed port ate its full 120 ms timeout (~1 s per sweep,
  ~2.5 s total). Detection stages now run concurrently, the port sweep is
  parallel, and results are cached for 5 s and shared by the startup,
  spawn, ▼ menu, and Web Settings paths. Worst-case cold detection is now
  ~150 ms; spawns within the cache window are free.
- **Proxy auto-detection no longer scans ports 8080 / 8888.** These are
  far more often dev servers than proxies, and the scan's only signal is
  a successful TCP connect — a dev server on 8080 would be "detected" as
  a proxy and injected as `HTTP_PROXY` into every spawned shell, cutting
  that shell off from the network. Proxies genuinely listening there can
  still be configured explicitly in `proxy.json` (manual mode).
- **Top stats bar: invisible-render bugs.** Two issues at once kept the
  inline strip blank on first paint: the cell width was computed as
  `pixel_cell = 0` (the strip collapsed to zero-width before text was
  measured), and the strip's z-index sat under the pane so even a sized
  strip was painted over by terminal content. Width now uses the real
  cell metrics; the strip is composed into the chrome row itself
  (zindex 20) so it draws above the pane and behind the click targets.
- **`ps` output parsing in the stats bar handled runs of whitespace
  incorrectly.** `splitn(4, char::is_whitespace)` emits empty fragments
  for runs of spaces, so the RSS column landed in the comm slot and
  the process name showed up as a number. Switched to
  `split_whitespace()`, which collapses runs the way macOS / Linux
  `ps` formats actually want.

## v0.16.0 — 2026-05-18

Two-stage AI-friendly terminal release: locks down the MCP write
surface, adds proposal-style AI integration, and ships fish-style
inline ghost text plus a read-only insights panel.

### MCP security & audit (P0)

- **Every `session.input` / `exec.send` is audited**. The audit log
  records timestamp, method, pane id, content preview (truncated +
  escape-aware), and the calling agent's identity. Cap 1 000 entries
  (configurable via `mcp_audit_log_capacity`).
- **`agent.identify` / `agent.whoami`** — agents self-tag a
  connection so audit entries group by name instead of by socket.
- **First-time-per-agent confirmation banner**. When a new agent
  first writes to the PTY a blocking banner appears above the
  status bar:
  `⚠ <agent> wants to write to pane #N: <preview>` ·
  `[Enter] allow [Esc] block [Alt+A] always allow`.
  Worker thread parks until the user decides or the policy timeout
  (default 30 s) expires (auto-block). Policy configurable via
  `mcp_input_confirmation = Always | FirstTimePerAgent (default) | Never`.
- **Status bar chip `mcp:N`** shows cumulative MCP PTY writes. Click
  copies the recent audit log as JSON to the clipboard.
- New config: `mcp_input_confirmation`, `mcp_confirmation_timeout_ms`,
  `mcp_audit_log_capacity`, `mcp_suggest_queue_capacity`,
  `mcp_suggest_default_ttl_ms`, `mcp_trusted_agents`.

### MCP suggest API + UI (P1)

- **`session.suggest{,_status,_cancel,_list}`** — agents propose
  text that **never reaches the PTY directly**. Lifecycle:
  Pending → Accepted / Dismissed / Expired / Cancelled. Default
  TTL 60 s. Queue capacity 256.
- **Suggest bar UI** — single half-transparent row above the
  status bar showing `✨ <agent>: <text>` plus the keybind hints.
- **Default keybindings**:
  - `Tab` — accept suggestion (passes through to shell completion
    when no suggestion is pending).
  - `Esc` — dismiss suggestion / block pending confirmation
    (passes through to vim, less, etc. when neither is pending).
  - `Alt+Enter` — accept suggestion and append `\n`.
  - `Enter` — allow pending confirmation (passes through when no
    banner is up).
  - `Alt+A` — always-allow the calling agent for this session.
- Acceptance / dismissal is audited under
  `session.suggest.accept` / `session.suggest.dismiss`
  with `agent="user"`.

### Ghost Text (fish-style inline completion)

- Per-pane keystroke observer tracks the current input buffer.
  Inline grey italic continuation rendered to the right of the
  cursor when the buffer prefix-matches a previously-committed
  command.
- **Right Arrow / End** — accept the prediction (writes the
  continuation to the PTY). Returns `Unhandled` when no prediction
  is showing so the keys still move the cursor.
- **Cross-pane history pool** (512 commits) so freshly opened
  panes have something to predict from day one.
- **↑/↓ history navigation, ←/→, Tab, Home** all clear the
  ghost buffer to keep it in sync with what the shell rewrites.
- **OSC 133 prompt detection** — when shell integration is on,
  the overlay only renders inside `Input` semantic zones; TUI
  applications and command output are left alone.
- **`ghost.debug` MCP method** for inspecting per-pane buffer,
  prediction, and cross-pane commit pool from outside the GUI.

### Insights panel

- Read-only dashboard bound to **`Ctrl+Shift+I`** (or
  `KeyAssignment::ShowInsights`). Shows:
  - Shell, cwd, terminal size for the active pane.
  - Most recent 10 commands across all panes.
  - Top-5 most-typed commands (cross-pane frequency).
  - MCP write counters, time since last write, agents seen,
    pending suggestions / confirmations.
  - Last 8 audit log entries.
- Pure local data, no AI, no network round-trip.
- `q` / `Esc` / `Ctrl+C` to dismiss.

### Misc

- Status bar `mcp:N` chip click now copies up to 200 audit entries
  as JSON to the clipboard. The full overlay (Ctrl+Shift+A) is a
  follow-up.
- `agent_first_input` flag added to audit log entries when a new
  agent first hits a PTY-writing method, even when the policy
  doesn't block.
- Lock order documented: `registry()` (per-pane ghost state)
  before `global_commits()` (cross-pane pool). Future contributors
  please honor this — concurrent observe calls would deadlock if
  the order flips.

### Known limitations

- Ghost Text only learns from Enter-committed commands; commands
  recalled via shell history (↑/↓) don't enter the pool, so users
  who lean heavily on history navigation will see fewer
  predictions until they type a command at least once.
- The `Ctrl+Shift+A` audit log overlay is still placeholder — the
  status bar chip copies JSON to clipboard as a stand-in.
- AI Ghost Text (Claude API-driven completion) is intentionally
  not shipped — slated for v0.17.
