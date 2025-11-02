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


