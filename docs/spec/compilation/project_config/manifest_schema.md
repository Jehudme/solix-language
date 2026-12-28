# Project Manifest Schema (`manifest.yaml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

The Project Manifest Schema defines the canonical YAML 1.2 contract parsed into `ProjectManifest` by `solix-common`. Every Solix project declares its identity, build profiles, native subprojects, lifecycle hooks, dependency requirements, and native library checksums in a single root manifest file, which serves as the authoritative configuration source for `solix build`, `solix compile`, `solix check`, and IDE language services.

Solix enforces strict schema discipline across `ProjectManifest`, `ProjectConfiguration`, `ProfileConfig`, `DependencySpec`, and `NativeTargetConfig` using `#[serde(deny_unknown_fields)]` on nested structures and explicit root-key validation. Unrecognized keys at the root or inside a profile or dependency table are rejected immediately with `E0404` or `E0401`, while vendor-specific metadata is permitted only under `x-*` root keys or the top-level `vars:` anchor table.

> [!IMPORTANT]
> Unknown root keys trigger `E0404` (`ManifestError::UnknownRootField`), missing mandatory `profiles.release` triggers `E0403` (`ManifestError::MissingReleaseProfile`), and any use of the removed `inherits:` key inside a profile triggers `E0402` (`ManifestError::DeprecatedInherits`). See [Manifest Validation Errors](manifest_errors.md) for the complete diagnostic catalog.

Mechanically, `find_manifest_path` probes the project root in canonical priority order (`manifest.yaml`, `manifest.yml`, `manifest.toml`), and `ProjectManifest::from_yaml_str_internal` deserializes the document via `serde_saphyr` with full support for YAML anchors (`&`), aliases (`*`), and merge keys (`<<:`). Once validated, individual profiles are resolved into self-contained `ResolvedProfile` records as specified in [Build Profiles](profiles.md) and passed downstream into [Compilation Options](../inputs/compilation_options.md) and [Project Builder](../bundling/project_builder.md).

## Manifest Discovery and Format Parsing

When locating a project manifest on disk, `find_manifest_path` iterates over `MANIFEST_FILENAMES` (`["manifest.yaml", "manifest.yml", "manifest.toml"]`) and returns the first regular file present in the project root. Reading from disk through `ProjectManifest::from_file` maps any filesystem read failure to `ManifestError::IoError` (`E0405`), then dispatches `.toml` paths to `from_toml_str` for legacy `.slxarc` archive compatibility and all other paths to `from_yaml_str_with_filename`.

YAML parsing runs through `ProjectManifest::from_yaml_str_internal`, which accepts a `require_release_profile` flag. Standard project manifests require `profiles.release` to be present (`require_release_profile = true`), whereas packaged `.slxp` archives inspected via `ProjectManifest::from_packaged_yaml_str` (`require_release_profile = false`) only require at least one active profile so single-profile `debug` or `test` distributions remain valid. During parsing, `serde_saphyr` resolves YAML anchors (`&`), aliases (`*`), and YAML 1.1 merge keys (`<<:`) before serde deserialization constructs `ProjectManifest`.

If deserialization fails, `from_yaml_str_internal` extracts the 1-indexed line and column from the parser error, walks indentation backwards via `extract_yaml_breadcrumb_path` to build a hierarchical key path, and formats a compiler-grade snippet via `ManifestError::ParseFailed` (`E0401`). After deserialization succeeds, root-level `extra_fields` are checked: any key other than `vars` that does not start with `x-` raises `ManifestError::UnknownRootField` (`E0404`). Finally, every dependency version string in each profile is validated with `PackageVersion::parse_constraint`, surfacing malformed version requirements as `E0401` with the exact `profiles.<profile>.dependencies.<dep>.version` breadcrumb.

## Top-Level Root Keys and Project Configuration

At the root of `manifest.yaml`, `ProjectManifest` accepts `configuration:`, `profiles:`, `supported_platforms:`, `native_library_checksums:`, `dynamic_libraries:`, `vars:`, and custom `x-*` vendor extension keys.

The `configuration:` section is mandatory and maps directly to `ProjectConfiguration` (`#[serde(deny_unknown_fields)]`). Its `name` field is required and defines the canonical project and package identifier. Its `version` field defaults to `"0.1.0"` when omitted. Optional metadata fields include `description` (`Option<String>`), `license` (`Option<String>`), and `authors` (`Vec<String>`). A legacy optional `entrypoint` field is accepted on deserialization for backwards compatibility but is omitted during serialization; canonical entrypoints belong inside `profiles.<name>.entrypoint`.

