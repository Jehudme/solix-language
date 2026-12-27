# 64-Bit Register VM Instruction Set Architecture (ISA)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/opcodes.rs`](../../../../crates/solix-common/src/bytecode/opcodes.rs), [`crates/solix-common/src/bytecode/instruction.rs`](../../../../crates/solix-common/src/bytecode/instruction.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix virtual machine executes a fixed-width 64-bit little-endian register instruction set (`Instruction(pub u64)`), replacing variable-length stack bytecode decoding with uniform 8-byte aligned words. Each instruction word packs an 8-bit `OpCode` byte (`0x00`–`0xEF`, spanning 139 active mnemonics) alongside 16-bit register indices, 32-bit immediates, signed branch offsets, or windowed call descriptors. Because every instruction has identical size, program counters (`pc`) index directly into `&[Instruction]` slices without variable-length decoding, and [Inline Quickening](quickening.md) can atomically overwrite a single 64-bit word in place without shifting downstream jump targets.

Instruction encoding and decoding live in `solix-common` under `#![forbid(unsafe_code)]`, ensuring that `.slxb` deserialization and disassembly share a single memory-safe representation with [Interpreter Dispatch](interpreter.md). The `OpCode::from_raw_u8` `const fn` table lookup maps every valid 8-bit discriminant to its typed `OpCode` variant without allocating, while `OpCode::from_u8` emits `EmissionError::InvalidOpcode` when an unrecognized byte is encountered during loading or verification.

> [!IMPORTANT]
> Every instruction word is serialized in little-endian byte order (`to_le_bytes` / `from_le_bytes`) and validated by the bytecode verifier prior to execution. Unrecognized opcode bytes or invalid operands trigger `R0010` (`InvalidOpCode`) or `R0026` (`InvalidOperand`) as specified in [Runtime Traps](../errors/runtime_traps.md).

Registers referenced by instruction operands are not global machine registers; they are 16-bit indices relative to the active [Call Frame](call_frames.md) window (`reg_base`), allowing each function up to `65,536` local registers. Value semantics stored in those registers follow the [Value Model](value_model.md), and field/call instructions carry compact flag bits (`FLAG_WEAK`, `FLAG_POD`, `FLAG_MOVE`) to guide ARC reference management and POD allocation without extra instructions.

## 1. Memory-Safety & Verification Boundary

Both `instruction.rs` and `opcodes.rs` (alongside `light_ast.rs` and `manifest.rs` for `.slxb` container metadata) reside in `crates/solix-common` with `#![forbid(unsafe_code)]`, guaranteeing that instruction construction (`format_a`, `format_b`, `format_b_signed`, `format_c`, `format_call`), bitfield extraction, and `Display` disassembly cannot introduce memory unsafety. Before any bytecode runs in `run_fast_trap`, the verifier validates that every `OpCode` byte is defined by `OpCode::from_raw_u8`, every register index falls within the function's declared `num_registers`, and every relative branch target lands within `[0, inst_len)`. These ahead-of-time guarantees allow the non-stepping interpreter loop to fetch `*inst_ptr.add(pc)` without per-instruction bounds checks.

## 2. Instruction Word Formats

Every `Instruction` is a `#[repr(transparent)]` wrapper around `u64`. The low byte (`bits 0..=7`) always holds the `OpCode`, while the remaining 56 bits are interpreted according to one of four canonical formats:

```text
Format A (3-Register Arithmetic, Logic, Fields & Arrays):
 63          48 47          32 31          16 15     8 7      0
+--------------+--------------+--------------+--------+--------+
|   Src2 (16)  |   Src1 (16)  |   Dst (16)   |Flags(8)| Op (8) |
+--------------+--------------+--------------+--------+--------+

Format B (Register + 32-Bit Immediate / Constant Pool Index):
 63                         32 31          16 15     8 7      0
+-----------------------------+--------------+--------+--------+
|        Imm32 (u32/i32)      |   Dst (16)   |Flags(8)| Op (8) |
+-----------------------------+--------------+--------+--------+

Format C (Conditional / Unconditional Branch with Signed PC Offset):
 63                         32 31          16 15     8 7      0
+-----------------------------+--------------+--------+--------+
|     SignedOffset (i32)      | CondReg (16) |Flags(8)| Op (8) |
+-----------------------------+--------------+--------+--------+

Format Call (Windowed Function, Virtual, Interface & Closure Calls):
 63   56 55          40 39          24 23           8 7      0
+-------+--------------+--------------+--------------+--------+
|ArgC(8)| ArgBase (16) | TargetId(16) | CallDst (16) | Op (8) |
+-------+--------------+--------------+--------------+--------+
```

