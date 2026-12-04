# Composite Setup Action (`solix-setup`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/actions/solix-setup/action.yml`](../../../../.github/actions/solix-setup/action.yml) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix-setup` composite action (`.github/actions/solix-setup/action.yml`) centralizes runner environment provisioning across CI, Dev Release, and Production Release jobs. Rather than duplicating toolchain installation, Cargo cache configuration, Python 3.12 setup, Node.js 22 provisioning, and bundled standard-library cache restoration in every workflow job, callers invoke `./.github/actions/solix-setup` with declarative boolean and key inputs.

Because `solix-setup` is a local repository composite action, every third-party action inside it (`dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `actions/setup-python`, `actions/setup-node`, and `actions/cache`) pins a full 40-character commit SHA with an inline `# vX.Y.Z` version comment. Workflows invoking `./.github/actions/solix-setup` annotate the `uses:` line with `# zizmor: ignore[self-repository]` to document that `actionlint` v1.7.12 lacks dollar-slash syntax support while preserving `zizmor` supply-chain compliance.

> [!NOTE]
> `solix-setup` does not install OS-level C/C++ or graphics libraries (`cmake`, X11/OpenGL headers, `lua5.4`, `luajit`, `musl-tools`) or prebuilt CI security binaries (`actionlint`, `cargo-deny`, `cargo-audit`, `cargo-llvm-cov`); individual workflow jobs install those runner-specific dependencies explicitly.

## Inputs, Outputs & Cache Strategy

The action exposes ten optional string inputs that let lightweight jobs (such as `pr-risk-audit` or `build-vscode-extension`) disable unneeded toolchains while heavy build jobs enable the full stack:

- **Rust & Cargo Caching:** `enable-rust` (default `"true"`) installs the `stable` Rust toolchain via `dtolnay/rust-toolchain` with optional comma-separated `rust-components` and `rust-targets`. When `enable-rust-cache` (default `"true"`) is also enabled, `Swatinem/rust-cache` selects one of three mutually exclusive cache modes: `rust-cache-shared-key` (preferred when non-empty, used by `lint-and-docs` and `dev-release` as `ci-linux`), `rust-cache-prefix-key` (used by `test-matrix`, `coverage`, `pr-benchmark`, and `release` jobs to isolate per-OS or per-target caches), or the default `rust-cache` key when both are empty.
- **Python & Node.js:** `enable-python` (default `"true"`) provisions Python `3.12` via `actions/setup-python`. `enable-node` (default `"false"`) provisions Node.js `22` via `actions/setup-node` with `npm` caching keyed on `editors/vscode/package-lock.json`.
- **Bundled First-Party Libraries:** `restore-bundled-libs` (default `"false"`) restores `crates/solix-toolchain/assets/packages` via `actions/cache` using the key `${{ inputs.bundled-libs-key-prefix }}-${{ runner.os }}-${{ hashFiles('libraries/**', 'crates/solix-common/src/**', 'crates/solix-compilation/src/**', 'crates/solix-toolchain/assets/scripts/**', 'scripts/release/build_default_libraries.py') }}` (where `bundled-libs-key-prefix` defaults to `"solix-bundled"`). The action exports `bundled-libs-cache-hit` from that step so callers can skip rebuilding `solixlib` and other default libraries when the hash matches.

## Failure Modes & Operational Boundaries

Because `rust-cache` and `actions/cache` evaluate `if:` conditions on string equality (`== 'true'` or `!= ''`), callers must pass string-encoded booleans (`"true"` / `"false"`) for `enable-rust`, `enable-rust-cache`, `enable-python`, `enable-node`, and `restore-bundled-libs`. Passing an invalid `rust-components` or `rust-targets` value fails the `dtolnay/rust-toolchain` step immediately.

When `restore-bundled-libs` misses the cache (`bundled-libs-cache-hit != 'true'`), `solix-setup` does not build the libraries itself; downstream steps in [CI](ci.md), [Dev Release](dev_release.md), and [Production Release](production_release.md) inspect `steps.setup.outputs.bundled-libs-cache-hit` and invoke [Library Builder](../publishing/library_builder.md) (`scripts/release/build_default_libraries.py`) before recompiling `solix`.

---

## References

### Uses / Redirects To
- [Workflows Index](README.md) — Parent category index documenting how workflows share `solix-setup`.
- [Library Builder](../publishing/library_builder.md) — Invoked by callers on `bundled-libs-cache-hit != 'true'` to populate `crates/solix-toolchain/assets/packages`.

### Used By / Referenced From
- [Workflows Index](README.md) — Lists `solix-setup` as the shared composite action.
- [Continuous Integration Workflow (`ci.yml`)](ci.md) — Uses `solix-setup` across `pr-risk-audit`, `lint-and-docs`, `test-matrix`, `coverage`, and `pr-benchmark`.
- [Rolling Dev Pre-Release Workflow (`dev-release.yml`)](dev_release.md) — Uses `solix-setup` with `llvm-tools-preview`, `ci-linux` shared cache, and `solix-bundled-dev-all`.
- [Production Release Workflow (`release.yml`)](production_release.md) — Uses `solix-setup` across `prepare-release`, `build-vscode-extension`, `build-bundled-libs`, `benchmark-release`, `build-local-artifacts`, and `sync-wiki`.
