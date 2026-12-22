default:
    @just --list

# The check for cargo-audit comes first, so that a missing tool shows before
# the build and the tests rather than after them.

# Format check, lint, tests and advisory scan: run this before a pull request.
check: _require-cargo-audit fmt-check lint test audit

# Verify formatting.
fmt-check:
    cargo fmt --all --check

# Apply formatting.
fmt:
    cargo fmt --all

# Run clippy on the workspace; warnings are errors.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Run the test suite.
test:
    cargo test --workspace --locked

# In CI the scan is a daily job (audit.yml), not a check on pull requests, so
# `just check` is what shows an advisory while a change is being made. It
# downloads the advisory database on every run.

# Scan the dependencies against RustSec; needs cargo-audit and a network.
audit: _require-cargo-audit
    cargo audit --deny warnings

_require-cargo-audit:
    @command -v cargo-audit >/dev/null || { echo "cargo-audit not found; install it with: cargo install cargo-audit --locked"; exit 1; }
