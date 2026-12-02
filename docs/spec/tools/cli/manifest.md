# Solix Project Manifest (`manifest.yaml`) Specification

The `manifest.yaml` file is the declarative configuration descriptor for Solix projects, applications, and libraries. It defines package identity, self-contained build profiles, platform target expansion, pre/post compilation command hooks, auto-detected Cargo and CMake native subprojects, and dependency requirements.

> [!NOTE]
> `solix` also supports reading legacy `manifest.toml` manifests inside existing packages during migration, while `manifest.yaml` (and `manifest.yml`) takes priority when present.

---

## Schema Overview

A complete `manifest.yaml` document structure:

```yaml
configuration:
  name: my_project
  version: "0.1.0"
  description: High-performance Solix application with native bindings
  license: Apache-2.0
  authors:
    - Jane Developer <jane@example.com>
    - Solix Core Team

profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
    platforms:
      - all
    sources:
      - src
    pre_compile:
      - cmake --version
    natives:
      my_native:
        profile: release
    dependencies:
      solix:
        version: "2.1.1"
        profile: release
      raylib:
        version: "5.6.1"
        profile: release

  debug:
    entrypoint: Main::main
    optimization_level: 0
    sources:
      - src
    platforms:
      - host
    natives:
      my_native:
        profile: debug

  test:
    entrypoint: TestRunner::test
    optimization_level: 0
    sources:
      - tests
    platforms:
      - host
    dependencies:
      testlib:
        version: "1.0.0"
        profile: release
```

---

## YAML Reusable Variables (`vars`, Anchors & Aliases)

Because `manifest.yaml` parses standard YAML, you can declare reusable values once in the optional top-level `vars:` mapping (or any `x-*` vendor extension mapping) using YAML anchors (`&name`), aliases (`*name`), and YAML merge keys (`<<:`):

* `vars:` and `x-*` top-level mappings are ignored by strict schema validation (`deny_unknown_fields`).
* Anchors and aliases avoid duplicating version strings, shared dependency maps, or platform lists across self-contained profiles.

---

## Section & Field Specifications

### 1. `configuration` Mapping (Required)

Contains foundational metadata identifying the package and its authors.

| Field | Type | Required | Default | Description |
|---|---|---|---|---|
| `name` | String | **Yes** | — | Unique package identifier. Must be a valid identifier (alphanumeric, underscores, hyphens). |
| `version` | String | No | `"0.1.0"` | Semantic version string adhering to SemVer 2.0 (`MAJOR.MINOR.PATCH`). |
| `description` | String | No | `None` | Human-readable summary of the package. |
| `license` | String | No | `None` (`"Apache-2.0"` in `solix new`) | SPDX license identifier (e.g., `Apache-2.0`, `MIT`). |
| `authors` | List of Strings | No | `[]` | List of author names or name/email pairs. |

---

### 2. `profiles` Mapping & Self-Contained Profiles (Required)

Profiles govern compiler optimization, AST function inlining, debug symbol emission, linking modes, source directory discovery, compilation hooks, native subprojects, and profile-specific dependencies.

#### Self-Contained Profile Rules (Zero Inheritance):
1. **No `inherits`:** Every profile under `profiles.<name>` is completely self-contained. Declaring `inherits` in `manifest.yaml` is explicitly rejected with a schema error.
2. **Optimization-Level-Driven Defaults (`optimization_level: 0..=3`):** When `optimization_level` is omitted in a declared profile, it defaults to `0`. Any omitted compiler/linker setting is derived automatically from `optimization_level`, while any explicitly declared profile key overrides the derived value:
   | Derived Field | `opt = 0` | `opt = 1` | `opt = 2` | `opt = 3` | Explicit Override |
   |---|---|---|---|---|---|
   | `inline_threshold` | `0` | `4` | `8` | `16` | `inline_threshold` |
   | `debug_symbols` | `true` | `true` | `false` | `false` | `debug_symbols` |
   | `static` | `false` | `false` | `true` | `true` | `static` |
   | `emit_disassembly` | `true` | `false` | `false` | `false` | `emit_disassembly` |
   | `jit_mode` | `"off"` | `"tiered"` | `"tiered"` | `"tiered"` | `jit_mode` |
   | `bytecode_optimization` | `false` | `true` | `true` | `true` | *(driven by `optimization_level`)* |
   | `verify_checksum` | `false` | `false` | `!static` | `!static` | `verify_checksum` |

   Baseline structural defaults per profile name (`entrypoint`, `sources`, `platforms`):
   * `release`: `sources: ["src"]`, `platforms: ["all"]`, `entrypoint: "Main::main"`
   * `debug`: `sources: ["src"]`, `platforms: ["host"]`, `entrypoint: "Main::main"`
   * `test`: `sources: ["src", "tests"]`, `platforms: ["host"]`, `entrypoint: "TestRunner::test"`
   * Custom profile names: use the debug baseline (`entrypoint: "Main::main"`, `sources: ["src"]`, `platforms: ["host"]`).
