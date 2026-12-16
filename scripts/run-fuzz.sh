#!/usr/bin/env bash
# Run one fuzz target against the tracked seeds plus the accumulating corpus.
#
# Usage: scripts/run-fuzz.sh <target> <seconds> <max-len>
#
# Runs from the repository root because cargo-fuzz resolves fuzz/Cargo.toml there.
# libFuzzer writes to the first corpus directory; fuzz/seeds stays read-only.
# cargo-fuzz needs nightly, selected explicitly because rust-toolchain.toml pins 1.98.0.
set -euo pipefail

target="${1:?usage: run-fuzz.sh <target> <seconds> <max-len>}"
seconds="${2:?usage: run-fuzz.sh <target> <seconds> <max-len>}"
max_len="${3:?usage: run-fuzz.sh <target> <seconds> <max-len>}"

if [[ ! "$target" =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]]; then echo "invalid fuzz target name: $target" >&2; exit 2; fi
if [[ ! "$seconds" =~ ^[0-9]+$ ]]; then echo "invalid fuzz seconds: $seconds" >&2; exit 2; fi
if [[ ! "$max_len" =~ ^[0-9]+$ ]]; then echo "invalid fuzz max-len: $max_len" >&2; exit 2; fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

seeds="fuzz/seeds/$target"
corpus="fuzz/corpus/$target"
dictionary="fuzz/dictionaries/formats.dict"
if [[ -f "fuzz/dictionaries/$target.dict" ]]; then
  dictionary="fuzz/dictionaries/$target.dict"
fi

if [[ ! -d "$seeds" ]]; then
  echo "no seed directory for target '$target' at $seeds" >&2
  exit 1
fi
mkdir -p "$corpus"

cargo "+${OCCLUVIEW_FUZZ_TOOLCHAIN:-nightly}" fuzz run "$target" "$corpus" "$seeds" -- \
  "-max_total_time=$seconds" \
  "-max_len=$max_len" \
  "-dict=$dictionary"