The `profiles:` section maps profile names to `ProfileConfig` tables through `deserialize_manifest_profiles`, allowing empty profile blocks to deserialize as `ProfileConfig::default()`. Every non-packaged project manifest must define `profiles.release` or fail validation with `E0403`.

The `supported_platforms:` root key stores a list of verified platform identifiers (such as `"linux"`, `"macos"`, `"windows"`, `"host"`, or `"universal"`) embedded into packaged archives and checked at load time by `validate_archive_host_compatibility`. The `native_library_checksums:` root key stores a `HashMap<String, String>` mapping native shared library identifiers to their expected cryptographic SHA-256 hex digests, allowing runtime and bundler verification of bundled native binaries. The `dynamic_libraries:` root key declares project-wide dynamic shared library dependencies inherited by profiles that do not override `libraries` or `dynamic_libraries`. Finally, `vars:` holds arbitrary YAML values intended as anchor targets (`&name`) for reuse across profiles without polluting `extra_fields`.

## Profile-Scoped Hooks, Dependencies, and Natives

Each entry under `profiles.<name>` deserializes into `ProfileConfig` (`#[serde(deny_unknown_fields)]`). Alongside compilation flags (`entrypoint`, `kind`, `embed_ast`, `strip_dead_code`, `docs`, `optimization_level` aliased as `opt_level`, `inline_threshold`, `debug_symbols`, `static`, `emit_disassembly`, `jit_mode`, `thread_mode`, `heap_size`, `verify_checksum`, `flags`, `log_level`, `log_output` aliased as `log_file`, `log_format`, `deny_warnings`, `sources`, and `platforms`), a profile declares lifecycle hooks, Solix package dependencies, and native subprojects. `profiles.<name>.docs` defaults to `false` across all baseline profiles (project templates emitted by `solix new` / `solix init` enable `docs: true` on `release` and `docs: false` on `debug` and `test`). `profiles.<name>.thread_mode` (`"os"` or `"fiber"`, default `"os"`) stamps the preferred guest `new Thread()` execution mode into emitted `.slxb` headers (`FLAG_THREAD_MODE_FIBER`). When running multiple packages without an explicit runtime override, `Fiber` takes precedence over `Os`. `profiles.<name>.heap_size` (e.g. `"64MB"`, `"256MB"`, `"1GB"`) stamps the recommended dynamic heap size hint into emitted SLXB 1.6+ headers; `solix run --heap-size` always overrides it, and when running multiple packages without an override the largest value wins.

Compilation flags listed in `profiles.<name>.flags:` (`Vec<String>`) activate [`@Conditional`](../../language/attributes/builtins.md) declarations and can be extended via repeatable `-D` / `--flag <NAME>` CLI options; Solix also automatically injects `__<PROFILE>_PROFILE` (for example `__DEBUG_PROFILE` or `__RELEASE_PROFILE`). Setting `log_format` to `text` or `json` writes the structured compilation log alongside console output when `log_output` / `log_file` is configured.

Lifecycle hooks are declared via `pre_compile:` and `post_compile:`, both typed as `Vec<String>`. Commands listed in `pre_compile:` execute sequentially before native subproject builds and Solix compilation begin, while commands listed in `post_compile:` execute sequentially after `.slxp` archive packaging completes.

Package dependencies are declared under `profiles.<name>.dependencies:` and deserialized by `deserialize_profile_dependencies` into a `BTreeMap<String, DependencySpec>`. Each `DependencySpec` (`#[serde(deny_unknown_fields)]`) supports a semantic `version` constraint string (required unless `github` or `path` is specified, in which case it defaults to `"*"`), an optional `github` repository (`"<owner>/<repo>"`), an optional local `path` directory (mutually exclusive with `github`), an optional `profile` string (defaulting to `"release"`), and an optional `visibility` (`"private"` by default or `"public"`). Resolved dependencies are deterministically pinned with SHA-256 digests in `solix.lock`.

Native CMake or Cargo subprojects are declared under `profiles.<name>.natives:` and deserialized by `deserialize_profile_natives` into a `BTreeMap<String, NativeTargetConfig>`. Each `NativeTargetConfig` (`#[serde(deny_unknown_fields)]`) supports `path` (relative path to the native project root, defaulting to `natives/<key>`), `profile` (`"debug"` or `"release"`, defaulting to the parent Solix profile), `platforms` (OS platform names such as `"linux"`, `"windows"`, `"macos"`, `"universal"`, or `"host"`), `flags` (`Vec<String>` forwarded to CMake or Cargo), `strategy` (`"host"`, `"zigbuild"`, `"docker"`, or `"container"`), `docker` (`Option<bool>`), and `docker_image` (`Option<String>`). Containerized Docker compilation is the default (`NativeTargetConfig::is_docker_strategy()` returns `true` when `docker` is `None` or `Some(true)`, or when `strategy` is `"docker"` or `"container"`). Profile-level `dynamic_libraries:` and `libraries:` lists specify additional external shared libraries required at runtime.

