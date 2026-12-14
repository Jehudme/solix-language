# Toolchain Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/`](../../crates/solix-toolchain/), [`crates/solix-lsp/`](../../crates/solix-lsp/), [`crates/solix-dap/`](../../crates/solix-dap/), [`editors/vscode/`](../../editors/vscode/), [`crates/solix-common/src/`](../../crates/solix-common/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Toolchain Architecture unifies Solix developer workflows behind a single standalone `solix` executable backed by local package storage, cross-platform native build orchestration, source formatting and documentation tools, and interactive editor services. By consolidating CLI command routing ([`crates/solix-toolchain/`](../../crates/solix-toolchain/)), Language Server Protocol 3.17 analysis ([`crates/solix-lsp/`](../../crates/solix-lsp/)), Debug Adapter Protocol execution ([`crates/solix-dap/`](../../crates/solix-dap/)), and the official Visual Studio Code extension ([`editors/vscode/`](../../editors/vscode/)) over shared core abstractions in [`crates/solix-common/src/`](../../crates/solix-common/src/), every tool interprets `manifest.yaml` profiles, dependency graphs, diagnostic codes, container archives, and formatting rules identically.

A foundational architectural invariant across all three Rust toolchain crates — `solix-toolchain`, `solix-lsp`, and `solix-dap` — is strict fault isolation combined with compile-time memory safety. Every crate in the toolchain domain enforces `#![forbid(unsafe_code)]`, confining unsafe native FFI marshaling, Cranelift JIT trampolines, and low-level register VM fast paths strictly within the [Runtime VM Architecture](runtime.md). Conversely, lexing, resilient parsing, multi-pass type binding, optimization, register bytecode emission, and `.slxb`/`.slxp` packaging live inside the pure compiler domain ([Compilation Architecture](compilation.md)). Consequently, CLI compilation commands, background LSP analyzers, and interactive DAP debuggers invoke the exact same [`CompilationPipeline`](../../crates/solix-compilation/src/pipeline.rs) entrypoints without duplicating type-system logic or creating divergence between terminal builds and editor diagnostics.

To balance zero-configuration onboarding with verifiable dependency integrity, the toolchain embeds pre-built universal `solixlib` (`solix` `2.3.0`) and `raylib` (`6.2.0`) archives, a pre-compiled offline HTML documentation portal, scaffold scripts, and the packaged VS Code `.vsix` extension directly inside the `solix` executable via `build.rs`. On first invocation, lazy bootstrap materializes these embedded assets into `$SOLIX_HOME` (defaulting to `~/.solix/`) through Zip-Slip-sanitized extraction routines and atomic version stamps. Subsequent invocations bypass redundant unpacking, while extracted `.slxb` containers and native shared libraries sit behind binary `.slxp_meta_*.bin` sidecars and `meta.json` digest caches anchored to dependency-free FIPS 180-4 SHA-256 verification.

Across domain boundaries, the Toolchain Architecture operates as the host driver and developer experience layer translating user intent into deterministic compiler and VM executions. It invokes semantic verification and bundling passes defined in [Compilation Architecture](compilation.md), configures [`RuntimeOptions`](../../crates/solix-runtime/src/options.rs) and [`VirtualMachine`](../../crates/solix-runtime/src/vm/engine.rs) debug hooks governed by [Runtime VM Architecture](runtime.md), transparently provisions standard library archives detailed in [Solixlib Architecture](solixlib.md), and supplies release-tested CLI installers, `.vsix` bundles, and static `solix wiki` portals integrated into [CICD Architecture](cicd.md).

> [!IMPORTANT]
> Compiler and VM correctness never depend on CLI presentation or editor state: `solix-toolchain`, `solix-lsp`, and `solix-dap` uphold `#![forbid(unsafe_code)]`, isolate host OS quirks (`PATHEXT`, `COMSPEC`, `file://` URIs, pipe framing) behind focused modules, and delegate every semantic rule to shared `solix-common`, `solix-compilation`, and `solix-runtime` contracts.

---

## Host Dispatch, Embedded Assets, and Telemetry

```mermaid
flowchart TB
    Entry["solix Binary Entry (main.rs)"] --> FastPath{"Direct solix run Target?"}
    FastPath -->|"Yes (Zero-clap Bypass)"| FastExec["execute_run -> VirtualMachine"]
    FastPath -->|"No (Subcommands / Flags)"| Clap["clap Cli::parse (19 Commands)"]
    Clap --> Bootstrap["Lazy Bundled Bootstrap (assets.rs)"]
    Bootstrap --> Scaf["Scaffolding (new, init)"]
    Bootstrap --> StoreCmds["Store & Metadata (add, install, uninstall, export, list, info)"]
    Bootstrap --> BuildCmds["Compiler & VM Flows (check, compile, build, run, test, clean)"]
    Bootstrap --> DevTools["Dev Tools (fmt, doc, wiki)"]
    Bootstrap --> IdeDaemons["Protocol Daemons (lsp, dap)"]
    BuildCmds -->|"Semantic Lowering"| Comp["Compilation Architecture"]
    FastExec -->|"Register Bytecode & JIT"| Rt["Runtime Architecture"]
    BuildCmds -->|"Register Bytecode & JIT"| Rt
    DevTools -->|"Shared Formatter / Portal"| LspFmt["solix-lsp & build_docs_site.py"]
    IdeDaemons --> Comp
    IdeDaemons --> Rt
```

### CLI Entrypoint, `clap` Routing, and Fast-Path Execution

Process execution begins inside [`main`](../../crates/solix-toolchain/src/main.rs), which explicitly separates latency-critical script launching from general-purpose command parsing. When [`try_parse_fast_run_args`](../../crates/solix-toolchain/src/main.rs) inspects `std::env::args_os()` and identifies a direct `solix run <target>` invocation free of nested `package`/`source` subcommands, `--help`, `--version`, or unrecognized options, it parses runtime flags (`--entry`, `--profile`, `--release`, `--debug`, `--test`, `--jit`, `--heap-size`, `--max-stack`, `--cycle-collector`, `--cycle-threshold`, `--cycle-budget-us`, `--gc-stats`, `--no-verify`, `--ignore-checksum`, `--metrics`, `--verbose`, `--lib`, `--pkg-dir`, `--safe`, plus trailing `-- <ARGS>...`) directly and transfers control immediately to `execute_run`.

This zero-`clap` bypass prevents argument-parser construction and automatic bootstrap overhead on tight execution loops, benchmarks, shell scripts, and IDE debug launches. Any unrecognized option, ambiguous target layout, help query, or subcommand token immediately returns `None` from `try_parse_fast_run_args` so execution falls back safely to full validation in [`Cli::parse`](../../crates/solix-toolchain/src/cli.rs). Within `cli.rs`, `clap` constructs the authoritative root `Cli` parser covering all 19 top-level `Commands` variants and nested subcommand enums (`NewSubcommand`, `CompileSubcommand`, `RunSubcommand`, `InstallSubcommand`, `UninstallSubcommand`, and `ExportSubcommand`).

Before [`run`](../../crates/solix-toolchain/src/lib.rs) executes any parsed subcommand, startup coordinates bundled standard library provisioning cleanly. Unless the user invoked read-only version/help output or defined `SOLIX_NO_AUTO_BOOTSTRAP`, the toolchain ensures bundled archives exist under `$SOLIX_HOME/packages/` before module resolution starts. Full flag matrices, option conflict groups, and subcommand contracts live in the [CLI Argument Dispatcher Spec](../spec/toolchain/cli/dispatcher.md), with beginner workflows showcased in the [CLI Overview Guide](../guide/02_cli_overview.md).

