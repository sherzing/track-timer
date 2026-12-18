#!/usr/bin/env python3
"""Pull original FIT files from Garmin Connect and import them into track-timer.

A bridge until the Rust sync (tt-4p4.6) exists. It reuses a garminconnect
OAuth token that an earlier interactive login stored (default ~/.garminconnect)
and never sees a password.

    garmin-pull.py --out DIR [--days N | --since YYYY-MM-DD] [--import BIN]

- Only activities with GPS are fetched (start latitude present).
- Each file is the ORIGINAL upload, byte for byte: track-timer keeps raw files
  write-once, so nothing is lost by re-parsing later.
- Files already in DIR are skipped, so re-runs are cheap; track-timer dedupes
  too (by hash and by device+creation time).
- Writes are temp file + fsync + rename: an interrupted run leaves no half file.

Run it with the Python that has `garminconnect` installed. Keep DIR outside
the repo: ride files are personal data.
"""
from __future__ import annotations

import argparse
import io
import os
import subprocess
import sys
import time
import zipfile
from datetime import date, timedelta
from pathlib import Path

TOKEN_STORE = Path(os.environ.get("GARMIN_TOKEN_STORE", "~/.garminconnect")).expanduser()


def write_atomic(path: Path, data: bytes) -> None:
    tmp = path.with_suffix(path.suffix + ".part")
    with open(tmp, "wb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)
    fd = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--out", required=True, type=Path, help="where FIT files go (outside the repo)")
    g = ap.add_mutually_exclusive_group()
    g.add_argument("--days", type=int, default=14, help="look back this many days (default 14)")
    g.add_argument("--since", type=date.fromisoformat, help="first day to fetch, YYYY-MM-DD")
    ap.add_argument("--import", dest="import_bin", help="track-timer binary: import the new files")
    ap.add_argument("--pause", type=float, default=1.0, help="seconds between downloads")
    a = ap.parse_args(argv)

    from garminconnect import Garmin

    client = Garmin()
    try:
        client.login(str(TOKEN_STORE))
    except Exception as exc:  # noqa: BLE001
        sys.exit(f"Garmin auth failed ({exc}); the token in {TOKEN_STORE} is missing or expired.")

    end = date.today()
    start = a.since or end - timedelta(days=a.days)
    acts = client.get_activities_by_date(start.isoformat(), end.isoformat())
    gps = [x for x in acts if x.get("startLatitude") is not None]
    a.out.mkdir(parents=True, exist_ok=True)
    have = {p.name.split("_")[0] for p in a.out.glob("*.fit")}
    todo = [x for x in gps if str(x["activityId"]) not in have]
    print(f"{len(acts)} activities since {start}, {len(gps)} with GPS, {len(todo)} new")

    new: list[Path] = []
    for n, x in enumerate(todo, 1):
        aid = x["activityId"]
        try:
            blob = client.download_activity(aid, dl_fmt=Garmin.ActivityDownloadFormat.ORIGINAL)
            with zipfile.ZipFile(io.BytesIO(blob)) as z:
                for name in z.namelist():
                    if name.lower().endswith(".fit"):
                        p = a.out / f"{aid}_{Path(name).name.split('_', 1)[-1]}"
                        write_atomic(p, z.read(name))
                        new.append(p)
            print(f"[{n}/{len(todo)}] {aid} ok")
        except Exception as exc:  # noqa: BLE001
            print(f"[{n}/{len(todo)}] {aid} failed: {exc}", file=sys.stderr)
        time.sleep(a.pause)

    if a.import_bin and new:
        r = subprocess.run([a.import_bin, "import", *map(str, sorted(new))])
        return r.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())
