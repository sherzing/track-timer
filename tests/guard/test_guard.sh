#!/usr/bin/env bash
# Tests for scripts/guard-commit.sh: each bad sample must be blocked, the good one must pass.
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd); g="$root/scripts/guard-commit.sh"
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT; cd "$t"
pass=0; failn=0
expect() { # expect block|pass file
  if "$g" --files "$2" >/dev/null 2>&1; then got=pass; else got=block; fi
  if [[ "$got" == "$1" ]]; then pass=$((pass+1)); else echo "FAIL: $2 expected $1 got $got"; failn=$((failn+1)); fi
}
printf 'x' > ride.fit;                      expect block ride.fit
printf 'x' > track.synthetic.fit;           expect pass  track.synthetic.fit
printf 't,lat\n' > session.csv;             expect block session.csv
printf 'host = "10.1.2.3"\n' > a.toml;      expect block a.toml
printf 'bind 127.0.0.1:8080\n' > b.toml;    expect pass  b.toml
printf 'url=lxbox.tail1234ab.ts.net\n' > c.env.txt; expect block c.env.txt
printf 'key = "AKIAABCDEFGHIJKLMNOP"\n' > d.rs; expect block d.rs
printf 'api_key = "abcdefghijklmnop1234"\n' > e.py; expect block e.py
printf 'api_key = "abcdefghijklmnop1234" # guard:allow\n' > f.py; expect pass f.py
printf 'version 1.2.3.4 docs 192.0.2.10\n' > g.md; expect block g.md
printf 'fn main() {}\n' > h.rs;             expect pass h.rs
echo "guard tests: $pass passed, $failn failed"; exit $(( failn > 0 ))
