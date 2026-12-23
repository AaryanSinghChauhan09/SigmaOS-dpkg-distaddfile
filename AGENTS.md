# AGENTS.md — SigmaOS-dpkg-distaddfile

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only; no upstream project references.
- Single `main` branch; feature branches only for work needing tests.
- Tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.

## Component notes

- `dpkg-distaddfile`-compatible `debian/files` manager: exact Perl
  grammar `^(\S+) (\S+) (\S+)((?:\s+[0-9a-z-]+=\S+)*)$` — single literal
  spaces between first three fields, `\s+` before attrs; attrs sorted
  by key; entries sorted by filename (byte order).
- `parse_filename` dual patterns: underscored
  `<name>_<ver>_<arch>.<type>` (lowercase name charset) or raw
  `[-+:.,_0-9a-zA-Z~]+` fallback.
- `debian/control` is the lock file — must exist and be writable
  (sysopen O_WRONLY); flock held across load/add/save.
- `-f<file>` attached-value only; options stop at first non-dash arg;
  `--` ends options; exactly 3 operands required.
- Duplicate list entries warn and keep the first record.
- Atomic `<list>.new` + rename; strerror-style messages without the
  Rust "(os error N)" suffix; die-semantics exit 25.
- Differential-verified: 22/22 scenarios identical vs real
  dpkg-distaddfile 1.22.6.

## Repository Skill

- Read `.agents/skills/sigmaos-dpkg-distaddfile-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
