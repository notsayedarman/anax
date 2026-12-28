# 09 - Experimental design

Implementation-ready protocols for the questions that matter. They are ordered by
information value per cost on the available laptop (i7-8550U, MX150 2 GiB, 15 GiB RAM).
Existing result status comes from `08_RESEARCH_HYPOTHESES.md`.

## 0. Common discipline

- 3 seeds minimum for any final claim; 10 for stochastic benchmarks if cheap.
- Interleaved A/B arms so thermal drift hits both; report median and spread, keep raw runs.
- Every run writes `protocol.txt` (runner build, model bytes, dataset hash, context, threads,
  hardware, date) next to raw rows.
- Pre-register the kill criterion and the primary metric before running.
- Commit the code used by a result. (Currently 19 files of the working tree are uncommitted.)
- Pin the llama.cpp commit; it is a moving dependency.
- Negative results are kept and reported.

## E1 - Source-removal proof, strengthened

- Arms: (a) image with the committed method, source deleted; (b) image with the method
  retired (unverified), source deleted; (c) image with the method, source present.
- Data: 200 queries sampled from the learned function on inputs never seen in training, plus
  20 adversarial same-arity inputs where the method is undefined (division by zero).
- Instrumentation: `strace -f -e trace=openat,open,read` around the process (install strace or
  use `bpftrace`/`ltrace` alternatives); assert zero opens of the source path and its inode.
- Metrics: exact match, refusal correctness, source-open count (must be 0).
- Falsification: any source open, or (a) failing where (c) succeeds, or (b) succeeding.
- Cost: minutes. This closes the current evidential gap (path absence, not syscalls;
  queries not independent).

## E2 - Lookup organization, extended

- Arms: flat scan, arity filter, explicit arity index, and a genuine trie keyed on
  arity + first argument hash.
- Factors: methods M in {100, 800, 5000}; arities A in {2,4,8}; query arity distribution
  uniform vs skewed; repeats 20; 3 machines-runs interleaved.
- Metrics: evaluation count (deterministic), median latency, bytes for each structure.
- Primary: does any structure beat the explicit index at equal bytes?
- Expected from theory: arity filter = index exactly; a trie can only win when methods within
  an arity class are numerous and queries concentrate.
- Falsification of "hierarchy helps beyond indexing": no arm beats the index.
- Cost: hours, CPU only.

## E3 - Method vs raw memory at equal bytes

- Arms: induced method; raw rows with exact+1-NN; raw rows with a linear model; raw rows with
  a depth-2 decision tree; a vector index.
- Data families: in-language (linear, product, affine) and out-of-language (sin, modulo,
  piecewise, noisy), plus text transforms; 5 seeds of 100-row train / 100-row query.
- Accounting: bytes for each arm (serialize to bytes, do not use `size_of` on an enum).
- Metrics: held-out exact accuracy at equal bytes, and bytes to reach 0.9.
- Falsification: chunk/linear/tree arms match the method on out-of-language families.
- Cost: hours. This is the most publishable existing result if it survives.

## E4 - Verification ablation

- Arms: commit on fit only; held-out threshold 0.5, 0.9, 0.99; oracle.
- Data: synthetic data with controlled label noise (0%, 5%, 15%) and real datasets.
- Metrics: precision/recall of committed methods, downstream answer accuracy on fresh data,
  quarantine rate.
- Controls: identical induction budget and split.
- Falsification: threshold 0.9 gives no precision gain at equal recall.
- Cost: hours.

## E5 - Crash consistency by fault injection

- Harness: run save in a child process; inject a crash (SIGKILL) at every byte offset of the
  journal append and at the rename boundary (e.g., via a `LD_PRELOAD` shim or a test-only
  failpoint in the Rust code, not by editing production code).
- Assertions: reopen returns a complete, checksum-valid image; identity version is old or
  new; ledger valid; journal replay idempotent.
- Metrics: invalid states (must be 0), lost-update rate (at most 1).
- Cost: one day. High value for the durability claim.

