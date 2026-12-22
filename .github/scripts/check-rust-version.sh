#!/usr/bin/env bash
# Checks that every place that names the Rust version names the same
# major.minor: `rust` in mise.toml, which development and CI build with,
# `rust-version` in Cargo.toml, and the install section of README.md.
#
# Usage: bash .github/scripts/check-rust-version.sh
set -euo pipefail

cd "$(dirname "$0")/../.."

# Prints the major.minor that the sed expression $2 finds in the file $1.
# Not finding exactly one is a failure: the line was reworded or repeated.
major_minor() {
  local found
  found=$(sed -n -E "$2" "$1")
  if [ "$(grep -c . <<< "$found")" -ne 1 ]; then
    echo "::error file=$1::expected one line that names the Rust version, found: ${found:-none}" >&2
    return 1
  fi
  echo "$found"
}

mise=$(major_minor mise.toml 's/^rust = "([0-9]+\.[0-9]+)(\.[0-9]+)?"$/\1/p')
cargo=$(major_minor Cargo.toml 's/^rust-version = "([0-9]+\.[0-9]+)(\.[0-9]+)?"$/\1/p')
readme=$(major_minor README.md 's/^Rust ([0-9]+\.[0-9]+) 以降が必要です.*$/\1/p')

echo "mise.toml: $mise"
echo "Cargo.toml: $cargo"
echo "README.md: $readme"
if [ "$mise" != "$cargo" ] || [ "$mise" != "$readme" ]; then
  echo "::error::These files name different Rust versions; make them name the same major.minor." >&2
  exit 1
fi
