# Compilation Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/`](../../crates/solix-compilation/src/), [`crates/solix-common/src/`](../../crates/solix-common/src/), [`crates/solix-toolchain/src/`](../../crates/solix-toolchain/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix Compilation Architecture transforms declarative YAML 1.2 project manifests, UTF-8 `.slx` source trees, compiled `.slxb` library modules, and native Rust or C/C++ FFI bridges into deterministic, content-addressed register bytecode containers. A strict safety boundary governs every core compiler crate: [`crates/solix-compilation/src/`](../../crates/solix-compilation/src/) and [`crates/solix-common/src/`](../../crates/solix-common/src/) enforce `#![forbid(unsafe_code)]`, eliminating raw pointer manipulation, unguarded memory aliasing, and undefined behavior across tokenization, resilient parsing, multi-pass semantic binding, optimization, register allocation, linking, and binary serialization. Rather than interleaving CLI argument parsing, process environment lookups, OS exit codes, or ANSI terminal rendering inside semantic passes, compilation isolates itself completely from the [Toolchain Architecture](toolchain.md): callers pass explicit in-memory [`CompilationOptions`](../spec/compilation/inputs/compilation_options.md) inputs into [`CompilationContext`](../../crates/solix-compilation/src/CompilationContext.rs), execute a composable `CompilationPipeline`, and inspect either mutated bytecode/header artifacts or unrendered `CompilationDiagnostic` records.

Execution proceeds across two coordinated tiers designed to deliver sub-second single-file editor latency alongside hermetic release distribution. At the inner compiler tier, `CompilationPipeline` sorts module keys deterministically, resolves package dependencies through memory or filesystem solvers, tokenizes and parses source buffers with `rayon` thread pools and syntax synchronization recovery, executes three core semantic binding passes paired with call normalization, explicit generic monomorphization, and closing static-init/visibility/entrypoint checks, applies escape analysis alongside AST and bytecode optimization passes, emits register bytecode with deterministic ARC cleanup and zero-cost exception tables, and optionally runs `StaticLinker` reachability pruning to emit `.slxb` containers, `.slxasm` disassembly, and `SLXAST01` incremental AST sidecars.

At the outer project orchestration tier, the `solix build` driver resolves self-contained `release`, `debug`, `test`, and custom profiles from `manifest.yaml`, enforces package ownership and transitive visibility rules, runs declarative lifecycle hooks, auto-detects and compiles native Cargo (`solix-ffi`) and CMake (`solix::ffi`) shared libraries natively or inside Docker cross-compilation containers, stages platform binaries alongside `res://` asset directories, records cryptographic FIPS 180-4 SHA-256 digests, and packs portable `.slxp` distribution archives.

Explicit cross-domain contracts keep language design, package ecosystems, and virtual machine execution aligned without circular dependencies. Upstream lexical grammars, closure captures, generic trait bounds, and static `::` versus instance `.` dispatch rules flow cleanly from the [Language Architecture](language.md) into the frontend and semantic binder, while ecosystem packages described in the [Solixlib Architecture](solixlib.md) depend on `TargetKind::Library` encapsulation audits to prevent internal dependencies from leaking into public interfaces. Downstream, every constant pool slot, contiguous register call window, ARC cleanup schedule, exception PC span, topological `@init` initializer, and `<pkg>#<sha256_16>` external symbol emitted by the backend binds directly to the register VM, heap collector, and FFI loader specified in the [Runtime VM Architecture](runtime.md).

```mermaid
flowchart LR
    Inputs["manifest.yaml + .slx Sources + .slxb Dependencies"] --> Context["CompilationContext (Lexicographic u16 source_id)"]
    Context --> Frontend["DependencyResolution -> Parallel Lex/Parse -> 3-Pass Binder + Call Normalizer"]
    Frontend --> Opt["AstInliner + Escape Analysis -> Register Emitter -> BytecodeOptimizer"]
    Opt --> Outputs[".slxb v1.1 + .slxasm + SLXAST01 Metadata"]
    Outputs --> Bundler["solix build (Native Cargo/CMake + Staging + .slxp ZIP)"]
```

> [!IMPORTANT]
> End-to-end soundness across compiler and VM relies on invariant structural limits enforced across crate boundaries: `u16::MAX` local registers and constant slots per unit, contiguous `u8::MAX` (`255`) argument windows at call sites, compact dispatch tables (`CallInterface <= 255` and `TupleInstanceof <= 127`), content-addressed `#<sha256_16>` symbol mangling, and non-reordering ARC/exception barriers. Always verify backend or container changes against both the [Compilation Specifications Index](../spec/compilation/README.md) and the [Runtime Execution ISA Specification](../spec/runtime/execution/isa.md).

---

## Safety Boundary, Input Normalization, and Diagnostics

Before any lexical scan or solver query runs, the compiler isolates mutable host interactions from deterministic semantic transformation through clean crate boundaries and normalized inputs defined under [Compilation Inputs](../spec/compilation/inputs/README.md) and [Compilation Diagnostics](../spec/compilation/diagnostics/README.md).

### Hermetic `#![forbid(unsafe_code)]` Kernel and Toolchain Isolation

Every module across `solix-common` and `solix-compilation` compiles under `#![forbid(unsafe_code)]`, compelling UTF-8 lexers, checked binary container decoders (`ByteReader`), AST arenas, VTable builders, and register allocators to satisfy Rust ownership and bounds safety strictly in safe code. Complementing memory safety, `CompilationPipeline` imposes strict host isolation: compiler phases never read OS arguments, query environment variables directly, mutate working directories, inspect terminal TTY flags, or exit the host process.

Toolchain commands inside [`compile.rs`](../../crates/solix-toolchain/src/commands/compile.rs), [`build.rs`](../../crates/solix-toolchain/src/commands/build.rs), and LSP servers act as the outer host adapter layer. They discover project paths, parse YAML manifests, construct `Arc<dyn ModuleSolver>` and `Arc<dyn PackageCache>` handles, assemble everything into [`CompilationOptions`](../spec/compilation/inputs/compilation_options.md), invoke `CompilationPipeline`, and render resulting diagnostics or telemetry. Sharing a pure in-memory contract guarantees identical semantic outcomes across CLI batch builds, IDE background checks, and automated integration tests.

### Deterministic Source Indexing, Span Relocation, and Extensibility

Initializing [`CompilationContext::new`](../../crates/solix-compilation/src/CompilationContext.rs) eliminates concurrency ordering variance before multi-threaded scanning starts. All source path keys from `options.codes` are sorted lexicographically and assigned sequential `u16` `source_id` integers capped at `65,536` translation units (`E0018`, `TooManySourceFiles`). Indexing tokens, AST declarations, constants, and functions by deterministic `source_id` ensures parallel execution in `LexerPhase` and `ParserPhase` yields identical output digests regardless of worker thread timing.