### Compile-Time Asset Embedding and Lazy Materialization

Single-binary self-containment is compiled into the executable by [`crates/solix-toolchain/build.rs`](../../crates/solix-toolchain/build.rs) and unpacked lazily at runtime through [`assets.rs`](../../crates/solix-toolchain/src/assets.rs). During the Cargo build phase, `build.rs` validates [`bundled_manifest.json`](../../crates/solix-toolchain/assets/packages/bundled_manifest.json) (`schema_version: 1`, recording exact cryptographic SHA-256 digests and byte lengths for `raylib` `6.2.0` and `solix` `2.3.0`) and archives `assets/packages/` into `embedded_packages.pack`. When release pipelines set `SOLIX_STRIP_FOREIGN_BUNDLED_LIBS`, `build.rs` prunes non-target dynamic libraries from bundled archives so platform-specific installers stay compact without touching libraries required by the active target triple.

Alongside standard library archives, `build.rs` packs compiled documentation trees under `assets/docs/` into `embedded_wiki.pack`, embeds the extension bundle as `EMBEDDED_VSCODE_VSIX`, and exposes `EMBEDDED_BUNDLED_MANIFEST` plus scaffold and build helper script blobs (`EMBEDDED_SOLIX_BUILD_SCRIPT`, `EMBEDDED_SOLIX_SCAFFOLD_SCRIPT`, `EMBEDDED_INIT_PROJECT_SCRIPT`, and `EMBEDDED_SOLIX_TOOLBOX_SCRIPT`). Embedding these payloads directly inside read-only `.rodata` eliminates brittle relative asset lookups when developers move the `solix` binary to arbitrary system paths.

At runtime, asset resolution honors developer overrides ahead of embedded binaries ([Embedded Assets Spec](../spec/toolchain/cli/embedded_assets.md)). Unless `SOLIX_FORCE_EMBEDDED_ASSETS` forces embedded extraction, `resolve_bundled_packages_dir`, `resolve_wiki_index_path`, and `resolve_bundled_vscode_extension_path` inspect `SOLIX_BUNDLED_PACKAGES_DIR`, `SOLIX_WIKI_DIR`, and `SOLIX_VSCODE_VSIX_PATH` alongside adjacent workspace or installation folders before materializing payloads into `$SOLIX_HOME/cache/`. Extraction sanitizes every relative path with `assets::materialize_relative_file`, guards concurrent bootstrap calls using an atomic `IS_BOOTSTRAPPING` boolean, and persists a version-stamped `.bundled_bootstrapped_v<version>` marker file unless forced via `SOLIX_FORCE_AUTO_BOOTSTRAP` ([Bundled Bootstrap Spec](../spec/toolchain/store/bundled_bootstrap.md)).

> [!NOTE]
> Setting `SOLIX_FORCE_EMBEDDED_ASSETS=1` overrides local repository asset paths on developer machines, allowing contributors to test standalone release behavior directly from an uncompressed `cargo run` checkout without moving compiled binaries.

### Cross-Platform Subprocess Execution (`process.rs`)

Spawning native build tools (`cargo`, `cross`, `cmake`, `docker`), manifest shell hooks, VS Code installers, and desktop web browsers uniformly across POSIX shells and Windows requires explicit executable normalization inside [`process.rs`](../../crates/solix-toolchain/src/process.rs) ([Subprocess Execution Helper Spec](../spec/toolchain/cli/process_runner.md)). Rather than passing shell strings straight to host APIs, [`find_executable_in_search_paths`](../../crates/solix-toolchain/src/process.rs) and [`find_executable_in_path`](../../crates/solix-toolchain/src/process.rs) inspect `PATH` and toolchain prefixes deterministically across operating systems.

On Windows hosts, a subtle failure arises when Node.js, Git Bash, or LLVM installers drop extensionless POSIX wrapper shims alongside `.cmd` or `.bat` batch launchers in the same directory; probing an extensionless file first fails on `CreateProcess` with Win32 OS error `193` (invalid executable image). To eliminate this failure mode, `find_executable_in_search_paths` evaluates Windows `PATHEXT` suffixes (`.exe`, `.cmd`, `.bat`, `.com`) strictly prior to extensionless entries. Complementary [`create_process_command`](../../crates/solix-toolchain/src/process.rs) then inspects the resolved suffix and wraps `.cmd`/`.bat` scripts through `COMSPEC /c` automatically while launching compiled binaries directly without intermediate shell quoting hazards.

> [!WARNING]
> Bypassing `create_process_command` and invoking raw tool names like `code` or `cmake` through `std::process::Command::new` reintroduces Win32 batch-launcher failures on Windows developer environments where `.cmd` shims front CLI tools.

### Terminal Diagnostics and Opt-In Telemetry

Compiler and runtime error feedback converges cleanly inside [`diagnostics.rs`](../../crates/solix-toolchain/src/diagnostics.rs) and [`telemetry.rs`](../../crates/solix-toolchain/src/telemetry.rs). Whenever `solix check`, `solix compile`, `solix build`, `solix run`, or `solix test` surfaces compiler or manifest [`Diagnostic`](../../crates/solix-common/src/diagnostics/mod.rs) vectors, [`render_diagnostics`](../../crates/solix-toolchain/src/diagnostics.rs) wraps source buffers in `miette::NamedSource` and prints `miette::Report` spans to `stderr` so line numbers, multi-line underlines, error codes, and remediation notes align regardless of terminal width.

For performance profiling and automated CI regression tracking, [`telemetry.rs`](../../crates/solix-toolchain/src/telemetry.rs) separates wall-clock timing, heap allocation behavior, and OS process overhead cleanly so micro-benchmarks remain reproducible across platforms. On Linux hosts, `ProcessTelemetry` samples kernel-accounted peak resident set size (`VmHWM`, `VmRSS`) from `/proc/self/status` and user/system CPU ticks (`utime`, `stime`) from `/proc/self/stat`, defaulting safely on non-Linux hosts where those procfs endpoints do not exist.

When executing compiled code with `--metrics [text|json]`, `RunMetricsReport` partitions `TimingsTelemetry` into four non-overlapping intervals (`total_process_wall_time_us`, `binary_load_time_us`, `static_init_time_us`, and `pure_vm_execution_time_us`), pairs VM allocation counters (`peak_virtual_heap_bytes`, `total_allocations`, `total_deallocations`, `active_leaks`) against OS RSS (`peak_os_rss_kb`, `heap_amplification_ratio`) inside `MemoryTelemetry`, and surfaces VM instruction telemetry (`instructions_dispatched`, `peak_stack_depth`, `quickened_calls`, `jit_compiled_functions`, `jit_compile_time_ns`, `jit_unsupported_functions`) inside `ExecutionTelemetry`. Under compilation (`compile`, `build`), `--time` renders phase breakdowns while `--metrics` produces `CompileMetricsReport` containing `throughput_mb_s`, `source_bytes`, `total_tokens`, `total_instructions`, `binary_size_bytes`, and per-phase `PhaseMetric` records consumed directly by the CI benchmark harness ([Telemetry Reporter Spec](../spec/toolchain/cli/telemetry.md), [Benchmark Harness Spec](../spec/cicd/benchmarks/harness.md)).

> [!TIP]
> Separating `binary_load_time_us` and `static_init_time_us` from `pure_vm_execution_time_us` lets CI regression suites measure interpreter and Cranelift JIT throughput cleanly without counting container decompression or standard-library bootstrap latency.

---

## Local Package Store, Caching, and Container Security

