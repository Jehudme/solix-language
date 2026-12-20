# Object Allocation, Fields & Dispatch Emission (`object_model.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/object_model.rs`](../../../../../crates/solix-compilation/src/phases/emitter/object_model.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Object model emission bridges semantic `ClassLayout` metadata from the binder with the runtime object, array, tuple, and virtual-dispatch representations defined in [Runtime Objects & VTables](../../../runtime/execution/objects_and_vtables.md). It consists of two coordinated parts: `compile_class_layout` in `object_model.rs`, which materializes each class's `CompiledClass` descriptor, and object/collection lowering in `emitter.rs`, which emits instructions for heap allocation, field reads/writes, arrays, tuples, and method calls.

By precomputing flat virtual method tables (`vtable`), flat interface dispatch tables (`itable`), reference-field offset lists, weak-field offset lists, and sorted field type descriptors at compile time, the emitter eliminates runtime name lookups for local classes. At the same time, classes imported from external dynamic packages fall back cleanly to `AllocObjectExtern` with content-addressed symbol mangling.

> [!NOTE]
> When static linking or dead-code reachability compaction runs at the end of `emit_context`, vtable IDs and interface IDs may be renumbered to dense indices (`1..`) by [Static Linker](static_linker.md) so `CallInterface` (which encodes an 8-bit `iface_id`) and `AllocObject` stay within instruction bit-width limits.

## Class Layout & Dispatch Table Compilation

`compile_class_layout` transforms a binder `ClassLayout` into a `CompiledClass` struct using `symbol_to_func_id: &HashMap<SymbolId, u32>`, `iface_to_id: &HashMap<String, u32>`, and `destructor_id: Option<u32>`. It copies `class_name`, `vtable_id`, `base_vtable_id`, `instance_size_bytes`, `reference_field_offsets`, `weak_field_offsets`, and `destructor_id` directly into the `CompiledClass`.

For runtime reflection, debugging, and cycle-collector traversal, `compile_class_layout` sorts `field_types` (`(field_offset, type_tag)`) and `field_names` (`(field_offset, field_name, type_name)`) in ascending order of byte offset, mapping numeric type tags `1` through `14` to their canonical Solix type names (`int8` through `object`). It then translates `layout.vtable_methods` from `SymbolId`s into concrete `u32` function table indices for `compiled.vtable` (emitting `u32::MAX` for pruned/unresolved slots rather than `0` (`@init`)), and converts each unique non-zero `iface_id` in `layout.itable_methods` into deduplicated `(iface_id, method_vtable_slots)` pairs inside `compiled.itable`.

## Object Allocation, Constructor Chaining & Weak Fields

When lowering `Expression::NewInstance` in `emitter.rs`, the emitter checks whether a local `ClassLayout` exists with `!layout.is_extern` and both the vtable ID and instance size fit their 16-bit `AllocObject` operands. If so, it emits `OpCode::AllocObject` (`Format A`) with the exact operands. Otherwise—including local classes larger than `65,535` bytes—it mangles the class symbol via [External Mangler](external_mangler.md), interns the string in [ConstantPoolBuilder](constant_pool.md), and emits `OpCode::AllocObjectExtern` (`Format B`) so runtime metadata supplies the full-width size.

Immediately after allocation, the emitter reserves a contiguous argument window of size `1 + arguments.len()` via [RegisterAllocator](register_allocator.md), moves the newly allocated object pointer `dst` into `arg_base` (slot `0`, representing `this`), and evaluates each constructor argument directly into `arg_base + 1 + index` before invoking the constructor. Both synthesized default constructors and explicit user-defined constructors chain to the base constructor (`: super(...)` or implicit zero-arg `super()`), then execute all non-static inline instance field initializers via `emit_instance_field_initializers` before running the constructor body.

Field accesses (`GetField` and `SetField`) encode the resolved byte offset in the instruction word and set `solix_common::bytecode::instruction::FLAG_WEAK` in the instruction flags whenever the target field is declared `weak`. Setting `FLAG_WEAK` instructs the VM to load/store a weak reference handle without incrementing the strong ARC count, preventing retain cycles across back-references.

## Arrays, Tuples & Method Dispatch

Typed arrays (`Expression::ArrayCreation` and `Expression::ArrayLiteral`) lower to `OpCode::AllocArray` (`Format A`). The emitter places a `type_tag` in the instruction's `flags` byte (`0x80` for reference types or nested multi-dimensional arrays, or the primitive tag `1..=14` for flat scalar arrays). For scalar arrays, `src2` carries the element byte stride (`1`, `2`, `4`, or `8`); for object arrays (`type_tag >= 0x80`) with a known element `vtable_id > 0`, `src2` carries that `vtable_id` so the runtime can enforce covariance and element-level ARC cleanup. Array literals then allocate a temporary index register and populate each element with `LoadI32` followed by `SetArray`, emitting `DecRef` on non-borrowed reference element temporaries after `SetArray` retains them.

Tuples (`Expression::TupleCreation`) lower to `OpCode::AllocTuple` (`Format A`) with `elements.len() as u16` in `src1`, followed by the same `LoadI32` + `SetArray` initialization loop and `DecRef` cleanup for non-borrowed reference temporaries.

Method calls on object receivers resolve through `direct_method_targets` and `resolved_call_targets` whenever possible: if the binder or layout guarantees a concrete target function ID (e.g., `final`, non-overridden, or `super.` calls), the emitter emits `OpCode::CallDirect`. Otherwise, it emits `OpCode::CallInterface` for interface receivers or `OpCode::CallVirtual` for polymorphic class receivers, always passing a contiguous call window `[this, arg0, ...]` and releasing non-borrowed reference arguments upon return.

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Places object model emission within the bytecode emitter subsystem.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Invokes `compile_class_layout` during `emit_context` and lowers `NewInstance`, `ArrayCreation`, `TupleCreation`, and method calls.
- [Register Allocator](register_allocator.md) — Provides contiguous call windows for constructor and method invocations.
- [Constant Pool](constant_pool.md) — Interns mangled external class symbols for `AllocObjectExtern`.
- [External Mangler](external_mangler.md) — Produces content-addressed `<pkg>#<sha256_16>::<Class>` names for external classes.
- [Static Linker](static_linker.md) — Rewrites and compacts `AllocObject`, `AllocArray`, and `CallInterface` IDs when merging static dependencies.
- [Runtime Objects & VTables](../../../runtime/execution/objects_and_vtables.md) — Defines the runtime memory layout and dispatch mechanics for `CompiledClass`.

### Used By / Referenced From
- [Emitter Index](README.md) — Indexes this specification as the object model lowering module.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Delegates `ClassLayout` translation to `compile_class_layout`.
