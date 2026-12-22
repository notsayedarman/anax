# Anax brand identity

## Name

**Anax** (Ἄναξ). Ancient Greek for the sovereign lord, the high king; the Mycenaean *wanax*
(*wa-na-ka* in Linear B). One word, four letters, pronounceable in every Latin-script
language: AN-aks.

- CLI command: `anax`
- Crates: `anax-core`, `anax-env`, `anax-kv`, `anax-cli`
- Daemon concept: the engine (`anax engine start`)
- Repository: `anax`

Never: "Anax AI", "AnaxGPT", "the Anax framework", or a plural. The product is Anax.

## One-line tagline

**A local, memory-centric AI runtime.**

## Short description (one paragraph)

Anax is a single-user AI runtime for Linux that keeps learned, verified executable
methods in a versioned Mind Image instead of retraining a model. Small local models run as
organs around that memory - a generator, senses, encoders - while the Mind Image carries
identity, provenance and policy. It runs without a cloud, exposes a CLI, a TUI and a local
engine daemon, and is honest about which of its claims are measured.

## Product category

Local AI runtime and memory-centric agent infrastructure. Terminal-first developer tooling
(CLI + TUI) with a research component.

## What makes it different

- **Memory as the primary artifact.** Learned knowledge is a verified method in an image
  with a ledger, not a weight update or a context window.
- **Answers after the source is gone.** Methods are induced and verified from data, then
  served from the image alone.
- **One canonical identity across branches.** Memory branches are states, never second
  selves.
- **Measured, including the negatives.** The project reports where its own claims failed
  (hierarchy equals an index; method memory did not beat exact tables).

## Logo

The mark is a bold **A** built from two strokes whose crossbar is a row of three mosaic
tiles: the letter of the name, made of memory facets, with one facet in accent green to
stand for the adopted method among stored ones.

| Asset | Path |
|---|---|
| Mark, dark | `branding/mark.svg` |
| Mark, light | `branding/mark-light.svg` |
| Lockup (mark + wordmark) | `branding/logo.svg` |
| README banner | `branding/banner.svg` (PNG render: `branding/banner.png`) |
| Application icon | `branding/mark-512.png`, `branding/mark-128.png` |
| README banner, dark | `branding/banner-dark.svg` (PNG: `banner-dark.png`) |
| Architecture diagram | `branding/architecture.svg` (dark: `architecture-dark.png`) |
| Feature icons | `branding/icons/*.svg` (sheet: `branding/icons.png`) |

Clear space: at least the height of the crossbar tile on every side. Minimum size: 24 px
(the tiles then merge and the A alone reads). Never stretch, rotate, outline, or recolor the
mark outside the palette below.

## Color palette

| Token | Hex | Use |
|---|---|---|
| Ink | `#191813` | Text, dark background |
| Paper | `#F4F1E8` | Light background |
| Anax green (accent) | `#2D5A4C` | Primary accent, links, adopted state |
| Green, bright | `#8FC3AE` | Accent on dark backgrounds only |
| Rust (negative) | `#8A3B32` | Failures, closed results |
| Amber (warning) | `#7A5318` | Probes, cautions |
| Muted ink | `#56534A` | Secondary text |
| Faint ink | `#7C776A` | Labels, metadata |
| Rule | `#D4CEC0` | Borders, dividers |

Contrast: ink on paper and paper on ink exceed WCAG AA for body text; green on paper is AA
for large text and is not used for small body copy; bright green is used only on ink.

## Typography

| Role | Family | Fallback |
|---|---|---|
| Display | EB Garamond | Georgia, Palatino, serif |
| Body | Inter | system-ui, Segoe UI, sans-serif |
| Code, labels | Space Mono | JetBrains Mono, Consolas, monospace |

Terminal output uses the user's monospace font; the brand never requires a custom terminal
font. The EB Garamond / Inter / Space Mono set is bundled by the presentation toolchain and
is used in the deck, the paper and the repository banner.

## Developer identity

**Sayed Arman** - independent researcher and project director.
Contact: sayedarman9064@gmail.com. GitHub: `notsayedarman`.

### AI disclosure

- **Ideas, direction, problem framing, requirements, evaluation standards and the decision
  to keep negative results: Sayed Arman.**
- **Implementation: substantially AI-assisted.** Coding and research agents (OpenCode-based
  workflows) wrote much of the code, tests and documentation under that direction.
- The creator does not claim to have independently written all of the code, and the
  repository does not invent an authorship boundary that cannot be verified. What can be
  defended is the direction and judgment: which questions were asked, which claims were
  kept, and which results were rejected.

## Voice

Precise, unexcited, evidence-first. Never claim more than the artifact shows. Say "probe"
when it is a probe. Name the command or file behind a number. No hype words (*revolutionary,
superhuman, AGI, seamless, blazing*). Negative results are stated as results.

## Naming conventions

- Products and components: `Anax`, `Mind Image`, `engine daemon`, `Working Memory`.
- Files and commands: lowercase, hyphenated: `anax`, `mind.anax`, `docs/ARCHITECTURE.md`.
- Rust crates: `anax-<layer>`; Rust modules: one noun, no abbreviation-only names.
- The Mind Image format keeps its historical `MOSAIC1` magic and `MOSAIC_*` variables.
