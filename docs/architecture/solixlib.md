# Solixlib Standard Library Architecture

| Metadata | Value |
| --- | --- |
| **Tier** | Architecture |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/manifest.yaml`](../../libraries/solixlib/manifest.yaml), [`libraries/solixlib/natives/solixlib_native/Cargo.toml`](../../libraries/solixlib/natives/solixlib_native/Cargo.toml), [`crates/solix-toolchain/src/assets.rs`](../../crates/solix-toolchain/src/assets.rs), [`crates/solix-runtime/src/native/ffi.rs`](../../crates/solix-runtime/src/native/ffi.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix standard library architecture (`solixlib`) defines the managed and host-native runtime substrate shared by general-purpose Solix applications, uniting precompiled `.slxb` bytecode archives with a dedicated Rust companion shared library so programs run uniformly across the interpreter, Cranelift JIT compiler, and standalone `.slxpac` distribution bundles. Authored as package `solix` (`version: "2.3.0"`, `kind: library`) under [`libraries/solixlib/manifest.yaml`](../../libraries/solixlib/manifest.yaml), the library structures its API surface across ten coherent namespaces—`solix.core`, `solix.collections`, `solix.io`, `solix.json`, `solix.compress`, `solix.crypto`, `solix.math`, `solix.net`, `solix.system`, and `solix.time`—while routing OS descriptor operations, compression codecs, cryptography, JSON parsing, networking, and scalar math intrinsics into [`libraries/solixlib/natives/solixlib_native/Cargo.toml`](../../libraries/solixlib/natives/solixlib_native/Cargo.toml) (`solixlib_native`, serving as the architectural `__native_solixlib` companion crate).

Unlike toolchains that bake standard library symbols opaquely into compiler internals, `solixlib` participates directly in Solix's declarative package manifest, optimization preset engine, dependency solver, and `.slxarc`/`.slxp` archive pipeline. During workspace creation, `solix new` resolves the bundled library version via [`crates/solix-toolchain/src/assets.rs`](../../crates/solix-toolchain/src/assets.rs) and pins `solix` inside a shared YAML dependency anchor across build profiles, whereas passing `--no-std` (or `--no-default-deps`) produces freestanding binaries completely free of standard library archives. Offline usability is enforced at compiler-build time: [`crates/solix-toolchain/build.rs`](../../crates/solix-toolchain/build.rs) embeds `solix.slxarc` inside the toolchain binary so first-run CLI execution materializes the full package offline into `~/.solix/packages` without requiring internet access.

Memory safety and resource determinism across this bytecode-to-native stack rely on explicit Automatic Reference Counting (ARC) invariants reinforced at every container and OS wrapper boundary. Doubly-linked list nodes and balanced AVL map nodes eliminate structural reference cycles with `weak` back-pointers and iterative `~ClassName()` destructors, array-backed collections prevent element loitering via immediate `default(T)` and `null` slot overwrites, and OS descriptor wrappers guarantee timely handle release through `~ClassName()` cleanup guards over native tables. Complementary runtime introspection exposes fifty-six `VmMetrics` telemetry counters alongside cycle-collector controls, while security and validation boundaries isolate sealed `.slxpac` mounts and report structured `E0330`–`E0334` diagnostics across catchable Solix exceptions and FFI traps.

> [!IMPORTANT]
> Compiler AST lowering, VM dispatch loops, Bacon-Rajan cycle collection internals, and workspace CLI orchestration span multiple crates outside `libraries/solixlib/`. Pair this monograph with the [Compilation Pipeline Architecture](compilation.md), the [Runtime Architecture](runtime.md), and the [Toolchain Architecture](toolchain.md) alongside the [Solixlib Specification Hub](../spec/solixlib/README.md).

## Package Structure, Library Compilation, and Native Companion

### Manifest Declaration and Target-Kind Invariants

Under [`libraries/solixlib/manifest.yaml`](../../libraries/solixlib/manifest.yaml), the `configuration` section identifies package `solix` at `version: "2.3.0"` with `description: Solix Standard Library`, `license: Apache-2.0`, and an empty `authors` sequence, organizing compilation around three named profiles: `release`, `debug`, and `test`. Both `release` and `debug` configure `kind: library` over `sources: [src]`, anchored structurally at [`libraries/solixlib/src/lib.slx`](../../libraries/solixlib/src/lib.slx), which opens `package solix;` and defines `public class Solix { public static int32 version() { return 1; } }` alongside subdirectories for all ten standard library namespaces.

Binding a profile to `kind: library` triggers `TargetKind::Library` enforcement inside [`ResolvedProfile::apply_target_kind_defaults`](../../crates/solix-common/src/project.rs), which overrides profile defaults by forcing both `embed_ast` to `true` and `strip_dead_code` to `false`. Those two invariants make standalone precompiled distribution feasible without redistributing `.slx` source trees: preserving unreferenced symbols ensures every public generic class, interface, trait method, and exception subclass survives into `binaries.slxb` even though a library declares no root executable entrypoint, while embedding the serialized `SLXAST01` metadata block directly inside `binaries.slxb` equips downstream builds to validate types, verify signatures, and specialize generics solely from packaged archives. Detailed target-kind and embedded metadata contracts reside in the [Target Kinds Specification](../spec/compilation/project_config/target_kinds.md) and the [SLXAST Metadata Specification](../spec/compilation/outputs/slxast_metadata.md).

### Optimization Presets, Test Entrypoint, and Dual Archive Staging

Profile compilation parameters derive systematically from numeric `optimization_level` settings (`0` through `3`) inside `ResolvedProfile::apply_optimization_defaults` in [`crates/solix-common/src/project.rs`](../../crates/solix-common/src/project.rs), computing coordinated defaults for `inline_threshold`, `debug_symbols`, `static`, `emit_disassembly`, `jit_mode`, `bytecode_optimization`, and `verify_checksum`. In `libraries/solixlib/manifest.yaml`, the `release` profile targets `optimization_level: 3`, inheriting `inline_threshold: 16`, `debug_symbols: false`, `static: true`, and `platforms: [all]` so portable standard library bytecode distributes optimized hot paths ready for downstream static or dynamic consumption.

Conversely, the `debug` profile specifies `optimization_level: 0` paired with an explicit `inline_threshold: 8` override, `debug_symbols: true`, `static: false`, and `platforms: [host]`, preserving debug metadata and full trace fidelity while retaining lightweight inlining for small wrappers during local development. The third profile, `test`, omits `kind: library` altogether so it compiles into an executable harness anchored at `entrypoint: TestRunner::test` across `sources: [src, tests]`, executing full stdlib verification suites under `optimization_level: 0`, `inline_threshold: 8`, `debug_symbols: true`, `static: false`, and debug native bindings. Downstream builders emit paired byte-identical `solix.slxp` and `solix.slxarc` ZIP containers packing `binaries.slxb`, minimal normalized `manifest.yaml`, `bin/`, and `resources/`. Formal preset rules and CI test/build workflows live in the [Optimization Presets Specification](../spec/compilation/project_config/optimization_presets.md), the [Library Builder Specification](../spec/cicd/publishing/library_builder.md), and the [Library Test Runner Specification](../spec/cicd/verification/library_test_runner.md).

> [!NOTE]
> Dual emission of identical `solix.slxp` and `solix.slxarc` ZIP containers preserves compatibility between local single-package installation flows and workspace cache indexing without duplicating compiled bytecode or staged native shared libraries.

```yaml
configuration:
  name: solix
  version: "2.3.0"
  description: Solix Standard Library
  license: Apache-2.0
  authors: []

