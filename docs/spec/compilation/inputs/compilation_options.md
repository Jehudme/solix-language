# Compilation Options (`CompilationOptions`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/CompilationContext.rs`](../../../../crates/solix-compilation/src/CompilationContext.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`CompilationOptions` is the root configuration struct passed into `CompilationContext::new` to parameterize a Solix compilation unit. It encapsulates the source file map, package identity metadata, build profile, linking mode, target kind, JIT policy, cryptographic verification gates, and optional pipeline customizations in a single owned value.

Mechanically, callers construct `CompilationOptions::new()` (or `Default::default()`) and chain fluent builder methods such as `with_profile`, `with_source`, `with_link_mode`, and `with_phase` before handing ownership to `CompilationContext::new`. Applying `with_profile` derives coordinated defaults for AST inlining, bytecode peephole optimization, debug symbol emission, and function-level JIT policy, while preserving explicit overrides applied afterward. When `CompilationContext::execute` runs, it takes `options.pipeline` (falling back to `CompilationPipeline::standard()` when `None`) and restores it once execution finishes, as detailed in [Pipeline Index](../pipeline/README.md).

> [!NOTE]
> `CompilationOptions` and `CompilationContext` are compiled under `#![forbid(unsafe_code)]` with deterministic value semantics. Source keys supplied in `codes` are sorted lexicographically during [Source File Mapping & Diagnostics Origin](source_mapping.md) initialization so repeated builds produce identical `source_id` assignments across host operating systems.

Solix enforces distinct defaults between raw library-oriented compiler options and CLI/LSP drivers to prevent accidental side effects. In `CompilationOptions::new()`, `target_kind` defaults to `solix_common::TargetKind::Library` and `implicit_link_dependency_binaries` defaults to `true` for CLI package linking, whereas language server callers disable implicit linking so cached manifest dependencies still require explicit `import` declarations.

## Build Profile and Linking Policies

Two core enumerations in `crates/solix-compilation/src/CompilationContext.rs` govern how a compilation unit is optimized and linked: `BuildProfile` and `LinkMode`. Both implement `std::str::FromStr` with case-insensitive ASCII matching, rejecting unrecognized strings with descriptive parse errors.

`BuildProfile` defines three variants, `Debug`, `Release` (the `#[default]` variant), and `Test`, and implements `Display` as `"debug"`, `"release"`, and `"test"`. Calling `with_profile(BuildProfile::Debug)` or `with_profile(BuildProfile::Test)` configures fast, unoptimized compilation by setting `inline_threshold` to `0`, `bytecode_optimization` to `false`, `debug_symbols` to `true`, and `jit_mode` to `solix_common::JitMode::Off`. Calling `with_profile(BuildProfile::Release)` enables full optimization by setting `inline_threshold` to `8`, `bytecode_optimization` to `true`, `debug_symbols` to `false`, and `jit_mode` to `solix_common::JitMode::Tiered`.

`LinkMode` defines two variants: `Dynamic` (the `#[default]` variant) and `Static`. Under `LinkMode::Dynamic`, the compiler deserializes external package signatures and emits dynamic calls via `OpCode::CallExtern`, embedding dependency SHA-256 hashes when `verify_checksums` is enabled. Under `LinkMode::Static`, reachable dependency functions are merged directly into a single standalone binary.

## Exact `CompilationOptions` Struct Contract

The exact Rust definition of `CompilationOptions` in `crates/solix-compilation/src/CompilationContext.rs` comprises 21 public fields:

```rust
pub struct CompilationOptions {
    pub profile: BuildProfile,
    pub codes: HashMap<String, String>,
    pub package_name: String,
    pub package_version: String,
    pub package_description: String,
    pub pipeline: Option<CompilationPipeline>,
    pub inline_threshold: usize,
    pub bytecode_optimization: bool,
    pub dependency_binaries: Vec<BinaryProgram>,
    pub dependency_specs: Vec<DependencyRequirement>,
    pub solver: Option<Arc<dyn ModuleSolver>>,
    pub entry_point: Option<String>,
    pub link_mode: LinkMode,
    pub verify_checksums: bool,
    pub debug_symbols: bool,
    pub jit_mode: solix_common::JitMode,
    pub thread_mode: solix_common::ThreadMode,
    pub emit_export_metadata: bool,
    pub target_kind: solix_common::TargetKind,
    pub strip_dead_code: bool,
    pub docs: bool,
    pub dynamic_libraries: Vec<String>,
    pub implicit_link_dependency_binaries: bool,
}
```

