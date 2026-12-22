# Security Policy

## Supported versions

Only the latest release (`anax-v0.3.0` at the time of writing) receives fixes. The project is
a single-user research prototype; no long-term support branches exist.

## Reporting a vulnerability

**Do not open a public issue.**

- Preferred: GitHub's private vulnerability reporting on the repository (Security tab →
  "Report a vulnerability"), if it is enabled for the account.
- Otherwise email **sayedarman9064@gmail.com** with `ANAX SECURITY` in the subject.

Include: affected version (`anax --version`), platform, the command or file involved,
impact, and a minimal reproduction if possible. Do not include real secrets.

You can expect an acknowledgement within 7 days and a status update within 30 days. Fixes
are released in a patch version with a note in `CHANGELOG.md`, and reporters are credited
unless they ask otherwise.

## Security model (what is and is not in scope)

Anax is designed for one trusted user on one machine:

- The engine daemon listens on a Unix socket with mode 0600 - not on the network.
- The CLI confines user paths to the workspace and refuses symlink escapes.
- API keys are read from the environment and passed to curl over stdin, never argv or disk.
- Tool calls are gated: irreversible actions require explicit confirmation, dry runs execute
  nothing.

Out of scope by design: multi-tenant isolation, hostile local users with the same OS account,
and protecting the Mind Image's confidentiality (it is not encrypted). In scope: memory-safety
bugs in the parsers and FFI, sandbox escapes in the plan/agent tools, and any path that
bypasses the confirmation gate.

## Hardening notes

- The Mind Image uses BLAKE3 integrity and optional Ed25519 signatures. Verify signatures
  against a trusted key (`--pubkey` or `trusted_pubkey`); the embedded key only proves
  self-consistency.
- The agent's shell tool runs real commands. Review plans before confirming them.