```mermaid
flowchart LR
    Manifest["manifest.yaml & Constraints"] --> Solver["ClientModuleSolver (solver.rs)"]
    Solver --> Reg["PackageRegistry (~/.solix/registry.json)"]
    Reg -->|"Inspect / Backfill"| StoreDir["~/.solix/packages/<name>-<profile>@<version>/"]
    StoreDir --> HeaderChk["validate_header_consistency & ABI Check"]
    HeaderChk --> PathChk["validate_archive_relative_path (Zip-Slip Guard)"]
    PathChk --> Sidecar{".slxp_meta_<prefix>.bin & Cache Valid?"}
    Sidecar -->|"Fresh Hit"| Ready["SolvedPackage + Native FFI Paths"]
    Sidecar -->|"Miss / Stale"| Extract["Atomic Temp Extract (0o755) + verify_extracted_native_checksums"]
    Extract --> Meta["FilesystemPackageCache (meta.json + size/mtime_ns + Sha256Hasher)"]
    Meta --> Ready
```

### Package Store Layout and Self-Healing `registry.json`

Local dependency storage roots under `$SOLIX_HOME` (defaulting to `~/.solix/` on Unix and `%USERPROFILE%\.solix\` on Windows), separating versioned package trees inside `packages/`, standalone CLI binaries inside `bin/`, extracted runtime/native caches inside `cache/`, and the JSON inventory file `registry.json` ([Package Store Spec](../spec/toolchain/store/package_store.md)). Each installed package lives under a canonical `<name>-<profile>@<version>/` folder, allowing side-by-side coexistence of `release`, `debug`, and `test` builds for identical semantic versions. When consumers omit `--profile`, [`resolve_package_store_dir`](../../crates/solix-common/src/solver.rs) and [`PackageRegistry::get`](../../crates/solix-toolchain/src/registry.rs) apply `installed_profile_rank` (`release` preferred over `debug`, then `test`).

Rather than assuming `registry.json` always stays synchronized with manual file copies or interrupted installations, [`PackageRegistry::load_or_sync`](../../crates/solix-toolchain/src/registry.rs) reconciles inventory against disk state on every load. Each `PackageRecord` captures canonical package identity (`name`, `version`, `target_kind`, `build_profile`, `kind`), cryptographic provenance (`sha256`, `size_bytes`, `native_libraries`), platform compatibility (`platforms`), source traceability (`source`, `artifact_path`), and install timestamps (`installed_at_unix_secs`, `installed_at_iso8601`). On startup after ingesting existing records and running bundled stdlib bootstrap, synchronization prunes stale pointers whose directories vanished and invokes `backfill_package_from_dir` across any unregistered `<name>-<profile>@<version>` or flat `<name>/<version>/` folders inside `packages/`.

Backfill extracts authoritative metadata straight from packed `.slxp`/`.slxarc` manifests or unpacked `manifest.yaml` definitions, recomputes SHA-256 digests when absent, sorts keys deterministically, and persists changes atomically through a temporary file write-and-rename swap (`PackageRegistry::save`), preventing torn JSON reads under concurrent invocations. Complementary removal paths (`unregister_matching` paired with `commands/pkg.rs` uninstall checks) match explicit profile/version selectors and scrub store directories plus extracted native caches cleanly without leaving dangling metadata pointers ([Local Registry Spec](../spec/toolchain/store/registry.md)).

### Dependency Resolution and Sidecar Digest Caching

Dependency resolution binds storage directories to semantic compilation inside [`crates/solix-common/src/solver.rs`](../../crates/solix-common/src/solver.rs) and [`crates/solix-common/src/cache.rs`](../../crates/solix-common/src/cache.rs), re-exported through `solver.rs` and `cache.rs` in `solix-toolchain`. Implementing the abstract `ModuleSolver` trait, `ClientModuleSolver` searches workspace local path dependencies and `$SOLIX_HOME/packages/`, parses [`PackageVersion`](../../crates/solix-common/src/solver.rs) (`major.medium.minor`) tags and requirement ranges (`DependencyRequirement`), enforces `DependencyVisibility::Private` versus `DependencyVisibility::Public` export visibility across transitive graphs, and produces verified `SolvedPackage` records or structured `SolverError` conflicts prior to AST binding ([Dependency Solver Spec](../spec/compilation/dependency_system/solver.md)).

Because cryptographic hashing over every transitive archive on every IDE edit or `solix check` run would introduce noticeable latency, package metadata verification abstracts behind the `PackageCache` trait (`NoopPackageCache` for clean isolated unit tests, `InMemoryPackageCache` for transient compiler runs, and [`FilesystemPackageCache`](../../crates/solix-common/src/cache.rs) for durable workstation storage). `FilesystemPackageCache` maintains atomic `.tmp` + rename `meta.json` descriptors (`CachedPackageMeta` holding `package_name`, `package_version`, `source_archive_sha256`, `source_archive_size_bytes`, `source_archive_mtime_ns`, and `cached_binary_sha256`). When source file byte length and nanosecond `mtime` match `CachedPackageMeta`, cache verification serves the validated binary digest cleanly; any metadata mismatch triggers full streaming verification through [`Sha256Hasher`](../../crates/solix-common/src/hash.rs) — a zero-dependency `#![forbid(unsafe_code)]` FIPS 180-4 SHA-256 engine offering `sha256_bytes`, `sha256_file`, and `sha256_hex` ([SHA-256 Utils Spec](../spec/toolchain/store/sha256_utils.md), [Package Cache Spec](../spec/toolchain/store/package_cache.md), [Checksum Verification Spec](../spec/compilation/dependency_system/checksum_verification.md)).

### Archive Integrity, Host ABI Matching, and Zip-Slip Defenses

Opening `.slxp` archives and `.slxarc` compatibility bundles passes exclusively through [`SlxpPackage::extract_and_load`](../../crates/solix-common/src/project.rs), enforcing structural integrity and path containment before any byte hits disk or bytecode memory. First, the loader runs `validate_header_consistency` across local ZIP file headers and central directory offsets to reject forged or truncated ZIP payloads. Next, `validate_archive_host_compatibility` inspects embedded `supported_platforms` metadata, permitting universal bundles (`universal` / `all` / empty) while failing fast if the archive targets an incompatible operating system or CPU architecture. Finally, every member entry path is checked by `validate_archive_relative_path`, rejecting empty segments, leading `/`, Windows backslashes `\`, NUL bytes `\0`, parent traversals `..`, and colon drive prefixes `:`.

For archives carrying native FFI extensions, extraction selects binaries using a deterministic three-tier target ranking inside `~/.solix/cache/native/` (`resolve_native_cache_dir`): priority `3` matches exact host OS, architecture, and C/Rust ABI (`matches_native_target_subdir`), priority `2` allows compatible Windows sibling ABI fallback (`-pc-windows-gnu` versus `-pc-windows-msvc` for C-ABI `cdylib` modules), and the fallback tier resolves unqualified `bin/` or `lib/` entries. Parsed archive descriptors memoize into a compact `.slxp_meta_<prefix>.bin` sidecar cache; on cache misses, native binaries, bytecode, and `resources/` assets unpack into an isolated temporary folder, receive `0o755` executable bits on Unix hosts, pass per-file digest checking via `verify_extracted_native_checksums`, and atomically rename into view.

> [!CAUTION]
> Passing `--no-verify` or `--ignore-checksum` skips cryptographic SHA-256 mismatch aborts during local development iteration only; structural ZIP header checks (`validate_header_consistency`), path-traversal rejection (`validate_archive_relative_path` and `assets::materialize_relative_file`), and host ABI compatibility checks remain unconditionally enforced.

---

## CLI Workflow Architecture Across All 19 Subcommands

```mermaid
flowchart LR
    CmdBuild["solix build (commands/build.rs)"] --> ParseYaml["Resolve manifest.yaml Profile"]
    ParseYaml --> PreHooks["Run pre_compile Hooks (process.rs)"]
    PreHooks --> NativeDetect{"Native Bridge?"}
    NativeDetect -->|"Rust (Cargo / cross)"| RustBuild["Compile FFI -> stage/bin/<triple>/"]
    NativeDetect -->|"C / C++ (CMake / dockcross / OSXCross)"| CMakeBuild["Cross-Compile C/C++ -> stage/bin/<triple>/"]
    NativeDetect -->|"Pure Solix"| Deps["Collect Dependency Natives & Static Bins"]
    RustBuild --> Deps
    CMakeBuild --> Deps
    Deps --> CompileProj["compile_solix_project_sources (.slxb + .slxast)"]
    CompileProj --> Stamp["Stamp native_library_checksums & supported_platforms"]
    Stamp --> Pack["SlxpPackage Pack (Stored debug/test, Deflated release)"]
    Pack --> PostHooks["Run post_compile Hooks & Optional --install"]
```

### Project Scaffolding and Dependency Registration (`new`, `init`, `add`)

Workspace bootstrapping creates valid, type-checked project trees that conform strictly to Solix module and `manifest.yaml` rules from the first command. Running `solix new` ([`execute_new`](../../crates/solix-toolchain/src/commands/new.rs)) synthesizes a package folder containing `manifest.yaml` (`render_project_manifest_yaml`), an initial `src/main.slx` entry source matching [Language Architecture](language.md) visibility and package conventions (`package`, `import`, `public class Main`, `public static int32 main()`), `.gitignore`, and any requested `--dep` dependencies ([`solix new` Spec](../spec/toolchain/commands/new.md)).

```solix
package hello_solix;

import solix.io.Console;

public class Main {
    public static int32 main() {
        Console::println("Hello from Solix!");
        return 0;
    }
}
```

When extending packages with C, C++, or Rust bindings, `solix new native <name>` (`execute_new_native`) scaffolds language-specific native directories (`write_c_native_template`, `write_cpp_native_template`, `write_rust_native_template`) pre-configured with CMake `FetchContent` (`cmake_fetchcontent_ffi_block`) or `solix-ffi` dependency entries (`rust_ffi_dependency_spec` pinning `DEFAULT_FFI_GIT_TAG`), matching Solix `native` declaration stubs, and automatic entry registration in the parent `manifest.yaml`. Existing source folders adopt Solix metadata non-destructively via [`execute_init`](../../crates/solix-toolchain/src/commands/workflow.rs) ([`solix init` Spec](../spec/toolchain/commands/init.md)), while [`execute_add`](../../crates/solix-toolchain/src/commands/workflow.rs) resolves package coordinates and inserts dependency entries directly into `manifest.yaml` ([`solix add` Spec](../spec/toolchain/commands/add.md), [Hello World Tutorial](../guide/03_hello_world.md)).

### Verification, Bytecode Compilation, and Safe Workspace Cleanup (`check`, `compile`, `clean`)

Static verification and standalone `.slxb` compilation separate semantic validation from full native packaging. [`execute_check`](../../crates/solix-toolchain/src/commands/workflow.rs) locates the enclosing workspace manifest, resolves all dependencies, and invokes [`CompilationPipeline`](../../crates/solix-compilation/src/pipeline.rs) with bytecode lowering disabled so terminal workflows and pre-commit scripts verify syntax, generic specialization, ownership lifetimes, and visibility rules quickly without touching build output folders ([`solix check` Spec](../spec/toolchain/commands/check.md)).

Direct container emission runs inside [`execute_compile`](../../crates/solix-toolchain/src/commands/compile.rs) across both `compile package` (project-wide) and `compile source` (file-targeted) subcommands. When compiling ad-hoc source paths without explicit manifests, `find_parent_manifest` ascends enclosing directories strictly stopping at `.git` boundaries so unrelated parent repositories never pollute dependency resolution. Compiler flags (`--no-std`, `--no-verify`, optimization levels, inline thresholds, `--time`, `--metrics`) translate straight into [`CompilationOptions`](../../crates/solix-compilation/src/CompilationContext.rs), writing `.slxb` bytecode containers optionally accompanied by `.slxasm` disassembly and `.slxast` API exports ([`solix compile` Spec](../spec/toolchain/commands/compile.md)). Complementary workspace cleanup in [`execute_clean`](../../crates/solix-toolchain/src/commands/clean.rs) deletes `build/` outputs and optional `$SOLIX_HOME/cache/` entries while guarding `count_files_and_bytes` against symbolic links (`!file_type.is_symlink()`) so cyclic directory symlinks cannot trigger infinite recursion or unintended deletions ([`solix clean` Spec](../spec/toolchain/commands/clean.md)).

### Declarative Package & Native Cross-Compilation (`build`)

Full multi-platform bundling lives in [`commands/build.rs`](../../crates/solix-toolchain/src/commands/build.rs), turning declarative `manifest.yaml` specifications into self-contained `.slxp` archives ([`solix build` Spec](../spec/toolchain/commands/build.md), [Project Builder Spec](../spec/compilation/bundling/project_builder.md)). `execute_declarative_build` begins by constructing a deterministic hook environment (`build_hook_environment` exporting target profile, output roots, and host paths) and executing configured `pre_compile` shell commands cleanly through [`process.rs`](../../crates/solix-toolchain/src/process.rs). It then inspects registered native bridges (`discover_native_entries`, `detect_native_backend`) and dispatches native builds ahead of Solix bytecode lowering so FFI shared objects are available for manifest checksum generation.

Native compilation supports both host toolchains and containerized cross-compilation seamlessly. Rust crates invoke `Cargo` locally or `cross` (`ghcr.io/cross-rs/*`) when targeting foreign triples, reading custom toolchain overrides cleanly from `Cross.toml`; C and C++ `CMake` bridges run locally on matching hosts or inside target Docker images (`dockcross/linux-x64`, `dockcross/linux-arm64`, `dockcross/windows-static-x64`, and `ghcr.io/crazy-max/osxcross` for Apple Darwin cross-builds), staging every compiled dynamic library into `build/<profile>/stage/bin/<triple>/`. Transitive dependency shared libraries copy alongside staging, `compile_solix_project_sources` lowers `.slx` sources into `.slxb` + `.slxast` bundles, `collect_native_checksums_and_platforms` writes cryptographic SHA-256 checksums (`native_library_checksums`) and normalized `supported_platforms` metadata into the staged manifest, and `SlxpPackage::pack_directory_with_compression` packs `<pkg>.slxp` (plus an identical `<pkg>.slxarc` compatibility bundle) using fast uncompressed `Stored` archives for `debug`/`test` builds and `Deflated` compression for `release` outputs, finishing with `post_compile` hooks and optional `--install`. Projects configured using alternate `manifest.toml` metadata route smoothly through `execute_legacy_python_build`.

> [!IMPORTANT]
> Staging native binaries inside target-triple subdirectories (`stage/bin/<triple>/`) enables one universal `.slxp` archive built in CI to bundle Linux, Windows, and macOS dynamic libraries simultaneously while keeping per-target SHA-256 verification strict at load time.

### Execution, Test Runner, Package Store Commands, and Introspection (`run`, `test`, `install`, `uninstall`, `export`, `list`, `info`)

Executing compiled programs and unit tests hands validated containers straight to the Runtime VM. [`execute_run`](../../crates/solix-toolchain/src/commands/run.rs) handles `run package`, `run source` (compiling raw `.slx` scripts cleanly inside temporary directories via `ensure_temp_cache_dir`), and direct container paths (`.slxp`, `.slxarc`, `.slxb`), configuring native FFI paths, heap bounds, stack limits, GC collector parameters, `--no-verify` flags, and Cranelift `JitMode::{Off, Tiered, Eager}` policies inside `RuntimeOptions`, launching `VirtualMachine`, and forwarding trailing `-- <ARGS>...` straight into `Main::main` ([`solix run` Spec](../spec/toolchain/commands/run.md)). Similarly, [`execute_test`](../../crates/solix-toolchain/src/commands/workflow.rs) builds under the `test` profile into an isolated `solix_test_` temporary directory, scans loaded bytecode modules for public zero-parameter `test_*` functions (`func_info.param_count == 0`) or configured test entries, executes matching tests while printing per-test status, and returns non-zero failure exit codes whenever assertions fail ([`solix test` Spec](../spec/toolchain/commands/test.md)).

Local repository lifecycle and container inspection round out the CLI surface. [`commands/pkg.rs`](../../crates/solix-toolchain/src/commands/pkg.rs) powers `install` (installing `.slxp`/`.slxarc` packages into `~/.solix/packages/`, copying standalone executables into `~/.solix/bin/`, refreshing embedded stdlib releases via `--bundled --force`, or deploying the bundled VS Code extension through `execute_install_vscode` detecting `code`/`codium`/`code-insiders`), `uninstall` (purging store trees, native extraction caches, binaries, and `registry.json` records), and `list` (summarizing installed packages, profiles, disk footprints, and binaries). [`execute_export`](../../crates/solix-toolchain/src/commands/export.rs) exports redistributable `.slxp` archives or standalone `.slxb` executables to explicit destination directories ([`solix export` Spec](../spec/toolchain/commands/export.md)), whereas [`execute_info`](../../crates/solix-toolchain/src/commands/info.rs) inspects `.slxb`, `.slxp`/`.slxarc`, and project roots to print container metadata, SHA-256 checksums, bytecode disassembly listings, and synthesized `.slxast` API surfaces consumed by developers and IDE commands ([`solix install`](../spec/toolchain/commands/install.md), [`solix uninstall`](../spec/toolchain/commands/uninstall.md), [`solix list`](../spec/toolchain/commands/list.md), [`solix info`](../spec/toolchain/commands/info.md)).

### Formatting, Documentation, Offline Wiki, and IDE Protocol Entrypoints (`fmt`, `doc`, `wiki`, `lsp`, `dap`)

Developer ergonomics and interactive editor services execute directly out of the unified `solix` binary without requiring separate language server or formatter downloads. [`execute_fmt`](../../crates/solix-toolchain/src/commands/fmt.rs) traverses `.slx` files recursively and invokes `solix-lsp`'s canonical formatter in rewrite or `--check` CI validation mode ([`solix fmt` Spec](../spec/toolchain/commands/fmt.md)). [`execute_doc`](../../crates/solix-toolchain/src/commands/doc.rs) compiles `///` API comments into browsable HTML or Markdown sites ([`solix doc` Spec](../spec/toolchain/commands/doc.md)), while [`execute_wiki`](../../crates/solix-toolchain/src/commands/wiki.rs) materializes `embedded_wiki.pack` and launches the system browser directly to offline documentation topics ([`solix wiki` Spec](../spec/toolchain/commands/wiki.md)). For interactive IDE workflows, [`commands/lsp.rs`](../../crates/solix-toolchain/src/commands/lsp.rs) and [`commands/dap.rs`](../../crates/solix-toolchain/src/commands/dap.rs) initialize the async tokio Language Server Protocol (`--stdio`) and Debug Adapter Protocol (`--stdio` or TCP `--port`) servers ([`solix lsp`](../spec/toolchain/commands/lsp.md), [`solix dap`](../spec/toolchain/commands/dap.md)).

---

## Integrated Developer Tools: Formatter, API Docs, and Offline Wiki

### Canonical Comment-Preserving Formatter (`crates/solix-lsp/src/formatter.rs`)

Formatting determinism across CLI builds and editor saves hinges on sharing a single implementation: both [`commands/fmt.rs`](../../crates/solix-toolchain/src/commands/fmt.rs) and LSP formatting handlers call [`crates/solix-lsp/src/formatter.rs`](../../crates/solix-lsp/src/formatter.rs). Exporting `format_source`, `format_source_with_base_indent`, `format_document`, `format_range`, and `compute_indent_level_at_line`, the engine walks files line by line while maintaining persistent lexical state across string literals, character literals, `//` comments, and multi-line `/* ... */` blocks.

Tracking block and literal state prevents braces inside comments or string constants from corrupting `count_code_braces` indentation arithmetic. Every lexical scope opens at a strict 4-space multiple, `format_line_content` standardizes whitespace around braces, operators, colons, and control keywords without stripping inline comments, line endings normalize unconditionally to `\n`, and `format_range` computes accurate prefix indent context (`compute_indent_level_at_line`) so partial editor selections format cleanly alongside whole-file `--check` CI gates ([Formatter Specification](../spec/toolchain/tools/formatter.md)).

### Embedded AST API Documentation Extractor (`solix doc`)

API documentation generation in [`commands/doc.rs`](../../crates/solix-toolchain/src/commands/doc.rs) operates directly over parsed compiler ASTs rather than regular-expression scanners, ensuring generic type bounds, parameter defaults, `virtual`/`override` modifiers, constructors, destructors, interfaces, and enums match compiler truth. After `collect_solix_sources` discovers target modules, `extract_preceding_doc_comment` binds contiguous `///` doc blocks immediately above declarations and transforms annotations cleanly inside `parse_doc_comment_text`, mapping descriptions alongside `@param`, `@return`, `@throws`, and `@example` tags into `ParsedDocComment` structures attached to `DocumentedType` and `DocumentedMember`.

Dual output renderers translate the typed API tree for either web portals or static repositories. Under `--format html`, `generate_html_docs` emits a linked multi-page HTML reference portal passing every type signature and generic bracket sequence cleanly through `escape_html` to prevent broken markup or XSS injection while embedding interactive client-side symbol search. Selecting `--format markdown` writes portable Markdown API pages suited to GitHub repositories, and `--open` hands the generated `index.html` cleanly to desktop browsers via `open_target_in_browser` ([Doc Generator Spec](../spec/toolchain/tools/doc_generator.md)).

### Offline HTML Documentation Portal (`build_docs_site.py` & `solix wiki`)

Solix's offline documentation portal compiles directly from repository Markdown sources via [`scripts/docs/build_docs_site.py`](../../scripts/docs/build_docs_site.py) into `crates/solix-toolchain/assets/docs/` ([Wiki Generator Spec](../spec/toolchain/tools/wiki_generator.md), [Docs Site CI Builder Spec](../spec/cicd/publishing/docs_site_builder.md)). `collect_user_doc_sources` sweeps `docs/README.md`, `docs/guide/`, `docs/architecture/` (including [Language Architecture](language.md) and this treatise), and `docs/spec/`, filtering out `guidelines` and `internals` path components so the shipped HTML archive includes user guides and architecture/specification contracts cleanly without repository contributor process files.

To operate completely serverless straight from local filesystems without triggering browser CORS blocks on `fetch()`, `build_docs_site.py` renders every page through `build_page_html`, rewrites `.md` links to `.html` equivalents cleanly via `rewrite_link_target`, and serializes full heading and excerpt metadata into `search_index.js` defining `window.SOLIX_DOCS_INDEX`. When a user runs `solix wiki [QUERY]`, [`execute_wiki`](../../crates/solix-toolchain/src/commands/wiki.rs) unpacks `embedded_wiki.pack` into `$SOLIX_HOME/cache/wiki/v<version>/`, constructs a percent-encoded `file://` URL via `build_browser_launch_target` carrying optional `?q=` search parameters, and launches the browser straight to matching results.

> [!TIP]
> Passing a keyword such as `solix wiki diagnostics` percent-encodes the search parameter onto the local `file://` URI so the browser portal opens already pre-filtered to diagnostic specifications without needing network access or a local web server.

---

## Language Server Protocol Architecture (`solix-lsp`)

```mermaid
sequenceDiagram
    participant IDE as VS Code / LSP Client
    participant Lsp as LspBackend (server.rs)
    participant WS as WorkspaceManager (DashMap)
    participant Pipe as CompilationPipeline::lsp()
    IDE->>Lsp: textDocument/didChange (FULL sync)
    Lsp->>WS: update_document (bump VersionedDocument)
    Note over Lsp: Arm 250ms tokio debounce timer
    IDE->>Lsp: completion / hover / semanticTokens (mid-typing)
    Lsp->>WS: get_live_snapshot(uri)
    WS-->>Lsp: Re-lexed tokens + retained last_good_semantic
    IDE-->>IDE: Zero semantic flicker while editing incomplete syntax
    Lsp->>WS: analyze_document_change (after 250ms quiet window)
    WS->>Pipe: Compile workspace + cached PackageNamespaceIndex (SLXAST01)
    Pipe-->>WS: AnalysisSnapshot + BoundSemanticSnapshot
    WS-->>Lsp: Mapped compiler errors + W0001 / W0002 lint hints
    Lsp->>IDE: publishDiagnostics (GitHub spec CodeDescription URLs)
```

### Incremental Workspace Synchronization, Debouncing, and Fault-Tolerant Snapshots

[`crates/solix-lsp/`](../../crates/solix-lsp/) implements LSP 3.17 on top of `tower-lsp` ([`server.rs`](../../crates/solix-lsp/src/server.rs)), servicing 32 asynchronous JSON-RPC handlers synchronized through lock-free `DashMap` stores inside [`WorkspaceManager`](../../crates/solix-lsp/src/workspace.rs). Negotiating `TextDocumentSyncKind::FULL` for atomic snapshot consistency, `did_open` and `did_change` record open buffers as `VersionedDocument` items and reset a 250-millisecond tokio debounce task (`Duration::from_millis(250)`) that avoids thrashing CPU cores during continuous keystrokes. When the debounce window settles, `analyze_document_change` locates the nearest enclosing `manifest.yaml` (`find_project_manifest`), discovers workspace `.slx` inputs (`discover_project_sources`), caches external library `.slxast` headers keyed under `PackageExportCacheKey` into `PackageNamespaceIndex` lookups, and executes `CompilationPipeline::lsp()` with `implicit_link_dependency_binaries = false` so missing `import` errors surface identically inside the editor and `solix check` ([LSP Protocol Spec](../spec/toolchain/services/lsp/protocol.md), [Workspace Resolution Spec](../spec/toolchain/services/lsp/workspace.md)).

Because developers frequently invoke hover, completions, or token coloring mid-expression before braces or semicolons balance, [`get_live_snapshot`](../../crates/solix-lsp/src/workspace.rs) separates fast lexical synchronization from semantic invalidation. Whenever a live request arrives whose open buffer revision leads the last finished compilation pass, `get_live_snapshot` synchronously re-lexes tokens against the newest text while carrying forward the previous valid `BoundSemanticSnapshot` inside `last_good_semantic`. Hover lookups, member completions, and semantic token classifiers remain responsive even across syntactically incomplete edits instead of clearing editor intelligence until syntax recovers.

### Push Diagnostics, Quick-Fix Code Actions, and Context-Aware Completions

Diagnostic publication inside [`diagnostics.rs`](../../crates/solix-lsp/src/diagnostics.rs) maps UTF-8 byte spans from `LexingError`, `ParsingError`, `BindingError`, and `ManifestError` records into UTF-16 LSP `Range` coordinates (`span_to_range`), attaching clickable `CodeDescription` links targeting exact anchors beneath `ERROR_WIKI_BASE_URL` (`https://github.com/Jehudme/solix-language/blob/master/docs/spec/`). Post-binding passes simultaneously emit non-fatal workspace hints `W0001` (unused declarations via `collect_unused_symbols_diagnostics`) and `W0002` (unreachable dead code via `collect_dead_code_diagnostics`) ([Diagnostics Spec](../spec/toolchain/services/lsp/diagnostics.md)).

Consuming these exact diagnostic payloads, [`code_actions.rs`](../../crates/solix-lsp/src/code_actions.rs) computes six quick-fix families: `Organize Imports` sorting paired with missing `import` insertions (`add_organize_imports_action`), automatic `.` versus `::` access delimiter repairs (`add_access_delimiter_actions`), Levenshtein edit distance `<= 2` typo corrections (`levenshtein_distance`) against visible identifiers, missing interface method stubs (`add_missing_method_stub_action`), default `return` statement scaffolding (`add_missing_return_action`), and exhaustive `switch` branch completion ([Code Actions Spec](../spec/toolchain/services/lsp/code_actions.md)).

> [!NOTE]
> Diagnostic hyperlinks synthesized by `make_code_description` point directly into published specification error tables under `ERROR_WIKI_BASE_URL`, ensuring compiler errors surfaced in VS Code redirect developers to the exact same error reference documented offline in `solix wiki`.

Auto-completion inside [`completion.rs`](../../crates/solix-lsp/src/completion.rs) evaluates receiver expressions via `parse_member_access_context` and `resolve_receiver_type`, dispatching selectively among static/enum `::` access (`handle_scope_resolution_completion`), instance `.` member access (`handle_dot_completion`), `import` package path trees (`handle_import_completion`), and bare lexical scopes (`handle_general_completion`). Notably, if a developer types `.` after a static class or enum identifier, `handle_dot_completion` surfaces static members gracefully and attaches an `additional_text_edits` replacement rewriting the delimiter cleanly from `.` to `::`. Dot completions also offer postfix control-flow templates including `.var`, `.if`, `.while`, `.for`, and `.return` ([Completion Spec](../spec/toolchain/services/lsp/completion.md)).

### Semantic Inspection, RAII Inlay Hints, Safe Rename, and Multi-File Navigation

Nine specialized analyzer modules layer deep language awareness across bound AST and semantic symbol tables. [`hover.rs`](../../crates/solix-lsp/src/hover.rs) renders resolved expression types (`type_at_offset`), signatures, `///` documentation blocks, and VM storage insights displaying computed `sizeof` footprints alongside lightweight value-class (`ObjectPod`) versus reference-counted (`Object`) allocation annotations ([Hover Spec](../spec/toolchain/services/lsp/hover.md)). [`semantic_tokens.rs`](../../crates/solix-lsp/src/semantic_tokens.rs) delta-encodes 17 token types (`NAMESPACE`, `TYPE`, `CLASS`, `INTERFACE`, `ENUM`, `ENUM_MEMBER`, `FUNCTION`, `METHOD`, `PROPERTY`, `VARIABLE`, `PARAMETER`, `KEYWORD`, `MODIFIER`, `COMMENT`, `STRING`, `NUMBER`, `OPERATOR`) and 4 token modifiers (`DECLARATION`, `STATIC`, `READONLY`, `DEFAULT_LIBRARY`), degrading cleanly to lexical token classification during broken syntax ([Semantic Tokens Spec](../spec/toolchain/services/lsp/semantic_tokens.md)). [`inlay_hints.rs`](../../crates/solix-lsp/src/inlay_hints.rs) injects parameter name hints, inferred types, and deterministic `~` RAII scope-exit destructor markers calculated by `block_owns_raii_locals` ([Inlay Hints Spec](../spec/toolchain/services/lsp/inlay_hints.md)).

Cross-file navigation and safe refactoring unify [`navigation.rs`](../../crates/solix-lsp/src/navigation.rs), [`rename.rs`](../../crates/solix-lsp/src/rename.rs), [`signature_help.rs`](../../crates/solix-lsp/src/signature_help.rs), [`hierarchy.rs`](../../crates/solix-lsp/src/hierarchy.rs), [`symbols.rs`](../../crates/solix-lsp/src/symbols.rs), [`code_lens.rs`](../../crates/solix-lsp/src/code_lens.rs), [`folding.rs`](../../crates/solix-lsp/src/folding.rs), and [`selection_range.rs`](../../crates/solix-lsp/src/selection_range.rs). Notably, `navigation.rs` implements Definition Chaining: invoking Go-To Definition (`find_definition`) while the cursor sits directly on a variable or parameter declaration chains cleanly through `resolve_type_location` to that symbol's class, interface, or enum definition, alongside `typeDefinition`, virtual `implementation`, whole-workspace `references`, `documentHighlight`, and clickable `res://` resource `documentLink` resolution ([Navigation Spec](../spec/toolchain/services/lsp/navigation.md)). `rename.rs` performs collision-checked multi-file `WorkspaceEdit` generation preceded by `prepare_rename`; `hierarchy.rs` traverses type inheritance and call graphs; `symbols.rs` indexes document outlines and workspace search; `code_lens.rs` emits `Run` / `Debug` / `Run Test` lenses directly above `Main::main` and zero-argument `test_*` methods; and `folding.rs`, `selection_range.rs`, and formatter hooks complete the protocol surface ([LSP Specifications Index](../spec/toolchain/services/lsp/README.md)).

---

## Debug Adapter Protocol (`solix-dap`) and VS Code Integration (`editors/vscode/`)

```mermaid
flowchart LR
    VS["editors/vscode Extension"] -->|"LanguageClient (stdio)"| LSP["solix lsp Server"]
    VS -->|"DebugAdapterDescriptorFactory"| DAP["solix dap Server (server.rs)"]
    VS -->|"Tasks & VirtualContentProvider"| CLI["solix build / test / info"]
    DAP -->|"Compile debug_symbols=true, JitMode::Off"| Img["Target Container (.slx / .slxb / .slxp)"]
    Img --> Hook["DapController (VmDebugHook)"]
    Hook -->|"before_instruction & Exception Callbacks"| VM["Runtime VirtualMachine"]
    VM -->|"SourceMapEntry & VariableReferenceManager (>=1000)"| Eval["Scopes & evaluate_expression_in_frame"]
```

### Interactive Debug Session Lifecycle, Breakpoints, and Evaluators (`solix-dap`)

[`crates/solix-dap/`](../../crates/solix-dap/) exposes interactive VM debugging over standard DAP `Content-Length`-framed JSON messages across both `--stdio` streams and TCP `--port` listeners ([`server.rs`](../../crates/solix-dap/src/server.rs)). Upon `launch`, the server inspects `.slx`, `.slxb`, `.slxp`, or `.slxarc` targets (synthesizing transient package configuration via `infer_root_package_from_sources` for standalone source files), enforces `debug_symbols = true` so bytecode preserves `SourceMapEntry` location tables, locks `jit_mode = JitMode::Off` so interpreter callbacks fire at exact source boundaries, and binds [`DapController`](../../crates/solix-dap/src/controller.rs) as the VM's [`VmDebugHook`](../../crates/solix-runtime/src/vm/debug.rs) implementation ([DAP Launch Spec](../spec/toolchain/services/dap/launch.md), [DAP Protocol Spec](../spec/toolchain/services/dap/protocol.md)).

Execution stepping coordinates [`DapController`](../../crates/solix-dap/src/controller.rs) and [`SteppingState`](../../crates/solix-dap/src/state.rs) cleanly across VM instruction hooks. On every opcode boundary (`before_instruction`), plus `on_exception_thrown`, `on_uncaught_exception`, and an asynchronous `Arc<AtomicBool>` pause flag, the controller evaluates active stepping modes (`continue`, `next` step-over tracking call frame depth, `stepIn`, `stepOut`, `pause`), maps line/column breakpoints onto `SourceMapEntry` offsets, matches named function breakpoints, evaluates expression conditions and hit-count rules (`check_hit_condition`), traps enabled exception filters (`setExceptionBreakpoints`), and outputs `{expr}`-interpolated logpoints (`interpolate_log_template`) without interrupting VM execution ([Breakpoints Spec](../spec/toolchain/services/dap/breakpoints.md)).

Upon pausing, `Command::StackTrace` and `Command::Scopes` materialize runtime state across three deterministic frame containers (`VariableScopeType::FrameLocals`, `VariableScopeType::GlobalStatics`, and `VariableScopeType::VmRegisters`) backed by VM inspectors `inspect_frame_locals`, `inspect_object_fields`, and `inspect_array_elements`. Heap structures (`ObjectFields` and `ArrayElements`) receive lazily allocated handle IDs >= `1000` inside [`VariableReferenceManager`](../../crates/solix-dap/src/state.rs), which clears transient IDs via `reset_transient_references` on resume to avoid stale reference leaks across stepping; `setVariable` mutates locals, VM registers, and object fields directly in place ([DAP State Spec](../spec/toolchain/services/dap/state.md)).

Watch and Debug Console queries execute inside [`evaluate_expression_in_frame`](../../crates/solix-dap/src/evaluator.rs), a recursive descent evaluator scanning depth-zero operators (`strip_enclosing_parentheses`, `find_operator_at_zero_depth`, `find_matching_open_bracket`) across logical (`||`, `&&`), equality (`==`, `!=`), relational (`<=`, `>=`, `<`, `>`), additive (`+`, `-`), multiplicative (`*`, `/`, `%`), unary, field, and array-index chains against paused scopes. Because `DapController` evaluates conditions and watch expressions strictly against immutable paused VM memory frames without mutating program instruction counters, interactive debugging introduces zero speculative side effects, complemented cleanly by `modules` and live `disassemble` responses ([Expression Evaluator Spec](../spec/toolchain/services/dap/evaluator.md)).

### Official VS Code Extension Architecture (`editors/vscode/`)

The official extension in [`editors/vscode/`](../../editors/vscode/) (`version: 3.4.0`, engine `vscode ^1.146.0` in [`package.json`](../../editors/vscode/package.json)) ties CLI tasks, LSP analysis, TextMate syntax grammars, and DAP debugging directly into Visual Studio Code. Synchronous editor syntax rendering loads immediately without waiting on compiler warmup via [`solix.tmLanguage.json`](../../editors/vscode/syntaxes/solix.tmLanguage.json) (`source.solix`), organizing lexical patterns cleanly across 15 TextMate repository groups (`comments`, `strings`, `numbers`, `destructors`, `scope-resolution`, `keywords-declaration`, `modifiers`, `keywords-control`, `keywords-operator`, `constants-language`, `types-primitive`, `types-custom`, `function-call`, `operators`, and `punctuation`). Disassembly listings opened as `.slxdasm` files or virtual views apply [`solix-disasm.tmLanguage.json`](../../editors/vscode/syntaxes/solix-disasm.tmLanguage.json) (`source.solix-disasm`), while [`language-configuration.json`](../../editors/vscode/language-configuration.json) bracket/comment pairs and code snippets furnish auto-closing and block indentation ([Grammars Spec](../spec/toolchain/services/vscode/grammars.md)).

On extension startup, [`extension.ts`](../../editors/vscode/src/extension.ts) locates the host `solix` CLI binary, validates protocol compatibility via `parseToolchainVersionOutput` and `checkToolchainCompatibility`, spawns `solix lsp` over `vscode-languageclient`, and monitors `manifest.yaml` edits across multi-root workspaces ([Extension Entrypoint Spec](../spec/toolchain/services/vscode/extension.md)). Workspace discovery helpers inside [`manifest.ts`](../../editors/vscode/src/manifest.ts) climb enclosing directories (`findProjectRoot`, `resolveManifestFile`) to parse custom build profiles (`parseManifestProfiles`), resolve active `.slxp`/`.slxb` container paths (`resolveArtifactPath`), and collect `.slx` source trees (`collectSolixSourcesRecursive`) cleanly across multi-root workspaces ([Manifest Discovery Spec](../spec/toolchain/services/vscode/manifest_discovery.md)).

```mermaid
sequenceDiagram
    participant User as VS Code User
    participant Cmd as commands.ts & VirtualContentProvider
    participant Cli as solix info / run / build
    participant Dbg as debug.ts -> solix dap
    User->>Cmd: Click CodeLens (Run / Debug) or Command Palette
    alt Run or Build Task
        Cmd->>Cli: Execute profile-aware shell command (detectTerminalShellKind)
        Cli-->>User: Terminal output and exit status
    else Debug Main or Test
        Cmd->>Dbg: Resolve SolixDebugConfigurationProvider
        Dbg->>Dbg: SolixDebugAdapterDescriptorFactory launches solix dap
        Dbg-->>User: Live stepping, Scopes, and SolixInlineValuesProvider
    else Virtual Disassembly or API View
        Cmd->>Cli: Invoke solix info (--disasm / --api)
        Cli-->>Cmd: Readonly disassembly or API stream
        Cmd-->>User: Open solix-disasm or solix-api virtual tab
    end
```

Consuming these manifest utilities, [`SolixTaskProvider`](../../editors/vscode/src/tasks.ts) synthesizes build and test tasks while [`commands.ts`](../../editors/vscode/src/commands.ts) exposes ten user and CodeLens commands (`solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`, `solix.buildProject`, `solix.syncPackages`, `solix.showDisassembly`, `solix.showSynthesizedApi`, `solix.selectProfile`, and `solix.restartServer`). Command builders normalize command chaining across PowerShell and POSIX terminals (`detectTerminalShellKind`, `formatShellChainedCommands`) and back read-only virtual `solix-disasm:` and `solix-api:` document views via `VirtualContentProvider` calling `solix info`. Completing interactive IDE execution, [`debug.ts`](../../editors/vscode/src/debug.ts) integrates `SolixDebugAdapterDescriptorFactory` (launching `solix dap`), `SolixDebugConfigurationProvider` (auto-resolving launch artifacts and profiles), and `SolixInlineValuesProvider` ([Commands Spec](../spec/toolchain/services/vscode/commands.md), [Debug Client Spec](../spec/toolchain/services/vscode/debug_client.md), [Tasks Spec](../spec/toolchain/services/vscode/tasks.md)).

> [!TIP]
> Developers and end users can install the exact toolchain-matched VS Code extension offline at any time via `solix install --vscode`, extracting `EMBEDDED_VSCODE_VSIX` directly into the detected `code`, `codium`, or `code-insiders` installation without separate marketplace downloads ([`solix install` Spec](../spec/toolchain/commands/install.md)).

---

## References

### Uses / Redirects To
- [Toolchain Specifications Index](../spec/toolchain/README.md) — Canonical specification tree partitioning the CLI core, local package store, 19 subcommands, developer tools, and LSP/DAP/VS Code services.
- [CLI Core Specifications Index](../spec/toolchain/cli/README.md) — Normative contracts for `clap` dispatch, cross-platform subprocess execution, `--time`/`--metrics` telemetry, and embedded toolchain assets.
- [Local Package Store Index](../spec/toolchain/store/README.md) — Detailed `~/.solix/` layout contracts, `FilesystemPackageCache`, FIPS 180-4 SHA-256 utilities, `registry.json` reconciliation, and bundled bootstrap rules.
- [CLI Subcommands Reference Index](../spec/toolchain/commands/README.md) — Individual option tables, defaults, and behavior rules covering every `solix` subcommand.
- [Developer Tools Specifications Index](../spec/toolchain/tools/README.md) — Authoritative formatting rules, `solix doc` AST HTML/Markdown extraction, and offline `solix wiki` portal compilation.
- [Editor Intelligence Services Index](../spec/toolchain/services/README.md) — Child specification hubs for `solix-lsp`, `solix-dap`, and `editors/vscode/`.
- [Language Architecture](language.md) — Surface grammar, static vs instance access (`::` vs `.`), generics, and deterministic RAII semantics displayed by hover, completions, inlay hints, and formatting.
- [Compilation Architecture](compilation.md) — Shared [`CompilationPipeline`](../../crates/solix-compilation/src/pipeline.rs), dependency solver, and `.slxb`/`.slxp` bundling invoked cleanly by CLI and LSP paths.
- [Runtime VM Architecture](runtime.md) — 64-bit register VM, Cranelift JIT modes, deterministic ARC heap, and [`VmDebugHook`](../../crates/solix-runtime/src/vm/debug.rs) driven directly by `run`, `test`, and `dap`.
- [Solixlib Architecture](solixlib.md) — Bundled standard library packages embedded inside `solix` release binaries and auto-bootstrapped into `~/.solix/packages/`.
- [CICD Architecture](cicd.md) — Automated CI verification gates and release train workflows publishing CLI installers, `.vsix` artifacts, and offline `solix wiki` bundles.
- [Installation Guide](../guide/01_installation.md) — End-user release installer instructions, `--bundled --force` verification, and `--vscode` extension installation.
- [CLI Overview Guide](../guide/02_cli_overview.md) — Practical starter showcase covering everyday `solix` project and store workflows.
- [Hello World Tutorial](../guide/03_hello_world.md) — Step-by-step introductory walkthrough scaffolding, checking, building, and running a package project.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level repository architecture hub summarizing all six Solix domains.
- [Repository Root README](../../README.md) — Project landing overview linking directly to the unified `solix` toolchain documentation.
- [Toolchain Specifications Index](../spec/toolchain/README.md) — Parent architecture link for all toolchain specification indexes and leaf docs.
- [Specifications Hub](../spec/README.md) — Cross-domain specification tree linking `spec/toolchain/` back to this domain architecture.
- [CLI Overview Guide](../guide/02_cli_overview.md) — Introductory CLI workflow guide redirecting readers here for end-to-end architectural internals.
- [Compilation Architecture](compilation.md) — Companion compiler architecture referencing CLI callers driving checking, compilation, and bundling.
- [Runtime VM Architecture](runtime.md) — Companion VM architecture documenting runtime consumers invoked by `solix run`, `solix test`, and `solix dap`.
- [Solixlib Architecture](solixlib.md) — Companion standard library architecture referencing automated first-run store bootstrap.
- [CICD Architecture](cicd.md) — Companion automation architecture referencing offline wiki site builds and VS Code extension artifacts.
