# 64-Bit Register VM Instruction Set Architecture (ISA)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/opcodes.rs`](../../../../../crates/solix-common/src/bytecode/opcodes.rs), [`crates/solix-common/src/bytecode/instruction.rs`](../../../../../crates/solix-common/src/bytecode/instruction.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the fixed 8-byte little-endian register instruction formats (`Format A/B/C/Call`) and lists every active `OpCode` (`0x00`–`0xEE`) decoded by the Solix VM.

> [!IMPORTANT]
> Every instruction occupies exactly 8 bytes (`u64`), decoded via `OpCode::from_raw_u8` (`const fn` table lookup).

## 1. Instruction Formats

* **Format A (Three Registers):** `Opcode(8) | Flags(8) | Reg_Dst(16) | Reg_Src1(16) | Reg_Src2(16)` — arithmetic, logic, comparisons, moves.
* **Format B (Register + 32-bit Immediate/Index):** `Opcode(8) | Flags(8) | Reg_Dst(16) | Immediate/Index(32)` — constants, immediates, field/static indices.
* **Format C (Branch + Signed PC Offset):** `Opcode(8) | Flags(8) | Reg_Cond(16) | SignedOffset(32)` — conditional jumps and `ForLoopI32`.
* **Format Call:** Encodes `target_func_id` / pool index, `arg_base`, `arg_count`, and destination register across sliding register windows.

## 2. Active Opcode Table (139 opcodes)

