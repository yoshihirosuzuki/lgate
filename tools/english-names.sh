#!/bin/bash
# Prints src/cli/english_names.rs: for each name lgate gives a language, its
# English names, the `Description`s of the IANA Language Subtag Registry.
#
# Usage: tools/english-names.sh <registry> > src/cli/english_names.rs
# where <registry> is a copy of
# https://www.iana.org/assignments/language-subtag-registry/language-subtag-registry
#
# The names lgate gives are the CLD2 language codes turned into primary
# language subtags the way src/cli/language_name.rs does; a test there checks
# that this table has every one of them.
set -euo pipefail
registry=$1
lgate=$(cd "$(dirname "$0")/.." && pwd)

subtags=$(
  sed -n '/^pub static LANGUAGE_TO_CODE/,/^];/p' "$lgate/src/cld2/tables/generated.rs" |
    grep -o '"[^"]*"' | tr -d '"' |
    awk '
      $0 == "" { next }
      $0 == "iw" { print "he"; next }
      $0 == "jw" { print "jv"; next }
      $0 == "bh" { print "bih"; next }
      $0 ~ /^(un|xxx|zzb|zzp|zzh|zze)$/ || $0 ~ /^xx-/ { next }
      { sub(/-.*/, ""); print }
    ' | sort -u
)

file_date=$(sed -n 's/^File-Date: //p' "$registry")

echo "//! The English names of the languages lgate names: the \`Description\`s of"
echo "//! the IANA Language Subtag Registry (File-Date $file_date). Made by"
echo "//! \`tools/english-names.sh\`; make it again rather than editing it."
echo
echo "/// Each name lgate gives a language, but \`und\`, with its English names."
echo "pub(super) const ENGLISH_NAMES: &[(&str, &[&str])] = &["
printf '%s\n' "$subtags" | awk -v registry="$registry" '
  BEGIN {
    RS = "%%"
    while ((getline record < registry) > 0) {
      if (record !~ /\nType: language\n/) continue
      n = split(record, lines, "\n")
      # A long field goes on in lines starting with spaces, folded at a
      # space (RFC 5646, 3.1.1): join them back with one space.
      m = 0
      for (i = 1; i <= n; i++) {
        if (m > 0 && lines[i] ~ /^ /) {
          sub(/^ +/, "", lines[i])
          fields[m] = fields[m] " " lines[i]
        } else {
          fields[++m] = lines[i]
        }
      }
      subtag = ""; names = ""
      for (i = 1; i <= m; i++) {
        if (fields[i] ~ /^Subtag: /) subtag = substr(fields[i], 9)
        if (fields[i] ~ /^Description: /) {
          name = substr(fields[i], 14)
          gsub(/\\/, "\\\\", name); gsub(/"/, "\\\"", name)
          names = names (names == "" ? "" : ", ") "\"" name "\""
        }
      }
      described[subtag] = names
    }
    RS = "\n"
  }
  { printf "    (\"%s\", &[%s]),\n", $0, described[$0] }
'
echo "];"
