# Install

Three ways to get `anax` onto a Linux machine. The repository is private, so both the
release and the source path assume you already have access to it.

Nothing here uses sudo: the binary, configuration, state and completions live under your
home directory.

## Requirements

| For | Need |
|---|---|
| The released binary | Linux x86-64 (glibc) |
| Building from source | Rust 1.88+ (edition 2024), `cargo` |
| Full local inference | a llama.cpp build and GGUF models (`docs/SETUP.md`) |
| MiniGrid commands | `uv` |

## A. The released binary

The GitHub release carries the executable plus the presentation and paper:

```bash
gh release download anax-v0.3.0 --pattern anax --dir ~/.local/bin
chmod +x ~/.local/bin/anax
anax --version        # anax 0.3.0
```

From a browser, open the repository's Releases page and download the `anax` asset
instead. To list what a release contains:

```bash
gh release view anax-v0.3.0 --json assets -q '.assets[].name'
```

## B. The source installer

```bash
scripts/install.sh                    # build release, install to ~/.local/bin, configure, doctor
scripts/install.sh --prefix DIR        # install elsewhere
scripts/install.sh --no-build         # reuse target/release/anax
scripts/install.sh --no-doctor        # skip the readiness report
scripts/install.sh --completions      # also install completion for your shell
```

It checks the toolchain, builds the CLI, installs the binary, writes the configuration
once (an existing configuration is left untouched), prints the readiness report and names
the next commands.

## C. Manual build

```bash
cargo build --release -p anax-cli
install -m 0755 target/release/anax ~/.local/bin/anax
anax init
```

## Guided setup

`anax install` shows an installation screen with the detected hardware (OS, CPU, RAM,
GPU), recommends catalog models that fit it, lets you customize the selection and the model
directory, writes the configuration, and downloads the chosen files only after you confirm.
Flags: `--yes` (no prompts), `--models` (download in `--yes` mode), `--no-models`,
`--dry-run`, `--model-dir DIR`.

`anax setup api --base-url URL --model NAME --key-env VAR` binds an OpenAI-compatible
endpoint to the organ roles after one connectivity probe. The key is read from the named
environment variable and is never written anywhere.

## Models from Hugging Face

```bash
anax model recommend                              # catalog rows that fit this machine
anax model search granite                         # GGUF repositories, live from the HF API
anax model pull ibm-granite/granite-4.0-h-1b-GGUF --file granite-4.0-h-1b-Q4_K_M.gguf
anax model pull ggml-org/SmolVLM-256M-Instruct-GGUF --dry-run   # print URL and destination
```

Downloads go to the configured model directory. Set `HF_TOKEN` for gated repositories; it
is passed to curl on stdin, never in the command line or on disk.

## Other deployment methods

`packaging/` holds manifests for Arch (AUR), Homebrew, winget and Debian, plus the status of
each on this machine. The repository is private, so those manifests point at URLs that need
access until distribution is decided.

## Shell completion

```bash
anax completions bash   # zsh, fish, powershell, elvish also supported
```

| Shell | Where to put it |
|---|---|
| bash | `~/.local/share/bash-completion/completions/anax` |
| zsh | a directory on `$fpath`, e.g. `~/.zsh/completions/_anax` (add `fpath+=(~/.zsh/completions)` before `compinit`) |
| fish | `~/.config/fish/completions/anax.fish` |

`scripts/install.sh --completions` writes the right file for the current shell.

## Verify the install

```bash
anax --version
anax doctor          # OS, CPU, RAM, GPU, models, llama.cpp runner
anax --help          # the command tree
anax tui             # live dashboard (q quits)
anax engine start    # stateful commands use the local daemon
anax engine status
anax engine stop
```

## Update

- Released binary: download the newer release asset over the old one.
- Source: `git pull` (or a newer tag) and rerun `scripts/install.sh`.
- The Mind Image format is versioned: newer binaries read older images, and the `.old` backup
  backups are kept by policy.

## Uninstall

```bash
rm ~/.local/bin/anax
rm -rf ~/.config/anax ~/.local/state/anax ~/.local/share/anax   # config, logs, sessions
# Mind Images (*.anax, and legacy *.mosaic) are your data: keep or delete them yourself
```

## Troubleshooting

| Symptom | Cause and fix |
|---|---|
| `anax: command not found` | `~/.local/bin` is not on `PATH`: `export PATH="$HOME/.local/bin:$PATH"` |
| Build fails at `shim.cpp` or `libllama` | the llama.cpp build is missing: see `docs/SETUP.md` |
| `runner ... missing` in doctor | llama.cpp is not built; only inference commands need it |
| KV tests print "skip: model not found" | put a GGUF in `models/` or set `MOSAIC_MODEL` |
| MiniGrid commands fail | install `uv`; the first run fetches the package |
| `engine not reachable` | start it: `anax engine start` |

Readiness details: `docs/SETUP.md`. Reproducing the build and tests: `docs/REPRODUCIBILITY.md`.