**Format A** (`format_a`) encodes a 16-bit destination register (`dst()`, bits `16..=31`), a 16-bit first source register (`src1()`, bits `32..=47`), and a 16-bit second source register (`src2()`, bits `48..=63`), alongside an 8-bit `Flags` field (`flags()`, bits `8..=15`). Two fused 4-register superinstructions—`AddBandI32` and `MulAddF64`—repurpose the `Flags` byte (`bits 8..=15`) as an additional 8-bit register index (`r_dst, r_flags, r_src1, r_src2`) so four register operands fit within a single 64-bit word.

**Format B** (`format_b` and `format_b_signed`) pairs a 16-bit destination register (`dst()`) with a 32-bit payload (`imm32()` or `imm32_signed()`, bits `32..=63`). It is used for inline integer/boolean immediates (`LoadI32`, `LoadBool`), constant-pool indices (`LoadI64`, `LoadF64`, `LoadConst`, `AllocObjectExtern`), and static storage offsets (`GetStatic`, `SetStatic`, `GetStaticGlobal`, `GetStaticDirect`, `SetStaticGlobal`, `SetStaticDirect`).

**Format C** (`format_c`) pairs a 16-bit condition register (`cond_reg()`, bits `16..=31`) with a signed 32-bit PC-relative offset (`jump_offset()`, bits `32..=63`). Relative jumps (`Jump`, `JumpIfTrue`, `JumpIfFalse`) compute the target PC from `(pc - 1) + offset` after the fetch increment. Specialized compare-and-branch superinstructions such as `JumpIfLtI32` and `ForLoopI32` pack two register indices into `dst()`/`src1()` and a signed 16-bit offset into `src2()`.

**Format Call** (`format_call`) omits the `Flags` byte so that `call_dst()` (`bits 8..=23`), `call_target()` (`bits 24..=39`), `arg_base()` (`bits 40..=55`), and `arg_count()` (`bits 56..=63`) all fit in 64 bits. Arguments occupy the contiguous slice `arg_base .. arg_base + arg_count` in the caller's register window, and the callee's return value is written back to `call_dst`. For `CallVirtual`, bit 15 (`0x8000`) of `call_target()` marks a polymorphic call site that must not be quickened, while bits `0..=14` (`0x7FFF`) hold the vtable slot index. For `CallInterface`, `call_target()` packs `(iface_id << 8) | slot` with an 8-bit interface ID and 8-bit slot index.

### Instruction Flags Byte

Format A and Format B instructions carry an 8-bit `Flags` field (`Instruction::flags()`). Three named flag constants govern memory and ARC behavior:

| Constant | Bitmask | Meaning |
| :--- | :--- | :--- |
| `FLAG_WEAK` | `0x01` | Marks a non-owning weak reference load or store on object fields (`GetField`, `SetField`). |
| `FLAG_POD` | `0x02` | Marks an `AllocObject` instruction whose target class is Plain-Old-Data (`BlockTag::ObjectPod`). |
| `FLAG_MOVE` | `0x80` | Marks an ownership-transferring `SetField` store that nulls the source register and elides `IncRef` + `DecRef`. |

For `GetField` and `SetField`, the `Flags` byte also encodes `(field_tag << 1)` in bits `1..=6` (for example, `raw_flags == 10 | 12` for 32-bit integers, `14 | 16` for 64-bit integers, `20` for `float64`, and `24` for object references), enabling the fast interpreter to dispatch typed field accesses in a single jump-table match without reading class metadata on every access.

## 3. Active Opcode Classes (139 Opcodes)

The 140 active opcodes are partitioned into 13 functional groups across `0x00`–`0xEF`. Constants and register moves (`0x00`–`0x07`) initialize registers from inline immediates or the per-binary constant pool. Signed/floating arithmetic (`0x10`–`0x20`) and bitwise/unsigned arithmetic (`0x21`–`0x2B`) perform wrapping integer or IEEE-754 floating-point operations, trapping with `R0003` (`DivideByZero`) on zero divisors. Comparisons and boolean inversion (`0x30`–`0x4F`, `0xEE`) write `Value::Bool` results for signed, unsigned, float, boolean, string, and reference operands.

