#!/usr/bin/env bash
# Brings backend-harness/Cargo.lock in line with the product: the contract
# tests then build neocities-client with the same dependency versions the
# product's Cargo.lock ships. Crates only the harness uses keep their locked
# versions.
#
# Run it before `cargo test --locked` on the harness; `live-test` and CI do.
# Without it, a product version bump or a dependency added to or removed from
# the client trips `--locked`. Needs bash, cargo, awk, sort and join.
set -euo pipefail
export LC_ALL=C

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
harness="$root/backend-harness/Cargo.toml"

# Absorbs product-side manifest changes (the client's version, its deps).
cargo update --quiet --workspace --manifest-path "$harness"

# Reads `name version` lines; prints `name@compat-key version`. Versions that
# share a compat key (same major, or same minor below 1.0) are the ones one
# dependency requirement can choose between.
with_key() {
  awk '{
    split($2, v, /[.+-]/)
    key = (v[1] != "0") ? v[1] : (v[2] != "0") ? "0." v[2] : "0.0." v[3]
    print $1 "@" key " " $2
  }' | sort -u
}

# The client's runtime dependencies, at the product's locked versions.
product() {
  cargo tree --locked --quiet --manifest-path "$root/Cargo.toml" \
    -p neocities-client -e normal --prefix none -f '{p}' |
    awk '$1 != "neocities-client" { sub(/^v/, "", $2); print $1, $2 }' | with_key
}

# Every registry crate in the harness lock.
harness_locked() {
  awk -F'"' '
    /^\[\[package\]\]/ { name = ""; version = "" }
    /^name = /         { name = $2 }
    /^version = /      { version = $2 }
    /^source = "registry/ { print name, version }
  ' "$root/backend-harness/Cargo.lock" | with_key
}

# `name harness-version product-version` for each crate that differs.
drift() {
  local wanted
  wanted="$(product)"
  join <(harness_locked) <(echo "$wanted") |
    awk '$2 != $3 { sub(/@.*/, "", $1); print $1, $2, $3 }'
}

# One `--precise` can move other crates, so go again until nothing changes.
for _ in 1 2 3 4 5; do
  list="$(drift)"
  [[ -z "$list" ]] && break
  changed=false
  while read -r name have want; do
    if cargo update --quiet --manifest-path "$harness" \
      -p "$name@$have" --precise "$want" 2>/dev/null; then
      changed=true
    fi
  done <<<"$list"
  $changed || break
done

left="$(drift)"
if [[ -n "$left" ]]; then
  echo "sync-lock: note: the harness's own dependencies need other versions of these (harness, product):" >&2
  while read -r line; do echo "  $line"; done <<<"$left" >&2
fi