Compact source offsets connect every intermediate representation cleanly back to exact UTF-8 slices. Defined in [`crates/solix-common/src/span.rs`](../../crates/solix-common/src/span.rs), every `Span` stores `{ id: u16, start: u32, end: u32 }` byte ranges, letting `CompilationContext::get_lexeme` extract identifiers and literal text zero-copy from immutable UTF-8 source buffers without heap allocations per AST node. Whenever external library packages contribute `SLXAST01` subtrees or synthesized headers, [`span_remap.rs`](../../crates/solix-compilation/src/phases/parser/statements/span_remap.rs) calls `remap_program_ast_source_id` to align imported spans with synthetic `external_source_ids`, while lazy `line_offsets_by_source` tables drive `SourceMapEntry` debug mapping from runtime PCs back to 1-based lines and columns ([Source Mapping Specification](../spec/compilation/inputs/source_mapping.md)).

Around AST nodes and symbol tables, `CompilationContext` provides structured instrumentation for incremental drivers and third-party compiler tooling. Directed `dependencies` and reverse `dependents` maps maintain module import graphs; a type-erased `extensions` blackboard (`Any` downcasting) enables custom [`CompilationPhase`](../../crates/solix-compilation/src/phases/phase.rs) stages to exchange custom IRs or metrics without altering built-in structs ([Phase Plugins Specification](../spec/compilation/inputs/phase_plugins.md)); and [`CompilerTelemetry`](../../crates/solix-compilation/src/telemetry.rs) aggregates per-phase durations into `PhaseMetric` records ([Telemetry Specification](../spec/compilation/inputs/telemetry.md)).

```mermaid
flowchart LR
    CLI["Toolchain CLI / LSP / Test Harness"] -->|"Constructs immutable inputs"| Opts["CompilationOptions (+ ModuleSolver / PackageCache)"]
    Opts -->|"Lexicographic key sort -> u16 source_id"| Ctx["CompilationContext + Extensions Blackboard"]
    Ctx -->|"Pipeline executes Phases"| Passes["Built-In & Plugin CompilationPhases"]
    Passes -->|"Result<(), Vec<CompilationDiagnostic>>"| Errs["Typed Diagnostics (E0000..E0405, E9001)"]
    Errs -->|"Lazy Span pairing + UTF-8 source slices"| Miette["LocatedDiagnostic -> miette / LSP Range"]
    Passes -->|"Finalizes bytecode, headers & timing"| Out["BinaryProgram + .slxasm + PhaseMetric"]
```

### Typed Diagnostic Architecture, Error Bands, and Display Hygiene

Error handling enforces uniform `thiserror` and `miette` typing across [`crates/solix-compilation/src/diagnostics/`](../../crates/solix-compilation/src/diagnostics/mod.rs) and [`crates/solix-common/src/diagnostics/`](../../crates/solix-common/src/diagnostics/manifest.rs). User-facing formatting maintains strict zero-`{:?}` display hygiene so internal Rust debug structures never escape into CLI stderr or IDE messages; every diagnostic exposes human-curated field descriptions, source token highlights, and explicit remediation text ([Diagnostic Format Specification](../spec/compilation/diagnostics/diagnostic_format.md)).

Error codes partition cleanly across non-overlapping numeric bands so test harnesses, CI gates, and editor tooling classify failures unambiguously. Band `E0000`–`E0099` captures driver source limits (`E0018`) and UTF-8 lexical faults inside [`lexing.rs`](../../crates/solix-compilation/src/diagnostics/lexing.rs); band `E0100`–`E0199` covers delimiter mismatches and grammar faults inside [`parsing.rs`](../../crates/solix-compilation/src/diagnostics/parsing.rs); band `E0200`–`E0299` captures type mismatches, constraint violations, overload ambiguity, entrypoint validation (`E0243`–`E0244`), and dependency misses (`E0289`–`E0291`) inside [`binding.rs`](../../crates/solix-compilation/src/diagnostics/binding.rs); band `E0300`–`E0399` enforces backend resource ceilings (`E0301`–`E0303`), `.slxb` bounds validation (`E0305`–`E0314` in [`emission.rs`](../../crates/solix-common/src/diagnostics/emission.rs)), monomorphization recursion (`E0318`), static initializer cycles (`E0319`), inheritance cycles (`E0323`), dependency cycles (`E0325`), package ownership (`E0326`), visible conflicts (`E0327`), and library leaks (`E0328`); band `E0401`–`E0405` validates `manifest.yaml` inside [`manifest.rs`](../../crates/solix-common/src/diagnostics/manifest.rs); and `E9001` reports explicit custom phase aborts (`CustomPhaseAborted`). Deferring span binding into `LocatedDiagnostic` wrappers purely at rendering boundaries allows batch compilation, headless unit tests, and LSP daemons to share identical diagnostic semantics.

> [!TIP]
> Consult the specialized catalogs for complete per-code triggers and examples: [Lexer Errors](../spec/compilation/diagnostics/lexer_errors.md), [Parser Errors](../spec/compilation/diagnostics/parser_errors.md), [Binder Errors](../spec/compilation/diagnostics/binder_errors.md), [Emission Errors](../spec/compilation/diagnostics/emission_errors.md), and [Manifest Errors](../spec/compilation/project_config/manifest_errors.md).

---

## Project Configuration, Visibility Boundaries, and Dependency Resolution

Project manifests, profile preset matrices, package visibility boundaries, SemVer solver rules, and integrity caches align declarative workspace intent with reproducible builds under [Project Configuration](../spec/compilation/project_config/README.md) and the [Dependency System](../spec/compilation/dependency_system/README.md).

### Manifest Schema (`manifest.yaml`) and Self-Contained Profiles

Project declarations live in `manifest.yaml` and deserialize via `serde_saphyr` inside [`crates/solix-common/src/project.rs`](../../crates/solix-common/src/project.rs). Full YAML 1.2 anchor (`&`/`*`) and merge key (`<<:`) semantics work alongside optional top-level `vars:` containers and vendor-namespaced `x-*` metadata keys, enabling DRY sharing of compiler flags and dependency specifications without ad-hoc preprocessors. Schema validation rejects unrecognized top-level keys (`E0404`), rejects unsupported profile `inherits:` directives (`E0402`), requires an explicit `profiles.release` block (`E0403`), wraps host I/O read failures (`E0405`), and reports structural or value errors enriched with YAML breadcrumb paths (`E0401`) ([Manifest Schema Specification](../spec/compilation/project_config/manifest_schema.md)).

