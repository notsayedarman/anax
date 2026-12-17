# Compact Mosaic

A portable, versioned mind: a fixed Runtime loads a Mind Image (`.mosaic`), hosts multiple
organ models on local GPU and CPU, assimilates datasets into verified hierarchical methods, and
grows by memory. Project name: Mosaic Runtime.

Status: M1 in progress (baseline harness). See `GOAL.md` for the contract and
`docs/DECISIONS.md` for resolved decisions.

## Hardware target

2 GiB VRAM, 8 GiB RAM minimum. Development machine: Intel i7-8550U, 15 GiB RAM,
NVIDIA MX150 (2048 MiB), Omarchy Linux.

## Layout

```
GOAL.md              project contract
docs/DECISIONS.md    decision record
models/              local weights (gitignored)
tools/               local toolchains such as llama.cpp (gitignored)
```

## License

Apache-2.0. See `LICENSE`.
