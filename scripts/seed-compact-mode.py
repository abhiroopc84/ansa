"""Seed the persisted launcher preference for the Windows capture fixture.

The launcher owns the SQLite store exclusively while it runs, so this runs only
with the process stopped. It writes through the same `settings` table and JSON
shape the Rust side uses and then verifies the row reads back.
"""

import json
import sqlite3
import sys
from pathlib import Path

COMPACT_PREFERENCES = {
    "type": "launcher_preferences",
    "value": {"window_mode": "compact"},
}


def main() -> int:
    profile = Path(sys.argv[1])
    database = profile / "ansa.sqlite"
    if not database.is_file():
        print(f"missing profile database: {database}", file=sys.stderr)
        return 1
    payload = json.dumps(COMPACT_PREFERENCES, separators=(",", ":"))
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO settings(key, value_json, revision, updated_at) "
            "VALUES('launcher_preferences', ?, 1, strftime('%s','now')) "
            "ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, "
            "revision = settings.revision + 1, updated_at = excluded.updated_at",
            (payload,),
        )
        row = connection.execute(
            "SELECT value_json FROM settings WHERE key = 'launcher_preferences'"
        ).fetchone()
    if row is None or json.loads(row[0])["value"]["window_mode"] != "compact":
        print("launcher_preferences did not persist compact mode", file=sys.stderr)
        return 1
    print(f"seeded compact mode in {database}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
