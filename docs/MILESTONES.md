# Milestone log

Each milestone ends with what changed, commands run, results, blockers and the next step.

## M0 - approved 2026-12-17

- Environment: Omarchy Linux, i7-8550U (4c/8t), 15.5 GiB RAM, MX150 2048 MiB, 100 GiB free.
- Naming confirmed; repo path `/home/raze/Projects/Compact Mossaic`; decisions D1-D9.
- Riskiest assumption named: 1B-class generator plus pooled senses under 2 GiB VRAM, and
  dataset to verified methods to answer-without-source.
- Gate: approved by the user ("Gp" read as go, after the survey and organ slate).

## M1 - baseline harness

### Done
- llama.cpp CPU build (b8d32bd), granite-4.0-h-1b Q4_K_M downloaded (901,162,208 bytes,
  Apache-2.0).
- Smoke generation: "The capital of France is Paris." (`--temp 0`, 24 tokens).
- `llama-bench` (856 MiB, 1.46B params, CPU 4 threads): pp512 61.81 ± 9.72 t/s,
  tg128 21.32 ± 0.15 t/s. Raw: `reports/llama-bench-20261217-153612`.
- WikiText-103 test perplexity, 20 chunks, ctx 512: PPL 13.2300 ± 0.56720.
  Raw: `reports/ppl-wikitext103-20261217-153725`. Probe only, not a final claim.
- HellaSwag, 40 items, 0-shot: accuracy 0.50 (random 0.25). Raw:
  `reports/eval-hellaswag-20261217-154128`.
- MMLU, 40 items, 0-shot: accuracy 0.40 (random 0.25). Raw:
  `reports/eval-mmlu-20261217-154752`.
- GSM8K, 20 items, 0-shot, 256 new tokens: accuracy 0.65 (13/20). Raw:
  `reports/eval-gsm8k-20261217-180954`.
- Dev-metrics scaffold: `xenarch-core::metrics` (six clocks), `scripts/bench_llama.sh`
  (protocol next to raw numbers).
- Rust CLI `doctor` readiness report and `budget` admission check; 17 tests passing.

### Open
- HumanEval: harness deferred until the code-execution sandbox exists (A8). Not claimed.

### Notes
- The model is labelled 1B but llama-bench reports 1.46B parameters. Recorded, not hidden.
- The laptop is thermally throttled: pp512 spread ±9.72 t/s in one session.
- One run per benchmark. Probe, not a result. Seeds and repeats at M9.

## M2 - Mind Image v1

- `.mosaic` binary format: magic, version, identity (mind_id + version), policy, nested
  compartments of facets, chained ledger, FNV-1a checksum.
- Bounded lengths on read; corrupt, truncated, forged-ledger and bad-magic images rejected.
- Atomic save: temp file, swap, previous image kept read-only as `.mosaic.old`.
- CLI: `image init|show|verify`. `image verify` reloads and reports identity identical.
- Routing: deterministic first-applicable-method routing; `image verify` now compares a
  routing fingerprint across reload, so AC3 covers identity and routing. Evidence:
  `PASS identity and routing identical after reload`, fingerprint printed, 56 tests.
- Evidence: 12 image/budget/metrics tests at the time; commit `9a6e02f`.
- Ledger hash is FNV-1a, not cryptographic. Recorded as a shortcut to upgrade.

## M3 - Assimilation v0

- Enumerative method synthesis over numeric expressions with MDL ordering (smallest
  expression first), observational-equivalence pruning, held-out verification.
- Commit or quarantine per arity group; verified Procedure Facets and Ledger records.
- CLI: `assimilate --dataset CSV --image PATH`, `ask --image PATH --inputs`.
- Evidence: 30-row arithmetic dataset -> `(add v0 v1)`, fit 1.0, held-out 1.0,
  0.014 ms/row, image v2; 24 tests; commit `643c8af`.

## M4 - Standalone and reload proof

- Source CSV moved away (`arith.csv` absent at its path), then `ask --inputs 3,9` -> 12
  from the image alone. `image show` lists the verified method and ledger OK.
