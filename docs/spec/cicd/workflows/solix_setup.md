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

The composite action exposes ten optional string inputs and one output (`bundled-libs-cache-hit`) so lightweight jobs can disable unneeded toolchains while build jobs enable the full stack.

| Input / Output | Default | Effect & Cache Behavior |
| :--- | :--- | :--- |
| `enable-rust` | `"true"` | Installs `stable` Rust via `dtolnay/rust-toolchain` |
| `rust-components` | `""` | Comma-separated `rustup` components (e.g., `rustfmt, clippy` or `llvm-tools-preview`) |
| `rust-targets` | `""` | Comma-separated `rustup` targets (used by cross-platform release jobs) |
| `enable-rust-cache` | `"true"` | Enables `Swatinem/rust-cache` when `enable-rust == 'true'` |
| `rust-cache-shared-key` | `""` | Preferred shared cache key (e.g., `ci-linux`); overrides `rust-cache-prefix-key` |
| `rust-cache-prefix-key` | `""` | Isolated prefix key when `rust-cache-shared-key` is empty; falls back to default key if both empty |
| `enable-python` | `"true"` | Provisions Python `3.12` via `actions/setup-python` |
| `enable-node` | `"false"` | Provisions Node.js `22` with `npm` cache keyed on `editors/vscode/package-lock.json` |
| `restore-bundled-libs` | `"false"` | Restores `crates/solix-toolchain/assets/packages` via `actions/cache` |
| `bundled-libs-key-prefix` | `"solix-bundled"` | Prefix for `${{ prefix }}-${{ runner.os }}-${{ hashFiles('libraries/**', 'crates/solix-common/src/**', 'crates/solix-compilation/src/**', 'crates/solix-toolchain/assets/scripts/**', 'scripts/release/build_default_libraries.py') }}` |
| **Output:** `bundled-libs-cache-hit` | — | Mirrors `steps.bundled-libs-cache.outputs.cache-hit` (`"true"` on cache hit) |

```yaml
- name: Set up Rust, Cargo cache, Python, Node.js, and bundled package cache
  id: setup
  uses: ./.github/actions/solix-setup # zizmor: ignore[self-repository] actionlint v1.7.12 lacks dollar-slash syntax support
  with:
    rust-cache-prefix-key: ci-test-${{ matrix.os }}
    enable-node: "true"
    restore-bundled-libs: "true"
    bundled-libs-key-prefix: solix-bundled
```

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
