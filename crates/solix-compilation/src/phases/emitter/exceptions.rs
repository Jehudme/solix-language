//! Exception handling bytecode generation and zero-cost exception table construction.

#![forbid(unsafe_code)]

use crate::phases::emitter::control_flow::LoopContext;
use crate::phases::emitter::emitter::Emitter;
use crate::phases::parser::statements::control_flow::{ThrowStatement, TryStatement};
use solix_common::bytecode::{ExceptionHandlerEntry, Instruction, OpCode};
use solix_common::diagnostics::EmissionError;

impl<'ctx> Emitter<'ctx> {
    /// Compiles an exception-handling statement (`try { ... } catch (...) { ... } finally { ... }`).
    ///
    /// # Errors
    /// Returns `EmissionError` if register or jump offset bounds are exceeded.
    pub fn emit_try_statement(
        &mut self,
        try_stmt: &TryStatement,
        loop_stack: &mut Vec<LoopContext>,
    ) -> Result<(), EmissionError> {
        let maybe_pending_exception_register = if try_stmt.finally_block.is_some() {
            let pending_register = self.allocator.alloc_local("__pending_exc".to_string())?;
            self.emit_instruction(
                Instruction::format_b(OpCode::LoadNull, 0, pending_register, 0),
                Some(try_stmt.span),
            );
            self.track_reference_register(pending_register);
            Some(pending_register)
        } else {
            None
        };

        // Zero-cost: zero instructions emitted at try entry!
        let try_start_pc = self.function.instructions.len() as u32;

        if let Some(finally_block) = &try_stmt.finally_block {
            self.finally_stack.push(finally_block.clone());
        }

        let ref_alloc_mark = self.allocator.local_ref_alloc_history_len();
        self.allocator.begin_try_scope();
        self.try_temp_ref_stack.push(Vec::new());
        self.emit_block_statement(&try_stmt.try_block, loop_stack)?;
        let try_temp_refs = self.try_temp_ref_stack.pop().unwrap_or_default();
        if let Some(enclosing_temps) = self.try_temp_ref_stack.last_mut() {
            enclosing_temps.extend(try_temp_refs.iter().copied());
        }
        self.allocator.end_try_scope();
        let mut try_ref_regs: Vec<u16> = Vec::new();
        for &reg in self.allocator.local_ref_alloc_history_since(ref_alloc_mark) {
            if !try_ref_regs.contains(&reg) {
                try_ref_regs.push(reg);
            }
        }
        for reg in try_temp_refs {
            if !try_ref_regs.contains(&reg) {
                try_ref_regs.push(reg);
            }
        }

        if try_stmt.finally_block.is_some() {
            self.finally_stack.pop();
        }

        let try_end_pc = self.function.instructions.len() as u32;

        // Normal execution path jumps over catch handlers to finally or exit
        let normal_jump = self.emit_instruction(
            Instruction::format_c(OpCode::Jump, 0, 0, 0),
            Some(try_stmt.span),
        );

        let mut catch_jumps = Vec::new();
        let mut catch_finally_ranges: Vec<(u32, u32, Vec<u16>)> = Vec::new();

        // Prevent catch clauses from reusing try_ref_regs while references are still live
        self.allocator.exclude_from_free(&try_ref_regs);

        // Compile catch clauses
        for catch in &try_stmt.catch_clauses {
            let handler_pc = self.function.instructions.len() as u32;

            self.allocator.enter_scope();
            let catch_ref_mark = self.allocator.local_ref_alloc_history_len();
            self.allocator.begin_try_scope();
            let var_name = self.get_lexeme(catch.variable_name).to_string();
            let catch_reg = self.allocator.alloc_local(var_name)?;
            self.track_reference_register(catch_reg);

            let resolved_type_sym = match self.query_type(catch.exception_type.span()) {
                solix_common::types::Type::Class { symbol_name, .. } if !symbol_name.is_empty() => {
                    symbol_name
                }
                _ => self.get_lexeme(catch.exception_type.span()).to_string(),
            };
            let catch_type_symbol = if resolved_type_sym.is_empty() {
                None
            } else {
                Some(self.mangle_extern_class_symbol(&resolved_type_sym))
            };

            self.function
                .exception_handlers
                .push(ExceptionHandlerEntry {
                    try_start_pc,
                    try_end_pc,
                    catch_type_symbol,
                    catch_reg,
                    handler_pc,
                    finally_pc: None,
                    try_ref_regs: try_ref_regs.clone(),
                });

            if let Some(finally_block) = &try_stmt.finally_block {
                self.finally_stack.push(finally_block.clone());
            }

            self.try_temp_ref_stack.push(Vec::new());
            self.emit_block_statement(&catch.block, loop_stack)?;
            let catch_temp_refs = self.try_temp_ref_stack.pop().unwrap_or_default();
            self.allocator.end_try_scope();

            if try_stmt.finally_block.is_some() {
                self.finally_stack.pop();
            }

            let catch_end_pc = self.function.instructions.len() as u32;
            let mut catch_cleanup_regs: Vec<u16> = Vec::new();
            for &reg in self.allocator.local_ref_alloc_history_since(catch_ref_mark) {
                if !catch_cleanup_regs.contains(&reg) {
                    catch_cleanup_regs.push(reg);
                }
            }
            for reg in &catch_temp_refs {
                if !catch_cleanup_regs.contains(reg) {
                    catch_cleanup_regs.push(*reg);
                }
            }
            if try_stmt.finally_block.is_none()
                && let Some(enclosing_temps) = self.try_temp_ref_stack.last_mut()
            {
                for reg in catch_temp_refs {
                    if !enclosing_temps.contains(&reg) {
                        enclosing_temps.push(reg);
                    }
                }
            }
            for &try_reg in &try_ref_regs {
                if !catch_cleanup_regs.contains(&try_reg) {
                    catch_cleanup_regs.push(try_reg);
                }
            }
            catch_finally_ranges.push((handler_pc, catch_end_pc, catch_cleanup_regs));

            self.emit_block_exit_arc_cleanup();
            self.allocator.exit_scope();

            let exit_catch = self.emit_instruction(
                Instruction::format_c(OpCode::Jump, 0, 0, 0),
                Some(catch.span),
            );
            catch_jumps.push(exit_catch as usize);
        }

        self.allocator.return_to_free(&try_ref_regs);

        // If there's a finally block, compile it
        if let Some(finally_block) = &try_stmt.finally_block {
            let finally_pc = self.function.instructions.len() as u32;

            // Update finally_pc on all handlers registered for this try block
            for handler in &mut self.function.exception_handlers {
                if handler.try_start_pc == try_start_pc && handler.try_end_pc == try_end_pc {
                    handler.finally_pc = Some(finally_pc);
                }
            }

            // Also register an unwinding handler for unhandled exceptions in `try`
            let unwinding_catch_reg = maybe_pending_exception_register.unwrap_or(0);
            self.function
                .exception_handlers
                .push(ExceptionHandlerEntry {
                    try_start_pc,
                    try_end_pc,
                    catch_type_symbol: None,
                    catch_reg: unwinding_catch_reg,
                    handler_pc: finally_pc,
                    finally_pc: Some(finally_pc),
                    try_ref_regs: try_ref_regs.clone(),
                });

            // And register unwinding handlers so exceptions thrown/propagated inside `catch`
            // also execute `finally` exactly once before unwinding to the enclosing caller.
            for (catch_start, catch_end, catch_cleanup_regs) in catch_finally_ranges {
                if catch_end > catch_start {
                    self.function
                        .exception_handlers
                        .push(ExceptionHandlerEntry {
                            try_start_pc: catch_start,
                            try_end_pc: catch_end,
                            catch_type_symbol: None,
                            catch_reg: unwinding_catch_reg,
                            handler_pc: finally_pc,
                            finally_pc: Some(finally_pc),
                            try_ref_regs: catch_cleanup_regs,
                        });
                }
            }

            // Patch normal jumps to point to the normal finally execution
            let normal_target = self.function.instructions.len() as i32;
            let offset = normal_target - normal_jump as i32;
            self.patch_jump_offset(normal_jump as usize, offset);

            for catch_jump_index in catch_jumps {
                let jump_offset = normal_target - catch_jump_index as i32;
                self.patch_jump_offset(catch_jump_index, jump_offset);
            }

            // Emit inline finally block
            self.emit_block_statement(finally_block, loop_stack)?;

            if let Some(pending_register) = maybe_pending_exception_register {
                let skip_rethrow_jump = self.emit_instruction(
                    Instruction::format_c(OpCode::JumpIfFalse, 0, pending_register, 0),
                    Some(try_stmt.span),
                );
                self.emit_instruction(
                    Instruction::format_a(OpCode::Throw, 0, pending_register, 0, 0),
                    Some(try_stmt.span),
                );
                let after_rethrow_pc = self.function.instructions.len() as i32;
                let skip_offset = after_rethrow_pc - skip_rethrow_jump as i32;
                self.patch_jump_offset(skip_rethrow_jump as usize, skip_offset);
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadNull, 0, pending_register, 0),
                    Some(try_stmt.span),
                );
                self.allocator.free_temp(pending_register);
            }
        } else {
            // No finally block: patch normal jumps to point past all catch handlers
            let exit_pc = self.function.instructions.len() as i32;
            let offset = exit_pc - normal_jump as i32;
            self.patch_jump_offset(normal_jump as usize, offset);

            for catch_jump_index in catch_jumps {
                let jump_offset = exit_pc - catch_jump_index as i32;
                self.patch_jump_offset(catch_jump_index, jump_offset);
            }
        }

        Ok(())
    }

    /// Compiles an exception throw statement (`throw expr;`).
    ///
    /// # Errors
    /// Returns `EmissionError` if expression compilation fails.
    pub fn emit_throw_statement(
        &mut self,
        throw_stmt: &ThrowStatement,
    ) -> Result<(), EmissionError> {
        let r_val = self.emit_expression(&throw_stmt.expression, None)?;
        self.emit_instruction(
            Instruction::format_a(OpCode::Throw, 0, r_val, 0, 0),
            Some(throw_stmt.span),
        );
        self.allocator.free_temp(r_val);
        Ok(())
    }
}