profiles:
  release:
    kind: library
    optimization_level: 3
    inline_threshold: 16
    debug_symbols: false
    static: true
    sources: [src]
    platforms: [all]
    natives:
      solixlib_native:
        profile: release
        docker: true
```

### The `solixlib_native` Companion Crate and Cross-Target Compilation

Platform-specific system interfaces live inside a standalone Rust Cargo workspace at [`libraries/solixlib/natives/solixlib_native/Cargo.toml`](../../libraries/solixlib/natives/solixlib_native/Cargo.toml). Containing an empty `[workspace]` table to stay isolated from parent toolchain crates, package `solixlib_native` (`version = "2.0.0"`, `edition = "2021"`) compiles with `crate-type = ["cdylib", "rlib"]`, links `flate2` (`1.1.11`) and `serde_json` (`1.0.154`), and isolates Rust build caches inside `../../build/.cache/cargo` through `.cargo/config.toml`. Producing both `cdylib` and `rlib` crate targets allows `SharedLibraryLoader` to load platform shared libraries dynamically at VM startup while still enabling Rust-side integration harnesses to link against `solixlib_native` symbols directly. Both `release` and `debug` library profiles declare `natives.solixlib_native`, which causes `ProjectManifest::resolve_profile` inside [`crates/solix-common/src/project.rs`](../../crates/solix-common/src/project.rs) to append `solixlib_native` automatically into `dynamic_libraries`. Although ordinary user projects frequently follow the `__native_<name>` auto-discovery naming rule, the standard library declares its companion explicitly via `natives.solixlib_native` while exporting `solix_register_natives` as its runtime registration entrypoint.

Multi-platform release staging inside [`crates/solix-toolchain/src/commands/build.rs`](../../crates/solix-toolchain/src/commands/build.rs) leverages [`libraries/solixlib/natives/solixlib_native/Cross.toml`](../../libraries/solixlib/natives/solixlib_native/Cross.toml) when Docker cross-compilation is active (`docker: true`). The cross manifest pins container toolchains for five target architectures—`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-pc-windows-gnu` via `ghcr.io/cross-rs/<triple>:edge`, plus `x86_64-apple-darwin` and `aarch64-apple-darwin` via `solix/apple-darwin-cross:15.5-ubuntu`—forwarding `SOLIX_NATIVE_BUILD`, `OSXCROSS_*`, `CMAKE_OSX_*`, `CC_*`, `CXX_*`, `AR_*`, `RANLIB_*`, and `CARGO_TARGET_*` variables cleanly into isolated containers.

Once compiled, host and cross shared objects (`libsolixlib_native.so`, `.dylib`, or `solixlib_native.dll`) land under `stage/bin/<triple>/`, while `stage/manifest.yaml` records `dynamic_libraries: [solixlib_native]`, `supported_platforms`, and cryptographic `native_library_checksums` SHA-256 hashes (such as `bin/x86_64-unknown-linux-gnu/libsolixlib_native.so`). Downstream applications depending on `solix` invoke `stage_dependency_native_libraries` during linking so `SharedLibraryLoader` in [`crates/solix-runtime/src/context.rs`](../../crates/solix-runtime/src/context.rs) can verify digests before dynamically loading native code. Detailed packaging and loader rules appear in the [Packaging Layout Specification](../spec/solixlib/packaging/layout.md), the [Native Companion Specification](../spec/solixlib/packaging/native_companion.md), the [Native Builders Specification](../spec/compilation/bundling/native_builders.md), and the [Native Loader Specification](../spec/runtime/ffi/native_loader.md).

```mermaid
flowchart LR
    Manifest["libraries/solixlib/manifest.yaml (kind: library)"] --> ResolveProfile["ProjectManifest::resolve_profile"]
    ResolveProfile --> AstDefaults["apply_target_kind_defaults (embed_ast: true, strip_dead_code: false)"]
    ResolveProfile --> OptDefaults["apply_optimization_defaults (level 0..3 -> inline_threshold 0/4/8/16)"]
    ResolveProfile --> DynList["dynamic_libraries append solixlib_native"]
    SolixSrc["libraries/solixlib/src/*.slx (lib.slx + 10 Namespaces)"] --> SlxbOut["binaries.slxb (Bytecode + SLXAST01)"]
    AstDefaults --> SlxbOut
    OptDefaults --> SlxbOut
    NativeCrate["natives/solixlib_native (Cargo cdylib/rlib + Cross.toml)"] --> TripleBins["stage/bin/<5 Triples>/libsolixlib_native.*"]
    DynList --> StageMeta["stage/manifest.yaml (supported_platforms + SHA-256 Checksums)"]
    TripleBins --> StageMeta
    SlxbOut --> Archives["Identical solix.slxarc and solix.slxp Archives"]
    StageMeta --> Archives
