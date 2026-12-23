# Use case: persistent memory for a local coding agent

## The problem

A coding agent forgets. Chat context ends with the session, a project fact learned
yesterday has to be re-derived today, and a small local model cannot re-read the whole
repository every time. The usual answers are a bigger context window or a vector store of
old chats. Anax offers a third: the agent's durable memory is the **Mind Image** - a
versioned, ledgered, branchable file that survives the process and can be inspected with
`anax image show`.

## The workflow

Two sessions, one image:

**Session 1 - the agent learns.**

```bash
anax image init project.anax
anax memory remember --image project.anax --text "the build needs llama.cpp for KV tests" --tag build
anax assimilate-text --dataset examples.tsv --image project.anax   # a method, verified
```

**Session 2 - a fresh shell, no chat history.**

```bash
anax memory recall --image project.anax --query build   # the note is back
anax apply-text --image project.anax --input item-42    # the learned method answers: 42!
```

Each command is a separate process. Nothing is carried in a conversation: the image is the
memory.

## Why the image and not a chat log

- **It survives everything** - process, shell, session. Notes and methods are facets with a
  hash-chained ledger entry each, so the record shows what was written and when.
- **It is inspectable** - `anax image show` lists the notes and methods; `image verify`
  proves a reload preserves identity and routing.
- **It is branchable** - a risky exploration forks the memory (`runtime branch fork`) and
  the base is untouched; with a KV context open, the same fork covers the sequence state.
- **It is local** - no server, no account, no egress.

## What an agent can store

| Kind | Command | Example |
|---|---|---|
| A project fact | `memory remember --tag build` | "the release build needs llama.cpp" |
| A reusable transform | `assimilate-text` | `item-N -> N!` as a verified text method |
| A numeric method | `assimilate` | `(add v0 v1)` from CSV rows |
| A spatial map | `map-image save` | the remembered MiniGrid map |

The `anax agent chat` loop can call all of these through its runtime and shell tools, so
the same workflow works from a chat session or from a script.

## Recorded run

`scripts/demo_agent_memory.sh` records the two-session run into
`reports/use-case-<timestamp>/` (protocol, raw PTY capture, cleaned transcript) and fails if
the recalled note or the learned answer is missing. The transcript shows:

- session 1: two notes and one assimilated text method;
- session 2: `memory recall --query build` returning the note, and `apply-text item-42`
  returning `42!` after the dataset was deleted;
- `image verify`: PASS.

## Limits

- Notes are append-only; there is no edit or delete command yet (the image never rewrites).
- Recall is a case-insensitive substring match over notes - no embeddings, no ranking.
- The agent distills notes by its own judgment; there is no automatic summarizer yet.
- One user, one machine: this is personal memory, not a multi-tenant store.
