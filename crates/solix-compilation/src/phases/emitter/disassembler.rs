//! Diagnostic bytecode disassembler and pretty-printer for functions and SLXB binaries.

#![forbid(unsafe_code)]

use solix_common::bytecode::{
    BinaryProgram, CompiledFunction, ConstantPool, ConstantPoolValue, Instruction, OpCode,
};
use std::fmt::Write;

/// Disassembles an individual instruction into a human-readable assembly string.
#[must_use]
pub fn disassemble_instruction(
    instruction: &Instruction,
    pc: usize,
    pool: &ConstantPool,
) -> String {
    let raw_op = instruction.raw_opcode();
    let opcode = match OpCode::from_u8(raw_op, pc) {
        Ok(op) => op,
        Err(_) => return format!("{pc:04}  UNKNOWN_OPCODE({raw_op:#04x})"),
    };

    match opcode {
        OpCode::CallDirect
        | OpCode::TailCallDirect
        | OpCode::CallVirtual
        | OpCode::CallInterface
        | OpCode::CallSymbol
        | OpCode::CallCallable
        | OpCode::CallExtern
        | OpCode::CallNativeDirect
        | OpCode::CallVirtualDirect
        | OpCode::PackClosure => {
            let dst = instruction.call_dst();
            let target = instruction.call_target();
            let base = instruction.arg_base();
            let count = instruction.arg_count();
            if count == 0 {
                format!(
                    "{pc:04}  {:<16} r{}, target:{target}, args:[]",
                    opcode.mnemonic(),
                    dst
                )
            } else {
                format!(
                    "{pc:04}  {:<16} r{}, target:{target}, args:r{base}..r{}",
                    opcode.mnemonic(),
                    dst,
                    base + count as u16 - 1
                )
            }
        }

        OpCode::UnpackCaptures => {
            let base = instruction.arg_base();
            let count = instruction.arg_count();
            if count == 0 {
                format!("{pc:04}  {:<16} args:[]", opcode.mnemonic())
            } else {
                format!(
                    "{pc:04}  {:<16} args:r{base}..r{}",
                    opcode.mnemonic(),
                    base + count as u16 - 1
                )
            }
        }

        OpCode::Jump => {
            let offset = instruction.jump_offset();
            let target_pc = pc as i32 + offset;
            format!(
                "{pc:04}  {:<16} @{target_pc:04} ({offset:+})",
                opcode.mnemonic()
            )
        }

        OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
            let cond = instruction.cond_reg();
            let offset = instruction.jump_offset();
            let target_pc = pc as i32 + offset;
            format!(
                "{pc:04}  {:<16} r{cond}, @{target_pc:04} ({offset:+})",
                opcode.mnemonic()
            )
        }

        OpCode::ForLoopI32 => {
            let offset = instruction.src2() as i16 as i32;
            let target_pc = pc as i32 + offset;
            let flags = instruction.flags();
            let cmp_op = if (flags & 0x40) != 0 { "<=" } else { "<" };
            let step_str = if (flags & 0x80) != 0 {
                format!("step:r{}", flags & 0x1F)
            } else {
                "step:+1".to_string()
            };
            format!(
                "{pc:04}  {:<16} r{} {cmp_op} r{}, {step_str}, @{target_pc:04} ({offset:+})",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        OpCode::JumpIfLtI32
        | OpCode::JumpIfLteI32
        | OpCode::JumpIfGtI32
        | OpCode::JumpIfGteI32
        | OpCode::JumpIfEqI32
        | OpCode::JumpIfNeqI32
        | OpCode::GetArrayJumpIfFalse
        | OpCode::GetArrayJumpIfTrue
        | OpCode::JumpIfLtF64
        | OpCode::JumpIfLteF64
        | OpCode::JumpIfLtI64
        | OpCode::JumpIfLteI64 => {
            let offset = instruction.src2() as i16 as i32;
            let target_pc = pc as i32 + offset;
            format!(
                "{pc:04}  {:<16} r{}, r{}, @{target_pc:04} ({offset:+})",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        OpCode::JumpIfI32Imm => {
            let imm = instruction.src1() as i16;
            let offset = instruction.src2() as i16 as i32;
            let target_pc = pc as i32 + offset;
            let cmp_op = match instruction.flags() {
                0 => "==",
                1 => "!=",
                2 => "<",
                3 => "<=",
                4 => ">",
                _ => ">=",
            };
            format!(
                "{pc:04}  {:<16} r{} {cmp_op} {imm:+}, @{target_pc:04} ({offset:+})",
                opcode.mnemonic(),
                instruction.dst()
            )
        }

        OpCode::AddBandI32 | OpCode::MulAddF64 => {
            format!(
                "{pc:04}  {:<16} r{}, r{}, r{}, r{}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.flags(),
                instruction.src1(),
                instruction.src2()
            )
        }

        OpCode::AddI32Imm
        | OpCode::SubI32Imm
        | OpCode::MulI32Imm
        | OpCode::ModI32Imm
        | OpCode::AddI64Imm => {
            let imm = instruction.src2() as i16;
            format!(
                "{pc:04}  {:<16} r{}, r{}, {imm:+}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        OpCode::AddF64Imm | OpCode::SubF64Imm | OpCode::MulF64Imm => {
            let constant_index = instruction.src2();
            format!(
                "{pc:04}  {:<16} r{}, r{}, const[{constant_index}]",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        OpCode::LoadI64 => {
            let dst = instruction.dst();
            let imm = instruction.imm32() as i32;
            format!("{pc:04}  {:<16} r{dst}, {imm}", opcode.mnemonic())
        }

        OpCode::LoadConst | OpCode::LoadF64 => {
            let dst = instruction.dst();
            let const_idx = instruction.imm32() as usize;
            let repr = match pool.get(const_idx) {
                Some(ConstantPoolValue::String(text)) => format!("\"{text}\""),
                Some(ConstantPoolValue::Int64(int_val)) => format!("{int_val} (i64)"),
                Some(ConstantPoolValue::Float64(bits)) => {
                    format!("{} (f64)", f64::from_bits(*bits))
                }
                None => format!("<invalid const #{const_idx}>"),
            };
            format!(
                "{pc:04}  {:<16} r{dst}, $c{const_idx}               ; {repr}",
                opcode.mnemonic()
            )
        }

        OpCode::AllocObject => {
            format!(
                "{pc:04}  {:<16} r{}, vtable:{}, size:{}B",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1(),
                instruction.src2()
            )
        }

        OpCode::GetField
        | OpCode::GetFieldI32
        | OpCode::GetFieldF64
        | OpCode::SetFieldI32
        | OpCode::SetFieldF64 => {
            format!(
                "{pc:04}  {:<16} r{}, r{}, offset:{}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1(),
                instruction.src2()
            )
        }

        OpCode::SetField => {
            let flags = instruction.flags();
            let mut qualifiers = String::new();
            if (flags & solix_common::bytecode::instruction::FLAG_MOVE) != 0 {
                qualifiers.push_str(" [move]");
            }
            if (flags & solix_common::bytecode::instruction::FLAG_WEAK) != 0 {
                qualifiers.push_str(" [weak]");
            }
            format!(
                "{pc:04}  {:<16} r{}, r{}, offset:{}{qualifiers}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1(),
                instruction.src2()
            )
        }

        OpCode::SetArray => {
            let move_tag =
                if (instruction.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0 {
                    " [move]"
                } else {
                    ""
                };
            format!(
                "{pc:04}  {:<16} r{}, r{}, r{}{move_tag}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1(),
                instruction.src2()
            )
        }

        OpCode::CastCheck => {
            let flags = instruction.flags();
            if flags == 0 {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, vtable:{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            } else if flags == 14 {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, extern:$c{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            } else {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, tag:{flags}, unsigned:{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            }
        }

        OpCode::Instanceof => {
            let flags = instruction.flags();
            if flags == 14 {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, extern:$c{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            } else if flags != 0 && instruction.src2() == 0 {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, tag:{flags}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1()
                )
            } else {
                format!(
                    "{pc:04}  {:<16} r{}, r{}, vtable:{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            }
        }

        OpCode::AllocArray => {
            if instruction.flags() >= 0x80 {
                format!(
                    "{pc:04}  {:<16} r{}, len:r{}, tag:{:#04x}, vtable:{}",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.flags(),
                    instruction.src2()
                )
            } else {
                format!(
                    "{pc:04}  {:<16} r{}, len:r{}, elem_size:{}B",
                    opcode.mnemonic(),
                    instruction.dst(),
                    instruction.src1(),
                    instruction.src2()
                )
            }
        }

        OpCode::LoadI32 => {
            format!(
                "{pc:04}  {:<16} r{}, {}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.imm32_signed()
            )
        }

        OpCode::LoadBool => {
            format!(
                "{pc:04}  {:<16} r{}, {}",
                opcode.mnemonic(),
                instruction.dst(),
                if instruction.imm32() == 1 {
                    "true"
                } else {
                    "false"
                }
            )
        }

        OpCode::LoadNull => {
            format!(
                "{pc:04}  {:<16} r{}, null",
                opcode.mnemonic(),
                instruction.dst()
            )
        }

        OpCode::Return => format!("{pc:04}  {}", opcode.mnemonic()),

        OpCode::ReturnValue | OpCode::IncRef | OpCode::DecRef | OpCode::Throw | OpCode::Exit => {
            format!("{pc:04}  {:<16} r{}", opcode.mnemonic(), instruction.dst())
        }

        OpCode::Mov => {
            format!(
                "{pc:04}  {:<16} r{}, r{}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        OpCode::Not | OpCode::Bnot | OpCode::NegI32 | OpCode::NegI64 | OpCode::NegF64 => {
            format!(
                "{pc:04}  {:<16} r{}, r{}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1()
            )
        }

        _ => {
            format!(
                "{pc:04}  {:<16} r{}, r{}, r{}",
                opcode.mnemonic(),
                instruction.dst(),
                instruction.src1(),
                instruction.src2()
            )
        }
    }
}

/// Disassembles an entire compiled function into clean, indented assembly text.
#[must_use]
pub fn disassemble_function(func: &CompiledFunction, pool: &ConstantPool) -> String {
    let mut output = String::new();

    let _ = writeln!(
        output,
        ".function {}(params: {}) -> frame_size: {}, refs: {:?}",
        func.symbol, func.param_count, func.num_registers, func.reference_registers
    );
    let _ = writeln!(
        output,
        "  .source_id: {}, static_base: {}",
        func.source_id, func.static_base_offset
    );

    if !func.exception_handlers.is_empty() {
        let _ = writeln!(output, "  .handlers:");
        for handler in &func.exception_handlers {
            let catch_type = handler.catch_type_symbol.as_deref().unwrap_or("<any>");
            let finally_str = match handler.finally_pc {
                Some(finally_target) => format!(", finally: @{finally_target:04}"),
                None => String::new(),
            };
            let _ = writeln!(
                output,
                "    [TRY: {:04}..{:04} -> CATCH '{}' -> @{:04} (reg: r{}){}]",
                handler.try_start_pc,
                handler.try_end_pc,
                catch_type,
                handler.handler_pc,
                handler.catch_reg,
                finally_str
            );
        }
    }

    let _ = writeln!(output, "  .code:");
    for (pc, inst) in func.instructions.iter().enumerate() {
        let line = disassemble_instruction(inst, pc, pool);
        let _ = writeln!(output, "    {line}");
    }

    output
}

/// Disassembles a complete `BinaryProgram` container into an annotated assembly listing.
#[must_use]
pub fn disassemble_program(program: &BinaryProgram) -> String {
    let mut output = String::new();

    let _ = writeln!(
        output,
        "; ================================================================"
    );
    let _ = writeln!(output, "; Solix SLXB Binary Disassembly");
    let _ = writeln!(
        output,
        "; Version: {}.{}, Flags: {:#010x}",
        program.version_major, program.version_minor, program.flags
    );
    let _ = writeln!(
        output,
        "; Entry Point: {:?} (id: {:?})",
        program.entry_point_symbol, program.entry_point_id
    );
    let _ = writeln!(
        output,
        "; Static Reservation: {} slots",
        program.static_space_size
    );
    let _ = writeln!(
        output,
        "; ================================================================\n"
    );

    if !program.constant_pool.is_empty() {
        let _ = writeln!(output, ".constant_pool:");
        for (idx, val) in program.constant_pool.values.iter().enumerate() {
            match val {
                ConstantPoolValue::Int64(int_val) => {
                    let _ = writeln!(output, "  $c{idx:02}: i64 = {int_val}");
                }
                ConstantPoolValue::Float64(bits) => {
                    let _ = writeln!(output, "  $c{idx:02}: f64 = {}", f64::from_bits(*bits));
                }
                ConstantPoolValue::String(text) => {
                    let _ = writeln!(output, "  $c{idx:02}: string = \"{text}\"");
                }
            }
        }
        let _ = writeln!(output);
    }

    if !program.classes.is_empty() {
        let _ = writeln!(output, ".classes:");
        for cls in &program.classes {
            let _ = writeln!(
                output,
                "  .class {} (vtable_id: {}, size: {}B, destructor: {:?})",
                cls.symbol, cls.vtable_id, cls.instance_size, cls.destructor_id
            );
            let _ = writeln!(output, "    .vtable: {:?}", cls.vtable);
            if !cls.itable.is_empty() {
                let _ = writeln!(output, "    .itable: {:?}", cls.itable);
            }
        }
        let _ = writeln!(output);
    }

    let _ = writeln!(output, ".functions ({} total):", program.functions.len());
    for (function_index, func) in program.functions.iter().enumerate() {
        let _ = writeln!(output, "; Function #{function_index}");
        let disassembled = disassemble_function(func, &program.constant_pool);
        let _ = writeln!(output, "{disassembled}");
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use solix_common::bytecode::instruction::{FLAG_MOVE, FLAG_WEAK};

    #[test]
    fn test_disassemble_instruction_flags_and_array_vtable() {
        let pool = ConstantPool::default();

        let for_loop = Instruction::format_a(OpCode::ForLoopI32, 0xC4, 2, 3, (-1i16) as u16);
        assert_eq!(
            disassemble_instruction(&for_loop, 5, &pool),
            "0005  FOR_LOOP_I32     r2 <= r3, step:r4, @0004 (-1)"
        );

        let jump_imm = Instruction::format_a(OpCode::JumpIfI32Imm, 2, 1, 10, 4);
        assert_eq!(
            disassemble_instruction(&jump_imm, 2, &pool),
            "0002  JUMP_IF_I32_IMM  r1 < +10, @0006 (+4)"
        );

        let set_field = Instruction::format_a(OpCode::SetField, FLAG_MOVE | FLAG_WEAK, 1, 2, 8);
        assert_eq!(
            disassemble_instruction(&set_field, 0, &pool),
            "0000  SET_FIELD        r1, r2, offset:8 [move] [weak]"
        );

        let set_array = Instruction::format_a(OpCode::SetArray, FLAG_MOVE, 1, 2, 3);
        assert_eq!(
            disassemble_instruction(&set_array, 0, &pool),
            "0000  SET_ARRAY        r1, r2, r3 [move]"
        );

        let cast_check = Instruction::format_a(OpCode::CastCheck, 5, 1, 2, 1);
        assert_eq!(
            disassemble_instruction(&cast_check, 0, &pool),
            "0000  CAST_CHECK       r1, r2, tag:5, unsigned:1"
        );

        let instanceof_str = Instruction::format_a(OpCode::Instanceof, 13, 1, 2, 0);
        assert_eq!(
            disassemble_instruction(&instanceof_str, 0, &pool),
            "0000  INSTANCEOF       r1, r2, tag:13"
        );

        let alloc_obj_arr = Instruction::format_a(OpCode::AllocArray, 0x80, 1, 2, 67);
        assert_eq!(
            disassemble_instruction(&alloc_obj_arr, 0, &pool),
            "0000  ALLOC_ARRAY      r1, len:r2, tag:0x80, vtable:67"
        );

        let alloc_prim_arr = Instruction::format_a(OpCode::AllocArray, 5, 1, 2, 4);
        assert_eq!(
            disassemble_instruction(&alloc_prim_arr, 0, &pool),
            "0000  ALLOC_ARRAY      r1, len:r2, elem_size:4B"
        );
    }
}
