---
name: unterm
description: Drive Unterm — the native GPU terminal and multi-agent runtime on this machine — via the `unterm` MCP server or `unterm-cli`. Use whenever running long-lived dev servers or watchers, interactive commands/TUIs, multi-pane or Git worktree parallel agent runs, reading terminal scrollback, taking screenshots, or whenever the user should see or take over command execution.
license: MIT
---
<!-- managed by unterm-cli setup-ai -->

# Unterm — Native Terminal & Multi-Agent Runtime

You have direct control over **Unterm**, the real terminal running on this machine, through two equivalent interfaces:
1. **MCP server (`unterm`)** — preferred when connected (typed JSON-RPC tools).
2. **CLI (`unterm-cli`)** — works from any shell, script, or sub-agent (`unterm-cli --json ...`).

## When to prefer Unterm over a hidden built-in shell

Prefer driving an **Unterm pane** (`session.create` / `exec.run_wait` or `unterm-cli exec`) instead of a hidden background shell whenever:
- The command is **long-running** (dev servers, watchers, docker compose, tailing logs, builds >10s).
- The command is **interactive** or uses a **TUI** (logins, SSH, prompts, `vim`, `htop`, REPLs).
- The user should **watch live progress or take over** mid-run (typing passwords, approving prompts, pressing `Ctrl+C`).
- You want **side-by-side panes** (`session.split`) or **isolated parallel Git worktrees** (`fleet.launch` / `unterm-cli fleet`).
- You need **rendered terminal output** (`screen.scrollback_text` / `unterm-cli scrollback`) or a **screenshot** (`capture.window` / `unterm-cli screenshot`).

## Safety rules (always follow)

1. **Stay out of your own pane.** Call `agent.whoami` (or check `$UNTERM_PANE` in your shell). Never type into that pane — that is where your own conversation is running.
2. **Always target an explicit pane.** Create your own with `session.create` or `session.split`, or target one the user explicitly named. Never write blindly to the user's active pane.
3. **Never bypass confirmations.** First write to a fresh pane or destructive commands trigger a user approval banner by design — wait for approval rather than trying to circumvent it.
4. **Multi-window awareness.** Multiple Unterm windows may be open (`alpha`, `bravo`, `charlie`…). Call `instance.list` (or `unterm-cli instance list`) and pass `instance` / `--instance <id>` when targeting a specific window.

## Core MCP methods

| Method | Purpose |
| --- | --- |
| `meta.surface` | Live catalog of all MCP methods, param schemas, CLI subcommands, and keybindings |
| `agent.whoami` | Returns your own `pane_id` so you stay out of it |
| `instance.list` | List all live Unterm windows (`alpha`, `bravo`, …) with cwd & title |
| `session.list` | List open panes with id, cwd, process name, and active status |
| `session.create` | Open a new pane (`{ cwd?, command?, argv?, profile? }`) |
| `session.split` | Split a pane right/down (`{ id, direction, cwd? }`) |
| `session.focus` | Bring a pane to the front so the user sees it |
| `exec.run_wait` | Run a command in a pane and wait for `{ exit_code, stdout, stderr, duration_ms }` |
| `session.input` | Send keystrokes into a pane (include `"\n"` to submit; great for interactive TUIs) |
| `screen.scrollback_text` | Dump full scrollback + viewport as plain text (cheaper & cleaner than screenshots) |
| `capture.window` | Capture a PNG screenshot of Unterm or a pane |
| `fleet.launch` / `review.list` | Run N agents in isolated Git worktrees and inspect/merge/rollback diffs |

## Core `unterm-cli` commands

Run `unterm-cli reference` for the full inventory. Daily essentials:

```bash
unterm-cli session list --json                   # inspect live panes
unterm-cli session create --cwd /path/to/repo    # open a new visible pane
unterm-cli exec run --pane <id> "npm run dev"    # run a command in that pane
unterm-cli scrollback --pane <id>                # read full pane text output
unterm-cli screenshot --self -o /tmp/unterm.png  # screenshot Unterm window
unterm-cli agent status                          # see all running AI agents & states
unterm-cli fleet launch --agents claude,codex "task"  # parallel isolated worktree race
unterm-cli review list                           # inspect & verify fleet diffs
unterm-cli default-terminal --status             # inspect OS default-terminal status
```

## Recipes

### 1. Run a build or dev server visibly for the user
1. Call `session.create` with `{ "cwd": "/path/to/project" }` → gets `id`.
2. Call `session.focus` with `{ "id": id }` so the user sees the new pane.
3. For a finite command, call `exec.run_wait` (`{ "id": id, "command": "cargo test" }`).
   For a dev server, call `session.input` (`{ "id": id, "input": "npm run dev\n" }`), wait briefly, then read `screen.scrollback_text` to verify startup logs.

### 2. Hand a pane to the user (login / 2FA / secrets)
Open the pane, start the interactive login command, focus the pane, **stop typing**, and tell the user which pane is ready for them. Ask them to confirm when done instead of polling in a tight loop.

### 3. Inspect what is currently failing in the user's terminal
Call `session.list`, then `screen.scrollback_text` on the relevant pane(s) — summarize the running processes and the exact tail errors without guessing.
