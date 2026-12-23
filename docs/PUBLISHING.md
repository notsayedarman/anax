# Publishing Anax (paper first, then the repository)

A checklist to follow in order. Nothing here is irreversible until step 2, and step 2 is
the one to do last.

## 0. What is ready

| Piece | Where | State |
|---|---|---|
| System paper | `paper/PAPER.md` / `.pdf` | Draft, honest limits section |
| Equal-bytes paper | `paper/EQUAL-BYTES.md` / `.pdf` | Workshop-style draft |
| Negative-results paper | `paper/NEGATIVE-RESULTS.md` / `.pdf` | Draft 2 |
| Deck and video | `presentation/anax.html`, `.pdf`, `-presentation.mp4` | 16 slides, 103 s |
| Evidence manifest | `docs/report-hashes.sha256` | Every raw artifact hashed |
| Tests | `cargo test --workspace` | Green on Linux, macOS ARM64, Windows in CI |
| Release | tag `anax-v0.3.0` (releases exist) | Private |
| Installer | `scripts/install.sh`, `anax install` | Tested |

## 1. Publish the paper on arXiv

1. **Account and endorsement.** Create an arXiv account with your real name and
   affiliation ("Independent researcher"). First submissions to cs.AI/cs.LG may need an
   endorsement from an established author; if arXiv asks, a faculty member who knows the
   work can endorse you.
2. **Which paper first.** My recommendation: the system paper (`PAPER.md`) as the main
   submission, with the equal-bytes paper as the sharp companion. The negative-results
   paper is the strongest "reviewer-proof" one if you prefer to lead with the falsifiable
   claim.
3. **Metadata to paste**
   - Title and abstract: take them verbatim from the paper's H1 and abstract.
   - Authors: `Sayed Arman`.
   - Primary category: `cs.AI`; cross-list `cs.LG`.
   - Comments: e.g. `17 pages, 3 tables, 1 figure`.
   - License: the default arXiv non-exclusive license unless you want reuse; keep it
     compatible with any venue you may submit to later.
4. **Upload.** PDF is accepted for cs.AI. Upload `paper/PAPER.pdf` (or the other paper's
   PDF), check the generated preview, submit.
5. **Moderation.** First submissions are moderated: expect a day or two before the paper
   appears. Its arXiv id is what everything else links to.

Pre-submission check: `paper/REVIEW.md` lists the open decisions (author line, venue).
Resolve them first.

## 2. Make the repository public (last)

Only when the paper is live and you are ready to answer questions.

**Pre-flight (all must be true):**

```bash
git status --short          # only the untracked agent/dossier dirs
cargo test --workspace      # green
cargo clippy --workspace --all-targets -- -D warnings
```

- The private material stays untracked and local: `research-dossier/`, `.opencode/`,
  `.superpowers/`. Do not add them.
- No secret-shaped strings are in the tracked tree (checked 2026-12-23: none).
- Historical records contain the local path `/home/raze/...`; they are records and the
  handle is not a secret. Decide whether you accept it or redact it (redacting rewrites
  history - the project's own rule is not to).
- Your email already appears in `NOTICE` and the READMEs intentionally.

**The flip (one command, effectively irreversible):**

```bash
gh repo edit --visibility public --accept-visibility-change-consequences
```

Consequences: every commit, tag, release and discussion becomes public. `models/`, `data/`,
`reports/` and `tools/` are gitignored, so the weights, datasets and raw artifacts are not
included. Forks and caches may keep copies even if you flip back.

**Right after:**

- Set the social preview image (GitHub UI) to `branding/banner.png`.
- Check the README renders: banner, badges, images all resolve in the public view.
- Check the Actions tab: public repositories get free standard runner minutes; the
  cross-platform matrix should run on your next push.
- Pin the repository on your profile.
- Create or update the release notes with the arXiv link.

## 3. Announce it

Only after the paper is live and the repository is public. Post in this order:

1. **r/LocalLLaMA** - the audience most likely to run it. Draft title:
   `Anax: a local, memory-centric AI runtime in Rust - verified method memory vs raw examples at equal bytes (and where it fails)`.
   Body: 3-5 sentences - what it is, the one measured positive (0.768 vs 0.268), the honest
   negative (out-of-language 0.000), a link to the paper and the repo, and what feedback you
   want.
2. **r/MachineLearning** - use the `[R]` flair and link the arXiv paper; self-promotion
   without a paper is usually removed.
3. **r/rust** - for the engineering (four dependency-free crates, Unix-socket daemon,
   cross-platform CI).
4. Optionally Hacker News with the paper link.

**Do not claim** "solved X", AGI, "beats GPT", "2 GiB enforced" without its caveat, or a new
paradigm. The strongest honest line is: *a working memory-centric runtime, one measured
advantage, and a public record of what failed.*

## 4. After the posts

- Answer criticism with the artifacts (`docs/BENCHMARKS.md`, the paper's limits).
- Expect the two standard objections: "the organ is small" and "the hierarchy result is
  just an index". Both are already conceded in the paper; agree and point at the measured
  method-memory result.
- Keep the private dossier private.
