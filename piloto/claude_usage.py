"""Optional Claude Code status-line filter. Store only numeric limit fields."""
import json
import os
from pathlib import Path
import sys
import tempfile


def capture(destination: Path, payload: dict) -> None:
    if not destination.is_absolute():
        raise ValueError("Use an absolute path in a private directory")
    limits = payload.get("rate_limits") or {}
    clean = {}
    for name in ("five_hour", "seven_day", "spend_limit"):
        item = limits.get(name) or {}
        used = item.get("used_percentage")
        reset = item.get("resets_at")
        if type(used) not in (int, float) or not 0 <= used <= 100:
            continue
        row = {"used_percentage": used}
        if type(reset) is int and reset > 0:
            row["resets_at"] = reset
        clean[name] = row
    if not clean:
        return
    with tempfile.NamedTemporaryFile(mode="w", dir=destination.parent, delete=False) as out:
        temp = Path(out.name)
        try:
            json.dump({"rate_limits": clean}, out, allow_nan=False)
            out.flush()
            os.fsync(out.fileno())
            os.replace(temp, destination)
        finally:
            temp.unlink(missing_ok=True)


if __name__ == "__main__":
    capture(Path(os.environ["LEGION_CLAUDE_USAGE_FILE"]), json.load(sys.stdin))
