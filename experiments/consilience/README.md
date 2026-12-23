# Consilience scorer: signal test

Status: **the readout failed its first signal test.** The pooled triple is useful; the
two-layer readout is not yet validated.

## Setup

- Claim set: `claims.json`, 16 claims with hand-assigned source features and binary labels
  (1 = well supported by independent evidence, 0 = false, refuted or resting on echoes).
  One annotator, no inter-annotator agreement.
- Driver: `scripts/consilience_eval.py` runs the real scorer for each claim and computes
  AUROC against the labels for three rankings:
  - `readout` - the model's score,
  - `baseline` - `support - clash`,
  - `count` - `independence x number of sources`.
- Artifact: `reports/consilience-eval-20261223-115043` (protocol, per-claim rows, summary).

## Result

| Metric | AUROC |
|---|---|
| readout (model score) | **0.047** |
| support - clash | 1.000 |
| independence x sources | 1.000 |
| support alone | 1.000 |
| independence alone | 1.000 |

The readout ranks the claims almost inversely: supported claims scored 0.23-0.29 while
unsupported ones scored 0.29-0.31.

## What it means

- Against the rule "only fit the weights if the readout wins", **no weights were fitted**.
  Flipping the sign or tuning on the same 16 claims would be fitting to the test.
- The pooled statistics separate this set perfectly, but the set is small and the labels
  correlate with source count (false claims were given fewer, echoing sources), so AUROC
  1.000 here is an upper bound, not a finding.
- The readout has no demonstrated value. Until a larger, independent set shows otherwise,
  the transparent `support - clash` is the comparator to trust.

## What would change this

A larger labeled set (hundreds of claims, several annotators, features extracted rather
than hand-assigned), where the raw baselines disagree with each other - then a fitted
readout has something to beat.

## Aftermath

The readout was removed from the product. `anax consilience` now reports the pooled
`support - clash` score (and the SVG card labels it as such). A rerun of the driver on
2026-12-23 against the shipped metric gives AUROC 1.000 for `score`, `count`, `support` and
`independence` (`reports/consilience-eval-20261223-123253`) - the same conclusion as before:
the learned head added nothing, and the transparent statistics are what carry the signal on
this set.