```

## Default Dependency Pinning, Freestanding Binaries, and Offline Bootstrap

### Scaffolding Defaults versus `--no-std` Freestanding Projects

Standard library resolution treats `solix` as a pinned package dependency rather than a special compiler privilege, giving developers explicit version reproducibility while supporting zero-std freestanding binaries cleanly. Inside [`crates/solix-toolchain/src/commands/new.rs`](../../crates/solix-toolchain/src/commands/new.rs), `execute_new_package` inspects project flags defined in [`crates/solix-toolchain/src/cli.rs`](../../crates/solix-toolchain/src/cli.rs) before synthesizing project configuration and entry code. By default—whenever neither `--no-std` (aliased as `--no-default-deps`) is supplied nor an explicit `solix` override is passed via `--deps`—the scaffolder calls `assets::default_bundled_solix_version()` to read `"2.3.0"` from [`crates/solix-toolchain/assets/packages/bundled_manifest.json`](../../crates/solix-toolchain/assets/packages/bundled_manifest.json).

Using that pinned release version, scaffolding injects `solix: { version: "2.3.0", profile: release }` inside a reusable YAML anchor (`&dependencies`) shared across `release`, `debug`, and `test` profiles, and emits `src/main.slx` importing `solix.io.Console` and invoking `Console::println`, matching the starter flow in [Hello World](../guide/03_hello_world.md). Passing `--no-std` (`--no-default-deps`) bypasses standard library injection altogether, omitting any `solix` reference from `manifest.yaml` and generating a clean freestanding `Main::main()` entrypoint. Freestanding applications retain access to compiler language types, user `--deps` packages, and VM host builtins without bundling `binaries.slxb` or `libsolixlib_native`, as documented in the [`solix new` Specification](../spec/toolchain/commands/new.md), the [`solix build` Specification](../spec/toolchain/commands/build.md), and the [Dependency Solver Specification](../spec/compilation/dependency_system/solver.md).

### Build-Time Archive Embedding and Target Stripping

Because default projects pin `solix@2.3.0` immediately upon creation, the CLI toolchain ships the compiled `solix.slxarc` container directly inside its own executable so first-run builds succeed completely offline. During compilation of the toolchain crate, [`crates/solix-toolchain/build.rs`](../../crates/solix-toolchain/build.rs) runs `collect_bundled_packages` over [`crates/solix-toolchain/assets/packages/bundled_manifest.json`](../../crates/solix-toolchain/assets/packages/bundled_manifest.json) (`schema_version: 1`, referencing `solix` version `2.3.0` via `archive_rel_path: "solix-release@2.3.0/solix.slxarc"` alongside `raylib` version `6.2.0`).

When host-only single-target distribution installers are built with `SOLIX_STRIP_FOREIGN_BUNDLED_LIBS=1`, the build script invokes `filter_slxarc_for_target` on each archive, pruning non-matching foreign target subdirectories from `bin/` and updating the staged manifest accordingly before packing `EMBEDDED_BUNDLED_MANIFEST` and `EMBEDDED_BUNDLED_PACKAGES_PACK` directly into the compiled binary. Keeping foreign triple binaries out of end-user installer binaries minimizes CLI binary footprint while preserving full multi-target packs when cross-targeting builds require all five native triples.

### First-Run Offline Materialization into `~/.solix/packages`

When any `solix` CLI subcommand initializes the local registry through [`PackageRegistry::load_or_sync`](../../crates/solix-toolchain/src/registry.rs), it executes `assets::ensure_bundled_packages_installed` prior to dependency resolution. This check returns immediately whenever `SOLIX_NO_AUTO_BOOTSTRAP=1` is active in the environment or when the version-pinned sentinel file `.bundled_bootstrapped_v<CARGO_PKG_VERSION>` already exists in `~/.solix/packages`. Otherwise, `install_bundled_packages_inner` locates pre-staged archives on disk via `resolve_bundled_packages_dir` or unpacks the compiled-in payload via `materialize_embedded_bundled_packages`.

Each archive is opened through `SlxarcArchive` inside [`crates/solix-common/src/project.rs`](../../crates/solix-common/src/project.rs) with strict Zip-Slip path sanitization, unpacked into `~/.solix/packages/<name>-<profile>@<version>/` (materializing synchronized `.slxarc` and `.slxp` copies), recorded inside `registry.json`, registered in `FilesystemPackageCache`, and finalized by creating `.bundled_bootstrapped_v<CARGO_PKG_VERSION>`. Version-stamping the bootstrap sentinel ensures CLI upgrades re-materialize updated bundled standard library versions cleanly while steady-state invocations skip extraction entirely. Details of offline provisioning, cache synchronization, and opt-out flags appear in the [Bootstrap Specification](../spec/solixlib/packaging/bootstrap.md), the [Bundled Bootstrap Store Specification](../spec/toolchain/store/bundled_bootstrap.md), the [Package Store Specification](../spec/toolchain/store/package_store.md), and the [Package Registry Specification](../spec/toolchain/store/registry.md).

```mermaid
sequenceDiagram
    participant Dev as Developer Shell
    participant CLI as solix CLI (registry.rs / new.rs)
    participant Assets as assets.rs (Embedded Pack)
    participant Store as ~/.solix/packages Store
    Dev->>CLI: Invoke solix new myapp (default mode)
    CLI->>Assets: ensure_bundled_packages_installed()
    alt No .bundled_bootstrapped_v<ver> and SOLIX_NO_AUTO_BOOTSTRAP != 1
        Assets->>Assets: resolve_bundled_packages_dir or materialize_embedded_bundled_packages
        Assets->>Store: SlxarcArchive Zip-Slip extract to solix-release@2.3.0/
        Assets->>Store: Populate .slxarc, .slxp, registry.json, FilesystemPackageCache
        Assets->>Store: Write .bundled_bootstrapped_v<CARGO_PKG_VERSION>
    else Sentinel Present or Opted Out
        Assets-->>CLI: Skip Bootstrap Immediately
    end
    CLI->>Assets: default_bundled_solix_version() -> "2.3.0"
    CLI-->>Dev: Generate manifest.yaml (&dependencies solix 2.3.0) + src/main.slx
```

> [!TIP]
> Air-gapped CI workers and deterministic container images can pre-seed `~/.solix/packages` explicitly using [`solix pkg` install](../spec/toolchain/commands/install.md) and export `SOLIX_NO_AUTO_BOOTSTRAP=1` to lock the local package store against automatic extraction during parallel builds.

## Bytecode-to-Native FFI Bridge and Runtime Builtins

### Two-Tier Execution Split and Multi-Alias Native Registration

Operations in `solixlib` follow an explicit layered division between pure Solix bytecode methods and `private static native` declarations linked against `solixlib_native`. Exposing public APIs in Solix source rather than raw native externs allows argument null checking, range assertions, generic type instantiation, pure collection algorithms, and exception construction to remain portable across VM backends and optimizable by bytecode inlining. Only low-level host OS interfaces, UTF-8/numeric parsing routines, codecs, cryptography, networking, and transcendental math cross down through `private static native` methods implemented across nine modular units in `solixlib_native`: `console_io`, `fs_path`, `string_prim`, `math_time`, `sys_process`, `crypto`, `json_bridge`, `compress_bridge`, and `net_bridge`.

Upon loading `libsolixlib_native` into [`RuntimeContext`](../../crates/solix-runtime/src/context.rs), `SharedLibraryLoader` resolves and executes the exported C-ABI initializer `solix_register_natives`. Through the host registrar callback, `solixlib_native` registers each native function across multiple normalized symbol aliases—`Class_method`, `solix_<mod>_Class_method`, and `Class::method`—making dispatch invariant across imported aliases and direct static references across both bytecode interpreter loops (`engine.rs` and `fast.rs` inside `solix-runtime`) and JIT call sites. While user-authored native extensions commonly integrate via `__native_<name>` naming discovery, `solix` guarantees deterministic loading on every target by pairing its explicit `natives.solixlib_native` declaration with `ProjectManifest::resolve_profile` propagation into `dynamic_libraries`.

In parallel, [`NativeRegistry::with_builtins()`](../../crates/solix-runtime/src/native/builtins.rs) registers eight runtime-embedded Rust builtins (`print`, `println`, `Console::print`, `Console::println`, `assert`, `clock`, `now`, and `__builtin_str_concat`) directly inside `solix-runtime` so freestanding `--no-std` programs and VM assertions run even without `solixlib` attached, while Cranelift JIT compilation in [`crates/solix-runtime/src/vm/jit/compiler.rs`](../../crates/solix-runtime/src/vm/jit/compiler.rs) lowers `Math::sqrt` directly into a native hardware `sqrt` instruction without entering C-ABI marshaling. ABI discovery and builtin registration contracts reside in the [Native Registry Specification](../spec/runtime/execution/native_registry.md), the [Runtime Builtins Specification](../spec/runtime/execution/builtins.md), and the [JIT Codegen Specification](../spec/runtime/execution/jit/codegen.md).

### `SolixCValue` ABI, Panic Isolation, and `out_error` Trap Semantics

Crossing the FFI bridge inside [`crates/solix-runtime/src/native/ffi.rs`](../../crates/solix-runtime/src/native/ffi.rs), `invoke_c_native` delivers every `private static native` invocation with three uniform arguments: `*mut c_void` identifying the live `SolixVmContext` (validated by magic sentinel `SOLIX_VM_CONTEXT_MAGIC = 0x534F_4C49_5856_4D43` for allocating guest heap strings and byte buffers safely), `*const SolixCValue` carrying parameters tagged across seven ABI variants (`0=Null`, `1=Bool`, `2=I32`, `3=I64`, `4=F64`, `5=Ref`, `6=FnPtr`), and `*mut SolixCValue` referencing `out_error`. Inside `solixlib_native`, FFI entrypoints wrap native Rust logic inside `std::panic::catch_unwind` boundaries so internal panics in external crates cannot unwind unpredictably across foreign C frames into the VM stack.

Failure semantics differ fundamentally depending on whether validation fails in `.slx` wrappers or in native Rust code. Validation inside pure Solix code (such as `JsonValue::parse` null guards, `File::resolve_mount_path` container write checks, or `HttpClient` scheme checks) executes guest `throw` instructions carrying typed `Exception` subclasses catchable inside user `try`/`catch` handlers. Conversely, failures reported inside `solixlib_native` populate `out_error` via `set_native_error`, allocating a guest `BlockTag::String` through `SolixVmContext`; `invoke_c_native` inspects `out_error` on return and raises [`RuntimeError::NativeFunctionError`](../../crates/solix-runtime/src/exceptions/errors.rs) (`R0015`), terminating the active VM execution cleanly as an uncatchable runtime trap unless handled by an embedding host process. Formal ABI structs and error trap handling appear in the [FFI ABI Contract](../spec/runtime/ffi/abi_contract.md) and the [Runtime Traps Specification](../spec/runtime/errors/runtime_traps.md).

```mermaid
flowchart LR
    Bytecode["Pure Solix Wrapper Method (.slxb)"] --> PreCheck{"Validate Arguments / Policy in .slx?"}
    PreCheck -- "Fail" --> GuestThrow["throw Typed Exception (Catchable try/catch)"]
    PreCheck -- "Pass" --> CallPath{"JIT Intrinsic Match?"}
    CallPath -- "Math::sqrt" --> CraneliftSqrt["Cranelift IR Hardware f64 sqrt (Zero FFI)"]
    CallPath -- "private static native" --> Marshal["invoke_c_native (SOLIX_VM_CONTEXT_MAGIC + SolixCValue[0..6])"]
    Marshal --> RustGuard["solixlib_native catch_unwind + 9 Implementation Modules"]
    RustGuard -- "Ok Result" --> GuestAlloc["Allocate Guest BlockTag::String / Bytes via SolixVmContext"]
    RustGuard -- "set_native_error" --> TrapR0015["RuntimeError::NativeFunctionError (R0015 VM Trap)"]
