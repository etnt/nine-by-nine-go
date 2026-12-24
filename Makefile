PYTHON ?= python3
CARGO ?= cargo
NODE ?= node

.PHONY: all fmt build test clean

all: test

fmt:
	$(CARGO) fmt --manifest-path engine/Cargo.toml

build:
	$(PYTHON) build.py

test: build
	$(CARGO) fmt --manifest-path engine/Cargo.toml -- --check
	$(CARGO) test --manifest-path engine/Cargo.toml --locked
	$(NODE) tests/wasm_smoke.mjs
	$(NODE) tests/practice_state.mjs
	$(NODE) tests/scenarios_smoke.mjs
	$(NODE) tests/coach_smoke.mjs

clean:
	rm -rf engine/target _site
