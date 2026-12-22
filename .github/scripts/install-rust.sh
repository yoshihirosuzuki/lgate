#!/usr/bin/env bash
# Installs the Rust version that `mise.toml` names, with rustfmt and clippy,
# and makes it the default toolchain. The workflows run it on GitHub's
# runners, which come with rustup; on your own computer, use mise instead.
#
# Usage: bash .github/scripts/install-rust.sh
set -euo pipefail

mise_toml="$(dirname "$0")/../../mise.toml"

version=$(sed -n 's/^rust = "\([0-9][0-9.]*\)"$/\1/p' "$mise_toml")
if [ -z "$version" ]; then
  echo "::error file=mise.toml::no line of the form: rust = \"1.2.3\"" >&2
  exit 1
fi

rustup toolchain install "$version" \
  --profile minimal --component rustfmt,clippy --no-self-update --default
rustc --version