Each named build profile (`release`, `debug`, `test`, or custom profile) resolves independently into a self-contained `ResolvedProfile` snapshot without runtime inheritance graphs. Implicit profile baselines initialize `release` (`optimization_level: 3`, entrypoint `Main::main`, source directory `["src"]`, platforms `["all"]`), `debug` and custom profiles (`optimization_level: 0`, `Main::main`, `["src"]`, `["host"]`), and `test` (`optimization_level: 0`, `TestRunner::test`, `["src", "tests"]`, `["host"]`). Crucially, defining an explicit `profiles.<name>` entry defaults any omitted `optimization_level` field to `0` (`unwrap_or(0)`) before applying profile overrides, ensuring custom or debug definitions never inherit release optimizations silently ([Profiles Specification](../spec/compilation/project_config/profiles.md)).

### Optimization Preset Derivation and Target Kind Semantics

Once `optimization_level` resolves (clamped via `.min(3)`), `ResolvedProfile::apply_optimization_defaults` computes aligned compilation presets before applying explicit field overrides ([Optimization Presets Specification](../spec/compilation/project_config/optimization_presets.md)). At level `0`, compilation maximizes debuggability and edit latency: disabling AST inlining (`inline_threshold: 0`), emitting `debug_symbols: true`, linking dynamically (`is_static: false`), generating `.slxasm` listings (`emit_disassembly: true`), disabling bytecode optimization passes, setting `jit_mode` to `Off`, and skipping runtime checksum checks (`verify_checksum: false`). Advancing to level `1` enables bytecode optimization passes, sets `inline_threshold: 4`, enables tiered JIT (`Tiered`), and disables `.slxasm` generation while retaining `debug_symbols` and dynamic linkage.

At levels `2` and `3`, builds trade source-level debug symbols for whole-program throughput: stripping `debug_symbols`, enabling whole-application static linking (`is_static: true`), and expanding `inline_threshold` to `8` and `16` respectively. Notably, `verify_checksum` evaluates to `clamped_level >= 2 && !self.is_static`. Because static builds fold reachable dependency items directly into one hashed executable image at link time, `is_static = true` leaves dynamic dependency verification dormant, whereas explicitly overriding `static: false` in a level `2` or `3` release profile keeps external `.slxb` modules dynamic and automatically turns runtime SHA-256 verification on.

Orthogonally, [`TargetKind`](../spec/compilation/project_config/target_kinds.md) enforces distinct invariants between runnable programs and distributable libraries. Selecting `TargetKind::Executable` sets `embed_ast: false` to shrink output size, enables dead-code stripping at levels `2` and `3` (`strip_dead_code: true`), and mandates a valid entrypoint symbol. Conversely, `TargetKind::Library` sets `embed_ast: true` so typed `SLXAST01` interfaces export cleanly, keeps `strip_dead_code: false` to preserve all public declarations for downstream consumers, and clears default entrypoints unless explicitly provided.

### Package Ownership, Transitive Visibility, and Library Leak Audits

Module integrity across multi-package builds relies on namespace ownership and encapsulation contracts documented in [Visibility Rules](../spec/compilation/project_config/visibility_rules.md). First, Pass 1 symbol discovery validates every `.slx` source declaration against the active root `<root_package>`: any local file declaring a `package` neither equal to `<root_package>` nor prefixed with `<root_package>::` triggers `E0326` (`PackageOwnershipMismatch`), while synthetic dependency API files tracked in `external_source_ids` remain exempt.

Second, dependencies default to `DependencyVisibility::Private` unless marked `:public` in `manifest.yaml`. During dependency resolution, `DependencyResolutionPhase` traverses direct and transitive imports and records a flat `VisiblePackageEntry` map (`context.visible_packages`) tracking `is_direct` and `is_public_reexport` (`chain_visible && transitive.visibility.is_public()`). Only packages reachable across unbroken `:public` chains obtain `is_public_reexport = true`. If two visible entries share the same bare package name backed by conflicting `sha256` digests or differing SemVer `major` versions, resolution fails with `E0327` (`VisiblePackageConflict`) to forbid ambiguous cross-package type identity.

Third, `TargetKind::Library` compilation executes an outward encapsulation sweep inside [`binder.rs`](../../crates/solix-compilation/src/phases/binder/binder.rs) ([Visibility Audit Specification](../spec/compilation/pipeline/binder/visibility_audit.md)). Every public declaration—public type aliases, top-level globals/`const`s, public functions, public interfaces, and public classes along with generic parameter bounds, superclasses, implemented interfaces, `public`/`protected` members, and nested public types—is checked recursively against `context.visible_packages`. Any type originating from a non-re-exported package (`is_public_reexport = false`) raises `E0328` (`PrivateDependencyTypeLeak`), compelling maintainers either to keep internal dependency types out of public signatures or promote that dependency edge to `:public`.

```mermaid
flowchart TB
    Root["Root Library (TargetKind::Library)"] -->|"private dep: InternalCache v1"| DepA["InternalCache (is_public_reexport = false)"]
    Root -->|"public dep: CoreMath v2"| DepB["CoreMath (is_public_reexport = true)"]
    DepB -->|"public dep: VectorTypes v1"| DepC["VectorTypes (is_public_reexport = true)"]
    DepB -->|"private dep: SimdScratch v1"| DepD["SimdScratch (is_public_reexport = false)"]
    DepA -.->|"Referenced in public signature -> E0328"| Root
    DepD -.->|"Same bare name w/ diff sha256 or major -> E0327"| Root
```

### Requirement Grammar, Solver Protocol, and Integrity Caching

Dependency selection, digest authentication, and extraction caching unify [`crates/solix-common/src/solver.rs`](../../crates/solix-common/src/solver.rs), [`crates/solix-common/src/hash.rs`](../../crates/solix-common/src/hash.rs), and [`crates/solix-common/src/cache.rs`](../../crates/solix-common/src/cache.rs). `DependencyRequirement::parse` accepts canonical descriptors matching `name[-debug|-release|-test|:profile]@constraint[#profile][#sha256][#profile#sha256][:<public|private>]` paired with three-component SemVer `PackageVersion` triples (`Major.Medium.Minor`). Permitted operators include exact (`=`), floor (`>=`), caret (`^`), tilde (`~`), and wildcard (`*`), while rejected relational syntax (`=<`, `<>`, `<=`, `!=`, `==`, `>`, `<`) yields `InvalidConstraint` errors ([Requirement Syntax Specification](../spec/compilation/dependency_system/requirement_syntax.md)). A candidate satisfies a constraint whenever `cand.major == req.major` and `(cand.medium, cand.minor) >= (req.medium, req.minor)`.

Solver lookup abstracts behind the `ModuleSolver` trait (`resolve_compatible`, `resolve_latest`, `resolve_by_sha256`, `list_packages`). Isolated harnesses bind `InMemoryModuleSolver`, whereas CLI builds construct [`ClientModuleSolver`](../../crates/solix-toolchain/src/solver.rs) to probe `SOLIX_PKG_DIR`, `SOLIX_HOME/packages`, and `~/.solix/packages` for `<name>-<profile>@<version>` and `<name>/<version>` bundles—falling back through `release`, `debug`, and `test` profile folders sequentially when profiles go unspecified ([Module Solver Specification](../spec/compilation/dependency_system/solver.md)).

