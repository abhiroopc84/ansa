"""Seed a populated Home (favorites + usage) for the Windows capture fixture.

Runs with the launcher stopped, writes the same `settings` rows the Rust side
uses, and reads them back. Usage timestamps are "now" so the two-week recency
window in `home.rs` counts them.
"""

import json
import sqlite3
import sys
import time
from pathlib import Path

FAVORITES = ["builtin:settings", "builtin:about"]
USAGE = ["builtin:about", "builtin:settings"]


def main() -> int:
    profile = Path(sys.argv[1])
    database = profile / "ansa.sqlite"
    if not database.is_file():
        print(f"missing profile database: {database}", file=sys.stderr)
        return 1
    hour = int(time.time()) // 3600
    preferences = {
        "type": "launcher_preferences",
        "value": {"window_mode": "expanded", "compact_favorites": True},
    }
    history = {
        "type": "launcher_history",
        "value": {
            "favorites": FAVORITES,
            "usage": {
                usage_id: {"count": 4 if usage_id == "builtin:about" else 2, "last_used_hour": hour}
                for usage_id in USAGE
            },
        },
    }
    with sqlite3.connect(database) as connection:
        for key, payload in (
            ("launcher_preferences", preferences),
            ("launcher_history", history),
        ):
            connection.execute(
                "INSERT INTO settings(key, value_json, revision, updated_at) "
                "VALUES(?, ?, 1, strftime('%s','now')) "
                "ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, "
                "revision = settings.revision + 1, updated_at = excluded.updated_at",
                (key, json.dumps(payload, separators=(",", ":"))),
            )
        stored = dict(
            connection.execute(
                "SELECT key, value_json FROM settings "
                "WHERE key IN ('launcher_preferences','launcher_history')"
            ).fetchall()
        )
    saved = json.loads(stored["launcher_history"])["value"]
    if saved["favorites"] != FAVORITES:
        print("launcher_history did not persist the favorites order", file=sys.stderr)
        return 1
    print(f"seeded {len(FAVORITES)} favorites and {len(USAGE)} usage rows in {database}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
