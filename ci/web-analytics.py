#!/usr/bin/env python3
"""Query Cloudflare Web Analytics (RUM) for unterm.app.

Usage:
    python3 ci/web-analytics.py              # last 7 days (default)
    python3 ci/web-analytics.py --days 14    # last 14 days

Requires in `.env.local` (or environment):
    CLOUDFLARE_API_TOKEN   Cloudflare API Token with Account Analytics:Read
    CLOUDFLARE_ACCOUNT_ID  Cloudflare Account ID
Optional:
    CLOUDFLARE_SITE_TAG    RUM site tag (defaults to unterm.app beacon token)
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import sys
import urllib.error
import urllib.request
from pathlib import Path

DEFAULT_SITE_TAG = "70786b5449f14a64a06c532905e0e122"
GRAPHQL_URL = "https://api.cloudflare.com/client/v4/graphql"


def load_env_local() -> None:
    root = Path(__file__).resolve().parent.parent
    env_file = root / ".env.local"
    if not env_file.is_file():
        return
    for raw in env_file.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, val = line.split("=", 1)
        key = key.strip()
        val = val.strip().strip('"').strip("'")
        if key and key not in os.environ:
            os.environ[key] = val


def gql(token: str, query: str, variables: dict) -> dict:
    payload = json.dumps({"query": query, "variables": variables}).encode("utf-8")
    req = urllib.request.Request(
        GRAPHQL_URL,
        data=payload,
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "User-Agent": "unterm-web-analytics/1.0",
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=20) as resp:
            data = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        body = e.read().decode("utf-8", errors="replace")
        raise SystemExit(f"Cloudflare API HTTP {e.code}: {body[:400]}")
    if data.get("errors"):
        raise SystemExit(f"Cloudflare GraphQL error: {data['errors']}")
    return data["data"]


def main() -> None:
    parser = argparse.ArgumentParser(description="Query unterm.app Cloudflare Web Analytics")
    parser.add_argument("--days", type=int, default=7, help="Lookback window in days (default: 7)")
    args = parser.parse_args()

    load_env_local()
    token = os.environ.get("CLOUDFLARE_API_TOKEN", "").strip()
    account_id = os.environ.get("CLOUDFLARE_ACCOUNT_ID", "").strip()
    site_tag = os.environ.get("CLOUDFLARE_SITE_TAG", DEFAULT_SITE_TAG).strip() or DEFAULT_SITE_TAG

    if not token or not account_id:
        print(
            "Missing CLOUDFLARE_API_TOKEN or CLOUDFLARE_ACCOUNT_ID.\n"
            "Add them to .env.local:\n"
            "  CLOUDFLARE_API_TOKEN=...\n"
            "  CLOUDFLARE_ACCOUNT_ID=...\n"
            "Token permission needed: Account -> Account Analytics -> Read",
            file=sys.stderr,
        )
        sys.exit(2)

    now = dt.datetime.now(dt.timezone.utc)
    since = (now - dt.timedelta(days=args.days)).strftime("%Y-%m-%dT%H:%M:%SZ")
    until = now.strftime("%Y-%m-%dT%H:%M:%SZ")

    query = """
    query UntermWebAnalytics($accountTag: string!, $since: Time!, $until: Time!, $siteTag: string!) {
      viewer {
        accounts(filter: {accountTag: $accountTag}) {
          daily: rumPageloadEventsAdaptiveGroups(
            limit: 31
            filter: {datetime_geq: $since, datetime_leq: $until, siteTag: $siteTag}
            orderBy: [date_ASC]
          ) {
            count
            sum { visits }
            dimensions { date }
          }
          pages: rumPageloadEventsAdaptiveGroups(
            limit: 10
            filter: {datetime_geq: $since, datetime_leq: $until, siteTag: $siteTag}
            orderBy: [sum_visits_DESC]
          ) {
            count
            sum { visits }
            dimensions { requestPath }
          }
          referrers: rumPageloadEventsAdaptiveGroups(
            limit: 10
            filter: {datetime_geq: $since, datetime_leq: $until, siteTag: $siteTag}
            orderBy: [sum_visits_DESC]
          ) {
            count
            sum { visits }
            dimensions { refererHost }
          }
          os: rumPageloadEventsAdaptiveGroups(
            limit: 8
            filter: {datetime_geq: $since, datetime_leq: $until, siteTag: $siteTag}
            orderBy: [sum_visits_DESC]
          ) {
            count
            sum { visits }
            dimensions { userAgentOS }
          }
          countries: rumPageloadEventsAdaptiveGroups(
            limit: 8
            filter: {datetime_geq: $since, datetime_leq: $until, siteTag: $siteTag}
            orderBy: [sum_visits_DESC]
          ) {
            count
            sum { visits }
            dimensions { countryName }
          }
        }
      }
    }
    """

    data = gql(
        token,
        query,
        {
            "accountTag": account_id,
            "since": since,
            "until": until,
            "siteTag": site_tag,
        },
    )
    accounts = data.get("viewer", {}).get("accounts", [])
    if not accounts:
        raise SystemExit("No Cloudflare account matched CLOUDFLARE_ACCOUNT_ID.")
    acct = accounts[0]

    daily = acct.get("daily", [])
    total_pv = sum(r.get("count", 0) for r in daily)
    total_visits = sum((r.get("sum") or {}).get("visits", 0) for r in daily)

    print(f"=== unterm.app Cloudflare Web Analytics (last {args.days}d) ===")
    print(f"Total Pageviews: {total_pv} | Total Visits: {total_visits}\n")

    print("Daily:")
    for r in daily:
        d = (r.get("dimensions") or {}).get("date", "")
        v = (r.get("sum") or {}).get("visits", 0)
        print(f"  {d}  PV={r.get('count', 0):<5}  Visits={v}")

    def show_group(title: str, rows: list[dict], field: str) -> None:
        print(f"\n{title}:")
        for r in rows:
            k = (r.get("dimensions") or {}).get(field) or "(direct)"
            v = (r.get("sum") or {}).get("visits", 0)
            print(f"  {k:<36}  PV={r.get('count', 0):<5}  Visits={v}")

    show_group("Top Pages", acct.get("pages", []), "requestPath")
    show_group("Top Referrers", acct.get("referrers", []), "refererHost")
    show_group("OS Breakdown", acct.get("os", []), "userAgentOS")
    show_group("Top Countries", acct.get("countries", []), "countryName")


if __name__ == "__main__":
    main()