- `image verify` reports identical identity after reload.
- strace is not installed, so source removal is evidenced by path absence, not syscalls.

## M5 - Senses and VRAM budget (partial)

- Text: granite generator via llama.cpp.
- Vision: SmolVLM-256M Q8 + mmproj (279 MB, Apache-2.0) via `llama-mtmd-cli`; described a
  local screenshot.
- Hearing: whisper.cpp base multilingual model; transcribed `samples/jfk.wav` correctly.
- Speech out: Kokoro-82M GGUF via `llama-tts` - in progress.
- VRAM budget: `xenarch-core::budget` + `xenarch budget` enforce the 2048 MiB table with a
  512 MiB reserve; hot-set admission is checked against measured file sizes. Actual GPU
  residency and the CUDA build are M9 work.
- Senses are pooled: each runs as a separate process, one heavy sense at a time.

## M6 - Branch, rollback, isolation (image level)

- Memory branches share one canonical identity; facet-level copy-on-write overlay;
  snapshot makes a branch read-only; rollback discards the overlay; eviction removes it;
  writes are isolated from base and siblings.
- Evidence: 6 branch tests; commit `e3cf294`.
- KV block store (bookkeeping layer): fork shares blocks, COW isolates on write with
  identical bytes, snapshot/rollback exact, eviction only at zero references, spill/reload
  byte-exact. Commit `49e14db`.
- llama.cpp KV adapter probe (`experiments/kvprobe`): sequence state save/restore is exact -
  same-context clone max_abs_diff=0, fresh-context restore 0, file save/load 0, and a fork
  continuing with a different token diverges independently. State blob 58.1 MB at n_ctx 512
  with a 5-token prompt, so SSD spill is meaningful.
- Rust KV adapter (`crates/xenarch-kv`): a C shim isolates llama.h structs; safe Rust wraps
  opaque handles. Integration tests pass: restored state reproduces next-token logits
  bit-for-bit, and two forks from one snapshot diverge independently. This closes the
  "Rust side of the llama.cpp state integration" gap.

## M7 - Experience learning

- Feedback re-opens a committed method: current method measured on held-out feedback,
  re-induced from the fit split, verified, and committed only if held-out pass >= 0.9.
  The old facet is retired (unverified), never deleted. Ledger records before/after.
- Evidence: before 0.00 -> after 1.00 on a 20-row feedback stream; 33 tests;
  commit `ec8c045`.
- Found and fixed a synthesis bug: symmetric probe rows let `add(v0,v0)` shadow
  `add(v0,v1)`; probes now include asymmetric inputs.

## M8 - Creative and agent loops (partial)

- Drawing organ: verified methods render to SVG (curves for arity 1, heatmaps for arity 2,
  formula cards above). Rendered to PNG with `rsvg-convert`.
- Vision check of the drawing by SmolVLM-256M is unreliable: it misread the formula text as
  a document. Recorded, not hidden. A stronger verifier is needed.
- Reversibility-gated action: read and reversible run; irreversible needs explicit
  confirmation; dry run never executes. 4 tests.
- Tool registry over the gate: every tool declares its class; dry runs never execute any
  class; an unconfirmed irreversible call never runs; a plan stops at the first refusal.
  5 tests (61 total).
- Agent/tool loop: registry and plan runner exist; the model-driven planner is implemented:
  the organ model emits a GBNF-constrained line plan, the planner validates tool names,
  executes through the gate, and stops at the first refusal. Dry runs execute nothing.
  Evidence: granite produced `note|...` + `read|...`; `note` executed and wrote NOTES.txt;
  `purge|...` returned NeedsConfirmation and the file was untouched.

## RQ2 probe - hierarchical vs flat method lookup

Command: `cargo run --release -p xenarch-cli -- ablate --methods N --queries Q --repeats 20`.
Same method set on both sides; interleaved A/B; medians; CPU only; seed fixed.

| Methods | Queries | Agree | Flat evals | Hier evals | Eval ratio | Median ns flat/hier | Time ratio |
|---|---|---|---|---|---|---|---|
| 60 | 100 | true | 5060 | 2000 | 2.53x | 58 / 49 | 1.18x |
| 400 | 200 | true | 10200 | 4000 | 2.55x | 86 / 74 | 1.16x |

