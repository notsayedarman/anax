# Benchmark critique: what the numbers can and cannot support

Date: 2026-12-23. Scope: `docs/BENCHMARKS.md`, `docs/STATUS.md`,
`paper/EQUAL-BYTES.md`, `paper/NEGATIVE-RESULTS.md`, `scripts/eval_mcq.py`, with
`docs/LIMITATIONS.md` and `docs/report-hashes.sha256` as supporting evidence.

No benchmark was run for this review. Every number below is quoted from a named file.
Arithmetic is not added to any quoted number.

**Verdict: needs test.** No claim is shown false. Several claims are not supported by the
record at the confidence their wording implies.

## Steelman

This is a more honest benchmark record than most. Every row names an artifact. Probes are
called probes. Negative results stay in the record. The docs already admit that deterministic
repeats do not estimate variance (`docs/BENCHMARKS.md:55-56`) and that the generator numbers
describe the organ, not Anax (`docs/LIMITATIONS.md:10-12`). The critique below attacks that
strong version. The problem is that a caveat in one paragraph does not repair a headline in
another.

The claim under test, in one sentence: *the benchmark record in `docs/BENCHMARKS.md` supports
the capability statements in `docs/STATUS.md` and the two paper drafts at the confidence
their wording implies.*

## 1. Construct validity: organ versus invention

Two constructs are mixed in one 15-benchmark table.

- **Organ**: the frozen `granite-4.0-h-1b` Q4_K_M generator, its prompt format, and the
  llama.cpp runtime. Its capability is not something this project invented.
- **Invention**: the Mind Image, method induction, arity routing, KV sequence state, the
  learners, and the spatial descriptors. These are the project's own mechanisms.

`docs/LIMITATIONS.md:10-12` states the distinction plainly: the generator is weak on
reasoning and "these numbers describe the organ, not Anax." `docs/STATUS.md:48` also says
"frozen 1.46B organ." That sentence should govern the tables. It does not.

| Evidence | What the number measures | Construct | Verdict |
|---|---|---|---|
| Perplexity 13.2300, NLL 2.583 (`docs/BENCHMARKS.md:39-41`) | Likelihood of the generator on 20 WikiText-103 chunks at context 512 | Organ | Valid narrow language-model measure. A 20-chunk subset, not the split. |
| HellaSwag, PIQA, ARC, MMLU, GSM8K, BBH, IFEval, HumanEval, LongBench, LoCoMo, ARC-AGI (`docs/BENCHMARKS.md:42-52`) | Task accuracy of the generator through a prompt and an extraction heuristic | Organ. LongBench and LoCoMo may also exercise retrieval, but no ablation separates retrieval from generation. | At best a measure of the deployed system. Not evidence for the invention. |
| SVAMP (`docs/BENCHMARKS.md:62`) | Word-problem accuracy of the generator | Organ | Probe. |
| Arithmetic battery 300/300 (`docs/BENCHMARKS.md:63`) | Answers from stored Mind Image methods | Invention | Held-out status is not stated. Could be recall, not capability. |
| Equal-bytes studies (`docs/BENCHMARKS.md:129-140`, `paper/EQUAL-BYTES.md`) | Method memory versus a raw prefix store on synthetic corpora | Invention | Valid comparative measure inside the synthetic distribution. Not general capability. |
| Arity ablations (`docs/BENCHMARKS.md:112-127`) | Deterministic method-evaluation count | Invention | Strongest measurement in the record: work is counted, and the explicit index matches the hierarchical arm exactly. |
| World models, learners, spatial memory (`docs/BENCHMARKS.md:144-183`) | Small-environment learning and prediction | Invention | Small samples, wide spread, one contaminated line retired. |
| KV restore (`docs/BENCHMARKS.md:106-110`) | Bit-exact sequence state | Invention | Binary correctness, well tested. Not a capability score. |
| Speed and VRAM (`docs/BENCHMARKS.md:66-104`) | Throughput and memory envelope | Neither | Measurement is unstable: the two VRAM peaks differ without explanation (`docs/BENCHMARKS.md:84-89`; `docs/LIMITATIONS.md:38-40`). |