```

## Namespace Architecture Across the Ten Standard Library Domains

### `solix.core`: Scalar Primitives, UTF-8 Strings, Traits, and Exceptions

The `solix.core` domain defines language-level scalar utilities, text types, monadic containers, behavioral trait interfaces, and the exception class hierarchy compiled in the [Core Domain Specification](../spec/solixlib/core/README.md). Rather than modeling scalar numbers with heap-boxed wrapper classes (`Integer`, `Double`) descending from a single `Object` root class, Solix preserves zero-overhead unboxed scalar semantics backed by static utility class `Primitives` alongside standard numeric aliases (`int`, `long`, `short`, `byte`, `ubyte`, `ushort`, `uint`, `ulong`, `float`, `double`), numeric extreme and IEEE-754 constants (`MIN_*`, `MAX_*`, `NaN`, `POSITIVE_INFINITY`, `NEGATIVE_INFINITY`, `MIN_DOUBLE`, `MAX_DOUBLE`), 32-bit and 64-bit bit-counting and rotation intrinsics (`count_leading_zeros64`, `count_trailing_zeros64`, `bit_count64`), raw IEEE-754 bit conversions, generic structural hashing (`hash_any<T>`), and ASCII `char` helpers specified in [Primitives](../spec/solixlib/core/primitives.md) and [Variables and Types](../guide/04_variables_and_types.md).

Text storage cleanly splits immutable value strings from amortized mutable construction buffers. Immutable UTF-8 `String` instances support byte conversions (`to_utf8_bytes`, `from_utf8_bytes`), parameterized template interpolation (`format`, `format_array`), equality and lexicographical comparison operators (`+`, `==`, `!=`, `<`, `<=`, `>`, `>=`), and `string_prim.rs` Unicode/numeric bridges, while `StringBuilder` grows internal character buffers by capacity doubling up to an explicit `1073741824`-byte ceiling before risking allocation exhaustion ([String](../spec/solixlib/core/string.md), [StringBuilder](../spec/solixlib/core/string_builder.md)). Uniform container contracts rest on five trait interfaces—`IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>`—complemented by `Optional<T>` and `Result<T, E>` for explicit value-level absence and non-throwing error channels ([Core Interfaces](../spec/solixlib/core/interfaces.md), [Optional](../spec/solixlib/core/optional.md), [Result](../spec/solixlib/core/result.md)).

Exception propagation organizes twenty-four concrete exception classes under root `Exception`, separating structural faults (`RuntimeException`, `IllegalArgumentException`, `ArgumentNullException`, `ArgumentOutOfRangeException`, `IndexOutOfBoundsException`, `NullPointerException`, `InvalidOperationException`, `ArithmeticException`, `InvalidCastException`, `UnsupportedOperationException`, `NoSuchElementException`, `OutOfMemoryException`, `AssertionError`), format faults (`FormatException`, `NumberFormatException`), I/O and timeout failures (`IOException`, `FileNotFoundException`, `EndOfStreamException`, `DirectoryNotFoundException`, `TimeoutException`), key misses (`KeyNotFoundException`), and security, cryptographic, or subprocess errors (`SecurityException`, `CryptoException`, `ProcessException`), as specified in the [Exceptions Specification](../spec/solixlib/core/exceptions.md) and [Error Handling Guide](../guide/08_error_handling.md).

### `solix.collections`: Trait Hierarchy, Algorithms, Separate-Chaining Maps, and Trees

Generic data structures in `solix.collections` unify container semantics over an eight-interface trait hierarchy (`IIterator`, `IIterable`, `IReadOnlyCollection`, `ICollection`, `IList`, `IDeque`, `ISet`, and `IMap`), pair records (`KeyValuePair<K, V>`), structural equality and stringification utilities (`Collections::are_equal<T>`, `Collections::to_string<T>`), and in-place slice primitives in `Algorithms` (QuickSort `sort_int32`, `sort_int64`, `sort_float64`, generic comparator `sort<T>`, binary search, `min`, `max`, `reverse`, `swap`, `fill`, `copy`, `equals`, `is_sorted`, and LCG `shuffle`). Normative contracts and generic trait rules reside in the [Collections Domain Specification](../spec/solixlib/collections/README.md), [Collections Interfaces](../spec/solixlib/collections/interfaces.md), [Collections Utility](../spec/solixlib/collections/collections_util.md), [KeyValuePair](../spec/solixlib/collections/key_value_pair.md), and [Algorithms](../spec/solixlib/collections/algorithms.md).

Sequence implementations pair algorithmic guarantees with explicit memory profiles. Contiguous `List<T>` begins with default capacity `16`, respects a minimum shrink floor of `4` and maximum growth limit of `1073741824`, and drives `Stack<T>` (paired with `StackIterator`) as well as binary min-heap ordering inside `PriorityQueue<T>`. Linked nodes in `LinkedList<T>` (`LinkedListNode<T>`) optimize constant-time endpoint insertion and removal, whereas `Deque<T>` runs atop a dynamically resizing circular array buffer powering FIFO adapters in `Queue<T>`, and `CircularBuffer<T>` enforces fixed-capacity ring overwriting without unbounded growth ([List](../spec/solixlib/collections/list.md), [LinkedList](../spec/solixlib/collections/linked_list.md), [Stack](../spec/solixlib/collections/stack.md), [Queue](../spec/solixlib/collections/queue.md), [Deque](../spec/solixlib/collections/deque.md), [PriorityQueue](../spec/solixlib/collections/priority_queue.md), [CircularBuffer](../spec/solixlib/collections/circular_buffer.md)).

Associative and bit-level containers balance cache behavior, ordered iteration, and compact bit representation. `HashMap<K, V>` organizes hash buckets via **separate chaining** of `HashMapEntry<K, V>` linked nodes and grows by power-of-two capacity doubling whenever entry count reaches a 75% load threshold evaluated as `(capacity / 4) * 3`, wrapping `HashSet<T>` cleanly atop `HashMap<T, bool>`. Ordered maps in `TreeMap<K, V>` maintain height-balanced AVL trees over `TreeMapNode<K, V>` records, delegating ordered uniqueness for `TreeSet<T>` atop `TreeMap<T, bool>`, while `BitSet` packs dense boolean vectors into 64-bit integer words accelerated by `Primitives::count_leading_zeros64`, `count_trailing_zeros64`, and `bit_count64` ([HashMap](../spec/solixlib/collections/hash_map.md), [TreeMap](../spec/solixlib/collections/tree_map.md), [HashSet](../spec/solixlib/collections/hash_set.md), [TreeSet](../spec/solixlib/collections/tree_set.md), [BitSet](../spec/solixlib/collections/bit_set.md)).

> [!NOTE]
> `HashMap<K, V>` uses explicit **separate chaining** via heap-allocated `HashMapEntry<K, V>` bucket lists rather than open-addressed flat arrays, guaranteeing stable entry iteration boundaries across hash collisions while pairing cleanly with `IHashable` and `Primitives::hash_any<T>`.

```mermaid
flowchart LR
    MapKey["Key Hash (IHashable / hash_any)"] --> BucketSlot["Bucket Index = hash & (capacity - 1)"]
    BucketSlot --> ChainHead["HashMapEntry<K, V> Separate Chain"]
    ChainHead --> LoadCheck{"count >= (capacity / 4) * 3 ?"}
    LoadCheck -- Yes --> RehashDouble["Double Bucket Array & Relink Nodes"]
    TreeKey["Comparable Key (IComparable)"] --> AvlRoot["TreeMapNode<K, V> (weak parent_node)"]
    AvlRoot --> RotateBalance["AVL Height Check & Single/Double Rotations"]