Control-flow opcodes (`0x50`–`0x53`) manage intra-function jumps and switch dispatch, while invocation and return opcodes (`0x60`–`0x69`) handle direct, virtual, interface, symbolic, callable, extern, and quickened native calls alongside frame returns and `Exit`. Object, array, tuple, and closure opcodes (`0x70`–`0x91`) allocate heap payloads and read or mutate fields, elements, and captured environments. Type reflection and conversion (`0xA0`–`0xA4`), exception throwing (`0xB0`), explicit ARC reference counting (`0xC0`–`0xC1`), and fused/quickened superinstructions (`0xD0`–`0xED`) complete the ISA.

> [!NOTE]
> Unassigned opcode bytes (such as `0x08`–`0x0F`, `0x2C`–`0x2F`, `0x7A`–`0x7F`, and `0xF0`–`0xFF`) are rejected by `OpCode::from_raw_u8` with `None` and never appear in valid `.slxb` binaries.

| Hex | Mnemonic | Display Name | Format | Semantics |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | `Nop` | `NOP` | A | No operation. |
| `0x01` | `Mov` | `MOV` | A | Copy register `src1` to `dst`. |
| `0x02` | `LoadI32` | `LOAD_I32` | B | Load signed 32-bit immediate into `dst`. |
| `0x03` | `LoadI64` | `LOAD_I64` | B | Load `int64` from constant pool `imm32` into `dst`. |
| `0x04` | `LoadF64` | `LOAD_F64` | B | Load `float64` from constant pool `imm32` into `dst`. |
| `0x05` | `LoadBool` | `LOAD_BOOL` | B | Load boolean (`imm32 != 0`) into `dst`. |
| `0x06` | `LoadNull` | `LOAD_NULL` | B | Load `Value::Null` into `dst`. |
| `0x07` | `LoadConst` | `LOAD_CONST` | B | Load cached constant pool entry `imm32` into `dst`. |
| `0x10` | `AddI32` | `ADD_I32` | A | `dst = src1.wrapping_add(src2)` (`int32`). |
| `0x11` | `AddI64` | `ADD_I64` | A | `dst = src1.wrapping_add(src2)` (`int64`). |
| `0x12` | `AddF64` | `ADD_F64` | A | `dst = src1 + src2` (`float64`). |
| `0x13` | `SubI32` | `SUB_I32` | A | `dst = src1.wrapping_sub(src2)` (`int32`). |
| `0x14` | `SubI64` | `SUB_I64` | A | `dst = src1.wrapping_sub(src2)` (`int64`). |
| `0x15` | `SubF64` | `SUB_F64` | A | `dst = src1 - src2` (`float64`). |
| `0x16` | `MulI32` | `MUL_I32` | A | `dst = src1.wrapping_mul(src2)` (`int32`). |
| `0x17` | `MulI64` | `MUL_I64` | A | `dst = src1.wrapping_mul(src2)` (`int64`). |
| `0x18` | `MulF64` | `MUL_F64` | A | `dst = src1 * src2` (`float64`). |
| `0x19` | `DivI32` | `DIV_I32` | A | Signed `int32` division; traps `R0003` on zero. |
| `0x1A` | `DivI64` | `DIV_I64` | A | Signed `int64` division; traps `R0003` on zero. |
| `0x1B` | `DivF64` | `DIV_F64` | A | IEEE-754 `float64` division. |
| `0x1C` | `ModI32` | `MOD_I32` | A | Signed `int32` remainder; traps `R0003` on zero. |
| `0x1D` | `ModI64` | `MOD_I64` | A | Signed `int64` remainder; traps `R0003` on zero. |
| `0x1E` | `NegI32` | `NEG_I32` | A | `dst = src1.wrapping_neg()` (`int32`). |
| `0x1F` | `NegI64` | `NEG_I64` | A | `dst = src1.wrapping_neg()` (`int64`). |
| `0x20` | `NegF64` | `NEG_F64` | A | `dst = -src1` (`float64`). |
| `0x21` | `Band` | `BAND` | A | Bitwise AND on integer operands. |
| `0x22` | `Bor` | `BOR` | A | Bitwise OR on integer operands. |
| `0x23` | `Bxor` | `BXOR` | A | Bitwise XOR on integer operands. |
| `0x24` | `Bnot` | `BNOT` | A | Bitwise NOT on `src1`. |
| `0x25` | `Shl` | `SHL` | A | Left shift `src1 << src2`. |
| `0x26` | `Shr` | `SHR` | A | Arithmetic right shift `src1 >> src2`. |
| `0x27` | `DivU32` | `DIV_U32` | A | Unsigned 32-bit division; traps `R0003` on zero. |
| `0x28` | `DivU64` | `DIV_U64` | A | Unsigned 64-bit division; traps `R0003` on zero. |
| `0x29` | `ModU32` | `MOD_U32` | A | Unsigned 32-bit remainder; traps `R0003` on zero. |
| `0x2A` | `ModU64` | `MOD_U64` | A | Unsigned 64-bit remainder; traps `R0003` on zero. |
| `0x2B` | `Lshr` | `LSHR` | A | Logical (unsigned) right shift. |
| `0x30` | `EqI32` | `EQ_I32` | A | `dst = Bool(src1 == src2)` (`int32`). |
| `0x31` | `EqI64` | `EQ_I64` | A | `dst = Bool(src1 == src2)` (`int64`). |
| `0x32` | `EqF64` | `EQ_F64` | A | `dst = Bool(src1 == src2)` (`float64`). |
| `0x33` | `EqBool` | `EQ_BOOL` | A | `dst = Bool(src1 == src2)` (`bool`). |
| `0x34` | `EqString` | `EQ_STRING` | A | `dst = Bool(str1 == str2)` (heap byte equality). |
| `0x35` | `EqRef` | `EQ_REF` | A | `dst = Bool(addr1 == addr2)` (reference identity). |
| `0x36` | `NeqI32` | `NEQ_I32` | A | `dst = Bool(src1 != src2)` (`int32`). |
| `0x37` | `NeqI64` | `NEQ_I64` | A | `dst = Bool(src1 != src2)` (`int64`). |
| `0x38` | `NeqF64` | `NEQ_F64` | A | `dst = Bool(src1 != src2)` (`float64`). |
| `0x39` | `NeqBool` | `NEQ_BOOL` | A | `dst = Bool(src1 != src2)` (`bool`). |
| `0x3A` | `NeqString` | `NEQ_STRING` | A | `dst = Bool(str1 != str2)` (heap byte inequality). |
| `0x3B` | `NeqRef` | `NEQ_REF` | A | `dst = Bool(addr1 != addr2)` (reference inequality). |
| `0x3C` | `LtI32` | `LT_I32` | A | `dst = Bool(src1 < src2)` (signed `int32`). |
| `0x3D` | `LtI64` | `LT_I64` | A | `dst = Bool(src1 < src2)` (signed `int64`). |
| `0x3E` | `LtF64` | `LT_F64` | A | `dst = Bool(src1 < src2)` (`float64`). |
| `0x3F` | `LteI32` | `LTE_I32` | A | `dst = Bool(src1 <= src2)` (signed `int32`). |
| `0x40` | `LteI64` | `LTE_I64` | A | `dst = Bool(src1 <= src2)` (signed `int64`). |
| `0x41` | `LteF64` | `LTE_F64` | A | `dst = Bool(src1 <= src2)` (`float64`). |
| `0x42` | `GtI32` | `GT_I32` | A | `dst = Bool(src1 > src2)` (signed `int32`). |
| `0x43` | `GtI64` | `GT_I64` | A | `dst = Bool(src1 > src2)` (signed `int64`). |
| `0x44` | `GtF64` | `GT_F64` | A | `dst = Bool(src1 > src2)` (`float64`). |
| `0x45` | `GteI32` | `GTE_I32` | A | `dst = Bool(src1 >= src2)` (signed `int32`). |
| `0x46` | `GteI64` | `GTE_I64` | A | `dst = Bool(src1 >= src2)` (signed `int64`). |
| `0x47` | `GteF64` | `GTE_F64` | A | `dst = Bool(src1 >= src2)` (`float64`). |
| `0x48` | `Not` | `NOT` | A | Logical boolean negation `!src1.is_truthy()`. |
| `0x49` | `LtU32` | `LT_U32` | A | `dst = Bool(src1 < src2)` (unsigned 32-bit). |
| `0x4A` | `LteU32` | `LTE_U32` | A | `dst = Bool(src1 <= src2)` (unsigned 32-bit). |
| `0x4B` | `GtU32` | `GT_U32` | A | `dst = Bool(src1 > src2)` (unsigned 32-bit). |
| `0x4C` | `GteU32` | `GTE_U32` | A | `dst = Bool(src1 >= src2)` (unsigned 32-bit). |
| `0x4D` | `LtU64` | `LT_U64` | A | `dst = Bool(src1 < src2)` (unsigned 64-bit). |
| `0x4E` | `LteU64` | `LTE_U64` | A | `dst = Bool(src1 <= src2)` (unsigned 64-bit). |
| `0x4F` | `GtU64` | `GT_U64` | A | `dst = Bool(src1 > src2)` (unsigned 64-bit). |
| `0x50` | `Jump` | `JUMP` | C | Unconditional relative jump `pc += offset`. |
| `0x51` | `JumpIfTrue` | `JUMP_IF_TRUE` | C | Relative jump if `cond_reg.is_truthy()`. |
| `0x52` | `JumpIfFalse` | `JUMP_IF_FALSE` | C | Relative jump if `!cond_reg.is_truthy()`. |
| `0x53` | `Switch` | `SWITCH` | B | Indexed jump-table branch on `dst`. |
| `0x60` | `CallDirect` | `CALL_DIRECT` | Call | Direct call to global function `call_target`. |
| `0x61` | `CallVirtual` | `CALL_VIRTUAL` | Call | Virtual dispatch via `flat_vtables[vtable_id][slot]`. |
| `0x62` | `CallInterface` | `CALL_INTERFACE` | Call | Interface dispatch via `flat_itables[vtable_id][iface][slot]`. |
| `0x63` | `CallSymbol` | `CALL_SYMBOL` | Call | Resolve constant-pool symbol; quicken to native or direct. |
| `0x64` | `CallCallable` | `CALL_CALLABLE` | Call | Invoke `FnPtr` or `Closure` heap object in `call_target`. |
| `0x65` | `Return` | `RETURN` | A | Pop frame and write `Value::Null` to `caller_dst`. |
| `0x66` | `ReturnValue` | `RETURN_VALUE` | A | Pop frame and write `dst` register to `caller_dst`. |
| `0x67` | `Exit` | `EXIT` | A | Halt VM immediately with `int32` exit code in `dst`. |
| `0x68` | `CallExtern` | `CALL_EXTERN` | Call | Resolve external symbol; quicken bytecode target to `CallDirect`. |
| `0x69` | `CallNativeDirect` | `CALL_NATIVE_DIRECT` | Call | Quickened direct native callback invocation by global ID. |
| `0x70` | `AllocObject` | `ALLOC_OBJECT` | A | Allocate `Object` or `ObjectPod` (`FLAG_POD`) of size `src2` with `vtable_id = src1`. |
| `0x71` | `GetField` | `GET_FIELD` | A | Read object field at `src1 + src2` using `flags` type tag. |
| `0x72` | `SetField` | `SET_FIELD` | A | Write `dst` to object field at `src1 + src2` with ARC/`FLAG_MOVE`/`FLAG_WEAK`. |
| `0x73` | `GetStatic` | `GET_STATIC` | B | Read binary-local static slot `current_static_base + imm32`. |
| `0x74` | `SetStatic` | `SET_STATIC` | B | Write `dst` to binary-local static slot `current_static_base + imm32`. |
| `0x75` | `GetStaticGlobal` | `GET_STATIC_GLOBAL` | B | Resolve extern static symbol at `imm32`; quicken to `GetStaticDirect`. |
| `0x76` | `GetStaticDirect` | `GET_STATIC_DIRECT` | B | Read absolute static slot `imm32`. |
| `0x77` | `SetStaticGlobal` | `SET_STATIC_GLOBAL` | B | Resolve extern static symbol at `imm32`; quicken to `SetStaticDirect`. |
| `0x78` | `SetStaticDirect` | `SET_STATIC_DIRECT` | B | Write `dst` to absolute static slot `imm32`. |
| `0x79` | `AllocObjectExtern` | `ALLOC_OBJECT_EXTERN` | B | Resolve class symbol at `imm32` and allocate using full-width class metadata; quicken to `AllocObject` only when both the vtable ID and allocation size fit 16-bit operands. |
| `0x80` | `AllocArray` | `ALLOC_ARRAY` | A | Allocate array payload (`BlockTag::ArrayRef`, alongside `ArrayU8`/`ArrayI32`/`ArrayI64`/`ArrayF64` layout tags) of length `src1`, stride/vtable `src2`, and element tag `flags`. |
| `0x81` | `GetArray` | `GET_ARRAY` | A | Bounds-checked array element load at `src1[src2]`. |
| `0x82` | `SetArray` | `SET_ARRAY` | A | Bounds-checked array element store `src1[src2] = dst`. |
| `0x83` | `ArrayLength` | `ARRAY_LENGTH` | A | Read 32-bit element count from array header into `dst`. |
| `0x84` | `AllocTuple` | `ALLOC_TUPLE` | A | Allocate heterogeneous tuple payload of `src2` slots. |
| `0x85` | `GetTuple` | `GET_TUPLE` | A | Read tuple slot `src2` from `src1` into `dst`. |
| `0x90` | `PackClosure` | `PACK_CLOSURE` | Call | Allocate closure object capturing `arg_base..arg_base+arg_count` for `call_target`. |
| `0x91` | `UnpackCaptures` | `UNPACK_CAPTURES` | Call | Load captured values from `active_closure` into `arg_base..arg_base+arg_count`. |
| `0xA0` | `Instanceof` | `INSTANCEOF` | A | Check if `src1` is an instance of `vtable_id` or interface `src2` (`flags=13` for `string`; `flags=14` for constant-pool external symbol `src2`, quickened to `flags=0`). |
| `0xA1` | `CastCheck` | `CAST_CHECK` | A | Verify cast of `src1` to target type `src2` (`flags=14` for constant-pool external symbol `src2`, quickened to `flags=0`); trap `R0006` on failure. |
| `0xA2` | `ConvIToF` | `CONV_I_TO_F` | A | Convert `int32`/`int64` in `src1` to `float64` in `dst`. |
| `0xA3` | `ConvFToI` | `CONV_F_TO_I` | A | Convert `float64` in `src1` to `int64`/`int32` in `dst`. |
| `0xA4` | `TupleInstanceof` | `TUPLE_INSTANCEOF` | A | Runtime structural type check against tuple descriptor `src2`. |
| `0xB0` | `Throw` | `THROW` | A | Unwind stack for exception value in `dst` (`R0014` if unhandled). |
| `0xC0` | `IncRef` | `INC_REF` | A | Increment ARC strong reference count on heap block in `dst`. |
| `0xC1` | `DecRef` | `DEC_REF` | A | Decrement ARC strong reference count; destroy/collect on zero. |
| `0xD0` | `AddI32Imm` | `ADD_I32_IMM` | A | `dst = src1.wrapping_add(src2 as i16 as i32)`. |
| `0xD1` | `SubI32Imm` | `SUB_I32_IMM` | A | `dst = src1.wrapping_sub(src2 as i16 as i32)`. |
| `0xD2` | `JumpIfLtI32` | `JUMP_IF_LT_I32` | A | Jump by `src2 as i16` if `dst < src1` (`int32`). |
| `0xD3` | `JumpIfLteI32` | `JUMP_IF_LTE_I32` | A | Jump by `src2 as i16` if `dst <= src1` (`int32`). |
| `0xD4` | `JumpIfGtI32` | `JUMP_IF_GT_I32` | A | Jump by `src2 as i16` if `dst > src1` (`int32`). |
| `0xD5` | `JumpIfGteI32` | `JUMP_IF_GTE_I32` | A | Jump by `src2 as i16` if `dst >= src1` (`int32`). |
| `0xD6` | `JumpIfEqI32` | `JUMP_IF_EQ_I32` | A | Jump by `src2 as i16` if `dst == src1` (`int32`). |
| `0xD7` | `JumpIfNeqI32` | `JUMP_IF_NEQ_I32` | A | Jump by `src2 as i16` if `dst != src1` (`int32`). |
| `0xD8` | `MulI32Imm` | `MUL_I32_IMM` | A | `dst = src1.wrapping_mul(src2 as i16 as i32)`. |
| `0xD9` | `ModI32Imm` | `MOD_I32_IMM` | A | `int32` modulo by immediate `src2` using `MOD_MAGIC_TABLE` for `1..1024`. |
| `0xDA` | `ForLoopI32` | `FOR_LOOP_I32` | A | Fused `int32` loop increment, bound check, and back-edge jump. |
| `0xDB` | `AddBandI32` | `ADD_BAND_I32` | A* | 4-register fused `(src1 + src2) & flags` into `dst`. |
| `0xDC` | `JumpIfI32Imm` | `JUMP_IF_I32_IMM` | A | Compare `dst` against immediate `src1` and jump by `src2 as i16`. |
| `0xDD` | `TailCallDirect` | `TAIL_CALL_DIRECT` | Call | Reuse current frame for direct call to `call_target`. |
| `0xDE` | `MulAddF64` | `MUL_ADD_F64` | A* | 4-register fused `src1 * src2 + flags` (`float64`) into `dst`. |
| `0xDF` | `GetArrayJumpIfFalse` | `GET_ARRAY_JMP_FALSE` | A | Fused `GetArray` + branch if element is falsy. |
| `0xE0` | `GetArrayJumpIfTrue` | `GET_ARRAY_JMP_TRUE` | A | Fused `GetArray` + branch if element is truthy. |
| `0xE1` | `AddF64Imm` | `ADD_F64_IMM` | A | `dst = src1 + const_pool[src2]` (`float64`). |
| `0xE2` | `SubF64Imm` | `SUB_F64_IMM` | A | `dst = src1 - const_pool[src2]` (`float64`). |
| `0xE3` | `MulF64Imm` | `MUL_F64_IMM` | A | `dst = src1 * const_pool[src2]` (`float64`). |
| `0xE4` | `JumpIfLtF64` | `JUMP_IF_LT_F64` | A | Jump by `src2 as i16` if `dst < src1` (`float64`). |
| `0xE5` | `JumpIfLteF64` | `JUMP_IF_LTE_F64` | A | Jump by `src2 as i16` if `dst <= src1` (`float64`). |
| `0xE6` | `AddI64Imm` | `ADD_I64_IMM` | A | `dst = src1.wrapping_add(src2 as i16 as i64)`. |
| `0xE7` | `JumpIfLtI64` | `JUMP_IF_LT_I64` | A | Jump by `src2 as i16` if `dst < src1` (`int64`). |
| `0xE8` | `JumpIfLteI64` | `JUMP_IF_LTE_I64` | A | Jump by `src2 as i16` if `dst <= src1` (`int64`). |
| `0xE9` | `GetFieldI32` | `GET_FIELD_I32` | A | Fast-path `int32` load from `src1 + src2`. |
| `0xEA` | `GetFieldF64` | `GET_FIELD_F64` | A | Fast-path `float64` load from `src1 + src2`. |
| `0xEB` | `SetFieldI32` | `SET_FIELD_I32` | A | Fast-path `int32` store `dst` to `src1 + src2`. |
| `0xEC` | `SetFieldF64` | `SET_FIELD_F64` | A | Fast-path `float64` store `dst` to `src1 + src2`. |
| `0xED` | `CallVirtualDirect` | `CALL_VIRTUAL_DIRECT` | Call | Quickened monomorphic virtual call guarded by `MonomorphicCallSite`. |
| `0xEE` | `GteU64` | `GTE_U64` | A | `dst = Bool(src1 >= src2)` (unsigned 64-bit). |
| `0xEF` | `ModF64` | `MOD_F64` | A | IEEE-754 `float64` remainder (`src1 % src2`). |

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem overview.
- [Value Model](value_model.md) — Runtime value variants and NaN-boxing stored in ISA registers.
- [Call Frames](call_frames.md) — Sliding register windows addressed by 16-bit instruction operands.
- [Interpreter Dispatch](interpreter.md) — Executes encoded 64-bit instruction words in `run_fast_trap`.
- [Inline Quickening](quickening.md) — Rewrites symbolic, extern, and virtual instructions in place.
- [Runtime Traps](../errors/runtime_traps.md) — Instruction and operand traps (`R0003`, `R0010`, `R0026`).

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Instruction emitter producing 64-bit words.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Section 5 instruction stream container.
- [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md) — Human-readable mnemonic disassembly.
