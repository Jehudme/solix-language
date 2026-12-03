# Solix Build System Architecture (`manifest.yaml` & `solix build`)

* **Document Status:** Authoritative Specification
* **Scope:** Pure-Rust Build Orchestration, `manifest.yaml`, Artifact Isolation, Dual-Mode Native Extensions, Multi-Platform Expansion

---

## 1. Pure-Rust Declarative Build Pipeline

Solix orchestrates project compilation, native library compilation, asset staging, and `.slxp` package packaging natively inside the `solix build` Rust binary with zero Python runtime scripts (`manifest.yaml` replaces legacy `manifest.toml` and `scripts/build.py`).

### Execution Flow

```mermaid
flowchart TD
    CLI["solix build [path] --profile <name> [--platform <target>]"] --> Manifest["Load manifest.yaml (YAML 1.2 + vars Anchors)"]
    Manifest --> Profile["Resolve Self-Contained Profile (Zero Inheritance)"]
    Profile --> Platforms["Expand OS Platforms -> All Architecture Targets"]
    Platforms --> Env["Phase 0: Verify Native Toolchains (cargo / cmake / zig)"]
    Env --> Pre["Phase 1: Run pre_compile Command Hooks"]
    Pre --> Native["Phase 2: Auto-Detect & Compile Cargo / CMake Natives"]
    Native --> Stage["Phase 3: Stage resources/ & Dependency Native Libs"]
    Stage --> Compile["Phase 4: Compile .slx Sources -> binaries.slxb"]
    Compile --> Pack["Phase 5: Stamp supported_platforms & Checksums -> .slxp"]
    Pack --> Post["Phase 6: Run post_compile Command Hooks"]
```

---

## 2. Artifact Isolation & Project Directory Layout

Every build executes within isolated staging and cache directories so intermediate objects and native build caches never pollute source directories:

```text
my_solix_project/
├── manifest.yaml                    # Declarative project manifest (YAML + vars anchors)
├── src/                             # Primary Solix source code (.slx)
├── tests/                           # Solix test suites (.slx)
├── resources/                       # Static assets packaged into package res://
├── bin/                             # Optional prebuilt target-tripled native libraries (`bin/<target_triple>/`)
├── natives/                         # Native subprojects (auto-detected Cargo or CMake)
│   ├── rust_bridge/                 # Cargo crate (`Cargo.toml`, `solix-native` feature)
│   └── c_bridge/                    # CMake project (`CMakeLists.txt`, `SOLIX_NATIVE_BUILD`)
└── build/
    ├── .cache/                      # Git-ignored build cache & staging area
    │   ├── cargo/                   # Shared CARGO_TARGET_DIR across profiles/targets
    │   ├── cmake/                   # Per-native, per-target CMake configure & build dirs
    │   └── stage/<profile>/
    │       ├── binaries.slxb
    │       ├── bin/<target_triple>/__native_<name>.<ext>
    │       └── resources/
    ├── debug/
    │   └── <name>.slxp
    └── release/
        └── <name>.slxp
```

---

## 3. Declarative Native Auto-Detection (`natives`)

Under `profiles.<name>.natives.<key>`, no explicit backend `type` field is required:

1. **Cargo (`Cargo.toml` present):**
   * When `[features]` declares `solix-native`, `solix build` passes `--features solix-native` and sets `SOLIX_NATIVE_BUILD=1`.
   * Inside a Solix checkout (or when `SOLIX_FFI_RUST_DIR` is set), `solix build` automatically injects `--config patch."https://github.com/Jehudme/solix-language.git".solix-ffi.path=...` so local `ffi/rust` changes take effect immediately.
2. **CMake (`CMakeLists.txt` present):**
   * `solix build` configures CMake with `-DSOLIX_NATIVE_BUILD=ON` and sets `SOLIX_NATIVE_BUILD=1`.
   * Sets `SOLIX_FFI_SOURCE_DIR` to local `ffi/c` when present so CMake `FetchContent` links against the local `solix::ffi` SDK without network fetches.
3. **Standalone Execution Outside `solix build`:**
   * Running `cargo build` / `cargo test` or `cmake` / `ctest` directly builds the same directory as a normal standalone library (`SOLIX_NATIVE_BUILD=OFF` and default Cargo features disabled).

---

## 4. `pre_compile` & `post_compile` Command Hooks

Profiles support sequential command lists:
* `pre_compile`: Runs after toolchain verification and before native/Solix compilation (e.g., generating C bindings or fetching vendored headers).
* `post_compile`: Runs after the final `.slxp` package is packaged.

Hook commands receive `SOLIX_PROJECT_ROOT`, `SOLIX_PROFILE`, `SOLIX_BIN`, `SOLIX_STAGE_DIR`, `SOLIX_CACHE_DIR`, and `SOLIX_OUTPUT_SLXP`.

---

## 5. OS-to-All-Architectures Platform Expansion

Specifying an OS name under `platforms` expands automatically to every architecture supported for that OS:

| Platform Token | Expanded Targets | Native Compiler Strategy |
| :--- | :--- | :--- |
| `linux` | `linux-x86_64`, `linux-aarch64` | Native Clang/GCC/Cargo or containerized `cross` / `dockcross` |
| `macos` | `macos-x86_64`, `macos-aarch64` | Containerized OSXCross (`solix/apple-darwin-cross:15.5-ubuntu`) |
| `windows` | `windows-x86_64` | `x86_64-pc-windows-gnu` (or `x86_64-pc-windows-msvc` on native Windows host / `--target host`) |
| `all` | All 5 desktop targets | Combines `linux`, `macos`, `windows` |
| `host` | Current host triple | Native host compiler toolchain |

Set `--target host` (or `SOLIX_TARGET_TRIPLE=host`) during local development to compile only the host architecture, and `SOLIX_NO_AUTO_RUSTUP=1` to disable automatic `rustup target add` installation.

---

## 6. Target Kinds, Optimization Levels & Dependency Visibility

Each profile under `profiles.<name>` derives sensible defaults from `kind` and `optimization_level` (`0..=3`):
* **`kind`**: `"executable"` (default; requires an `entrypoint` such as `Main::main` and prunes dead local declarations in release builds) or `"library"` (omits entrypoint checks, enables `embed_ast` for `SLXAST01` metadata export, and enforces package ownership `E0326`).
* **`optimization_level` (`0..=3`)**: Derives `inline_threshold` (`0`/`4`/`8`/`16`), `debug_symbols` (`true` for `0..=1`), `static` (`true` for `>= 2`), `emit_disassembly` (`true` for `0`), `jit_mode` (`"off"` vs `"tiered"`), `strip_dead_code`, and `verify_checksum` (`opt >= 2 && !static`), all individually overridable.
* **Dependency `visibility`**: Entries default to `"private"` (encapsulated inside your binary/library); setting `visibility: public` re-exports that dependency's public types across package boundaries and validates chains for conflicts (`E0327`) or private leaks (`E0328`).

---

## Related Documentation
* [`manifest.yaml` Wiki Reference](../wiki/manifest.md)
* [Formal `manifest.yaml` Specification](../spec/tools/cli/manifest.md)
* [Formal `solix build` CLI Specification](../spec/tools/cli/build.md)
* [FFI SDK Wiki (`solix::ffi` & `solix-ffi`)](../wiki/ffi/README.md)