The main construct error is the composite. "All 15 benchmarks reported" (`docs/STATUS.md:25`)
mixes generator capability, memory mechanisms, and systems limits into one acceptance
criterion. A high MMLU does not validate Anax. A low MMLU does not falsify it. The same is
true in reverse. The record needs the split before any row can support a product claim.

## 2. Statistical weakness

**Sample size.** The record is mostly small. HellaSwag, PIQA, BBH and SVAMP use 40 items.
GSM8K, LoCoMo and ARC-AGI use 20. LongBench uses 10. IFEval has 12 supported prompts.
Spatial studies use 3 seeds by 10 or 30 episodes. The consilience claim set has 16 claims.
SWE-bench has one model patch. Only MMLU and ARC reach 500, and HumanEval 164.

At n=40, binomial noise is tens of accuracy points. A 0.05 difference is not evidence. The
docs give no interval, so a reader cannot see that. The PIQA row makes the point: 0.475 at
19/40 is below the 0.5 chance line (`docs/BENCHMARKS.md:43`). That is not a capability
reading. It is a sign that the harness or the position distribution needs inspection.

**Single runs.** Most rows are one run. The table says "probe, 3 runs" for HellaSwag, PIQA,
GSM8K, LongBench, LoCoMo and ARC-AGI (`docs/BENCHMARKS.md:42-52`), but the repeats are at
temperature 0. `docs/BENCHMARKS.md:55-56` says the spread is 0.00 and "does not estimate
run-to-run variance." `scripts/eval_mcq.py:190` writes "One run, no seeds" into the protocol.
`docs/STATUS.md:69` lists multi-seed coverage as open. These are consistent facts: three
identical repeats are one deterministic path, not three seeds.

**Deterministic repeats mistaken for seeds.** The equal-bytes papers use "5 seeds"
(`paper/EQUAL-BYTES.md:15-17`, `:70-72`). Those are train/test split seeds over the same 500
synthetic datasets. They measure split sensitivity, not data or model variance. The same
paper says 210 of 500 numeric datasets and 275 of 500 text datasets are ties
(`paper/EQUAL-BYTES.md:93-105`, `:129-131`). The mean difference is carried by the decided
datasets. No interval over datasets is reported.

**No confidence intervals.** Only perplexity (`docs/BENCHMARKS.md:40`) and speed
(`:72-73`) carry a `+/-` value. The accuracy rows do not. HumanEval says "CIs overlap"
(`docs/BENCHMARKS.md:49`) without printing either interval. Equal-bytes means, spatial
accuracies, and the consilience AUROC of 0.047 versus 1.000 (`paper/NEGATIVE-RESULTS.md:136-138`)
have no interval. An AUROC of 1.000 on 16 hand-labeled claims is an upper bound, as the
paper admits (`paper/NEGATIVE-RESULTS.md:140-142`), not a stable estimate.

**Multiple comparisons and selection.** Many probes were run. The docs keep them all, which
is good. But no primary row is pre-registered. `docs/STATUS.md:48-51` lists ARC 0.725, the
n=40 probe, while `docs/BENCHMARKS.md:44` also has 0.68 at n=500. That is selection by
salience, not by protocol.

**Floor and ceiling effects.** ARC-AGI 0/20, LoCoMo F1 0.0, and equal-bytes out-of-language
0.000 versus 0.000 all sit at the floor. A floor result says the harness found nothing. It
does not say why.

## 3. Protocol weaknesses

### 3.1 MCQ harness (`scripts/eval_mcq.py`)

- **Head-of-dataset sampling.** Every loader uses
  `ds.select(range(min(n, len(ds))))` (`scripts/eval_mcq.py:74`, `:87`, `:100`, `:105`,
  `:117`, `:124`, `:131`). This is the first `n` rows, not a random or stratified sample.
  The MMLU loader uses the `all` configuration (`:77`). A head slice of an `all`
  configuration is not a subject-stratified sample unless the dataset order is shuffled.
  The docs never give the split size or the sampling rule, so "official-scale"
  (`docs/BENCHMARKS.md:44`, `:46`; `docs/STATUS.md:25`) cannot be checked from the record.
