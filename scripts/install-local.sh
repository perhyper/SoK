#!/bin/sh
set -eu
root="$(CDPATH= cd "$(dirname "$0")/.." && pwd)"
tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/sok-local.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT
cli="$root/cli/target/release/sok"
commit="$(git -C "$root" rev-parse HEAD)"
"$cli" distribution package --root "$root" --binary "$cli" --commit "$commit" --output "$tmp_dir/bundle.tar.gz"
"$cli" distribution bootstrap --archive "$tmp_dir/bundle.tar.gz" --source-ref local "$@"