## Canonical Manifest Example

The example below includes every supported manifest field across `ProjectManifest`, `ProjectConfiguration`, `ProfileConfig`, `DependencySpec`, and `NativeTargetConfig`:

```yaml
manifest_version: 1

configuration:
  name: my_app
  version: "0.1.0"
  description: "Sample Solix project"
  license: "Apache-2.0"
  authors: ["Solix Contributor"]
  docs: "docs" # bool (true/false) or relative docs directory path
  # entrypoint: "Main::main" # legacy; prefer profiles.<name>.entrypoint

vars:
  opt_default: 3
  common_sources: &common_sources ["src"]

profiles:
  release:
    entrypoint: "Main::main"
    kind: executable # executable | library
    embed_ast: false
    strip_dead_code: true
    docs: false
    optimization_level: *opt_default # 0..=3 (alias: opt_level)
    inline_threshold: 16
    debug_symbols: false
    static: true
    emit_disassembly: false
    jit_mode: tiered # off | tiered | eager
    thread_mode: os # os | fiber (multi-package merge prefers fiber)
    heap_size: "64MB" # e.g. 32MB, 64MB, 1GB (multi-package merge uses max; overridden by --heap-size)
    rate_limit: 500000 # optional ops/sec cap (alias: max_ops_per_second; multi-package merge uses min; overridden by --rate-limit)
    verify_checksum: false
    log_level: warn # off | error | warn | info | debug | trace
    log_output: "build/release.log" # alias: log_file
    log_format: text # text | json
    deny_warnings: false
    flags: ["RELEASE_FAST"]
    sources: *common_sources
    platforms: ["universal"]
    pre_compile: []
    post_compile: []
    dynamic_libraries: []
    libraries: []
    dependencies:
      solixlib:
        version: "^3.3.0"
        profile: "release"
        visibility: "private" # private | public
      local_helper:
        version: "*"
        path: "../local_helper"
        profile: "release"
        visibility: "public"
      github_pkg:
        version: "4.0.2"
        github: "Jehudme/solix-standart"
        profile: "release"
        visibility: "private"
    natives:
      audio_bridge:
        path: "natives/audio_bridge"
        profile: "release"
        platforms: ["linux", "macos", "windows"]
        flags: []
        strategy: "docker" # host | zigbuild | docker | container
        docker: true
        docker_image: "ghcr.io/example/solix-builder:latest"

supported_platforms: ["linux", "macos", "windows"]
dynamic_libraries: []
native_library_checksums: {}
x-custom:
  owner: "platform-team"
```

---

## References

### Uses / Redirects To
- [Project Config Index](README.md): Parent category overview organizing manifest schema, profiles, target kinds, presets, visibility, and manifest diagnostics.
- [Self-Contained Build Profiles](profiles.md): Details how `ProfileConfig` entries resolve into independent `ResolvedProfile` instances without inheritance.
- [Manifest Validation Errors (`E0401`–`E0406`)](manifest_errors.md): Documents every diagnostic emitted by `ProjectManifest` parsing and root-field validation.
- [Compilation Options](../inputs/compilation_options.md): Specifies the programmatic compiler input struct populated from a resolved manifest profile.
- [Project Builder](../bundling/project_builder.md): Documents how `solix build` executes `pre_compile:`, `natives:`, Solix compilation, and `post_compile:` hooks.

### Used By / Referenced From
- [Project Config Index](README.md): Parent configuration category indexing this schema specification.
- [Toolchain Add Command](../../toolchain/commands/add.md): Modifies `profiles.<name>.dependencies` in `manifest.yaml` when adding packages.
- [Toolchain Check Command](../../toolchain/commands/check.md): Parses and validates `manifest.yaml` profiles prior to semantic checking.
- [Toolchain Compile Command](../../toolchain/commands/compile.md): Resolves `profiles.<name>` settings from `manifest.yaml` for standalone compilation.
- [Toolchain Build Command](../../toolchain/commands/build.md): Reads `configuration:`, `profiles:`, `natives:`, and `native_library_checksums:` to assemble `.slxp` packages.