- **Answer extraction.** `extract_letter` takes the first `[A-E]` after the instruction
  (`scripts/eval_mcq.py:148-151`). `extract_bool` takes the last `True` or `False`
  (`:160-163`). `extract_number` splits on `####` and takes the first number, but when the
  delimiter is missing it searches the whole output (`:154-157`). `run_item` returns stdout
  plus stderr (`:145`), and llama-cli echoes the prompt. A missing `####` can therefore extract
  a number from the echoed question, not from the answer.
- **Grammar only where declared.** Grammar constrains letter and boolean items
  (`scripts/eval_mcq.py:37-38`, `:119`). Generative items get `max_new` 256 and no grammar
  (`:126`, `:133`). A truncated reasoning trace can lose the final answer.
- **Malformed rows.** ARC sets `gold_index` to `None` when the answer key is not in the
  labels (`scripts/eval_mcq.py:109-112`), and `ok` is then always false (`:208`).
  `docs/BENCHMARKS.md:44` reports 0.68 at n=500 and 0.6925 after excluding 9 malformed
  numeric answer keys. The exclusion is post hoc and parenthetical. It must be pre-registered.
- **Choice-count assumption.** `LETTERS` is `"ABCD"` (`scripts/eval_mcq.py:27`),
  `render_choice_prompt` indexes it by choice position (`:55`), and permutation calls
  `LETTERS.index(position)` (`:207`). There is no guard for an item with more than four
  choices. If one occurs, the run raises `IndexError`.
- **Permutation is incomplete.** `--permute` evaluates rotations only
  (`scripts/eval_mcq.py:200-201`), not all permutations. With four choices that is 4 orders
  out of 24. Rotations reduce, but do not remove, position bias. More importantly, no
  permuted number appears in `docs/BENCHMARKS.md` or `docs/STATUS.md`. The protocol note
  (`docs/BENCHMARKS.md:21-24`) is not a result. MMLU still "skews to C" (`:46`) with no
  per-position table.
- **Timeout handling.** `subprocess.run(..., timeout=600)` (`scripts/eval_mcq.py:143`) has
  no handler. One timeout aborts the run and leaves a partial `rows.jsonl`.
- **Prompt echo.** Because extraction runs over stdout plus stderr (`:145`), the prompt text
  is part of the parser input. This is a concrete parser dependency, not a speculation.

### 3.2 Other protocols

- **HumanEval extraction.** `docs/BENCHMARKS.md:17-20` says the extraction keeps the last
  fenced block and that the re-run changed syntax failures from 65 to 56 and wrong answers
  from 32 to 42. The accuracy fell from 0.3963 to 0.3659 (`:49`). Extraction and result
  changed together, so the two effects are confounded. "CIs overlap" is also the wrong test
  for two runs on the same 164 items; a paired comparison is needed.
- **LongBench truncation.** The LongBench row is 10 items of triviaqa with context
  truncated to 12000 characters (`docs/BENCHMARKS.md:50`). That is not the benchmark's
  long-context condition.
- **IFEval subset.** The row is 0.167 strict on 12 supported prompts with coverage 0.6
  (`docs/BENCHMARKS.md:48`). It is a subset result, not an IFEval score.
- **BBH chance line.** `docs/BENCHMARKS.md:47` says chance 0.25 for
  `boolean_expressions`. The task is True/False, the grammar is `"True" | "False"`
  (`scripts/eval_mcq.py:119`), and the harness's own baseline is 0.5 (`:33`). The 0.25 is
  wrong. At 0.55 on 40 items against 0.5, there is no evidence above chance.
- **PIQA chance history.** `docs/BENCHMARKS.md:43` notes that an early note said 0.25. The
  correction to 0.5 is right. The 0.475 remains an anomaly, not a capability.
- **Equal-bytes baselines.** The raw arm is a prefix of fit rows with exact match then
  1-nearest-neighbour (`paper/EQUAL-BYTES.md:54-66`). The paper admits this is weak and that
  a vector index or linear model would be stronger (`:144-146`). Byte accounting counts
  serialized content only (`:143`). The method language was designed for the arithmetic
  family (`:140-142`), so the in-language positive is close to tautological, as the paper
  says.
- **SWE-bench n=1.** The model patch is 0/1 resolved (`docs/BENCHMARKS.md:53`). The docs' own
  principle says not to call a 3-instance sample a benchmark score (`:32`). One instance is
  weaker still.