```

### `solix.io`: Host Terminal, Filesystem, Layered Streams, and `mount://` Protections

Host filesystem manipulation, console text streams, packaged resource lookup, and layered binary or character streams execute inside `solix.io`, cataloged in the [I/O Domain Specification](../spec/solixlib/io/README.md). Static facade types—`Console` ([`console.md`](../spec/solixlib/io/console.md)), `File` ([`file.md`](../spec/solixlib/io/file.md)), `Directory` ([`directory.md`](../spec/solixlib/io/directory.md)), `Path` ([`path.md`](../spec/solixlib/io/path.md)), `Resource` ([`resource.md`](../spec/solixlib/io/resource.md)), and mode enums ([`enums.md`](../spec/solixlib/io/enums.md))—bridge validated paths and permissions down into `console_io.rs` and `fs_path.rs` native hooks.

Streaming I/O composes storage backends with buffering and UTF-8 text decoders cleanly across the [Stream Interface](../spec/solixlib/io/stream_interface.md). At the backing layer, `FileStream` ([`file_stream.md`](../spec/solixlib/io/file_stream.md)) indexes host OS file handles tracked inside the runtime `STREAM_TABLE`, whereas `MemoryStream` ([`memory_stream.md`](../spec/solixlib/io/memory_stream.md)) operates solely over managed byte arrays in memory without consuming host descriptors. Decorator streams stack uniformly atop either source: `BufferedReader` ([`buffered_reader.md`](../spec/solixlib/io/buffered_reader.md)) reduces syscall frequency via block pre-fetching, while `StreamReader` ([`stream_reader.md`](../spec/solixlib/io/stream_reader.md)) and `StreamWriter` ([`stream_writer.md`](../spec/solixlib/io/stream_writer.md)) translate UTF-8 strings over raw byte streams.

Path resolution in `File::resolve_mount_path` protects immutable `.slxpac` distribution containers from accidental corruption at runtime. On first path resolution, `File` queries and caches `Environment::is_container_slxpac()` (`VmMetrics` ID `36`); when inside a `.slxpac` container, any write, append, create, or delete call addressing a `mount://` URI raises a catchable `IOException` with `[E0330]` immediately in bytecode, whereas reads targeting `mount://` redirect through `Resource::get_path` (resolving against `SOLIX_RESOURCE_ROOT` or `./resources`, matching the asset bundle rules in the [Resource Staging Specification](../spec/compilation/bundling/resource_staging.md)), and unbundled host processes resolve `mount://` directly inside `./resources/`.

```mermaid
flowchart TD
    FileCall["File Operation Accepting URI / Path"] --> IsMount{"Starts with mount:// ?"}
    IsMount -- No --> HostFs["Normalize with Path -> Dispatch to fs_path.rs"]
    IsMount -- Yes --> CacheCheck["Read Cached Environment::is_container_slxpac() (VmMetrics ID 36)"]
    CacheCheck -- "false (Host Workspace)" --> WriteHost["Resolve mount:// -> ./resources/ (Read/Write Permitted)"]
    CacheCheck -- "true (Inside .slxpac Bundle)" --> OpKind{"Read or Mutate Operation?"}
    OpKind -- "Read" --> ResolveRes["Route Through Resource::get_path (SOLIX_RESOURCE_ROOT or ./resources)"]
    OpKind -- "Write / Create / Delete" --> FailE0330["throw IOException [E0330] (Immutable Container Mount Guard)"]
```

### `solix.json`: DOM Value Parsing and `serde_json` Serialization

Structured JSON serialization in `solix.json` combines an ergonomic managed DOM tree centered on [`JsonValue`](../spec/solixlib/json/json_value.md) with high-throughput parsing and formatting inside `json_bridge.rs` atop Rust's `serde_json` (`1.0.154`). In `JsonValue::parse`, bytecode checks input nullability before forwarding strings over `SolixCValue`, converting null inputs directly into `JsonException` with `[E0332]` while translating `serde_json` syntax errors or malformed token streams through `[E0332]` native errors back across the VM boundary. Keeping parser state machines in compiled Rust rather than interpreter loops ensures RFC-8259 strictness and linear-time DOM materialization without maintaining duplicate lexers across languages; full query and serialization APIs appear in the [JSON Domain Specification](../spec/solixlib/json/README.md).

### `solix.compress`: RFC Streaming Codecs Over `flate2`

Lossless compression inside `solix.compress` surfaces raw DEFLATE payloads ([`deflate.md`](../spec/solixlib/compress/deflate.md)), zlib-framed buffers ([`zlib.md`](../spec/solixlib/compress/zlib.md)), and CRC-checked gzip streams ([`gzip.md`](../spec/solixlib/compress/gzip.md)) over a shared native adapter inside `compress_bridge.rs` powered by Rust crate `flate2` (`1.1.11`). Solix wrappers accept managed byte buffers and compression levels, marshal them through `SolixCValue` into `flate2` encoders and decoders, allocate output byte arrays back onto the guest heap via `SolixVmContext`, and tag invalid compression levels or corrupted compressed payloads with `[E0334]` diagnostics under the [Compression Domain Specification](../spec/solixlib/compress/README.md).

