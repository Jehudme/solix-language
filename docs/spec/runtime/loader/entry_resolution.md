# Entrypoint Discovery & Signature Validation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Entrypoint Discovery & Signature Validation governs how the runtime locates the initial guest function—such as `Main::main`, `TestRunner::test`, or a `--entry` override—and verifies that its visibility, return type, and parameter signature conform to the host invocation contract. Symbol discovery executes in pure safe Rust (`#![forbid(unsafe_code)]`) inside `crates/solix-runtime/src/context.rs`, while signature enforcement and CLI argument marshaling execute in `crates/solix-runtime/src/vm/engine.rs` (`#![deny(unsafe_op_in_unsafe_fn)]`).

During `RuntimeContext::new`, `resolve_entry_point` inspects `options.entry_point`, the primary binary's `entry_point_id` and `entry_point_symbol`, and a fallback `"main"` symbol to populate `entry_point_function_id`. For host-driven multi-call embedding (`VirtualMachine::invoke_entry`), `resolve_entry_function_id` performs exact, package-qualified, `Main::`-qualified, and suffix-based symbol lookup (`R0008` if missing).

> [!NOTE]
> Executable vs. library target defaults (`kind: executable` vs. `kind: library`) are specified in [Target Kinds](../../compilation/project_config/target_kinds.md), and Solix method declaration syntax is defined in [Method Declaration](../../language/statements/declarations/method.md).

Before executing a CLI entrypoint (`run_internal`), `VirtualMachine::validate_cli_entry_point` enforces `public` visibility, `int32` or `void` return type, and either `()` or a single `char[]` / `string[]` / `char[][]` parameter (`R0020`). If a single parameter is declared, the VM packs `options.args` into a heap-allocated `BlockTag::ArrayRef` of `String` elements and passes it in register `0`.

## Deterministic Entrypoint Discovery (`R0008`)

`RuntimeContext::resolve_entry_point` resolves `entry_point_function_id` using a four-step precedence chain:

1. **Explicit `options.entry_point` Override:** If `--entry` (or `RuntimeOptions::entry_point`) is set, the loader searches the primary binary (`loaded_binaries.first()`) first—checking exact symbol equality or parameter-stripped equality (`symbol.split('(').next()`), then boundary-delimited suffix matches (preceded by `.` or `:`). If not found in the primary binary, it checks `symbol_to_function_id` and then scans `all_functions` for a boundary-delimited suffix match.
2. **Primary Binary `entry_point_id`:** If no override is provided and `loaded_binaries.first()` embeds `entry_point_id`, the loader returns `primary.function_id_offset + local_id`.
3. **Primary Binary `entry_point_symbol`:** Otherwise, it looks up `primary.entry_point_symbol` in `symbol_to_function_id`.
4. **Fallback `"main"` Lookup:** Finally, it probes `symbol_to_function_id.get("main")`.

If `entry_point_function_id` remains `None` when `VirtualMachine::run_internal` runs, execution traps with `RuntimeError::EntryPointNotFound` (`R0008`). For programmatic host calls via `VirtualMachine::invoke_entry(symbol, args)`, `resolve_entry_function_id(symbol)` additionally probes `<primary_pkg>::<symbol>`, `Main::<symbol>`, `<primary_pkg>::Main::<symbol>`, and suffix matches before returning `R0008`.

## CLI & Host Signature Validation (`R0020`)

`VirtualMachine::validate_cli_entry_point(func_id)` audits the resolved `CompiledFunction` against the CLI execution contract:

- **Visibility:** `func.is_public` must be `true`; non-public entrypoints fail with `RuntimeError::InvalidEntryPointSignature` (`R0020`).
- **Return Type:** `func.return_type` must be `Type::Primitive(PrimitiveKind::Int32 | PrimitiveKind::Void)`.
- **Parameters:** `func.param_count` must be `0`, or `1` with either empty `parameter_types` or a single parameter of `Type::Array { element_type, depth }` where `depth == 1` with `PrimitiveKind::Char` or class `"std.string"` / `"string"`, or `depth == 2` with `PrimitiveKind::Char`.

By contrast, `VirtualMachine::invoke_entry(symbol, args)` enforces `func.is_public` and requires every parameter and return type to satisfy `is_supported_entry_type` (primitives, `"std.string"` / `"string"`, or 1-dimensional arrays of primitives/classes; `void` is permitted only as a return type), and checks `args.len() == func.param_count as usize` (`R0020` on any mismatch).

## CLI Argument Packing & Exit Code Propagation

When `run_internal` invokes a CLI entrypoint with `entry_func.param_count == 1`, it allocates a `BlockTag::ArrayRef` buffer of `8 + args_len * 8` bytes on `VirtualHeap`, writes `args_len` (`u32` at offset `0`), element stride `8` (`u8` at offset `4`), and element type tag `13` (`String` reference tag, `u8` at offset `7`). Each argument string from `context.options.args` is allocated as a `BlockTag::String` block and its `Value::Ref(str_addr).to_raw_u64()` is stored into the array elements.

After `run_loop(0)` finishes, `run_internal` releases the temporary `entry_args` reference and all non-null static slot references. If `OpCode::Exit` set `self.exit_code`, that code is returned as `Value::I32`; otherwise `Value::Null` maps to exit code `0`, while `Value::I32` or `Value::I64` return values propagate as the process exit status.

> [!WARNING]
> Library targets compiled with `kind: library` omit `entry_point_id` by default. Executing a library directly without `--entry <Class::Method>` triggers `R0008` (`EntryPointNotFound`).

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Places entrypoint discovery and validation as Stage 5 of the runtime loader pipeline.
- [Topological `@init` Static Initialization](static_initialization.md) — Runs all module `@init` functions immediately before `validate_cli_entry_point` and entrypoint dispatch.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0008` (`EntryPointNotFound`) and `R0020` (`InvalidEntryPointSignature`).
- [Target Kinds](../../compilation/project_config/target_kinds.md) — Explains why `executable` targets embed `Main::main` while `library` targets omit default entrypoints.
- [Method Declaration](../../language/statements/declarations/method.md) — Defines `public static` method syntax and valid parameter/return types in Solix source code.

### Used By / Referenced From
- [Loader Index](README.md) — Indexes this specification as Stage 5 of the loader pipeline.
- [Virtual Machine](../embedding/virtual_machine.md) — Documents `run` and `invoke_entry` host APIs that enforce these entrypoint contracts.
