#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
src=crates/ui-egui/src

# Colours must live in the token file, not in UI modules.
matches=$(grep -rnE 'Color32::from_[a-z_]+\(' "$src" "$PWD/apps" --include='*.rs' | grep -v "^$src/theme.rs:" || true)
if [ -n "$matches" ]; then
  printf '%s\n' "$matches"
  echo 'raw colour outside crates/ui-egui/src/theme.rs' >&2
  exit 1
fi

# Translations nobody asks for: every key of the Vietnamese catalogue must appear in the source
# (as written, or with its backslashes and quotes escaped in a Rust string).
catalogue=crates/ui-egui/i18n/vi/pho-docs.tsv
unused=$(grep -v '^@' "$catalogue" | cut -f2 | while IFS= read -r key; do
  [ -z "$key" ] && continue
  escaped=$(printf '%s' "$key" | sed 's/\\/\\\\/g; s/"/\\"/g')
  grep -rqF -- "$key" crates/*/src apps/*/src || grep -rqF -- "$escaped" crates/*/src apps/*/src || printf '  %s\n' "$key"
done)
if [ -n "$unused" ]; then
  printf 'unused translation rows in %s:\n%s\n' "$catalogue" "$unused" >&2
  exit 1
fi

python3 -I scripts/check-fonts.py
python3 -I scripts/check-fonts.py --self-test
python3 -I scripts/check-i18n.py
python3 -I scripts/check-icons.py
python3 -I scripts/check-icons.py --self-test

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
# Preserve ordinary Cargo tests for every other workspace package and the
# UI crate's doctests. The UI libtest inventory runs exactly once in bounded
# separate processes so allocator-retained UI memory cannot accumulate across
# the entire suite. The supervisor's real resource limits remain untouched.
cargo test --workspace --exclude pho-docs-ui-egui
cargo test -p pho-docs-ui-egui --doc
python3 -I scripts/test-ui-shards.py
