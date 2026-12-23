# Packaging and deployment

Every method ships the same product: one `anax` binary plus the Mind Image data the user
owns. The manifests below are real, but only the ones this machine can build are validated.

| Method | Manifest | Status on this machine |
|---|---|---|
| Arch (AUR) | `aur/PKGBUILD` (`anax-git`) | `makepkg` builds it; `pacman -U` installed it in an Arch container; not published |
| Homebrew | `homebrew/anax.rb` | `brew style` passes; installed from a local tap on the macOS runner and run |
| winget | `winget/manifests/...` | `winget validate` passes; installed from local manifests on the Windows runner and run |
| Debian/Ubuntu | `debian/control`, `debian/build-deb.sh` | staged by script; `dpkg-deb` not installed here |
| Released binary | GitHub release `anax-v0.3.0` | published with `SHA256SUMS` |
| Debian package | `debian/build-deb.sh` | **proven**: built, installed and run in Debian 12 |
| Source | `cargo build --release -p anax-cli` | the tested method |

Repository is private: the Homebrew/winget/AUR manifests point at URLs that need access,
so they are templates until distribution is decided. Nothing was published to a package
registry from this repository.

## Building distribution packages

Build on the oldest distribution you support. A binary links the glibc it was
built against: packaging a host-built binary inside Debian 12 produced
`weak version 'GLIBC_2.39' not found`. `build-deb.sh` therefore takes the binary
path from `ANAX_BIN`:

```bash
docker run --rm -v "$PWD:/src" -w /src rust:bookworm bash -c '
  apt-get update && apt-get install -y --no-install-recommends dpkg-dev &&
  CARGO_TARGET_DIR=/tmp/target cargo build --release -p anax-cli &&
  ANAX_BIN=/tmp/target/release/anax packaging/debian/build-deb.sh &&
  dpkg -i dist/anax_*_amd64.deb && anax --version'
```
