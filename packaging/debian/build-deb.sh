#!/usr/bin/env bash
# Stage and build a Debian package for anax from the release binary.
# Needs target/release/anax (cargo build --release -p anax-cli).
# Uses dpkg-deb when present; otherwise leaves the staged tree and says where.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' crates/anax-cli/Cargo.toml | head -1)
ARCH=${ARCH:-amd64}
BIN=${ANAX_BIN:-target/release/anax}
[ -x "$BIN" ] || { echo "missing $BIN: cargo build --release -p anax-cli" >&2; exit 1; }

STAGE=$(mktemp -d "${TMPDIR:-/tmp}/anax-deb-XXXXXX")
mkdir -p "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/doc/anax" \
         "$STAGE/usr/share/bash-completion/completions" \
         "$STAGE/usr/share/zsh/site-functions" \
         "$STAGE/usr/share/fish/vendor_completions.d"
install -m 0755 "$BIN" "$STAGE/usr/bin/anax"
"$STAGE/usr/bin/anax" completions bash > "$STAGE/usr/share/bash-completion/completions/anax"
"$STAGE/usr/bin/anax" completions zsh  > "$STAGE/usr/share/zsh/site-functions/_anax"
"$STAGE/usr/bin/anax" completions fish > "$STAGE/usr/share/fish/vendor_completions.d/anax.fish"
cp README.md "$STAGE/usr/share/doc/anax/README.md"
sed -e "s/^Version:.*/Version: $VERSION/" -e "s/^Architecture:.*/Architecture: $ARCH/" \
    -e "s/^Package:.*/Package: anax/" packaging/debian/control > "$STAGE/DEBIAN/control"
SIZE=$(du -sk "$STAGE/usr" | cut -f1)
echo "Installed-Size: $SIZE" >> "$STAGE/DEBIAN/control"

if command -v dpkg-deb >/dev/null 2>&1; then
  mkdir -p dist
  dpkg-deb --build --root-owner-group "$STAGE" "dist/anax_${VERSION}_${ARCH}.deb"
  echo "wrote dist/anax_${VERSION}_${ARCH}.deb"
else
  echo "dpkg-deb is not installed; staged tree kept at $STAGE"
  echo "on a Debian host: dpkg-deb --build --root-owner-group $STAGE dist/anax_${VERSION}_${ARCH}.deb"
fi
