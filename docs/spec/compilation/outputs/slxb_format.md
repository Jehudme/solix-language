# `.slxb` Bytecode Container Format (`SLXB` v1.5)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/binary.rs`](../../../../crates/solix-common/src/bytecode/binary.rs) |
| **Last Verified** | `2026-12-23` |

## Summary

The `.slxb` container format is Solix's self-describing binary artifact for both standalone executables (`kind: executable`) and reusable libraries (`kind: library`). Implemented by `BinaryProgram` in [`crates/solix-common/src/bytecode/binary.rs`](../../../../crates/solix-common/src/bytecode/binary.rs), it serializes all static storage requirements, deduplicated literal constants, class object layouts, register-based bytecode functions, package manifests, and optional pre-parsed API ASTs into a single little-endian byte stream.

Solix enforces strict structural invariants on `.slxb` containers so that both the [Runtime Binary Loader](../../runtime/loader/binary_loader.md) and compiler dependency ingestion can process binaries safely under `#![forbid(unsafe_code)]`. Every variable-length section is prefixed by a `u32` count or byte length, every boolean or option discriminant is restricted to `0x00` or `0x01`, and `ByteReader` validates remaining stream capacity before allocating vectors. During deserialization, `BinaryProgram::from_bytes` and `BinaryProgram::from_bytes_manifest_only` compute the container's cryptographic SHA-256 digest in a single pass over the raw input bytes and cache it in `content_sha256`.

> [!NOTE]
> Downstream dependency resolution and IDE services use `BinaryProgram::from_bytes_manifest_only` to skip Sections 2–5 without allocating constant pools, classes, or instruction vectors, jumping directly to Section 6 (`ExportManifest`) and Section 7 ([`SLXAST01`](slxast_metadata.md)). All 140 active ISA opcodes in `OpCode` are roundtrip-verified against `.slxb` serialization in `bytecode_tests.rs`.

## Container Header & Version Flags

Every `.slxb` stream opens with Section 1 (the Header), beginning with the 4-byte ASCII magic identifier `b"SLXB"` (`MAGIC`), followed by `version_major` (`u16` LE, `VERSION_MAJOR = 1`), `version_minor` (`u16` LE, `VERSION_MINOR = 5`), a 32-bit `flags` bitmask (`u32` LE), and, for `version_minor >= 2`, the 6-byte `compiler_version` (`(u16, u16, u16)` LE `(major, minor, patch)`). When deserializing, `BinaryProgram` rejects any container whose `version_major != 1` or `version_minor > 5` with `EmissionError::UnsupportedVersion` (`E0306`), while preserving backwards compatibility with v1.0, v1.1, v1.2, v1.3, and v1.4 binaries (`compiler_version` defaults to `(0, 0, 0)` for `< 1.2`; `attr_flags` defaults to `0` and Section 8 is omitted for `< 1.3`; `AttributeRecord::type_args` defaults to `[]` for `< 1.4`; `< 1.5` omit `AttributeTargetKind::Block = 7`). Binaries with `compiler_version` exceeding `BinaryProgram::current_compiler_version()` fail `check_compiler_compatibility()` with `EmissionError::IncompatibleCompilerVersion` (`E0335`).

In Section 8 (`AttributeMetadataTable`), block-level attributes (`AttributeTargetKind::Block = 7`) record `target_id = enclosing func_id`, `target_symbol = enclosing function symbol`, `member_index = per-function block ordinal`, and `member_name = "{start_pc}..{end_pc}"` reflecting exact post-optimization instruction bounds remapped through `old_pc_to_new_pc`.

Three normative flag bits are defined in the `flags` bitmask: `FLAG_KIND_LIBRARY` (`1 << 0`) marks the binary as a `TargetKind::Library` module rather than a `TargetKind::Executable`, `FLAG_HAS_EXPORT_AST` (`1 << 1`) indicates that Section 7 carries embedded `SLXAST01` or serialized `ProgramAst` bytes for downstream package imports, and `FLAG_HAS_ATTRIBUTES` (`1 << 2`) indicates that Section 8 carries an `AttributeMetadataTable` JSON blob. Calling `BinaryProgram::set_target_kind` synchronizes `FLAG_KIND_LIBRARY` in `flags` with `export_manifest.target_kind`.

Following `flags`, the header encodes two optional entry-point descriptors and the static memory reservation:

| Offset / Region | Encoding | Field | Description |
| :--- | :--- | :--- | :--- |
| `0..4` | `[u8; 4]` | `magic` | ASCII magic bytes `b"SLXB"` (`MAGIC`); mismatch emits `E0305`. |
| `4..6` | `u16` LE | `version_major` | Major container version (`VERSION_MAJOR = 1`); `!= 1` emits `E0306`. |
| `6..8` | `u16` LE | `version_minor` | Minor container version (`VERSION_MINOR = 4`; `0`–`3` accepted for v1.0–v1.3 compat); `> 4` emits `E0306`. |
| `8..12` | `u32` LE | `flags` | Bitmask: `1 << 0` (`FLAG_KIND_LIBRARY`), `1 << 1` (`FLAG_HAS_EXPORT_AST`), `1 << 2` (`FLAG_HAS_ATTRIBUTES`), `1 << 3` (`FLAG_THREAD_MODE_FIBER`). |
| `12..18` (`v1.2+`) | `3 x u16` LE | `compiler_version` | Producing compiler `(major, minor, patch)`; `> current` fails `check_compiler_compatibility()` (`E0335`). |
| `12..` (1 or 5B) | `u8` + optional `u32` LE | `entry_point_id` | Presence tag (`0` = `None`, `1` = `Some`) followed by function table index when `1`. |
| Variable (1B or 5+len) | `u8` + optional `string` | `entry_point_symbol` | Presence tag (`0`/`1`) followed by `u32` LE byte length + UTF-8 symbol bytes when `1`. |
| Trailing 4B | `u32` LE | `static_space_size` | Total number of static variable slots reserved by this compilation unit. |

## Binary Sections Wire Layout (Sections 2–8)

All multi-byte integers in `.slxb` are encoded in little-endian byte order, and all strings use `write_checked_string` (`u32` LE byte length followed by raw UTF-8 bytes). Section counts and byte lengths are checked via `checked_u32_len` so that any count exceeding `u32::MAX` fails serialization with `EmissionError::CorruptBinaryContainer` (`E0309`).

| Section | Name | Wire Contents |
| :--- | :--- | :--- |
| **1** | Header | `MAGIC` (`"SLXB"`), `version_major` (`u16`), `version_minor` (`u16`), `flags` (`u32`), optional `entry_point_id` (`u8` + `u32`), optional `entry_point_symbol` (`u8` + string), `static_space_size` (`u32`). |
| **2** | Static Symbols Map | `count` (`u32`), followed by `count` pairs of `(symbol: string, slot: u32)`. |
| **3** | Constant Pool | `count` (`u32`), followed by `count` tagged literals (`1` = `i64`, `2` = `f64` raw `u64` bits, `3` = UTF-8 `string`). |
| **4** | Classes | `count` (`u32`), followed by `CompiledClass` records containing `vtable_id`, `base_vtable_id`, `instance_size`, reference/weak offsets, `vtable`, `itable`, `destructor_id`, `field_types`, and `field_names`. |
| **5** | Functions | `count` (`u32`), followed by `CompiledFunction` records containing instructions, reference registers, exception handlers, source maps, local variable debug info, JSON type descriptors, and v1.1 `jit_mode`. |
| **6** | Metadata & Export Manifest | `package_name` (string), `package_version` (string), `package_description` (string), `manifest_len` (`u32`), and UTF-8 JSON bytes of `ExportManifest`. |
| **7** | Exported AST | `ast_len` (`u32`), followed by raw `exported_ast_bytes` (`SLXAST01` or bincode `ProgramAst`). |
| **8** | Attribute Metadata *(v1.3+)* | Present when `flags & FLAG_HAS_ATTRIBUTES != 0`: `attr_len` (`u32`), followed by UTF-8 JSON bytes of `AttributeMetadataTable`. |

In Section 3, `ConstantPool` deduplicates `Int64(i64)`, `Float64(u64)`, and `String(String)` entries on insertion and enforces a strict `u16::MAX` (`65,535`) entry ceiling so every constant index fits in 16-bit instruction operands; exceeding this ceiling returns `EmissionError::ConstantPoolOverflow` (`E0301`). Floating-point constants are stored as raw `u64` IEEE-754 bit patterns (`f64::to_bits`) to guarantee bit-exact reproducibility across platforms.

In Section 4, a leading `class_len` (`u32` LE) precedes `class_len` sequential `CompiledClass` records:

| Order | Field | Wire Encoding | Constraints / Notes |
| :---: | :--- | :--- | :--- |
| 1 | `symbol` | `string` (`u32` LE len + UTF-8) | Qualified class symbol name. |
| 2 | `vtable_id` | `u32` LE | Unique sequential class VTable identifier. |
| 3 | `base_vtable_id` | `u8` (`0`/`1`) + optional `u32` LE | Present (`1`) when extending a superclass. |
| 4 | `instance_size` | `u64` LE | Heap allocation size in bytes (`<= MAX_INSTANCE_SIZE_BYTES`, 64 MiB). |
| 5 | `reference_field_offsets` | `u32` LE count + `[u64 LE]` | Strong ARC-managed field offsets (`>= 8`). |
| 6 | `weak_field_offsets` | `u32` LE count + `[u64 LE]` | Weak reference field offsets. |
| 7 | `vtable` | `u32` LE count + `[u32 LE]` | Function table indices for virtual dispatch slots. |
| 8 | `itable` | `u32` LE count + `[(iface_id: u32, len: u32, [u32])]` | Interface dispatch mappings per implemented interface. |
| 9 | `destructor_id` | `u8` (`0`/`1`) + optional `u32` LE | Optional destructor function index (`~ClassName()`). |
| 10 | `field_types` | `u32` LE count + `[(offset: u64, tag: u8)]` | Byte offset to primitive/reference type tag (`0`–`12`). |
| 11 | `field_names` | `u32` LE count + `[(offset: u64, name: string, type_name: string)]` | Reflection/debug metadata per instance field. |

In Section 5, a leading `func_len` (`u32` LE) precedes `func_len` sequential `CompiledFunction` records:

| Order | Field | Wire Encoding | Constraints / Notes |
| :---: | :--- | :--- | :--- |
| 1 | `symbol` | `string` (`u32` LE len + UTF-8) | Qualified function/method symbol (see [Symbol Schema](slxb_symbols.md)). |
| 2 | `source_id` | `u16` LE | Originating compilation source buffer index. |
| 3 | `param_count` | `u16` LE | Declared argument register count. |
| 4 | `num_registers` | `u16` LE | Total virtual register frame size. |
| 5 | `static_base_offset` | `u32` LE | Base offset into the runtime static storage table. |
| 6 | `instructions` | `u32` LE count + `[u64 LE]` | 8-byte little-endian VM `Instruction` words ([Runtime VM ISA](../../runtime/execution/isa.md)). |
| 7 | `reference_registers` | `u32` LE count + `[u16 LE]` | Register indices holding ARC-tracked references. |
| 8 | `exception_handlers` | `u32` LE count + `[Handler]` | Per entry: `try_start_pc` (`u32`), `try_end_pc` (`u32`), `catch_type_symbol` (`u8` + opt `string`), `catch_reg` (`u16`), `handler_pc` (`u32`), `finally_pc` (`u8` + opt `u32`), `try_ref_regs` (`u32` count + `[u16]`). |
| 9 | `source_map` | `u32` LE count + `[SourceMapEntry]` | Per entry: `instruction_pc` (`u32`), `span.id` (`u16`), `span.start` (`u32`), `span.end` (`u32`), `line` (`u32`), `column` (`u32`). |
| 10 | `local_variables` | `u32` LE count + `[LocalVar]` | Per entry: `register` (`u16`), `name` (`string`), `type_name` (`string`), `var_type` (`string`, UTF-8 JSON), `start_pc` (`u32`), `end_pc` (`u32`), `is_parameter` (`u8`). |
| 11 | `is_public` | `u8` (`0`/`1`) | Exported symbol visibility flag. |
| 12 | `return_type` | `string` (UTF-8 JSON) | `serde_json`-serialized `solix_common::Type` descriptor. |
| 13 | `parameter_types` | `u32` LE count + `[string (UTF-8 JSON)]` | Ordered list of `serde_json`-serialized parameter `Type` descriptors. |
| 14 | `jit_mode` *(v1.1+)* | `u8` (`0` = `Off`, `1` = `Tiered`, `2` = `Eager`) | Emitted only when `version_minor >= 1`; v1.0 containers default to `JitMode::Tiered`. |
| 15 | `attr_flags` *(v1.3+)* | `u32` LE | Emitted only when `version_minor >= 3`; bitmask of `ATTR_FLAG_*` bits (`0` for `< 1.3`). |

Section 6 serializes `package_name`, `package_version`, and `package_description`, then fills any unset `ExportManifest` fields (`entry_point`, `build_profile`, `native_library_checksums`, `dynamic_libraries`) from the `BinaryProgram` before writing the `ExportManifest` as a `u32`-length-prefixed JSON blob. Section 7 writes `u32`-length-prefixed `exported_ast_bytes` from `BinaryProgram::exported_ast_bytes` (falling back to `export_manifest.exported_ast_bytes` if empty).

