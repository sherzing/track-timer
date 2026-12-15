# ADR 002 — Flutter app + Rust API + SQLite (supersedes ADR 001)
status: accepted 2026-12-15 (D-14..D-17), bead tt-4p4

**Context.** You want a native app later, a Rust backend, and no database server to run. Sources are Garmin (auto-sync, all GPS activity types) and the RaceBox Mini S (file). The service runs on a public cloud host.

**Decision.**
- **Client: Flutter**, one codebase. Slice 1 ships the Flutter web build as an installable PWA. Native iOS/Android builds of the same code come later (live Bluetooth needs them).
- **Backend: Rust** (axum). FIT files are parsed with `fitparser`. The unofficial Garmin Connect SSO/OAuth login (MFA included) is **ported to Rust and maintained by us**, because no Rust library exists.
- **Storage: SQLite**, embedded in the binary as one file: no DB server, backups via Litestream or a file copy. GPS points are stored per ride as a compressed blob, and everything else (riders, tracks, laps, PBs) as relational tables.

**Alternatives rejected.** Postgres: a server to run. NoSQL (MongoDB: a server to run; embedded redb/SurrealDB: PB and history queries would be hand-built as indexes). A Python `garth` sidecar for the Garmin login: kept as the fallback if the Rust port fails (see the spec's stop rules).

**Consequences.**
- We own a reverse-engineered login that Garmin can break at any time. FIT upload stays as the fallback path.
- SQLite means one writer, which is fine for one family. Scaling to many users would need a rethink.
- Flutter web is heavier than a plain PWA on first load. It's acceptable here, and it avoids writing the UI twice.
