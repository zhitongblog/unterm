# v0.76.0 X Thread + 15 秒对比录屏脚本 + 中文社媒短帖

---

## 一、15 秒「杀手级 Before/After 录屏」拍摄脚本（所有渠道通用素材）

> 这一条 15 秒录屏比 3000 字介绍管用 10 倍，录完直接转成 `assets/demo/claude-scrollback-v076.gif` 和 MP4，用于 README 首屏、X 顶置、HN/Reddit 配图、知乎/即刻/小红书/B 站 Shorts。

### 拍摄步骤（左右分屏，屏幕录制 1920×1080 60fps，最终裁成 16:9 或 16:10）
1. **左半屏**：打开系统自带 Terminal.app（或 iTerm2 / Windows Terminal）。
2. **右半屏**：打开 **Unterm v0.76.0**（Liquid Obsidian 主题）。
3. **准备模拟 Claude Code 流式重绘脚本**（或直接开真实 Claude Code 跑长输出）：
   ```bash
   python3 -c '
   import sys, time
   for frame in range(40):
       sys.stdout.write("\x1b[2J\x1b[3J\x1b[H")
       for i in range(1, 260):
           sys.stdout.write(f"[line {i:03d}] Claude Code streaming frame #{frame:02d} — analyzing diff chunk {i*7}\n")
       sys.stdout.flush()
       time.sleep(0.35)
   '
   ```
4. **镜头节奏（共 15 秒）**：
   - `0–3s`：两边同时开始流式输出。
   - `3–8s`：鼠标在**左半屏**往上滚看第 100 行 → 瞬间被疯狂拉回底部 / 画面乱跳（字幕打红字：`Other terminals: yanked back to bottom on every CSI 3 J`）。
   - `8–13s`：鼠标在**右半屏 Unterm** 往上滚看第 100 行 → 丝滑停在第 100 行纹丝不动，同时底部状态栏显示实时运行（字幕打绿字：`Unterm v0.76: zero scrollback jump · 38% faster repaints`）。
   - `13–15s`：定格大字收尾：`Unterm v0.76 · Pure-Rust GPU Terminal · MIT · $0 · unterm.app`。

---

## 二、X (Twitter) 英文 6 连推（带上面 15s 视频发第 1 条）

**Tweet 1 (Hook + 15s Video)**:
```text
Tired of Claude Code yanking your scrollback back to the bottom every time you try to read earlier output?

We fixed it at the terminal kernel level in Unterm v0.76 (pure-Rust GPU terminal, MIT, $0) — and cut 3,000-line repaint time by 38% (7.8ms → 4.8ms).

Here's why it happens & what else just shipped 🧵👇
```

**Tweet 2 (The Root Cause)**:
```text
2/ Ink TUIs like Claude Code repaint long transcripts with `CSI 2 J CSI 3 J CSI H` multiple times per second.

Most terminals drop your scrollback viewport on `CSI 3 J`. Even if they keep the row index, chunked repaints temporarily shorten history and bounce your screen around.

Unterm now holds replaced rows in `HistoryBuffer::held` until the repaint catches up — zero jump, plus a 4,096-row recycled buffer pool.
```

**Tweet 3 (Secret-Isolated Connectors + Plugins)**:
```text
3/ v0.76 also turns Unterm into a full local-first agent runtime:

🔐 Connectors (`unterm-cli connector-stdio`): give agents access to GitHub, Linear, Stripe, Notion & Jira while keeping every API key sealed in your OS vault — never in prompts or env vars.
🧩 Companion Plugins with risk-annotated MCP tools.
```

**Tweet 4 (Watchers, Reviewer & Zero-Cloud Mobile)**:
```text
4/ Stepping away from your desk?

⏱️ Watchers trigger agents when a webpage, folder, IMAP mailbox, or calendar changes
🛡️ Browser Consequence Reviewer gates sends/publishes/payments/deletes
📱 Phone Cockpit over LAN or Tailscale — view, approve, and take over with ZERO cloud relay
```

**Tweet 5 (Windows Craft)**:
```text
5/ Windows users: we ripped out hidden PowerShell screenshots and `reg.exe` locale probes and rewrote them in direct Win32 GDI + registry APIs.

Result: faster capture, zero cmd popups, zero antivirus false positives.

Core also strips leaked `CLAUDECODE` / `NO_COLOR` env vars so nested sessions never break.
```

**Tweet 6 (CTA)**:
```text
6/ Unterm v0.76.0 is 100% local, MIT open-source, signed & notarized on macOS/Windows/Linux, and $0 forever.

Try it in 10 seconds:
`curl -fsSL https://unterm.app/install.sh | sh`
`brew install --cask zhitongblog/tap/unterm`

GitHub: https://github.com/zhitongblog/unterm
Deep dive: https://unterm.app/blog/agent-runtime-v076
```

---

## 三、即刻 / 小红书 / 朋友圈短帖（中文高转化版，配 15s 视频或 4 张截图）

```text
用 Claude Code 时最抓狂的事之一：输出很长想往上翻看前面代码，结果它每吐几个字就把你强制拉回底部、画面疯狂跳动 😵‍💫

今天开源发布 Unterm v0.76.0（纯 Rust GPU 终端，MIT 永久免费，macOS / Windows / Linux 全平台），从内核彻底根治了这个问题：

✅ 分段 CSI 3 J 重绘期间锁住回看行，往上翻纹丝不动，且复用行缓冲让 3000 行重绘提速 38%（7.8ms → 4.8ms）
✅ 连接器（GitHub / Linear / Stripe / Notion / Jira）：密钥留在系统凭据库，绝不进 Agent 提示词
✅ 多 Agent 隔离 Worktree 并发竞速（Fleet Arena）+ 局域网/Tailscale 零云端手机端审批
✅ Windows 删掉隐藏 PowerShell 改写原生 Win32 GDI，零黑窗、零杀毒误报

10 秒安装（国内高速镜像免登录）：
macOS / Linux：curl -fsSL https://unterm.app/install.sh | sh -s -- --cn
Windows：$env:UNTERM_MIRROR='atomgit'; irm https://unterm.app/install.ps1 | iex

GitHub：https://github.com/zhitongblog/unterm
官网：https://unterm.app
```