Probe, one machine, one run. The ratio is bounded by the number of arity compartments (4),
so ~2.5x is expected. Not a final claim.

Repeat stability (three runs, 400 methods, 200 queries, 20 repeats): eval ratio 2.550 in all
three; time ratio 1.220 / 1.214 / 1.228 (spread ~1.2%). Deterministic counts, near-stable
timing on a throttled laptop.

## M9 - 2 GiB envelope (partial)

- Vulkan backend built locally from llama.cpp (Vulkan headers fetched into `tools/`, no sudo).
- granite Q4_K_M on Vulkan1 (MX150), `-ngl 99`, n=64: peak 1712 MiB from 28 nvidia-smi
  samples, mean 1583 MiB, exit 0. PASS under the 2048 MiB budget.
  Raw: `reports/vram-envelope-20261217-190717`. Protocol next to the run.
- Measured GPU speed: prompt 21.7 t/s, generation 10.2 t/s. Slower than CPU
  (61.81 / 21.32) on this Pascal card. Reported as measured.
- Pooled organs (generator + vision hot on GPU, hearing + speech in RAM): peak VRAM
  1451 MiB, 219 samples, all four exits 0. PASS. Peak RAM used 9569 MiB, which includes
  a concurrently running LongBench probe; VRAM is unaffected by it.
- ARC-Challenge probe: 0.725 (29/40). PIQA: 0.475 (40).
- Open: embedding/JEPA/VAD organs in the pool, larger contexts, full 15-benchmark table.




## Project close notes (2026-12-17)

- User decision: stop further benchmark repeats and finish the project. HellaSwag, PIQA,
  ARC-Challenge and GSM8K repeats were terminated; single-run probes stand. MMLU keeps its
  three runs (0.40/0.40/0.40, spread 0.00).
- SWE-bench: gold harness validated (1/1 resolved). A model patch was generated by granite
  (47-line diff, `data/swebench/model-patch.diff`) but not evaluated, by the same decision.
  Correction (2026-12-19): the model patch was later evaluated: 0 resolved / 1 unresolved,
  0 errors. See `docs/BENCHMARKS.md` #15 and `docs/STATUS.md`.
- Deliverables: `docs/LIMITATIONS.md` and `docs/SETUP.md` added; benchmark report, demo,
  paper draft and PDF are in the repo. Repository private on GitHub.

## M11 - Open-ended learner (started 2026-12-17)

- Needs assessment: `docs/NEEDS-ASSESSMENT.md`. Extend Mosaic, laptop only, memory +
  programs, full autonomy inside the sandbox, paper plus working agent, weeks, both
  evaluation regimes, local models plus the user's API key.
- Environment choice: MiniGrid (`Farama-Foundation/Minigrid`, MIT) behind Gymnasium,
  with an adapter so other environments plug in.
- Rust adapter (`crates/xenarch-env`): line-protocol bridge to MiniGrid, deterministic
  xorshift RNG, and the first learning-progress metric (windowed mean return, first/last
  delta). 5 tests.
- Random-policy baseline on `MiniGrid-Empty-5x5-v0`, 10 episodes, 50 steps max:
  returns 0.00-0.72; progress windows [0.2578, 0.1442], delta -0.1136. This is a
  baseline, not learning.
- Next: predictive world model over observations, then the discovery/assimilation loop.
- World model (`xenarch-env::world_model`): count-based action-conditioned transition
  table over hashed observations (direction + image), with confidence, expected reward and
  uncertainty. The discovery loop picks the highest-uncertainty action, then updates.
  Accuracy is scored only on repeated transitions. 11 env tests.
- Discovery run, 5 episodes x 100 steps on `MiniGrid-Empty-5x5-v0`: 169 transitions,
  431 visits, 262 repeated predictions, accuracy 1.0, every 20-repeat window 1.0.
  Honest reading: the environment is deterministic, so the accuracy curve is flat; the
  learning signal here is coverage growth, not error reduction. A stochastic environment
  or a harder mission is needed to show a rising curve.
