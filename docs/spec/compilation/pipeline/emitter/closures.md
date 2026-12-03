# Closure & Lambda Lowering (`closures.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/closures.rs`](../../../../../crates/solix-compilation/src/phases/emitter/closures.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix supports first-class functions and lexical closures by lowering every `Expression::Lambda` into a standalone `CompiledFunction` named `@lambda_<id>` and emitting a `PackClosure` instruction at the lambda's creation site. When a lambda references no variables from enclosing scopes, it packs zero captures into a lightweight stateless function handle; when it captures outer locals, the emitter packs those values into a heap closure environment and unpacks them into registers at lambda entry via `UnpackCaptures`.

Separating capture analysis (`find_free_variables`), standalone function synthesis (`synthesize_lambda_function_with_context`), and closure packing (`PackClosure` in `emitter.rs`) ensures that nested lambdas compose cleanly and participate in the same register-window and ARC invariants as named functions.

> [!IMPORTANT]
> Captured reference variables that may be reassigned inside a lambda body (`unsafe_non_null_locals`) receive an explicit `OpCode::IncRef` immediately after `UnpackCaptures` so local reassignments or scope cleanup never prematurely release the closure environment's own capture slot.

## Free-Variable Capture Analysis

Before synthesizing a lambda body, `find_free_variables(expr, outer_allocator, sources)` computes the deterministic sorted list of outer local variables referenced by the lambda. It begins by inspecting any explicit `captures` spans recorded on the `Expression::Lambda` node, resolving their source lexemes, and including those that exist in `outer_allocator.lookup_local(name)`.

Next, it collects the lambda's own parameter names into `local_scope` and recursively walks the `LambdaBody` (`LambdaBody::Expression` or `LambdaBody::Block`) via `collect_identifiers_expr` and `collect_identifiers_block`. Whenever an `Expression::Identifier` is encountered that is not shadowed by `local_scope` (including local variables declared inside the lambda block itself) and resolves in `outer_allocator.lookup_local(name)`, it is added to `captured` using a `visited: HashSet<String>` guard. Finally, `captured.sort()` and `captured.dedup()` produce a canonical capture ordering shared between the caller's `PackClosure` window and the callee's `UnpackCaptures` window.

## Lambda Synthesis & Environment Unpacking

`synthesize_lambda_function_with_context` creates a new `CompiledFunction` whose symbol is `solix_common::lambda_member_name(lambda_id as usize)` (qualified with `package_prefix` when present) and creates a dedicated `RegisterAllocator::new(param_count)`. Incoming lambda parameters are bound to `r0 .. r(param_count - 1)` via `alloc_param`, after which the synthesizer enters a body scope (`allocator.enter_scope()`).

If `captured_vars` is non-empty, the synthesizer reserves a contiguous register window of length `captured_vars.len()` via `allocator.alloc_window` and emits `OpCode::UnpackCaptures` (`Format Call`) targeting `capture_base` with count `captured_vars.len() as u8`. Each captured variable name is then bound to `capture_base + idx` via `allocator.bind_local`. An `Emitter<'ctx>` is constructed for the lambda with full access to `node_types`, `class_layouts`, `function_ids`, `static_layout`, `external_mangler`, `import_aliases`, and `synthesized_functions` so nested lambdas inside lambdas synthesize recursively.

For block-bodied lambdas (`LambdaBody::Block`), `populate_reassigned_locals_from_block` identifies any captured variables that are reassigned within the body. For each such capture that may hold a reference type (`capture_may_be_reference`), the synthesizer emits `OpCode::IncRef` on `capture_base + idx` and calls `track_reference_register`. Expression-bodied lambdas (`LambdaBody::Expression`) evaluate their expression and terminate with `OpCode::ReturnValue`; block-bodied lambdas emit `emit_block_statement` and append a trailing `OpCode::Return` if the final emitted instruction is not already a return opcode.

## Closure Packing & Stateless Function Pointers

Back at the enclosing function's `Expression::Lambda` site in `emitter.rs`, the emitter reserves a placeholder slot in `synthesized_functions` (preserving deterministic `lambda_id` ordering even when nested lambdas are synthesized inside the body), runs `synthesize_lambda_function_with_context`, and stores the resulting `CompiledFunction` into its assigned slot.

To materialize the closure value into `dst`, the emitter branches on `captured_vars.len()`. When `capture_count == 0`—as well as when referencing a named top-level or static function as a first-class function value—it emits `OpCode::PackClosure` with `cap_base = 0` and `capture_count = 0`. When `capture_count > 0`, it reserves a contiguous window `cap_base = allocator.alloc_window(capture_count)?`, looks up each captured variable in `allocator.lookup_local` (raising `E0312` `EmissionError::SymbolNotFound` if missing), emits `OpCode::Mov` into `cap_base + idx`, emits `OpCode::PackClosure` targeting `dst` with `(lambda_id as u16, cap_base, capture_count as u8)`, and releases the window with `allocator.free_window`.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Situates closure lowering within the bytecode emitter subsystem.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Triggers `find_free_variables` and `synthesize_lambda_function_with_context` when lowering `Expression::Lambda`.
- [Register Allocator](register_allocator.md) — Provides `lookup_local` for capture analysis and contiguous windows for `PackClosure` / `UnpackCaptures`.
- [ARC Insertion](arc_insertion.md) — Explains retain/release invariants applied to captured reference variables.
- [Emission Errors](../../diagnostics/emission_errors.md) — Documents `E0312` (`SymbolNotFound`) and `E0303` (`ArgumentCountOverflow`) if capture counts exceed 255.

### Used By / Referenced From
- [Emitter Index](README.md) — Indexes this specification as the lambda and closure lowering module.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Delegates lambda function synthesis to `closures.rs`.
