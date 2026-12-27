# Bytecode Emission & Custom Phase Diagnostics (`E0301`–`E0314`, `E0335`, `E9001`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/diagnostics/emission.rs`](../../../../crates/solix-common/src/diagnostics/emission.rs), [`crates/solix-compilation/tests/conformance/test_pipeline_customization.rs`](../../../../crates/solix-compilation/tests/conformance/test_pipeline_customization.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Bytecode emission and container diagnostics (`E0301`–`E0314`, `E0335`) are emitted by `EmissionError` in `crates/solix-common/src/diagnostics/emission.rs`, while `E9001` is the standardized custom-phase halt code used by user or plugin `CompilationPhase` implementations via `CompilationDiagnostic::custom`. `EmissionError` covers two complementary halves of binary artifact handling: compile-time bytecode generation ceilings (`E0301`–`E0304`, `E0310`–`E0311`) enforced during `EmitterPhase`, and `.slxb`/`.slxp` binary container deserialization and validation failures (`E0305`–`E0309`, `E0312`–`E0314`) enforced when loading compiled modules or project archives.

Unlike lexical, syntactic, and semantic diagnostics, `EmissionError` variants do not carry a `SourceSpan` (`CompilationDiagnostic::source_span()` returns `None` for `Emit`), because instruction encoding limits and binary container section offsets operate on lowered register-machine bytecode and serialized byte streams rather than source text tokens. Each variant implements `miette::Diagnostic` with a `solix::emitter::*` identifier and an actionable `#[help(...)]` hint. For the unified diagnostic wrapper and `CompilationPhase` lifecycle contract, see [Diagnostic Format](diagnostic_format.md); for manifest errors (`E0401`–`E0406`) wrapped by `EmissionError::Manifest`, see [Manifest Errors](../project_config/manifest_errors.md).

> [!WARNING]
> Binary container errors (`E0305`–`E0309`, `E0313`–`E0314`) halt loading immediately before bytecode reaches the VM, preventing truncated, version-mismatched, or malformed `.slxb`/`.slxp` artifacts from executing.

## Emission & Custom Phase Architecture

`EmissionError` enforces `#![forbid(unsafe_code)]` and defines 16 variants: 15 emission/container variants mapped directly to `"E0301"` through `"E0314"`, plus `Manifest(Box<ManifestError>)`, which implements `#[diagnostic(transparent)]` and delegates `error_code()` to the wrapped `ManifestError` (`E0401`–`E0406`). For `E0305` (`InvalidMagic`), the helper `format_magic_bytes` formats non-printable bytes as `\xHH` alongside raw hex bytes so corrupted headers never emit raw control characters to terminals.

Custom compilation phases—such as lint passes, policy gates, or instrumentation plugins implementing `CompilationPhase`—construct diagnostics via `CompilationDiagnostic::custom(code, message, span)` and control pipeline continuation via `PhaseDecision::Continue` or `PhaseDecision::Halt`. As verified in `crates/solix-tests/tests/compilation/pipeline/test_pipeline_customization.rs`, a plugin phase returning `CompilationDiagnostic::custom("E9001", ...)` with `PhaseDecision::Halt` terminates `CompilationPipeline::execute` immediately and prevents subsequent phases from running.

## Error Code Catalog

### `E0301` — ConstantPoolOverflow

`E0301` (`solix::emitter::constant_pool_overflow`) is emitted when the number of distinct constants (`{count}`) in a compiled module exceeds the bytecode constant pool ceiling (`{max}`). Constant pool indices are encoded within fixed-width instruction operand fields, so exceeding the ceiling cannot be represented in the binary ISA. To resolve `E0301`, reduce the number of distinct literals or split large modules across multiple files or libraries.

### `E0302` — RegisterOverflow

`E0302` (`solix::emitter::register_overflow`) is emitted when a function's virtual register allocator assigns `{register_index}` beyond the VM's maximum register window ceiling (`{max}`). Bounding registers per `CallFrame` keeps stack frame allocation compact and predictable. To resolve `E0302`, refactor deeply nested expressions or functions with excessive local variables into smaller helper functions.

### `E0303` — ArgumentCountOverflow

`E0303` (`solix::emitter::argument_count_overflow`) is emitted when a function or method call passes `{argument_count}` arguments, exceeding the ISA call-encoding limit (`{max}`). Fixed-width call instructions encode argument counts directly in the instruction word. To resolve `E0303`, reduce the parameter count or group related parameters into a class or struct.

### `E0304` — JumpOffsetOverflow

`E0304` (`solix::emitter::jump_offset_overflow`) is emitted when a branch or jump target `{offset}` exceeds the signed 32-bit branch displacement range. Branch instructions encode relative offsets in 32-bit signed integers. To resolve `E0304`, split oversized function bodies into smaller helper routines.

### `E0305` — InvalidMagic

