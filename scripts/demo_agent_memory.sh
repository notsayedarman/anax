#!/usr/bin/env bash
# Persistent memory for a local coding agent, recorded end to end.
#
# Session 1 writes notes and learns a text method into one Mind Image.
# Session 2 (a fresh shell) recalls the note and applies the method with the
# source dataset deleted. Fails if either memory is missing.
#
# Writes reports/use-case-<timestamp>/{protocol.txt,session.raw,session.txt}.
#
# Usage: scripts/demo_agent_memory.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build -q -p anax-cli
BIN="$ROOT/target/debug/anax"
STAMP=$(date +%Y%m%d-%H%M%S)
OUT="$ROOT/reports/use-case-$STAMP"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/anax-memory-XXXXXX")"
mkdir -p "$OUT"

cat > "$OUT/session.sh" <<'EOS'
#!/usr/bin/env bash
set -euo pipefail
BIN="$1"; WORK="$2"
cd "$WORK"
run() { echo "\$ $*"; "$@"; echo; }
run "$BIN" image init project.anax
echo '# --- session 1: the agent learns ---'
run "$BIN" memory remember --image project.anax --text "the build needs llama.cpp for the KV tests" --tag build
run "$BIN" memory remember --image project.anax --text "text methods live in methods/text"
python3 - <<'PY'
rows = [f"item-{i}\t{i}!" for i in range(12)]
open("examples.tsv", "w").write("\n".join(rows) + "\n")
PY
run "$BIN" assimilate-text --dataset examples.tsv --image project.anax
echo '# --- session 2: a fresh shell, no chat history ---'
run "$BIN" memory recall --image project.anax --query build
echo '$ rm examples.tsv'; rm examples.tsv
run "$BIN" apply-text --image project.anax --input item-42
run "$BIN" image verify project.anax
EOS
chmod +x "$OUT/session.sh"

{
  echo "use case: persistent memory for a local coding agent"
  echo "date: $(date -Is)"
  echo "host: $(uname -srm), $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
  echo "binary: $BIN ($("$BIN" --version))"
  echo "workspace: $WORK"
  echo "protocol: script(1) PTY; every anax call is a separate process; the second block starts with no chat history"
  echo "claim under test: a note and a learned method survive the session and answer in the next one"
} > "$OUT/protocol.txt"

script -qec "bash '$OUT/session.sh' '$BIN' '$WORK'" "$OUT/session.raw" >/dev/null
sed -r 's/\x1B\[[0-9;?]*[a-zA-Z]//g; s/\r$//' "$OUT/session.raw" > "$OUT/session.txt"

missing=0
grep -q "the build needs llama.cpp" "$OUT/session.txt" || { echo "MISSING recalled note" >&2; missing=1; }
grep -qE '^42!$' "$OUT/session.txt" || { echo "MISSING learned answer" >&2; missing=1; }
grep -q "PASS identity and routing identical after reload" "$OUT/session.txt" || { echo "MISSING verify" >&2; missing=1; }
[ "$missing" -eq 0 ] || { echo "use-case run incomplete: $OUT" >&2; exit 1; }
echo "PASS: use-case recorded at $OUT"
