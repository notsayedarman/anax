# Review — benchmark/bottleneck extension (133 s cut)

## Creative calls
- Extended the existing 103 s film with three 10 s scenes instead of separate demo reels:
  08 Benchmark scores, 09 Bottlenecks, 10 Live demo: stage logging. Total 133 s.
- Updated equal-bytes scene (07) from the early single probe (1.000 vs 0.024) to the final
  multi-seed study (0.768 vs 0.268, 282W/8L/210T, out-of-language 0.000 boundary).
- Benchmarks scene complements the evidence scene (04): ARC 0.68, SVAMP 0.825,
  arithmetic battery 300/300, llama-bench CPU vs GPU speed. No KPI-card grid; bars in reading order.
- Bottlenecks scene: language boundary, ObstructedMaze stage rates default vs Monte Carlo,
  1967/2048 MiB VRAM headroom. Numbers from docs/BENCHMARKS.md, source line on screen.
- Stage-demo scene shows real `anax map` stage-logging output (2Dlhb seed 2, captured 2026-12-28).
- Renumbered kickers 01–12 in timeline order. Close footer: 382 tests, public repository.
- Music: original bed loop-extended to 133 s with 3 s crossfade seam at ~90 s (bed-long.mp3).
- Not built: standalone per-benchmark reels, voiceover (film has none), registry chart block
  (hand-built bars kept for visual continuity with the existing nine scenes).

## Measured
- `check --json`: ok=true, 0 errors in lint/runtime/layout/motion/contrast/craft/audio.
- Snapshots reviewed: contact sheets at 77/82/88/92/99/103/108/112/128 s, review beats
  and phone sheets from `snapshot --review`. New scenes read cleanly mid-scene.

## Warnings kept on purpose
- layout `text_over_line` at t=36.9 s: pre-existing architecture SVG scene, untouched by this change.
- craft `line_unread` on the stage-demo command panel: terminal code, read as code at 28 px mono;
  judged legible in full-res frames. Holding it 14 s would bloat the scene.

## Not checked
- Sound was measured by the checker's audio section (ok, 0 findings), not heard.
  Seam at ~90 s in the loop-extended bed is unlistened.
- Bottlenecks paired bars are dense at phone width (360 px sheet): weakest shot.
  With more time: stagger variant pairs as separate beats.

## Unchanged
- No source numbers changed. All figures trace to docs/BENCHMARKS.md probes.