- DoorKey-5x5 discovery (partial observability): 5 episodes -> 310 transitions, 500 visits,
  accuracy 0.942; 20 episodes -> 540 transitions, 2000 visits, 1460 predictions, accuracy
  0.903. Windowed accuracy fluctuates, it does not rise.
- Bucket accuracy by prior visits (20 episodes): 1 -> 0.974 (n=303), 2 -> 0.977 (n=215),
  3 -> 0.962 (n=156), 4+ -> 0.845 (n=786). Honest negative result: accuracy does not improve
  with experience. The observation hash aliases hidden state (same view, different world
  state), so frequently revisited states are exactly the ambiguous ones. Resolving this
  needs state memory of past actions, not more counts. 12 env tests.
- Memory-augmented state key (`StateMemory`: observation hash + last k actions, 4 bits each):
  same seed, 20 episodes on DoorKey-5x5.
  - k=0: 540 transitions, accuracy 0.903; bucket 4+ = 0.844 (n=786).
  - k=1: 1611 transitions, 389 predictions, accuracy 0.895; buckets 0.910/0.829/0.727/0.903.
  - k=2: 1943 transitions, 0 predictions - every state unique, nothing repeats.
  - k=4: no repeats either.
  Honest reading: action history removes aliasing but also removes repeats faster
  than it resolves ambiguity. Exact-match counting cannot benefit. A similarity-based
  (nearest-neighbour) model is needed to generalize across distinct-but-similar states.
  14 env tests.
- Nearest-neighbour world model (`NnModel`, `NnDiscovery`): Hamming distance over
  [direction]+image descriptors, k-NN majority vote. DoorKey-5x5, 20 episodes:
  - k=1: 1943 entries, 1936 predictions, accuracy 0.747, coverage 0.996.
  - k=5: 2000 entries, 1993 predictions, accuracy 0.599, coverage 0.997.
  - Exact-match comparison: accuracy 0.903 at ~0.73 coverage.
  Honest reading: NN trades precision for coverage - it predicts on states never seen
  exactly. Neither wins outright; a hybrid (exact first, NN fallback) is the next step.
  18 env tests.
- Hybrid world model (`HybridDiscovery`: exact match first, NN fallback), DoorKey-5x5,
  20 episodes, k=5: 1993 predictions, overall accuracy 0.701; exact n=1476 accuracy
  0.942; NN fallback n=517 accuracy 0.015. Bucket accuracy (prior exact visits):
  0 -> 0.015, 1 -> 0.982, 2 -> 0.981, 3 -> 0.954, 4+ -> 0.903.
  Honest reading: exact matching is precise, but raw-byte Hamming NN is a poor fallback -
  one cell of movement changes most bytes. Coverage is bought at the cost of accuracy.
  A better similarity (object-centric state, restricted comparison region) is required.
  21 env tests.
- Region-restricted descriptor (`region_descriptor`: direction + 3x3 neighbourhood around the
  agent), hybrid model, DoorKey-5x5, 20 episodes, k=5:
  - Full-frame descriptor: overall 0.701, exact 0.942 (n=1476), NN 0.015 (n=517).
  - Region descriptor: overall 0.931, exact 0.961 (n=1924), NN 0.101 (n=69).
  - Buckets (region): 0 -> 0.101, 1 -> 0.946, 2 -> 0.939, 3 -> 0.902, 4+ -> 0.963 (n=1778).
  Reading: restricting similarity to the local region massively increases state reuse and
  exact accuracy. The NN fallback is still weak; it is rarely needed now. Far cells were
  noise for prediction. 24 env tests.
- Method memory (`MethodMemory`): transitions grouped by (action, next); a descriptor
  position enters the mask only when every group member agrees on its value, so methods
  generalize over irrelevant cells. Most specific match wins, support breaks ties. 4 tests.
