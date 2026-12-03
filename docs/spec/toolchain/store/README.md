# Local Package Store Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/`](../../../../../crates/solix-toolchain/src/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies local `~/.solix/` storage for installed packages, standalone binaries, extraction caches, digest helpers, `registry.json`, and embedded stdlib bootstrap.

## Store Components

| Component | Purpose |
| :--- | :--- |
| [Package Store](package_store.md) | Directory hierarchy (`~/.solix/packages/` & `~/.solix/bin/`) |
| [Package Cache](package_cache.md) | SHA-256 keyed sidecar extraction caches |
| [SHA-256 Utils](sha256_utils.md) | Streaming digest helpers |
| [Local Registry](registry.md) | `registry.json` inventory metadata |
| [Bundled Bootstrap](bundled_bootstrap.md) | Automatic first-run `solixlib` extraction |

---

## References

### Uses / Redirects To
- [Local Package & Binary Store Layout](package_store.md) — Manages `~/.solix/packages/<name>-<profile>@<version>/` package installations and `~/.soli
- [Extracted Archive & Native Build Caches](package_cache.md) — Maintains `InMemoryPackageCache`, `FilesystemPackageCache`, and `NoopPackageCache` keyed b
- [Store & Registry SHA-256 Utilities](sha256_utils.md) — Provides streaming SHA-256 hashing (`sha256_bytes`, `sha256_file`, `sha256_hex`) for verif
- [Local Package Registry Index (`registry.json`)](registry.md) — Tracks installed package/binary entries, versions, target kinds, profiles, timestamps, and
- [First-Run Bundled Standard Library Bootstrap](bundled_bootstrap.md) — Automatically installs embedded bundled `solixlib` archives matching the running toolchain
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Queries local store packages.
- [Solixlib Bootstrap](../../solixlib/packaging/bootstrap.md) — Bundled stdlib archive consumer.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain domain.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Scans installed packages.
- [Commands Index](../commands/README.md) — `install`/`uninstall`/`export`/`list`/`clean` target store.
