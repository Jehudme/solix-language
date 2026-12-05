# 8-Byte `BlockHeader` & Object Memory Layout

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/memory/layout.rs`](../../../../crates/solix-runtime/src/memory/layout.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Every dynamic allocation inside [`VirtualHeap`](virtual_heap.md) conforms to a uniform 8-byte aligned layout preceded by an 8-byte `BlockHeader` (`HEADER_SIZE = 8`, `ALIGNMENT = 8`). Packing size, type classification, cycle-collector color, and strong reference count into a single 64-bit little-endian header minimizes per-object memory overhead while allowing both the Rust interpreter and Cranelift JIT to inspect or update reference counts in a single aligned memory access.

The upper 32-bit word of `BlockHeader` (`tag_and_ref`) bit-packs three distinct fields: a 4-bit `BlockTag` (bits `28..32`), a 2-bit Bacon-Rajan `GcColor` (bits `26..28`), and a 26-bit strong `ref_count` (bits `0..26`), capped at `MAX_REF_COUNT = 0x03FF_FFFF` (`67,108,863`). Reserving `MAX_REF_COUNT` as an immortal sentinel lets constant-pool strings interned at VM startup share the exact same `BlockHeader` format as mutable guest objects without ever being freed or traced for cycles.

> [!NOTE]
> Non-owning `weak` references do not consume a bit inside `BlockHeader`. Instead, weak field semantics are encoded at compile time via `FLAG_WEAK` (`1`) on field-access instructions and validated at runtime by `VirtualHeap::weak_tracker` as detailed in [Deterministic ARC](arc.md).

## Exact 64-Bit `BlockHeader` Bit Layout

`BlockHeader` serializes to and from `[u8; 8]` in little-endian byte order via `BlockHeader::to_bytes` and `BlockHeader::from_bytes`. The 32-bit `size` field occupies bytes `0..4`, storing the requested payload capacity in bytes (or element count for certain array views), while the 32-bit `tag_and_ref` word occupies bytes `4..8`. Total physical block consumption in `VirtualHeap` is always `HEADER_SIZE + align_up(size as usize).max(ALIGNMENT)`, guaranteeing that every adjacent block header and every 64-bit payload slot remains 8-byte aligned.

```text
Byte Offset:  0               3 4               7
             +-----------------+-----------------+
             |   size (u32)    | tag_and_ref(u32)|
             +-----------------+-----------------+

Bit Layout of tag_and_ref (bytes 4..8, little-endian u32):
  31      28 27  26 25                                        0
 +----------+------+-------------------------------------------+
 | BlockTag |Color |               ref_count                   |
 | (4 bits) |(2 b) |               (26 bits)                   |
 +----------+------+-------------------------------------------+
  bits 28..32 26..28              bits 0..26
```

`BlockHeader::inc_ref` and `BlockHeader::dec_ref` enforce the `MAX_REF_COUNT` (`0x03FF_FFFF`) immortal boundary. When `ref_count == MAX_REF_COUNT`, both `inc_ref` and `dec_ref` return `MAX_REF_COUNT` unchanged, ensuring immortal allocations can never be released or collected. For mortal blocks, `inc_ref` rejects increments when `ref_count >= MAX_REF_COUNT - 1` by returning `RuntimeError::TypeMismatch` so a mortal counter can never silently overflow into the immortal sentinel.

## `BlockTag` Classification & Reference Eligibility

The 4-bit `BlockTag` nibble (`0x00`..`0x0A`) classifies the payload layout so the [deallocator](deallocator.md), [ARC release worklist](arc.md), and [cycle collector](cycle_collector.md) know whether a block can hold outgoing heap references without inspecting external metadata for primitive buffers. Only four tags return `true` from `can_contain_references(tag)`: `BlockTag::Object`, `BlockTag::ArrayRef`, `BlockTag::Tuple`, and `BlockTag::Closure`.

| Tag Value | Variant | Reference-Bearing | Payload Structure |
| :--- | :--- | :--- | :--- |
| `0x00` | `BlockTag::Raw` | No | Unformatted raw bytes or freed dead block marker |
| `0x01` | `BlockTag::Object` | Yes | 32-bit `vtable_id` followed by class instance fields |
| `0x02` | `BlockTag::ArrayU8` | No | Homogeneous `uint8[]` byte array |
| `0x03` | `BlockTag::ArrayI32` | No | Homogeneous `int32[]` integer array |
| `0x04` | `BlockTag::ArrayI64` | No | Homogeneous `int64[]` integer array |
| `0x05` | `BlockTag::ArrayF64` | No | Homogeneous `float64[]` float array |
| `0x06` | `BlockTag::ArrayRef` | Yes | Length/metadata header followed by 8-byte reference slots |
| `0x07` | `BlockTag::Tuple` | Yes | Element count header followed by 16-byte `(tag, payload)` pairs |
| `0x08` | `BlockTag::Closure` | Yes | Function ID + capture count followed by 16-byte `(tag, payload)` pairs |
| `0x09` | `BlockTag::String` | No | Immutable UTF-8 byte sequence (`size` = byte length) |
| `0x0A` | `BlockTag::ObjectPod` | No | Plain-Old-Data object instance with no destructors or reference fields |

`BlockTag::ObjectPod` enables a critical fast path in `release_reference`: because POD objects are statically guaranteed to have neither reference fields nor a `~ClassName()` destructor, reaching `ref_count == 0` invokes `VirtualHeap::deallocate_pod_fast` immediately without consulting class metadata or pushing onto `release_worklist`.

## Unified Heap Block Byte Layouts (`-8..0` Header + Payload)

Every `Value::Ref(addr)` points to byte offset `+0` (the start of the payload), with its 8-byte `BlockHeader` immediately preceding at `[-8..0)`. Aggregate heap types (`Object`/`ObjectPod`, `ArrayRef`, `Tuple`, `Closure`) open with an 8-byte payload header (`[+0..+8)`) followed by their body at `+8..`, whereas `String` stores immutable UTF-8 bytes directly at `+0..+size`:

```text
Offset (from payload_addr):
         -8              -4               0               +4              +8              +16             +24
        +----------------+----------------+----------------+----------------+-------------------------------...
