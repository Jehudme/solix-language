# Toolchain Store Auto-Bootstrap

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/assets.rs`](../../../../crates/solix-toolchain/src/assets.rs), [`crates/solix-toolchain/assets/packages/bundled_manifest.json`](../../../../crates/solix-toolchain/assets/packages/bundled_manifest.json) |
| **Last Verified** | `2026-12-03` |

## Summary

The toolchain store auto-bootstrap mechanism guarantees that every `solix` CLI installation can compile and run standard-library projects offline without a separate package-download step. At toolchain compile time, `build.rs` reads [`crates/solix-toolchain/assets/packages/bundled_manifest.json`](../../../../crates/solix-toolchain/assets/packages/bundled_manifest.json) (`schema_version: 1`, which pins `solix` at `version: "2.3.0"` and `profile: "release"` via `archive_rel_path: "solix-release@2.3.0/solix.slxarc"`) and packs the archive bytes directly into the `solix` executable.

During CLI startup, `PackageRegistry::load_or_sync` invokes `assets::ensure_bundled_packages_installed` before resolving project dependencies. On the first invocation for a given toolchain version, the bootstrapper locates or materializes the bundled archives, unpacks them into `~/.solix/packages/<name>-<profile>@<version>/` with strict Zip-Slip path sanitization, updates `registry.json`, and writes a version-stamped sentinel file named `.bundled_bootstrapped_v<CARGO_PKG_VERSION>`.

Steady-state CLI invocations observe the sentinel file and return immediately with negligible overhead. When a user upgrades the `solix` binary to a new version, the new version's sentinel is absent, triggering automatic re-extraction over stale bundled archives, while freestanding `--no-std` projects and air-gapped CI environments can bypass `solixlib` injection or auto-bootstrap explicitly.

> [!TIP]
> Air-gapped CI runners and immutable container builds can pre-seed `~/.solix/packages/` via `solix install --bundled` and export `SOLIX_NO_AUTO_BOOTSTRAP=1` to disable runtime extraction checks completely. For the toolchain-side storage internals, see [Bundled Bootstrap](../../toolchain/store/bundled_bootstrap.md).

## Build-Time Embedding and Target Filtering

When `solix-toolchain` is built, `build.rs` collects the packages listed in `bundled_manifest.json` and generates `EMBEDDED_BUNDLED_MANIFEST` and `EMBEDDED_BUNDLED_PACKAGES_PACK` inside `OUT_DIR/embedded_assets.rs`. The packed blob uses a compact binary framing format consisting of a 4-byte little-endian entry count followed by `(u32 path_len, u32 data_len, utf8_rel_path, payload_bytes)` records decoded at runtime by `decode_packed_assets`.

For single-target end-user installers built with `SOLIX_STRIP_FOREIGN_BUNDLED_LIBS=1`, `build.rs` invokes `filter_slxarc_for_target` on each bundled `.slxarc` container before embedding. That pass strips non-matching target triple directories from `bin/` and updates the staged manifest metadata accordingly, shrinking the CLI binary while retaining full multi-target packs when cross-compilation installers are built.

## Six-Step Resolution and Store Materialization

Before installing bundled packages, `resolve_bundled_packages_dir` searches six locations in priority order:

1. An existing directory specified by the `SOLIX_BUNDLED_PACKAGES_DIR` environment variable.
2. A sibling `<exe_dir>/assets/packages/` directory containing `.slxarc` or `.slxp` archives (unless `SOLIX_FORCE_EMBEDDED_ASSETS` is `1` or `true`).
3. A parent-relative `<exe_dir>/../assets/packages/` directory.
4. The compile-time `CARGO_MANIFEST_DIR/assets/packages/` directory for local development builds.
5. Materialized embedded bytes decoded from `EMBEDDED_BUNDLED_PACKAGES_PACK` into `$SOLIX_HOME/cache/bundled_packages/` (or `~/.solix/cache/bundled_packages/`).
6. A workspace fallback at `<current_dir>/crates/solix-toolchain/assets/packages/`.

To prevent re-entrant loops when package installation itself loads `PackageRegistry::load_or_sync`, `ensure_bundled_packages_installed` acquires an `AtomicBool` compare-exchange guard (`IS_BOOTSTRAPPING` with `Ordering::SeqCst`) paired with a RAII `BootstrapGuard`. Each discovered archive is extracted through `SlxarcArchive` into `~/.solix/packages/<name>-<profile>@<version>/` (producing synchronized `.slxarc` and `.slxp` artifacts), registered in `registry.json`, and finalized by creating `.bundled_bootstrapped_v<CARGO_PKG_VERSION>`. Automatic bootstrap passes `override_existing = true`, `strict_missing = false`, and `quiet = true` so toolchain upgrades overwrite older bundled `solixlib` versions seamlessly.

## Environment Controls and Freestanding `--no-std` Projects

Several environment variables and CLI flags govern bootstrap and standard-library attachment:

* **`SOLIX_NO_AUTO_BOOTSTRAP`:** Setting this variable to `1`, `true`, or `yes` skips automatic bootstrap completely.
* **`SOLIX_FORCE_AUTO_BOOTSTRAP`:** Setting this variable to `1` or `true` allows auto-bootstrap to populate a custom `--pkg-dir` store that differs from the default `resolve_package_store_dir(None)` path.
* **`SOLIX_HOME`:** Overrides the base `.solix` directory used for cache materialization (`$SOLIX_HOME/cache/bundled_packages/`).
* **`solix new --no-std` (`--no-default-deps`):** During workspace scaffolding, `execute_new_package` normally calls `assets::default_bundled_solix_version()` to pin `solix: { version: "2.3.0", profile: release }` under a shared `&dependencies` YAML anchor. Passing `--no-std` omits `solix` from `manifest.yaml` altogether, producing a freestanding binary that relies only on language types and runtime builtins.

## Usage Example

A standard project scaffolded without `--no-std` automatically receives the pinned `solix` dependency (`2.3.0`, `release` profile) materialized by the bootstrapper and can immediately import standard-library namespaces:

```solix
package bootstrap_demo;

import solix.io.Console;
import solix.system.Environment;

public class Main {
    public static int32 main() {
        String platform_name = Environment::os_name();
        Console::println("Bootstrapped solixlib running on: " + platform_name);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Packaging Index](README.md) — Parent category overview for standard-library packaging and distribution.
- [Solixlib Package & Root Manifest Layout](layout.md) — Defines the `solix-release@2.3.0` archive structure extracted by the bootstrapper.
- [Bundled Bootstrap](../../toolchain/store/bundled_bootstrap.md) — Toolchain-tier specification of `crates/solix-toolchain/src/assets.rs` and `write_bytes_if_changed`.
- [Local Package & Binary Store Layout](../../toolchain/store/package_store.md) — Defines the `~/.solix/packages/` directory structure populated during bootstrap.
- [Local Package Registry Index (`registry.json`)](../../toolchain/store/registry.md) — Records installed packages and triggers `ensure_bundled_packages_installed` on load.
- [`solix new` Command](../../toolchain/commands/new.md) — Documents `--no-std` / `--no-default-deps` and default `solix` dependency anchor generation.

### Used By / Referenced From
- [Packaging Index](README.md) — Indexes this specification as the offline standard-library provisioning contract.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References this page for first-run `solix.slxarc` materialization and `--no-std` opt-outs.
- [Bundled Bootstrap](../../toolchain/store/bundled_bootstrap.md) — Cross-references this specification for the `solixlib` package side of the bootstrap contract.
