#!/usr/bin/env bash
# Universal installer for Anax.
#
# Builds the CLI, installs the `anax` binary, initializes the configuration and
# reports readiness. No sudo, no system changes: everything lands under the
# user's prefix and XDG directories.
#
# Usage:
#   scripts/install.sh                 # install into ~/.local/bin
#   scripts/install.sh --prefix DIR    # install elsewhere
#   scripts/install.sh --no-build      # use an existing target/release/anax
#   scripts/install.sh --no-doctor     # skip the readiness report
#   scripts/install.sh --completions   # also install shell completion
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="${ANAX_PREFIX:-$HOME/.local/bin}"
BUILD=1
DOCTOR=1
COMPLETIONS=0

while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) PREFIX="${2:?--prefix needs a directory}"; shift 2 ;;
    --no-build) BUILD=0; shift ;;
    --no-doctor) DOCTOR=0; shift ;;
    --completions) COMPLETIONS=1; shift ;;
    -h|--help) sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

say() { printf '\n== %s ==\n' "$1"; }

say "prerequisites"
for tool in cargo rustc; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "missing $tool: install the Rust toolchain first (https://rustup.rs)" >&2
    exit 1
  fi
done
echo "cargo $(cargo --version | cut -d' ' -f2), rustc $(rustc --version | cut -d' ' -f2)"
command -v git >/dev/null || echo "note: git not found (only needed for development)"
command -v uv >/dev/null || echo "note: uv not found (only needed for MiniGrid commands)"
if [ ! -x "$ROOT/tools/llama.cpp/build/bin/llama-cli" ]; then
  echo "note: no local llama.cpp build; 'anax doctor' will report what is missing"
fi

if [ "$BUILD" -eq 1 ]; then
  say "build"
  cargo build --release -p anax-cli --manifest-path "$ROOT/Cargo.toml"
fi

BIN="$ROOT/target/release/anax"
[ -x "$BIN" ] || { echo "missing $BIN (run without --no-build)" >&2; exit 1; }

say "install"
mkdir -p "$PREFIX"
install -m 0755 "$BIN" "$PREFIX/anax"
echo "$PREFIX/anax"

say "configure"
if "$PREFIX/anax" config path >/dev/null 2>&1 && [ -f "$("$PREFIX/anax" config path)" ]; then
  echo "config exists, left untouched: $("$PREFIX/anax" config path)"
else
  "$PREFIX/anax" init
fi

if [ "$COMPLETIONS" -eq 1 ]; then
  say "completions"
  SHELL_NAME="${SHELL##*/}"
  case "$SHELL_NAME" in
    bash) DIR="$HOME/.local/share/bash-completion/completions"; FILE="$DIR/anax" ;;
    zsh)  DIR="$HOME/.zsh/completions"; FILE="$DIR/_anax" ;;
    fish) DIR="$HOME/.config/fish/completions"; FILE="$DIR/anax.fish" ;;
    *)    DIR=""; FILE="" ;;
  esac
  if [ -n "$DIR" ]; then
    mkdir -p "$DIR"
    "$PREFIX/anax" completions "$SHELL_NAME" > "$FILE"
    echo "$FILE"
    [ "$SHELL_NAME" = "zsh" ] && echo "zsh: add  fpath+=($DIR)  to ~/.zshrc before compinit"
  else
    echo "unknown shell '$SHELL_NAME'; run: anax completions <bash|zsh|fish>"
  fi
fi

if [ "$DOCTOR" -eq 1 ]; then
  say "readiness"
  "$PREFIX/anax" doctor
fi

say "next"
case ":$PATH:" in
  *":$PREFIX:"*) ;;
  *) echo "add to PATH:  export PATH=\"$PREFIX:\$PATH\"" ;;
esac
echo "anax --help          command tree"
echo "anax engine start    engine daemon for stateful commands"
echo "anax shell           interactive shell"
echo "anax setup api       bind an OpenAI-compatible endpoint"
echo "anax completions <bash|zsh|fish>   shell completion script"
echo "docs: $ROOT/README.md"
