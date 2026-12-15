# One check command for the whole repo (named in AGENTS.md). Toolchains: backend/rust-toolchain.toml, .fvmrc.
FLUTTER ?= fvm flutter
.PHONY: check check-rust check-app check-guard build-web run test-golden

check: check-guard check-rust check-app ## everything CI would run

check-guard:
	tests/guard/test_guard.sh

check-rust:
	cd backend && cargo fmt --all -- --check
	cd backend && cargo clippy --all-targets -q -- -D warnings
	cd backend && cargo test -q

check-app:
	cd app && $(FLUTTER) analyze
	cd app && $(FLUTTER) test

build-web: ## Flutter web build served by the Rust binary
	cd app && $(FLUTTER) build web --release

run: build-web ## local dev run on :8787
	cd backend && cargo run --release --bin track-timer -- serve

test-golden: ## accuracy report on the private golden rides (skips if tests/golden has no rides)
	cd backend && cargo run --release --bin track-timer -- golden ../tests/golden ../reports/golden.md