### `solix.crypto`: Hashing Digests, Base64, and Hex Encoding

Cryptographic digests and ASCII transport encodings reside in `solix.crypto`, exposing message hashing ([`hash.md`](../spec/solixlib/crypto/hash.md)), Base64 encoding and decoding ([`base64.md`](../spec/solixlib/crypto/base64.md)), and hexadecimal formatting ([`hex.md`](../spec/solixlib/crypto/hex.md)) implemented over `crypto.rs` inside `solixlib_native`. Validation mismatches such as truncated Base64 inputs or malformed hex digits surface cleanly as typed `CryptoException` errors in managed code so binary protocols, checksum validation routines, and integrity verifiers handle corrupt payloads deterministically as specified in the [Cryptography Domain Specification](../spec/solixlib/crypto/README.md).

### `solix.math`: Algebraic Pure Bytecode, Native Transcendentals, and SplitMix64 `Random`

Numerical routines in `solix.math` intentionally restrict scope to two dedicated classes—`Math` and `Random`—omitting linear algebra vector or matrix types from the standard library. Constants (`PI`, `EULER`, `E_CONST`, `TAU`, `EPSILON`) and pure arithmetic functions (`abs`, `min`, `max`, `clamp`, `sign`, `copy_sign`, `min_all`, `max_all`, `to_radians`, `to_degrees`, `gcd`, `lcm`, `factorial`, `is_prime`) execute natively in Solix bytecode so hot inner loops remain eligible for profile-driven inlining, whereas twenty-two transcendental, trigonometric, hyperbolic, and rounding functions dispatch to `math_time.rs`—with `Math::sqrt` specifically lowered to a direct Cranelift hardware `sqrt` instruction under JIT compilation ([Math API](../spec/solixlib/math/math.md)). Pseudo-random number generation in `Random` executes a pure-Solix SplitMix64 generator initialized once from OS entropy through `Random::native_seed()`, avoiding per-sample FFI transitions across simulation loops ([Math Domain Specification](../spec/solixlib/math/README.md), [Random API](../spec/solixlib/math/random.md)).

### `solix.time`: Monotonic Instants, Durations, Stopwatch, and Calendar Dates

Chronological math and benchmarking inside `solix.time` query wall-clock and monotonic OS clocks exposed by `math_time.rs` across four complementary value classes specified in the [Time Domain Specification](../spec/solixlib/time/README.md). Exact elapsed intervals use signed nanosecond-precision `Duration` ([`duration.md`](../spec/solixlib/time/duration.md)) values alongside monotonic `Instant` ([`instant.md`](../spec/solixlib/time/instant.md)) timestamps insulated from NTP clock steps, instrumentation helpers wrap `Instant` deltas inside `Stopwatch` ([`stopwatch.md`](../spec/solixlib/time/stopwatch.md)), and wall-clock calendar representations reside in `DateTime` ([`date_time.md`](../spec/solixlib/time/date_time.md)) with UTC and local timezone transformations.

### `solix.net`: Descriptor-Backed Sockets and Pure-Solix `HttpClient`

Transport networking and HTTP/1.1 client requests in `solix.net` pair OS socket descriptors indexed inside `SOCKET_MAP` (`net_bridge.rs`) with managed endpoint wrappers (`TcpListener` in [`tcp_listener.md`](../spec/solixlib/net/tcp_listener.md), `TcpStream` in [`tcp_stream.md`](../spec/solixlib/net/tcp_stream.md), and `UdpSocket` in [`udp_socket.md`](../spec/solixlib/net/udp_socket.md)), channeling failures through `NetworkException` ([`network_exception.md`](../spec/solixlib/net/network_exception.md)). Sitting above raw sockets, `HttpClient` ([`http_client.md`](../spec/solixlib/net/http_client.md)) builds HTTP/1.1 requests and response parsers directly in pure Solix bytecode atop `TcpStream` rather than embedding TLS inside `solixlib_native`; as a direct consequence, `HttpClient` validates URIs pre-dispatch and raises catchable `[E0333]` `NetworkException` errors on null strings, empty URLs, `https://` targets, unsupported schemes, or empty server responses under the [Net Domain Specification](../spec/solixlib/net/README.md).

### `solix.system`: Environment, Subprocess Handles, and 56-Channel VM Introspection

Host process orchestration and live runtime inspection reside inside `solix.system`, indexed under the [System Domain Specification](../spec/solixlib/system/README.md). Operating system queries and child subprocess lifecycles span `Environment` ([`environment.md`](../spec/solixlib/system/environment.md)), `Process` ([`process.md`](../spec/solixlib/system/process.md)), `ProcessResult` ([`process_result.md`](../spec/solixlib/system/process_result.md)), and `solix.system.Console` ([`system_console.md`](../spec/solixlib/system/system_console.md), aliasing `solix::io::Console`), managing native process handles inside `PROCESS_TABLE` (`sys_process.rs`) and reporting errors via `ProcessException`.

VM runtime introspection centers on [`Vm`](../spec/solixlib/system/vm.md) and [`VmMetrics`](../spec/solixlib/system/vm_metrics.md). Invoking `Vm::metrics()` atomically gathers fifty-six integer telemetry channels (`0` through `55`) covering heap allocations (`0..=11`), ARC and cycle collector statistics (`12..=19`), operand/call stack occupancy (`20..=27`), bytecode and JIT execution counts (`28..=35`), distribution container context flags (`36..=43`, recording `container_is_slxpac` at ID `36`, `container_is_slxarc` at ID `37`, and `container_is_slxb` at ID `38`), and OS host process memory counters (`44..=55`). Complementary methods `Vm::set_cycle_threshold(int32)` and `Vm::collect_cycles()` allow applications to govern cycle reclamation pauses explicitly alongside typed numeric workloads.

```solix
package telemetry_example;

import solix.io.Console;
import solix.math.Math;
import solix.system.Vm;

public class Main {
    public static int32 main() {
        Vm::set_cycle_threshold(64);
        float64 magnitude = Math::sqrt(144.0);
        Vm::collect_cycles();
        Console::println("Runtime introspection cycle completed.");
        return 0;
    }
}
```

## ARC Ownership, Weak Cycle-Breaking, and Destructor Guarantees

### `weak` Graph Back-Pointers and Anti-Loitering Slot Clearing

Memory reclamation throughout `solixlib` leverages compiler-managed Automatic Reference Counting reinforced at every data structure invariant so collections never create hidden reference cycles or retain stale object graphs across reuse. Within pointer-linked structures, backward or upward links explicitly declare `weak` references: `LinkedListNode<T>` stores its predecessor pointer in `weak previous_node`, and `TreeMapNode<K, V>` stores its parent reference in `weak parent_node`. Because `weak` fields never increment target strong reference counts, forward spine links (`next`) and tree descent branches (`left` and `right`) preserve strictly acyclic single-owner ownership hierarchies that tear down automatically as outer container counts reach zero.

