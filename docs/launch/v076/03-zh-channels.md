# v0.76.0 中文高转化渠道投稿包（阮一峰周刊 / V2EX / 知乎 / 掘金）

---

## 1. 阮一峰《科技爱好者周刊》投稿（`ruanyf/weekly` Issues）

> 投稿地址：https://github.com/ruanyf/weekly/issues/new （选「自荐开源项目」或直接发 Issue）
> 经验：阮一峰周刊最喜欢**简洁、克制、有明确差异化、带 1 张清晰截图、开源协议明确**的项目，**切忌堆营销词**。

**Title**:
`Unterm：用纯 Rust 编写、专为 Claude Code / Codex 等 AI CLI 打造的开源 GPU 终端`

**Body**:
```markdown
- **项目名称**：Unterm
- **项目地址**：https://github.com/zhitongblog/unterm
- **官网**：https://unterm.app
- **开源协议**：MIT（完全本地运行，无账号、无云端中转、无遥测，macOS / Windows / Linux 全平台提供签名安装包与国内镜像）

### 简介

传统终端都是为人工逐行敲命令设计的，全天候运行 Claude Code、Codex CLI、Gemini CLI、Qwen Code 等 AI 编程工具时，常遇到流式输出向上翻看被拉回底部、多开 Agent 互相覆盖 Git 工作区、找不到哪个 Tab 卡在审批、Windows 闪黑窗等痛点。

Unterm 基于自研纯 Rust GPU 终端内核（`next-core` + `wgpu`），把终端本身做成一个本地 MCP Server（165 个接口，仅监听 `127.0.0.1`）和多智能体指挥台：

1. **解决 Claude Code 等 Ink TUI 回看跳动并提速 38%**：在分段 `CSI 3 J` 重绘期间暂存被替换的回滚行并复用行缓冲（3000 行重绘从 7.8ms 降至 4.8ms），向上翻看历史不再被拉回底部。
2. **多 Agent 并发与隔离 Worktree**：侧边栏实时显示每个窗格的运行/等待审批/完成状态，支持跨窗格一键审批、隔离 Git Worktree 多 Agent 并行解题与隐藏检查点一键回滚。
3. **密钥隔离连接器 & 零云端手机端**：经 `connector-stdio` 把 GitHub / Linear / Notion / Jira 等服务交给受管智能体，密钥留在系统凭据库而不进入提示词；支持通过局域网或 Tailscale 用手机扫码查看进度和审批操作。

（附 1 张 `hero-macos.webp` 截图或 15s 对比动图）
```

---

## 2. V2EX `/go/create`（分享创造）首发帖

**Title**:
`用纯 Rust 写了款专治 Claude Code / Codex 痛点的开源 GPU 终端 Unterm（v0.76 发布：根治回看拉回底部、提速 38%、密钥隔离连接器、局域网手机审批）`

