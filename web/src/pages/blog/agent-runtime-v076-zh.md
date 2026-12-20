---
layout: ../../layouts/Doc.astro
title: "Unterm v0.76.0 发布：插件与密钥隔离连接器、事件监听、敏感操作审核员、零云端手机端与 Claude 回看提速 38%"
subtitle: "从「AI 可操控的纯 Rust GPU 终端」进化为完整的本地优先智能体运行时，同时根治 Claude Code 重绘跳动拉回底部并消除 Windows 杀毒软件误报。"
kicker: 博客 / Release v0.76.0
date: 2026-12-20
---

`v0.76.0` 是自 `next-core` 内核切换以来规模最大的一次能力跃迁：完整合入了插件系统、密钥隔离连接器、内置 API 智能体、变化触发与长期帮手、敏感操作审核员、零云端手机端，并同步带来终端重绘性能提升 38%、Claude 回看稳态与 Windows 零杀毒误报。依然坚持 100% 本地优先、MIT 开源、永久免费。

## 1. 插件系统与密钥隔离连接器

- **伴生插件运行时（`#77`）**：在 `unterm-core` 旁托管运行本地插件程序，支持清单声明控制页、多语言设置项与角色绑定，重启沿用原端口，并将带风险词标注的 MCP 工具自动提供给受管智能体。
- **在线服务连接器（`#78`）**：经 `unterm-cli connector-stdio` 把 **GitHub、Linear、Stripe、Notion、Jira** 及自定义 MCP 服务交给受管智能体使用；所有 API Key 留在操作系统凭据库中，**绝不进入智能体提示词或环境变量**。

## 2. 内置 API 智能体 + Qwen Code / Kimi Code 托管

- **内置 OpenAI / Anthropic 兼容 API 智能体（`#79`）**：内置常见国内编码套餐预设，无需额外安装外部 CLI 即可在治理策略下直接跑任务。
- **托管 Qwen Code 与 Kimi Code CLI**：与 Claude Code、Codex CLI、Antigravity（`agy`）、Gemini CLI 统一纳管，并新增 `/api/agents/models` 模型发现接口。

## 3. 有变化就运行、灵活调度与长期帮手

- **多源变化触发（`#80`）**：支持监听网页、文件夹、IMAP 邮件与日历变更，仅在真正发生变化时自动启动任务。
- **灵活调度与长期帮手**：支持工作日 / 每隔 / 定时一次调度，支持长期帮手委派（`agent_session.delegate` / `agent_session.handover`）与按智能体裁剪可用工具集。

## 4. 浏览器敏感操作审核员与零云端手机端

- **敏感操作审核员与提醒规则学习（`#81`）**：浏览器中的发送、发布、付款、删除动作统一由审核员核对授权，同一次提交只自动放行一次，并从你的回复里学习提醒偏好。
- **局域网 / Tailscale 零云端手机端（`#82`）**：不经过任何云端中转，手机直连即可实时查看对话、批准操作、接手 Handover 并下发新任务。

## 5. Claude Code 回看不再跳动、重绘提速 38% 与补全去重影

Claude Code 等 Ink TUI 在流式输出时每秒会多次执行 `CSI 2 J CSI 3 J CSI H` 整屏重绘；经 ConPTY 分段送达时，此前不仅会把向上翻看的用户拉回底部，还会因中间帧历史较短造成剧烈跳动。

在 `v0.76.0`（`#86`）中：
- 应用发起 `CSI 3 J` 时通过 `clear_keeping_viewport()` 与 `HistoryBuffer::held` 暂存被替换行，分段重绘期间以旧行无缝补齐，**向上翻看纹丝不动、不再被拉回底部**。
- 清回滚后的行缓冲直接进入备用池（上限 4096 行）复用，3000 行 × 120 列整屏重绘 p50 从 **7.8 ms 降至 4.8 ms（提速约 38%）**。
- 幽灵补全在 PSReadLine / fish / zsh-autosuggestions 已绘制自身预测时自动退让，并等待 shell 回显按键后再绘制，彻底消除重影与多余字母；Liquid Obsidian 深色烟熏外壳与顶栏指示点亦同步精修。

## 6. 干净的新终端环境与 Windows 零杀毒误报

- **过滤启动方环境变量（`#76` / `#84`）**：Core 启动新终端前自动剔除启动方带入的 `NO_COLOR`、`CLAUDECODE`、`CLAUDE_CODE_*` 等标记变量，颜色显示恢复正常，不再误判嵌套 `claude` 会话。
- **消除 Windows 杀毒误报（`#74` / `#83`）**：截图由隐藏 `-EncodedCommand` PowerShell 全面改为原生 Win32 GDI（`BitBlt` / `PrintWindow`），语言探测由隐藏 `reg.exe` 改为直接调用注册表 API，内置于其他产品时禁用后台自更新。

---

## 立即升级到 v0.76.0

```bash
# macOS / Linux（中国大陆高速镜像）
curl -fsSL https://unterm.app/install.sh | sh -s -- --cn

# Windows PowerShell（中国大陆高速镜像）
$env:UNTERM_MIRROR='atomgit'; irm https://unterm.app/install.ps1 | iex

# 已安装 v0.71.17+ 直接就地升级
unterm-cli update
```

- 安装包下载：[GitHub Releases](https://github.com/zhitongblog/unterm/releases/tag/v0.76.0) · [AtomGit 中国大陆免登录高速直链](https://atomgit.com/zhitongblog/unterm/releases/tag/v0.76.0)
- 更多：[完整更新日志](/changelog) · [Claude Code 最佳终端](/zh-CN/for/claude-code) · [功能总览](/zh-CN/features)
