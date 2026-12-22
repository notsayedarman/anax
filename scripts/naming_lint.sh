#!/usr/bin/env bash
# Naming lint: the banned-word floor from docs/GLOSSARY.md.
# Checks public Rust declarations only; local variables are out of scope.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

DECLS=$(grep -rhoE 'pub (struct|enum|trait|type) [A-Za-z0-9_]+' crates/*/src crates/*/tests 2>/dev/null \
  | awk '{print $3}' | sort -u)
COUNT=$(printf '%s\n' "$DECLS" | grep -c . || true)

BANNED='(Manager|Helper|Util|Utils|Handler|Processor|Info|Noop|NextGen|Impl)$'
BAD=$(printf '%s\n' "$DECLS" | grep -E "$BANNED" || true)
IPREFIX=$(grep -rhoE 'pub trait I[A-Z][A-Za-z0-9_]+' crates/*/src 2>/dev/null || true)

STATUS=0
if [ -n "$BAD" ]; then
  echo "banned words in public names:" >&2
  echo "$BAD" >&2
  STATUS=1
fi
if [ -n "$IPREFIX" ]; then
  echo "I-prefixed traits:" >&2
  echo "$IPREFIX" >&2
  STATUS=1
fi
if [ "$STATUS" -eq 0 ]; then
  echo "naming lint: clean ($COUNT public declarations checked)"
fi
exit "$STATUS"