To preserve tamper resistance without OpenSSL or C links, [`hash.rs`](../../crates/solix-common/src/hash.rs) implements FIPS 180-4 SHA-256 purely in safe Rust. `BinaryProgram::from_bytes` computes a single-pass `content_sha256` digest across raw `.slxb` bytes so dependency loaders halt forged modules with `E0291` unless explicitly bypassed via `verify_checksums = false` or `--no-verify` ([Checksum Verification Specification](../spec/compilation/dependency_system/checksum_verification.md)). Repeated ZIP extraction overhead is avoided through the `PackageCache` trait (`NoopPackageCache`, `InMemoryPackageCache`, and `FilesystemPackageCache`), storing unpacked artifacts under `~/.solix/cache/packages/<name>-<version>-<path_hash16>/` paired with JSON `meta.json` descriptors and binary `.slxp_meta_<prefix>.bin` sidecars checking source size, nanosecond `mtime`, and `native_library_checksums` before re-using or atomically renaming `bin/<pkg>.slxb` ([Package Cache Specification](../spec/toolchain/store/package_cache.md)).

```mermaid
flowchart LR
    Req["DependencyRequirement::parse"] --> Solver["ModuleSolver (InMemory / ClientModuleSolver)"]
    Solver -->|"Finds archive (.slxb / .slxp)"| Cache{"FilesystemPackageCache Hit? (size + mtime_ns + meta.json)"}
    Cache -->|"Fresh Hit"| Sidecar["Check .slxp_meta_<prefix>.bin + content_sha256"]
    Cache -->|"Cache Miss / Changed"| Hash["FIPS 180-4 SHA-256 + Atomic Temp Rename -> bin/<pkg>.slxb"]
    Hash --> Sidecar
    Sidecar -->|"Mismatch & verify_checksums"| Fail["E0291 Digest Error"]
    Sidecar -->|"Valid or --no-verify"| Loaded["Resolved Dependency Program"]
```

---

## CompilationPipeline and Frontend Semantic Analysis

Source-to-bytecode execution runs inside [`CompilationPipeline`](../../crates/solix-compilation/src/pipeline.rs) governed by phase interfaces defined in [Compilation Pipeline](../spec/compilation/pipeline/README.md).

### Composable Pipeline Constructors and Dependency Loading

`CompilationPipeline` orchestrates compilation as an ordered pipeline of [`CompilationPhase`](../../crates/solix-compilation/src/phases/phase.rs) stages over shared `CompilationContext` state. Standard constructors in [`standard.rs`](../../crates/solix-compilation/src/phases/standard.rs) configure pipeline depth per build intent: `standard()` and `for_profile(Release)` link all seven core stages (`DependencyResolutionPhase`, `LexerPhase`, `ParserPhase`, `BinderPhase`, `AstInlinerPhase`, `EmitterPhase`, and `BytecodeOptimizerPhase`); `for_profile(Debug)` and `for_profile(Test)` elide `AstInlinerPhase` and `BytecodeOptimizerPhase` for minimal latency and exact source stepping; `check()` stops after `BinderPhase`; `lsp()` executes `LexerPhase`, `ParserPhase`, and `BinderPhase` with error recovery; and `syntax_only()` or `lex_only()` validate early frontend syntax cleanly. Custom tools insert or replace plugins dynamically; returning `PhaseDecision::Halt` cleanly aborts downstream passes and records `E9001` (`CustomPhaseAborted`) if errors accumulated without continuation.

```mermaid
flowchart LR
    Dep["DependencyResolutionPhase (SLXAST01 / manifest_to_source)"] --> Lex["LexerPhase (rayon >= 4)"]
    Lex --> Parse["ParserPhase (Pratt + Resilient Recovery)"]
    Parse --> Bind["BinderPhase (Passes 1–3 + Call Normalizer)"]
    Bind --> Inline["AstInlinerPhase (opt + Release)"]
    Inline --> Emit["EmitterPhase (Register Codegen + StaticLinker)"]
    Emit --> BcOpt["BytecodeOptimizerPhase (Peepholes + LICM)"]
```

Execution starts in [`dependency.rs`](../../crates/solix-compilation/src/phases/dependency.rs), reconciling preloaded binaries and solved packages while flagging missing dependencies (`E0289`), version conflicts (`E0290`), digest mismatches (`E0291`), and dependency cycles (`E0325`) ([Dependency Resolution Phase](../spec/compilation/pipeline/dependency_resolution.md)). Rather than emitting and re-parsing synthetic header text on every run, `.slxb` libraries embedding `SLXAST01` indexed binary AST sections (`exported_ast_bytes`) use fast selective partial deserialization whenever files exceed `16` declarations, pruning unreferenced subgraphs before span remapping and falling back to [`export_api::manifest_to_source`](../../crates/solix-compilation/src/phases/export_api.rs) only when embedded AST data is absent. Single-file `solix compile` workflows encountering top-level `extern import` directives dynamically invoke `resolve_extern_import` on `ParserPhase` to pull external libraries cleanly without manifests.

### Parallel Lexing, Resilient Pratt Parsing, and AST Traversal

Lexical scanning and syntax parsing balance multi-core scaling with resilient error reporting. Inside [`lexer.rs`](../../crates/solix-compilation/src/phases/lexing/lexer.rs), `LexerPhase` processes single-file edits inline and enables `rayon` parallelism once four or more pending files await scanning, merging `Token` streams strictly by `source_index` while capturing comments and string literal spans ([Lexer Specification](../spec/compilation/pipeline/lexer.md), [Spans and Tokens](../spec/compilation/inputs/spans_and_tokens.md)).

Inside [`parser.rs`](../../crates/solix-compilation/src/phases/parser/parser.rs), `ParserPhase` mirrors the `>= 4` `rayon` parallel threshold and combines recursive-descent declaration grammar with Pratt precedence-climbing expression parsing bounded at nesting depth `32` (`MAXIMUM_EXPRESSION_DEPTH = 32`). Nested generic types such as `Map<String, List<Int32>>` split right-shift `>>` tokens inside parser state via a `pending_greater_thans` counter without complicating lexer rules. On syntax errors, `synchronize`, `synchronize_after`, and `synchronize_in_block` recover to valid declaration or statement anchors inside `parse_source_resilient` and `parse_context_resilient`, exposing navigable partial ASTs to diagnostics and read-only `AstVisitor` consumers ([Parser Specification](../spec/compilation/pipeline/parser.md), [AST Visitor Specification](../spec/compilation/pipeline/ast_visitor.md)).