`E0305` (`solix::emitter::invalid_magic`) is emitted when a binary file's leading 4-byte header does not match the required `SLXB` magic signature. Checking the magic header prevents the loader from parsing arbitrary non-Solix files as bytecode. To resolve `E0305`, ensure the input path points to a valid compiled `.slxb` binary.

### `E0306` — UnsupportedVersion

`E0306` (`solix::emitter::unsupported_version`) is emitted when a `.slxb` binary container declares format version `{found_major}.{found_minor}` incompatible with the loader's `{expected_major}.{expected_minor}` schema. Strict version gating prevents silent misinterpretation of changed opcode or section layouts. To resolve `E0306`, recompile the source files with the current Solix compiler version.

### `E0307` — UnexpectedEof

`E0307` (`solix::emitter::unexpected_eof`) is emitted when decoding `{section}` reaches end-of-stream with `{available}` bytes remaining while `{required}` bytes are needed. Bounds-checked decoding guarantees the loader never reads past the input buffer. To resolve `E0307`, recompile or re-download the truncated `.slxb` binary.

### `E0308` — InvalidOpcode

`E0308` (`solix::emitter::invalid_opcode`) is emitted when the bytecode decoder encounters an unrecognized opcode byte `{raw_byte:#04x}` at `{instruction_index}`. Rejecting unknown opcodes at load time guarantees the VM dispatch loop only executes valid instructions. To resolve `E0308`, recompile the module from source with a matching compiler version.

### `E0309` — CorruptBinaryContainer

`E0309` (`solix::emitter::corrupt_binary`) is emitted when `{section}` fails structural integrity or `.slxb` format invariants (`{details}`). To resolve `E0309`, rebuild the binary container from clean source files and verify storage or archive integrity.

### `E0310` — MissingEntryPoint

`E0310` (`solix::emitter::missing_entry_point`) is emitted when an executable build or runner cannot resolve the configured `{entry_symbol}` in the compiled module. To resolve `E0310`, declare a valid `main` function or specify an existing entry point via `profiles.<profile>.entrypoint` or `--entry`.

### `E0311` — FunctionIdOverflow

`E0311` (`solix::emitter::function_id_overflow`) is emitted when a compilation unit assigns a function ID greater than `65,535`, the largest target encodable by direct-call instructions. The compiler rejects the unit before emitting instructions so a narrowed target cannot call an unrelated function. To resolve `E0311`, reduce the function count or split the compilation unit into smaller modules.

### `E0312` — SymbolNotFound

`E0312` (`solix::emitter::symbol_not_found`) is emitted when a binary unit symbol table lookup fails to find `{symbol}`. To resolve `E0312`, verify that the referenced function or static variable is declared, exported, and linked into the binary unit.

### `E0313` — MalformedExportManifest

`E0313` (`solix::emitter::malformed_export_manifest`) is emitted when deserializing the embedded export AST or symbol manifest inside a binary container fails (`{reason}`). Library imports rely on a valid serialized export manifest for compile-time type checking. To resolve `E0313`, recompile the library target with a compatible compiler.

### `E0314` — ContainerSerializationFailed

`E0314` (`solix::emitter::container_serialization_failed`) is emitted when reading or writing a `.slxp` project archive or container fails (`{reason}`). To resolve `E0314`, verify project directory permissions, `manifest.yaml` validity, and archive container integrity.

### `E0335` — IncompatibleCompilerVersion

`E0335` (`solix::emitter::incompatible_compiler_version`) is emitted when loading or linking a `.slxb` container whose recorded `compiler_version` exceeds the active Solix toolchain version. To resolve `E0335`, upgrade your Solix toolchain to the reported version or newer.

### `E9001` — CustomPhaseError

`E9001` (`solix::custom`) is the standardized diagnostic code used by custom `CompilationPhase` plugins when aborting compilation with `PhaseDecision::Halt` via `CompilationDiagnostic::custom("E9001", message, span)`. Because custom phases execute against `CompilationContext` at arbitrary points in a customized `CompilationPipeline`, `E9001` provides a uniform halt code for critical plugin or policy failures. To resolve `E9001`, inspect the custom phase's diagnostic message and fix the reported source or plugin configuration issue.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Lists all compiler diagnostic categories and code ranges.
- [Diagnostic Format](diagnostic_format.md) — Specifies `CompilationDiagnostic::Emit`, `CompilationDiagnostic::Custom`, and `CompilationPhase` error accumulation.
- [Manifest Errors](../project_config/manifest_errors.md) — Documents `ManifestError` codes (`E0401`–`E0406`) wrapped transparently by `EmissionError::Manifest`.
- [Binder Errors](binder_errors.md) — Documents upstream semantic analysis and dependency verification errors (`E0201`–`E0299`, `E0315`–`E0328`).

### Used By / Referenced From
- [Diagnostics Index](README.md) — Indexes `E0301`–`E0314`, `E0335` and `E9001` under bytecode emission and custom phases.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Maps `E0301`–`E0314`, `E0335` and `E9001` codes to IDE diagnostic entries and documentation links.
