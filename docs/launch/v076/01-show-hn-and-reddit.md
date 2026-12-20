# v0.76.0 English Launch Pack (HN / Reddit)

> 原则：HN / Reddit 极度反感「AI 终端全能广告」，极度欢迎**具体到 ANSI 序列、ConPTY 分段机制、毫秒级 Benchmark 和开源实现**的硬核工程帖。不同社区必须错峰发（每个 Sub 至少间隔 24 小时），且按社区语境切入单一痛点。

---

## 1. Hacker News — Show HN（主爆破点：Claude Code 回看跳动 + 38% 提速）

**URL**: `https://unterm.app/blog/agent-runtime-v076` （或直接投 `https://github.com/zhitongblog/unterm`）

**Title（备选 2 个，二选一，推荐 A）**:
- **A（技术向，最高点击率）**：`Show HN: Unterm – A Rust GPU terminal that stops Claude Code scrollback jumps`
- **B（产品向）**：`Show HN: Unterm v0.76 – Local-first Rust terminal and MCP runtime for CLI agents`

**Maker First Comment（发帖后 1 分钟内自己评论第一楼）**:
```text
Hi HN — I'm the author of Unterm (pure-Rust GPU terminal, MIT, macOS/Windows/Linux).

One of the most annoying bugs when running Claude Code (or any Ink-based TUI) all day is trying to scroll up to read earlier output while it's streaming: Ink clears and reprints the whole transcript with `CSI 2 J CSI 3 J CSI H` multiple times per second.

In most terminals (and in our own engine until this week), two things break:
1. `CSI 3 J` clears scrollback and resets `viewport_top` to None — immediately yanking you back to the tail.
2. Even if you preserve the viewport row number, a 2,000-line repaint arrives in chunks (especially over Windows ConPTY). On intermediate frames, scrollback is shorter than your reading position, so the viewport clamps to the temporary bottom and jumps wildly — and a single mouse-wheel tick clamps your stored position permanently to the tail.

How we fixed it in v0.76.0 (`unterm-engine/src/next_core/history.rs`):
- Application-initiated `CSI 3 J` calls `clear_keeping_viewport()` instead of resetting `viewport_top`.
- While a user is scrolled back, old rows are kept in `HistoryBuffer::held` index-aligned with the incoming `scrollback`. Until the chunked repaint catches up to row N, the viewport seamlessly renders `held[N]`. As each row is rewritten, its old buffer is recycled directly into the next row.
- Cleared row buffers are also pooled (capped at 4,096 rows) instead of freeing/reallocating every row on every repaint. On a 3,000-line × 120-col release benchmark, repaint p50 dropped from 7.8 ms to 4.8 ms (~38% faster, and actually faster than appending the same bytes raw at 5.3 ms).

User-initiated clear scrollback still drops everything and releases the pool.

Beyond the engine fix, v0.76.0 also landed:
- Secret-isolated Connectors (`unterm-cli connector-stdio`): give managed agents access to GitHub, Linear, Stripe, Notion, or Jira while keeping credentials in the OS vault — never in prompts or env vars.
- Companion Plugins alongside `unterm-core`, webpage/folder/IMAP/calendar change watchers, a consequence reviewer for high-risk browser actions, and zero-cloud LAN/Tailscale mobile approvals.
- Direct Win32 GDI capture & registry APIs on Windows (we ripped out hidden PowerShell / `reg.exe` calls that triggered antivirus false positives), plus stripping leaked `CLAUDECODE` / `NO_COLOR` launcher env vars when spawning new panes.

Repo: https://github.com/zhitongblog/unterm
Release write-up: https://unterm.app/blog/agent-runtime-v076

Happy to answer any questions about the terminal engine, ConPTY quirks, or the MCP design.
```

---

## 2. Reddit — `r/ClaudeAI`（最精准的 Claude Code 重度用户群）

**Title**:
`I fixed Claude Code yanking my scrollback to the bottom while streaming (plus 38% faster repaints) in our open-source Rust terminal`

**Body**:
```markdown
If you scroll up in Claude Code while it's streaming a long response, you've probably noticed it keeps snapping you back to the bottom or jumping around wildly.

**Why it happens:** Ink repaints transcripts taller than the screen using `CSI 2 J CSI 3 J CSI H` several times a second. Most terminals reset your scrollback viewport on `CSI 3 J`—and even if they keep the row index, long repaints arrive in chunks (especially on Windows ConPTY), so intermediate frames have shorter scrollback and yank your view anyway.

We just shipped **Unterm v0.76.0** (free, MIT, pure-Rust GPU terminal for macOS / Windows / Linux) with a real kernel-level fix:

- **Zero-jump scrollback (`HistoryBuffer::held`):** When you're scrolled back and Claude sends `CSI 3 J`, we hold the replaced rows aligned with the incoming repaint so your screen stays completely still until the new frame catches up.
- **~38% faster repaints:** Reusing cleared row buffers cut our 3,000-line × 120-col repaint p50 from **7.8 ms → 4.8 ms**.
- **No more false nested-session errors:** Core strips inherited `CLAUDECODE` / `NO_COLOR` env markers when spawning new panes.
- **Built for multi-Claude workflows:** Live `working / needs-you / done` tab dots, `Ctrl+Shift+I` cross-pane `Y`/`N` approvals, isolated Git Worktree **Fleet Arena** (run multiple Claude/Codex sessions without `.git/index.lock` collisions), hidden Git checkpoints for 1-click rollback, and LAN/Tailscale mobile approvals with zero cloud.

Install (macOS / Linux):
```bash
curl -fsSL https://unterm.app/install.sh | sh
```
Or Homebrew: `brew install --cask zhitongblog/tap/unterm`
Windows PowerShell: `irm https://unterm.app/install.ps1 | iex`