> [!TIP]
> Because `CompilationPipeline::lsp()` feeds resilient partial ASTs straight into `BinderPhase`, completions, hover signatures, and diagnostics remain responsive even while files are syntactically incomplete; see the [LSP Workspace Specification](../spec/toolchain/services/lsp/workspace.md) and [LSP Diagnostics Specification](../spec/toolchain/services/lsp/diagnostics.md).

### Multi-Pass Semantic Binder, Call Normalization, and Monomorphization

Semantic validation inside [`crates/solix-compilation/src/phases/binder/binder.rs`](../../crates/solix-compilation/src/phases/binder/binder.rs) sequences Passes 1–3 alongside call normalization and closing static-initializer, library-visibility, and entrypoint audits so optimizers and emitters operate strictly over disambiguated, type-checked trees:

```mermaid
flowchart TB
    P1["Pass 1: Symbol Discovery + Package Ownership E0326"] --> P2["Pass 2: Type Hierarchy + Cycles E0204/E0323 + ClassLayout"]
    P2 --> CN["call_normalizer: Defaults, Variadics, Overloads & Operators"]
    CN --> P3["Pass 3: TypeCheckingVisitor + Generic Monomorphization (depth <= 64)"]
    P3 --> SI["Static Initializer Cycle Detection E0319"]
    SI --> Audit["Library Leak Audit E0328 + Executable Entrypoint Validation E0243/E0244"]
```

Pass 1 ([`pass1_symbol_discovery.rs`](../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs)) indexes global packages, classes, interfaces, aliases, globals, and functions while enforcing `<root_package>::` root package ownership (`E0326`, [Symbol Discovery](../spec/compilation/pipeline/binder/symbol_discovery.md)). Pass 2 ([`pass2_type_hierarchy.rs`](../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs)) builds subtype graphs, halts on inheritance cycles (`E0204`, `E0323`, [Type Hierarchy](../spec/compilation/pipeline/binder/type_hierarchy.md)), and builds deterministic `ClassLayout` structures inside [`layout.rs`](../../crates/solix-compilation/src/phases/binder/layout.rs)—fixing field byte offsets, VTable dispatch indices, sorted ITable maps, ARC reference field offsets, and weak field offsets ([Class Layout](../spec/compilation/pipeline/binder/layout.md)).

Between type construction and expression checking, [`call_normalizer.rs`](../../crates/solix-compilation/src/phases/binder/call_normalizer.rs) rewrites syntactic call variations into canonical form: filling omitted default argument values, wrapping variadic argument tails into `Expression::TupleCreation` bundles, selecting disambiguated overloaded implementations, and lowering overloaded operators to explicit method calls ([Call Normalization](../spec/compilation/pipeline/binder/call_normalization.md)). Pass 3 then drives `TypeCheckingVisitor` across every block and expression to record `node_types` and `resolved_symbols`, strictly differentiating static `::` dispatch from instance `.` invocations ([Type Checking](../spec/compilation/pipeline/binder/type_checking.md), [Type Resolver](../spec/compilation/pipeline/binder/type_resolver.md)), while [`monomorphizer.rs`](../../crates/solix-compilation/src/phases/binder/monomorphizer.rs) executes `GenericBlueprintRegistry::monomorphize_class` and generic method instantiation bounded at recursion depth `64` (`E0318`) after verifying trait/interface bounds (`E0297`) ([Compiler Monomorphizer](../spec/compilation/pipeline/optimizer/monomorphizer.md), [Generics Guide](../guide/10_generics.md)). Closing checks reject cyclic static field initializers (`E0319`), verify `TargetKind::Library` encapsulation (`E0328`), and enforce executable entrypoint signatures (`E0243`, `E0244`).

```solix
package application::counters;

public class StepCounter {
    private int32 total = 0;

    public static int32 default_step() {
        return 1;
    }

    public int32 advance(int32 delta) {
        this.total = this.total + delta;
        return this.total;
    }
}

public class Main {
    public static int32 main() {
        StepCounter counter = new StepCounter();
        int32 initial_delta = StepCounter::default_step();
        return counter.advance(initial_delta);
    }
}
```

As illustrated in the module above, package ownership (`application::counters` beneath root `application`), static method access (`StepCounter::default_step()`), and instance dispatch (`counter.advance(...)`) are statically disambiguated during Pass 1 through Pass 3 before any optimization or register lowering inspects the syntax tree.

---

## Pre-Emission and Post-Emission Optimization Passes

Compiler optimizations operate across both typed AST structures ahead of register lowering and linear register bytecode streams afterward under [Optimizer Specifications](../spec/compilation/pipeline/optimizer/README.md).

### AST Inlining, Monomorphization Pruning, and Escape Analysis

High-level optimizations execute between `BinderPhase` and `EmitterPhase` whenever optimization settings configure AST inlining (`inline_threshold > 0`). Inside [`ast_inliner.rs`](../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), `AstInlinerPhase` expands eligible small functions and constructors up to `MAX_INLINE_DEPTH = 4` bounded by the profile's `inline_threshold` preset (`4`, `8`, or `16`), renaming parameters hygienically to prevent shadowing and normalizing early `return` paths into single-assignment temporaries ([AST Inliner Specification](../spec/compilation/pipeline/optimizer/ast_inliner.md)). Surrounding monomorphization cleanup, [`ast_dce.rs`](../../crates/solix-compilation/src/phases/emitter/ast_dce.rs) executes `enforce_and_prune_ast` on pruned executable trees to eliminate unused classes, unreferenced helpers, and dead generic instances prior to bytecode generation ([Dead Code Elimination](../spec/compilation/pipeline/optimizer/dead_code_elimination.md)).

To eliminate avoidable heap allocations and reference-counting traffic prior to emission, [`escape_analysis.rs`](../../crates/solix-compilation/src/phases/optimizer/escape_analysis.rs) executes fixed-point intra-procedural dataflow analysis over object instantiations, array literals, closures, and assignments. Every allocation classifies onto a three-state lattice: `NoEscape` (strictly frame-local), `ArgEscape` (passed solely into non-storing parameters), or `GlobalEscape` (returned, thrown, written to heap fields/arrays, captured by escaping closures, or passed to escaping calls). For unaliased `NoEscape` allocations, `apply_scalar_replacement` unpacks object fields directly into disjoint scalar registers—eliminating heap headers, allocations, and destructors completely—while `apply_arc_elision` deletes provably redundant `IncRef`/`DecRef` operations along non-escaping register scopes ([Escape Analysis Specification](../spec/compilation/pipeline/optimizer/escape_analysis.md), [Reference Counting (ARC)](../spec/runtime/memory/arc.md)).

### Parallel Bytecode Optimization and VM Fast-Path Alignment

