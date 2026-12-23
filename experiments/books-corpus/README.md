# The Open Access Books corpus, studied

A whole-dataset study of `benxh/open-access-books-v1` (Hugging Face) through the Anax
memory pipeline. Artifact: `reports/books-corpus-study-20261223-134401`.

## The dataset

| Property | Value |
|---|---|
| File | `finalData.jsonl`, 423 MB |
| Records | 392 books (one JSON object per line: name, authors, year, field, license, markdown content) |
| Content | 350,265,858 characters of textbook markdown |
| Years | 1914-2023 |
| Licenses | CC BY-NC-SA (171), CC BY (82), CC BY-SA (55), CC BY-NC (48), others |
| Fields | Mathematics, Computer Science, Humanities, Business, and more |
| Languages | 17 marked English; the rest unmarked |

## What "training" means here

No weights are updated. Training is memory growth: examples are induced into executable
methods, methods are verified on held-out rows, and only verified ones are committed to the
Mind Image. This study grows that memory from the books.

## Method

1. Fetch the whole dataset (`curl`, 2m11s, kept in gitignored `data/`).
2. Look at the records before parsing them (names, sizes, licenses).
3. Derive one dataset per book: heading lines (`# Title`, `## Section`, ...) become
   (raw line -> cleaned title) pairs - the one transformation prose really contains that
   the text-method language can express (`scripts/make_books_pairs.py`).
4. Feed with the CLI preview on, one image, `--max-ops 3 --keep-comments`.

## Result

```
fed 240569 rows from 391/391 datasets in 2.0s: 3149 batches with a commit, 6666 quarantined
image: 3.6 MB, identity v9816
  methods/text 3149 facets
  quarantine    298 facets
```

- **163 of 391 books** produced at least one committed method; the rest were quarantined
  because heading levels vary inside a book, so a rule verified on one split fails another.
  That is the held-out gate doing its job, not a bug.
- **46 distinct rules** were learned across the corpus, dominated by heading normalization:
  `strip_prefix[#### ]` (1182x), `strip_prefix[##### ]` (1009x), `strip_prefix[###### ]`
  (559x), `strip_prefix[###] | strip_prefix[###] | trim` (106x), `strip_prefix[##] | strip_prefix[##] | trim` (93x).
- The whole corpus is processed in **2 seconds**: at this scale induction is not the cost;
  the image size and the verification rate are.

## Interpretation

The books are prose, not transformation data. Nearly everything in them cannot be expressed
as a method in the current language, and the honest result is a small, repetitive rule set
about markdown headings. What the study does show is the pipeline's behavior at real-corpus
scale: 240k rows, 391 independent datasets, 3,149 verified methods, one 3.6 MB image, and a
quarantine record for every book whose convention was not learnable.

A richer text-method language (or retrieval facets over the full content) is what would let
the remaining 349 MB of prose contribute.

## Reproduce

```bash
curl -sSfL -o data/open-access-books/finalData.jsonl \
  https://huggingface.co/datasets/benxh/open-access-books-v1/resolve/main/finalData.jsonl
python3 scripts/make_books_pairs.py --input data/open-access-books/finalData.jsonl \
  --out data/open-access-books/pairs-all --max-books 1000 --min-rows 10
cargo build --release -p anax-cli
target/release/anax feed --manifest data/open-access-books/pairs-all/manifest.txt \
  --image /tmp/books.anax --batch 25 --max-ops 3 --keep-comments
target/release/anax image show /tmp/books.anax
```

`scripts/books_study.sh` is the bounded version of the same steps.
