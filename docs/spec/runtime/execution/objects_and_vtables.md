# Object VTables & Interface ITables

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/objects/`](../../../../crates/solix-runtime/src/objects/), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

All reference-counted heap entities manipulated by Solix bytecode—class instances (`ObjectInstance`), dynamic arrays (`ArrayInstance`), heterogeneous tuples (`TupleInstance`), and captured function environments (`Closure`)—share a uniform 8-byte payload header immediately following the 8-byte ARC `BlockHeader` in `VirtualHeap`. Separating the 8-byte memory-management header from the 8-byte type-specific payload header lets the [Memory Subsystem](../memory/object_layout.md) manage reference counts and cycle collection uniformly while execution instructions index fields, elements, and dispatch tables at fixed offsets.

Virtual and interface method dispatch avoids runtime symbol hashing by indexing pre-relocated flat tables in `RuntimeContext`: `flat_vtables[vtable_id][slot]` for single-inheritance virtual calls (`CallVirtual`) and `flat_itables[vtable_id][iface_id][slot]` for interface dispatch (`CallInterface`). When a `CallVirtual` site consistently observes a single receiver `vtable_id`, [Inline Quickening](quickening.md) rewrites it to `CallVirtualDirect` backed by a `MonomorphicCallSite` cache entry.

> [!IMPORTANT]
> `crates/solix-runtime/src/objects/` enforces `#![forbid(unsafe_code)]`, exporting the canonical 8-byte header constants (`OBJECT_HEADER_PAYLOAD_SIZE`, `ARRAY_HEADER_PAYLOAD_SIZE`, `TUPLE_HEADER_PAYLOAD_SIZE`, `CLOSURE_HEADER_PAYLOAD_SIZE`) and safe `vtable.rs` lookup helpers (`resolve_virtual_method`, `resolve_interface_method`). Hot-path heap reads in `vm/fast.rs` validate non-null `Value::Ref(addr)` operands before dereferencing.

## 1. `ObjectInstance` Layout & Field Access

When `AllocObject` or `AllocObjectExtern` instantiates a class, `VirtualHeap` allocates at least `8` bytes (`OBJECT_HEADER_PAYLOAD_SIZE`) tagged as `BlockTag::ObjectPod` (when `FLAG_POD` is set for Plain-Old-Data classes without reference fields) or `BlockTag::Object` (when the instance may hold ARC-managed references). Offset `+0` of the payload stores the 32-bit `vtable_id`, followed by 4 reserved header bytes, with instance fields beginning at offset `+8`.

Field loads and stores execute via `GetField`/`SetField` or typed fast-path opcodes (`GetFieldI32`, `GetFieldF64`, `SetFieldI32`, `SetFieldF64`). On `GetField`/`SetField`, the `Flags` byte encodes `(field_tag << 1)` alongside `FLAG_WEAK` (`0x01`) and `FLAG_MOVE` (`0x80`): integer and float tags read or write 32-bit or 64-bit words directly in `VirtualHeap::buffer`, whereas reference fields (`field_tag == 12`) decode NaN-boxed `Value::Ref`/`Value::Null` values and maintain ARC strong or weak reference counts unless `FLAG_MOVE` transfers ownership directly from the source register. Dereferencing `Value::Null` or `Value::Ref(0)` traps immediately with `R0005` (`NullReferenceAccess`).

## 2. Virtual Method Tables (`vtable`) & Interface Tables (`itable`)

At load time, `RuntimeContext` flattens each `CompiledClass`'s single-inheritance method table into `flat_vtables[vtable_id]` and its implemented interface method tables into `flat_itables[vtable_id][iface_id]`. For `CallVirtual`, the VM reads `vtable_id` from `+0` of the receiver object (`arg_base + 0`), masks the slot index with `0x7FFF`, and looks up `flat_vtables[vtable_id][slot]` to obtain the global `function_id`. For `CallInterface`, `call_target()` encodes `(iface_id << 8) | slot`; if `iface_id != 0`, the VM indexes `flat_itables[vtable_id][iface_id][slot]`, falling back on miss to `resolve_interface_slot_slow` (which mirrors `vtable.rs::resolve_interface_method` and can fall back to `vtable.get(slot)`).

Runtime type checks (`Instanceof` and `CastCheck`) invoke `VirtualMachine::is_instance_of(current_vtable_id, target_vtable_id)`, which walks the parent `vtable_id` chain until it matches `target_vtable_id` or reaches the root. A failing `CastCheck` raises `R0006` (`InvalidCast`), while missing vtable or interface slots raise `R0007` (`FunctionNotFound`).

## 3. `ArrayInstance`, `TupleInstance`, `Closure` & `String` Byte Layouts