**Body**:
```markdown
做 Unterm 已经有几个月了，今天刚发了 `v0.76.0`（MIT 开源，macOS / Windows / Linux 全平台，完全本地无云端），来 V 站跟大家汇报一下这次硬核更新。

### 为什么要自己造一个纯 Rust 终端？

以前用系统终端 / iTerm2 / Windows Terminal 同时跑三四个 Claude Code / Codex，天天被几件事折磨：
1. **向上翻看历史总被拉回底部**：Claude Code（Ink TUI）流式输出时每秒发好几次 `CSI 2 J CSI 3 J CSI H` 整屏重绘，清回滚会把 viewport 重置；而且在 Windows ConPTY 下长输出是分段到达的，中间帧历史比阅读位置短，画面狂跳，稍微动下滚轮位置直接掉回最底。
2. **多开 Agent 互相打架 + 找不到谁卡在审批**：开 5 个 Tab 切来切去，经常一个 Claude 卡在 `[y/n]` 等了 10 分钟才发现。
3. **Windows 各种诡异问题**：15.6ms 时钟导致打字发粘、子进程闪 cmd 黑窗、为了截屏/读语言调隐藏 PowerShell 结果被杀毒软件误报。

### v0.76.0 具体怎么解的

- **回看稳态 + 重绘提速 38%**：在自研内核 `next-core` 里加了 `HistoryBuffer::held`，回看中遇到应用发起的 `CSI 3 J` 时用旧行无缝顶住还没重写到的行，等分段重绘追上再释放；同时把清掉的行缓冲进 4096 行备用池复用，实测 3000 行 × 120 列重绘 p50 从 **7.8ms 降到 4.8ms**。
- **Agent 座舱 & Fleet Arena**：侧边栏直接显示每个窗格状态，支持独立 Git Worktree 一键拉起多个 Agent 并发解题、`Ctrl+Shift+I` 跨窗格 `Y`/`N` 审批、零污染隐藏 Git 检查点（`refs/unterm/checkpoints/*`）一键回滚。
- **密钥不进 Agent 的 Connectors & 插件系统**：通过 `unterm-cli connector-stdio` 把 GitHub、Linear、Stripe、Notion、Jira 接给智能体，API Key 留在系统凭据库，绝不进提示词或环境变量。
- **零云端手机审批**：局域网或 Tailscale 直连手机看对话、点审批、接手 Handover。
- **Windows 原生 Win32 GDI 零误报**：把隐藏 PowerShell 截图和 `reg.exe` 全部重写为原生 Win32 GDI + 注册表 API，彻底消灭杀毒误报；同时 Core 自动过滤启动方带入的 `NO_COLOR` / `CLAUDECODE` 环境变量。

### 10 秒体验（全平台签名包 + 国内高速直链）

macOS / Linux（国内镜像）：
```bash
curl -fsSL https://unterm.app/install.sh | sh -s -- --cn
```
macOS Homebrew：`brew install --cask zhitongblog/tap/unterm`
Windows PowerShell（国内镜像）：
```powershell
$env:UNTERM_MIRROR='atomgit'; irm https://unterm.app/install.ps1 | iex
```

GitHub：https://github.com/zhitongblog/unterm
官网：https://unterm.app
v0.76 完整技术说明：https://unterm.app/blog/agent-runtime-v076-zh

欢迎拍砖、提 Issue，觉得有用的话顺手点个 Star 支持一下独立开源维护者 🙏
```

---

## 3. 知乎 / 掘金硬核技术复盘文章（长尾 SEO + 专业口碑）

**标题**:
`为什么 Claude Code 流式输出时往上翻总被拉回底部？我在 Rust 终端内核里定位并提速 38% 的完整实录`

**大纲与核心正文（可直接发布，配 15s 动图 + benchmark 表格）**:
```markdown
如果你重度使用 Claude Code（或者其他基于 Ink 的全屏 CLI Agent），大概率踩过一个非常折磨人的体验问题：

当对话变长、Claude 正在流式输出时，你用滚轮或 `Shift+PageUp` 往上翻看几十行之前的代码，**画面不仅疯狂跳动，还会被强行拉回最底部**，根本停不住。

最近我们在自研纯 Rust GPU 终端 **Unterm (`v0.76.0`)** 里彻底排查并根治了这个问题，还顺手把 3000 行整屏重绘的耗时优化了 **38%**。这里把根因、两个隐藏陷阱和最终解法完整记录下来，供所有做终端模拟器或 TUI 的同学参考。

## 根因一：Ink 的整屏重绘序列 `CSI 2 J CSI 3 J CSI H`

当 Ink 渲染的帧高度超过终端可视区域时，它无法只做局部 diff，而是会在流式输出期间每秒多次发送：
`CSI 2 J`（清屏幕）+ `CSI 3 J`（清回滚历史）+ `CSI H`（光标归位），随后把整段对话重新打印一遍。

绝大多数终端模拟器在收到 `CSI 3 J` 时，都会调用类似 `HistoryBuffer::clear()` 的逻辑——顺手把 `viewport_top` 重置为 `None`（跟随底部）。于是每秒 5 次重绘，就把用户往回拉 5 次。

**第一步修正**：区分「用户主动清屏」和「应用发起的 `CSI 3 J`」。后者调用 `clear_keeping_viewport()`，保留用户的 `viewport_top` 行号。

## 根因二：更隐蔽的陷阱——ConPTY 分段送达导致的中间帧跳动

只在 `CSI 3 J` 时保留行号够了吗？实测发现**远远不够**。

当历史对话长达一两千行时，重绘数据经 PTY（尤其是 Windows ConPTY）会分成几十个 chunk 送达。在重绘刚跑完前 300 行、还没写到第 1000 行的中间帧里，当前 `scrollback` 长度只有 300 行——远小于用户正在阅读的第 800 行！

结果有两个灾难：
1. 渲染器把视口钳制到当时的临时底部（第 300 行），下一帧又跳到第 600 行，画面在随机位置疯狂闪烁；
2. 只要用户在中间帧轻轻拨一下滚轮，`scroll_viewport_by` 就会按当前短历史重新钳制并写回 `viewport_top`，位置瞬间掉回尾部。

**最终解法：`HistoryBuffer::held` 替身队列**

在 [unterm-engine/src/next_core/history.rs](https://github.com/zhitongblog/unterm/blob/master/unterm-engine/src/next_core/history.rs) 中，我们在回看态遇到 `CSI 3 J` 时：
- 不直接丢弃旧回滚行，而是移入与 `scrollback` 按行号对齐的 `held: VecDeque<Vec<ScreenCell>>`；
- 渲染视图按行号读取：新重绘已经写到的行读 `scrollback[i]`，还没追上的行无缝顶上 `held[i]`；
- 一旦新重绘追上 `held.len()`，或用户主动滚回底部、发生 reflow、切屏时，立即释放 `held`。

在 2000 行分块重绘的实机模拟测试中，重绘中途连续 6 次跳转、36 帧全部稳稳停在目标行，零抖动。

## 顺手干掉 38% 的重绘开销：行缓冲备用池

在分析重绘火焰图时我们还发现一个意外收获：原来 `CSI 3 J` 时逐行 `drop` 掉几千个 `Vec<ScreenCell>`，紧接着重印时又逐行 `malloc` 几千个 `Vec`，这部分分配/释放竟然占了整次重绘耗时的 **三分之一**！

现在应用发起清回滚时，直接把旧行缓冲收进备用池（`SPARE_ROWS = 4096` 上限，避免只清不打造成内存驻留），重绘推入历史时直接复用 `Vec` 容量；用户主动清回滚时再整池释放。

Release 模式实测基准（3000 行 × 120 列整屏重绘）：

| 方案 | p50 | p95 |
|---|---:|---:|
| 优化前 | 7.8 ms | 9.0 ms |
| 优化后（行缓冲复用） | **4.8 ms (-38%)** | **5.4 ms** |
| 对照：仅纯追加同样字节 | 5.3 ms | 6.0 ms |

甚至比不带池化的纯追加还要快一点。

## 附：顺便修掉的另外两个高频痛点

1. **Core 过滤启动方环境变量（`NO_COLOR` / `CLAUDECODE`）**：如果从 Claude Code 内部拉起了终端服务，此前子终端会继承 `CLAUDECODE`，导致在新终端里跑 `claude` 被误判为嵌套会话拒绝启动；`v0.76.0` 启动新 pane 前自动剔除启动方会话标记。
2. **Windows 杀毒误报根治**：此前截图靠隐藏 `-EncodedCommand` PowerShell 调 `PrintWindow`，读语言靠隐藏 `reg.exe`，极易触发 Defender 启发式报警；`v0.76.0` 全部改写为纯 Rust 调 Win32 GDI（`BitBlt` / `PrintWindow`）与注册表 API。

---

这套实现全部开源（MIT 协议）在 **Unterm** 项目中，支持 macOS / Windows / Linux：
- GitHub：https://github.com/zhitongblog/unterm
- 官网与国内高速下载：https://unterm.app
- 欢迎各位做终端或重度使用 Claude Code / Codex 的朋友交流与指正！
```