- **Spatial post hoc classification.** "All sampled multi-room failures classified as
  exploration gaps" (`docs/BENCHMARKS.md:180-181`) is an interpretation after seeing the
  failures. It is not an independent measure. The descriptor geometry bug also contaminated
  earlier numbers (`paper/NEGATIVE-RESULTS.md:125`; `docs/BENCHMARKS.md:180-183`).

## 4. Reproducibility

The record is reproducible in principle and not in practice.

- **One machine.** Every run uses the same laptop (`docs/BENCHMARKS.md:9`,
  `paper/NEGATIVE-RESULTS.md:58-59`). No external reproduction exists (`docs/BENCHMARKS.md:191-195`;
  `docs/LIMITATIONS.md:33-34`; `docs/STATUS.md:65`).
- **Gitignored artifacts.** `reports/` is gitignored by policy (`docs/LIMITATIONS.md:71-72`).
  The SHA-256 manifest is the mitigation (`docs/report-hashes.sha256:1-2`;
  `docs/BENCHMARKS.md:5`; `paper/NEGATIVE-RESULTS.md:205`). It proves that a file is the one
  a number came from. It does not prove that all runs are listed, that no run was dropped,
  or that the code that produced the file is the current code.
- **Unpinned inputs.** `scripts/eval_mcq.py` calls `load_dataset` without a dataset revision
  (`:60-135`). The protocol records the model path and byte size, not a SHA-256
  (`scripts/eval_mcq.py:180-191`). The llama.cpp binary is a path (`:183`). The model,
  llama.cpp build, and datasets are local or remote artifacts that can change. The protocol
  has no git commit or dirty flag.
- **Determinism is not robustness.** Temperature 0 makes a repeat reproducible on this machine.
  It does not make the result stable across prompt order, dataset order, extraction rules, or
  hardware. The identical repeats show the first, not the second.
- **Audit trail.** `protocol.txt` beside each run is a good convention
  (`docs/BENCHMARKS.md:3-5`). There is no index of failed or abandoned runs, so the "no
  dropping failed seeds" policy (`:30`) cannot be audited from the hashes alone.

## 5. Claims to strike or reword

| Location | Current claim | Action | Replacement or reason |
|---|---|---|---|
| `docs/BENCHMARKS.md:44`, `:46`; `docs/STATUS.md:25` | ARC and MMLU are "official-scale" at n=500 | Reword | "Official test split, head subset n=500; split size and sampling rule not stated." The loader takes the first n rows (`scripts/eval_mcq.py:74`, `:87`, `:105`). |
| `docs/STATUS.md:25` | AC7 "Met: all 15 reported; HumanEval and MMLU at official scale" | Reword | "All 15 have an entry with a status." Reporting completeness is not capability, and n=500 is not shown to be the full MMLU split. |
| `docs/STATUS.md:48-51` | Probe list gives ARC 0.725 | Strike as headline | Use the n=500 value 0.68 (`docs/BENCHMARKS.md:44`), with the malformed-row rule stated before the run. |
| `docs/BENCHMARKS.md:46` | MMLU 0.526 "twice" | Strike "twice" | Two identical repeats are one result. Add the permutation-averaged number before calling 0.526 stable. |
| `docs/BENCHMARKS.md:42` | HellaSwag 0.50, "3 runs" | Reword | "One run repeated three times, n=40, no interval." |
| `docs/BENCHMARKS.md:43` | PIQA 0.475 | Strike as capability | "Anomaly: below chance at n=40; inspect position distribution and extraction before any reading." |
| `docs/BENCHMARKS.md:47` | BBH 0.55, "chance 0.25" | Strike chance and capability | "One binary subtask, n=40, chance 0.5 ("`scripts/eval_mcq.py:33`, `:119`); no evidence above chance." |
| `docs/BENCHMARKS.md:49` | HumanEval 0.3963 versus 0.3659, "CIs overlap, so no measurable gain" | Reword | "Unpaired comparison with changed extraction; a paired test over the 164 items is required." The 0.0 baseline is also trivial. |
| `docs/BENCHMARKS.md:48` | IFEval strict 0.167 | Reword | "0.167 strict on 12 supported prompts, coverage 0.6; a subset, not IFEval." |
| `docs/BENCHMARKS.md:50` | LongBench mean F1 0.004878 | Reword | "10-item triviaqa probe with context truncated to 12000 chars; not a LongBench score." |
| `docs/BENCHMARKS.md:53`; `docs/STATUS.md:61` | SWE-bench model patch 0/1 in "closed as negatives" | Reword | "One model patch, unresolved; no verdict." The gold harness results 1/1 and 3/3 validate the harness only. |
| `docs/BENCHMARKS.md:63` | Arithmetic battery 300/300 | Reword | "300/300 on a query set whose held-out status is not stated." Give provenance or remove from capability evidence. |
| `docs/BENCHMARKS.md:40` | Perplexity 13.2300 `+/- 0.56720` | Reword | State what `+/-` is (SD, SEM, or chunk-level interval) and that it covers 20 of ~500 chunks. |
| `paper/EQUAL-BYTES.md:15-24` | "Method memory generalizes better than raw examples" | Reword | "On synthetic in-language corpora, against a prefix 1-NN raw store." Add ties and a dataset-level interval. |
| `paper/EQUAL-BYTES.md:70-72` | "Five seeds per dataset" | Reword | "Five train/test split seeds over the same 500 datasets." |
| `paper/EQUAL-BYTES.md:18-21` | Advantage "bounded by the method language" | Reword | "Both arms score 0.000 out of language; the cause is not identified." Add a solvability ceiling before attributing it to the method language. |
| `docs/STATUS.md:22`, `:42` | AC4 partially met; eight-organ pool "under 2 GiB" | Keep with qualifier | "1967 of 2048 MiB, 81 MiB headroom, three identical repeats, one machine; the VRAM peak difference is unexplained." |

