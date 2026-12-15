#!/usr/bin/env bash
# Daily backup: consistent DB copy + every raw file, verified, into a new dated folder.
# Keeps the newest 14 daily folders. Never overwrites. Usage: backup-daily.sh <data-dir> <backup-root>
set -euo pipefail
data=${1:?data dir}; root=${2:?backup root}
bin="$(cd "$(dirname "$0")/.." && pwd)/backend/target/release/track-timer"
mkdir -p "$root"
dest="$root/daily-$(date -u +%Y%m%dT%H%M%SZ)"
TT_DATA_DIR="$data" "$bin" backup "$dest"
TT_DATA_DIR="$dest" "$bin" check >/dev/null   # the copy itself must pass the integrity check
ls -1d "$root"/daily-* 2>/dev/null | sort | head -n -14 | xargs -r rm -rf --
echo "backup ok: $dest"
