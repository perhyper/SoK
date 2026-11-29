#!/bin/sh
# Install a complete, platform-specific stable release without requiring Rust.
set -eu
repository="${SOK_REPOSITORY:-perhyper/SoK}"
release=""
source_ref="${SOK_REF:-}"
force=""
source_mode=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --source) source_mode=1; shift ;;
    --ref) [ "$#" -ge 2 ] || exit 2; source_ref="$2"; source_mode=1; shift 2 ;;
    --release) [ "$#" -ge 2 ] || exit 2; release="$2"; shift 2 ;;
    --force) force=--force; shift ;;
    -h|--help)
      printf '%s\n' 'Usage: install.sh [--release vX.Y.Z] [--force] | [--source] [--ref REF]' \
        'Default: latest stable binary release. --release pins that version.' \
        '--source/--ref builds with Cargo. --force replaces edited or legacy installs.'
      exit 0 ;;
    *) printf 'Unknown argument: %s\n' "$1" >&2; exit 2 ;;
  esac
done
case "$repository" in *[!a-zA-Z0-9._/-]*|/*|*..*) echo 'Invalid repository' >&2; exit 2 ;; esac
[ -z "$source_ref" ] || source_mode=1
[ -z "$release" ] || [ -z "$source_mode" ] || { echo 'Choose --release or --source/--ref' >&2; exit 2; }
tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/sok-bootstrap.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT
trap 'exit 1' HUP INT TERM
if [ -n "$source_mode" ]; then
  # A local checkout uses its own helper; curl-piped installs fetch the helper.
  script_dir="$(CDPATH= cd "$(dirname "$0")" 2>/dev/null && pwd)"
  helper="$script_dir/scripts/install-source.sh"
  if [ ! -f "$helper" ]; then
    helper="$tmp_dir/install-source.sh"
    curl -fsSL --retry 3 --connect-timeout 15 --max-time 120 \
      "https://raw.githubusercontent.com/$repository/main/scripts/install-source.sh" -o "$helper"
  fi
  set -- --ref "${source_ref:-main}"
  [ -z "$force" ] || set -- "$@" "$force"
  sh "$helper" "$@"
  exit 0
fi
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  *) echo 'No binary for this platform; use --source with a Rust toolchain.' >&2; exit 1 ;;
esac
base_url="https://github.com/$repository/releases"
pinned="$release"
if [ -z "$release" ]; then
  latest_url="$(curl -fsSL --retry 3 --connect-timeout 15 --max-time 60 -o /dev/null -w '%{url_effective}' "$base_url/latest")"
  release="${latest_url##*/}"
fi
printf '%s\n' "$release" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$' || { echo 'Invalid release tag' >&2; exit 1; }
asset="sok-$release-$target.tar.gz"
for suffix in '' .sha256; do
  curl -fsSL --retry 3 --connect-timeout 15 --max-time 180 \
    "$base_url/download/$release/$asset$suffix" -o "$tmp_dir/$asset$suffix" || {
      echo "Release $release has no complete bundle for $target. Use --source or select a newer release." >&2; exit 1;
    }
done
expected="$(awk 'NR == 1 {print $1}' "$tmp_dir/$asset.sha256")"
if command -v shasum >/dev/null 2>&1; then
  actual="$(shasum -a 256 "$tmp_dir/$asset" | awk '{print $1}')"
else
  actual="$(sha256sum "$tmp_dir/$asset" | awk '{print $1}')"
fi
[ "$expected" = "$actual" ] || { echo 'Archive checksum mismatch' >&2; exit 1; }
# Bootstrap only the CLI. It performs bounded, traversal-safe extraction itself.
tar -xOzf "$tmp_dir/$asset" structure-of-knowledge/bin/sok > "$tmp_dir/sok"
chmod 0755 "$tmp_dir/sok"
set -- distribution bootstrap --archive "$tmp_dir/$asset" --expected-release "$release"
[ -z "$pinned" ] || set -- "$@" --release "$pinned"
[ -z "$force" ] || set -- "$@" "$force"
"$tmp_dir/sok" "$@"
