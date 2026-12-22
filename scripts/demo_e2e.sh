#!/usr/bin/env bash
# Recorded end-to-end demonstration of the XenArchy CLI.
#
# Shows, in one uninterrupted PTY capture:
#   image init -> assimilate -> ask -> remove the source -> ask again
#   -> reload verify -> engine daemon image open and branch fork
#   -> keygen -> sign -> trusted verify
#
# Writes reports/demo-e2e-<timestamp>/{protocol.txt,terminal.raw,terminal.txt}
# and exits nonzero if a required moment is missing from the transcript.
#
# Usage: scripts/demo_e2e.sh   (Linux; needs `script` and a built CLI)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
cargo build -q -p xenarch-cli
BIN="$ROOT/target/debug/xenarch"
STAMP=$(date +%Y%m%d-%H%M%S)
OUT="$ROOT/reports/demo-e2e-$STAMP"
WORK="/tmp/opencode/xenarchy-demo-$STAMP"
mkdir -p "$OUT" "$WORK"

cat > "$OUT/commands.sh" <<'EOS'
#!/usr/bin/env bash
set -euo pipefail
BIN="$1"; WORK="$2"
cd "$WORK"
run() { echo "\$ $*"; "$@"; echo; }
run "$BIN" --version
run "$BIN" image init demo.mosaic
python3 - <<'PY'
rows = ["x,y,out"] + [f"{x},{y},{x+y}" for x in range(6) for y in range(5)]
open("arith.csv", "w").write("\n".join(rows) + "\n")
PY
run head -3 arith.csv
run "$BIN" assimilate --dataset arith.csv --image demo.mosaic
run "$BIN" ask --image demo.mosaic --inputs 3,9
echo '$ mv arith.csv arith.csv.gone'; mv arith.csv arith.csv.gone
echo '$ test -e arith.csv && echo present || echo "arith.csv: absent"'
test -e arith.csv && echo present || echo "arith.csv: absent"
echo
run "$BIN" ask --image demo.mosaic --inputs 7,8
run "$BIN" image verify demo.mosaic
run "$BIN" engine start
run "$BIN" runtime image open demo.mosaic
run "$BIN" runtime branch fork demo-branch
run "$BIN" runtime branch list
run "$BIN" engine stop
run "$BIN" image keygen --out keys --force
run "$BIN" image sign demo.mosaic --key keys/mind.key
run "$BIN" image verify demo.mosaic --pubkey keys/mind.pub
EOS
chmod +x "$OUT/commands.sh"

{
  echo "demo: end-to-end Mind Image lifecycle (CLI-native)"
  echo "date: $(date -Is)"
  echo "host: $(uname -srm) / $(grep -m1 'model name' /proc/cpuinfo | cut -d: -f2- | xargs)"
  echo "gpu: $(nvidia-smi --query-gpu=name,memory.total --format=csv,noheader 2>/dev/null || echo none)"
  echo "binary: $BIN ($(stat -c%s "$BIN") bytes)"
  echo "workspace: $WORK"
  echo "model: models/granite-4.0-h-1b-Q4_K_M.gguf - used only by sense/plan paths; this demo is method memory"
  echo "protocol: script(1) PTY capture; commands are echoed; the source is removed before the final ask"
  echo "claim under test: a verified method answers after its source is deleted, and the image reloads with identical identity and routing"
} > "$OUT/protocol.txt"

script -qec "bash '$OUT/commands.sh' '$BIN' '$WORK'" "$OUT/terminal.raw" >/dev/null
sed -r 's/\x1B\[[0-9;?]*[a-zA-Z]//g; s/\r$//' "$OUT/terminal.raw" > "$OUT/terminal.txt"

missing=0
for needle in "arith.csv: absent" "PASS identity and routing identical after reload" "signature: TRUSTED"; do
  if grep -q "$needle" "$OUT/terminal.txt"; then
    echo "ok: $needle"
  else
    echo "MISSING: $needle" >&2
    missing=1
  fi
done
for answer in "^12$" "^15$"; do
  grep -qE "$answer" "$OUT/terminal.txt" || { echo "MISSING answer $answer" >&2; missing=1; }
done
[ "$missing" -eq 0 ] || { echo "demo incomplete: $OUT" >&2; exit 1; }
echo "PASS: demo recorded at $OUT"
