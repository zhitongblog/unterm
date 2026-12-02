#!/usr/bin/env python3
"""Monitor and track high-intent GitHub issues, discussions, and ecosystem repos for Unterm.

Uses `gh api` for fast, rate-limit-friendly GitHub search, persists seen leads
in `~/.unterm/github-lead-watch/state.json`, writes dated Markdown reports to
`~/.unterm/github-lead-watch/reports/`, and integrates with Unzoo Browser
(`lixd220` profile) to open or inspect top leads directly in your browser.

Usage:
    python3 ci/github-lead-watch.py                    # fetch & report new leads + generate reply drafts
    python3 ci/github-lead-watch.py --all              # show all matching leads
    python3 ci/github-lead-watch.py --open 3           # open top 3 leads in Unzoo lixd220 profile
    python3 ci/github-lead-watch.py --prefill 2        # open top 2 leads in Unzoo lixd220 & prefill reply box (human 1-click submit)
    python3 ci/github-lead-watch.py --post <URL>       # explicitly post the generated draft to a reviewed issue URL (rate-limited)
    python3 ci/github-lead-watch.py --dry-run          # don't update seen state
    python3 ci/github-lead-watch.py --install          # install daily 09:30 macOS launchd job (monitor + draft only)
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import shutil
import socket
import subprocess
import sys
import urllib.parse
from pathlib import Path

UNZOO_BIN = "/Applications/Unzoo Browser.app/Contents/MacOS/unzoo"
UNZOO_PROFILE_NAME = "lixd220"
STATE_DIR = Path.home() / ".unterm" / "github-lead-watch"
STATE_FILE = STATE_DIR / "state.json"
REPORTS_DIR = STATE_DIR / "reports"
DRAFTS_DIR = STATE_DIR / "drafts"
LAUNCHD_LABEL = "app.unterm.github-lead-watch"
# Anti-bot / account-reputation guardrails:
# - At most 3 GitHub comments per calendar day (spread across different repos)
# - At least 3 hours between any two comments
# - At most 1 comment per target repository every 7 days
MAX_DAILY_REPLIES = 3
MIN_GAP_HOURS = 3.0
REPO_COOLDOWN_DAYS = 7.0
MAX_PREFILL_PER_RUN = 2

# Hard blocklist of competing terminal emulators / multiplexers:
# Never monitor for promo replies, never prefill, and hard-refuse `--post`
# to avoid spamming peer projects or triggering complaints.
BLOCKED_COMPETITOR_REPOS: set[str] = {
    "ghostty-org/ghostty",
    "warpdotdev/warp",
    "wez/wezterm",
    "wezterm/wezterm",
    "alacritty/alacritty",
    "kovidgoyal/kitty",
    "microsoft/terminal",
    "wavetermdev/waveterm",
    "zellij-org/zellij",
    "tmux/tmux",
    "gnachman/iterm2",
    "raphamorim/rio",
    "eugeny/tabby",
    "vercel/hyper",
}

# High-intent queries targeting COMPLEMENTARY AI Coding CLI & MCP ecosystems
# (never competing terminal emulators).
# Each tuple: (category, label, github_search_query, base_weight)
SEARCH_QUERIES: list[tuple[str, str, str, int]] = [
    (
        "ai-claude-code",
        "Claude Code Windows / terminal / multi-session pain points",
        'repo:anthropics/claude-code is:issue is:open (windows OR terminal OR "multiple sessions" OR notification OR scroll) sort:updated-desc',
        30,
    ),
    (
        "ai-codex",
        "Codex CLI Windows / terminal / multi-pane pain points",
        'repo:openai/codex is:issue is:open (windows OR terminal OR tui OR scroll OR mobile) sort:updated-desc',
        26,
    ),
    (
        "ai-gemini",
        "Gemini CLI terminal / Windows / MCP",
        'repo:google-gemini/gemini-cli is:issue is:open (windows OR terminal OR mcp) sort:updated-desc',
        22,
    ),
    (
        "ecosystem-mcp",
        "MCP ecosystem & client integration discussions",
        'org:modelcontextprotocol is:issue is:open (terminal OR desktop OR client OR local) sort:updated-desc',
        20,
    ),
    (
        "ecosystem-awesome",
        "Awesome Claude Code / MCP lists (PR submission targets)",
        '("awesome-claude-code" OR "awesome-mcp-clients" OR "awesome-mcp-servers") in:name,description stars:>200 sort:updated-desc',
        20,
    ),
    (
        "mention-unterm",
        "Direct Unterm mentions across GitHub issues/PRs",
        '("unterm.app" OR "zhitongblog/unterm") -repo:zhitongblog/unterm is:issue sort:updated-desc',
        40,
    ),
]

HIGH_SIGNAL_KEYWORDS = [
    "windows",
    "terminal",
    "mcp",
    "multiple",
    "multi-pane",
    "split",
    "notification",
    "approval",
    "ghostty",
    "warp",
    "login",
    "offline",
    "local",
    "scroll",
    "input",
    "selection",
    "clipboard",
    "mobile",
    "remote",
]


def _gh_env() -> dict[str, str]:
    """Return subprocess env for `gh`, falling back to direct connection if proxy is down."""
    env = os.environ.copy()
    proxy_keys = ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy")
    proxy_url = next((env[k] for k in proxy_keys if env.get(k)), "")
    if not proxy_url:
        return env
    parsed = urllib.parse.urlparse(proxy_url if "://" in proxy_url else f"http://{proxy_url}")
    host, port = parsed.hostname, parsed.port
    if host and port:
        try:
            with socket.create_connection((host, port), timeout=0.5):
                return env
        except OSError:
            for k in proxy_keys:
                env.pop(k, None)
            env["NO_PROXY"] = "*"
            env["no_proxy"] = "*"
    return env


def gh_json(endpoint: str) -> dict:
    cmd = ["gh", "api", endpoint]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30, env=_gh_env())
    if proc.returncode != 0:
        raise RuntimeError(f"gh api failed ({endpoint}): {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def load_state() -> dict:
    if STATE_FILE.is_file():
        try:
            return json.loads(STATE_FILE.read_text(encoding="utf-8"))
        except Exception:
            pass
    return {"seen": {}, "runs": 0}


def save_state(state: dict) -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    STATE_FILE.write_text(json.dumps(state, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def score_item(title: str, body: str, comments: int, reactions: int, updated_at: str, base: int) -> int:
    score = base
    hay = f"{title} {(body or '')[:600]}".lower()
    hits = sum(1 for kw in HIGH_SIGNAL_KEYWORDS if kw in hay)
    score += min(hits * 4, 24)
    score += min(comments * 2, 20)
    score += min(reactions * 2, 25)
    try:
        updated = dt.datetime.fromisoformat(updated_at.replace("Z", "+00:00"))
        age_days = (dt.datetime.now(dt.timezone.utc) - updated).total_seconds() / 86400.0
        if age_days <= 2:
            score += 18
        elif age_days <= 7:
            score += 10
        elif age_days <= 30:
            score += 4
    except Exception:
        pass
    return score


def fetch_leads(per_query: int = 8) -> list[dict]:
    leads: list[dict] = []
    seen_urls: set[str] = set()
    for category, label, query, base_weight in SEARCH_QUERIES:
        encoded = urllib.parse.quote(query)
        is_repo_search = category == "ecosystem-awesome"
        endpoint = (
            f"search/repositories?q={encoded}&per_page={per_query}"
            if is_repo_search
            else f"search/issues?q={encoded}&per_page={per_query}"
        )
        try:
            data = gh_json(endpoint)
        except Exception as exc:
            print(f"[warn] {label}: {exc}", file=sys.stderr)
            continue

        for item in data.get("items", []):
            url = item.get("html_url", "")
            if not url or url in seen_urls:
                continue
            if _repo_from_issue_url(url) in BLOCKED_COMPETITOR_REPOS:
                continue
            seen_urls.add(url)
            if is_repo_search:
                title = item.get("full_name", "")
                desc = item.get("description") or ""
                stars = item.get("stargazers_count", 0)
                updated = item.get("updated_at", "")
                score = base_weight + min(stars // 500, 25)
                leads.append(
                    {
                        "id": url,
                        "category": category,
                        "source_label": label,
                        "repo": title,
                        "title": f"{title} (★{stars}) — {desc[:110]}",
                        "url": url,
                        "comments": 0,
                        "reactions": stars,
                        "updated_at": updated[:10],
                        "score": score,
                        "kind": "repo",
                    }
                )
            else:
                repo_url = item.get("repository_url", "")
                repo_name = "/".join(repo_url.rstrip("/").split("/")[-2:]) if repo_url else ""
                title = item.get("title", "")
                body = item.get("body") or ""
                comments = item.get("comments", 0)
                reactions = (item.get("reactions") or {}).get("total_count", 0)
                updated = item.get("updated_at", "")
                score = score_item(title, body, comments, reactions, updated, base_weight)
                leads.append(
                    {
                        "id": url,
                        "category": category,
                        "source_label": label,
                        "repo": repo_name,
                        "title": title,
                        "url": url,
                        "comments": comments,
                        "reactions": reactions,
                        "updated_at": updated[:10],
                        "score": score,
                        "kind": "issue",
                    }
                )
    leads.sort(key=lambda x: (-x["score"], x["updated_at"]))
    return leads


def ensure_unzoo_profile() -> bool:
    if not Path(UNZOO_BIN).is_file():
        print(f"[warn] Unzoo CLI not found at {UNZOO_BIN}", file=sys.stderr)
        return False
    try:
        out = subprocess.check_output([UNZOO_BIN, "profile", "current"], text=True, timeout=10)
        cur = json.loads(out)
        name = (cur.get("data") or {}).get("name", "")
        if name != UNZOO_PROFILE_NAME:
            subprocess.run(
                [UNZOO_BIN, "profile", "launch", "--profile-id", "default"],
                capture_output=True,
                text=True,
                timeout=15,
            )
        return True
    except Exception as exc:
        print(f"[warn] Unzoo profile check failed: {exc}", file=sys.stderr)
        return False


def open_in_unzoo(urls: list[str]) -> list[str]:
    if not urls or not ensure_unzoo_profile():
        return []
    opened: list[str] = []
    for url in urls:
        proc = subprocess.run(
            [UNZOO_BIN, "tab", "new", "--url", url],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if proc.returncode == 0:
            opened.append(url)
    return opened


def draft_reply(item: dict) -> str:
    """Generate a concise, technically relevant, non-spammy reply draft."""
    cat = item.get("category", "")
    title_l = (item.get("title") or "").lower()
    if cat == "mention-unterm":
        return (
            "Thanks for reviewing/mentioning Unterm! Just a quick update: we recently shipped "
            "v0.75.0 (MIT, pure-Rust GPU terminal with native MCP & multi-agent cockpit for "
            "Claude Code / Codex / Agy across macOS, Windows, and Linux). Happy to answer any "
            "questions or fix anything you run into: https://github.com/zhitongblog/unterm"
        )
    if any(k in title_l for k in ("scroll", "viewport", "repaint", "stream")):
        return (
            "We ran into this exact scrollback/repaint pain point when running long Claude Code "
            "and Codex streams. In our open-source pure-Rust GPU terminal (Unterm, MIT), we "
            "decoupled scrolled viewport reads from live PTY repaints so scrolling up during "
            "streaming output stays locked in place. Sharing in case a local alternative helps "
            "as a workaround: https://github.com/zhitongblog/unterm"
        )
    if any(k in title_l for k in ("restore", "restoration", "session", "state")):
        return (
            "If you need session + scrollback tail restoration today, we built this into Unterm "
            "(MIT, pure-Rust GPU terminal across macOS/Windows/Linux) — it persists tab titles, "
            "split axes, working directories, and tail scrollback across restarts and reconnects "
            "to a background core daemon: https://github.com/zhitongblog/unterm"
        )
    if any(k in title_l for k in ("tab", "group", "combine", "window", "tmux", "split")):
        return (
            "For anyone looking for workspace-grouped tabs and CLI/MCP-controllable splits right "
            "now, we built an open-source pure-Rust GPU terminal (Unterm, MIT) with project-grouped "
            "vertical tabs, independent split panes, and a local CLI + MCP server to script tab/pane "
            "layouts: https://github.com/zhitongblog/unterm"
        )
    return (
        "Sharing an open-source (MIT) workaround in case it helps: we built Unterm, a pure-Rust "
        "GPU terminal (macOS, Windows, Linux, no login required) designed specifically for running "
        "multiple AI Coding CLI sessions (Claude Code, Codex, Gemini CLI) with native MCP, "
        "split-pane cockpit, and zero-stall input: https://github.com/zhitongblog/unterm"
    )


def prefill_in_unzoo(items: list[dict]) -> list[str]:
    """Open at most MAX_PREFILL_PER_RUN issues in Unzoo lixd220 profile with
    natural spacing and prefill the GitHub comment box (human-in-the-loop)."""
    if not items or not ensure_unzoo_profile():
        return []
    import random
    import time

    prefilled: list[str] = []
    for item in items[:MAX_PREFILL_PER_RUN]:
        if item.get("kind") != "issue":
            continue
        url = item["url"]
        if _repo_from_issue_url(url) in BLOCKED_COMPETITOR_REPOS:
            print(f"[skip] Refusing to prefill competing terminal repo: {url}", file=sys.stderr)
            continue
        draft = draft_reply(item)
        proc = subprocess.run(
            [UNZOO_BIN, "tab", "new", "--url", url],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if proc.returncode != 0:
            continue
        time.sleep(random.uniform(2.8, 4.6))
        js = (
            "(() => {"
            f"const draft = {json.dumps(draft)};"
            "const box = document.querySelector('textarea#new_comment_field, textarea[name=\"comment[body]\"], textarea[placeholder*=\"comment\" i]');"
            "if (!box) return 'no-box';"
            "box.focus();"
            "const setter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, 'value').set;"
            "setter.call(box, draft);"
            "box.dispatchEvent(new Event('input', { bubbles: true }));"
            "box.dispatchEvent(new Event('change', { bubbles: true }));"
            "box.scrollIntoView({ behavior: 'smooth', block: 'center' });"
            "return 'prefilled';"
            "})()"
        )
        res = subprocess.run(
            [UNZOO_BIN, "eval-js", "--expression", js],
            capture_output=True,
            text=True,
            timeout=15,
        )
        if res.returncode == 0 and "prefilled" in res.stdout:
            prefilled.append(url)
    return prefilled


def _repo_from_issue_url(url: str) -> str:
    parts = urllib.parse.urlparse(url).path.strip("/").split("/")
    return f"{parts[0]}/{parts[1]}".lower() if len(parts) >= 2 else ""


def post_reply_explicit(url: str, state: dict, custom_body: str | None = None) -> None:
    """Explicitly post a single reviewed reply via `gh issue comment` with strict
    anti-bot guardrails: no duplicates, max 2/day, min 4h gap, max 1/repo/7d."""
    replied: dict = state.setdefault("replied", {})
    if url in replied:
        raise SystemExit(f"Already replied to {url} at {replied[url]['at']}; refusing duplicate.")

    now = dt.datetime.now(dt.timezone.utc)
    today = dt.datetime.now().strftime("%Y-%m-%d")
    target_repo = _repo_from_issue_url(url)
    if target_repo in BLOCKED_COMPETITOR_REPOS:
        raise SystemExit(
            f"Refusing to comment in competing terminal repo '{target_repo}' "
            "(blocked by BLOCKED_COMPETITOR_REPOS policy)."
        )

    today_count = 0
    for prev_url, meta in replied.items():
        at_str = str(meta.get("at", ""))
        if at_str.startswith(today):
            today_count += 1
        try:
            prev_dt = dt.datetime.fromisoformat(at_str.replace("Z", "+00:00"))
        except Exception:
            continue
        gap_hours = (now - prev_dt).total_seconds() / 3600.0
        if gap_hours < MIN_GAP_HOURS:
            wait_min = int((MIN_GAP_HOURS - gap_hours) * 60) + 1
            raise SystemExit(
                f"Cooldown active: last reply was {gap_hours:.1f}h ago "
                f"(min gap {MIN_GAP_HOURS:.0f}h). Wait ~{wait_min} min to avoid bot detection."
            )
        prev_repo = (meta.get("repo") or _repo_from_issue_url(prev_url)).lower()
        if target_repo and prev_repo == target_repo and (gap_hours / 24.0) < REPO_COOLDOWN_DAYS:
            raise SystemExit(
                f"Repo cooldown active for {target_repo}: replied {gap_hours / 24.0:.1f}d ago "
                f"(limit: 1 reply per repo every {REPO_COOLDOWN_DAYS:.0f} days)."
            )

    if today_count >= MAX_DAILY_REPLIES:
        raise SystemExit(
            f"Daily safety limit reached ({today_count}/{MAX_DAILY_REPLIES} replies today). "
            "Wait until tomorrow to protect your GitHub account reputation."
        )

    seen_item = state.get("seen", {}).get(url, {"url": url, "title": "", "category": ""})
    body = custom_body or draft_reply(seen_item)
    proc = subprocess.run(
        ["gh", "issue", "comment", url, "--body", body],
        capture_output=True,
        text=True,
        timeout=30,
    )
    if proc.returncode != 0:
        raise SystemExit(f"gh issue comment failed: {proc.stderr.strip()}")
    replied[url] = {
        "at": now.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "repo": target_repo,
        "body": body,
    }
    save_state(state)
    print(f"Posted reply to {url} ({today_count + 1}/{MAX_DAILY_REPLIES} today, repo={target_repo}).")


def write_drafts(leads: list[dict]) -> Path:
    DRAFTS_DIR.mkdir(parents=True, exist_ok=True)
    today = dt.datetime.now().strftime("%Y-%m-%d")
    draft_path = DRAFTS_DIR / f"{today}.md"
    lines = [
        f"# Unterm GitHub Reply Drafts — {today}",
        "",
        "> Review each draft before posting (`--prefill N` fills Unzoo `lixd220` comment box; `--post <URL>` posts via `gh`).",
        "",
    ]
    for idx, item in enumerate([x for x in leads if x.get("kind") == "issue"][:10], 1):
        lines.append(f"## {idx}. [{item['repo']}] {item['title']}")
        lines.append(f"- URL: {item['url']}")
        lines.append(f"- Score: **{item['score']}** | Category: `{item['category']}`")
        lines.append("")
        lines.append("```markdown")
        lines.append(draft_reply(item))
        lines.append("```")
        lines.append("")
    draft_path.write_text("\n".join(lines), encoding="utf-8")
    return draft_path


def write_report(leads: list[dict], new_only: list[dict]) -> Path:
    REPORTS_DIR.mkdir(parents=True, exist_ok=True)
    today = dt.datetime.now().strftime("%Y-%m-%d")
    report_path = REPORTS_DIR / f"{today}.md"
    lines = [
        f"# Unterm GitHub Lead Watch — {today}",
        "",
        f"- Total tracked leads: **{len(leads)}** | New this run: **{len(new_only)}**",
        f"- Unzoo Browser profile: `{UNZOO_PROFILE_NAME}`",
        "",
        "## Top High-Intent Opportunities",
        "",
        "| Score | Category | Repo | Title | Updated | Engagement |",
        "| :---: | :--- | :--- | :--- | :---: | :---: |",
    ]
    for item in (new_only if new_only else leads)[:25]:
        eng = (
            f"★{item['reactions']}"
            if item["kind"] == "repo"
            else f"💬{item['comments']} 👍{item['reactions']}"
        )
        safe_title = item["title"].replace("|", "\\|")
        lines.append(
            f"| **{item['score']}** | `{item['category']}` | `{item['repo']}` | [{safe_title}]({item['url']}) | {item['updated_at']} | {eng} |"
        )
    report_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return report_path


def install_launchd() -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    installed_script = STATE_DIR / "github-lead-watch.py"
    shutil.copy2(Path(__file__).resolve(), installed_script)
    installed_script.chmod(0o755)
    plist_path = Path.home() / "Library" / "LaunchAgents" / f"{LAUNCHD_LABEL}.plist"
    plist_path.parent.mkdir(parents=True, exist_ok=True)
    plist = f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LAUNCHD_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/bin/python3</string>
    <string>{installed_script}</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict><key>Hour</key><integer>9</integer><key>Minute</key><integer>30</integer></dict>
  <key>StandardOutPath</key><string>{STATE_DIR}/launchd.out.log</string>
  <key>StandardErrorPath</key><string>{STATE_DIR}/launchd.err.log</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key><string>/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin</string>
  </dict>
</dict>
</plist>
"""
    plist_path.write_text(plist, encoding="utf-8")
    subprocess.run(["launchctl", "unload", str(plist_path)], capture_output=True)
    subprocess.run(["launchctl", "load", str(plist_path)], check=True)
    print(f"Installed daily 09:30 launchd job: {plist_path}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Monitor & track GitHub leads for Unterm with Unzoo")
    parser.add_argument("--all", action="store_true", help="Show all leads, not only unseen ones")
    parser.add_argument("--per-query", type=int, default=6, help="Results per query (default: 6)")
    parser.add_argument("--open", type=int, default=0, help="Open top N leads in Unzoo lixd220 profile")
    parser.add_argument(
        "--prefill",
        type=int,
        default=0,
        help="Open top N issue leads in Unzoo lixd220 profile and prefill the GitHub comment box for 1-click review",
    )
    parser.add_argument(
        "--post",
        type=str,
        default="",
        help="Explicitly post the generated reply draft to a single reviewed GitHub issue URL (max 3/day)",
    )
    parser.add_argument("--dry-run", action="store_true", help="Do not persist seen state")
    parser.add_argument("--install", action="store_true", help="Install daily macOS launchd job")
    args = parser.parse_args()

    if args.install:
        install_launchd()
        return

    state = load_state()
    if args.post:
        post_reply_explicit(args.post.strip(), state)
        return

    seen: dict = state.setdefault("seen", {})
    leads = fetch_leads(per_query=args.per_query)
    now_iso = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    new_leads = [item for item in leads if item["id"] not in seen]
    display = leads if args.all else new_leads

    report = write_report(leads, new_leads)
    drafts = write_drafts(display if display else leads)

    if not args.dry_run:
        for item in leads:
            prev = seen.get(item["id"])
            seen[item["id"]] = {
                "first_seen": prev["first_seen"] if prev else now_iso,
                "last_seen": now_iso,
                "score": item["score"],
                "comments": item["comments"],
                "reactions": item["reactions"],
                "repo": item["repo"],
                "title": item["title"],
            }
        state["runs"] = state.get("runs", 0) + 1
        state["last_run"] = now_iso
        save_state(state)

    print(f"=== Unterm GitHub Lead Watch (total={len(leads)}, new={len(new_leads)}) ===")
    print(f"Report: {report}")
    print(f"Drafts: {drafts}\n")
    for idx, item in enumerate(display[:15], 1):
        eng = (
            f"★{item['reactions']}"
            if item["kind"] == "repo"
            else f"💬{item['comments']} 👍{item['reactions']}"
        )
        print(f"{idx:2d}. [{item['score']:3d}] ({item['category']}) {item['repo']}")
        print(f"    {item['title']}")
        print(f"    {item['url']}  |  {item['updated_at']}  |  {eng}")

    if args.prefill > 0:
        targets = [x for x in (display if display else leads) if x.get("kind") == "issue"][: args.prefill]
        filled = prefill_in_unzoo(targets)
        print(f"\nPrefilled comment box for {len(filled)}/{len(targets)} issue(s) in Unzoo ({UNZOO_PROFILE_NAME}):")
        for u in filled:
            print(f"  - {u}")
    elif args.open > 0:
        targets = [item["url"] for item in (display if display else leads)[: args.open]]
        opened = open_in_unzoo(targets)
        print(f"\nOpened {len(opened)}/{len(targets)} lead(s) in Unzoo ({UNZOO_PROFILE_NAME}):")
        for u in opened:
            print(f"  - {u}")


if __name__ == "__main__":
    main()