Once bytecode emission concludes, [`bytecode_optimizer.rs`](../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) optimizes generated VM functions in parallel across `rayon` threads whenever a unit defines `16` or more functions. Each function iterates up to three fixpoint rounds of small leaf-constructor and arithmetic bytecode inlining before executing scalar control-flow passes: primitive field specialization runs before loop rotation (`specialize_primitive_field_accesses`); loop rotation converts pretest `while` checks into bottom-tested loops with guarded preheaders ([Loop Optimization Specification](../spec/compilation/pipeline/optimizer/loop_optimization.md)); sparse constant propagation and unreachable-code elimination (UCE) fold literal arithmetic and strip unreachable blocks; `1`-argument call window copy propagation eliminates redundant `Mov` setup; loop-invariant code motion (LICM) hoists constant, `ArrayLength`, and `GetStatic*` computations outside loop headers while fusing `Add + Band` chains into combined `AddBandI32` instructions; and block-local common subexpression elimination (CSE) deduplicates repeated pure field and array reads.

Late peephole passes target exact fast paths inside the VM dispatcher and Cranelift JIT engine. Leaf-class virtual/override methods (`descendants.is_empty()`) devirtualize to `CallDirect` or `CallVirtualDirect` (for nullable receivers), unconsumed `PackClosure` allocations vanish cleanly, single-predecessor diamond closures specialize away closure indirections, eligible tail-position calls lower into tail calls, adjacent `SetField` or `SetArray` stores paired with immediate temporary `DecRef` collapse into zero-increment `FLAG_MOVE` moves, typed scalar field operations specialize into direct `GetFieldI32`/`GetFieldF64`/`SetFieldI32`/`SetFieldF64` instructions, and constant signed integer divisors lower into `ModI32Imm` instructions matched directly against `MOD_MAGIC_TABLE` reciprocal constants in runtime dispatch ([Bytecode Optimizer Specification](../spec/compilation/pipeline/optimizer/bytecode_optimizer.md), [VM Quickening Specification](../spec/runtime/execution/quickening.md)).

---

## Bytecode Emission, Symbol Mangling, and Static Linking

Register codegen lowers normalized ASTs into bounded VM register windows, ARC cleanup sequences, zero-cost exception unwind ranges, and relocated binary images inside [`crates/solix-compilation/src/phases/emitter/`](../../crates/solix-compilation/src/phases/emitter/mod.rs), following the [Emitter Specifications](../spec/compilation/pipeline/emitter/README.md).

### Register Allocation, Constant Pool, and Class Object Models

Register emission targets 64-bit register windows governed by the [VM Value Model Specification](../spec/runtime/execution/value_model.md). Inside [`register_allocator.rs`](../../crates/solix-compilation/src/phases/emitter/register_allocator.rs), lexical frames track live locals and immediately recycle freed register numbers at scope exit through `RegClass`-partitioned (`Int`, `Float`, `Ref`, `Boxed`) sorted `BTreeSet<u16>` pools (preventing primitive/reference slot aliasing across scopes and rolling back LIFO call windows), failing cleanly with `E0302` (`RegisterLimitExceeded`) if a function exceeds `u16::MAX` addressable slots. Every invocation allocates a strictly contiguous outgoing argument slice capped at `u8::MAX` (`255` arguments, failing with `E0303` on excess) so VM `CallFrame` pointers slide seamlessly without copying arguments ([Register Allocator](../spec/compilation/pipeline/emitter/register_allocator.md)).

Beside registers, [`constant_pool.rs`](../../crates/solix-compilation/src/phases/emitter/constant_pool.rs) pools `Int64`, UTF-8 `String`, and raw IEEE-754 `Float64` bit patterns—distinguishing `-0.0` from `+0.0` and preserving distinct `NaN` payloads cleanly within the `u16::MAX` pool limit (`E0301`) ([Constant Pool](../spec/compilation/pipeline/emitter/constant_pool.md)). Object descriptors compiled by [`object_model.rs`](../../crates/solix-compilation/src/phases/emitter/object_model.rs) translate each `ClassLayout` into a `CompiledClass` packing dense VTable vectors, sorted ITable dispatch pairs, `reference_field_offsets`, `weak_field_offsets`, and optional `destructor_id` hooks ([Object Model](../spec/compilation/pipeline/emitter/object_model.md)).

```mermaid
flowchart LR
    AST["Normalized Typed AST + ClassLayout"] --> Reg["RegisterAllocator (u16 ceiling, 255 arg window)"]
    AST --> Pool["ConstantPoolBuilder (Int64 / raw Float64 bits / UTF-8)"]
    AST --> Clos["closures.rs (@lambda_id + PackClosure / UnpackCaptures)"]
    AST --> CFG["control_flow.rs + ARC Cleanup + ExceptionHandlerEntry"]
    Reg & Pool & Clos & CFG --> Mangler["ExternalSymbolMangler (<pkg>#<sha256_16>::Symbol)"]
    Mangler -->|"LinkMode::Static"| Linker["StaticLinker + compact_program_vtables"]
    Mangler -->|"LinkMode::Dynamic"| Dyn["CallExtern / AllocObjectExtern"]
    Linker & Dyn --> Slxb["BinaryProgram (.slxb v1.1 + ExportManifest + SLXAST01)"]
```

### Closures, Structured Control Flow, ARC Scheduling, and Exceptions

Complex expressions, lexical environments, automatic reference counting, and module initialization lower systematically without runtime reflection. In [`closures.rs`](../../crates/solix-compilation/src/phases/emitter/closures.rs), `find_free_variables` isolates lexically captured bindings into synthetic `@lambda_<id>` functions built around `PackClosure` capture packing and `UnpackCaptures` callee prologues, inserting defensive `IncRef` retains whenever reassigned reference bindings share mutable slots ([Closures Specification](../spec/compilation/pipeline/emitter/closures.md)). Inside [`control_flow.rs`](../../crates/solix-compilation/src/phases/emitter/control_flow.rs), `LoopContext` tracks labeled `break`/`continue` backpatching and duplicates `finally` blocks cleanly across normal fallthrough, early return, loop jump, and throw paths ([Control Flow Specification](../spec/compilation/pipeline/emitter/control_flow.md)).