- Ablation on held-out episodes (DoorKey-5x5, train 20 episodes, eval 10 unseen episodes,
  region descriptor, 1000 eval steps):
  - exact table: n=988, accuracy 0.874, coverage 0.988
  - method memory (min-support 3, 67 methods): n=987, accuracy 0.832, coverage 0.987
  - nearest neighbour k=1: n=1000, accuracy 0.841, coverage 1.000
  - support sensitivity: min-support 2 -> 0.832 (73 methods); 5 -> 0.860 (62 methods)
  Honest reading: method memory never beats the exact table, and only beats NN at
  min-support 5. There is no evidence yet that induced method memory improves prediction;
  the masks are too specific or conflict. Better induction (structural masks, hierarchical
  composition) or more data is needed. 29 env tests.
- Structural masks and more data (DoorKey-5x5, train 60 episodes, eval 10 unseen, min-support 3):
  - byte masks: 93 methods, methods accuracy 0.767, exact 0.849, NN k=1 0.813
  - structural (per-cell) masks: 93 methods, methods accuracy 0.763, exact 0.849, NN 0.813
  Reading: no gain. Structural grouping produced the same method count and accuracy, and
  three times the training data did not help. This mask-generalization scheme is not
  supported on DoorKey; either the state descriptor or the induction objective needs a
  different approach. Recorded as a negative result. 30 env tests.
- Cross-task transfer (train DoorKey-5x5, 40 episodes; eval DoorKey-6x6, 10 episodes,
  region descriptor, min-support 3, 80 methods): exact n=734 acc 0.824 coverage 0.734;
  methods n=745 acc 0.821 coverage 0.745; NN k=1 n=1000 acc 0.641 coverage 1.000.
  Reading: the local-region exact table transfers across task sizes, methods match it
  (slightly more coverage), and both clearly beat raw NN. Still no win of methods over exact.
- Tabular Q-learning (`QTable`) over hashed region descriptors, epsilon-greedy:
  - MiniGrid-Empty-5x5, 300 episodes: 91 Q entries, 150/300 successes, return windows
    0.024 -> 0.473 (delta +0.449). Real learning from experience without weight updates.
  - MiniGrid-DoorKey-5x5, 300 episodes: 0 successes. Sparse reward defeats epsilon-greedy
    at this budget. Honest failure; needs intrinsic motivation or reward shaping.
  4 Q-learning tests (34 env tests total).
- RQ2 scaling with hierarchy breadth (`ablate --methods 800 --queries 300 --repeats 20`):
  arities 2 -> eval ratio 1.500, time 1.089; 4 -> 2.530 / 1.169; 6 -> 3.443 / 1.296;
  8 -> 4.533 / 1.422. Monotonic: the advantage is a function of the number of hierarchy
  compartments, not of the hardware. Eval counts are deterministic; timings are probes.
- Curiosity as intrinsic reward (uncertainty bonus from the world model fed into Q-learning):
  - DoorKey-5x5, 300 episodes, beta 0.5: 0 successes.
  - DoorKey-5x5, 1000 episodes, beta 1.0, epsilon 0.3: 2/1000 successes (0.002).
  Reading: intrinsic motivation alone does not solve DoorKey here. Sparse reward plus
  observation aliasing (no key/inventory state) still defeats tabular Q-learning. Honest
  negative; a richer state or hierarchical options are needed.
- Six-organ pooled envelope (`scripts/vram_pooled.sh`, `reports/vram-pooled-20261218-110951`):
  generator on GPU; vision, hearing, speech, JEPA and e5-small embedding in RAM. Peak VRAM
  1967 MiB, peak RAM 9342 MiB, all six exits 0. PASS under 2048 MiB, but 81 MiB headroom
  contradicts the 512 MiB reserve policy - policy or placement must change.
  With generator and vision both offloaded, the generator failed (exit 1, 1898 MiB peak):
  the one-heavy-hot rule is real.
- GSM8K three runs folded: 0.65/0.65/0.65, spread 0.00. All five repeated benchmarks now
  have three runs, all deterministic at temp 0.
- Learned position metric (`position_weights`: per-byte informativeness from same-action
  entry pairs, weighted Hamming NN). DoorKey-5x5, train 20 episodes, eval 10 unseen:
  - k=1: weighted 0.841 = plain 0.841
  - k=3: 0.832 = 0.832
  - k=5: 0.829 = 0.829
  - k=10: 0.838 vs 0.835 (within noise)
  Reading: the learned metric does not meaningfully improve NN, and NN still does not beat
  the exact table (0.874). Third negative on the method-memory question. 3 metric tests
  (37 env tests).
