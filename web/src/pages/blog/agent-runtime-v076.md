---
layout: ../../layouts/Doc.astro
title: "Unterm v0.76.0: Plugins, Secret-Isolated Connectors, Watchers, Consequence Reviewer & 38% Faster Claude Repaints"
subtitle: "Unterm evolves from a terminal AI agents can drive into a complete local-first agent runtime—while making Claude Code scrollback rock-steady and eliminating Windows antivirus false positives."
kicker: Blog / Release v0.76.0
date: 2026-12-20
---

`v0.76.0` is our largest capability release since `next-core` launched. It brings together six major agent-runtime building blocks alongside deep terminal-engine and Windows-craft fixes—all local-first, MIT-licensed, and zero-cloud.

## 1. Plugins Runtime & Connectors with Agent-Isolated Secrets

- **Companion Plugins beside Core (`#77`)**: Run local plugin programs managed by `unterm-core`, with manifest-declared control pages, i18n-aware settings & role bindings, stable port reuse on restart, and risk-annotated MCP tools automatically exposed to managed agents.
- **Connectors (`#78`)**: Connect online services (**GitHub, Linear, Stripe, Notion, Jira**, plus custom MCP servers) to managed agents via `unterm-cli connector-stdio`. Credentials stay sealed in the OS credential store and **never enter agent prompts or environment variables**.

## 2. Built-in API Agent, Qwen Code & Kimi Code CLI

- **Built-in OpenAI / Anthropic-Compatible API Agent (`#79`)**: Run governed tasks directly against OpenAI- or Anthropic-compatible endpoints (including domestic coding-plan presets) without installing an external CLI.
- **Managed Qwen Code & Kimi Code CLI + Model Discovery**: First-class managed support alongside Claude Code, Codex CLI, Antigravity (`agy`), and Gemini CLI, backed by a new `/api/agents/models` endpoint.

## 3. Event-Driven Watchers, Flexible Schedules & Long-Lived Helpers

- **Run on Change (`#80`)**: Watch webpages, folders, IMAP mailboxes, or calendars and automatically trigger tasks only when something actually changes.
- **Flexible Schedules & Helpers**: Added weekday, interval, and one-shot schedules, long-lived helper delegation (`agent_session.delegate` / `agent_session.handover`), and scoped per-agent tool filtering.

## 4. Browser Consequence Reviewer & Zero-Cloud Mobile Cockpit

- **Consequence Reviewer & Learned Tell Rules (`#81`)**: High-consequence browser actions—sending, publishing, paying, or deleting—are checked against user authorization with single-use submission approval, and Unterm learns notification preferences from your replies.
- **Mobile Remote Cockpit (`#82`)**: View live conversations, approve actions, take over handovers, and dispatch new tasks from your phone over **LAN or Tailscale** with zero cloud relay.

## 5. Stable Scrollback & 38% Faster Claude Code / Ink Repaints

Streaming Ink TUIs like Claude Code clear and reprint their entire transcript (`CSI 2 J CSI 3 J CSI H`) multiple times per second. Previously, every `CSI 3 J` reset the viewport to the bottom—and even keeping the line number still caused jumping whenever ConPTY delivered a long repaint in chunks.

In `v0.76.0` (`#86`):
- Application-initiated `CSI 3 J` now holds replaced rows in `HistoryBuffer::held` while a reader is scrolled back, serving the old rows seamlessly until the chunked repaint catches up—**zero scrollback jump, zero snap-to-bottom**.
- Cleared scrollback row buffers are recycled into a bounded spare pool (up to 4,096 rows), cutting 3,000-line × 120-col release repaint p50 from **7.8 ms down to 4.8 ms (~38% faster)**.
- Ghost predictions now yield when PSReadLine / fish / zsh-autosuggestions already draw in those cells and wait for shell echo before rendering, eliminating double-text artifacts.

## 6. Clean Launch Env & AV-Clean Windows Binaries

- **No More Nested `CLAUDECODE` / `NO_COLOR` Leakage (`#76` / `#84`)**: Core now strips launcher-inherited session markers before spawning new panes so terminal colors work and `claude` inside a pane is never mistakenly blocked as a nested session.
- **Zero Antivirus False Positives on Windows (`#74` / `#83`)**: Replaced hidden `-EncodedCommand` PowerShell screenshots with direct Win32 GDI capture (`BitBlt` / `PrintWindow`), replaced hidden `reg.exe` locale probes with direct Win32 registry APIs, and disabled background self-updates when embedded inside another product.

---

## Get v0.76.0

```bash
# macOS / Linux
curl -fsSL https://unterm.app/install.sh | sh

# Windows (PowerShell)
irm https://unterm.app/install.ps1 | iex

# Already on v0.71.17+
unterm-cli update
```

- Downloads: [GitHub Releases](https://github.com/zhitongblog/unterm/releases/tag/v0.76.0) · [AtomGit China Mirror](https://atomgit.com/zhitongblog/unterm/releases/tag/v0.76.0)
- Full details: [Changelog](/changelog) · [For Claude Code](/for/claude-code)