Exception protection emits zero hot-path instructions via [`exceptions.rs`](../../crates/solix-compilation/src/phases/emitter/exceptions.rs), recording `ExceptionHandlerEntry` descriptors tying bytecode intervals (`try_start_pc..try_end_pc`) to `try_ref_regs` active reference masks unwound automatically on exception dispatch ([Exception Tables](../spec/compilation/pipeline/emitter/exception_tables.md), [Stack Unwinding](../spec/runtime/memory/unwinding.md)). Live heap references track inside `reference_registers`, emitting `emit_block_exit_arc_cleanup` on lexical scope closes and `emit_return_arc_cleanup` (safely retaining returned object handles prior to frame teardown) across returns ([ARC Insertion](../spec/compilation/pipeline/emitter/arc_insertion.md)). Top-level globals and class statics allocate slots inside [`static_layout.rs`](../../crates/solix-compilation/src/phases/emitter/static_layout.rs) initialized before program startup by a topologically sorted `<pkg>::@init` function at ID `0` ([Static Layout](../spec/compilation/pipeline/emitter/static_layout.md), [Static Initialization](../spec/runtime/loader/static_initialization.md)).

### Content-Addressed Mangling, `StaticLinker`, and API Export

Cross-module linkage bridges standalone `.slxb` libraries and self-contained executables inside [`external_mangler.rs`](../../crates/solix-compilation/src/phases/emitter/external_mangler.rs) and [`reachability.rs`](../../crates/solix-compilation/src/phases/emitter/reachability.rs). `ExternalSymbolMangler` qualifies external functions, types, and static variables as `<pkg>#<sha256_16>::<Symbol>`, embedding the target library's 16-hex-character SHA-256 prefix directly inside symbol names so compatible versions in diamond graphs remain strictly conflict-free ([External Symbol Mangler](../spec/compilation/pipeline/emitter/external_mangler.md)).

Under `LinkMode::Dynamic`, emission records symbolic `CallExtern` and `AllocObjectExtern` opcodes resolved at runtime load; under `LinkMode::Static`, `StaticLinker` seeds reachability from the binary entrypoint and `@init`, imports reachable dependency functions, classes, VTables, and static slots directly into the target binary, rewrites `CallExtern`/`AllocObjectExtern` into local `CallDirect`/`AllocObject` indices, prunes dead dependency symbols, and runs `compact_program_vtables` to pack VTables within bytecode limits (`CallInterface` 8-bit slot count `<= 255` and `TupleInstanceof` 7-bit element count `<= 127`) ([Static Linker Specification](../spec/compilation/pipeline/emitter/static_linker.md), [Bytecode Emitter Specification](../spec/compilation/pipeline/emitter/bytecode_emitter.md)). For `TargetKind::Library`, [`export_api.rs`](../../crates/solix-compilation/src/phases/export_api.rs) writes `ExportManifest` tables, `api_header` declarations, and indexed `SLXAST01` metadata (`FLAG_HAS_EXPORT_AST`) ([API Export Specification](../spec/compilation/pipeline/emitter/api_export.md), [SLXAST Metadata Specification](../spec/compilation/outputs/slxast_metadata.md)).

```mermaid
flowchart TB
    EmitCall["Unlinked External Site (CallExtern / AllocObjectExtern + <pkg>#<sha256_16>::Sym)"] --> Mode{"Resolved LinkMode"}
    Mode -->|"Dynamic (Level 0 / 1 / static: false)"| KeepExt["Retain CallExtern / AllocObjectExtern + ExportManifest deps"]
    Mode -->|"Static (Level 2 / 3)"| Seed["StaticLinker: Seed Entrypoint + @init Reachability Worklist"]
    Seed --> Import["Import Reachable Functions, Classes & Static Slots"]
    Import --> Rewrite["Rewrite -> CallDirect / AllocObject + Prune Dead Symbols"]
    Rewrite --> Compact["compact_program_vtables (CallInterface <= 255, TupleInstanceof <= 127)"]
```

---

## Project Bundling, Native FFI Bridges, and Binary Formats

Project-wide compilation, native FFI bridge building, cross-compilation containers, and binary artifact packaging run through [Project Bundling](../spec/compilation/bundling/README.md) and [Compiler Outputs](../spec/compilation/outputs/README.md).

### Phase 0–6 Build Pipeline, Hooks, and Docker Cross-Compilation

Multi-module project building is orchestrated by [`crates/solix-toolchain/src/commands/build.rs`](../../crates/solix-toolchain/src/commands/build.rs) and mirrored by [`crates/solix-toolchain/assets/scripts/solix_build.py`](../../crates/solix-toolchain/assets/scripts/solix_build.py) across Phases 0 through 6 ([Project Builder Specification](../spec/compilation/bundling/project_builder.md)). Phase 0 inspects declared `platforms` targets (`linux-x86_64`, `linux-aarch64`, `macos-x86_64`, `macos-aarch64`, `windows-x86_64`, or `all`) and executes Docker daemon pre-flight probes whenever non-host architectures are targeted—dispatching Rust `Cargo.toml` builds through `cross`, Linux/Windows C/C++ builds through `dockcross`, and Darwin cross builds through canonical `APPLE_DARWIN_CROSS_IMAGE` OSXCross containers ([Cross-Compilation Specification](../spec/compilation/bundling/cross_compilation.md)). Phase 1 fires declarative `pre_compile` shell commands with `SOLIX_PROJECT_ROOT`, `SOLIX_PROFILE`, `SOLIX_BIN`, `SOLIX_STAGE_DIR`, and `SOLIX_CACHE_DIR` exported before native discovery begins.

```mermaid
flowchart TB
    P0["Phase 0: Platform Matrix + Docker Pre-Flight (cross / dockcross / osxcross)"] --> P1["Phase 1: pre_compile Hooks (SOLIX_* Env)"]
    P1 --> P2["Phase 2: Auto-Detect natives/<name> (Cargo solix-ffi / CMake solix::ffi)"]
    P2 --> P3["Phase 3: Compile .slx -> binaries.slxb + .slxasm + Stage bin/ & resources/"]
    P3 --> P4["Phase 4: Compute native_library_checksums + Slim manifest.yaml"]
    P4 --> P5["Phase 5: Pack .slxp ZIP (Zip-Slip Guard, Stored vs Deflated)"]
    P5 --> P6["Phase 6: post_compile Hooks (SOLIX_OUTPUT_SLXARC) + Optional --install"]
```

### Native Builders, Resource Staging, and Manifest Slimming

Phase 2 automates C-ABI native extension discovery without custom build scripts by scanning `natives/<name>/` directories. Any subdirectory containing `Cargo.toml` (built against `solix-ffi`) or `CMakeLists.txt` (linked against `solix::ffi`) builds automatically with `SOLIX_NATIVE_BUILD` and target cross toolchain flags exported, placing resulting `.so`, `.dylib`, or `.dll` libraries cleanly into `bin/<triple>/` ([Native Builders Specification](../spec/compilation/bundling/native_builders.md), [Rust Native Guide](../guide/11_native_rust.md), [C/C++ Native Guide](../guide/12_native_c.md)).

