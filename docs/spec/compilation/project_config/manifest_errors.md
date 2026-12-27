# Manifest Validation Errors (`E0401`–`E0405`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/diagnostics/manifest.rs`](../../../../crates/solix-common/src/diagnostics/manifest.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Manifest validation errors (`E0401`–`E0405`) are structured `miette::Diagnostic` failures emitted by `solix-common` when reading, parsing, or validating `manifest.yaml` (or legacy `manifest.toml`). Every variant of `ManifestError` carries a standardized `E040x` error code, a `solix::manifest::*` diagnostic identifier, optional 1-indexed line and column coordinates, and an actionable help message.

Because raw YAML deserialization errors from `serde_saphyr` often report generic missing-field or unknown-field messages without context, `solix-common` enriches failures with hierarchical YAML breadcrumb paths and compiler-grade source snippets. This design lets developers pinpoint whether a malformed key resides under `configuration`, `profiles.<name>`, `profiles.<name>.dependencies.<dep>`, or `profiles.<name>.natives.<native>` without manually counting indentation levels.

> [!NOTE]
> All `E0401`–`E0405` errors are wrapped into `EmissionError` when returned from `ProjectManifest::from_file` and `ProjectManifest::from_yaml_str`, allowing CLI commands and [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) to render them uniformly alongside compiler pipeline errors.

For the schema rules that govern valid keys and profile structures, see [Project Manifest Schema](manifest_schema.md) and [Self-Contained Build Profiles](profiles.md).

## Diagnostic Architecture and Breadcrumb Enrichment

`ManifestError` in `crates/solix-common/src/diagnostics/manifest.rs` implements `thiserror::Error` and `miette::Diagnostic`, exposing `error_code()`, `line()`, `column()`, and `field_path()` accessors. When `serde_saphyr::from_str` fails inside `ProjectManifest::from_yaml_str_internal`, the parser's line number is passed to `extract_yaml_breadcrumb_path`, which scans backwards through decreasing indentation levels to reconstruct the active YAML key hierarchy.

That breadcrumb slice is then passed to `enrich_manifest_error_message`. If the breadcrumb begins with `profiles.<profile_name>.dependencies.<dep_name>`, `profiles.<profile_name>.natives.<native_name>`, `profiles.<profile_name>`, or `configuration`, missing-field, unknown-field, and invalid-type messages are rewritten into domain-specific sentences naming the exact dependency, native target, or profile, and `field_path` is populated with the dotted path. For post-deserialization checks (`E0402`, `E0403`, `E0404`), `render_source_snippet` formats a three-to-four-line guttered source excerpt with a `^` caret aligned to the offending key.

## Error Code Catalog

### E0401 — `ParseFailed`

`E0401` (`solix::manifest::parse_error`) is emitted whenever `manifest.yaml` fails YAML syntax parsing, serde schema deserialization, or semantic constraint validation on a parsed field. Common triggers include invalid YAML indentation, wrong value types, missing required fields (such as `configuration.name` or a dependency's `version`), unrecognized keys inside `#[serde(deny_unknown_fields)]` structs (`ProjectConfiguration`, `ProfileConfig`, `DependencySpec`, `NativeTargetConfig`), and malformed semantic version constraints in `profiles.<name>.dependencies.<dep>.version` rejected by `PackageVersion::parse_constraint`. Legacy `manifest.toml` files containing removed `[info]`, `[entrypoints]`, `[build]`, or `[profile.<name>]` sections also emit `E0401`. To resolve `E0401`, inspect the rendered source snippet and `field_path` breadcrumb and align the entry with [Manifest Schema](manifest_schema.md).

### E0402 — `DeprecatedInherits`

`E0402` (`solix::manifest::deprecated_inherits`) is emitted when any profile under `profiles.<name>` declares the removed `inherits` property. Solix profiles are strictly self-contained (`ResolvedProfile`), so cross-profile inheritance is forbidden. `ProjectManifest::from_yaml_str_internal` detects `profile_config.inherits.is_some()`, locates `inherits:` within that profile via `find_keyword_in_profile`, and renders a caret snippet pointing to the key. To resolve `E0402`, remove `inherits:` and configure the profile explicitly, or share common blocks using YAML anchors (`&`), aliases (`*`), and merge keys (`<<:`).

### E0403 — `MissingReleaseProfile`

`E0403` (`solix::manifest::missing_release_profile`) is emitted when a standard project manifest does not define `profiles.release`, or when a packaged `.slxp` manifest parsed via `from_packaged_yaml_str` defines zero profiles under `profiles:`. `from_yaml_str_internal` locates the `profiles:` key via `find_key_location` and renders a snippet explaining the requirement. To resolve `E0403`, add a `release:` profile entry under `profiles:` in `manifest.yaml`.

### E0404 — `UnknownRootField`

`E0404` (`solix::manifest::unknown_field`) is emitted when the root level of `manifest.yaml` contains an unrecognized key that is neither `vars` nor a vendor extension prefixed with `x-`. The expected root keys are `configuration`, `profiles`, `supported_platforms`, `native_library_checksums`, and `dynamic_libraries` (plus `vars` and `x-*`). `from_yaml_str_internal` locates the offending root key with `find_key_location` and renders a snippet pointing to it. To resolve `E0404`, remove the unrecognized key, move it into the appropriate section, or prefix custom metadata keys with `x-`.

### E0405 — `IoError`

`E0405` (`solix::manifest::io_error`) is emitted by `ProjectManifest::from_file` when reading the manifest file from disk fails due to an operating system I/O error (such as a missing file, broken symlink, or insufficient read permissions). Because no file contents were read, `line()`, `column()`, and `field_path()` return `None`, and the diagnostic reports the target `path` and underlying OS `reason`. To resolve `E0405`, verify that `manifest.yaml` exists at the expected path and has readable file permissions.

### E0406 — `UnsupportedManifestVersion`

`E0406` (`solix::manifest::unsupported_manifest_version`) is emitted by `ProjectManifest` when `manifest_version` is `0` or exceeds `SUPPORTED_MANIFEST_VERSION` (`1`). To resolve `E0406`, upgrade your Solix toolchain or set `manifest_version: 1`.

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent manifest configuration group organizing schema, profiles, and validation diagnostics.
- [Project Manifest Schema (`manifest.yaml`)](manifest_schema.md) — Defines the valid root keys, `configuration:`, `profiles:`, `dependencies:`, and `natives:` fields enforced by `E0401` and `E0404`.
- [Self-Contained Build Profiles](profiles.md) — Explains the self-contained profile contract enforced by `E0402` and `E0403`.
- [Diagnostics Index](../diagnostics/README.md) — Overall compiler and manifest diagnostics catalog.

### Used By / Referenced From
- [Project Config Index](README.md) — Manifest configuration rules.
- [Diagnostics Index](../diagnostics/README.md) — Registered `E0401`–`E0405` error range.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — IDE error URLs and `miette` diagnostic mapping.
