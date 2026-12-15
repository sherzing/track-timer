# ADR 001 — PWA + Python API + Postgres on a public cloud host
status: superseded by ADR 002 on 2026-12-15 (was: accepted (assumed) 2026-12-15)

**Context.** It has to work on iPhone and Android phones plus the web. Sources: Garmin (auto-sync) and RaceBox Mini S (file). The family isn't on Tailscale.
**Decision.** One installable PWA frontend (TypeScript) and a Python FastAPI backend with Postgres on a public cloud host.
Python is used because the Garmin Connect client (`garth`/`garminconnect`) and the FIT tooling are most mature there.
**Consequences.** There's no native app, so no live Bluetooth from iPhone (RaceBox comes in by file). Android Web Bluetooth is possible later.
The service is public, so it needs a hardened login, HTTPS, and token encryption (security review before the first deploy).
Reversing it (going native or changing the backend language) would mean rewriting the client or the ingest layer.