Simultaneously, array-backed and bucket-indexed collections prevent element loitering whenever logical length shrinks below backing buffer capacity. Whenever `List<T>`, `Deque<T>`, `CircularBuffer<T>`, or `HashMap<K, V>` removes, pops, clears, or overwrites entries inside existing storage arrays, the implementation writes `default(T)` or `null` directly into the vacated element or bucket slot, releasing the strong reference count of the evicted value immediately instead of deferring deallocation until backing buffer reallocation or container destruction.

### Iterative Tree/List Teardown, Bacon-Rajan Cycle Collection, and RAII Handle Close

Even purely acyclic node chains pose subtle runtime hazards when destructors cascade recursively across thousands of heap links, risking native stack overflow during bulk drops. Both `~LinkedList()` (invoking iterative `clear()`) and balanced tree destructors `~TreeMap()` and `~TreeSet()` (invoking iterative `clear_subtree` and `clear()` traversal) sever node links incrementally before VM teardown runs, bounding stack consumption to constant depth regardless of container cardinality. Whenever user objects stored inside collections themselves form cyclic object graphs, ARC root buffering schedules suspected roots in `GcColor::Purple` until the runtime's Bacon-Rajan trial-deletion collector executes automatically at threshold or manually via `Vm::collect_cycles()` as documented in the [ARC Memory Architecture](../spec/runtime/memory/arc.md) and the [Cycle Collector Specification](../spec/runtime/memory/cycle_collector.md).

Resource-owning wrappers enforce deterministic kernel handle reclamation identically across `solix.io`, `solix.net`, and `solix.system`. Every stateful handle class—`FileStream`, `BufferedReader`, `StreamReader`, `StreamWriter`, `TcpStream`, `TcpListener`, `UdpSocket`, and `Process`—implements an explicit idempotent `close()` routine protected by sentinel guards (`closed_flag` or `socket_id == 0`) paired with a deterministic `~ClassName()` destructor that invokes the same teardown path to purge runtime `STREAM_TABLE`, `SOCKET_MAP`, and `PROCESS_TABLE` entries as soon as strong ownership drops to zero (see [Memory and ARC](../guide/07_memory_and_arc.md)).

```mermaid
flowchart TD
    DropEvent["Scope Exit, Pop, Remove, or Clear Operation"] --> Category{"Collection or Handle Kind?"}
    Category -- "List / Deque / CircularBuffer / HashMap" --> SlotClear["Overwrite Vacated Slot with default(T) or null"]
    SlotClear --> FastDrop["Evicted Strong Reference Decrements Immediately"]
    Category -- "LinkedList / TreeMap / TreeSet" --> WeakLink["weak previous_node / weak parent_node Prevent Cycles"]
    WeakLink --> IterFree["~LinkedList() / ~TreeMap() / ~TreeSet() Iterative Clear"]
    Category -- "FileStream / Readers / Writers / Sockets / Process" --> HandleDtor["~ClassName() Destructor Evaluates closed_flag / socket_id Sentinel"]
    HandleDtor --> PurgeNative["Idempotent Cleanup Across STREAM_TABLE / SOCKET_MAP / PROCESS_TABLE"]
    FastDrop --> ResidualCycles{"Cyclic User Objects Held Inside?"}
    IterFree --> ResidualCycles
    ResidualCycles -- "Purple Buffer" --> CollectSweep["Threshold Trigger or Vm::collect_cycles() Reclaims Graph"]
```

## Structured Stdlib Diagnostics and Container Boundaries

### Error Attribution Across `E0330` Through `E0334`

Cross-boundary validation and native failure modes inside `solixlib` share five contiguous diagnostic codes from `E0330` through `E0334`, giving operators immediate domain attribution across container I/O mounts, native string parsing, JSON decoding, network transport, and stream codecs. Diagnostic `E0330` enforces `.slxpac` container read-only protection inside `File::resolve_mount_path`: whenever `Environment::is_container_slxpac()` evaluates true, any mutating `mount://` request immediately throws a catchable `IOException` carrying `[E0330]` before touching host filesystems. Diagnostic `E0331` belongs to `string_prim.rs` inside `solixlib_native`, identifying UTF-8 transcoding violations, malformed formatting templates, or invalid numeric conversions.

Diagnostics `E0332` through `E0334` attribute parser, transport, and compression faults cleanly across bytecode and FFI adapters. Inside `solix.json`, `[E0332]` marks null inputs rejected by `JsonValue::parse` as well as malformed JSON token or type errors emitted by `serde_json` in `json_bridge.rs`. Inside `solix.net`, `[E0333]` tags pure-Solix `HttpClient` rejections for null, empty, `https://`, and unsupported-scheme URIs or empty HTTP payloads alongside host socket bind, connect, and read/write failures in `net_bridge.rs`. Completing the block, `[E0334]` originates in `compress_bridge.rs` whenever `flate2` encounters out-of-range compression levels or corrupt gzip, zlib, and DEFLATE headers; normative message formats appear in the [Stdlib Errors Specification](../spec/solixlib/errors/stdlib_errors.md) and the [Errors Index](../spec/solixlib/errors/README.md).

### Exception `throw` Recovery versus `R0015` Native Faults

Because standard library logic straddles managed `.slxb` bytecode and `solixlib_native`, callers must distinguish between pure-Solix `throw` validation and host `set_native_error` traps when structuring fault-tolerant error handling. Validation failures caught inside `.slx` wrappers—specifically `[E0330]` container write denials inside `File::resolve_mount_path`, `[E0332]` null-string guards in `JsonValue::parse`, and `[E0333]` URI or empty-response checks in `HttpClient`—execute managed `throw` statements carrying `IOException`, `JsonException`, or `NetworkException`, enabling normal recovery inside guest `try`/`catch` blocks.

In production software operating on untrusted files, sockets, or container archives, combining catchable exception guards with explicit `Result<T, E>` return values preserves process uptime for invalid URIs and immutable `mount://` paths while isolating lower-level FFI faults cleanly. Conversely, host codec or OS failures (`[E0331]` in `string_prim.rs`, `[E0332]` in `json_bridge.rs`, `[E0333]` in `net_bridge.rs`, and `[E0334]` in `compress_bridge.rs`) report errors out of Rust by calling `set_native_error` to write a `BlockTag::String` into `out_error`, terminating the VM frame with [`RuntimeError::NativeFunctionError`](../../crates/solix-runtime/src/exceptions/errors.rs) (`R0015`).

```mermaid
flowchart LR
    BoundaryInput["Caller Invokes Stdlib API Across Domain Boundary"] --> CheckLayer{"Validation Layer?"}
    CheckLayer -- "Pure Solix Guard (E0330 mount:// write, E0332 null JsonValue, E0333 HttpClient URI)" --> ThrowManaged["throw IOException / JsonException / NetworkException"]
    ThrowManaged --> GuestCatch["Interceptable Inside Solix try / catch Handler"]
    CheckLayer -- "Native Rust Callback (E0331 string_prim, E0332 serde_json, E0333 socket, E0334 flate2)" --> NativeErr["set_native_error -> BlockTag::String in out_error"]
    NativeErr --> InvokeTrap["invoke_c_native Raises RuntimeError::NativeFunctionError (R0015)"]
```

> [!WARNING]
> Native failures reported by `solixlib_native` modules (`[E0331]` in `string_prim.rs`, `[E0332]` in `json_bridge.rs`, `[E0333]` in `net_bridge.rs`, and `[E0334]` in `compress_bridge.rs`) populate `out_error` through `set_native_error`, causing `invoke_c_native` to return `RuntimeError::NativeFunctionError` (`R0015`)—an uncatchable VM-level fault that terminates execution unless intercepted by a host embedding runtime.

