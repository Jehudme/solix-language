# Bundled Packages Merger (`merge_bundled_packages.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/release/merge_bundled_packages.py`](../../../../scripts/release/merge_bundled_packages.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Bundled Packages Merger (`scripts/release/merge_bundled_packages.py`) is a `[DEPRECATED]` utility retained exclusively for backward compatibility and archival merge testing. Its original purpose was to combine platform-specific `.slxarc` archives produced by separate OS CI runners into unified cross-platform `.slxarc` packages with a recomputed `bundled_manifest.json` index.

Solix's active release pipeline supersedes multi-runner merging with single-runner Docker containerized cross-compilation in [Default Library Cross-Builder (`build_default_libraries.py`)](library_builder.md), which produces universal `.slxarc` archives directly on one host. When `merge_bundled_packages.py` is invoked, it emits a deprecation warning to `stderr` before executing the deterministic archive merge pipeline.

> [!WARNING]
> `merge_bundled_packages.py` is deprecated for production CI pipelines. New workflows must invoke `build_default_libraries.py` with Docker cross-compilation rather than splitting library builds across OS runners.

## CLI Invocation & Flag Reference

```bash
# Merge platform-specific bundled package directories into a universal output directory
python3 scripts/release/merge_bundled_packages.py \
  --input-dirs /tmp/bundled-linux /tmp/bundled-windows /tmp/bundled-macos \
  --output-dir /tmp/bundled-universal \
  --profiles release \
  --require-targets x86_64-unknown-linux-gnu,x86_64-pc-windows-gnu,aarch64-apple-darwin
```

| Flag | Default | Behavior |
| :--- | :--- | :--- |
| `--input-dirs <dirs...>` | Required | One or more platform bundled-package roots containing `<name>-<profile>@<version>/*.slxarc`. |
| `--output-dir <dir>` | Required | Destination directory for merged universal `.slxarc` archives and `bundled_manifest.json`. |
| `--require-targets <csv>` | `None` | Comma-separated target triples required in every merged archive (raises `RuntimeError` if missing). |
| `--profiles <csv>` | All profiles | Comma-separated profiles to merge (e.g., `release`). |

## Archive Discovery & Native Binary Qualification

`merge_bundled_directories` scans all `--input-dirs` for subdirectories matching `<name>-<profile>@<version>` containing `.slxarc` files, optionally filtering by `--profiles` (defaulting to `all`). Archives sharing the same `(folder_name, archive_filename)` key are grouped and passed to `merge_package_group`.

Inside `merge_package_group`, each input ZIP archive is unpacked in memory and its entries are partitioned into three buckets:
- **Manifest files** (`manifest.yaml`, `manifest.yml`, `manifest.toml`), where the first encountered manifest provides the base metadata.
- **Native binaries** (`bin/` or `lib/` entries ending in `.so`, `.dll`, or `.dylib`): paths already containing a target directory (`bin/<triple>/<file>` or `lib/<triple>/<file>`) are canonicalized to `bin/<triple>/<file>`, while unqualified native entries are held separately. If an archive contains only unqualified native binaries and resides under a parent directory named `bundled-packages-<triple>`, `infer_triple_from_archive_path` promotes them to `bin/<triple>/<file>`.
- **Static entries** (all non-`lib/` bytecode and resource files), deduplicated by relative path via `setdefault`.

Unqualified native binaries whose basename already exists in a target-qualified `bin/<triple>/` entry are discarded so universal archives never mix unattributed host libraries with target-qualified binaries.

## Target Verification, Checksum Recomputation & Atomic Output

If `--require-targets` is provided as a comma-separated list of target triples, `merge_package_group` verifies that every required triple appears in `present_targets` and raises a `RuntimeError` if any target is missing. It maps `present_targets` through `TRIPLE_TO_PLATFORM` (`linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `macos-x86_64`, `macos-aarch64`, or `universal` fallback) to populate `supported_platforms`.

The merger then computes lowercase SHA-256 digests (`native_library_checksums`) across all retained native binaries in sorted path order, strips any prior `supported_platforms` or `native_library_checksums` sections from the base manifest (`strip_yaml_native_checksum_section` for YAML, `strip_native_checksum_section` for TOML), and injects the newly computed platform list and checksum map. Entries are written in sorted key order to a temporary `.merge_*.slxarc` file with deterministic ZIP timestamps `(2026, 1, 1, 0, 0, 0)`, `0o755` permissions on native binaries, and `0o644` on all other files, before atomically moving into `--output-dir` and writing `bundled_manifest.json` (`schema_version: 1`).

---

## References

### Uses / Redirects To
- [Publishing Index](README.md) — Parent category overview organizing all release and documentation publishing tools.
- [Default Library Cross-Builder (`build_default_libraries.py`)](library_builder.md) — Active replacement that builds universal `.slxarc` archives directly via Docker cross-compilation.
- [Bundling Index](../../compilation/bundling/README.md) — Defines `.slxarc` ZIP container layout and native checksum verification.

### Used By / Referenced From
- [Publishing Index](README.md) — Indexes `merge_bundled_packages.py` as a deprecated archival-merge utility.
- [CICD Architecture](../../../architecture/cicd.md) — Notes the historical transition from multi-runner merging to single-runner Docker cross-compilation.