- L5: order-invariant slot descriptor (sorted multiset of 3x3 cell tuples, permutation
  invariant by test) vs region descriptor, DoorKey, 20 train / 10 eval episodes:
  exact 0.874 both; methods 0.831 vs 0.832; NN k=1 0.844 vs 0.841. No meaningful
  difference: spatial arrangement is not the missing information. 38 env tests.
- Text assimilation v0 (`xenarch-core::text`): enumerative induction over text primitives
  (case, trim, reverse, strip/add prefix/suffix, replace), MDL shortest-first with
  behaviour dedupe, 70/30 held-out verification, commit above 0.9 or quarantine.
  12-row TSV `item-N -> N!` produced `strip_prefix[item-] | add_suffix[!]`, held-out 1.00,
  stored as a verified Skill facet with a ledger record. 5 tests.
- Dev metrics: `xenarch measure -- CMD` fills a BenchRecord (wall time, peak RSS, peak
  VRAM) for any subprocess. VRAM is GPU-wide, so it includes other processes.
- LoCoMo three runs folded: F1 0.0 / 0.0 / 0.0, exact match 0.0, evidence recall@10 0.425
  in all three, spread 0.00. Six benchmarks now have three runs (MMLU, HellaSwag, PIQA,
  ARC, GSM8K, HumanEval, LoCoMo).
- L3 killed: DoorKey with curiosity, 2000 episodes -> 4 successes (0.002), return windows
  flat at 0.0 with isolated spikes. No rising trend; per the design record's criterion the
  line is closed.
- L6 controller in a real multi-task run (`learn-multi`, 300 episodes, Empty-5x5 and
  DoorKey-5x5): chosen 299 / 1. Empty return window 0.0 -> 0.375; DoorKey 0.0 -> 0.0.
  Reading: the improvement-greedy rule works as specified but starves the hard task
  (never revisits it, so it never sees progress). Needs a revisit/decay or UCB term.
- L6 revisit fix: controller gains a staleness term (`choose` marks selection; a task
  ignored for `stale_after` episodes is revisited first). Multi-task rerun, 300 episodes:
  Empty chosen 294 (was 299), DoorKey 6 (was 1) - one revisit per stale window as designed.
  DoorKey still returns 0.0 in those episodes. The starvation is bounded now; the hard task
  remains unsolved.
- Real-image hierarchy ablation (`ablate-image`): one image with three verified
  methods, arities 1-3, assimilated from three CSV datasets (2x+1, x+y, x+y+z).
  Queries 300, repeats 20: flat 12000 evaluations vs hierarchical 6000 (2.00x),
  median 205 vs 206 ns (no timing win at this scale). agree=true.
- Synthesis bug found by that experiment and fixed: probe equivalence used strict-arity
  `eval`, so every constant was pruned at arity >= 1 and rules with constants were
  unreachable. It now uses the raw expression semantics. Regression test added
  (`induces_affine_rule_with_constants`).
- Seven-organ pooled envelope (`reports/vram-pooled-20261218-114725`): generator on GPU;
  vision, hearing, speech, JEPA, embedding and Silero VAD in RAM. Peak VRAM 1968 MiB,
  all seven exits 0, PASS under 2048 MiB (~80 MiB headroom). RAM peak 10401 MiB is an
  upper bound because a repeat chain ran concurrently. Reranker still absent.
- Reranker organ attempt: Qwen3-Reranker-0.6B Q8 downloaded (639 MB, Apache-2.0).
  `llama-embedding --pooling rank` returns degenerate 0.000 scores for every token with
  both the raw and the chat-wrapped prompt, so it is NOT added to the pool. Needs a
  rerank-capable server path or a runner fix. The seven-organ envelope stands without it.
