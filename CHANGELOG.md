# Changelog

## Unreleased - 2025-11-04

- Remove deprecated `parse_mc3e_payload` compatibility wrapper and migrate codebase to `parse_mc_payload`.
  - `src/parser.rs`: remove `parse_mc3e_payload` wrapper and use `parse_mc_payload` as the single parser API.
  - Examples and tests updated to call `parse_mc_payload` instead of `parse_mc3e_payload`.
  - Documentation and internal comments updated (`.github/copilot-instructions.md`, inline comments).
  - Fix: repaired `tests/examples_dry_run.rs` which was corrupted during the rename sweep.

Notes
- This is a breaking change for any external code that still calls `parse_mc3e_payload`.
  - Migration: replace calls like

```rust
// before
let frame = melsec_mc::parser::parse_mc3e_payload(&buf)?;

// after
let frame = melsec_mc::parser::parse_mc_payload(&buf)?;
```

- Local verification performed:
  - `cargo test --all` — all tests passed.
  - `cargo clippy --all-targets -- -D warnings` — no warnings.

Branch / PR
- Branch: `refactor/remove-parse-mc3e` (pushed)
- PR: to be created / open (see repo pull requests)

If you want a short-lived deprecated shim instead of immediate removal, I can add one on a separate branch and extend the deprecation period.
# Changelog

## v0.2.0 - YYYY-MM-DD

### Breaking
- Remove deprecated `MC3E_*` aliases and migrate public constants to `MC_*` names:
  - `MC_CMD_*`, `MC_SUBCMD_*`, `MC_ACCESS_PATH_DEFAULT`, `MC_END_*` are now the canonical names.
  - Remaining MC3E/MC4E-specific values (subheaders and header sizes) kept as `MC3E_*` / `MC4E_*`.

### Changed
- Repository-wide refactor to use common constant names for MC protocol values.
- Examples and internal code updated to use new names.

### Fixed
- Remove unused mut warnings in `src/transport.rs`.
- Ensure test suite passes after migration.