## Bounds-Checked Deserialization & Manifest-Only Path

`ByteReader` guards every read and skip operation against truncated streams and adversarial length prefixes. Before allocating any `Vec`, `ByteReader::checked_capacity` multiplies the declared element count by the minimum byte size per element (`saturating_mul`) and verifies that `required_min <= remaining`, returning `EmissionError::UnexpectedEof` (`E0307`) if the stream is too short and capping initial vector pre-allocation at `4096` elements. All boolean/option tags must equal `0` or `1`, all strings must be valid UTF-8, and `instance_size` / field offsets must not exceed `MAX_INSTANCE_SIZE_BYTES` (`67,108,864` bytes).

When callers only need package identity, dependency metadata, or API headers, such as `solix check`, `solix lsp`, or dependency ingestion, `BinaryProgram::from_bytes_manifest_only` validates the Header and then skips Sections 2–5 in-place using `skip_bytes` and `skip_string` without allocating `static_symbols_map`, `constant_pool`, `classes`, or `functions`, decoding only Sections 6 and 7.

## Content SHA-256 Computation & Caching

Both `BinaryProgram::from_bytes` and `BinaryProgram::from_bytes_manifest_only` compute `sha256_hex(bytes)` once over the full `.slxb` byte slice and store the 64-character lowercase hexadecimal digest in the `#[serde(skip)]` field `content_sha256`. Calling `BinaryProgram::compute_sha256` returns this cached digest in $O(1)$ time when non-empty, avoiding redundant re-serialization; if `content_sha256` is empty (such as on a newly emitted in-memory `BinaryProgram`), `compute_sha256` serializes `self.to_bytes()` and hashes the resulting buffer.

> [!IMPORTANT]
> If an in-memory `BinaryProgram` is mutated after deserialization, callers **MUST** invoke `compute_fresh_sha256` rather than `compute_sha256` so the digest reflects the updated `to_bytes()` output rather than the stale cached `content_sha256`.

`BinaryProgram::sha256_prefix_16` truncates the digest returned by `compute_sha256` to 16 hexadecimal characters via `symbols::sha256_prefix_16`, supplying the content-addressed hash tag used in [external symbol mangling](slxb_symbols.md).

## Emitted Diagnostics

| Diagnostic Code | `EmissionError` Variant | Trigger Condition |
| :--- | :--- | :--- |
| `E0301` | `ConstantPoolOverflow` | `ConstantPool` reaches `u16::MAX` (`65,535`) entries during emission. |
| `E0305` | `InvalidMagic` | Leading 4 bytes of the input stream do not match `b"SLXB"`. |
| `E0306` | `UnsupportedVersion` | `version_major != 1` or `version_minor > 5` in the container header. |
| `E0307` | `UnexpectedEof` | Input stream ends prematurely or `checked_capacity` exceeds remaining bytes. |
| `E0308` | `InvalidOpcode` | An instruction word carries an unrecognized opcode byte. |
| `E0309` | `CorruptBinaryContainer` | Unknown constant tag, invalid boolean byte, invalid `jit_mode`, `u32` overflow, size > 64 MiB, or invalid UTF-8. |
| `E0313` | `MalformedExportManifest` | Section 6 `ExportManifest` JSON fails `serde_json::from_slice` parsing. |

---

## References

### Uses / Redirects To
- [Outputs Index](README.md): Parent category overview indexing all compiler output specifications.
- [Content-Addressed Symbol & External Name Schema](slxb_symbols.md): Specifies how symbols stored in Sections 2, 4, and 5 are qualified and content-addressed using `sha256_prefix_16`.
- [`.slxast` Embedded Library API Metadata (`SLXAST01`)](slxast_metadata.md): Documents the internal structure of Section 6 `ExportManifest` and Section 7 `exported_ast_bytes`.
- [Runtime VM ISA](../../runtime/execution/isa.md): Defines the 8-byte instruction word encodings serialized in Section 5 function chunks.

### Used By / Referenced From
- [Outputs Index](README.md): Indexes this container specification as the primary binary output format.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md): Deserializes `.slxb` containers and enforces `SLXB` v1.0/v1.1 structural invariants before execution.
- [Attribute Annotations](../../language/attributes/README.md): Defines the declarative attribute syntax, retention semantics, and metadata serialized in Section 8.
- [Toolchain Info Command](../../toolchain/commands/info.md): Inspects `.slxb` headers, flags, checksums, and embedded manifests.