- Eight-organ pooled envelope (`reports/vram-pooled-20261218-115843`): adds the
  Qwen3-Reranker-0.6B via llama-server. Rerank endpoint: 0.998 relevant vs 0.00001
  irrelevant (llama-embedding rank pooling was degenerate). Peak VRAM 1967 MiB, all nine
  processes exit 0, PASS (~81 MiB headroom). RAM peak 10269 MiB is an upper bound because a
  repeat chain ran concurrently. The full selected organ slate is now in one pool.
- Text method lifecycle: after assimilating `item-N -> N!` into an image, the source TSV was
  moved away and `apply-text --input item-42` returned `42!` from the verified Skill facet
  (`strip_prefix[item-] | add_suffix[!]`). This is the source-removal proof for text methods.
- Linear function approximation (`LinearQ`: per-action weight row over the region
  descriptor /255 plus bias, TD updates - a local learning rule, justified by the tabular
  failure): DoorKey-5x5, epsilon 0.2, 300 and 1000 episodes. All return windows 0.0; no
  successful episode. Another negative: approximation on this descriptor does not solve
  DoorKey.
- Object-centric descriptor (`object_descriptor`: direction + nearest key/door/goal
  offsets + door state, 10 bytes; 3 tests) and Q-learning with it on DoorKey-5x5:
  300 episodes -> 356 Q entries, 0 successes; 1000 episodes -> all return windows 0.0.
  Reading: representation was not the only bottleneck. Sparse-reward credit assignment
  over a long key-door-goal chain and the unobservable inventory still block tabular Q.
  The learner stays paused unless reward shaping or options are tried.
- Potential-based reward shaping in the DoorKey learner (potential = negative weighted
  object-centric distance to key, door and goal; Ng et al. 1999 form): 500 episodes with
  shaping 0.5 -> 1 success (0.002); shaping 2.0 -> 1 success (identical window 0.03568).
  Reading: a single success, no sustained learning, no sensitivity to the shaping weight.
  The learned values do not yet reorder actions enough to escape the sparse-reward trap.
- Options-based learner (`xenarch-env::options` + `learn-options`): macro-actions
  go-to-key+pickup, go-to-door+open, go-to-goal, wander, with a semi-MDP update through an
  explicit target (`QTable::update_target`). DoorKey-5x5, 300 episodes: 108 Q entries,
  0 successes. Reading: offset-following options lack pathfinding around walls and doors,
  and the go-to-door option terminates on adjacency before it toggles. Options need proper
  navigation (BFS over the view) before they can help.
- MiniGrid view correctness: the image is indexed [x][y][channel] (verified against
  `gen_obs_grid`), fixed in region/slot/object descriptors and BFS. Ground-truth check also
  showed the view is egocentric and rotated (agent centred, facing up), so view offsets are
  not world offsets. Offset-following options remain unreliable; after the fixes the options
  learner is still 0/300 on DoorKey. The learner line is stopped: exact memory remains the
  only working predictor, and a proper navigation stack would need the view transform decoded
  from the MiniGrid source and BFS on the real grid, not the view.
- External-organ feed (nemotron-3.5-lightning-30b-a3b via the localhost OpenAI-compatible endpoint, 20-minute budget): 4326 rows, 217 batches, 68 committed (all `(add v0 v1)`), 149 quarantined (mostly prose without a parseable expression), 996 s, ~4.34 rows/s. Key lived only in the process environment; the endpoint was disconnected afterwards and the local granite path is the default again.
- Maths check through the learned image: 100/100 random addition pairs answered correctly.
- LLM-path dedupe: identical verified methods are stored once; the ledger records `feed.llm_duplicate`. Verified locally: 2 batches -> 1 facet.
- Dataset feeding from the recommended HF list: SciQ (200 QA rows) and BBH boolean
  expressions (200 rows) fed into `mind.mosaic`: 0 batches committed, 10 + 10 quarantined
  each (QA pairs and boolean answers are not string transformations). Retention benchmark
  after feeding: arithmetic 100/100 through the image; text method still `item-7 -> 7!`.
  Reading: unrelated corpora neither add methods nor damage existing ones. Productive
  dataset feeding needs either transformation-style data or a different memory target
  (retrieval facets), not method induction.