3. **Profile Validation:** Requesting an undeclared custom profile name (not `release`, `debug`, or `test`) produces an immediate resolution error.

#### Profile Options:

| Key | Type | Default | Description |
|---|---|---|---|
| `kind` | String | `"executable"` | Target kind (`"executable"` requires an entrypoint and omits export AST by default; `"library"` embeds export AST and leaves AST dead-code stripping off by default). |
| `entrypoint` | String | `"Main::main"` (`"TestRunner::test"` for `test`, `None` for `library` when omitted) | Canonical fully-qualified entry point method. |
| `embed_ast` | Boolean | `false` (`executable`) / `true` (`library`) | Embeds `SLXAST01` export AST metadata so downstream projects can import this binary. |
| `strip_dead_code` | Boolean | `opt >= 2` (`executable`) / `false` (`library`) | Enables pre-emission AST dead-code pruning (requires a valid entrypoint; triggers `E0310` otherwise). |
| `optimization_level` | Integer | `0` | Bytecode optimizer level (`0..=3`, alias `opt_level`), driving derived defaults unless explicitly overridden. |
| `inline_threshold` | Integer | Derived (`0`/`4`/`8`/`16`) | Maximum statement count for AST inlining. |
| `debug_symbols` | Boolean | Derived (`opt <= 1`) | Emits source line mappings and debug symbols in `.slxb`. |
| `static` | Boolean | Derived (`opt >= 2`) | Static linking mode (relocates dependency bytecode). |
| `emit_disassembly` | Boolean | Derived (`opt == 0`) | Writes human-readable `.slxasm` register VM disassembly alongside `.slxb`. |
| `jit_mode` | String | Derived (`"off"` at `opt == 0`, `"tiered"` for `opt >= 1`) | Per-function Cranelift JIT mode stamped into `.slxb` v1.1 (`"off"`, `"tiered"`, or `"eager"`). |
| `verify_checksum` | Boolean | Derived (`opt >= 2 && !static`) | Validates and embeds dependency cryptographic SHA-256 hashes (automatically bypassed when `static: true` embeds dependencies directly). |
| `sources` | List of Strings | `["src"]` (`["src", "tests"]` for `test`) | Recursive directory paths to discover `.slx` source files. |
| `platforms` | List of Strings | `["all"]` (`release`) / `["host"]` (`debug`/`test`) | OS names or architecture targets (see Platform Expansion below). |
| `pre_compile` | List of Strings | `[]` | Shell/tool commands run sequentially before native and Solix compilation. |
| `post_compile` | List of Strings | `[]` | Shell/tool commands run sequentially after `.slxp` package packaging. |
| `dependencies` | Mapping | `{}` | Profile-scoped dependency map (`name -> { version, profile, visibility }`, where `visibility` defaults to `private` and `public` re-exports the dependency across unbroken public chains). |
| `natives` | Mapping | `{}` | Native subprojects compiled automatically for this profile. |
| `libraries` | List of Strings | `[]` | External pre-compiled shared libraries (`.so`, `.dll`, `.dylib`) verified across all profile target platforms under `bin/<target_triple>/`. |
| `dynamic_libraries` | List of Strings | `[]` | Runtime dynamic shared library dependencies staged alongside the package. |

---

### 3. OS-to-All-Architectures Platform Expansion (`platforms`)

Specifying an OS name under `platforms` automatically expands to compile every architecture supported for that OS:

| Token | Expanded Targets |
|---|---|
| `linux` | `linux-x86_64`, `linux-aarch64` (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`) |
| `macos` / `apple` / `darwin` | `macos-x86_64`, `macos-aarch64` (`x86_64-apple-darwin`, `aarch64-apple-darwin`) |
| `windows` / `win` | `windows-x86_64` (`x86_64-pc-windows-gnu`) |
| `all` | All 5 desktop targets (`linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `macos-x86_64`, `macos-aarch64`) |
| `host` | The current host target |

Explicit `<os>-<arch>` identifiers (such as `linux-aarch64`) or full triples are also accepted.

---

### 4. Auto-Detected Native Subprojects (`natives`)

Under `profiles.<name>.natives.<key>`, each native entry omits any explicit `type` field — Solix detects the backend automatically from the native directory (`path`, defaulting to `natives/<key>`):

1. If `Cargo.toml` exists in the native directory -> built with Cargo. When `[features]` defines `solix-native`, `solix build` automatically enables `--features solix-native` and sets `SOLIX_NATIVE_BUILD=1`.
2. Else if `CMakeLists.txt` exists in the native directory -> built with CMake. `solix build` automatically configures `-DSOLIX_NATIVE_BUILD=ON` and sets `SOLIX_NATIVE_BUILD=1` (plus `SOLIX_FFI_SOURCE_DIR` if a local checkout `ffi/c` exists).

Native subprojects strictly inherit the parent profile's `platforms` setting. All built and pre-compiled native shared libraries are staged exclusively into `bin/<target_triple>/`.

