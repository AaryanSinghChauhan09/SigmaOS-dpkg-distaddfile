# SigmaOS-dpkg-distaddfile

`dpkg-distaddfile`-compatible manager for the `debian/files` dist-file
list used by dpkg-buildpackage: adds `<filename> <section> <priority>`
entries with optional `key=value` attributes, preserving the reference
tool's exact parse grammar, sorting, warnings, and atomic writes.

## Usage

```
dpkg-distaddfile [<option>…] <filename> <section> <priority>
  -f<files-list-file>   write files here instead of debian/files
  -?, --help            show this help message
      --version         show the version
```

## Fidelity

Differential-verified against the reference `dpkg-distaddfile` 1.22.6:
22/22 scenarios byte-identical — parse grammar edge cases (double
spaces, trailing space, non-attr tokens), duplicate warnings, filename
patterns, `-f` attached values, missing `debian/control`, and
filesystem state.

## Build & Test

```sh
cargo build && cargo test
cargo clippy -- -D warnings && cargo fmt --check
```

## Packaging

`scripts/build-deb.sh` builds the binary with cargo and packs it as
`sigmaos-dpkg-distaddfile_<ver>_<arch>.deb` via `dpkg-deb` for the SigmaOS Debian overlay
(`SigmaOS-pkgs-deb`, suite `trixie-sigmaos`). The binary
installs as `/usr/bin/sigmaos-dpkg-distaddfile` — never the upstream archive name — so
it cannot collide with the corresponding Debian package.
`tests/build-deb.sh` verifies the package. Flags: `--debug`,
`--output=DIR`, `--version=VER` (default `0.1.0-1` from `Cargo.toml`).

## What's next

- Declared next milestone: Dpkg::Dist::Files load_dir/filter parity for other consumers
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also
