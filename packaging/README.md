# Packaging and deployment

Every method ships the same product: one `anax` binary plus the Mind Image data the user
owns. The manifests below are real, but only the ones this machine can build are validated.

| Method | Manifest | Status on this machine |
|---|---|---|
| Arch (AUR) | `aur/PKGBUILD` (`anax-git`) | `makepkg` is available; `.SRCINFO` generated |
| Homebrew | `homebrew/anax.rb` | Ruby syntax checked; not built (macOS only) |
| winget | `winget/manifests/...` | YAML validated; `winget` is Windows-only |
| Debian/Ubuntu | `debian/control`, `debian/build-deb.sh` | staged by script; `dpkg-deb` not installed here |
| Released binary | GitHub release `anax-v0.3.0` | published with `SHA256SUMS` |
| Source | `cargo build --release -p anax-cli` | the tested method |

Repository is private: the Homebrew/winget/AUR manifests point at URLs that need access,
so they are templates until distribution is decided. Nothing was published to a package
registry from this repository.