## E6 - KV exactness battery

- Matrix: 5 prompts x contexts {512, 2048, 4096} x sequences {1, 4} x operations {clone,
  fresh-context restore, file round-trip, rollback, two forks}.
- Metrics: max |logit difference| (must be exactly 0.0), argmax equality, state bytes,
  save/restore time.
- Baselines: direct llama.cpp API.
- Falsification: any non-zero difference.
- Caveat to state: bit-exactness is a property of llama.cpp's state serialization; the
  contribution is the adapter, branching bookkeeping and tests, not the exactness itself.
- Cost: hours.

## E7 - VRAM envelope, repeated and adversarial

- Arms: generator alone; four, seven, eight organs; context 1024/2048/4096; vision hot vs
  cold; repeated 10x.
- Metrics: peak/mean VRAM by 0.2 s sampling, peak RSS, exit codes, tokens/s.
- Controls: idle machine, same driver, interleaved.
- Falsification: any run over 2048 MiB.
- Cost: hours to a day.

## E8 - Spatial policy, corrected and pre-registered

- Fix first: `region_descriptor` should centre on the agent `(3,6)`, not `(3,3)`; `slot_descriptor`
  should use `[x][y][c]`. Rerun the descriptor ablation after the fix.
- Arms: heuristic policy; Monte Carlo selector; UCB tree search as originally designed.
- Environments: ObstructedMaze 2Dlhb, 1Q, Full; 10 seeds x 30 episodes at the step budget.
- Primary: success rate per env. Secondary: steps, failure class.
- Pre-registered kill: no env improves and any env regresses beyond the seed band.
- Falsification of "memory helps": see E8b - compare against the same policy with a 3x3 view memory only.
- Cost: days on this laptop.

## E9 - Learner, only if restarted

- Fix the interface first: inventory in the state, agent-relative view transform decoded
  from MiniGrid, BFS on the real grid, options that navigate.
- Arms: exact table; method memory (the best scheme); tabular Q on a fixed object-centric
  state; R-max; options.
- Data: DoorKey 5x5/8x8, MultiRoom, held-out seeds; episodes fixed in advance.
- Metrics: success, return windows, sample efficiency.
- Kill criterion: no arm beats exact table on held-out prediction, or no learner reaches a
  non-zero success trend on DoorKey.
- Current evidence: all fail. Do not restart without a new mechanism.

## E10 - Metacognitive scheduling

- Arms: round-robin; improvement-greedy; improvement + staleness (current); UCB.
- Tasks: Empty-5x5, DoorKey-5x5, MultiRoom.
- Metrics: total improvement, per-task progress, Gini/min fairness.
- Falsification: no total gain over round-robin, or starvation.

## E11 - Capability benchmarks, honest upgrade

- Replace n=5-40 probes with official-size runs where feasible: MCQs n>=500, HumanEval full
  164, GSM8K n>=200, LongBench with the model's real context, LoCoMo full.
- 3 seeds for anything stochastic; temperature 0 is deterministic, not general.
- Report confidence intervals; keep trivial baselines.
- This measures the frozen organ, not the invention: state that in every table.

## Feasibility and compute

| Experiment | Time on this laptop | Depends on |
|---|---|---|
| E1 | minutes | strace or equivalent |
| E2 | hours | CPU |
| E3 | hours-days | CPU |
| E4 | hours | CPU |
| E5 | one day | test failpoints |
| E6 | hours | llama.cpp build |
| E7 | hours-day | GPU, sensors |
| E8 | days | MiniGrid, patience |
| E9 | days-weeks | design fix |
| E11 | days-weeks | model time |

## Reproducibility requirements

1. Commit the working tree; tag the paper's numbers to a commit.
2. Keep `reports/` or publish a hashed subset (they are gitignored now).
3. Pin toolchains: Rust version, llama.cpp commit, GGUF file hashes, Python packages.
4. One script per experiment that regenerates its table.
5. Record negative results with the same rigor as positive ones.