| Mnemonic | Hex |
| :--- | :--- |
| `Nop` | `0x00` |
| `Mov` | `0x01` |
| `LoadI32` | `0x02` |
| `LoadI64` | `0x03` |
| `LoadF64` | `0x04` |
| `LoadBool` | `0x05` |
| `LoadNull` | `0x06` |
| `LoadConst` | `0x07` |
| `AddI32` | `0x10` |
| `AddI64` | `0x11` |
| `AddF64` | `0x12` |
| `SubI32` | `0x13` |
| `SubI64` | `0x14` |
| `SubF64` | `0x15` |
| `MulI32` | `0x16` |
| `MulI64` | `0x17` |
| `MulF64` | `0x18` |
| `DivI32` | `0x19` |
| `DivI64` | `0x1A` |
| `DivF64` | `0x1B` |
| `ModI32` | `0x1C` |
| `ModI64` | `0x1D` |
| `NegI32` | `0x1E` |
| `NegI64` | `0x1F` |
| `NegF64` | `0x20` |
| `Band` | `0x21` |
| `Bor` | `0x22` |
| `Bxor` | `0x23` |
| `Bnot` | `0x24` |
| `Shl` | `0x25` |
| `Shr` | `0x26` |
| `DivU32` | `0x27` |
| `DivU64` | `0x28` |
| `ModU32` | `0x29` |
| `ModU64` | `0x2A` |
| `Lshr` | `0x2B` |
| `EqI32` | `0x30` |
| `EqI64` | `0x31` |
| `EqF64` | `0x32` |
| `EqBool` | `0x33` |
| `EqString` | `0x34` |
| `EqRef` | `0x35` |
| `NeqI32` | `0x36` |
| `NeqI64` | `0x37` |
| `NeqF64` | `0x38` |
| `NeqBool` | `0x39` |
| `NeqString` | `0x3A` |
| `NeqRef` | `0x3B` |
| `LtI32` | `0x3C` |
| `LtI64` | `0x3D` |
| `LtF64` | `0x3E` |
| `LteI32` | `0x3F` |
| `LteI64` | `0x40` |
| `LteF64` | `0x41` |
| `GtI32` | `0x42` |
| `GtI64` | `0x43` |
| `GtF64` | `0x44` |
| `GteI32` | `0x45` |
| `GteI64` | `0x46` |
| `GteF64` | `0x47` |
| `LtU32` | `0x49` |
| `LteU32` | `0x4A` |
| `GtU32` | `0x4B` |
| `GteU32` | `0x4C` |
| `LtU64` | `0x4D` |
| `LteU64` | `0x4E` |
| `GtU64` | `0x4F` |
| `Not` | `0x48` |
| `Jump` | `0x50` |
| `JumpIfTrue` | `0x51` |
| `JumpIfFalse` | `0x52` |
| `Switch` | `0x53` |
| `CallDirect` | `0x60` |
| `CallVirtual` | `0x61` |
| `CallInterface` | `0x62` |
| `CallSymbol` | `0x63` |
| `CallCallable` | `0x64` |
| `Return` | `0x65` |
| `ReturnValue` | `0x66` |
| `Exit` | `0x67` |
| `CallExtern` | `0x68` |
| `CallNativeDirect` | `0x69` |
| `AllocObject` | `0x70` |
| `GetField` | `0x71` |
| `SetField` | `0x72` |
| `GetStatic` | `0x73` |
| `SetStatic` | `0x74` |
| `GetStaticGlobal` | `0x75` |
| `GetStaticDirect` | `0x76` |
| `SetStaticGlobal` | `0x77` |
| `SetStaticDirect` | `0x78` |
| `AllocObjectExtern` | `0x79` |
| `AllocArray` | `0x80` |
| `GetArray` | `0x81` |
| `SetArray` | `0x82` |
| `ArrayLength` | `0x83` |
| `AllocTuple` | `0x84` |
| `GetTuple` | `0x85` |
| `PackClosure` | `0x90` |
| `UnpackCaptures` | `0x91` |
| `Instanceof` | `0xA0` |
| `CastCheck` | `0xA1` |
| `ConvIToF` | `0xA2` |
| `ConvFToI` | `0xA3` |
| `TupleInstanceof` | `0xA4` |
| `Throw` | `0xB0` |
| `IncRef` | `0xC0` |
| `DecRef` | `0xC1` |
| `AddI32Imm` | `0xD0` |
| `SubI32Imm` | `0xD1` |
| `JumpIfLtI32` | `0xD2` |
| `JumpIfLteI32` | `0xD3` |
| `JumpIfGtI32` | `0xD4` |
| `JumpIfGteI32` | `0xD5` |
| `JumpIfEqI32` | `0xD6` |
| `JumpIfNeqI32` | `0xD7` |
| `MulI32Imm` | `0xD8` |
| `ModI32Imm` | `0xD9` |
| `ForLoopI32` | `0xDA` |
| `AddBandI32` | `0xDB` |
| `JumpIfI32Imm` | `0xDC` |
| `TailCallDirect` | `0xDD` |
| `MulAddF64` | `0xDE` |
| `GetArrayJumpIfFalse` | `0xDF` |
| `GetArrayJumpIfTrue` | `0xE0` |
| `AddF64Imm` | `0xE1` |
| `SubF64Imm` | `0xE2` |
| `MulF64Imm` | `0xE3` |
| `JumpIfLtF64` | `0xE4` |
| `JumpIfLteF64` | `0xE5` |
| `AddI64Imm` | `0xE6` |
| `JumpIfLtI64` | `0xE7` |
| `JumpIfLteI64` | `0xE8` |
| `GetFieldI32` | `0xE9` |
| `GetFieldF64` | `0xEA` |
| `SetFieldI32` | `0xEB` |
| `SetFieldF64` | `0xEC` |
| `CallVirtualDirect` | `0xED` |
| `GteU64` | `0xEE` |

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem.
- [Call Frames](call_frames.md) — Sliding register windows targeted by operands.
- [Interpreter Dispatch](interpreter.md) — Executes encoded instructions.
- [Runtime Traps](../errors/runtime_traps.md) — Instruction & operand traps (`R0009`–`R0010`, `R0026`).

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Instruction emitter.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Section 5 instruction stream.
- [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md) — Mnemonic text disassembly.
