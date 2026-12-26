# AST & Bytecode Dead Code Elimination (`ast_dce.rs`, `reachability.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/ast_dce.rs`](../../../../../crates/solix-compilation/src/phases/emitter/ast_dce.rs), [`crates/solix-compilation/src/phases/emitter/reachability.rs`](../../../../../crates/solix-compilation/src/phases/emitter/reachability.rs) |
| **Last Verified** | `2026-12-20` |

## Summary

Solix performs dead-code elimination at two distinct boundaries of the emission pipeline: pre-emission AST pruning in `ast_dce.rs` (`enforce_and_prune_ast`) and post-emission bytecode reachability plus static linking in `reachability.rs` (`apply_reachability_and_static_linking`). Splitting pruning across these two layers ensures that unreferenced local classes, methods, and top-level helpers never incur bytecode emission overhead, while any external dependency functions or runtime-dispatched symbols pulled in during static linking are also compacted cleanly.

Pre-emission pruning is governed by `CompilationOptions::target_kind` and `CompilationOptions::strip_dead_code`. For `TargetKind::Executable` or any build with `strip_dead_code = true`, `enforce_and_prune_ast` first verifies that a local entrypoint exists (emitting `E0310` if absent) and then runs a fixed-point reachability worklist over local AST declarations before bytecode emission or `SLXAST01` serialization.

> [!NOTE]
> `strip_dead_code` defaults to `true` for `TargetKind::Executable` when `opt_level >= 2` (and `false` for `TargetKind::Library` unless overridden in `manifest.yaml`); see [Target Kinds](../../project_config/target_kinds.md) and [Optimization Presets](../../project_config/optimization_presets.md). Within individual functions, post-emission CFG unreachable-block stripping (`strip_unreachable_blocks`) and dead-register-def elimination (`eliminate_dead_register_defs`) are specified in [Bytecode Peephole Optimizer](bytecode_optimizer.md).

## Entrypoint Guardrail & AST Reachability (`ast_dce.rs`)

Before any AST nodes are discarded, `enforce_and_prune_ast` checks `has_local_ast_entrypoint || has_dependency_entrypoint` whenever `target_kind == TargetKind::Executable || strip_dead_code`. It inspects non-external top-level methods and static class methods (matching `CompilationOptions::entry_point` normalized across `.` and `::`, stripped of arity suffixes, or defaulting to `main`) and also scans linked `dependency_binaries` for exported `@EntryPoint` attributes (via `collect_dependency_entry_points`) or symbols matching `CompilationOptions::entry_point`. If no matching local or dependency declaration exists, compilation fails with `EmissionError::MissingEntryPoint` (`E0310`).

When `strip_dead_code` is `true`, `enforce_and_prune_ast` seeds a breadth-first `ReachableAstNode` worklist (`TopDecl` and `ClassMethod` nodes) from all matching entrypoints, `Modifier::Extern` functions and classes, top-level `Declaration::Field`, `Declaration::Interface`, and `Declaration::Enum` declarations, classes containing `static` or `const` fields, and type identifiers referenced by `ast.aliases` (preserving import aliases). As each reachable declaration or method is popped, `collect_identifiers_from_*` gathers referenced type and expression identifiers, and `collect_polymorphic_method_names` ensures virtual/override method families sharing a referenced name remain live. The worklist iterates to a fixed point before filtering `ast.declarations` and `class_decl.members` to only visited nodes.

> [!WARNING]
> Compiling an `executable` target or enabling `strip_dead_code: true` without a matching local entrypoint (default `main`) triggers `EmissionError::MissingEntryPoint` (`E0310`).

## Bytecode Reachability & Static Linking (`reachability.rs`)

When static linking is active (`is_static_mode == true`), `apply_reachability_and_static_linking` runs after bytecode emission using `StaticLinker`. It seeds roots from the main program's entrypoint and static initializers, traverses call edges (`CallDirect`, `CallExtern`, virtual/interface dispatch tables, and `AllocObject`/`AllocObjectExtern`) across both the root `BinaryProgram` and `dependency_programs`, and marks every reachable function and class descriptor.

Once discovery finishes, `StaticLinker::rewrite_external_instructions` lowers `OpCode::CallExtern` and `OpCode::AllocObjectExtern` into direct local `OpCode::CallDirect` and `OpCode::AllocObject` instructions, `prune_and_remap` removes unreachable functions and remaps indices, and `compact_program_vtables` renumbers surviving vtables to fit within compact opcode encoding bounds (returning an `EmissionError` if compacted `vtable_id`s exceed the 8-bit interface/tuple encoding limit).

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Indexes dead-code elimination alongside the AST and bytecode optimization passes.
- [Target Kinds](../../project_config/target_kinds.md) — Defines `TargetKind::Executable` vs `TargetKind::Library` defaults for `strip_dead_code`.
- [Optimization Presets](../../project_config/optimization_presets.md) — Specifies how optimization levels affect `strip_dead_code`.
- [Emission Errors](../../diagnostics/emission_errors.md) — Documents `E0310` (`MissingEntryPoint`) and static-linker emission errors.

### Used By / Referenced From
- [Optimizer Index](README.md) — Links to `dead_code_elimination.md` from the optimization passes catalog.
- [Emitter Index](../emitter/README.md) — Documents `ast_dce.rs` and `reachability.rs` as integral stages of `EmitterPhase`.