Phase 3 compiles all profile `.slx` source roots through `CompilationPipeline` into `binaries.slxb` (plus `.slxasm` when `emit_disassembly` is active) while staging `resources/` (`res://` assets) and transitive dependency dynamic libraries into the staging root ([Resource Staging Specification](../spec/compilation/bundling/resource_staging.md)). Phase 4 then calculates FIPS 180-4 SHA-256 digests across every staged native library into `native_library_checksums`, stamps `supported_platforms`, and writes a pruned distribution `manifest.yaml` stripped of source-only build hooks ([CLI Overview Guide](../guide/02_cli_overview.md)).

### `.slxb` v1.1 Containers, `.slxp` Distribution Archives, and `.slxasm` Disassembly

Final artifacts serialize into three cleanly bounded formats documented under [Compiler Outputs](../spec/compilation/outputs/README.md). Binary modules produced by [`crates/solix-common/src/bytecode/binary.rs`](../../crates/solix-common/src/bytecode/binary.rs) encode seven sequential `.slxb` v1.1 sections guarded during decode by checked bounds inside `ByteReader` (`E0305`–`E0314`, [SLXB Format Specification](../spec/compilation/outputs/slxb_format.md), [SLXB Symbols Specification](../spec/compilation/outputs/slxb_symbols.md)):

```text
.slxb v1.1 Container Sections:
  Section 1 (Header)         : Magic b"SLXB" | Version 1.1 | Flags (FLAG_KIND_LIBRARY = 1<<0, FLAG_HAS_EXPORT_AST = 1<<1)
                               entry_point_id | entry_point_symbol | static_space_size
  Section 2 (Static Symbols) : Static slot name -> slot index map
  Section 3 (Constant Pool)  : Int64, raw IEEE-754 Float64 bits, UTF-8 String constants (u16 ceiling)
  Section 4 (Classes)        : CompiledClass tables (VTable, sorted ITable, ref/weak offsets, destructor_id)
  Section 5 (Functions)      : jit_mode tags, register counts, instructions, SourceMapEntry, ExceptionHandlerEntry
  Section 6 (Metadata)       : Package name, version, dependencies, ExportManifest
  Section 7 (Exported AST)   : Optional indexed SLXAST01 payload (present when FLAG_HAS_EXPORT_AST is set)
```

Human inspection tooling inside [`disassembler.rs`](../../crates/solix-compilation/src/phases/emitter/disassembler.rs) renders `.slxasm` listings expanding header flags, `$cN` constant tables, class layouts and ITables, `.handlers` exception ranges, register assignments, and instruction mnemonics ([SLXASM Disassembly Specification](../spec/compilation/outputs/slxasm_disassembly.md)). Closing Phases 5 and 6 bundle staged bytecode, slim manifests, `bin/<triple>/` native artifacts, and `resources/` into a `.slxp` ZIP archive—selecting uncompressed `Stored` archives for `debug`/`test` iteration versus `Deflated` compression for compact `release` distribution while enforcing `validate_archive_relative_path` Zip-Slip sanitation on every member ([SLXP Container Specification](../spec/compilation/bundling/slxp_container.md))—before triggering `post_compile` hooks (`SOLIX_OUTPUT_SLXARC`) and optional `--install` deployment into the local [Package Store](../spec/toolchain/store/package_store.md).

> [!NOTE]
> Integrity guarantees continue cleanly into the VM loader: prior to executing bytecode or invoking `dlopen`, `solix-runtime` authenticates `.slxb` digests, verifies `native_library_checksums` against extracted binaries, runs topological `<pkg>::@init` initialization, and enforces the [FFI ABI Contract](../spec/runtime/ffi/abi_contract.md) specified across [Binary Loader](../spec/runtime/loader/binary_loader.md), [Dependency Verification](../spec/runtime/loader/dependency_verification.md), and [Native Loader](../spec/runtime/ffi/native_loader.md).

---

## References

### Uses / Redirects To
- [Compilation Specifications Index](../spec/compilation/README.md) — Master specification index organizing all compilation rules across configuration, dependencies, inputs, pipeline passes, bundling, outputs, and diagnostics.
- [Project Configuration Specs](../spec/compilation/project_config/README.md) — Normative contracts for `manifest.yaml` parsing, self-contained profiles, `TargetKind` settings, optimization preset derivation, and transitive visibility auditing.
- [Dependency System Specs](../spec/compilation/dependency_system/README.md) — Normative specification for SemVer constraint grammar, `InMemoryModuleSolver`/`ClientModuleSolver` protocol, FIPS 180-4 SHA-256 verification, and package caching.
- [Compilation Inputs Specs](../spec/compilation/inputs/README.md) — Formal contracts covering `CompilationOptions`, deterministic `source_id` normalization, `Span` coordinates, `SourceMapEntry` debug maps, `CompilationPhase` plugins, and telemetry.
- [Compilation Pipeline Specs](../spec/compilation/pipeline/README.md) — Detailed pass contracts covering dependency loading, parallel lexing, resilient Pratt parsing, six-pass semantic binding, optimization passes, register emission, ARC scheduling, and `StaticLinker`.
- [Bundling & Outputs Specs](../spec/compilation/bundling/README.md) — Complete build and format specifications for `solix build`, Cargo/CMake native auto-detection, Docker cross-compilation, `.slxb` v1.1 sections, `.slxp` containers, `.slxasm` disassembly, and `SLXAST01` metadata.
- [Compiler Diagnostics Specs](../spec/compilation/diagnostics/README.md) — Comprehensive error catalog specifying `CompilationDiagnostic`, `LocatedDiagnostic`, `miette` integration, and every diagnostic code across `E0000`–`E0405` and `E9001`.
- [Language Architecture](language.md) — Upstream specification defining lexical grammar, `.slx` syntax, generics, closures, and type rules enforced by the compiler frontend and binder.
- [Runtime VM Architecture](runtime.md) — Downstream specification defining the register ISA, value layout, ARC reference-counting heap, zero-cost exception unwinding, static initialization, and native FFI bridge targeted by code generation.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub linking every core subsystem monograph in the Solix repository.
- [Toolchain Architecture](toolchain.md) — Explains how `solix compile`, `solix build`, `solix check`, and `solix-lsp` construct `CompilationOptions`, run `CompilationPipeline`, and drive `ClientModuleSolver` and `FilesystemPackageCache`.
- [Solixlib Architecture](solixlib.md) — Details how standard library packages compile under `TargetKind::Library` rules, satisfy `E0328` encapsulation audits, and bundle `SLXAST01` headers for downstream applications.
- [Benchmarks Architecture Overview](../spec/cicd/benchmarks/README.md) — Ties compiler phase timings, parallel lexing/parsing scalability, and `.slxb` emission throughput benchmarks to pipeline instrumentation.
- [CLI Overview Guide](../guide/02_cli_overview.md) — Practical developer tutorial demonstrating `solix check`, `solix compile`, and `solix build` workflows backed by this compilation pipeline.