Object  |  size (u32)    | tag_and_ref    | vtable_id (u32)| reserved (u32) | instance fields (+8..+size)
(0x01/A)|  (>= 8 bytes)  | (0x01 or 0x0A) |                |      (0)       | (scalars & 64-bit Value::Ref)
        +----------------+----------------+----------------+----------------+-------------------------------...

        +----------------+----------------+----------------+--+-----+--+------------------------------------...
ArrayRef|  size (u32)    | tag_and_ref    |  length (u32)  |es| vt  |tt| elements (+8 .. +8 + len*elem_size)
(0x06)  | (8 + len*es)   |    (0x06)      | (elem count)   |+4|+5..7|+7| (8B Value::Ref slots for ref arrays)
        +----------------+----------------+----------------+--+-----+--+------------------------------------...
         es = elem_size (u8 @ +4), vt = elem vtable_id (u16 @ +5..+7), tt = elem_type_tag (u8 @ +7)

        +----------------+----------------+----------------+----------------+----------------+----------------+
Tuple   |  size (u32)    | tag_and_ref    |  length (u32)  |slot_stride(u32)| slot[0].tag    | slot[0].payload| ...
(0x07)  | (8 + len*16)   |    (0x07)      | (slot count)   |     (16)       | (u64 @ +8)     | (u64 @ +16)    |
        +----------------+----------------+----------------+----------------+----------------+----------------+
         Each tuple element occupies 16 bytes: [tag: u64 | payload: u64] at +8 + 16*i.

        +----------------+----------------+----------------+----------------+----------------+----------------+
Closure |  size (u32)    | tag_and_ref    |function_id(u32)|capture_cnt(u32)| cap[0].tag     | cap[0].payload | ...
(0x08)  | (8 + cnt*16)   |    (0x08)      | (lambda ID)    | (capture count)| (u64 @ +8)     | (u64 @ +16)    |
        +----------------+----------------+----------------+----------------+----------------+----------------+
         Each captured value occupies 16 bytes: [tag: u64 | payload: u64] at +8 + 16*i.

        +----------------+----------------+-----------------------------------------------------------------...
String  | byte_len (u32) | tag_and_ref    | UTF-8 bytes directly at +0 .. +byte_len (no 8B payload header;
(0x09)  |                | (0x09; MAX_RC) | padded to 8-byte ALIGNMENT boundary)
        +----------------+----------------+-----------------------------------------------------------------...
```

## `GcColor` Cycle-Collection States

Bits `26..28` of `tag_and_ref` store the 2-bit `GcColor` state used by the [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md). Freshly allocated blocks start in `GcColor::Black` (`0`), representing an active or non-suspect node. When a reference-bearing block is decremented to a non-zero `ref_count`, it transitions to `GcColor::Purple` (`3`) and is buffered as a candidate cycle root. During trial deletion, `MarkGray` paints traversed subgraphs `GcColor::Gray` (`1`), and `Scan` transitions surviving nodes back to `GcColor::Black` or confirmed cyclic garbage to `GcColor::White` (`2`) prior to destructor execution and reclamation.

> [!IMPORTANT]
> Any block tagged `BlockTag::Raw` with `ref_count == 0` represents a freed block awaiting reuse or coalescing; attempting to retain or dereference it traps with `NullReferenceAccess` or fails weak validation.

---

## References

### Uses / Redirects To
- [Virtual Heap (`VirtualHeap`)](virtual_heap.md) — Reads and writes `BlockHeader` bytes immediately preceding every dynamic payload address.
- [Deterministic Automatic Reference Counting (ARC)](arc.md) — Uses `ref_count`, `MAX_REF_COUNT`, and `BlockTag::ObjectPod` to drive immediate destruction and POD fast paths.
- [Synchronous Bacon-Rajan Cycle Collector](cycle_collector.md) — Mutates `GcColor` bits (`Black`, `Gray`, `White`, `Purple`) and calls `can_contain_references` during trial deletion.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `TypeMismatch` on reference-count overflow and `NullReferenceAccess` on freed `BlockTag::Raw` blocks.

### Used By / Referenced From
- [Memory & ARC Management Index](README.md) — Summarizes `BlockHeader` alignment and metadata tagging across the memory subsystem.
- [Objects & Vtables](../execution/objects_and_vtables.md) — Details the internal field layout of `BlockTag::Object` payloads following the 8-byte `BlockHeader`.
