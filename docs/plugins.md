# 插件

插件是在 Core 旁边运行的本地程序。它可以有自己的控制页、状态和设置，也可以给受管智能体提供 MCP 工具；这些工具和终端、浏览器工具一样，按风险由自主程度决定直接执行还是先问。

任何含有 `unzoo-plugin.json` 清单的文件夹都是一个插件。最小的例子见 `examples/plugins/notes/`（只用 Python 标准库）。

## 清单 `unzoo-plugin.json`

```json
{
  "id": "notes",
  "name": "Notes",
  "version": "0.1.0",
  "description": "一句话说明",
  "run": { "command": ["python", "{dir}/server.py"], "health": "/api/ping", "env": {} },
  "page": "/",
  "mcp": {
    "command": ["python", "{dir}/mcp_server.py"],
    "tools": { "list_notes": "read", "add_note": "change" }
  },
  "roles": {
    "browser": { "kind": "browser", "label": "用哪个浏览器身份" },
    "writer": { "kind": "agent", "label": "写东西的智能体", "default": { "agent": "claude-code", "model": "sonnet" } }
  },
  "settings": [
    { "key": "paused", "group": "自动化", "label": "暂停", "type": "bool", "default": false }
  ],
  "permissions": { "domains": [] },
  "i18n": { "en": "i18n/en.json" }
}
```

| 字段 | 必需 | 说明 |
|---|---|---|
| `id` | 是 | 小写字母、数字、`-`、`_` |
| `name` | 是 | 显示名 |
| `run` | 否 | 常驻程序。`health` 路径最多等 30 秒；崩溃后 10 分钟内最多自动重启 3 次；重启时沿用上次的端口（还空着的话） |
| `page` | 否 | 控制页路径，地址为 `http://127.0.0.1:{port}{page}` |
| `mcp` | 否 | stdio MCP 服务，启用后挂给受管智能体，服务名为 `plugin_<id>` |
| `mcp.tools` | 否 | 工具名 → 风险词：`read`、`change`、`run`、`send`、`pay`、`delete`。没声明的工具按 `send` 处理（会先问） |
| `roles` | 否 | 用户来绑定的角色：`browser`（浏览器身份）或 `agent`（智能体、模型） |
| `settings` | 否 | 声明式设置：`bool`、`number`、`text`、`textarea`、`choice`、`list`、`range`。插件关着时也能改 |
| `i18n` | 否 | 语言代码 → 内联字典或 JSON 文件路径，键是清单里的原文 |

### 占位符和环境变量

`run.command` 和 `mcp.command` 里可以用 `{dir}`（插件文件夹）、`{port}`（分配的端口，仅 `run`）和 `{data}`（插件的数据目录）。

`run` 程序和 MCP 服务拿到同样的环境：

| 变量 | 值 |
|---|---|
| `UNZOO_PLUGIN_ID` | 插件 id |
| `UNZOO_PLUGIN_DIR` | 插件文件夹 |
| `UNZOO_PLUGIN_DATA` | 持久数据目录（`<状态目录>/plugins/<id>/data`） |
| `UNZOO_PLUGIN_PORT` | 分配的本机端口，只绑 `127.0.0.1` |
| `UNZOO_PLUGIN_ROLES` | 角色绑定（JSON；没绑定时用 `default`） |
| `UNZOO_PLUGIN_SETTINGS` | 设置值（JSON） |

插件启用期间，改了设置或角色绑定，Core 会自动重启它，让它拿到新的值。

## 状态

- `<状态目录>/plugins/registry.json`：加了哪些插件、开没开、角色绑定和设置
- `<状态目录>/plugins/tool-risks.json`：已启用插件的工具风险表，由 `tool_risk::plugin_risk` 读取

## HTTP API（Core 的设置端口，需要令牌）

| 方法 | 路径 | 请求体 / 参数 |
|---|---|---|
| GET | `/api/plugins` | 列出插件、状态、端口、角色和设置 |
| POST | `/api/plugins/add` | `{"dir": "插件文件夹"}` |
| POST | `/api/plugins/enable` | `{"id": "...", "enabled": true}` |
| POST | `/api/plugins/restart` | `{"id": "..."}` |
| POST | `/api/plugins/remove` | `{"id": "..."}` |
| POST | `/api/plugins/bind` | `{"id": "...", "role": "...", "value": {...}}` |
| POST | `/api/plugins/settings` | `{"id": "...", "values": {...}}` |
| GET | `/api/plugins/log?id=...` | 插件程序最近的输出 |
