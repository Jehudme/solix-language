# Default Library Cross-Builder (`build_default_libraries.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/build_default_libraries.py`](../../../../scripts/release/build_default_libraries.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Default Library Cross-Builder (`scripts/release/build_default_libraries.py`) discovers, topologically orders, compiles, and stages all first-party Solix libraries under `libraries/*` into `crates/solix-toolchain/assets/packages/`. Because the `solix` toolchain embeds standard libraries such as `solixlib` directly into its binary assets, every release and `dev` build depends on this script to produce verified `.slxarc` archives and a machine-readable `bundled_manifest.json` index prior to `cargo build`.

In Solix's single-runner cross-compilation architecture, `build_default_libraries.py` forwards `--target` and `--platform` flags to `solix build`, which compiles native FFI shared libraries inside hermetic Docker containers across Linux, Windows, and macOS triples on a single host runner. As a result, universal multi-platform `.slxarc` archives are produced directly in one pass without requiring multi-runner artifact merging.

> [!NOTE]
> The package archive structure, profile presets, and multi-target `bin/<triple>/` layout compiled by `solix build` are specified in [Solixlib Packaging](../../solixlib/packaging/README.md), [Solixlib Layout](../../solixlib/packaging/layout.md), and [Bundling Index](../../compilation/bundling/README.md).

## CLI Invocation & Flag Reference

Local builds target the current host (`--target host`), while release workflows omit `--target` with `--no-install` to produce universal multi-platform `.slxarc` archives via Docker cross-compilation.

```bash
# Build host-only release libraries and install into local ~/.solix/packages/
python3 scripts/release/build_default_libraries.py \
  --profiles release \
  --target host \
  --solix-binary target/debug/solix

# Build universal cross-platform release archives without host installation (release.yml)
python3 scripts/release/build_default_libraries.py \
  --profiles release \
  --no-install \
  --solix-binary target/release/solix
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--libraries-dir <dir>` | `libraries/` | Directory scanned for first-party library subdirectories. |
| `--output-dir <dir>` | `crates/solix-toolchain/assets/packages` | Destination directory for staged `.slxarc` folders and `bundled_manifest.json`. |
| `--profiles <csv>` | `release` | Comma-separated profiles to build (e.g., `release` or `release,debug`). |
| `--install` / `--no-install` | `--install` | Install host-compatible built archives into `~/.solix/packages/` (skipped automatically for cross-targets). |
| `--solix-binary <path>` | Auto-resolved | Explicit path or command to invoke `solix`. |
| `--target <triple>` | `None` | Target triple, comma-separated list, or `host` forwarded to `solix build`. |
| `--platform <filter>` | `None` | Platform filter (e.g., `linux,windows` or `macos`) forwarded to `solix build`. |

## Discovery, Manifest Parsing & Topological Ordering

`discover_libraries` scans `--libraries-dir` (defaulting to `libraries/`) in sorted order for subdirectories containing `manifest.yaml`, `manifest.yml`, or `manifest.toml`. YAML manifests are parsed by `_parse_yaml_manifest_summary` using stdlib string scanning to extract `configuration.name`, `configuration.version` (defaulting to `0.1.0`), and `profiles.release.dependencies`; TOML manifests fall back to `tomllib`. Entries lacking a package name are skipped.

Before any compilation begins, `topological_sort` performs a deterministic depth-first search over the discovered dependency graph, raising a `RuntimeError` if a cyclic dependency is detected. Ordering dependencies before consumers guarantees that when a library builds for the host platform with `--install` enabled, its prerequisite archives are already installed in the local `~/.solix/packages/` store when downstream libraries resolve their imports.

## Cross-Platform Building, Host Installation & Staging

The script resolves the `solix` CLI executable in priority order: `--solix-binary`, the `SOLIX_BIN` environment variable, `target/debug/solix(.exe)`, `target/release/solix(.exe)`, or `cargo run --bin solix --`. For each library in topological order and each comma-separated profile in `--profiles` (default `release`), `build_library` executes `solix build <library_dir> --profile <profile>`, appending `--target <triple>` and `--platform <filter>` when specified.

After `solix build` succeeds, the script locates `<library_dir>/build/<profile>/<name>.slxarc` (falling back to `<library_dir>/build/<name>.slxarc`) and copies it to `<output_dir>/<name>-<profile>@<version>/<name>.slxarc`. When `--install` is enabled (the default), `is_cross_target_triple` checks `--target`, `SOLIX_TARGET_TRIPLE`, and `--platform`; host-only builds run `solix install <archive> --profile <profile> --force` into the local store, whereas cross-platform or multi-target builds skip host installation to avoid installing foreign native binaries onto the host runner.

Finally, any stale subdirectories inside `--output-dir` not belonging to the current build's `expected_folders` set are removed, and `bundled_manifest.json` (`schema_version: 1`) is written with each package's `name`, `version`, `profile`, `archive_rel_path`, `sha256`, and `size_bytes`.

> [!IMPORTANT]
> Pruning stale directories in `--output-dir` ensures that version bumps or `--profiles` changes never leave orphaned `.slxarc` archives embedded into `crates/solix-toolchain/assets/packages/`.

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Solixlib Packaging](../../solixlib/packaging/README.md) — Specifies the `libraries/solixlib` package structure and profile presets built by this script.
- [Solixlib Layout](../../solixlib/packaging/layout.md) — Specifies the target-qualified `bin/<triple>/` native layout staged inside `.slxarc` archives.
- [Bundling Index](../../compilation/bundling/README.md) — Specifies `.slxp` and `.slxarc` ZIP archive packaging and manifest normalization.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `build_default_libraries.py` as the primary first-party library builder.
- [Dev Release Workflow](../workflows/dev_release.md) — Invokes `build_default_libraries.py` to stage universal standard libraries before building `dev` toolchain binaries.
- [Production Release Workflow](../workflows/production_release.md) — Invokes `build_default_libraries.py` during official `master` release packaging.
- [Bundled Packages Merger (`merge_bundled_packages.py`)](bundle_merger.md) — Legacy multi-runner merger superseded by `build_default_libraries.py` Docker cross-compilation.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `library_builder.md` for how `solixlib` profiles compile into universal toolchain assets.
- [CICD Architecture](../../../architecture/cicd.md) — Documents Docker-based universal library staging in the release pipeline.
