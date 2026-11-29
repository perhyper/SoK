#!/bin/sh
set -eu
root="$(CDPATH= cd "$(dirname "$0")/.." && pwd)"
cli="$root/cli/target/release/sok"
version="$("$cli" --version | awk '{print $2}')"
test_root="$(mktemp -d "${TMPDIR:-/tmp}/sok-binary-test.XXXXXX")"
trap 'rm -rf "$test_root"' EXIT
trap 'exit 1' HUP INT TERM

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  *) echo 'Binary bootstrap test has no release target for this host'; exit 0 ;;
esac
asset="sok-v$version-$target.tar.gz"
mkdir -p "$test_root/assets" "$test_root/tools"
"$cli" distribution package --root "$root" --binary "$cli" \
  --commit bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb --output "$test_root/assets/$asset"

# Exercise the actual shell bootstrap against local release fixtures, without
# adding a production setting that disables HTTPS or checksum verification.
cat > "$test_root/tools/curl" <<'SH'
#!/bin/sh
set -eu
out=''
url=''
while [ "$#" -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift 2 ;;
    --retry|--connect-timeout|--max-time|-w) shift 2 ;;
    https://*) url="$1"; shift ;;
    *) shift ;;
  esac
done
case "$url" in
  */releases/latest) printf 'https://github.com/perhyper/SoK/releases/tag/v%s' "$TEST_SOK_VERSION" ;;
  */releases/download/*) cp "$TEST_SOK_ASSETS/${url##*/}" "$out" ;;
  *) echo 'Unexpected bootstrap request' >&2; exit 1 ;;
esac
SH
chmod 0755 "$test_root/tools/curl"
export TEST_SOK_ASSETS="$test_root/assets" TEST_SOK_VERSION="$version"
export PATH="$test_root/tools:$PATH" CODEX_HOME="$test_root/codex home"
installed="$CODEX_HOME/skills/structure-of-knowledge"

sh "$root/install.sh"
test "$("$installed/bin/sok" --version)" = "sok $version (rust)"
"$cli" distribution verify --bundle-dir "$installed"
grep -q '"channel": "stable"' "$installed/.sok-install.json"
test ! -e "$installed/Cargo.toml"
test ! -e "$installed/src"
test ! -e "$installed/target"

printf 'Synthetic local edit\n' >> "$installed/SKILL.md"
if sh "$root/install.sh" > "$test_root/error" 2>&1; then
  echo 'Installer overwrote edited files without --force' >&2; exit 1
fi
grep -q 'local changes' "$test_root/error"
sh "$root/install.sh" --force --release "v$version"
grep -q '"channel": "pinned"' "$installed/.sok-install.json"
grep -q 'Synthetic local edit' "$CODEX_HOME/skills/.structure-of-knowledge.previous/SKILL.md"
"$installed/bin/sok" update --check | grep 'installation is pinned'

# Returning to stable is explicit, and a failed download preserves that copy.
sh "$root/install.sh"
grep -q '"channel": "stable"' "$installed/.sok-install.json"
cp "$installed/.sok-install.json" "$test_root/receipt-before"
printf 'corruption' >> "$test_root/assets/$asset"
if sh "$root/install.sh" > "$test_root/error" 2>&1; then
  echo 'Installer accepted a corrupt download' >&2; exit 1
fi
grep -q 'checksum mismatch' "$test_root/error"
cmp "$test_root/receipt-before" "$installed/.sok-install.json"
"$cli" distribution verify --bundle-dir "$installed"

echo 'Binary bootstrap integration test passed.'