Repo (MIT, 100% local, zero telemetry): https://github.com/zhitongblog/unterm
Technical write-up: https://unterm.app/blog/agent-runtime-v076

Curious if anyone else hits other Claude Code terminal annoyances—especially on Windows/WSL. Happy to dig into them!
```

---

## 3. Reddit — `r/mcp`（切入点：OS 凭据库隔离的 Connectors + 165 工具终端 MCP）

**Title**:
`Unterm v0.76 (MIT, Rust): A local terminal that is a 165-tool MCP server + new OS-vault Connectors so API keys never enter agent prompts or env vars`

**Body**:
```markdown
We just released **Unterm v0.76.0** (pure-Rust GPU terminal for macOS / Windows / Linux, MIT, 100% local).

Instead of putting a cloud chat box inside the terminal, Unterm turns the terminal itself into an authenticated `127.0.0.1` MCP server (`unterm-cli mcp-stdio`, with `--mcp-trim` saving ~30k tokens/turn) that Claude Code, Codex, Cursor, or any custom MCP client can drive.

What's new for MCP workflows in **v0.76.0**:
1. **Secret-Isolated Connectors (`unterm-cli connector-stdio`):** Wire GitHub, Linear, Stripe, Notion, Jira, or custom MCP servers into managed agents while keeping credentials sealed in the OS credential store—keys never touch agent prompts or process env vars.
2. **Companion Plugins (`plugins.rs`):** Run local plugin processes alongside `unterm-core` with manifest-declared settings, stable port reuse across restarts, and risk-annotated tools automatically governed by the terminal's risk policy.
3. **Human Handover & Consequence Reviewer:** `agent_session.handover` pauses cleanly for CAPTCHAs/2FA, and high-consequence actions (send/publish/pay/delete) go through single-use authorization review—approvable from the desktop or your phone over LAN/Tailscale.

Repo: https://github.com/zhitongblog/unterm
v0.76.0 notes: https://unterm.app/blog/agent-runtime-v076
```

---

## 4. Reddit — `r/rust`（切入点：纯 Rust `next-core` + 零 PowerShell Win32 GDI + 行缓冲复用）

**Title**:
`Unterm v0.76.0 (pure-Rust wgpu terminal): 38% faster TUI repaints via scrollback row-buffer pooling, and replacing PowerShell with Win32 GDI to fix Windows AV false positives`

**Body**:
```markdown
Sharing two fun Rust systems-engineering improvements we just shipped in **Unterm v0.76.0** (our pure-Rust GPU terminal built on our own `next-core` engine + `wgpu`, MIT):

1. **Row-buffer pooling + held scrollback for streaming Ink TUIs (`unterm-engine/src/next_core/history.rs`)**
   - Apps like Claude Code clear and reprint thousands of lines with `CSI 2 J CSI 3 J CSI H` multiple times per second. Freeing every `Vec<ScreenCell>` on clear and reallocating on reprint was ~1/3 of repaint cost.
   - Moving cleared rows into a bounded spare pool (`SPARE_ROWS = 4096`) and holding replaced rows in `VecDeque` while a reader is scrolled back cut 3,000-line × 120-col release repaint p50 from **7.8 ms → 4.8 ms** (~38% faster) and completely eliminated mid-repaint scrollback jitter over chunked ConPTY reads.

2. **Eliminating Windows Defender false positives by deleting hidden PowerShell (`unterm-mcp/src/win_capture.rs`)**
   - Previously, window/screen capture spawned hidden `-EncodedCommand` PowerShell with `Add-Type` P/Invoking `user32`, and locale detection spawned hidden `reg.exe`. Antivirus heuristics hated it.
   - Rewrote capture directly in Rust via `winapi` GDI (`BitBlt` / `PrintWindow` + `PW_RENDERFULLCONTENT` + `SetThreadDpiAwarenessContext`) and switched locale probing to direct Win32 registry APIs. Cleaner, faster, zero console flicker, zero AV heuristics.

Repo: https://github.com/zhitongblog/unterm
Release post: https://unterm.app/blog/agent-runtime-v076
```
