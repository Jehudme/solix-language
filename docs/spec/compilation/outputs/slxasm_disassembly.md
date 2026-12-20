# `.slxasm` Bytecode Disassembly Format

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/disassembler.rs`](../../../../crates/solix-compilation/src/phases/emitter/disassembler.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `.slxasm` format is Solix's human-readable textual disassembly of a compiled `BinaryProgram`, implemented in [`crates/solix-compilation/src/phases/emitter/disassembler.rs`](../../../../crates/solix-compilation/src/phases/emitter/disassembler.rs). It renders container metadata, constant pools, class dispatch tables, function register allocations, exception handler ranges, and individual 8-byte VM instructions into a deterministic, annotated listing.

Because `.slxb` files are compact binary containers optimized for loader speed, engineers and tools cannot inspect register assignments, superinstruction fusion, or exception PC ranges directly from raw bytes. The disassembler bridges this gap by resolving constant-pool indices (`$c0`, `$c1`), relative jump targets (`@0012 (+4)`), and instruction formats using the same `OpCode::from_u8` decoder as the runtime verifier, powering both `solix info --disasm` and compiler diagnostic dumps.

> [!TIP]
> You can inspect the `.slxasm` disassembly of any compiled `.slxb` or `.slxp` artifact directly from the CLI using `solix info --disasm <artifact>` as documented in [Toolchain Info Command](../../toolchain/commands/info.md).

## Program Header & Top-Level Sections

`disassemble_program` opens every `.slxasm` listing with a semicolon-commented header banner reporting `version_major.version_minor`, hexadecimal `flags` (`{:#010x}`), `entry_point_symbol` and `entry_point_id`, and `static_space_size` in slots. When the container's `ConstantPool` is non-empty, it emits a `.constant_pool:` block listing each entry by zero-padded two-digit index (`$c00`, `$c01`, ...) together with its type (`i64`, `f64`, or `string`) and literal value.

Next, if `classes` is non-empty, `disassemble_program` emits a `.classes:` block. Each class appears as `.class <symbol> (vtable_id: <id>, size: <bytes>B, destructor: <Option<u32>>)` followed by indented `.vtable: [...]` and (when non-empty) `.itable: [...]` arrays. Finally, it emits `.functions (<count> total):` and iterates over every `CompiledFunction`, prefixing each with `; Function #<index>` and delegating to `disassemble_function`.

## Function Framing & Exception Handlers

`disassemble_function` formats each function with a `.function` signature line displaying `symbol`, `param_count`, `num_registers` (`frame_size`), and `reference_registers` (`refs: [...]`), followed by `.source_id: <id>, static_base: <offset>`. If the function defines `exception_handlers`, a `.handlers:` subsection lists each `ExceptionHandlerEntry` as `[TRY: <start:04>..<end:04> -> CATCH '<type_or_<any>>' -> @<handler_pc:04> (reg: r<catch_reg>)[, finally: @<finally_pc:04>]]`.

Below the metadata lines, `.code:` introduces the instruction stream, where each instruction is indented by four spaces and formatted by `disassemble_instruction`.

## Instruction & Operand Formatting

`disassemble_instruction` decodes `instruction.raw_opcode()` via `OpCode::from_u8(raw_op, pc)` and prefixes every line with the 4-digit zero-padded program counter (`{pc:04}`) and a 16-character left-aligned mnemonic. Unrecognized opcodes render as `{pc:04}  UNKNOWN_OPCODE(0xNN)` rather than panicking.

Operand formatting adapts to the instruction's encoding family from the [Runtime VM ISA](../../runtime/execution/isa.md). Call and closure instructions (`CallDirect`, `TailCallDirect`, `CallVirtual`, `CallInterface`, `CallSymbol`, `CallCallable`, `CallExtern`, `CallNativeDirect`, `CallVirtualDirect`, `PackClosure`) display `r<dst>, target:<id>, args:r<base>..r<end>` (or `args:[]` when `arg_count == 0`). Unconditional and conditional jumps compute the absolute destination PC (`pc as i32 + offset`) and print `@<target_pc:04> (<offset:+>)`. `ForLoopI32` includes the comparison predicate (`<` / `<=`) and step register (or `step:+1`), `JumpIfI32Imm` prints its decoded comparison operator, `SetField` and `SetArray` append `[move]` / `[weak]` flag qualifiers, `CastCheck` and `Instanceof` label `tag`, `unsigned`, and `vtable` operands, and `AllocArray` prints `tag:0xNN, vtable:<id>` for reference/nested arrays (`flags >= 0x80`) or `elem_size:<N>B` for scalar arrays. Constant loads (`LoadConst`, `LoadI64`, `LoadF64`) resolve the `imm32` pool index against `ConstantPool` and append a trailing `; <value> (<type>)` comment, or `; <invalid const #N>` if out of bounds.

```text
; ================================================================
; Solix SLXB Binary Disassembly
; Version: 1.1, Flags: 0x00000000
; Entry Point: Some("app::Main::main/0") (id: Some(0))
; Static Reservation: 0 slots
; ================================================================

.constant_pool:
  $c00: string = "Hello, Solix"

.functions (1 total):
; Function #0
.function app::Main::main/0(params: 0) -> frame_size: 2, refs: [0]
  .source_id: 0, static_base: 0
  .code:
    0000  LOAD_CONST       r0, $c0               ; "Hello, Solix"
    0001  CALL_EXTERN      r1, target:0, args:r0..r0
    0002  LOAD_I32         r0, 0
    0003  RETURN_VAL       r0
```

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent category overview indexing all compiler output specifications.
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Specifies the `BinaryProgram` fields, constant pool, classes, and functions rendered by `disassemble_program`.
- [Runtime VM ISA](../../runtime/execution/isa.md) — Defines the opcodes, register encodings, and instruction word layouts decoded by `disassemble_instruction`.

### Used By / Referenced From
- [Outputs Index](README.md) — Indexes this disassembly format specification within the compiler outputs group.
- [Toolchain Info Command](../../toolchain/commands/info.md) — Invokes `.slxb` disassembly rendering when `solix info --disasm` is executed.
