# Decided

_Every decision, newest first. Format: `D-<n> <date> [me|data:src|assumed|inferred] <decision> — <why> (bead <id>)`_

- D-25 2026-12-18 [assumed] Rides imported before any rider exists have no rider (shown as "no rider", no crash); the first rider added takes the Garmin ones, RaceBox ones stay unassigned — found when 153 real Garmin rides were imported before riders were set up (bead tt-ctx)
- D-24 2026-12-15 [me] Slice 01 split: Garmin Rust auto-sync + track merge/split/archive move to slice 02 (tt-1rj); slice 01 takes Garmin via .fit upload. Try-it on this machine via Tailscale until the security review allows a cloud deploy (bead tt-4p4)
- D-23 2026-12-15 [me] Start/finish line is a gate across the track width (4–5 m MX) plus GPS margin; tolerances tuned on your Garmin golden rides via reports/golden.md [assumed: 20 m default gate for 1 Hz] (bead tt-4p4)
- D-22 2026-12-15 [me] Data safety is a hard requirement: raw files byte-for-byte write-once with SHA-256, atomic imports, read-only to Garmin, trash instead of delete, backups + tested restore, daily integrity check [assumed: the concrete mechanisms] (bead tt-4p4)
- D-21 2026-12-15 [me] Tracks get a type (circuit, motocross, supercross, enduro/desert, running track, pump track, other), independent of kind, so tracks stay distinguishable with more users (bead tt-4p4)
- D-20 2026-12-15 [me] Tracks are detected once from a session and stored, versioned per venue with a label (e.g. DMX season 26/27) and a kind (permanent/season/one-off); matched by loop shape, not just geofence [assumed: shape tolerance 5 m / 5 %, merge/split overrides] (bead tt-4p4)
- D-19 2026-12-15 [me] Any Garmin ride can be reassigned on its own; default goes to the current watch wearer (switchable, e.g. lent to a kid) [assumed: the 'watch wearer' switch] (bead tt-4p4)
- D-18 2026-12-15 [me] Activities: generic model now (activity type per ride, all Garmin GPS types synced, laps for any loop with per-activity profiles), MX focus; best efforts/segments for non-loop rides in a later slice (bead tt-4p4)
- D-17 2026-12-15 [me] Track entry/exit is a judgement call (parking-lot start, joining mid-loop): solved by geometry (track zone = repeated passes) + confidence score + one-tap confirm remembered per track; no LLM (bead tt-4p4)
- D-16 2026-12-15 [me] Garmin Connect login ported to Rust (no Python sidecar); if it takes > ~2 days or keeps breaking, ship FIT upload only and decide again (bead tt-4p4)
- D-15 2026-12-15 [me] Storage SQLite (embedded, no DB server), chosen over NoSQL because the data is relational; supersedes Postgres in D-9 (ADR 002, bead tt-4p4)
- D-14 2026-12-15 [me] Backend Rust (axum) instead of Python; client Flutter (web/PWA build in slice 1, native later from the same code) [assumed: Flutter from day one rather than a TS PWA first]; supersedes D-9 (ADR 002, bead tt-4p4)
- D-13 2026-12-15 [me] Rider attaches per lap (ride has a default): a kid can wear the watch, or a parent rides behind a kid and those laps go to the kid. Lap/moto-level assignment, not ride splitting [assumed] (bead tt-4p4)
- D-12 2026-12-15 [me] Repo public, MIT licence (confirmed by you 2026-12-15); beads + golden rides in separate private repos; noreply commit author (bead tt-4xs)
- D-11 2026-12-15 [me] No references to third-party lap-timer products in docs, beads or Linear; describe the problem generically
- D-10 2026-12-15 [me] Project renamed mx-track → **track-timer** (Linear project, bead prefix `tt-`, docs; local folder rename after this session)
- D-9 2026-12-15 [assumed] Stack: PWA (TS) + Python FastAPI + Postgres; see ADR 001 — Garmin/FIT tooling is most mature in Python
- D-8 2026-12-15 [me] Linear: new project `mx-track` in team SVE (renamed, see D-10)
- D-7 2026-12-15 [me] One family account; kids are riders, not users
- D-6 2026-12-15 [me] Public cloud host (not Tailscale) → track: full, security review before first deploy
- D-5 2026-12-15 [me] Garmin auto-sync in slice 1 via unofficial Connect login; server keeps only the encrypted refresh token (ToS risk accepted)
- D-4 2026-12-15 [me] Slice 1 = core loop: import → auto track + start/finish → laps, best/theoretical best, map, rider per ride, history. RaceBox = Mini S, file import; phones = iPhone + Android

- D-3 2026-12-14 [me] Linear setup deferred to the first standard work item (bead mx-track-1ze)
- D-2 2026-12-14 [me] Product docs stay stubs until the first slice's grill defines what mx-track is (bead mx-track-1ze)
- D-1 2026-12-14 [me] Push policy `auto`: trunk-based, commit + push per closed bead after gates pass (bead mx-track-1ze)