## 6. Which numbers to rerun first

Ordered by how much a result would change the record.

1. **MMLU n=500 with `--permute`**, per-position accuracy, a random or subject-stratified sample, and a pinned dataset revision. This is the headline generator number and it has a known C skew.
2. **ARC-Challenge n=500 with `--permute`**, a pre-registered malformed-key rule, and a guard for choice counts above four. This settles 0.68 versus 0.6925 and the A-D rendering assumption.
3. **PIQA and BBH `boolean_expressions` at larger n**, with per-position tables and the corrected 0.5 chance. PIQA below chance and the wrong BBH chance line are signs of harness error, not model weakness.
4. **HumanEval with frozen extraction and a paired bootstrap over the 164 items.** This decides whether the extraction change helped, hurt, or did nothing.
5. **Equal-bytes with a stronger raw baseline** (vector index or linear model), dataset-level intervals, and a decided-only table. This is the central positive in both paper drafts.
6. **HellaSwag, GSM8K and SVAMP at n of at least a few hundred**, or on their full validation/test sets, with parse-failure counts. At n=40 or 20 they cannot separate capability from chance.
7. **IFEval on the full supported set, and LongBench without truncation** (or rename both rows as probes).
8. **SWE-bench with more than one model patch** before any negative verdict.
9. **The VRAM envelope**, to explain the 1712 versus 1002 MiB difference. This is a systems claim, not a capability claim, but AC4 depends on it.

## 7. Severity-ranked findings

