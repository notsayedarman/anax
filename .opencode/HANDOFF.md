# Handoff contract

All specialist subagents work in this repository. Artifact paths are relative to
its root.

The hub is the primary agent that launched the specialist. Specialists hand off
directly to each other when the contract names the consumer; the hub stays the
default decision owner when no specialist is named. Specialists stay usable
alone, so a handoff is written for a reader who did not see the specialist run.

Every specialist report ends with this block:

```
Produced by: <specialist>
Consumed by: <specialist or hub>
Artifact: <path or inline format>
Interface: <required fields, schema, or section names>
Final decision owner: <specialist or hub>
```

Rules:

- `Artifact` names one artifact: a file path, or `inline` plus its format.
- `Interface` lists only the fields the consumer needs, not the whole artifact.
- `Final decision owner` is the one specialist or the hub allowed to accept,
  reject, or re-scope the result.
- A specialist that cannot complete its part states what is missing instead of
  guessing.