## References

### Uses / Redirects To

- [Solixlib Specification Hub](../spec/solixlib/README.md): Master specification index cataloguing all twelve `solixlib` domain namespaces, packaging specifications, and error references.
- [Packaging Architecture Specification](../spec/solixlib/packaging/README.md): Authoritative specification group detailing `solix` library layout, optimization presets, `solixlib_native` companion builds, and offline `.slxarc` materialization.
- [Packaging Layout Specification](../spec/solixlib/packaging/layout.md): Detailed layout contract for `libraries/solixlib/manifest.yaml`, compiled `.slxp`/`.slxarc` archives, and `SLXAST01` metadata retention.
- [Native Companion Specification](../spec/solixlib/packaging/native_companion.md): Specification of `solixlib_native`, `solix_register_natives`, and multi-architecture native linking.
- [Bootstrap Specification](../spec/solixlib/packaging/bootstrap.md): Specification detailing build-time `solix.slxarc` embedding, `.bundled_bootstrapped_v<ver>` markers, and `--no-std` opt-out behavior.
- [Stdlib Errors Reference](../spec/solixlib/errors/stdlib_errors.md): Exhaustive diagnostic reference documenting error codes `E0330` through `E0334`, trigger boundaries, and recovery semantics.
- [Target Kinds Specification](../spec/compilation/project_config/target_kinds.md): Normative specification for `kind: library` compiler defaults enforcing `embed_ast: true` (`SLXAST01`) and `strip_dead_code: false`.
- [Optimization Presets Specification](../spec/compilation/project_config/optimization_presets.md): Compiler specification mapping `optimization_level` (`0..=3`) onto `inline_threshold`, `debug_symbols`, `static`, and JIT presets.
- [Native Builders Specification](../spec/compilation/bundling/native_builders.md): Build specification covering `natives` Cargo/Cross Docker cross-compilation, `dynamic_libraries` promotion, and SHA-256 `native_library_checksums`.
- [Bundled Bootstrap Store Specification](../spec/toolchain/store/bundled_bootstrap.md): Specification of `build.rs` `EMBEDDED_BUNDLED_PACKAGES_PACK` asset embedding and first-run `~/.solix/packages` store extraction.
- [`solix new` Command Specification](../spec/toolchain/commands/new.md): CLI scaffolding contract covering automatic `solix` pinning under `&dependencies` versus `--no-std` freestanding targets.
- [FFI ABI Contract](../spec/runtime/ffi/abi_contract.md): Normative contract defining `SolixVmContext`, `SolixCValue` discriminants, `catch_unwind` rules, and `out_error` `NativeFunctionError` (`R0015`) propagation.
- [Native Loader Specification](../spec/runtime/ffi/native_loader.md): Shared library discovery, `solix_register_natives` registration, and SHA-256 checksum validation contract for `solixlib_native`.
- [ARC Memory Architecture](../spec/runtime/memory/arc.md): Memory management specification governing strong and `weak` reference counting, `~ClassName()` destructors, and collection ownership invariants.
- [Cycle Collector Specification](../spec/runtime/memory/cycle_collector.md): Bacon-Rajan `GcColor::Purple` trial-deletion algorithm backing `Vm::set_cycle_threshold` and `Vm::collect_cycles`.
- [Core Domain Specification](../spec/solixlib/core/README.md): Complete API contract for `Primitives`, UTF-8 `String`, `StringBuilder`, `Optional<T>`, `Result<T, E>`, core interfaces, and twenty-four `Exception` subclasses.
- [Collections Domain Specification](../spec/solixlib/collections/README.md): Complete API contract for collection interfaces, `Algorithms`, `List<T>`, `LinkedList<T>`, `Deque<T>`, separate-chaining `HashMap<K, V>`, AVL `TreeMap<K, V>`, sets, and `BitSet`.
- [I/O Domain Specification](../spec/solixlib/io/README.md): Complete API contract for `Console`, `File`, `Directory`, `Path`, `Resource`, stream decorators, and `mount://` versus `res://` container path isolation.
- [JSON Domain Specification](../spec/solixlib/json/README.md): Normative contract for `JsonValue` parsing, serialization, and `[E0332]` `JsonException` semantics bridged to `serde_json`.
- [Compression Domain Specification](../spec/solixlib/compress/README.md): Normative contract for `gzip`, `zlib`, and raw `deflate` codecs wrapping `flate2`.
- [Cryptography Domain Specification](../spec/solixlib/crypto/README.md): Normative contract for hashing digests, Base64 codecs, and hexadecimal utilities backed by `crypto.rs`.
- [Math Domain Specification](../spec/solixlib/math/README.md): Normative contract for pure-Solix and native `Math` routines, Cranelift JIT `Math::sqrt` lowering, and SplitMix64 `Random`.
- [Net Domain Specification](../spec/solixlib/net/README.md): Normative contract for `TcpListener`, `TcpStream`, `UdpSocket`, pure-Solix `HttpClient`, `SOCKET_MAP` cleanup, and `NetworkException`.
- [System Domain Specification](../spec/solixlib/system/README.md): Normative contract for `Environment`, `Process`, `ProcessResult`, `solix.system.Console`, `Vm`, and 56-channel `VmMetrics`.
- [Time Domain Specification](../spec/solixlib/time/README.md): Normative contract for `DateTime`, nanosecond `Duration`, monotonic `Instant`, and `Stopwatch`.
- [Compilation Pipeline Architecture](compilation.md): Companion monograph describing `.slxb` bytecode emission, dependency `SLXAST01` metadata loading, and Cranelift JIT code generation.
- [Runtime Architecture](runtime.md): Companion monograph covering VM dispatch loops, native library loading, ARC heap layouts, and runtime traps (`R0015`).
- [Toolchain Architecture](toolchain.md): Companion monograph covering workspace orchestration, dependency solving, package cache sync, and CLI workflows.

### Used By / Referenced From

- [Architecture Hub](README.md): Top-level architectural map indexing `solixlib` alongside language, compilation, runtime, toolchain, and CI/CD domains.
- [Repository Overview](../../README.md): Root repository overview introducing `solixlib`, the native companion crate, and top-level architecture entrypoints.
- [Docs Portal](../README.md): Central repository documentation landing page connecting developer guides, domain architectures, and normative specs.
- [Hello World Guide](../guide/03_hello_world.md): Introductory tutorial exercising default `solix` scaffolding dependencies and `solix.io.Console::println`.
- [Variables and Types Guide](../guide/04_variables_and_types.md): Language fundamentals guide explaining scalar types grounded in `solix.core` bounds and intrinsics.
- [Memory and ARC Guide](../guide/07_memory_and_arc.md): Developer guide illustrating `weak` references and `~ClassName()` RAII destructors exemplified by `solixlib` collections and handles.
- [Error Handling Guide](../guide/08_error_handling.md): Developer guide covering typed `Exception` hierarchies and `Result<T, E>` patterns provided by `solix.core`.
- [Library Test Runner Specification](../spec/cicd/verification/library_test_runner.md): Automated test harness specification executing the `test` profile (`TestRunner::test`) of [`libraries/solixlib/manifest.yaml`](../../libraries/solixlib/manifest.yaml).