| # | Severity | Finding | Evidence | Concrete fix |
|---|---|---|---|---|
| 1 | Critical | "Official-scale" is applied to n=500 head subsets with no stated split size or sampling rule. | `docs/BENCHMARKS.md:44`, `:46`; `docs/STATUS.md:25`; `scripts/eval_mcq.py:74`, `:87`, `:105` | Rename to "official test split, head subset n=500". Report n/total, sampling rule, and subject coverage. Randomize or stratify. |
| 2 | Critical | Generator-organ benchmarks share one "15 benchmarks" contract with invention results, so the table implies Anax capability it does not measure. | `docs/BENCHMARKS.md:35-53`; `docs/STATUS.md:25`, `:48`; `docs/LIMITATIONS.md:10-12` | Split the table into "generator organ" and "Anax mechanism". Make AC7 two criteria or one reporting criterion with no capability wording. |
| 3 | High | MCQ extraction is heuristic and can read the echoed prompt; no parse-failure accounting. | `scripts/eval_mcq.py:138-163`, `:220-227` | Use a strict parser or grammar for every task. Record unparseable outputs as a class. Unit-test extraction on fixed strings, including a missing `####`. |
| 4 | High | Answer-position bias is unquantified in the headline MCQ rows; `--permute` is implemented but not reported. | `docs/BENCHMARKS.md:21-24`, `:46`; `scripts/eval_mcq.py:172`, `:200-217` | Rerun MMLU, ARC, HellaSwag and PIQA with permutations. Report original, averaged, and per-position accuracy. |
| 5 | High | Deterministic repeats are presented as runs or seeds; no variance estimate. | `docs/BENCHMARKS.md:42`, `:45`, `:50-52`, `:55-56`; `scripts/eval_mcq.py:190`; `docs/STATUS.md:69` | Call them repeats. Report one value plus an item-level bootstrap interval. Reserve "seed" for independent stochastic runs. |
| 6 | High | n=40 probes carry capability readings with no interval; BBH's chance is wrong and PIQA is below chance. | `docs/BENCHMARKS.md:43`, `:47`; `scripts/eval_mcq.py:28-36`, `:119` | Strike the capability readings. Correct BBH chance to 0.5. Enlarge n or report intervals. Inspect PIQA positions. |
| 7 | High | HumanEval compares two runs by overlapping marginal CIs while extraction changed at the same time. | `docs/BENCHMARKS.md:17-20`, `:49` | Freeze extraction, rerun both arms, and use a paired bootstrap over the 164 items. Report a non-trivial baseline. |
| 8 | High | The equal-bytes positive is in-language, synthetic, against a weak raw baseline, over split seeds, with many ties and no interval. | `paper/EQUAL-BYTES.md:15-24`, `:54-66`, `:70-72`, `:90`, `:129-135`, `:140-149` | Reword the claim. Add dataset-level intervals, a decided-only table, per-family results, and a vector-index or linear baseline. |
| 9 | Medium | Out-of-language 0.000 versus 0.000 is a floor effect; the cause is attributed to the method language without a solvability ceiling. | `paper/EQUAL-BYTES.md:18-21`, `:107-116`, `:126-128`, `:148-149` | Show that the tasks are solvable at all (oracle rule, larger raw store, simple model) or state only "both arms fail". |
| 10 | Medium | One SWE-bench model patch is listed as a closed negative. | `docs/BENCHMARKS.md:32`, `:53`; `docs/STATUS.md:61` | Label it a single instance. Remove it from closed negatives until there is a sample. Keep the gold-harness result separate. |
| 11 | Medium | Reproduction depends on unpinned datasets, model and llama.cpp; the hash manifest proves file identity only. | `scripts/eval_mcq.py:63-131`, `:180-191`; `docs/BENCHMARKS.md:5`; `docs/LIMITATIONS.md:71-72`; `docs/report-hashes.sha256:1-2` | Put git commit and dirty flag, dataset revision and hash, model SHA-256, and llama.cpp commit in every protocol. Add an index of all runs, including failures. |
| 12 | Medium | The claim log selects favorable probe numbers and treats reporting as capability. | `docs/STATUS.md:25`, `:48-51`; `docs/BENCHMARKS.md:44`, `:46` | Pre-register one headline number per benchmark. Reword AC7 as reporting completeness. Move all probes under one "not evidence" heading. |

## 8. What would change the verdict

The verdict is `needs test`, not `falsified`.

- **Toward `survives`:** a permuted MMLU and ARC rerun with accuracy stable and a per-position table; a paired HumanEval test; dataset-level intervals for equal-bytes; a second machine; pinned input hashes; and a stronger raw baseline that leaves the equal-bytes direction unchanged.
- **Toward `falsified`:** MMLU or ARC collapsing under permutation to the chance line; PIQA or BBH staying at chance after a harness fix; the equal-bytes advantage disappearing against a linear or vector-index baseline; or the HumanEval extraction change reversing the direction under a paired test.

The record is worth trusting more after those runs, not less. A benchmark record that can survive its own critique is the only kind that should carry a capability claim.
