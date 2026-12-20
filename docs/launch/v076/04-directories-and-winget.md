# v0.76.0 目录、包管理器与 Newsletter 高复利分发清单

> 原则：这些渠道一次提交，长期持续导流 + 被 Google / Perplexity / ChatGPT / Claude 搜索引擎反复抓取引用。

---

## 1. Windows 官方 `winget` 首次提包（立即可执行！）

`ci/publish-packages.sh v0.76.0` 已验证并渲染好全部 4 个 YAML 清单（含 x64/arm64 SHA256、ProductCode、en-US 与 zh-CN 本地化）：

```bash
# 确认 komac 已配置 GitHub token（已有 SoloMD 多次合入记录）
komac submit '/var/folders/p5/hd7t7q6928d85m73yn4119mw0000gn/T/unterm-publish-0.76.0.fwSx7a/rendered/winget/manifests/z/zhitongblog/Unterm/0.76.0'
# 若临时目录已清理，重新生成：
# bash ci/publish-packages.sh v0.76.0 --dry-run
```

合并后，之后每次发版 `bash ci/publish-packages.sh vX.Y.Z` 会全自动执行 `komac update` 跟进新版。

---

## 2. GitHub Awesome Lists（可全部通过 `gh` / PR 提交）

| 仓库 | 目标分类 | 建议条目文案 |
|---|---|---|
| **punkpeye/awesome-mcp-servers** (~60k★)<br>*(原 PR #7166 已关闭/冲突，需基于最新 `main` 重提)* | `Command Line` | `- [zhitongblog/unterm](https://github.com/zhitongblog/unterm) 🦀 🏠 🍎 🪟 🐧 - Pure-Rust GPU terminal & local-first agent runtime exposing 165 MCP methods: multi-agent Git worktree fleets, secret-isolated connectors (GitHub/Linear/Stripe/Notion/Jira), hidden Git checkpoints, and LAN/Tailscale mobile approvals.` |
| **wong2/awesome-mcp-servers** | `Developer Tools` / `CLI` | 同上（去掉 emoji 徽章，按该仓库风格） |
| **hesreallyhim/awesome-claude-code** | `Terminals` / `Tooling` | `- [Unterm](https://github.com/zhitongblog/unterm) — Pure-Rust GPU terminal (macOS/Windows/Linux, MIT) purpose-built for Claude Code: zero-jump scrollback on Ink CSI 3 J repaints (+38% faster), Kitty keyboard (`Shift+Enter`), multi-Claude Git worktree fleets, official hooks & 165-tool local MCP server.` |
| **SecretiveShell/Awesome-llms-txt** *(已有 `tobefree.app` 合并记录)* | `Developer Tools` | `- [Unterm](https://unterm.app) ([llms.txt](https://unterm.app/llms.txt), [llms-full.txt](https://unterm.app/llms-full.txt)) - Pure-Rust GPU terminal & local-first MCP runtime for AI coding agents.` |
| **thedaviddias/llms-txt-hub** | `Developer Tools` | 同上 |
| **rust-unofficial/awesome-rust** | `Applications → Terminal emulators` | `- [unterm](https://github.com/zhitongblog/unterm) — Cross-platform GPU terminal (`wgpu`) and local-first MCP runtime for AI coding agents.` |
| **k4m4/terminals-are-sexy** | `Terminal Emulators` | `- [Unterm](https://unterm.app) - Pure-Rust cross-platform GPU terminal built for AI coding CLIs (Claude Code, Codex, Gemini CLI) with a local 165-method MCP server.` |

---

## 3. MCP 市场网页表单提交（人工 5 分钟填完）

1. **mcp.so** (`https://mcp.so/submit`)
   - Name: `Unterm`
   - Repo: `https://github.com/zhitongblog/unterm`
   - Description: `Pure-Rust GPU desktop terminal & local-first agent runtime exposing 165 MCP tools (session/screen/exec/fleet/review/capture) + OS-vault secret-isolated connectors.`
2. **Smithery.ai** (`https://smithery.ai`) — 登录 Claim `zhitongblog/unterm`
3. **This Week in Rust** (`https://github.com/rust-lang/this-week-in-rust`)
   - 提 PR 把英文技术博客 `https://unterm.app/blog/agent-runtime-v076`（重点标 `38% faster TUI repaints via row-buffer pooling + Win32 GDI capture`）加入当周 `Updates from Rust Community -> Observations/Thoughts`！
4. **Console.dev** (`https://console.dev/submit`) & **TLDR Dev** (`https://tldr.tech/submit`)
   - 提交 `https://github.com/zhitongblog/unterm`（一句话：`Pure-Rust GPU terminal that stops Claude Code scrollback jumps (+38% faster repaints) and exposes 165 local MCP tools + OS-vault secret-isolated connectors.`）
5. **Product Hunt**
   - 建议等 **15 秒 Before/After 视频** + **4 张 v0.76.0 高清图** 备齐后，挑周二/周三太平洋时间 `00:01 PT`（北京时间 `16:01`）上线，配合 X + 朋友圈 + 开发者群集中冲榜。
