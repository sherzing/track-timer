#!/usr/bin/env bash
# Pre-commit guard for the PUBLIC repo: blocks ride files, secrets, IPs and private hostnames.
# Scans only what is staged. Bypass for a single false positive: add the line marker `guard:allow`.
# Usage: scripts/guard-commit.sh            (staged files)
#        scripts/guard-commit.sh --files f… (explicit files, used by tests)
set -euo pipefail

fail=0
report() { echo "guard: BLOCKED $1: $2" >&2; fail=1; }

if [[ "${1:-}" == "--files" ]]; then shift; files=("$@")
else mapfile -t files < <(git diff --cached --name-only --diff-filter=ACMR); fi

# 1) Ride / personal data files by extension (synthetic fixtures live in *.synthetic.* and are allowed)
ride_ext='\.(fit|FIT|vbo|VBO|gpx|GPX|tcx|TCX|kml|KML)$'
for f in "${files[@]}"; do
  [[ -z "$f" ]] && continue
  if [[ "$f" =~ $ride_ext && ! "$f" =~ \.synthetic\. ]]; then report "$f" "ride/GPS file (keep it in tests/golden, private repo)"; fi
  if [[ "$f" =~ \.csv$ && ! "$f" =~ \.synthetic\. ]]; then report "$f" "CSV may be a RaceBox export (name synthetic fixtures *.synthetic.csv)"; fi
  if [[ "$f" =~ (^|/)(\.env|.*\.pem|.*\.key|id_rsa.*)$ && ! "$f" =~ \.env\.example$ ]]; then report "$f" "secret file"; fi
done

# 2) Content patterns in text files
patterns=(
  'secret|-----BEGIN [A-Z ]*PRIVATE KEY-----'
  'secret|AKIA[0-9A-Z]{16}'
  'secret|sk-ant-[A-Za-z0-9_-]{10,}'
  'secret|gh[pousr]_[A-Za-z0-9]{30,}'
  'secret|lin_api_[A-Za-z0-9]{20,}'
  'secret|xox[baprs]-[A-Za-z0-9-]{10,}'
  'secret|(api[_-]?key|secret|token|password)[A-Za-z_]*["'"'"' ]*[:=] *["'"'"'][A-Za-z0-9+/_=-]{16,}["'"'"']'
  'hostname|[a-z0-9-]+\.tail[0-9a-f]+\.ts\.net'
  'IP address|(^|[^0-9.])((25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])\.){3}(25[0-5]|2[0-4][0-9]|1?[0-9]?[0-9])([^0-9.]|$)'
)
# IPs that are fine to commit: loopback, any, documentation ranges, version-like in lockfiles handled by skip list
ip_allow='^(127\.|0\.0\.0\.0|192\.0\.2\.|198\.51\.100\.|203\.0\.113\.|255\.255\.)'
skip_content='(\.lock$|^Cargo\.lock$|pubspec\.lock$|\.png$|\.jpg$|\.ico$|\.woff2?$|^scripts/guard-commit\.sh$|^tests/guard/|^\.beads/)'

for f in "${files[@]}"; do
  [[ -z "$f" || ! -f "$f" ]] && continue
  [[ "$f" =~ $skip_content ]] && continue
  grep -Iq . "$f" 2>/dev/null || continue   # binary
  for p in "${patterns[@]}"; do
    kind=${p%%|*}; re=${p#*|}
    while IFS= read -r hit; do
      line=${hit#*:}; [[ "$line" == *guard:allow* ]] && continue
      if [[ "$kind" == "IP address" ]]; then
        ip=$(grep -oE '([0-9]{1,3}\.){3}[0-9]{1,3}' <<<"$line" | head -1)
        [[ "$ip" =~ $ip_allow ]] && continue
      fi
      report "$f:${hit%%:*}" "$kind"
    done < <(grep -nEi -- "$re" "$f" 2>/dev/null || true)
  done
done

if (( fail )); then
  echo "guard: commit blocked. Move the data out of the repo, or mark a false positive with 'guard:allow' on that line." >&2
  exit 1
fi
