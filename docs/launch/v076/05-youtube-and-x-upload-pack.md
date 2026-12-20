# YouTube & X 视频发布包（Unterm v0.76.0）

生成的成品视频位置（本机已直接导出，H.264 `yuv420p` + AAC，YouTube 与 X 原生秒过审）：
- **横屏 1080p（16:9，25s）** → 用于 **X 视频推文** & **YouTube 标准视频**：`dist/promo/unterm-v076-x-youtube-16x9.mp4`
- **竖屏 1080×1920（9:16，25s）** → 用于 **YouTube Shorts** & **X 移动端 / B 站 / 小红书**：`dist/promo/unterm-v076-youtube-shorts-9x16.mp4`
- **分屏对比动图（960×540 GIF）** → 用于 **README / HN / V2EX / 知乎 / Reddit**：`dist/promo/claude-scrollback-v076.gif`

---

## 一、YouTube 标准视频（上传 `unterm-v076-x-youtube-16x9.mp4`）

**Title（100 字内高点击标题）**:
```text
I Fixed Claude Code Yanking My Scrollback to the Bottom (+38% Faster Repaints) | Unterm v0.76
```

**Description（含时间戳章节 + 安装命令 + SEO 关键词）**:
```text
Tired of Claude Code yanking your scrollback back to the bottom every time you try to read earlier output while it streams?

In Unterm v0.76.0 (pure-Rust GPU terminal, MIT open source, $0 forever), we fixed Ink's CSI 3 J scrollback reset at the terminal kernel level — holding replaced rows across chunked ConPTY repaints so reading back never jumps, and recycling cleared row buffers to speed up 3,000-line repaints by 38% (7.8 ms → 4.8 ms p50).

⬇️ Install Unterm v0.76.0 (macOS · Windows · Linux):
• macOS / Linux: curl -fsSL https://unterm.app/install.sh | sh
• Homebrew: brew install --cask zhitongblog/tap/unterm
• Windows PowerShell: irm https://unterm.app/install.ps1 | iex
• GitHub (MIT): https://github.com/zhitongblog/unterm
• Website: https://unterm.app
• v0.76.0 Technical Deep Dive: https://unterm.app/blog/agent-runtime-v076

⏱️ Chapters:
00:00 Why Claude Code yanks your scrollback
00:03 Live Split-Screen Comparison (Other Terminals vs Unterm v0.76)
00:13 Multi-Agent Git Worktree Fleet Arena & Cross-Pane Inbox
00:17 Connectors (OS-Vault Secrets), Plugins, Watchers & Zero-Cloud Mobile
00:21 Install in 10 Seconds (MIT, $0, 100% Local)

#claudecode #rust #terminal #aiagents #mcp #codex #devtools #opensource
```

**Tags（直接粘贴到 YouTube Studio Tags 框）**:
```text
claude code, claude code terminal, claude code scrollback bug, rust terminal, gpu terminal, unterm, mcp server, ai coding cli, codex cli, git worktree, developer tools, open source terminal, windows terminal alternative, iterm2 alternative, warp alternative
```

---

## 二、YouTube Shorts（上传 `unterm-v076-youtube-shorts-9x16.mp4`）

**Title**:
```text
Stop Claude Code from yanking your scrollback to the bottom ⚡ #claudecode #rust #shorts
```

**Description**:
```text
Fixed Claude Code's CSI 3 J scrollback jump at the terminal kernel level (+38% faster repaints: 7.8ms → 4.8ms) in Unterm v0.76 — pure-Rust GPU terminal, 100% local, MIT, $0.

Install:
curl -fsSL https://unterm.app/install.sh | sh
brew install --cask zhitongblog/tap/unterm

GitHub: https://github.com/zhitongblog/unterm
Site: https://unterm.app

#claudecode #codex #aiagents #rust #terminal #mcp #programming #shorts
```

---

## 三、X (Twitter) 视频主推 + 跟评（上传 `unterm-v076-x-youtube-16x9.mp4`）

> 技巧：X 算法会降权主推文里的外链！**主推只放视频 + 钩子文案（不放 URL）**，**第 2 条自评回复再放 GitHub + 安装命令 + 链接**，曝光量通常高 3–5 倍。

**主推（附视频 `unterm-v076-x-youtube-16x9.mp4`，不放外链）**:
```text
Stop Claude Code from yanking your scrollback back to the bottom on every token.

In Unterm v0.76 (pure-Rust GPU terminal, MIT, $0), we hold replaced scrollback rows across chunked CSI 3 J repaints — zero jump, plus 38% faster repaints (7.8ms → 4.8ms).

Also ships OS-vault Connectors, Plugins, Watchers & zero-cloud Tailscale mobile approvals.

Links + 1-line install below 👇
```

**第 2 条回复（放链接 + 一行安装命令）**:
```text
Try Unterm v0.76.0 (macOS signed+notarized, Windows x64/ARM64, Linux .deb/AppImage — 100% local, zero telemetry, MIT):

curl -fsSL https://unterm.app/install.sh | sh
brew install --cask zhitongblog/tap/unterm

GitHub: https://github.com/zhitongblog/unterm
Technical deep dive: https://unterm.app/blog/agent-runtime-v076
```