| Native Key Field | Type | Default | Description |
|---|---|---|---|
| `path` | String | `natives/<key>` | Relative path from project root to the native Cargo or CMake directory. |
| `profile` | String | Parent Solix profile | Native optimization profile (`debug` or `release`). |
| `flags` | List of Strings | `[]` | Extra CMake (`-D...`) or Cargo (`--features ...`) flags. |
| `strategy` | String | `"docker"` | Mandated compilation strategy (`"docker"` / `"container"`). |
| `docker` | Boolean | `true` | Containerized cross-compilation default (`cross` for Rust, `dockcross` for CMake). |
| `docker_image` | String | Standard image | Custom Docker container image override. |

> [!NOTE]
> **Native Autoloading Convention (`__native_<name>`):**
> Solix automatically registers native FFI modules whose library filenames begin with `__native_<name>.<extension>` (or `lib__native_<name>.<extension>`). Auxiliary shared libraries packaged in `bin/<target_triple>/` that do not follow this prefix are copied for dynamic linking but are not registered as Solix FFI modules.

> [!NOTE]
> **Mandatory Containerized Cross-Compilation (`docker: true`):**
> Containerized compilation executes all native subproject builds inside standardized containers (`ghcr.io/cross-rs/*` and `dockcross/*` for Linux/Windows, plus the auto-provisioned OSXCross image `solix/apple-darwin-cross:15.5-ubuntu` for `x86_64-apple-darwin` and `aarch64-apple-darwin`). Containerized execution is mandated for all native subprojects to eliminate host cross-compiler prerequisites (`cmake`, `zig`, `mingw-w64`, Xcode) and prevent microarchitecture instruction set leaks (such as unconstrained AVX2/AVX-512).
> Containerized toolchain caches (`build/.cache/cargo-docker` and `build/.cache/cmake-docker`) are isolated from host compilation directories to prevent host-compiled build scripts from leaking into container environments.

---

### 5. Packaged `.slxp` Metadata, `supported_platforms` & `native_library_checksums` (Generated)

During `.slxp` packaging, `solix build` writes a slim packaged `manifest.yaml` containing only `configuration`, the single active profile's runtime metadata (`entrypoint`, `dependencies`, `dynamic_libraries` — stripping unrelated profiles, `sources`, `natives`, `pre_compile`/`post_compile`, and compile-time optimization flags), top-level `supported_platforms`, and cryptographic FIPS 180-4 SHA-256 digests (`native_library_checksums`) across host and cross-compiled target directories (`bin/<target_triple>/`):

```yaml
supported_platforms:
  - linux-x86_64
  - linux-aarch64
  - windows-x86_64
  - macos-x86_64
  - macos-aarch64

native_library_checksums:
  "bin/x86_64-unknown-linux-gnu/__native_solixlib.so": "af5f19f16fac4342322dc64262fc55e49b4119122e690957773c78aa25405a44"
```

When installing or loading an `.slxp` (`solix install`, `ClientModuleSolver`, `RuntimeContext::new`, or `SlxpPackage::extract_and_load`), Solix verifies both that the host `<os>-<arch>` is included in `supported_platforms` (or `"universal"`) and that extracted native libraries match their SHA-256 digests (checksum verification can be bypassed with `--no-verify` / `--ignore-checksum`), caching an `(archive_size, mtime)` sidecar metadata entry so repeated runs skip ZIP/YAML parsing. Companion native shared libraries must follow the `__native_*` (or `lib__native_*`) naming convention for dynamic loading into the VM FFI table.

---

### 6. Diagnostics & Validation Error Reporting

Solix provides compiler-grade diagnostic reporting for all `manifest.yaml` syntax and schema validation errors. Diagnostics include:
1. **Precise Source Locations:** 1-indexed line and column numbers pointing directly to the offending key or value.
2. **Hierarchical Breadcrumbs:** Schema evaluation breadcrumb paths (e.g., `profiles.<profile>.dependencies.<dependency>` or `profiles.<profile>.natives.<target>`) enriching standard Serde validation messages.
3. **Formatted Source Snippets:** Visual terminal snippets showing line gutters and pointer carets highlighting the exact syntax error or missing field.

```text
Error: Failed to parse manifest.yaml: missing required field `version` for dependency 'raylib' in profile 'debug'
  --> manifest.yaml:10:9
   |
 8 |     dependencies:
 9 |       raylib:
10 |         profile: debug
   |         ^ missing field `version`
```

#### Validation Rules:
* **Mandatory Profiles:** Every `manifest.yaml` must define at least a `profiles.release` profile (`E0403`).
* **Profile Inheritance Deprecation:** The `inherits:` keyword has been removed; configuring profiles with `inherits` produces a formatted deprecation diagnostic pointing to the offending profile (`E0402`). Use YAML anchors and aliases instead.
* **Root-Level Unknown Field Protection:** Top-level fields outside `configuration`, `profiles`, `supported_platforms`, `native_library_checksums`, and `dynamic_libraries` are rejected unless prefixed with `x-` or declared in `vars:` (`E0404`).
* **Dependency Version Enforcement:** Every dependency under `profiles.<name>.dependencies.<dep>` must declare an explicit `version` string (`E0401`).

