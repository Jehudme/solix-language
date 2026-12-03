# Topological `@init` Static Initialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Topological `@init` Static Initialization ensures that every module's static field initializers execute in strict dependency order—dependencies before dependents—exactly once before any guest entrypoint or exported symbol is invoked. Dependency graph ordering is computed in pure safe Rust under `#![forbid(unsafe_code)]` inside `crates/solix-runtime/src/context.rs`, while execution of the resulting `@init` function sequence occurs inside `VirtualMachine::initialize_statics` in `crates/solix-runtime/src/vm/engine.rs` (`#![deny(unsafe_op_in_unsafe_fn)]`).

During `RuntimeContext::new`, each loaded binary collects all functions whose symbol satisfies `solix_common::is_init_symbol(&compiled_function.symbol)` into `binary_init_ids[binary_idx]`. Once all primary and `secondary_programs` binaries are relocated, `compute_topological_init_order(&options.binaries, &binary_init_ids)` performs a depth-first post-order traversal across `export_manifest.dependencies` so that every dependency's `@init` functions appear in `RuntimeContext::init_function_ids` ahead of the modules that import them.

> [!IMPORTANT]
> Static initializers are executed via `VirtualMachine::new_initialized` or lazily on the first call to `VirtualMachine::invoke_entry` / `run_internal`. The boolean flag `VirtualMachine::statics_initialized` guarantees idempotency so `@init` functions never run more than once per VM instance.

If any `@init` function executes an explicit `Exit` instruction (`self.halted == true`), initialization halts early and propagates the exit state without running subsequent initializers or the main entrypoint.

## Post-Order Topological Ordering Across Modules

`compute_topological_init_order` allocates two boolean state vectors, `visiting` and `visited`, sized to `binaries.len()`, and iterates `binary_idx` from `0` to `binaries.len() - 1`, calling `visit_init_binary_post_order`. Inside `visit_init_binary_post_order`, if `visited[binary_idx]` or `visiting[binary_idx]` is already `true`, the traversal returns immediately—preventing duplicate emission and guarding against cyclic dependency graphs.

Otherwise, the visitor marks `visiting[binary_idx] = true` and iterates over every `dep_req` in `binaries[binary_idx].export_manifest.dependencies`. For each dependency requirement, it searches `binaries` for another unit (`cand_idx != binary_idx`) satisfying `binary_satisfies_dependency_req(cand_bin, dep_req)`:

1. Normalized package names (`trim().replace('.', "::")`) must be non-empty and equal.
2. If `dep_req.sha256` is non-empty, `cand_bin.compute_sha256()` must match `dep_req.sha256` exactly.
3. Otherwise, `PackageVersion::parse(&cand_bin.package_version)` must satisfy `is_compatible_with(&dep_req.version)`.

For every matching dependency `dep_idx`, `visit_init_binary_post_order` recurses before appending `binary_init_ids[binary_idx]` to `ordered_inits`. Because both primary dependency binaries and `secondary_programs` reside in `options.binaries`, this post-order DFS orders `@init` functions across the entire linked closure.

## VM Execution Lifecycle & Idempotency

Constructing a VM with `VirtualMachine::try_new(context)` allocates `static_slots` initialized to `Value::Null` (sized to `context.total_static_space`) and sets `statics_initialized = false`. Callers that want static fields ready immediately use `VirtualMachine::new_initialized(context)`, which calls `try_new` followed by `initialize_statics()`.

Inside `initialize_statics(&mut self)`:

1. If `self.statics_initialized` is `true`, the method returns `Ok(())` immediately.
2. Otherwise, it clones `self.context.init_function_ids` and for each `init_id` calls `self.push_frame(init_id, 0, &[])?`, computes `target_depth = self.call_frames.len().saturating_sub(1)`, and executes `self.run_loop(target_depth)?`.
3. If `self.halted` becomes `true` during an initializer (for example via `OpCode::Exit`), the loop breaks immediately.
4. Once the loop completes (or breaks on halt), `self.statics_initialized = true` is recorded.

Both `VirtualMachine::invoke_entry` and `VirtualMachine::run_internal` call `initialize_statics()` prior to resolving or invoking the target function. During `VirtualMachine::shutdown` (and at the end of `run_internal`), every non-null `Value::Ref` stored in `static_slots` is cleared to `Value::Null` and released via `release_reference` so static object graphs run their destructors deterministically.

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Places topological `@init` initialization as Stage 4 of the runtime loader pipeline.
- [Binary Container Loader](binary_loader.md) — Relocates static slots (`GetStaticDirect` / `SetStaticDirect`) and collects `binary_init_ids` during `RuntimeContext::new`.
- [Load-Time Dependency & Native Verification](dependency_verification.md) — Populates `options.binaries` with resolved primary and `secondary_programs` dependencies prior to topological sorting.
- [Entrypoint Discovery & Signature Validation](entry_resolution.md) — Runs immediately after `initialize_statics()` completes in `run_internal` and `invoke_entry`.
- [Virtual Machine](../embedding/virtual_machine.md) — Documents `VirtualMachine::new_initialized`, `initialize_statics`, and `shutdown`.

### Used By / Referenced From
- [Loader Index](README.md) — Indexes this specification as Stage 4 of the loader pipeline.
- [Virtual Machine](../embedding/virtual_machine.md) — Delegates static initialization ordering and idempotency guarantees to this specification.
