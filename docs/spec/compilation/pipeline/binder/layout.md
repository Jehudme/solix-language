# Object Field & VTable Layout Computation (`layout.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/layout.rs`](../../../../../crates/solix-compilation/src/phases/binder/layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `ClassLayout` structure defines the compile-time memory layout, virtual dispatch table (`vtable`), interface dispatch table (`itable`), and Automatic Reference Counting (ARC) tracing offsets for every class and interface in a Solix program. Computed during [Type Hierarchy](type_hierarchy.md) (Pass 2) and on demand for monomorphized generic classes in [Type Checking](type_checking.md) (Pass 3), `ClassLayout` serves as the binary contract between semantic analysis and the downstream bytecode emitter and runtime heap allocator.

Every heap-allocated Solix object begins with an 8-byte metadata header containing object metadata and the class's unique `vtable_id`. Consequently, `ClassLayout::new` initializes `instance_size_bytes` to `8`, and all instance field byte offsets begin at offset `8` or greater (`offset >= 8`). Subclasses inherit their superclass's `field_offsets`, `reference_field_offsets`, `weak_field_offsets`, `vtable_methods`, `method_slots`, `itable_methods`, and `field_types`, appending their own fields starting at `super_layout.instance_size_bytes` so base-class field offsets remain invariant under polymorphic upcasting.

> [!IMPORTANT]
> Fields of type `std.string` are excluded from `reference_field_offsets` even though `std.string` is a reference type. Because `std.string` uses an internal byte buffer (`BlockTag::String`) managed by its own allocator rather than ARC object headers, Pass 2 distinguishes `is_reference_type()` from `is_gc_managed_reference_type()` so the runtime never emits `release_reference` on string fields.

## Field Byte Offset Computation (`offset >= 8`)

During Pass 2, `execute_pass2_type_hierarchy` initializes `current_field_offset = 8usize` for root classes and `current_field_offset = super_layout.instance_size_bytes` for derived classes. Before laying out each `ClassMember::Field`, it checks `class_layout.field_offsets.contains_key(field_name)` and emits `BindingError::DuplicateSymbol` (`E0202`) if a field name collides with an inherited or sibling field.

Each field's storage size is determined from the alias-unwrapped `Type`: `Type::Primitive(prim)` uses `prim.byte_size()`, `Type::Enum` occupies `4` bytes, and all reference, array, tuple, and function-pointer types occupy `8` bytes. The field is recorded in `field_offsets` at `current_field_offset`, and `current_field_offset` advances by `field_size.max(4)` so every field occupies at least a 4-byte slot. Once all fields are processed, `class_layout.instance_size_bytes` is set to the final `current_field_offset`.

Each field offset is also tagged in `field_types: HashMap<usize, u8>` with a numeric type tag (`1` for `Int8`, `2` for `UInt8`/`Char`, `3` for `Int16`, `4` for `UInt16`, `5` for `Int32`/`Enum`, `6` for `UInt32`, `7` for `Int64`, `8` for `UInt64`, `9` for `Float32`, `10` for `Float64`, `11` for `Bool`, `12` for `TuplePrimitive` and reference types, `0` for `Void`). If the field carries `Modifier::Weak`, Pass 2 verifies `unwrapped_field_type.is_reference_type()` (emitting `BindingError::InvalidWeakModifier`, `E0229`, otherwise) and appends `current_field_offset` to `weak_field_offsets`. Non-weak fields satisfying `is_gc_managed_reference_type()` are appended to `reference_field_offsets` for deterministic ARC destruction.

## VTable and ITable Slot Assignment

Every class and interface receives a sequential `vtable_id: u32` allocated from `next_vtable_id` (starting at `1`), with subclasses recording their parent's identifier in `base_vtable_id: Option<u32>`. Non-static class methods and operator overloads are assigned deterministic indices in `vtable_methods: Vec<SymbolId>` and indexed in `method_slots: HashMap<String, usize>` under three keys: the mangled signature (`"{method_name}({param_sig})"`), the arity key (`"{method_name}/{arity}"`), and the bare `method_name` (if not already present).

When a derived class overrides an inherited method whose `name` and `symbol_type` match an existing slot in `vtable_methods`, Pass 2 replaces that slot's `SymbolId` in place with the overriding method's `SymbolId` and updates any matching entries in `itable_methods`, preserving constant-time O(1) virtual dispatch offsets across the inheritance hierarchy. New virtual or non-static methods that do not override a base slot are appended to `vtable_methods`. After all methods are processed, Pass 2 builds `itable_methods: HashMap<String, Vec<SymbolId>>` for each implemented interface (including transitive `super_interfaces`), mapping both the qualified and simple interface names to the ordered list of concrete `SymbolId`s resolved from `class_layout.method_slots`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview of the semantic binder subsystem.
- [Type Hierarchy](type_hierarchy.md) — Drives topological `ClassLayout` construction during Pass 2.
- [Class Declaration](../../../language/statements/declarations/class.md) — Defines the language-level class, field, and method semantics lowered into `ClassLayout`.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents `E0202` and `E0229` diagnostics emitted during field layout.

### Used By / Referenced From
- [Binder Index](README.md) — Stores `layouts: HashMap<SymbolId, ClassLayout>` inside `BindingArtifacts`.
- [Type Checking](type_checking.md) — Updates `layouts` when monomorphizing generic classes on demand in Pass 3.
- [Emitter Index](../emitter/README.md) — Reads `instance_size_bytes`, `field_offsets`, `reference_field_offsets`, `vtable_methods`, and `itable_methods` when emitting bytecode.