For package identity and source inputs, `codes` maps source identifiers or file paths to their UTF-8 source text, `package_name` and `package_description` default to empty strings, and `package_version` defaults to `"0.1.0"`. When `CompilationContext::new` runs, `codes` is drained in sorted key order into parallel vectors indexed by `source_id` rather than iterating the `HashMap` in randomized hash order.

For optimization and code generation, `profile` defaults to `BuildProfile::Release`, `inline_threshold` defaults to `8` (setting `0` disables automatic AST inlining), `bytecode_optimization` defaults to `true`, `debug_symbols` defaults to `true` in `new()` (overridden to `false` by `with_profile(BuildProfile::Release)`), `jit_mode` defaults to `solix_common::JitMode::Tiered`, `thread_mode` defaults to `solix_common::ThreadMode::Os` (configured via `.with_thread_mode(ThreadMode)`), `strip_dead_code` defaults to `false`, `docs` defaults to `false` (configured via `.with_docs(bool)`), and `emit_export_metadata` defaults to `true` so exported API header AST bytes and per-source disassembly snapshots are generated unless disabled for executable builds.

For dependencies, linking, and target resolution, `dependency_binaries` holds pre-loaded `BinaryProgram` payloads, `dependency_specs` holds explicit `DependencyRequirement` entries (such as CLI `--deps` specifications), `solver` optionally supplies a `ModuleSolver` trait object (`Arc<dyn ModuleSolver>`) for fetching missing or transitive modules, `entry_point` optionally specifies an explicit entry symbol, `link_mode` defaults to `LinkMode::Dynamic`, `verify_checksums` defaults to `true` (set to `false` by `--no-verify`), `target_kind` defaults to `solix_common::TargetKind::Library`, `dynamic_libraries` holds declared native shared library dependencies, and `implicit_link_dependency_binaries` defaults to `true`.

## Builder Ergonomics and Pipeline Injection

Every field of `CompilationOptions` has a corresponding `#[must_use]` builder method that mutates `self` by value and returns `Self`. Package metadata can be populated in one call via `with_package_metadata(name, version, description)`, while `with_source(name, code)` inserts a single entry into `codes`. Pre-loaded dependencies and requirement specs are appended incrementally with `with_dependency_binary` and `with_dependency_spec`, and `with_solver` attaches a shared `ModuleSolver`.

Pipeline customization is supported through two methods: `with_pipeline` replaces `options.pipeline` wholesale with a constructed `CompilationPipeline`, whereas `with_phase` unwraps any existing `options.pipeline` (or creates `CompilationPipeline::default()`, which is `CompilationPipeline::standard()`) and appends a custom phase implementing `CompilationPhase + 'static`. See [Pluggable Compilation Phases](phase_plugins.md) for the `CompilationPhase` trait contract and lifecycle hooks.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md): Parent category overview indexing all compiler input and context contracts.
- [Source File Mapping & Diagnostics Origin](source_mapping.md): Documents how `options.codes` keys are sorted into deterministic `u16` `source_id` slots during `CompilationContext::new`.
- [Pluggable Compilation Phases (`CompilationPhase`)](phase_plugins.md): Defines the `CompilationPhase` trait accepted by `CompilationOptions::with_phase` and `CompilationPipeline`.
- [Pipeline Index](../pipeline/README.md): Explains the standard compilation phases configured by `CompilationOptions::pipeline` and `BuildProfile`.

### Used By / Referenced From
- [Inputs Index](README.md): Lists this specification as the configuration entry point for the compiler inputs subsystem.
- [Toolchain Check Command](../../toolchain/commands/check.md): Configures `CompilationOptions` for semantic-only verification without bytecode emission.
- [Toolchain Compile Command](../../toolchain/commands/compile.md): Configures `CompilationOptions` for full bytecode emission, linking, and profile optimization.
