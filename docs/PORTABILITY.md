# Portability and compatibility

Build once, adapt at the edges, degrade explicitly. Anax is portable Rust with a small
number of OS-specific adapters; nothing claims support that has not been checked.

## Support matrix

"Check" means `cargo check` for that target, not a running system.

| Platform | Architecture | Build | Run | Evidence |
|---|---|---|---|---|
| Linux (Omarchy) | x86_64 | supported | supported, tested | The development machine: full suite |
| Linux | aarch64 | check ok | tested under QEMU | Docker QEMU run on 2026-12-22: 157 core + 97 env tests pass on rust 1.88 (the declared MSRV); CI repeats it |
| macOS | x86_64 | check ok | untested | `cargo check --target x86_64-apple-darwin` |
| macOS | arm64 | check ok | tested in CI | GitHub `macos-latest` is `aarch64-apple-darwin`; the suite passes there (run 51081837146) |
| Linux (Fedora) | x86_64 | supported | tested in a container | Fedora 45's own rust 1.100.1: engine suite passes |
| Linux (Alpine, musl) | x86_64 | supported | tested in a container | `rust:alpine` musl build: engine suite passes |
| Linux | riscv64 | check ok | untested | `cargo check --target riscv64gc-unknown-linux-gnu` (engine crates) |
| Windows | x86_64 | check ok | tested in CI | Suite plus the daemon lifecycle test over TCP (`engine_windows.rs`) pass on `x86_64-pc-windows-msvc` |
| Other Rust targets | any | expected where Rust and llama.cpp build | untested | - |

The engine crates (`anax-core`, `anax-env`) are pure Rust and were checked on all targets
above. `anax-kv` links a local llama.cpp build and is not cross-checked.

## What is platform-independent

- The Mind Image format, journal, branches, assimilation, routing, retrieval, residency
  table and budget arithmetic (`anax-core`).
- Spatial memory, world models and learners (`anax-env`); the MiniGrid bridge spawns a
  Python child process, which every supported OS can do.
- The CLI command tree, the TUI (crossterm), the shell (rustyline) and completions.

## Platform-specific inventory

Every OS branch lives in `crates/anax-cli/src/platform.rs` or behind a `cfg` in the module
named here.

| Area | OS-specific thing | Adapter | Behaviour elsewhere |
|---|---|---|---|
| Engine transport | Unix domain socket on Unix; TCP loopback on other platforms, with the address kept in the configured path file (`engine/mod.rs`) | Two transports over one protocol implementation | No Unix socket needed: `anax engine start` works on Windows in principle; untested at runtime |
| Process measurement | `/proc` (`procstat.rs`) | Linux reads | Other OSes report 0 RSS/VRAM instead of failing |
| Backup sealing | read-only `.old` image (`image.rs`) | Unix file modes | Windows: the backup is kept but not marked read-only (the attribute blocks deletion) |
| GPU memory | `nvidia-smi` (`platform::gpu`, `vram_free_mib`) | Optional probe | No GPU or no driver: `None`, budget falls back to 2048 MiB |
| System RAM | `/proc/meminfo`, `sysctl` (`platform::ram_gib`) | Per-OS probe | Windows: `None`, reported as unknown |
| OS/CPU name | `/etc/os-release`, `/proc/cpuinfo` (`platform::host`) | Per-OS probe | Falls back to `std::env::consts` |
| Random bytes | `getrandom` (`platform::random_bytes`) | Portable crate | - |
| Process termination | `kill`, `taskkill` (`platform::terminate`) | Per-OS command | - |
| Shell tool | `timeout`/`bash`, `cmd /C` (`platform::shell_command`) | Per-OS command | Irreversible calls are still gated |
| SIGPIPE | `libc::signal` (`main.rs`) | `#[cfg(unix)]` | Windows has no SIGPIPE |
| Code-exec sandbox | `bwrap` (`scripts/eval_humaneval.py`) | Linux tool | The probe is Linux-only by nature |
| llama.cpp build | local `g++` build (`anax-kv/build.rs`) | Upstream supports Windows/macOS/Linux | Set `MOSAIC_LLAMA_DIR` to a build made for the host |

## Installation and deployment

| Method | Platforms |
|---|---|
| Released binary (`gh release download`) | Linux x86-64 asset published; other platforms build from source |
| `scripts/install.sh` | Linux and macOS shells (bash); Windows: use `cargo build --release` and copy `anax.exe` |
| Manual `cargo build --release -p anax-cli` | Any platform with Rust 1.88+ |
| Completions | bash, zsh, fish, PowerShell, elvish (`anax completions`) |
| Debian package | Built, installed with `dpkg -i` and run in Debian 12 (verified) |
| Package managers | None published yet (AUR/Homebrew/winget need registry accounts) |

Packaging is exercised in CI without publishing: the Ubuntu job builds the `.deb`,
installs it with `dpkg -i` and runs the installed `anax`; an Arch container builds the AUR
package from the checkout and installs it with `pacman -U`, then runs it; the Windows runner's
`winget validate` accepts the manifests (after an invalid `PortableCommandAlias` field was
removed); the Homebrew formula passes `brew style` (run on a Linux runner, where Homebrew also
runs; the macOS runner stayed queued for capacity).

**Proven deployment paths (in disposable containers, no system changes):** the Debian
package (`dpkg -i` in Debian 12, then the installed `anax` runs) and the AUR package
(`pacman -U` in an Arch container of `anax-git-0.3.0.r289.282c533-1-x86_64`, then
`pacman -Q anax-git` and the installed binary run). Homebrew and winget remain validated
manifests only; nothing is published to a registry.

The released x86_64 binary is glibc-linked. musl distributions (Alpine) and other
architectures build from source; both were verified for the engine crates (Alpine in a
container, riscv64 by `cargo check`).

## CI

`.github/workflows/ci.yml` has two jobs:

- `engine` on Ubuntu: `cargo test --workspace --exclude anax-kv` and clippy with
  `-D warnings`.
- `portability` on a matrix of Ubuntu, macOS and Windows: `cargo check` for the CLI and
  the two pure-Rust engine crates. Test execution stays on Linux, where the suite's
  assumptions (shell tools, `/proc`, Unix sockets) hold.

## Minimum requirements

- Linux x86-64 tested; 8 GiB RAM; 2 GiB VRAM target (GPU optional - CPU is the measured fast
  path for the 1B model here).
- Engine crates: Rust 1.88+ (verified). The CLI depends on external crates and follows their MSRV; it is verified with current stable (1.100.1).
- Full inference needs a llama.cpp build and GGUF models; MiniGrid commands need `uv`.

## Adding a platform

1. Put the OS branch in `platform.rs` (or a `cfg` in the owning module), never scattered.
2. Return `Option`/an explicit error when the capability is absent; do not guess.
3. Add the target to the CI matrix when it can at least compile.
4. Record the real behaviour in the matrix above - "check ok" is not "supported".