Every heap payload referenced by `Value::Ref(addr)` is preceded by its 8-byte ARC [`BlockHeader`](../memory/object_layout.md) at `[-8..0)`. Aggregate payloads (`ObjectInstance`, `ArrayInstance`, `TupleInstance`, `Closure`) open with an 8-byte type header at `[+0..+8)` and place their body at `+8..`, while `String` stores UTF-8 bytes directly from `+0`:

```text
Offset:  -8              -4               0               +4              +8              +16             +24
        +----------------+----------------+----------------+----------------+-------------------------------...
Object  |  size (u32)    | tag_and_ref    | vtable_id (u32)| reserved (u32) | instance fields (+8..)
        +----------------+----------------+----------------+--+-----+--+----+-------------------------------...
ArrayRef|  size (u32)    | tag_and_ref    |  length (u32)  |es| vt  |tt| elements (+8 .. +8 + len*es)
        +----------------+----------------+----------------+--+-----+--+----+----------------+----------------+
Tuple   |  size (u32)    | tag_and_ref    |  length (u32)  | stride = 16    | slot[0].tag(8B)| slot[0].val(8B)| ...
        +----------------+----------------+----------------+----------------+----------------+----------------+
Closure |  size (u32)    | tag_and_ref    | function_id    | capture_count  | cap[0].tag(8B) | cap[0].val(8B) | ...
        +----------------+----------------+----------------+----------------+----------------+----------------+
String  | byte_len (u32) | tag_and_ref    | UTF-8 bytes directly at +0 .. +byte_len (no 8B payload header)
        +----------------+----------------+-----------------------------------------------------------------...
         ArrayRef +4..+8: es = elem_size (u8 @ +4), vt = elem vtable_id (u16 @ +5..+7), tt = elem_type_tag (u8 @ +7)
```

**`ArrayInstance` (`ARRAY_HEADER_PAYLOAD_SIZE = 8`):** `AllocArray` allocates `8 + length * elem_size` bytes on `VirtualHeap` using `BlockTag::ArrayRef` (alongside the typed primitive array block tags `BlockTag::ArrayU8`, `BlockTag::ArrayI32`, `BlockTag::ArrayI64`, and `BlockTag::ArrayF64` defined in `layout.rs`). Offset `+0` holds the 32-bit element count (read by `ArrayLength`), `+4` stores `elem_size`, `+5..+7` stores the element `vtable_id` for reference arrays, and `+7` stores `elem_type_tag` (for example, tag `13` for `String` reference arrays). `GetArray` and `SetArray` verify `0 <= index < length`, trapping with `R0004` (`IndexOutOfBounds`) on out-of-range indices and `R0027` (`ArrayStoreMismatch`) on incompatible reference stores.

**`TupleInstance` (`TUPLE_HEADER_PAYLOAD_SIZE = 8`):** `AllocTuple` allocates a `BlockTag::Tuple` payload with a 4-byte length (`+0`) and 4-byte slot stride (`+4`, set to `16`), followed by 16-byte `(tag: u64, payload: u64)` tagged slots accessed by `GetTuple`, traced by the cycle collector, and checked dynamically via `TupleInstanceof`.

**`Closure` (`CLOSURE_HEADER_PAYLOAD_SIZE = 8`):** `PackClosure` allocates an 8-byte header storing the target `function_id` (`u32`) at `+0` and `capture_count` (`u32`) at `+4`, followed by the captured `Value`s from `arg_base..arg_base + arg_count`. When `CallCallable` invokes a `Value::Ref(closure_addr)`, it reads `function_id` from `+0` and records `NonZeroU32::new(closure_addr)` in [CallFrame::active_closure](call_frames.md), allowing the callee's `UnpackCaptures` instruction to materialize captured variables into its local register window. Invoking a non-callable value traps with `R0017` (`TypeMismatch`).

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem overview.
- [VM ISA](isa.md) — Object, array, tuple, closure, and dispatch opcodes (`0x61`–`0x91`, `0xA0`–`0xA4`).
- [Call Frames](call_frames.md) — Stores `active_closure` for `Closure` invocations.
- [Inline Quickening](quickening.md) — Monomorphic inline caching for `CallVirtual` -> `CallVirtualDirect`.
- [Object Layout](../memory/object_layout.md) — ARC `BlockHeader` preceding every payload header.
- [Runtime Traps](../errors/runtime_traps.md) — `R0004`, `R0005`, `R0006`, `R0007`, `R0017`, and `R0027` traps.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Value Model](value_model.md) — `Value::Ref(addr)` pointers targeting heap payloads.
- [Interface Declaration](../../language/statements/declarations/interface.md) — Language-level interface contracts dispatched via `itable`.
