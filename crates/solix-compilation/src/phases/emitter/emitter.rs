//! Register-based bytecode emitter walking bound AST expressions and generating 64-bit instructions.

#![forbid(unsafe_code)]

use crate::phases::binder::layout::ClassLayout;
use crate::phases::emitter::constant_pool::ConstantPoolBuilder;
use crate::phases::emitter::register_allocator::RegisterAllocator;
use crate::phases::emitter::static_layout::StaticLayout;
use crate::phases::lexing::TokenKind;
use crate::phases::parser::statements::expressions::{Expression, LiteralValue};
use solix_common::bytecode::{CompiledFunction, Instruction, OpCode};
use solix_common::diagnostics::EmissionError;
use solix_common::span::Span;
use solix_common::types::{PrimitiveKind, Type};
use std::collections::{HashMap, HashSet};

/// Bytecode emitter context for transforming expressions and statements into virtual register instructions.
pub struct Emitter<'ctx> {
    /// Function descriptor currently being compiled.
    pub function: &'ctx mut CompiledFunction,
    /// Register allocator managing local variables and temporary registers.
    pub allocator: &'ctx mut RegisterAllocator,
    /// Shared constant pool manager.
    pub pool: &'ctx mut ConstantPoolBuilder,
    /// Semantic types of AST nodes mapped by span (from semantic binding phase).
    pub node_types: Option<&'ctx HashMap<Span, Type>>,
    /// Per-monomorphized-class expression types keyed by `(class_fqn, Span)`.
    pub monomorphized_node_types: Option<&'ctx HashMap<(String, Span), Type>>,
    /// Source code contents indexed by source_id.
    pub sources: Option<&'ctx [String]>,
    /// Module static memory partition layout.
    pub static_layout: Option<&'ctx StaticLayout>,
    /// Class memory layouts indexed by class name.
    pub class_layouts: Option<&'ctx HashMap<String, ClassLayout>>,
    /// Function indices indexed by function signature symbol.
    pub function_ids: Option<&'ctx HashMap<String, u32>>,
    /// Non-virtual concrete method targets indexed by `(vtable_id, slot_index) -> func_id`.
    pub direct_method_targets: Option<&'ctx HashMap<(u32, usize), u32>>,
    /// Binder-resolved call/constructor targets indexed by AST call site span.
    pub resolved_call_targets: Option<&'ctx HashMap<Span, u32>>,
    /// Enum variant constant values indexed by fully qualified symbol (e.g. `Color::Red` -> 0).
    pub enum_variants: Option<&'ctx HashMap<String, u32>>,
    /// Synthesized functions (such as compiled lambda closure bodies) to append to the module.
    pub synthesized_functions: Option<&'ctx mut Vec<CompiledFunction>>,
    /// Active finally block statements for inlining during early returns, breaks, or continues.
    pub finally_stack: Vec<crate::phases::parser::statements::control_flow::BlockStatement>,
    /// Superclass destructor function ID when emitting a subclass destructor (`~Derived()`).
    pub active_super_destructor: Option<u32>,
    /// Optional symbol of the enclosing class currently being emitted.
    pub enclosing_class: Option<String>,
    /// Optional effective package prefix for the active source file (e.g. `"pong"` or `"pong::physics"`).
    pub package_prefix: Option<String>,
    /// Optional content-addressed `<pkg>#<sha256_16>::...` external symbol mangler.
    pub external_mangler:
        Option<&'ctx crate::phases::emitter::external_mangler::ExternalSymbolMangler>,
    /// Per-file import alias / imported leaf -> canonical qualified symbol map (`alpha_bonus -> lib_alpha::compute_bonus`).
    pub import_aliases: Option<&'ctx HashMap<String, String>>,
    /// External array element class symbols indexed by `(function_symbol, instruction_pc)`.
    pub extern_array_elem_symbols:
        Option<&'ctx std::cell::RefCell<HashMap<(String, usize), String>>>,
    /// Per-function attributed block ordinals keyed by `(source_id, block.span)`.
    pub block_index_by_span: Option<&'ctx HashMap<(u16, Span), u32>>,
    /// Local variable names initialized with guaranteed non-null references and never reassigned.
    pub non_null_locals: HashSet<String>,
    /// Local variable names that may be reassigned or declared nullable within the current function.
    pub unsafe_non_null_locals: HashSet<String>,
    /// Stack of temporary reference registers allocated inside active `try` blocks.
    pub try_temp_ref_stack: Vec<Vec<u16>>,
}

impl<'ctx> Emitter<'ctx> {
    /// Creates a new emitter instance for the target function.
    pub fn new(
        function: &'ctx mut CompiledFunction,
        allocator: &'ctx mut RegisterAllocator,
        pool: &'ctx mut ConstantPoolBuilder,
    ) -> Self {
        Self {
            function,
            allocator,
            pool,
            node_types: None,
            monomorphized_node_types: None,
            sources: None,
            static_layout: None,
            class_layouts: None,
            function_ids: None,
            direct_method_targets: None,
            resolved_call_targets: None,
            enum_variants: None,
            synthesized_functions: None,
            finally_stack: Vec::new(),
            active_super_destructor: None,
            enclosing_class: None,
            package_prefix: None,
            external_mangler: None,
            import_aliases: None,
            extern_array_elem_symbols: None,
            block_index_by_span: None,
            non_null_locals: HashSet::new(),
            unsafe_non_null_locals: HashSet::new(),
            try_temp_ref_stack: Vec::new(),
        }
    }

    /// Records a temporary reference register allocated inside the innermost `try` block.
    pub fn record_try_temp_ref(&mut self, reg: u16) {
        if let Some(frame) = self.try_temp_ref_stack.last_mut()
            && !frame.contains(&reg)
        {
            frame.push(reg);
        }
    }

    /// Emits `DecRef` for a temporary reference register and clears it with `LoadNull` when
    /// inside a `try` block so catch-handler unwinding cannot double-free recycled slots.
    pub fn emit_try_temp_dec_ref(&mut self, reg: u16, span: Option<Span>) {
        self.emit_instruction(Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0), span);
        if !self.try_temp_ref_stack.is_empty() {
            self.emit_instruction(Instruction::format_a(OpCode::LoadNull, 0, reg, 0, 0), span);
        }
    }

    /// Registers a register index as an ARC reference-counted heap pointer.
    pub fn track_reference_register(&mut self, reg: u16) {
        self.allocator.mark_ref_register(reg);
        if !self.function.reference_registers.contains(&reg) {
            self.function.reference_registers.push(reg);
            self.function.reference_registers.sort_unstable();
        }
    }

    /// Emits all active finally blocks in LIFO order for early jumps (returns, breaks, continues).
    ///
    /// # Errors
    /// Returns `EmissionError` if finally block compilation fails.
    pub fn emit_active_finally_blocks(&mut self) -> Result<(), EmissionError> {
        let mut loop_stack = Vec::new();
        self.emit_active_finally_blocks_up_to(0, &mut loop_stack)
    }

    /// Emits active finally blocks down to `target_depth` in LIFO order.
    ///
    /// Temporarily truncates `finally_stack` during recursive emission to prevent re-entrant emission
    /// and compiler stack overflows when finally blocks contain `return`, `break`, or `continue`.
    /// Propagates the enclosing `loop_stack` so `break`/`continue` inside an inlined `finally`
    /// block patches against the real enclosing loop or switch rather than emitting `Jump 0`.
    ///
    /// # Errors
    /// Returns `EmissionError` if finally block compilation fails.
    pub fn emit_active_finally_blocks_up_to(
        &mut self,
        target_depth: usize,
        loop_stack: &mut Vec<crate::phases::emitter::control_flow::LoopContext>,
    ) -> Result<(), EmissionError> {
        let current_depth = self.finally_stack.len();
        if current_depth <= target_depth {
            return Ok(());
        }

        // Pop one block at a time so early control flow (`return`/`break`/`continue`) inside an
        // inner `finally` block still unwinds enclosing outer `finally` blocks on the stack.
        let mut popped_blocks = Vec::with_capacity(current_depth - target_depth);
        while self.finally_stack.len() > target_depth {
            if let Some(block_statement) = self.finally_stack.pop() {
                let emit_result = self.emit_block_statement(&block_statement, loop_stack);
                popped_blocks.push(block_statement);
                if let Err(emission_error) = emit_result {
                    while let Some(saved_block) = popped_blocks.pop() {
                        self.finally_stack.push(saved_block);
                    }
                    return Err(emission_error);
                }
            }
        }

        while let Some(saved_block) = popped_blocks.pop() {
            self.finally_stack.push(saved_block);
        }
        Ok(())
    }

    /// Emits a `CallDirect` to the superclass destructor passing `this` (`r0`), ensuring
    /// inherited cleanup runs on both fallthrough and early `return;` inside `~Derived()`.
    pub fn emit_super_destructor_call(
        &mut self,
        super_func_id: u32,
        span: Option<Span>,
    ) -> Result<(), EmissionError> {
        let arg_base = self.allocator.alloc_window(1)?;
        self.emit_instruction(Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0), span);
        let dummy = self.allocator.alloc_temp()?;
        self.emit_instruction(
            Instruction::format_call(OpCode::CallDirect, dummy, super_func_id as u16, arg_base, 1),
            span,
        );
        self.allocator.free_temp(dummy);
        self.allocator.free_window(arg_base, 1);
        Ok(())
    }

    /// Emits `DEC_REF` instructions for all reference registers in the current lexical scope upon exit,
    /// clearing each released slot to `null` so recycled registers never retain stale pointers.
    pub fn emit_block_exit_arc_cleanup(&mut self) {
        if let Some(allocated) = self.allocator.current_scope_allocated() {
            for reg in allocated {
                if self.allocator.is_active_ref(reg) {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0),
                        None,
                    );
                    self.emit_instruction(Instruction::format_b(OpCode::LoadNull, 0, reg, 0), None);
                }
            }
        }
    }

    /// Emits `DEC_REF` instructions for reference registers in current lexical scope upon exit, preserving `preserve_reg`.
    pub fn emit_block_exit_arc_cleanup_except(&mut self, preserve_reg: Option<u16>) {
        if let Some(allocated) = self.allocator.current_scope_allocated() {
            for reg in allocated {
                if self.allocator.is_active_ref(reg) && Some(reg) != preserve_reg {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0),
                        None,
                    );
                    self.emit_instruction(Instruction::format_b(OpCode::LoadNull, 0, reg, 0), None);
                }
            }
        }
    }

    /// Emits `DEC_REF` cleanup for all active reference variables across all scopes upon return.
    ///
    /// Preserves the returned register `ret_reg` without decrementing it.
    pub fn emit_return_arc_cleanup(&mut self, ret_reg: Option<u16>) {
        for reg in self.allocator.all_allocated_registers() {
            if self.allocator.is_active_ref(reg) && Some(reg) != ret_reg {
                self.emit_instruction(Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0), None);
            }
        }
    }

    /// Attaches synthesized functions buffer for collecting lambda bodies.
    #[must_use]
    pub fn with_synthesized_functions(
        mut self,
        synthesized_functions: &'ctx mut Vec<CompiledFunction>,
    ) -> Self {
        self.synthesized_functions = Some(synthesized_functions);
        self
    }

    /// Attaches class layouts for object instantiation and field offset resolution.
    #[must_use]
    pub fn with_class_layouts(mut self, class_layouts: &'ctx HashMap<String, ClassLayout>) -> Self {
        self.class_layouts = Some(class_layouts);
        self
    }

    /// Attaches function indices for direct call targets.
    #[must_use]
    pub fn with_function_ids(mut self, function_ids: &'ctx HashMap<String, u32>) -> Self {
        self.function_ids = Some(function_ids);
        self
    }

    /// Attaches enum variant constants for direct constant loading.
    #[must_use]
    pub fn with_enum_variants(mut self, enum_variants: &'ctx HashMap<String, u32>) -> Self {
        self.enum_variants = Some(enum_variants);
        self
    }

    /// Attaches module static memory partition layout.
    #[must_use]
    pub fn with_static_layout(mut self, static_layout: &'ctx StaticLayout) -> Self {
        self.static_layout = Some(static_layout);
        self
    }

    /// Attaches semantic node types from binder artifacts.
    #[must_use]
    pub fn with_node_types(mut self, node_types: &'ctx HashMap<Span, Type>) -> Self {
        self.node_types = Some(node_types);
        self
    }

    /// Attaches per-monomorphized-class semantic node types from binder artifacts.
    #[must_use]
    pub fn with_monomorphized_node_types(
        mut self,
        monomorphized_node_types: &'ctx HashMap<(String, Span), Type>,
    ) -> Self {
        self.monomorphized_node_types = Some(monomorphized_node_types);
        self
    }

    /// Attaches source files for lexeme extraction.
    #[must_use]
    pub fn with_sources(mut self, sources: &'ctx [String]) -> Self {
        self.sources = Some(sources);
        self
    }

    /// Attaches the enclosing class symbol name for resolving `this` member accesses.
    #[must_use]
    pub fn with_enclosing_class(mut self, enclosing_class: impl Into<String>) -> Self {
        self.enclosing_class = Some(enclosing_class.into());
        self
    }

    /// Attaches the effective package prefix for qualifying synthesized lambda symbols.
    #[must_use]
    pub fn with_package_prefix(mut self, package_prefix: impl Into<String>) -> Self {
        let prefix = package_prefix.into();
        if !prefix.trim().is_empty() {
            self.package_prefix = Some(prefix);
        }
        self
    }

    /// Attaches the content-addressed external dependency mangler.
    #[must_use]
    pub fn with_external_mangler(
        mut self,
        external_mangler: &'ctx crate::phases::emitter::external_mangler::ExternalSymbolMangler,
    ) -> Self {
        self.external_mangler = Some(external_mangler);
        self
    }

    /// Attaches the per-file import alias table (`alias_or_leaf -> pkg::symbol`).
    #[must_use]
    pub fn with_import_aliases(mut self, import_aliases: &'ctx HashMap<String, String>) -> Self {
        self.import_aliases = Some(import_aliases);
        self
    }

    pub(crate) fn resolve_import_alias(&self, symbol: &str) -> String {
        if let Some(aliases) = self.import_aliases {
            if let Some(target) = aliases.get(symbol) {
                return target.clone();
            }
            if let Some((head, rest)) = symbol.split_once("::")
                && let Some(target) = aliases.get(head)
            {
                return format!("{target}::{rest}");
            }
        }
        symbol.to_string()
    }

    pub(crate) fn mangle_extern_class_symbol(&self, class_symbol: &str) -> String {
        let resolved = self.resolve_import_alias(class_symbol);
        self.external_mangler.map_or_else(
            || resolved.clone(),
            |mangler| mangler.mangle_extern_class(&resolved),
        )
    }

    pub(crate) fn mangle_extern_static_symbol(&self, static_symbol: &str) -> String {
        let resolved = self.resolve_import_alias(static_symbol);
        self.external_mangler.map_or_else(
            || resolved.clone(),
            |mangler| mangler.mangle_extern_static(&resolved),
        )
    }

    pub(crate) fn mangle_extern_constructor_call(
        &self,
        class_symbol: &str,
        arguments: &[Expression],
    ) -> String {
        let resolved = self.resolve_import_alias(class_symbol);
        let arg_types: Vec<Type> = arguments
            .iter()
            .map(|arg| self.query_type(arg.span()))
            .collect();
        let (_, _, compact_sigs) = self.build_signature_variants(arguments);
        if let Some(mangler) = self.external_mangler {
            mangler.mangle_extern_constructor(&resolved, &arg_types, Some(&compact_sigs))
        } else if arguments.is_empty() {
            format!("{resolved}::{}/0", solix_common::CTOR_SYMBOL)
        } else {
            format!("{resolved}::{}({compact_sigs})", solix_common::CTOR_SYMBOL)
        }
    }

    pub(crate) fn mangle_extern_function_call(
        &self,
        base_symbol: &str,
        arguments: &[Expression],
        arity: usize,
    ) -> String {
        let resolved = self.resolve_import_alias(base_symbol);
        let arg_types: Vec<Type> = arguments
            .iter()
            .map(|arg| self.query_type(arg.span()))
            .collect();
        let (_, _, compact_sigs) = self.build_signature_variants(arguments);
        if let Some(mangler) = self.external_mangler {
            let fallback = if compact_sigs.is_empty() {
                None
            } else {
                Some(compact_sigs.as_str())
            };
            mangler.mangle_extern_call(&resolved, &arg_types, arity, fallback)
        } else if arguments.is_empty() {
            format!("{resolved}/{arity}")
        } else {
            format!("{resolved}({compact_sigs})")
        }
    }

    /// Attaches precomputed devirtualized concrete method targets `(vtable_id, slot) -> func_id`.
    #[must_use]
    pub fn with_direct_method_targets(
        mut self,
        direct_method_targets: &'ctx HashMap<(u32, usize), u32>,
    ) -> Self {
        self.direct_method_targets = Some(direct_method_targets);
        self
    }

    /// Attaches binder-resolved call targets indexed by call site AST span.
    #[must_use]
    pub fn with_resolved_call_targets(
        mut self,
        resolved_call_targets: &'ctx HashMap<Span, u32>,
    ) -> Self {
        self.resolved_call_targets = Some(resolved_call_targets);
        self
    }

    /// Pre-scans a function block to identify any local variable names that are reassigned or declared nullable.
    pub fn populate_reassigned_locals_from_block(
        &mut self,
        block: &crate::phases::parser::statements::control_flow::BlockStatement,
    ) {
        self.populate_reassigned_locals_from_statements(&block.statements);
    }

    /// Pre-scans statements to record local variable names that are reassigned or potentially nullable.
    pub fn populate_reassigned_locals_from_statements(
        &mut self,
        statements: &[crate::phases::parser::statements::Statement],
    ) {
        use crate::phases::parser::statements::Statement;
        for statement in statements {
            match statement {
                Statement::Block(inner_block) => {
                    self.populate_reassigned_locals_from_statements(&inner_block.statements);
                }
                Statement::If(if_stmt) => {
                    self.collect_unsafe_locals_in_expr(&if_stmt.condition);
                    self.populate_reassigned_locals_from_statements(&[if_stmt
                        .then_branch
                        .as_ref()
                        .clone()]);
                    if let Some(else_branch) = &if_stmt.else_branch {
                        self.populate_reassigned_locals_from_statements(&[else_branch
                            .as_ref()
                            .clone()]);
                    }
                }
                Statement::While(while_stmt) => {
                    self.collect_unsafe_locals_in_expr(&while_stmt.condition);
                    self.populate_reassigned_locals_from_statements(&[while_stmt
                        .body
                        .as_ref()
                        .clone()]);
                }
                Statement::DoWhile(do_while) => {
                    self.collect_unsafe_locals_in_expr(&do_while.condition);
                    self.populate_reassigned_locals_from_statements(&[do_while
                        .body
                        .as_ref()
                        .clone()]);
                }
                Statement::For(for_stmt) => {
                    if let Some(init) = &for_stmt.initializer {
                        self.populate_reassigned_locals_from_statements(&[init.as_ref().clone()]);
                    }
                    if let Some(cond) = &for_stmt.condition {
                        self.collect_unsafe_locals_in_expr(cond);
                    }
                    if let Some(update) = &for_stmt.update {
                        self.collect_unsafe_locals_in_expr(update);
                    }
                    self.populate_reassigned_locals_from_statements(&[for_stmt
                        .body
                        .as_ref()
                        .clone()]);
                }
                Statement::Switch(switch_stmt) => {
                    self.collect_unsafe_locals_in_expr(&switch_stmt.discriminant);
                    for case_clause in &switch_stmt.cases {
                        self.collect_unsafe_locals_in_expr(&case_clause.case_value);
                        self.populate_reassigned_locals_from_statements(&case_clause.statements);
                    }
                    if let Some(default_stmts) = &switch_stmt.default_case {
                        self.populate_reassigned_locals_from_statements(default_stmts);
                    }
                }
                Statement::Try(try_stmt) => {
                    self.populate_reassigned_locals_from_statements(&try_stmt.try_block.statements);
                    for clause in &try_stmt.catch_clauses {
                        let catch_name = self.get_lexeme(clause.variable_name).to_string();
                        self.unsafe_non_null_locals.insert(catch_name);
                        self.populate_reassigned_locals_from_statements(&clause.block.statements);
                    }
                    if let Some(finally_block) = &try_stmt.finally_block {
                        self.populate_reassigned_locals_from_statements(&finally_block.statements);
                    }
                }
                Statement::VariableDeclaration(var_decl) => {
                    let var_name = self.get_lexeme(var_decl.name_span).to_string();
                    let non_null_init = var_decl
                        .initializer
                        .as_ref()
                        .is_some_and(is_static_non_null_literal_or_alloc);
                    if !non_null_init {
                        self.unsafe_non_null_locals.insert(var_name);
                    }
                    if let Some(init_expr) = &var_decl.initializer {
                        self.collect_unsafe_locals_in_expr(init_expr);
                    }
                }
                Statement::Expression(expr_stmt) => {
                    self.collect_unsafe_locals_in_expr(&expr_stmt.expression);
                }
                Statement::Return(ret_stmt) => {
                    if let Some(ret_val) = &ret_stmt.value {
                        self.collect_unsafe_locals_in_expr(ret_val);
                    }
                }
                Statement::Throw(throw_stmt) => {
                    self.collect_unsafe_locals_in_expr(&throw_stmt.expression);
                }
                Statement::Assert(assert_stmt) => {
                    self.collect_unsafe_locals_in_expr(&assert_stmt.condition);
                }
                Statement::Exit(exit_stmt) => {
                    self.collect_unsafe_locals_in_expr(&exit_stmt.code);
                }
                _ => {}
            }
        }
    }

    pub(super) fn collect_unsafe_locals_in_expr(&mut self, expr: &Expression) {
        match expr {
            Expression::Assignment { target, value, .. } => {
                if let Expression::Identifier { span } = target.as_ref() {
                    let target_name = self.get_lexeme(*span).to_string();
                    self.unsafe_non_null_locals.insert(target_name);
                }
                self.collect_unsafe_locals_in_expr(target);
                self.collect_unsafe_locals_in_expr(value);
            }
            Expression::Unary {
                operator, operand, ..
            } => {
                if matches!(
                    operator,
                    TokenKind::OperatorIncrement | TokenKind::OperatorDecrement
                ) && let Expression::Identifier { span } = operand.as_ref()
                {
                    let target_name = self.get_lexeme(*span).to_string();
                    self.unsafe_non_null_locals.insert(target_name);
                }
                self.collect_unsafe_locals_in_expr(operand);
            }
            Expression::Binary { left, right, .. } => {
                self.collect_unsafe_locals_in_expr(left);
                self.collect_unsafe_locals_in_expr(right);
            }
            Expression::MemberAccess { object, .. } => {
                self.collect_unsafe_locals_in_expr(object);
            }
            Expression::MethodCall {
                callee, arguments, ..
            } => {
                self.collect_unsafe_locals_in_expr(callee);
                for arg in arguments {
                    self.collect_unsafe_locals_in_expr(arg);
                }
            }
            Expression::ArrayAccess { array, index, .. } => {
                self.collect_unsafe_locals_in_expr(array);
                self.collect_unsafe_locals_in_expr(index);
            }
            Expression::ArrayCreation { size, .. } => {
                self.collect_unsafe_locals_in_expr(size);
            }
            Expression::ArrayLiteral { elements, .. } => {
                for element in elements {
                    self.collect_unsafe_locals_in_expr(element);
                }
            }
            Expression::NewInstance { arguments, .. } => {
                for arg in arguments {
                    self.collect_unsafe_locals_in_expr(arg);
                }
            }
            Expression::Cast { expression, .. } | Expression::Instanceof { expression, .. } => {
                self.collect_unsafe_locals_in_expr(expression);
            }
            Expression::Ternary {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                self.collect_unsafe_locals_in_expr(condition);
                self.collect_unsafe_locals_in_expr(then_branch);
                self.collect_unsafe_locals_in_expr(else_branch);
            }
            _ => {}
        }
    }

    /// Returns `true` if `expr` is provably non-null at runtime (`this`, `new ...`, array/string allocs, or tracked non-null local).
    #[must_use]
    pub fn is_guaranteed_non_null(&self, expr: &Expression) -> bool {
        match expr {
            Expression::Identifier { span } => {
                let name = self.get_lexeme(*span);
                name == "this" || self.non_null_locals.contains(name)
            }
            _ => is_static_non_null_literal_or_alloc(expr),
        }
    }

    /// Resolves the exact string slice from source code for the given span.
    #[must_use]
    pub fn get_lexeme(&self, span: Span) -> &str {
        if let Some(sources) = self.sources {
            let src_idx = span.id as usize;
            if src_idx < sources.len() {
                let code = &sources[src_idx];
                let start = span.start as usize;
                let end = span.end as usize;
                if start <= end && end <= code.len() {
                    return &code[start..end];
                }
            }
        }
        ""
    }

    /// Emits a single instruction and records its source span in the function's source map.
    pub fn emit_instruction(&mut self, instruction: Instruction, span: Option<Span>) -> u32 {
        self.function.emit(instruction, span)
    }

    /// Recursively evaluates an expression, storing its result into `target_reg`.
    ///
    /// If `target_reg` is `None`, a temporary scratch register is allocated and returned.
    /// The caller is responsible for freeing the returned temporary register if applicable.
    ///
    /// # Errors
    /// Returns `EmissionError` if register limits or constant limits are exceeded.
    pub fn emit_expression(
        &mut self,
        expr: &Expression,
        target_reg: Option<u16>,
    ) -> Result<u16, EmissionError> {
        match expr {
            Expression::Literal { span, value } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_literal(dst, value, *span)?;
                Ok(dst)
            }

            Expression::Identifier { span } => {
                let name = self.get_lexeme(*span).to_string();
                if let Some(local_reg) = self.allocator.lookup_local(&name) {
                    if let Some(dst) = target_reg {
                        if dst != local_reg {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, local_reg, 0),
                                Some(*span),
                            );
                        }
                        Ok(dst)
                    } else {
                        Ok(local_reg)
                    }
                } else if let Some(r_this) = self.allocator.lookup_local("this")
                    && let Some((offset, field_tag, is_weak)) = self.resolve_this_field_info(&name)
                {
                    let weak_flag = if is_weak {
                        solix_common::bytecode::instruction::FLAG_WEAK
                    } else {
                        0
                    };
                    let flags = (field_tag << 1) | weak_flag;
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::GetField, flags, dst, r_this, offset),
                        Some(*span),
                    );
                    Ok(dst)
                } else if let Some(&func_id) = self.function_ids.and_then(|ids| ids.get(&name)) {
                    // Top-level or static function referenced as a first-class function pointer
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_call(OpCode::PackClosure, dst, func_id as u16, 0, 0),
                        Some(*span),
                    );
                    Ok(dst)
                } else if let Some(slot) = self.resolve_static_slot(&name) {
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStatic, 0, dst, slot),
                        Some(*span),
                    );
                    Ok(dst)
                } else if self
                    .node_types
                    .and_then(|types| types.get(span))
                    .is_some_and(|resolved_type| {
                        matches!(resolved_type, Type::FunctionPointer { .. })
                    })
                {
                    Err(EmissionError::SymbolNotFound { symbol: name })
                } else {
                    let mangled_static = self.mangle_extern_static_symbol(&name);
                    let const_idx = self.pool.add_string(&mangled_static)?;
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStaticGlobal, 0, dst, const_idx as u32),
                        Some(*span),
                    );
                    Ok(dst)
                }
            }

            Expression::Binary {
                span,
                left,
                operator,
                right,
            } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_binary(dst, left, *operator, right, *span)?;
                Ok(dst)
            }

            Expression::Unary {
                span,
                operator,
                operand,
                is_prefix,
            } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_unary(dst, *operator, operand, *is_prefix, *span)?;
                Ok(dst)
            }

            Expression::Assignment {
                span,
                target,
                operator,
                value,
            } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_assignment(Some(dst), target, *operator, value, *span)?;
                Ok(dst)
            }

            Expression::Ternary {
                span,
                condition,
                then_branch,
                else_branch,
            } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_ternary(dst, condition, then_branch, else_branch, *span)?;
                Ok(dst)
            }

            Expression::Cast {
                span,
                expression,
                target_type,
            } => {
                let dst = self.resolve_dst(target_reg)?;
                let has_known_expr_type = self
                    .node_types
                    .and_then(|types| types.get(&expression.span()))
                    .is_some();
                let expr_type = self.query_type(expression.span());
                let result_type = self.query_type(*span);
                if has_known_expr_type
                    && self.get_lexeme(target_type.span()) != "string"
                    && let Expression::Literal { value, .. } = &**expression
                    && self.try_emit_folded_numeric_cast(dst, value, &result_type, *span)?
                {
                    return Ok(dst);
                }
                let src = self.emit_expression(expression, None)?;
                let is_dynamic_tuple_access =
                    if let Expression::ArrayAccess { array, .. } = &**expression {
                        matches!(
                            self.query_type(array.span()).unwrap_alias(),
                            Type::Primitive(PrimitiveKind::TuplePrimitive) | Type::Tuple(_)
                        ) || self
                            .node_types
                            .and_then(|types| types.get(&array.span()))
                            .is_none()
                    } else {
                        false
                    };

                let has_known_result_type =
                    self.node_types.and_then(|types| types.get(span)).is_some();
                if self.get_lexeme(target_type.span()) == "string" {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::CastCheck, 13, dst, src, 0),
                        Some(*span),
                    );
                } else if !has_known_result_type {
                    let type_lexeme = self.get_lexeme(target_type.span()).trim();
                    let generic_substitutions = self.get_enclosing_generic_substitutions();
                    let resolved_name = generic_substitutions
                        .get(type_lexeme)
                        .map(|name| name.as_str())
                        .unwrap_or(type_lexeme);
                    let base_name = resolved_name.split('<').next().unwrap_or(resolved_name);
                    let simple = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
                    if let Some(extern_sym) = self
                        .resolve_extern_class_symbol(resolved_name)
                        .or_else(|| self.resolve_extern_class_symbol(base_name))
                        .or_else(|| self.resolve_extern_class_symbol(simple))
                    {
                        let const_idx = self.pool.add_string(&extern_sym)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::CastCheck, 14, dst, src, const_idx),
                            Some(*span),
                        );
                    } else {
                        let type_tag = self.resolve_type_tag(resolved_name);
                        if (type_tag & 0x80) == 0 && type_tag > 0 {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::CastCheck, type_tag, dst, src, 0),
                                Some(*span),
                            );
                        } else {
                            let vtable_id = self
                                .class_layouts
                                .and_then(|layouts| {
                                    layouts
                                        .get(resolved_name)
                                        .or_else(|| layouts.get(base_name))
                                        .or_else(|| layouts.get(simple))
                                })
                                .map(|layout| layout.vtable_id as u16)
                                .unwrap_or(0);
                            if vtable_id > 0 {
                                self.emit_instruction(
                                    Instruction::format_a(
                                        OpCode::CastCheck,
                                        0,
                                        dst,
                                        src,
                                        vtable_id,
                                    ),
                                    Some(*span),
                                );
                            } else if dst != src {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, src, 0),
                                    Some(*span),
                                );
                            }
                        }
                    }
                } else if has_known_expr_type
                    && !is_dynamic_tuple_access
                    && ((matches!(expr_type.unwrap_alias(), Type::Enum { .. })
                        && matches!(
                            result_type.unwrap_alias(),
                            Type::Primitive(PrimitiveKind::Int32 | PrimitiveKind::UInt32)
                        ))
                        || (expr_type.unwrap_alias() == result_type.unwrap_alias()
                            && matches!(
                                result_type.unwrap_alias(),
                                Type::Enum { .. } | Type::Primitive(_)
                            )))
                {
                    if dst != src {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, dst, src, 0),
                            Some(*span),
                        );
                    }
                } else if has_known_expr_type
                    && !is_dynamic_tuple_access
                    && self.emit_numeric_conversion(dst, src, &expr_type, &result_type, *span)?
                {
                } else if let Type::Class {
                    ref symbol_name, ..
                }
                | Type::Interface {
                    ref symbol_name, ..
                } = result_type
                {
                    let base_name = symbol_name.split('<').next().unwrap_or(symbol_name);
                    let simple = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
                    let extern_class_symbol = self
                        .resolve_extern_class_symbol(symbol_name)
                        .or_else(|| self.resolve_extern_class_symbol(base_name))
                        .or_else(|| self.resolve_extern_class_symbol(simple));
                    if let Some(extern_sym) = extern_class_symbol {
                        let const_idx = self.pool.add_string(&extern_sym)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::CastCheck, 14, dst, src, const_idx),
                            Some(*span),
                        );
                    } else {
                        let vtable_id = self
                            .class_layouts
                            .and_then(|layouts| {
                                layouts
                                    .get(symbol_name)
                                    .or_else(|| layouts.get(base_name))
                                    .or_else(|| layouts.get(simple))
                            })
                            .map(|layout| layout.vtable_id as u16)
                            .unwrap_or(0);
                        if vtable_id > 0 {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::CastCheck, 0, dst, src, vtable_id),
                                Some(*span),
                            );
                        } else {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, src, 0),
                                Some(*span),
                            );
                        }
                    }
                } else if matches!(
                    result_type,
                    Type::GenericParameter { .. } | Type::Unresolved(_)
                ) {
                    let type_lexeme = self.get_lexeme(target_type.span());
                    let generic_substitutions = self.get_enclosing_generic_substitutions();
                    let resolved_name = generic_substitutions
                        .get(type_lexeme)
                        .map(|name| name.as_str())
                        .unwrap_or(type_lexeme);
                    let type_tag = self.resolve_type_tag(resolved_name);
                    if type_tag != 0x80 && type_tag > 0 {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::CastCheck, type_tag, dst, src, 0),
                            Some(*span),
                        );
                    } else {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, dst, src, 0),
                            Some(*span),
                        );
                    }
                } else {
                    let type_tag = self.resolve_type_tag_for_type(&result_type);
                    self.emit_instruction(
                        Instruction::format_a(OpCode::CastCheck, type_tag, dst, src, 0),
                        Some(*span),
                    );
                }

                if target_reg.is_none() || src != dst {
                    self.allocator.free_temp(src);
                }
                Ok(dst)
            }

            Expression::MemberAccess {
                span,
                object,
                member_span,
                is_scope_resolution,
            } if *is_scope_resolution => {
                let dst = self.resolve_dst(target_reg)?;
                let obj_name = self.get_lexeme(object.span());
                let member_name = self.get_lexeme(*member_span);
                let full_sym = format!("{obj_name}::{member_name}");

                if let Some(&variant_val) = self.enum_variants.and_then(|ev| ev.get(&full_sym)) {
                    self.emit_instruction(
                        Instruction::format_b_signed(OpCode::LoadI32, 0, dst, variant_val as i32),
                        Some(*span),
                    );
                    return Ok(dst);
                }

                if let Some(&func_id) = self.function_ids.and_then(|ids| ids.get(&full_sym)) {
                    self.emit_instruction(
                        Instruction::format_call(OpCode::PackClosure, dst, func_id as u16, 0, 0),
                        Some(*span),
                    );
                    return Ok(dst);
                }

                if let Some(slot) = self
                    .static_layout
                    .and_then(|layout| layout.lookup_slot(&full_sym))
                {
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStatic, 0, dst, slot),
                        Some(*span),
                    );
                } else if self
                    .node_types
                    .and_then(|types| types.get(span))
                    .is_some_and(|resolved_type| {
                        matches!(resolved_type, Type::FunctionPointer { .. })
                    })
                {
                    return Err(EmissionError::SymbolNotFound { symbol: full_sym });
                } else {
                    let mangled_static = self.mangle_extern_static_symbol(&full_sym);
                    let const_idx = self.pool.add_string(&mangled_static)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStaticGlobal, 0, dst, const_idx as u32),
                        Some(*span),
                    );
                }
                Ok(dst)
            }

            Expression::MemberAccess {
                span,
                object,
                member_span,
                is_scope_resolution: false,
            } => {
                let obj_name = self.get_lexeme(object.span());
                let member_name = self.get_lexeme(*member_span).to_string();
                let full_sym = format!("{obj_name}::{member_name}");

                if let Some(&variant_val) = self.enum_variants.and_then(|ev| ev.get(&full_sym)) {
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_b_signed(OpCode::LoadI32, 0, dst, variant_val as i32),
                        Some(*span),
                    );
                    return Ok(dst);
                }

                if let Some(&func_id) = self.function_ids.and_then(|ids| ids.get(&full_sym)) {
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_call(OpCode::PackClosure, dst, func_id as u16, 0, 0),
                        Some(*span),
                    );
                    return Ok(dst);
                }

                if let Some(slot) = self
                    .static_layout
                    .and_then(|layout| layout.lookup_slot(&full_sym))
                {
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStatic, 0, dst, slot),
                        Some(*span),
                    );
                    return Ok(dst);
                }
                if member_name == "length"
                    && (matches!(self.query_type(object.span()), Type::Array { .. })
                        || matches!(self.query_type(object.span()), Type::Tuple(_))
                        || matches!(
                            self.query_type(object.span()),
                            Type::Primitive(PrimitiveKind::TuplePrimitive)
                        )
                        || matches!(
                            self.query_type(object.span()),
                            Type::Class { ref symbol_name, .. }
                                if symbol_name == "std.string"
                                    || symbol_name == "std::string"
                                    || symbol_name == "string"
                        ))
                {
                    let r_obj = self.emit_expression(object, None)?;
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::ArrayLength, 0, dst, r_obj, 0),
                        Some(*span),
                    );
                    self.allocator.free_temp(r_obj);
                    return Ok(dst);
                }
                if let Ok(slot_idx) = member_name.parse::<u16>() {
                    let is_tuple = matches!(self.query_type(object.span()), Type::Tuple(_));
                    if is_tuple {
                        let r_obj = self.emit_expression(object, None)?;
                        let dst = self.resolve_dst(target_reg)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::GetTuple, 0, dst, r_obj, slot_idx),
                            Some(*span),
                        );
                        self.allocator.free_temp(r_obj);
                        return Ok(dst);
                    }
                }
                let offset = self.resolve_field_offset(object.span(), &member_name);
                let field_tag = self.resolve_field_type_tag(object.span(), &member_name);
                let weak_flag = if self.is_weak_field(object.span(), &member_name) {
                    solix_common::bytecode::instruction::FLAG_WEAK
                } else {
                    0
                };
                let flags = (field_tag << 1) | weak_flag;
                let r_obj = self.emit_expression(object, None)?;
                let dst = self.resolve_dst(target_reg)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::GetField, flags, dst, r_obj, offset),
                    Some(*span),
                );
                if self.query_type(object.span()).is_reference_type()
                    && !self.is_borrowed_reference(object)
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_obj, 0, 0),
                        Some(*span),
                    );
                }
                self.allocator.free_temp(r_obj);
                Ok(dst)
            }

            Expression::ArrayAccess { span, array, index } => {
                let array_type = self.query_type(array.span());
                let index_type = self.query_type(index.span());
                let is_builtin_string = matches!(
                    &array_type,
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std.string"
                            || symbol_name == "string"
                            || symbol_name == "std::string"
                );
                if !is_builtin_string
                    && let Some((func_id, extern_sym)) = self.resolve_class_operator_dispatch(
                        &array_type,
                        "[]",
                        std::slice::from_ref(&index_type),
                        &[index.as_ref()],
                    )
                {
                    let r_arr = self.emit_expression(array, None)?;
                    let r_idx = self.emit_expression(index, None)?;
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_class_operator_call(
                        dst,
                        array,
                        r_arr,
                        &[(r_idx, index.as_ref())],
                        func_id,
                        extern_sym.as_deref(),
                        *span,
                        true,
                    )?;
                    self.allocator.free_temp(r_idx);
                    self.allocator.free_temp(r_arr);
                    return Ok(dst);
                }
                let r_arr = self.emit_expression(array, None)?;
                let r_idx = self.emit_expression(index, None)?;
                let dst = self.resolve_dst(target_reg)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::GetArray, 0, dst, r_arr, r_idx),
                    Some(*span),
                );
                self.allocator.free_temp(r_arr);
                self.allocator.free_temp(r_idx);
                Ok(dst)
            }

            Expression::ArrayCreation {
                span,
                element_type,
                size,
            } => {
                let r_size = self.emit_expression(size, None)?;
                let dst = self.resolve_dst(target_reg)?;
                let element_lexeme = self.get_lexeme(element_type.span());
                let generic_substitutions = self.get_enclosing_generic_substitutions();
                let mut resolved_element_name = element_lexeme.to_string();
                if !generic_substitutions.is_empty() {
                    resolved_element_name = substitute_generic_type_string(
                        &resolved_element_name,
                        &generic_substitutions,
                    );
                }
                let array_type = self.query_type(*span);
                let has_concrete_query_array = match &array_type {
                    Type::Array { element_type, .. } => {
                        !matches!(element_type.as_ref(), Type::GenericParameter { .. })
                    }
                    _ => false,
                };
                let (type_tag, vtable_id) =
                    if !has_concrete_query_array && !generic_substitutions.is_empty() {
                        if let Some(array_depth) =
                            resolved_element_name.matches("[]").count().checked_add(1)
                            && array_depth > 1
                        {
                            (0x80, 0)
                        } else {
                            let tag = self.resolve_type_tag(&resolved_element_name);
                            let vtable = self.resolve_vtable_id(&resolved_element_name);
                            (tag, vtable)
                        }
                    } else {
                        match array_type {
                            Type::Array {
                                element_type: ref array_element_type,
                                depth: 1,
                            } => {
                                let inner_tag = self.resolve_type_tag_for_type(array_element_type);
                                let vtable = self.resolve_vtable_id_for_type(array_element_type);
                                if inner_tag == 0x80 {
                                    let tag = self.resolve_type_tag(&resolved_element_name);
                                    let vtable_from_name =
                                        self.resolve_vtable_id(&resolved_element_name);
                                    (tag, if vtable > 0 { vtable } else { vtable_from_name })
                                } else {
                                    (inner_tag, vtable)
                                }
                            }
                            Type::Array { depth, .. } if depth > 1 => (0x80, 0),
                            _ => {
                                let tag = self.resolve_type_tag(&resolved_element_name);
                                let vtable = self.resolve_vtable_id(&resolved_element_name);
                                (tag, vtable)
                            }
                        }
                    };
                let elem_size: u16 = match type_tag {
                    1 | 5 | 11 => 1,
                    2 | 6 => 2,
                    3 | 7 | 9 | 12 => 4,
                    _ => 8,
                };
                let src2_val: u16 = if type_tag >= 0x80 {
                    vtable_id as u16
                } else {
                    elem_size
                };
                let extern_sym = if !has_concrete_query_array && !generic_substitutions.is_empty() {
                    if resolved_element_name.contains("[]") {
                        None
                    } else {
                        self.resolve_extern_class_symbol(&resolved_element_name)
                    }
                } else {
                    match &array_type {
                        Type::Array {
                            element_type: array_element_type,
                            depth: 1,
                        } => self
                            .resolve_extern_class_symbol(&resolved_element_name)
                            .or_else(|| {
                                self.resolve_extern_class_symbol_for_type(array_element_type)
                            }),
                        Type::Array { depth, .. } if *depth > 1 => None,
                        _ => self.resolve_extern_class_symbol(&resolved_element_name),
                    }
                };
                let (type_tag, src2_val) = if let Some(mangled_sym) = extern_sym {
                    if let Some(map_cell) = self.extern_array_elem_symbols {
                        map_cell.borrow_mut().insert(
                            (
                                self.function.symbol.clone(),
                                self.function.instructions.len(),
                            ),
                            mangled_sym,
                        );
                    }
                    (0x80, 0)
                } else {
                    (type_tag, src2_val)
                };
                self.emit_instruction(
                    Instruction::format_a(OpCode::AllocArray, type_tag, dst, r_size, src2_val),
                    Some(*span),
                );
                self.allocator.free_temp(r_size);
                Ok(dst)
            }

            Expression::ArrayLiteral { span, elements } => {
                let r_len = self.allocator.alloc_temp()?;
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadI32, 0, r_len, elements.len() as u32),
                    Some(*span),
                );
                let dst = self.resolve_dst(target_reg)?;
                let array_type = self.query_type(*span);
                let type_tag = match array_type {
                    Type::Array {
                        ref element_type,
                        depth,
                    } => {
                        if depth > 1 {
                            0x80
                        } else {
                            self.resolve_type_tag_for_type(element_type)
                        }
                    }
                    _ => 0x80,
                };
                let elem_size: u16 = match type_tag {
                    1 | 5 | 11 => 1,
                    2 | 6 => 2,
                    3 | 7 | 9 | 12 => 4,
                    _ => 8,
                };
                let src2_val: u16 = if type_tag >= 0x80 {
                    let vtable_id = match array_type {
                        Type::Array {
                            ref element_type,
                            depth: 1,
                        } => self.resolve_vtable_id_for_type(element_type),
                        _ => 0,
                    };
                    vtable_id as u16
                } else {
                    elem_size
                };
                let extern_sym = match &array_type {
                    Type::Array {
                        element_type,
                        depth: 1,
                    } => self.resolve_extern_class_symbol_for_type(element_type),
                    _ => None,
                };
                let (type_tag, src2_val) = if let Some(mangled_sym) = extern_sym {
                    if let Some(map_cell) = self.extern_array_elem_symbols {
                        map_cell.borrow_mut().insert(
                            (
                                self.function.symbol.clone(),
                                self.function.instructions.len(),
                            ),
                            mangled_sym,
                        );
                    }
                    (0x80, 0)
                } else {
                    (type_tag, src2_val)
                };
                self.emit_instruction(
                    Instruction::format_a(OpCode::AllocArray, type_tag, dst, r_len, src2_val),
                    Some(*span),
                );
                self.allocator.free_temp(r_len);
                self.record_try_temp_ref(dst);

                let r_idx = self.allocator.alloc_temp()?;
                for (idx, elem) in elements.iter().enumerate() {
                    let r_val = self.emit_expression(elem, None)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadI32, 0, r_idx, idx as u32),
                        Some(*span),
                    );
                    self.emit_instruction(
                        Instruction::format_a(OpCode::SetArray, 0, dst, r_idx, r_val),
                        Some(*span),
                    );
                    if self.is_reference_expr(elem) && !self.is_borrowed_reference(elem) {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(*span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(*span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_val);
                }
                self.allocator.free_temp(r_idx);
                Ok(dst)
            }

            Expression::TupleCreation { span, elements } => {
                let dst = self.resolve_dst(target_reg)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::AllocTuple, 0, dst, elements.len() as u16, 0),
                    Some(*span),
                );
                self.record_try_temp_ref(dst);
                let r_idx = self.allocator.alloc_temp()?;
                for (idx, elem) in elements.iter().enumerate() {
                    let r_val = self.emit_expression(elem, None)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadI32, 0, r_idx, idx as u32),
                        Some(*span),
                    );
                    self.emit_instruction(
                        Instruction::format_a(OpCode::SetArray, 0, dst, r_idx, r_val),
                        Some(*span),
                    );
                    if self.is_reference_expr(elem) && !self.is_borrowed_reference(elem) {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(*span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(*span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_val);
                }
                self.allocator.free_temp(r_idx);
                Ok(dst)
            }

            Expression::Block {
                span,
                statements,
                result,
            } => {
                // Allocate the destination register in the enclosing scope BEFORE `enter_scope()`
                // so `exit_scope()` cannot free/recycle the returned register while it is still live.
                let out_reg = self.resolve_dst(target_reg)?;
                self.allocator.enter_scope();
                let mut inner_loop_stack = Vec::new();
                for stmt in statements {
                    self.emit_statement(stmt, &mut inner_loop_stack)?;
                }
                let block_type = self.query_type(*span);
                let dst = if let Some(res) = result {
                    let mut val_reg = self.emit_expression(res, None)?;
                    let res_type = self.query_type(res.span());
                    val_reg = self.convert_temp_if_numeric_differs(
                        val_reg,
                        &res_type,
                        &block_type,
                        *span,
                    )?;
                    let val_is_outer_local = self.is_borrowed_reference(res)
                        && !self
                            .allocator
                            .current_scope_allocated()
                            .is_some_and(|allocated| allocated.contains(&val_reg));
                    if block_type.is_reference_type() && val_is_outer_local {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::IncRef, 0, val_reg, 0, 0),
                            Some(*span),
                        );
                    }
                    self.emit_block_exit_arc_cleanup_except(Some(val_reg));
                    if out_reg != val_reg {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, out_reg, val_reg, 0),
                            Some(*span),
                        );
                        if block_type.is_reference_type() && !val_is_outer_local {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, val_reg, 0),
                                Some(*span),
                            );
                        }
                    }
                    out_reg
                } else {
                    self.emit_block_exit_arc_cleanup();
                    self.emit_instruction(
                        Instruction::format_a(OpCode::LoadNull, 0, out_reg, 0, 0),
                        Some(*span),
                    );
                    out_reg
                };
                self.allocator.exit_scope();
                Ok(dst)
            }

            Expression::NewInstance {
                span,
                instance_type,
                arguments,
            } => {
                let generic_substitutions = self.get_enclosing_generic_substitutions();
                let mut resolved_class_name = match self.query_type(*span).unwrap_alias() {
                    Type::Class {
                        symbol_name,
                        type_arguments,
                    } => {
                        let base_sym = symbol_name.split('<').next().unwrap_or(symbol_name);
                        let lexeme = self.get_lexeme(instance_type.span());
                        if !generic_substitutions.is_empty() && lexeme.contains('<') {
                            if let Some((_, lexeme_args)) = lexeme.split_once('<') {
                                format!("{base_sym}<{lexeme_args}")
                            } else {
                                symbol_name.clone()
                            }
                        } else if !type_arguments.is_empty() && !symbol_name.contains('<') {
                            format!(
                                "{symbol_name}<{}>",
                                type_arguments
                                    .iter()
                                    .map(|type_arg| type_arg.to_string())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        } else {
                            symbol_name.clone()
                        }
                    }
                    _ => self.get_lexeme(instance_type.span()).to_string(),
                };
                if !generic_substitutions.is_empty() {
                    resolved_class_name = substitute_generic_type_string(
                        &resolved_class_name,
                        &generic_substitutions,
                    );
                }
                if resolved_class_name.contains("unresolved")
                    && let Some(enclosing_class) = self.enclosing_class.as_deref()
                    && let Some((enclosing_base, enclosing_args)) = enclosing_class.split_once('<')
                    && let Some((instance_base, _)) = resolved_class_name.split_once('<')
                    && instance_base.rsplit(['.', ':']).next()
                        == enclosing_base.rsplit(['.', ':']).next()
                {
                    resolved_class_name = format!("{enclosing_base}<{enclosing_args}");
                }
                let base_name = resolved_class_name
                    .split('<')
                    .next()
                    .unwrap_or(&resolved_class_name);
                let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
                let generic_part = resolved_class_name
                    .split_once('<')
                    .map(|(_, args)| format!("<{args}"))
                    .unwrap_or_default();
                let simple = format!("{simple_base}{generic_part}");
                let enclosing_pkg = self.enclosing_class.as_deref().and_then(|cls| {
                    let base = cls.split('<').next().unwrap_or(cls);
                    base.rsplit_once("::").map(|(pkg, _)| pkg)
                });
                let qualified_simple = enclosing_pkg
                    .map(|pkg| format!("{pkg}::{simple}"))
                    .unwrap_or_default();
                let layout_info = self.class_layouts.and_then(|layouts| {
                    layouts
                        .get(&resolved_class_name)
                        .or_else(|| layouts.get(&simple))
                        .or_else(|| {
                            if !qualified_simple.is_empty() {
                                layouts.get(&qualified_simple)
                            } else {
                                None
                            }
                        })
                });

                let dst = self.resolve_dst(target_reg)?;
                if let Some(layout) = layout_info
                    && !layout.is_extern
                    && let (Ok(vtable_id), Ok(instance_size)) = (
                        u16::try_from(layout.vtable_id),
                        u16::try_from(layout.instance_size_bytes),
                    )
                {
                    self.emit_instruction(
                        Instruction::format_a(
                            OpCode::AllocObject,
                            0,
                            dst,
                            vtable_id,
                            instance_size,
                        ),
                        Some(*span),
                    );
                } else {
                    let extern_class_symbol = self.mangle_extern_class_symbol(&resolved_class_name);
                    let const_idx = self.pool.add_string(&extern_class_symbol)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::AllocObjectExtern, 0, dst, const_idx as u32),
                        Some(*span),
                    );
                }

                let total_args = 1 + arguments.len();
                let arg_base = self.allocator.alloc_window(total_args)?;
                self.record_try_temp_ref(dst);
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, dst, 0),
                    Some(*span),
                );
                let mut temp_arg_refs = Vec::new();
                for (idx, arg) in arguments.iter().enumerate() {
                    let arg_reg = arg_base + 1 + idx as u16;
                    self.emit_expression(arg, Some(arg_reg))?;
                    if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                        self.record_try_temp_ref(arg_reg);
                        temp_arg_refs.push(arg_reg);
                    }
                }

                let arity = arguments.len();
                let ctor_sym_arity =
                    self.mangle_extern_constructor_call(&resolved_class_name, arguments);
                let mut candidate_bases = vec![resolved_class_name.as_str(), simple.as_str()];
                if !qualified_simple.is_empty() {
                    candidate_bases.push(qualified_simple.as_str());
                }
                let ctor_id = self.resolve_typed_function_id(
                    &candidate_bases,
                    solix_common::CTOR_SYMBOL,
                    arguments,
                    *span,
                    true,
                );

                let is_extern_class = layout_info.as_ref().is_some_and(|layout| layout.is_extern)
                    || layout_info.is_none();
                let dummy_dst = self.allocator.alloc_temp()?;
                if !is_extern_class && let Some(cid) = ctor_id {
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallDirect,
                            dummy_dst,
                            cid as u16,
                            arg_base,
                            total_args as u8,
                        ),
                        Some(*span),
                    );
                } else if is_extern_class || arity > 0 {
                    let sym_idx = self.pool.add_string(&ctor_sym_arity)?;
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallExtern,
                            dummy_dst,
                            sym_idx as u16,
                            arg_base,
                            total_args as u8,
                        ),
                        Some(*span),
                    );
                }
                self.allocator.free_temp(dummy_dst);
                for (idx, arg) in arguments.iter().enumerate() {
                    if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                        self.emit_try_temp_dec_ref(arg_base + 1 + idx as u16, Some(*span));
                    }
                }
                let _ = temp_arg_refs;
                self.allocator.free_window(arg_base, total_args);
                Ok(dst)
            }

            Expression::MethodCall {
                span,
                callee,
                generic_arguments,
                arguments,
            } => {
                if let Expression::MemberAccess {
                    object,
                    member_span,
                    is_scope_resolution,
                    ..
                } = callee.as_ref()
                {
                    let object_name = self.get_lexeme(object.span()).to_string();
                    let method_name = self.get_lexeme(*member_span).to_string();
                    let generic_suffix = if !generic_arguments.is_empty() {
                        let enclosing_subs = self.get_enclosing_generic_substitutions();
                        let args_str: Vec<String> = generic_arguments
                            .iter()
                            .map(|argument| {
                                let raw = self.get_lexeme(argument.span()).to_string();
                                enclosing_subs.get(&raw).cloned().unwrap_or(raw)
                            })
                            .collect();
                        format!("<{}>", args_str.join(", "))
                    } else {
                        String::new()
                    };
                    let symbol_full = format!("{object_name}::{method_name}{generic_suffix}");
                    let simple_object = object_name
                        .rsplit(['.', ':'])
                        .next()
                        .unwrap_or(&object_name);
                    let symbol_simple = format!("{simple_object}::{method_name}{generic_suffix}");

                    let is_package_or_class_call =
                        matches!(object.as_ref(), Expression::Identifier { .. })
                            && self.allocator.lookup_local(&object_name).is_none()
                            && (self.class_layouts.is_some_and(|layouts| {
                                layouts.contains_key(&object_name)
                                    || layouts.contains_key(simple_object)
                            }) || !self.query_type(object.span()).is_reference_type());

                    if object_name == "super" {
                        let super_type = self.query_type(object.span());
                        let (super_name, simple_super) = match &super_type {
                            Type::Class { symbol_name, .. } => {
                                let simple =
                                    symbol_name.rsplit(['.', ':']).next().unwrap_or(symbol_name);
                                (symbol_name.as_str(), simple)
                            }
                            _ => ("", ""),
                        };
                        let super_method_sym = format!("{super_name}::{method_name}");
                        let simple_super_sym = format!("{simple_super}::{method_name}");
                        let func_id_opt = self
                            .function_ids
                            .and_then(|ids| {
                                ids.get(&super_method_sym)
                                    .or_else(|| ids.get(&simple_super_sym))
                            })
                            .copied();

                        let total_args = 1 + arguments.len();
                        let arg_base = self.allocator.alloc_window(total_args)?;
                        // Pass `this` (register 0) in argument position 0
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, arg_base, 0, 0),
                            Some(*span),
                        );
                        for (arg_index, argument) in arguments.iter().enumerate() {
                            self.emit_expression(argument, Some(arg_base + 1 + arg_index as u16))?;
                        }
                        let dst = self.resolve_dst(target_reg)?;
                        if let Some(func_id) = func_id_opt {
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallDirect,
                                    dst,
                                    func_id as u16,
                                    arg_base,
                                    total_args as u8,
                                ),
                                Some(*span),
                            );
                        } else {
                            let mangled_sym = self.mangle_extern_function_call(
                                &super_method_sym,
                                arguments,
                                total_args,
                            );
                            let sym_idx = self.pool.add_string(&mangled_sym)?;
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallExtern,
                                    dst,
                                    sym_idx,
                                    arg_base,
                                    total_args as u8,
                                ),
                                Some(*span),
                            );
                        }
                        for (arg_index, argument) in arguments.iter().enumerate() {
                            if self.is_reference_expr(argument)
                                && !self.is_borrowed_reference(argument)
                            {
                                self.emit_instruction(
                                    Instruction::format_a(
                                        OpCode::DecRef,
                                        0,
                                        arg_base + 1 + arg_index as u16,
                                        0,
                                        0,
                                    ),
                                    Some(*span),
                                );
                            }
                        }
                        self.allocator.free_window(arg_base, total_args);
                        return Ok(dst);
                    }

                    let is_static_fn = *is_scope_resolution
                        || is_package_or_class_call
                        || self
                            .function_ids
                            .map(|ids| {
                                ids.contains_key(&symbol_full) || ids.contains_key(&symbol_simple)
                            })
                            .unwrap_or(false);

                    if is_static_fn {
                        // Static method call Type::method(args) or Type.method(args)
                        let method_key = format!("{method_name}{generic_suffix}");
                        let mut candidate_bases =
                            vec![object_name.clone(), simple_object.to_string()];
                        if !generic_arguments.is_empty() {
                            let enclosing_subs = self.get_enclosing_generic_substitutions();
                            let qualified_args: Vec<String> = generic_arguments
                                .iter()
                                .map(|argument| {
                                    let raw = self.get_lexeme(argument.span()).to_string();
                                    let subbed = enclosing_subs.get(&raw).cloned().unwrap_or(raw);
                                    self.class_layouts
                                        .and_then(|layouts| layouts.get(&subbed))
                                        .map(|layout| layout.class_name.clone())
                                        .unwrap_or(subbed)
                                })
                                .collect();
                            let qualified_suffix = format!("<{}>", qualified_args.join(", "));
                            candidate_bases.push(format!("{object_name}{generic_suffix}"));
                            candidate_bases.push(format!("{simple_object}{generic_suffix}"));
                            if qualified_suffix != generic_suffix {
                                candidate_bases.push(format!("{object_name}{qualified_suffix}"));
                                candidate_bases.push(format!("{simple_object}{qualified_suffix}"));
                            }
                        }
                        let candidate_base_refs: Vec<&str> = candidate_bases
                            .iter()
                            .map(|candidate_base| candidate_base.as_str())
                            .collect();
                        let func_id_opt = self
                            .resolve_typed_function_id(
                                &candidate_base_refs,
                                &method_key,
                                arguments,
                                *member_span,
                                generic_arguments.is_empty(),
                            )
                            .or_else(|| {
                                if !generic_arguments.is_empty() {
                                    self.resolve_typed_function_id(
                                        &candidate_base_refs,
                                        &method_name,
                                        arguments,
                                        *member_span,
                                        false,
                                    )
                                } else {
                                    None
                                }
                            });

                        let arg_base = self.allocator.alloc_window(arguments.len())?;
                        for (arg_index, argument) in arguments.iter().enumerate() {
                            self.emit_expression(argument, Some(arg_base + arg_index as u16))?;
                        }
                        let dst = self.resolve_dst(target_reg)?;
                        if let Some(func_id) = func_id_opt {
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallDirect,
                                    dst,
                                    func_id as u16,
                                    arg_base,
                                    arguments.len() as u8,
                                ),
                                Some(*span),
                            );
                        } else {
                            let arity = arguments.len();
                            let mangled_sym =
                                self.mangle_extern_function_call(&symbol_full, arguments, arity);
                            let sym_idx = self.pool.add_string(&mangled_sym)?;
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallExtern,
                                    dst,
                                    sym_idx,
                                    arg_base,
                                    arguments.len() as u8,
                                ),
                                Some(*span),
                            );
                        }
                        for (arg_index, argument) in arguments.iter().enumerate() {
                            if self.is_reference_expr(argument)
                                && !self.is_borrowed_reference(argument)
                            {
                                self.emit_instruction(
                                    Instruction::format_a(
                                        OpCode::DecRef,
                                        0,
                                        arg_base + arg_index as u16,
                                        0,
                                        0,
                                    ),
                                    Some(*span),
                                );
                            }
                        }
                        self.allocator.free_window(arg_base, arguments.len());
                        Ok(dst)
                    } else {
                        let method_name = self.get_lexeme(*member_span).to_string();
                        let is_field = {
                            let obj_type = self.query_type(object.span());
                            let cls_name = match &obj_type {
                                Type::Class { symbol_name, .. } => Some(symbol_name.as_str()),
                                _ => self.enclosing_class.as_deref(),
                            };
                            if let Some(cls) = cls_name {
                                let simple = Type::simple_name_preserving_generics(cls);
                                self.class_layouts
                                    .and_then(|layouts| {
                                        layouts.get(cls).or_else(|| layouts.get(simple))
                                    })
                                    .map(|layout| layout.field_offsets.contains_key(&method_name))
                                    .unwrap_or(false)
                            } else {
                                false
                            }
                        };

                        if is_field {
                            let r_callee = self.emit_expression(callee, None)?;
                            let arg_base = self.allocator.alloc_window(arguments.len())?;
                            for (idx, arg) in arguments.iter().enumerate() {
                                self.emit_expression(arg, Some(arg_base + idx as u16))?;
                            }
                            let dst = self.resolve_dst(target_reg)?;
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallCallable,
                                    dst,
                                    r_callee,
                                    arg_base,
                                    arguments.len() as u8,
                                ),
                                Some(*span),
                            );
                            for (idx, arg) in arguments.iter().enumerate() {
                                if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                                    self.emit_instruction(
                                        Instruction::format_a(
                                            OpCode::DecRef,
                                            0,
                                            arg_base + idx as u16,
                                            0,
                                            0,
                                        ),
                                        Some(*span),
                                    );
                                }
                            }
                            self.allocator.free_window(arg_base, arguments.len());
                            self.allocator.free_temp(r_callee);
                            return Ok(dst);
                        }

                        // Virtual / interface / devirtualized method call object.method(args)
                        let arg_types: Vec<Type> = arguments
                            .iter()
                            .map(|arg| self.query_type(arg.span()))
                            .collect();
                        let (slot, is_interface) =
                            self.resolve_method_dispatch(object.span(), &method_name, &arg_types);

                        let instance_generic_func_id = if !generic_arguments.is_empty() {
                            let obj_type = self.query_type(object.span());
                            let receiver_name = match &obj_type {
                                Type::Class {
                                    symbol_name,
                                    type_arguments,
                                } => {
                                    if type_arguments.is_empty() {
                                        Some(symbol_name.clone())
                                    } else {
                                        let args_joined = type_arguments
                                            .iter()
                                            .map(|arg| arg.to_string())
                                            .collect::<Vec<_>>()
                                            .join(", ");
                                        Some(format!("{symbol_name}<{args_joined}>"))
                                    }
                                }
                                _ => self.enclosing_class.clone(),
                            };
                            receiver_name.and_then(|recv| {
                                let simple_recv = match recv.split_once('<') {
                                    Some((base, rest)) => {
                                        let short_base =
                                            base.rsplit(['.', ':']).next().unwrap_or(base);
                                        format!("{short_base}<{rest}")
                                    }
                                    None => {
                                        recv.rsplit(['.', ':']).next().unwrap_or(&recv).to_string()
                                    }
                                };
                                let specialized_method = format!("{method_name}{generic_suffix}");
                                let cand_full = format!("{recv}::{specialized_method}");
                                let cand_simple = format!("{simple_recv}::{specialized_method}");
                                self.function_ids.and_then(|ids| {
                                    ids.get(&cand_full)
                                        .or_else(|| ids.get(&cand_simple))
                                        .or_else(|| ids.get(&specialized_method))
                                        .copied()
                                })
                            })
                        } else {
                            None
                        };

                        let resolved_direct_target = instance_generic_func_id.or_else(|| {
                            if !is_interface
                                && let Some(vtable_id) =
                                    self.resolve_receiver_vtable_id(object.span())
                            {
                                self.direct_method_targets
                                    .and_then(|targets| targets.get(&(vtable_id, slot as usize)))
                                    .copied()
                            } else {
                                None
                            }
                        });
                        let receiver_non_null = instance_generic_func_id.is_some()
                            || self.is_guaranteed_non_null(object);
                        let direct_func_id = if receiver_non_null {
                            resolved_direct_target
                        } else {
                            None
                        };
                        let virtual_direct_func_id = if !receiver_non_null {
                            resolved_direct_target
                        } else {
                            None
                        };

                        let extern_instance_sym = if direct_func_id.is_none()
                            && virtual_direct_func_id.is_none()
                            && !is_interface
                        {
                            if let Type::Class {
                                symbol_name,
                                type_arguments,
                            } = self.query_type(object.span())
                            {
                                if type_arguments.is_empty()
                                    && self.external_mangler.is_some_and(|mangler| {
                                        mangler.is_external_class(&symbol_name)
                                    })
                                    && self.class_layouts.is_some_and(|layouts| {
                                        layouts.get(&symbol_name).is_some_and(|layout| {
                                            layout.is_extern
                                                && !layouts.values().any(|other| {
                                                    other.base_vtable_id == Some(layout.vtable_id)
                                                })
                                        })
                                    })
                                {
                                    let method_sym = format!("{symbol_name}::{method_name}");
                                    Some(self.mangle_extern_function_call(
                                        &method_sym,
                                        arguments,
                                        arguments.len(),
                                    ))
                                } else {
                                    None
                                }
                            } else {
                                None
                            }
                        } else {
                            None
                        };

                        let total_args = 1 + arguments.len();
                        let arg_base = self.allocator.alloc_window(total_args)?;
                        self.emit_expression(object, Some(arg_base))?;
                        if self.is_reference_expr(object) && !self.is_borrowed_reference(object) {
                            self.record_try_temp_ref(arg_base);
                        }

                        for (idx, arg) in arguments.iter().enumerate() {
                            let arg_reg = arg_base + 1 + idx as u16;
                            self.emit_expression(arg, Some(arg_reg))?;
                            if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                                self.record_try_temp_ref(arg_reg);
                            }
                        }

                        let dst = self.resolve_dst(target_reg)?;
                        if let Some(func_id) = direct_func_id {
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallDirect,
                                    dst,
                                    func_id as u16,
                                    arg_base,
                                    total_args as u8,
                                ),
                                Some(*span),
                            );
                        } else if let Some(func_id) = virtual_direct_func_id {
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallVirtualDirect,
                                    dst,
                                    func_id as u16,
                                    arg_base,
                                    total_args as u8,
                                ),
                                Some(*span),
                            );
                        } else if let Some(mangled_sym) = extern_instance_sym {
                            let sym_idx = self.pool.add_string(&mangled_sym)?;
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallExtern,
                                    dst,
                                    sym_idx,
                                    arg_base,
                                    total_args as u8,
                                ),
                                Some(*span),
                            );
                        } else {
                            let op = if is_interface {
                                OpCode::CallInterface
                            } else {
                                OpCode::CallVirtual
                            };
                            self.emit_instruction(
                                Instruction::format_call(op, dst, slot, arg_base, total_args as u8),
                                Some(*span),
                            );
                        }
                        if self.is_reference_expr(object) && !self.is_borrowed_reference(object) {
                            self.emit_try_temp_dec_ref(arg_base, Some(*span));
                        }
                        for (idx, arg) in arguments.iter().enumerate() {
                            if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                                self.emit_try_temp_dec_ref(arg_base + 1 + idx as u16, Some(*span));
                            }
                        }
                        self.allocator.free_window(arg_base, total_args);
                        Ok(dst)
                    }
                } else if let Expression::Identifier { span: id_span } = callee.as_ref() {
                    let func_name = self.get_lexeme(*id_span).to_string();
                    let is_local = self.allocator.lookup_local(&func_name).is_some();
                    let generic_suffix = if !generic_arguments.is_empty() {
                        let enclosing_subs = self.get_enclosing_generic_substitutions();
                        let args_str: Vec<String> = generic_arguments
                            .iter()
                            .map(|argument| {
                                let raw = self.get_lexeme(argument.span()).to_string();
                                enclosing_subs.get(&raw).cloned().unwrap_or(raw)
                            })
                            .collect();
                        format!("<{}>", args_str.join(", "))
                    } else {
                        String::new()
                    };
                    let specialized_name = format!("{func_name}{generic_suffix}");
                    let func_id_opt = self
                        .function_ids
                        .and_then(|ids| {
                            ids.get(&specialized_name)
                                .or_else(|| ids.get(&func_name))
                                .or_else(|| {
                                    self.enclosing_class.as_ref().and_then(|cls| {
                                        let simple = Type::simple_name_preserving_generics(cls);
                                        let qual1 = format!("{cls}::{specialized_name}");
                                        let qual2 = format!("{simple}::{specialized_name}");
                                        let qual3 = format!("{cls}::{func_name}");
                                        let qual4 = format!("{simple}::{func_name}");
                                        ids.get(&qual1)
                                            .or_else(|| ids.get(&qual2))
                                            .or_else(|| ids.get(&qual3))
                                            .or_else(|| ids.get(&qual4))
                                    })
                                })
                        })
                        .copied();

                    if is_local {
                        let r_callee =
                            self.allocator.lookup_local(&func_name).ok_or_else(|| {
                                EmissionError::SymbolNotFound {
                                    symbol: func_name.clone(),
                                }
                            })?;
                        let arg_base = self.allocator.alloc_window(arguments.len())?;
                        for (idx, arg) in arguments.iter().enumerate() {
                            self.emit_expression(arg, Some(arg_base + idx as u16))?;
                        }
                        let dst = self.resolve_dst(target_reg)?;
                        self.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallCallable,
                                dst,
                                r_callee,
                                arg_base,
                                arguments.len() as u8,
                            ),
                            Some(*span),
                        );
                        for (idx, arg) in arguments.iter().enumerate() {
                            if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                                self.emit_instruction(
                                    Instruction::format_a(
                                        OpCode::DecRef,
                                        0,
                                        arg_base + idx as u16,
                                        0,
                                        0,
                                    ),
                                    Some(*span),
                                );
                            }
                        }
                        self.allocator.free_window(arg_base, arguments.len());
                        Ok(dst)
                    } else {
                        let arg_base = self.allocator.alloc_window(arguments.len())?;
                        for (idx, arg) in arguments.iter().enumerate() {
                            self.emit_expression(arg, Some(arg_base + idx as u16))?;
                        }
                        let dst = self.resolve_dst(target_reg)?;
                        if let Some(func_id) = func_id_opt {
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallDirect,
                                    dst,
                                    func_id as u16,
                                    arg_base,
                                    arguments.len() as u8,
                                ),
                                Some(*span),
                            );
                        } else {
                            let arity = arguments.len();
                            let mangled_name =
                                self.mangle_extern_function_call(&func_name, arguments, arity);
                            let sym_idx = self.pool.add_string(&mangled_name)?;
                            self.emit_instruction(
                                Instruction::format_call(
                                    OpCode::CallExtern,
                                    dst,
                                    sym_idx,
                                    arg_base,
                                    arguments.len() as u8,
                                ),
                                Some(*span),
                            );
                        }
                        for (idx, arg) in arguments.iter().enumerate() {
                            if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                                self.emit_instruction(
                                    Instruction::format_a(
                                        OpCode::DecRef,
                                        0,
                                        arg_base + idx as u16,
                                        0,
                                        0,
                                    ),
                                    Some(*span),
                                );
                            }
                        }
                        self.allocator.free_window(arg_base, arguments.len());
                        Ok(dst)
                    }
                } else {
                    let r_callee = self.emit_expression(callee, None)?;
                    let arg_base = self.allocator.alloc_window(arguments.len())?;
                    for (idx, arg) in arguments.iter().enumerate() {
                        self.emit_expression(arg, Some(arg_base + idx as u16))?;
                    }
                    let dst = self.resolve_dst(target_reg)?;
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallCallable,
                            dst,
                            r_callee,
                            arg_base,
                            arguments.len() as u8,
                        ),
                        Some(*span),
                    );
                    for (idx, arg) in arguments.iter().enumerate() {
                        if self.is_reference_expr(arg) && !self.is_borrowed_reference(arg) {
                            self.emit_instruction(
                                Instruction::format_a(
                                    OpCode::DecRef,
                                    0,
                                    arg_base + idx as u16,
                                    0,
                                    0,
                                ),
                                Some(*span),
                            );
                        }
                    }
                    self.allocator.free_window(arg_base, arguments.len());
                    self.allocator.free_temp(r_callee);
                    Ok(dst)
                }
            }

            Expression::Lambda { span, .. } => {
                let lambda_expr = expr;
                let captured_vars = crate::phases::emitter::closures::find_free_variables(
                    lambda_expr,
                    self.allocator,
                    self.sources,
                );

                let base_func_id = self
                    .function_ids
                    .and_then(|func_map| func_map.values().max().copied())
                    .map_or(1, |max_id| max_id + 1);

                let mut synth = self.synthesized_functions.take();
                let (lambda_id, placeholder_idx) = if let Some(ref mut funcs) = synth {
                    let idx = funcs.len();
                    let id = base_func_id + idx as u32;
                    let leaf_symbol = solix_common::lambda_member_name(id as usize);
                    let placeholder_symbol = self
                        .package_prefix
                        .as_deref()
                        .filter(|prefix| !prefix.trim().is_empty())
                        .map_or(leaf_symbol.clone(), |prefix| {
                            solix_common::qualify_with_package(prefix, &leaf_symbol)
                        });
                    funcs.push(CompiledFunction::new(placeholder_symbol, span.id, 0, 0));
                    (id, Some(idx))
                } else {
                    (base_func_id, None)
                };

                let lambda_id_u16 =
                    u16::try_from(lambda_id).map_err(|_| EmissionError::RegisterOverflow {
                        register_index: lambda_id as usize,
                        max: u16::MAX as usize,
                    })?;

                let lambda_func =
                    crate::phases::emitter::closures::synthesize_lambda_function_with_context(
                        lambda_id,
                        lambda_expr,
                        &captured_vars,
                        self.pool,
                        self.node_types,
                        self.sources,
                        self.class_layouts,
                        self.function_ids,
                        self.direct_method_targets,
                        self.resolved_call_targets,
                        self.static_layout,
                        synth.as_deref_mut(),
                        self.package_prefix.as_deref(),
                        self.external_mangler,
                        self.import_aliases,
                        self.enclosing_class.as_deref(),
                    )?;

                if let Some(ref mut funcs) = synth {
                    if let Some(idx) = placeholder_idx {
                        funcs[idx] = lambda_func;
                    } else {
                        funcs.push(lambda_func);
                    }
                }
                self.synthesized_functions = synth;

                let dst = self.resolve_dst(target_reg)?;
                let capture_count = captured_vars.len();

                if capture_count > 0 {
                    let cap_base = self.allocator.alloc_window(capture_count)?;
                    for (idx, var_name) in captured_vars.iter().enumerate() {
                        let r_var = self.allocator.lookup_local(var_name).ok_or_else(|| {
                            EmissionError::SymbolNotFound {
                                symbol: var_name.clone(),
                            }
                        })?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, cap_base + idx as u16, r_var, 0),
                            Some(*span),
                        );
                    }
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::PackClosure,
                            dst,
                            lambda_id_u16,
                            cap_base,
                            capture_count as u8,
                        ),
                        Some(*span),
                    );
                    self.allocator.free_window(cap_base, capture_count);
                } else {
                    self.emit_instruction(
                        Instruction::format_call(OpCode::PackClosure, dst, lambda_id_u16, 0, 0),
                        Some(*span),
                    );
                }
                Ok(dst)
            }

            Expression::Instanceof {
                span,
                expression,
                target_type,
            } => {
                let type_name = self.get_lexeme(target_type.span()).to_string();
                let dst = self.resolve_dst(target_reg)?;

                // Handle tuple element indexing: tuple[i] instanceof type
                if let Expression::ArrayAccess { array, index, .. } = &**expression
                    && matches!(self.query_type(array.span()), Type::Tuple(_))
                {
                    let r_tuple = self.emit_expression(array, None)?;
                    let r_idx = self.emit_expression(index, None)?;
                    let type_tag = self.resolve_type_tag(&type_name);
                    self.emit_instruction(
                        Instruction::format_a(
                            OpCode::TupleInstanceof,
                            type_tag,
                            dst,
                            r_tuple,
                            r_idx,
                        ),
                        Some(*span),
                    );
                    self.allocator.free_temp(r_idx);
                    self.allocator.free_temp(r_tuple);
                    return Ok(dst);
                }

                let simple = type_name.rsplit(['.', ':']).next().unwrap_or(&type_name);
                let extern_class_symbol = if type_name == "string" || type_name == "std.string" {
                    None
                } else {
                    self.resolve_extern_class_symbol(&type_name)
                        .or_else(|| self.resolve_extern_class_symbol(simple))
                };
                let (flags, target_operand) = if let Some(extern_sym) = extern_class_symbol {
                    let const_idx = self.pool.add_string(&extern_sym)?;
                    (14u8, const_idx)
                } else {
                    let vtable_id = self
                        .class_layouts
                        .and_then(|layouts| layouts.get(&type_name).or_else(|| layouts.get(simple)))
                        .map(|layout| layout.vtable_id)
                        .unwrap_or(0);
                    let resolved_flags = if vtable_id == 0 {
                        let type_tag = self.resolve_type_tag(&type_name);
                        if type_tag == 13 { 13 } else { 0 }
                    } else {
                        0
                    };
                    (resolved_flags, vtable_id as u16)
                };

                let has_known_subject_type = self
                    .node_types
                    .and_then(|types| types.get(&expression.span()))
                    .is_some();
                let subject_type = self.query_type(expression.span());
                let is_non_ref_primitive_subject = has_known_subject_type
                    && matches!(
                        subject_type.unwrap_alias(),
                        Type::Primitive(pk)
                            if !matches!(pk, PrimitiveKind::TuplePrimitive)
                    );
                let r_obj = self.emit_expression(expression, None)?;
                if is_non_ref_primitive_subject
                    && (flags == 13 || flags == 14 || target_operand > 0)
                {
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadBool, 0, dst, 0),
                        Some(*span),
                    );
                } else {
                    self.emit_instruction(
                        Instruction::format_a(
                            OpCode::Instanceof,
                            flags,
                            dst,
                            r_obj,
                            target_operand,
                        ),
                        Some(*span),
                    );
                }
                self.allocator.free_temp(r_obj);
                Ok(dst)
            }

            Expression::Sizeof { span, target_type } => {
                let dst = self.resolve_dst(target_reg)?;
                let query = self.query_type(target_type.span());
                let byte_size = match query {
                    Type::Class {
                        ref symbol_name, ..
                    } => {
                        let short_name = symbol_name
                            .rsplit(['.', ':'])
                            .next()
                            .unwrap_or(symbol_name.as_str());
                        self.resolve_type_byte_size(short_name)
                    }
                    _ => {
                        let mut type_name = self.get_lexeme(target_type.span());
                        if type_name == "T" || type_name == "K" || type_name == "V" {
                            if let Some(enc) = &self.enclosing_class
                                && let Some(open) = enc.find('<')
                                && let Some(close) = enc.rfind('>')
                            {
                                type_name = enc[open + 1..close].trim();
                            } else if let Some(open) = self.function.symbol.find('<')
                                && let Some(close) = self.function.symbol.rfind('>')
                            {
                                type_name = self.function.symbol[open + 1..close].trim();
                            }
                        }
                        self.resolve_type_byte_size(type_name)
                    }
                };
                self.emit_instruction(
                    Instruction::format_b_signed(OpCode::LoadI32, 0, dst, byte_size as i32),
                    Some(*span),
                );
                Ok(dst)
            }

            Expression::Default { span, target_type } => {
                let dst = self.resolve_dst(target_reg)?;

                let mut extracted = None;
                if let Some(enc) = &self.enclosing_class
                    && let Some(open) = enc.find('<')
                    && let Some(close) = enc.rfind('>')
                {
                    let arg_str = enc[open + 1..close].trim();
                    let lex = self.get_lexeme(target_type.span());
                    if lex == "T" || lex == "K" || lex == "V" || !enc.starts_with(lex) {
                        extracted = Some(arg_str.to_string());
                    }
                } else if let Some(open) = self.function.symbol.find('<')
                    && let Some(close) = self.function.symbol.rfind('>')
                {
                    let arg_str = self.function.symbol[open + 1..close].trim();
                    extracted = Some(arg_str.to_string());
                }

                if let Some(type_name) = extracted {
                    match type_name.as_str() {
                        "f64" | "float64" | "f32" | "float32" => {
                            let const_idx = self.pool.add_f64(0.0)?;
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                                Some(*span),
                            );
                        }
                        "bool" => {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadBool, 0, dst, 0),
                                Some(*span),
                            );
                        }
                        "int64" | "uint64" | "i64" | "u64" => {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadI64, 0, dst, 0),
                                Some(*span),
                            );
                        }
                        "int8" | "uint8" | "i8" | "u8" | "char" | "int16" | "uint16" | "i16"
                        | "u16" | "int32" | "uint32" | "i32" | "u32" => {
                            self.emit_instruction(
                                Instruction::format_b_signed(OpCode::LoadI32, 0, dst, 0),
                                Some(*span),
                            );
                        }
                        _ => {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, dst, 0),
                                Some(*span),
                            );
                        }
                    }
                } else if let Some(sem_type) = self.node_types.and_then(|types| types.get(span)) {
                    if sem_type.is_floating_point() {
                        let const_idx = self.pool.add_f64(0.0)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(*span),
                        );
                    } else if matches!(sem_type, Type::Primitive(PrimitiveKind::Bool)) {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadBool, 0, dst, 0),
                            Some(*span),
                        );
                    } else if matches!(
                        sem_type,
                        Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                    ) {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadI64, 0, dst, 0),
                            Some(*span),
                        );
                    } else if sem_type.is_signed_integer()
                        || sem_type.is_unsigned_integer()
                        || matches!(sem_type, Type::Primitive(PrimitiveKind::Char))
                    {
                        self.emit_instruction(
                            Instruction::format_b_signed(OpCode::LoadI32, 0, dst, 0),
                            Some(*span),
                        );
                    } else {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadNull, 0, dst, 0),
                            Some(*span),
                        );
                    }
                } else {
                    let type_name = self.get_lexeme(target_type.span());
                    match type_name {
                        "f64" | "float64" | "f32" | "float32" => {
                            let const_idx = self.pool.add_f64(0.0)?;
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                                Some(*span),
                            );
                        }
                        "bool" => {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadBool, 0, dst, 0),
                                Some(*span),
                            );
                        }
                        "int8" | "uint8" | "i8" | "u8" | "char" | "int16" | "uint16" | "i16"
                        | "u16" | "int32" | "uint32" | "i32" | "u32" | "int64" | "uint64"
                        | "i64" | "u64" => {
                            self.emit_instruction(
                                Instruction::format_b_signed(OpCode::LoadI32, 0, dst, 0),
                                Some(*span),
                            );
                        }
                        _ => {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, dst, 0),
                                Some(*span),
                            );
                        }
                    }
                }
                Ok(dst)
            }

            _ => {
                // Other expression variants (calls, arrays, objects) are handled in subsequent phases
                let dst = self.resolve_dst(target_reg)?;
                Ok(dst)
            }
        }
    }

    fn emit_literal(
        &mut self,
        dst: u16,
        value: &LiteralValue,
        span: Span,
    ) -> Result<(), EmissionError> {
        let resolved_type = self.query_type(span);
        match value {
            LiteralValue::Int(literal_int) => {
                if matches!(
                    resolved_type.unwrap_alias(),
                    Type::Primitive(PrimitiveKind::Float32 | PrimitiveKind::Float64)
                ) {
                    let const_idx = self.pool.add_f64(*literal_int as f64)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                        Some(span),
                    );
                } else if matches!(
                    resolved_type.unwrap_alias(),
                    Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                ) {
                    let const_idx = self.pool.add_i64(*literal_int)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                        Some(span),
                    );
                } else if *literal_int >= i32::MIN as i64 && *literal_int <= i32::MAX as i64 {
                    self.emit_instruction(
                        Instruction::format_b_signed(OpCode::LoadI32, 0, dst, *literal_int as i32),
                        Some(span),
                    );
                } else {
                    let const_idx = self.pool.add_i64(*literal_int)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                        Some(span),
                    );
                }
            }
            LiteralValue::UInt(literal_uint) => {
                if matches!(
                    resolved_type.unwrap_alias(),
                    Type::Primitive(PrimitiveKind::Float32 | PrimitiveKind::Float64)
                ) {
                    let const_idx = self.pool.add_f64(*literal_uint as f64)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                        Some(span),
                    );
                } else if matches!(
                    resolved_type.unwrap_alias(),
                    Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                ) {
                    let const_idx = self.pool.add_i64(*literal_uint as i64)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                        Some(span),
                    );
                } else if *literal_uint <= i32::MAX as u64 {
                    self.emit_instruction(
                        Instruction::format_b_signed(OpCode::LoadI32, 0, dst, *literal_uint as i32),
                        Some(span),
                    );
                } else {
                    let const_idx = self.pool.add_i64(*literal_uint as i64)?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                        Some(span),
                    );
                }
            }
            LiteralValue::Float(literal_float) => {
                let const_idx = self.pool.add_f64(*literal_float)?;
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                    Some(span),
                );
            }
            LiteralValue::String(literal_str) => {
                let const_idx = self.pool.add_string(literal_str)?;
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                    Some(span),
                );
            }
            LiteralValue::Char(literal_char) => {
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadI32, 0, dst, *literal_char as u32),
                    Some(span),
                );
            }
            LiteralValue::Bool(literal_bool) => {
                self.emit_instruction(
                    Instruction::format_b(
                        OpCode::LoadBool,
                        0,
                        dst,
                        if *literal_bool { 1 } else { 0 },
                    ),
                    Some(span),
                );
            }
            LiteralValue::Null => {
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadNull, 0, dst, 0),
                    Some(span),
                );
            }
        }
        Ok(())
    }

    fn emit_binary(
        &mut self,
        dst: u16,
        left: &Expression,
        operator: TokenKind,
        right: &Expression,
        span: Span,
    ) -> Result<(), EmissionError> {
        // Short-circuit logical operations
        if matches!(operator, TokenKind::OperatorLogicalAnd) {
            self.emit_expression(left, Some(dst))?;
            let jump_pc = self.emit_instruction(
                Instruction::format_c(OpCode::JumpIfFalse, 0, dst, 0),
                Some(span),
            );
            self.emit_expression(right, Some(dst))?;
            let target_pc = self.function.instructions.len() as i32;
            let offset = target_pc - jump_pc as i32;
            self.function.instructions[jump_pc as usize] =
                Instruction::format_c(OpCode::JumpIfFalse, 0, dst, offset);
            return Ok(());
        }

        if matches!(operator, TokenKind::OperatorLogicalOr) {
            self.emit_expression(left, Some(dst))?;
            let jump_pc = self.emit_instruction(
                Instruction::format_c(OpCode::JumpIfTrue, 0, dst, 0),
                Some(span),
            );
            self.emit_expression(right, Some(dst))?;
            let target_pc = self.function.instructions.len() as i32;
            let offset = target_pc - jump_pc as i32;
            self.function.instructions[jump_pc as usize] =
                Instruction::format_c(OpCode::JumpIfTrue, 0, dst, offset);
            return Ok(());
        }

        let left_type = self.query_type(left.span());
        let right_type = self.query_type(right.span());
        let is_null_comparison = matches!(
            operator,
            TokenKind::OperatorEqual | TokenKind::OperatorNotEqual
        ) && (left_type == Type::Null
            || right_type == Type::Null
            || matches!(
                left,
                Expression::Literal {
                    value: LiteralValue::Null,
                    ..
                }
            )
            || matches!(
                right,
                Expression::Literal {
                    value: LiteralValue::Null,
                    ..
                }
            ));

        if !is_null_comparison
            && let Some((func_id, extern_sym)) = self.resolve_class_operator_dispatch(
                &left_type,
                operator.as_static_str(),
                std::slice::from_ref(&right_type),
                &[right],
            )
        {
            let register_left = self.emit_expression(left, None)?;
            let register_right = self.emit_expression(right, None)?;
            self.emit_class_operator_call(
                dst,
                left,
                register_left,
                &[(register_right, right)],
                func_id,
                extern_sym.as_deref(),
                span,
                true,
            )?;
            self.allocator.free_temp(register_right);
            self.allocator.free_temp(register_left);
            return Ok(());
        }

        if !is_null_comparison && matches!(operator, TokenKind::OperatorPlus) {
            let left_type = self.query_type(left.span());
            let right_type = self.query_type(right.span());
            let is_string_type = |type_info: &Type| {
                matches!(
                    type_info,
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std::string"
                            || symbol_name == "std.string"
                            || symbol_name == "string"
                )
            };
            let is_string_literal = |expr: &Expression| {
                matches!(
                    expr,
                    Expression::Literal {
                        value: LiteralValue::String(_),
                        ..
                    }
                )
            };
            if is_string_type(&left_type)
                || is_string_type(&right_type)
                || is_string_literal(left)
                || is_string_literal(right)
            {
                // Flatten left-associative string `+` chains of length 3..=32 into a single
                // `__builtin_str_concat_n` call so chained HUD/formatting lines avoid intermediate
                // heap string allocations; 2-arg concats remain on the unboxed `__builtin_str_concat`.
                let mut chain: Vec<&Expression> = Vec::new();
                let mut cursor: &Expression = left;
                chain.push(right);
                while let Expression::Binary {
                    left: inner_left,
                    operator: TokenKind::OperatorPlus,
                    right: inner_right,
                    ..
                } = cursor
                {
                    let inner_l_ty = self.query_type(inner_left.span());
                    let inner_r_ty = self.query_type(inner_right.span());
                    if !(is_string_type(&inner_l_ty)
                        || is_string_type(&inner_r_ty)
                        || is_string_literal(inner_left)
                        || is_string_literal(inner_right))
                    {
                        break;
                    }
                    chain.push(inner_right);
                    cursor = inner_left;
                }
                chain.push(cursor);
                chain.reverse();

                if chain.len() >= 3 && chain.len() <= 32 {
                    let window_size = chain.len();
                    let mut operand_regs = Vec::with_capacity(window_size);
                    for operand_expr in &chain {
                        operand_regs.push(self.emit_expression(operand_expr, None)?);
                    }
                    let arg_base = self.allocator.alloc_window(window_size)?;
                    for (idx, &reg) in operand_regs.iter().enumerate() {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, arg_base + idx as u16, reg, 0),
                            Some(span),
                        );
                    }
                    let sym_idx = self.pool.add_string("__builtin_str_concat_n")?;
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallSymbol,
                            dst,
                            sym_idx,
                            arg_base,
                            window_size as u8,
                        ),
                        Some(span),
                    );
                    for (operand_expr, &reg) in chain.iter().zip(operand_regs.iter()) {
                        if self.is_reference_expr(operand_expr)
                            && !self.is_borrowed_reference(operand_expr)
                        {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::DecRef, 0, reg, 0, 0),
                                Some(span),
                            );
                        }
                    }
                    self.allocator.free_window(arg_base, window_size);
                    for reg in operand_regs.into_iter().rev() {
                        self.allocator.free_temp(reg);
                    }
                    return Ok(());
                }

                let r_left = self.emit_expression(left, None)?;
                let r_right = self.emit_expression(right, None)?;
                let window_size = 2;
                let arg_base = self.allocator.alloc_window(window_size)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, r_left, 0),
                    Some(span),
                );
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base + 1, r_right, 0),
                    Some(span),
                );
                let sym_idx = self.pool.add_string("__builtin_str_concat")?;
                self.emit_instruction(
                    Instruction::format_call(
                        OpCode::CallSymbol,
                        dst,
                        sym_idx,
                        arg_base,
                        window_size as u8,
                    ),
                    Some(span),
                );
                if self.query_type(left.span()).is_reference_type()
                    && !self.is_borrowed_reference(left)
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_left, 0, 0),
                        Some(span),
                    );
                }
                if self.query_type(right.span()).is_reference_type()
                    && !self.is_borrowed_reference(right)
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_right, 0, 0),
                        Some(span),
                    );
                }
                self.allocator.free_window(arg_base, window_size);
                self.allocator.free_temp(r_left);
                self.allocator.free_temp(r_right);
                return Ok(());
            }
        }

        let mut register_left = self.emit_expression(left, None)?;
        let mut register_right = self.emit_expression(right, None)?;

        let left_type = self.query_type(left.span());
        let right_type = self.query_type(right.span());
        let operand_type = if left_type.is_numeric() && right_type.is_numeric() {
            if matches!(
                left_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Float64)
            ) || matches!(
                right_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Float64)
            ) {
                Type::Primitive(PrimitiveKind::Float64)
            } else if matches!(
                left_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Float32)
            ) || matches!(
                right_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Float32)
            ) {
                Type::Primitive(PrimitiveKind::Float32)
            } else if matches!(
                left_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Int64)
            ) || matches!(
                right_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::Int64)
            ) {
                Type::Primitive(PrimitiveKind::Int64)
            } else if matches!(
                left_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::UInt64)
            ) || matches!(
                right_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::UInt64)
            ) {
                Type::Primitive(PrimitiveKind::UInt64)
            } else if matches!(
                left_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::UInt32)
            ) || matches!(
                right_type.unwrap_alias(),
                Type::Primitive(PrimitiveKind::UInt32)
            ) {
                Type::Primitive(PrimitiveKind::UInt32)
            } else {
                Type::Primitive(PrimitiveKind::Int32)
            }
        } else if left_type == Type::Null {
            right_type.clone()
        } else {
            left_type.clone()
        };

        if operand_type.is_numeric() && left_type.is_numeric() && right_type.is_numeric() {
            register_left = self.convert_temp_if_numeric_differs(
                register_left,
                &left_type,
                &operand_type,
                span,
            )?;
            register_right = self.convert_temp_if_numeric_differs(
                register_right,
                &right_type,
                &operand_type,
                span,
            )?;
        }
        if is_null_comparison
            && matches!(
                operator,
                TokenKind::OperatorEqual | TokenKind::OperatorNotEqual
            )
        {
            let non_null_ty = if left_type == Type::Null {
                right_type.unwrap_alias()
            } else {
                left_type.unwrap_alias()
            };
            let is_always_non_null = matches!(non_null_ty, Type::Enum { .. })
                || matches!(
                    non_null_ty,
                    Type::Primitive(pk)
                        if !matches!(pk, PrimitiveKind::TuplePrimitive)
                );
            if is_always_non_null {
                let bool_val = u32::from(operator == TokenKind::OperatorNotEqual);
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadBool, 0, dst, bool_val),
                    Some(span),
                );
                self.allocator.free_temp(register_left);
                self.allocator.free_temp(register_right);
                return Ok(());
            }
        }
        let has_untyped_generic_equality = matches!(
            operator,
            TokenKind::OperatorEqual | TokenKind::OperatorNotEqual
        ) && self.function.symbol.contains('<')
            && !self.has_semantic_type(left.span())
            && !self.has_semantic_type(right.span());
        let opcode = if is_null_comparison || has_untyped_generic_equality {
            match operator {
                TokenKind::OperatorEqual => OpCode::EqRef,
                TokenKind::OperatorNotEqual => OpCode::NeqRef,
                _ => self.select_binary_opcode(operator, &operand_type),
            }
        } else {
            self.select_binary_opcode(operator, &operand_type)
        };

        self.emit_instruction(
            Instruction::format_a(opcode, 0, dst, register_left, register_right),
            Some(span),
        );

        if self.query_type(left.span()).is_reference_type() && !self.is_borrowed_reference(left) {
            self.emit_instruction(
                Instruction::format_a(OpCode::DecRef, 0, register_left, 0, 0),
                Some(span),
            );
        }
        if self.query_type(right.span()).is_reference_type() && !self.is_borrowed_reference(right) {
            self.emit_instruction(
                Instruction::format_a(OpCode::DecRef, 0, register_right, 0, 0),
                Some(span),
            );
        }

        self.allocator.free_temp(register_left);
        self.allocator.free_temp(register_right);
        Ok(())
    }

    fn select_compound_opcode(&self, operator: TokenKind, operand_type: &Type) -> OpCode {
        let is_floating = operand_type.is_floating_point();
        let is_i64 = matches!(operand_type, Type::Primitive(PrimitiveKind::Int64));
        let is_u64 = matches!(operand_type, Type::Primitive(PrimitiveKind::UInt64));
        let is_u32 = matches!(
            operand_type,
            Type::Primitive(PrimitiveKind::UInt8 | PrimitiveKind::UInt16 | PrimitiveKind::UInt32)
        );
        match operator {
            TokenKind::OperatorPlusAssign => {
                if is_floating {
                    OpCode::AddF64
                } else if is_i64 || is_u64 {
                    OpCode::AddI64
                } else {
                    OpCode::AddI32
                }
            }
            TokenKind::OperatorMinusAssign => {
                if is_floating {
                    OpCode::SubF64
                } else if is_i64 || is_u64 {
                    OpCode::SubI64
                } else {
                    OpCode::SubI32
                }
            }
            TokenKind::OperatorMultiplyAssign => {
                if is_floating {
                    OpCode::MulF64
                } else if is_i64 || is_u64 {
                    OpCode::MulI64
                } else {
                    OpCode::MulI32
                }
            }
            TokenKind::OperatorDivideAssign => {
                if is_floating {
                    OpCode::DivF64
                } else if is_u64 {
                    OpCode::DivU64
                } else if is_i64 {
                    OpCode::DivI64
                } else if is_u32 {
                    OpCode::DivU32
                } else {
                    OpCode::DivI32
                }
            }
            TokenKind::OperatorModuloAssign => {
                if is_floating {
                    OpCode::ModF64
                } else if is_u64 {
                    OpCode::ModU64
                } else if is_i64 {
                    OpCode::ModI64
                } else if is_u32 {
                    OpCode::ModU32
                } else {
                    OpCode::ModI32
                }
            }
            _ => OpCode::AddI32,
        }
    }

    fn select_binary_opcode(&self, operator: TokenKind, operand_type: &Type) -> OpCode {
        if operand_type.is_floating_point() {
            match operator {
                TokenKind::OperatorPlus => OpCode::AddF64,
                TokenKind::OperatorMinus => OpCode::SubF64,
                TokenKind::OperatorMultiply => OpCode::MulF64,
                TokenKind::OperatorDivide => OpCode::DivF64,
                TokenKind::OperatorModulo => OpCode::ModF64,
                TokenKind::OperatorEqual => OpCode::EqF64,
                TokenKind::OperatorNotEqual => OpCode::NeqF64,
                TokenKind::OperatorLessThan => OpCode::LtF64,
                TokenKind::OperatorLessEqual => OpCode::LteF64,
                TokenKind::OperatorGreaterThan => OpCode::GtF64,
                TokenKind::OperatorGreaterEqual => OpCode::GteF64,
                _ => OpCode::AddF64,
            }
        } else if matches!(operand_type, Type::Primitive(PrimitiveKind::UInt64)) {
            match operator {
                TokenKind::OperatorPlus => OpCode::AddI64,
                TokenKind::OperatorMinus => OpCode::SubI64,
                TokenKind::OperatorMultiply => OpCode::MulI64,
                TokenKind::OperatorDivide => OpCode::DivU64,
                TokenKind::OperatorModulo => OpCode::ModU64,
                TokenKind::PunctuationAmpersand => OpCode::Band,
                TokenKind::OperatorBitwiseOr => OpCode::Bor,
                TokenKind::OperatorBitwiseXor => OpCode::Bxor,
                TokenKind::OperatorShiftLeft => OpCode::Shl,
                TokenKind::OperatorShiftRight => OpCode::Lshr,
                TokenKind::OperatorEqual => OpCode::EqI64,
                TokenKind::OperatorNotEqual => OpCode::NeqI64,
                TokenKind::OperatorLessThan => OpCode::LtU64,
                TokenKind::OperatorLessEqual => OpCode::LteU64,
                TokenKind::OperatorGreaterThan => OpCode::GtU64,
                TokenKind::OperatorGreaterEqual => OpCode::GteU64,
                _ => OpCode::AddI64,
            }
        } else if matches!(operand_type, Type::Primitive(PrimitiveKind::Int64)) {
            match operator {
                TokenKind::OperatorPlus => OpCode::AddI64,
                TokenKind::OperatorMinus => OpCode::SubI64,
                TokenKind::OperatorMultiply => OpCode::MulI64,
                TokenKind::OperatorDivide => OpCode::DivI64,
                TokenKind::OperatorModulo => OpCode::ModI64,
                TokenKind::PunctuationAmpersand => OpCode::Band,
                TokenKind::OperatorBitwiseOr => OpCode::Bor,
                TokenKind::OperatorBitwiseXor => OpCode::Bxor,
                TokenKind::OperatorShiftLeft => OpCode::Shl,
                TokenKind::OperatorShiftRight => OpCode::Shr,
                TokenKind::OperatorEqual => OpCode::EqI64,
                TokenKind::OperatorNotEqual => OpCode::NeqI64,
                TokenKind::OperatorLessThan => OpCode::LtI64,
                TokenKind::OperatorLessEqual => OpCode::LteI64,
                TokenKind::OperatorGreaterThan => OpCode::GtI64,
                TokenKind::OperatorGreaterEqual => OpCode::GteI64,
                _ => OpCode::AddI64,
            }
        } else if matches!(operator, TokenKind::OperatorEqual) {
            if matches!(operand_type, Type::Class { symbol_name, .. } if symbol_name == "std::string" || symbol_name == "std.string" || symbol_name == "string")
            {
                OpCode::EqString
            } else if operand_type.is_reference_type()
                || matches!(
                    operand_type,
                    Type::GenericParameter { .. } | Type::Unresolved(_)
                )
            {
                OpCode::EqRef
            } else if matches!(operand_type, Type::Primitive(PrimitiveKind::Bool)) {
                OpCode::EqBool
            } else {
                OpCode::EqI32
            }
        } else if matches!(operator, TokenKind::OperatorNotEqual) {
            if matches!(operand_type, Type::Class { symbol_name, .. } if symbol_name == "std::string" || symbol_name == "std.string" || symbol_name == "string")
            {
                OpCode::NeqString
            } else if operand_type.is_reference_type()
                || matches!(
                    operand_type,
                    Type::GenericParameter { .. } | Type::Unresolved(_)
                )
            {
                OpCode::NeqRef
            } else if matches!(operand_type, Type::Primitive(PrimitiveKind::Bool)) {
                OpCode::NeqBool
            } else {
                OpCode::NeqI32
            }
        } else if matches!(
            operand_type,
            Type::Primitive(PrimitiveKind::UInt8 | PrimitiveKind::UInt16 | PrimitiveKind::UInt32)
        ) {
            match operator {
                TokenKind::OperatorPlus => OpCode::AddI32,
                TokenKind::OperatorMinus => OpCode::SubI32,
                TokenKind::OperatorMultiply => OpCode::MulI32,
                TokenKind::OperatorDivide => OpCode::DivU32,
                TokenKind::OperatorModulo => OpCode::ModU32,
                TokenKind::PunctuationAmpersand => OpCode::Band,
                TokenKind::OperatorBitwiseOr => OpCode::Bor,
                TokenKind::OperatorBitwiseXor => OpCode::Bxor,
                TokenKind::OperatorShiftLeft => OpCode::Shl,
                TokenKind::OperatorShiftRight => OpCode::Lshr,
                TokenKind::OperatorLessThan => OpCode::LtU32,
                TokenKind::OperatorLessEqual => OpCode::LteU32,
                TokenKind::OperatorGreaterThan => OpCode::GtU32,
                TokenKind::OperatorGreaterEqual => OpCode::GteU32,
                _ => OpCode::AddI32,
            }
        } else {
            // Default 32-bit integer arithmetic and bitwise
            match operator {
                TokenKind::OperatorPlus => OpCode::AddI32,
                TokenKind::OperatorMinus => OpCode::SubI32,
                TokenKind::OperatorMultiply => OpCode::MulI32,
                TokenKind::OperatorDivide => OpCode::DivI32,
                TokenKind::OperatorModulo => OpCode::ModI32,
                TokenKind::PunctuationAmpersand => OpCode::Band,
                TokenKind::OperatorBitwiseOr => OpCode::Bor,
                TokenKind::OperatorBitwiseXor => OpCode::Bxor,
                TokenKind::OperatorShiftLeft => OpCode::Shl,
                TokenKind::OperatorShiftRight => OpCode::Shr,
                TokenKind::OperatorLessThan => OpCode::LtI32,
                TokenKind::OperatorLessEqual => OpCode::LteI32,
                TokenKind::OperatorGreaterThan => OpCode::GtI32,
                TokenKind::OperatorGreaterEqual => OpCode::GteI32,
                _ => OpCode::AddI32,
            }
        }
    }

    fn emit_unary(
        &mut self,
        dst: u16,
        operator: TokenKind,
        operand: &Expression,
        is_prefix: bool,
        span: Span,
    ) -> Result<(), EmissionError> {
        let operand_type = self.query_type(operand.span());
        if matches!(operand_type, Type::Class { .. })
            && let Some((func_id, extern_sym)) = self.resolve_class_operator_dispatch(
                &operand_type,
                operator.as_static_str(),
                &[],
                &[],
            )
        {
            let r_op = self.emit_expression(operand, None)?;
            self.emit_class_operator_call(
                dst,
                operand,
                r_op,
                &[],
                func_id,
                extern_sym.as_deref(),
                span,
                true,
            )?;
            self.allocator.free_temp(r_op);
            return Ok(());
        }
        match operator {
            TokenKind::OperatorLogicalNot => {
                let r_op = self.emit_expression(operand, None)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::Not, 0, dst, r_op, 0),
                    Some(span),
                );
                self.allocator.free_temp(r_op);
            }
            TokenKind::OperatorPlus => {
                self.emit_expression(operand, Some(dst))?;
            }
            TokenKind::OperatorMinus => {
                let negated_literal_int = match operand {
                    Expression::Literal {
                        value: LiteralValue::Int(literal_int),
                        ..
                    } => Some(*literal_int as i128),
                    Expression::Literal {
                        value: LiteralValue::UInt(literal_uint),
                        ..
                    } => Some(*literal_uint as i128),
                    _ => None,
                };
                if let Some(raw_magnitude) = negated_literal_int {
                    let negated_i128 = -raw_magnitude;
                    let target_type = self.query_type(span).unwrap_alias().clone();
                    if matches!(
                        target_type,
                        Type::Primitive(PrimitiveKind::Float32 | PrimitiveKind::Float64)
                    ) {
                        let const_idx = self.pool.add_f64(negated_i128 as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                        return Ok(());
                    } else if matches!(
                        target_type,
                        Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                    ) {
                        let const_idx = self.pool.add_i64(negated_i128 as i64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(span),
                        );
                        return Ok(());
                    } else if negated_i128 >= i32::MIN as i128 && negated_i128 <= i32::MAX as i128 {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                negated_i128 as i32,
                            ),
                            Some(span),
                        );
                        return Ok(());
                    }
                }
                let r_op = self.emit_expression(operand, None)?;
                let operand_type = self.query_type(operand.span());
                let op = if operand_type.is_floating_point() {
                    OpCode::NegF64
                } else if matches!(
                    operand_type,
                    Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                ) {
                    OpCode::NegI64
                } else {
                    OpCode::NegI32
                };
                self.emit_instruction(Instruction::format_a(op, 0, dst, r_op, 0), Some(span));
                self.allocator.free_temp(r_op);
            }
            TokenKind::OperatorBitwiseNot => {
                let r_op = self.emit_expression(operand, None)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::Bnot, 0, dst, r_op, 0),
                    Some(span),
                );
                self.allocator.free_temp(r_op);
            }
            TokenKind::OperatorIncrement | TokenKind::OperatorDecrement => {
                let operand_type = self.query_type(operand.span());
                let is_float = operand_type.is_floating_point();
                let is_i64 = matches!(
                    operand_type,
                    Type::Primitive(PrimitiveKind::Int64 | PrimitiveKind::UInt64)
                );

                if let Expression::Identifier { span: id_span } = operand {
                    let name = self.get_lexeme(*id_span);
                    let local_reg = self.allocator.lookup_local(name).ok_or_else(|| {
                        EmissionError::SymbolNotFound {
                            symbol: name.to_string(),
                        }
                    })?;

                    if is_i64 || is_float {
                        let temp_one = self.allocator.alloc_temp()?;
                        let op = if is_i64 {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadI64, 0, temp_one, 1),
                                Some(span),
                            );
                            if matches!(operator, TokenKind::OperatorIncrement) {
                                OpCode::AddI64
                            } else {
                                OpCode::SubI64
                            }
                        } else {
                            let const_idx = self.pool.add_f64(1.0)?;
                            self.emit_instruction(
                                Instruction::format_b(
                                    OpCode::LoadConst,
                                    0,
                                    temp_one,
                                    const_idx as u32,
                                ),
                                Some(span),
                            );
                            if matches!(operator, TokenKind::OperatorIncrement) {
                                OpCode::AddF64
                            } else {
                                OpCode::SubF64
                            }
                        };

                        if is_prefix {
                            self.emit_instruction(
                                Instruction::format_a(op, 0, local_reg, local_reg, temp_one),
                                Some(span),
                            );
                            if dst != local_reg {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, local_reg, 0),
                                    Some(span),
                                );
                            }
                        } else {
                            if dst != local_reg {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, local_reg, 0),
                                    Some(span),
                                );
                            }
                            self.emit_instruction(
                                Instruction::format_a(op, 0, local_reg, local_reg, temp_one),
                                Some(span),
                            );
                        }
                        self.allocator.free_temp(temp_one);
                    } else {
                        let imm_op = if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddI32Imm
                        } else {
                            OpCode::SubI32Imm
                        };

                        if is_prefix {
                            self.emit_instruction(
                                Instruction::format_a(imm_op, 0, local_reg, local_reg, 1),
                                Some(span),
                            );
                            if dst != local_reg {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, local_reg, 0),
                                    Some(span),
                                );
                            }
                        } else {
                            // Postfix: yield old value first, then mutate local
                            if dst != local_reg {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, local_reg, 0),
                                    Some(span),
                                );
                            }
                            self.emit_instruction(
                                Instruction::format_a(imm_op, 0, local_reg, local_reg, 1),
                                Some(span),
                            );
                        }
                    }
                } else if let Expression::MemberAccess {
                    object,
                    member_span,
                    is_scope_resolution: true,
                    ..
                } = operand
                {
                    let obj_name = self.get_lexeme(object.span());
                    let member_name = self.get_lexeme(*member_span);
                    let full_sym = format!("{obj_name}::{member_name}");

                    if let Some(slot) = self
                        .static_layout
                        .and_then(|layout| layout.lookup_slot(&full_sym))
                    {
                        let cur_val = self.allocator.alloc_temp()?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::GetStatic, 0, cur_val, slot),
                            Some(span),
                        );
                        let temp_one = self.allocator.alloc_temp()?;
                        let op = if is_i64 {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadI64, 0, temp_one, 1),
                                Some(span),
                            );
                            if matches!(operator, TokenKind::OperatorIncrement) {
                                OpCode::AddI64
                            } else {
                                OpCode::SubI64
                            }
                        } else if is_float {
                            let const_idx = self.pool.add_f64(1.0)?;
                            self.emit_instruction(
                                Instruction::format_b(
                                    OpCode::LoadConst,
                                    0,
                                    temp_one,
                                    const_idx as u32,
                                ),
                                Some(span),
                            );
                            if matches!(operator, TokenKind::OperatorIncrement) {
                                OpCode::AddF64
                            } else {
                                OpCode::SubF64
                            }
                        } else {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadI32, 0, temp_one, 1),
                                Some(span),
                            );
                            if matches!(operator, TokenKind::OperatorIncrement) {
                                OpCode::AddI32
                            } else {
                                OpCode::SubI32
                            }
                        };

                        if is_prefix {
                            self.emit_instruction(
                                Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                                Some(span),
                            );
                            self.emit_instruction(
                                Instruction::format_b(OpCode::SetStatic, 0, cur_val, slot),
                                Some(span),
                            );
                            if dst != cur_val {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                    Some(span),
                                );
                            }
                        } else {
                            if dst != cur_val {
                                self.emit_instruction(
                                    Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                    Some(span),
                                );
                            }
                            self.emit_instruction(
                                Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                                Some(span),
                            );
                            self.emit_instruction(
                                Instruction::format_b(OpCode::SetStatic, 0, cur_val, slot),
                                Some(span),
                            );
                        }
                        self.allocator.free_temp(temp_one);
                        self.allocator.free_temp(cur_val);
                    }
                } else if let Expression::MemberAccess {
                    object,
                    member_span,
                    is_scope_resolution: false,
                    ..
                } = operand
                {
                    let r_obj = self.emit_expression(object, None)?;
                    let member_name = self.get_lexeme(*member_span);
                    let offset = self.resolve_field_offset(object.span(), member_name);
                    let field_tag = self.resolve_field_type_tag(object.span(), member_name);
                    let is_weak = self.is_weak_field(object.span(), member_name);
                    let set_flags = if field_tag > 0 {
                        (field_tag << 1)
                            | (if is_weak {
                                solix_common::bytecode::instruction::FLAG_WEAK
                            } else {
                                0
                            })
                    } else if is_weak {
                        solix_common::bytecode::instruction::FLAG_WEAK
                    } else {
                        0
                    };
                    let cur_val = self.allocator.alloc_temp()?;
                    let weak_flag = if is_weak {
                        solix_common::bytecode::instruction::FLAG_WEAK
                    } else {
                        0
                    };
                    self.emit_instruction(
                        Instruction::format_a(
                            OpCode::GetField,
                            (field_tag << 1) | weak_flag,
                            cur_val,
                            r_obj,
                            offset,
                        ),
                        Some(span),
                    );
                    let temp_one = self.allocator.alloc_temp()?;
                    let op = if is_i64 {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadI64, 0, temp_one, 1),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddI64
                        } else {
                            OpCode::SubI64
                        }
                    } else if is_float {
                        let const_idx = self.pool.add_f64(1.0)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, temp_one, const_idx as u32),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddF64
                        } else {
                            OpCode::SubF64
                        }
                    } else {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadI32, 0, temp_one, 1),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddI32
                        } else {
                            OpCode::SubI32
                        }
                    };
                    if is_prefix {
                        self.emit_instruction(
                            Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(
                                OpCode::SetField,
                                set_flags,
                                cur_val,
                                r_obj,
                                offset,
                            ),
                            Some(span),
                        );
                        if dst != cur_val {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                Some(span),
                            );
                        }
                    } else {
                        if dst != cur_val {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                Some(span),
                            );
                        }
                        self.emit_instruction(
                            Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(
                                OpCode::SetField,
                                set_flags,
                                cur_val,
                                r_obj,
                                offset,
                            ),
                            Some(span),
                        );
                    }
                    self.allocator.free_temp(temp_one);
                    self.allocator.free_temp(cur_val);
                    self.allocator.free_temp(r_obj);
                } else if let Expression::ArrayAccess {
                    span: arr_span,
                    array,
                    index,
                } = operand
                {
                    let r_arr = self.emit_expression(array, None)?;
                    let r_idx = self.emit_expression(index, None)?;
                    let cur_val = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::GetArray, 0, cur_val, r_arr, r_idx),
                        Some(*arr_span),
                    );
                    let temp_one = self.allocator.alloc_temp()?;
                    let op = if is_i64 {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadI64, 0, temp_one, 1),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddI64
                        } else {
                            OpCode::SubI64
                        }
                    } else if is_float {
                        let const_idx = self.pool.add_f64(1.0)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, temp_one, const_idx as u32),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddF64
                        } else {
                            OpCode::SubF64
                        }
                    } else {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadI32, 0, temp_one, 1),
                            Some(span),
                        );
                        if matches!(operator, TokenKind::OperatorIncrement) {
                            OpCode::AddI32
                        } else {
                            OpCode::SubI32
                        }
                    };

                    if is_prefix {
                        self.emit_instruction(
                            Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::SetArray, 0, r_arr, r_idx, cur_val),
                            Some(span),
                        );
                        if dst != cur_val {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                Some(span),
                            );
                        }
                    } else {
                        if dst != cur_val {
                            self.emit_instruction(
                                Instruction::format_a(OpCode::Mov, 0, dst, cur_val, 0),
                                Some(span),
                            );
                        }
                        self.emit_instruction(
                            Instruction::format_a(op, 0, cur_val, cur_val, temp_one),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::SetArray, 0, r_arr, r_idx, cur_val),
                            Some(span),
                        );
                    }
                    self.allocator.free_temp(temp_one);
                    self.allocator.free_temp(cur_val);
                    self.allocator.free_temp(r_idx);
                    self.allocator.free_temp(r_arr);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Emits an expression evaluated purely for side effects (skipping any trailing result `Mov`).
    pub(super) fn emit_discarded_expression(
        &mut self,
        expr: &Expression,
    ) -> Result<(), EmissionError> {
        if let Expression::Assignment {
            span,
            target,
            operator,
            value,
        } = expr
        {
            return self.emit_assignment(None, target, *operator, value, *span);
        }
        let target_hint = self.resolve_assignment_target_local(expr);
        let temp = self.emit_expression(expr, target_hint)?;
        if self.is_reference_expr(expr)
            && !self.is_borrowed_reference(expr)
            && matches!(
                expr,
                Expression::MethodCall { .. }
                    | Expression::NewInstance { .. }
                    | Expression::ArrayCreation { .. }
                    | Expression::ArrayLiteral { .. }
                    | Expression::TupleCreation { .. }
                    | Expression::Lambda { .. }
                    | Expression::Block { .. }
                    | Expression::Ternary { .. }
                    | Expression::Unary { .. }
                    | Expression::Binary { .. }
                    | Expression::Cast { .. }
            )
        {
            self.emit_instruction(
                Instruction::format_a(OpCode::DecRef, 0, temp, 0, 0),
                Some(expr.span()),
            );
            if !self.try_temp_ref_stack.is_empty() {
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadNull, 0, temp, 0),
                    Some(expr.span()),
                );
            }
        }
        if target_hint != Some(temp) {
            self.allocator.free_temp(temp);
        }
        Ok(())
    }

    fn emit_assignment(
        &mut self,
        dst: Option<u16>,
        target: &Expression,
        operator: TokenKind,
        value: &Expression,
        span: Span,
    ) -> Result<(), EmissionError> {
        if let Expression::Identifier { span: id_span } = target {
            let name = self.get_lexeme(*id_span).to_string();
            if let Some(local_reg) = self.allocator.lookup_local(&name) {
                if matches!(operator, TokenKind::OperatorAssign) {
                    let is_ref = self.allocator.is_active_ref(local_reg)
                        || self.query_type(target.span()).is_reference_type();
                    let value_type = self.query_type(value.span());
                    let target_type = self.query_type(target.span());
                    let needs_conv = target_type.unwrap_alias() != value_type.unwrap_alias()
                        && Self::is_numeric_or_char(target_type.unwrap_alias())
                        && Self::is_numeric_or_char(value_type.unwrap_alias());
                    let direct_target =
                        (!is_ref && !needs_conv && is_direct_eval_safe(value)).then_some(local_reg);

                    let mut r_val = self.emit_expression(value, direct_target)?;
                    if needs_conv {
                        r_val = self.convert_temp_if_numeric_differs(
                            r_val,
                            &value_type,
                            &target_type,
                            span,
                        )?;
                    }
                    if is_ref && self.is_borrowed_reference(value) {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::IncRef, 0, r_val, 0, 0),
                            Some(span),
                        );
                    }
                    if is_ref {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, local_reg, 0, 0),
                            Some(span),
                        );
                    }
                    if r_val != local_reg {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, local_reg, r_val, 0),
                            Some(span),
                        );
                    }
                    if let Some(dst_reg) = dst
                        && dst_reg != local_reg
                    {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, dst_reg, local_reg, 0),
                            Some(span),
                        );
                    }
                    if r_val != local_reg {
                        self.allocator.free_temp(r_val);
                    }
                    return Ok(());
                }

                let target_type = self.query_type(target.span());
                if matches!(operator, TokenKind::OperatorPlusAssign)
                    && matches!(
                        &target_type,
                        Type::Class { symbol_name, .. }
                            if symbol_name == "std::string"
                                || symbol_name == "std.string"
                                || symbol_name == "string"
                    )
                {
                    let r_val = self.emit_expression(value, None)?;
                    let window_size = 2;
                    let arg_base = self.allocator.alloc_window(window_size)?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, arg_base, local_reg, 0),
                        Some(span),
                    );
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, arg_base + 1, r_val, 0),
                        Some(span),
                    );
                    let sym_idx = self.pool.add_string("__builtin_str_concat")?;
                    let r_res = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallSymbol,
                            r_res,
                            sym_idx,
                            arg_base,
                            window_size as u8,
                        ),
                        Some(span),
                    );
                    self.allocator.free_window(arg_base, window_size);
                    // Release the previous string in `local_reg` and any owned RHS temp before
                    // storing the newly allocated concatenated string.
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, local_reg, 0, 0),
                        Some(span),
                    );
                    if !self.is_borrowed_reference(value) {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(span),
                            );
                        }
                    }
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, local_reg, r_res, 0),
                        Some(span),
                    );
                    self.allocator.free_temp(r_res);
                    self.allocator.free_temp(r_val);
                    if let Some(dst_reg) = dst
                        && dst_reg != local_reg
                    {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, dst_reg, local_reg, 0),
                            Some(span),
                        );
                    }
                    return Ok(());
                }

                let is_narrow_or_i32 = matches!(
                    target_type,
                    Type::Primitive(
                        PrimitiveKind::Int8
                            | PrimitiveKind::Int16
                            | PrimitiveKind::Int32
                            | PrimitiveKind::UInt8
                            | PrimitiveKind::UInt16
                            | PrimitiveKind::UInt32
                            | PrimitiveKind::Char
                    )
                );

                if let Expression::Literal {
                    value: LiteralValue::Int(imm_val),
                    ..
                } = value
                    && is_narrow_or_i32
                    && *imm_val >= -32768
                    && *imm_val <= 32767
                    && matches!(
                        operator,
                        TokenKind::OperatorPlusAssign | TokenKind::OperatorMinusAssign
                    )
                {
                    let imm_op = if matches!(operator, TokenKind::OperatorPlusAssign) {
                        OpCode::AddI32Imm
                    } else {
                        OpCode::SubI32Imm
                    };
                    self.emit_instruction(
                        Instruction::format_a(
                            imm_op,
                            0,
                            local_reg,
                            local_reg,
                            *imm_val as i16 as u16,
                        ),
                        Some(span),
                    );
                } else {
                    let mut r_val = self.emit_expression(value, None)?;
                    let value_type = self.query_type(value.span());
                    if target_type.is_numeric()
                        && value_type.is_numeric()
                        && value_type != target_type
                    {
                        r_val = self.convert_temp_if_numeric_differs(
                            r_val,
                            &value_type,
                            &target_type,
                            span,
                        )?;
                    }
                    let op = self.select_compound_opcode(operator, &target_type);
                    self.emit_instruction(
                        Instruction::format_a(op, 0, local_reg, local_reg, r_val),
                        Some(span),
                    );
                    self.allocator.free_temp(r_val);
                }

                if let Some(dst_reg) = dst
                    && dst_reg != local_reg
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, dst_reg, local_reg, 0),
                        Some(span),
                    );
                }
            } else if let Some(r_this) = self.allocator.lookup_local("this")
                && let Some((offset, field_tag, is_weak)) = self.resolve_this_field_info(&name)
            {
                let target_type = self.query_type(target.span());
                self.emit_instance_field_assignment(
                    r_this,
                    offset,
                    field_tag,
                    is_weak,
                    &target_type,
                    operator,
                    value,
                    dst,
                    span,
                    span,
                )?;
                return Ok(());
            } else if let Some(slot) = self.resolve_static_slot(&name) {
                let mut r_val = self.emit_expression(value, None)?;
                let value_type = self.query_type(value.span());
                let target_type = self.query_type(target.span());
                let mut rhs_is_owned =
                    value_type.is_reference_type() && !self.is_borrowed_reference(value);
                if target_type.is_numeric() && value_type.is_numeric() && value_type != target_type
                {
                    r_val = self.convert_temp_if_numeric_differs(
                        r_val,
                        &value_type,
                        &target_type,
                        span,
                    )?;
                }
                if !matches!(operator, TokenKind::OperatorAssign) {
                    let r_cur = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStatic, 0, r_cur, slot),
                        Some(span),
                    );
                    let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign)
                        && matches!(
                            target_type.unwrap_alias(),
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std::string"
                                    || symbol_name == "std.string"
                                    || symbol_name == "string"
                        ) {
                        let r_out = self.allocator.alloc_temp()?;
                        let win_base = self.allocator.alloc_window(2)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base, r_cur, 0),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base + 1, r_val, 0),
                            Some(span),
                        );
                        let concat_sym = self.pool.add_string("__builtin_str_concat")?;
                        self.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallSymbol,
                                r_out,
                                concat_sym,
                                win_base,
                                2,
                            ),
                            Some(span),
                        );
                        self.allocator.free_window(win_base, 2);
                        r_out
                    } else {
                        let op = self.select_compound_opcode(operator, &target_type);
                        let r_out = self.allocator.alloc_temp()?;
                        self.emit_instruction(
                            Instruction::format_a(op, 0, r_out, r_cur, r_val),
                            Some(span),
                        );
                        r_out
                    };
                    if rhs_is_owned {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_cur);
                    self.allocator.free_temp(r_val);
                    r_val = r_calc;
                    rhs_is_owned = target_type.is_reference_type();
                }
                self.emit_instruction(
                    Instruction::format_b(OpCode::SetStatic, 0, r_val, slot),
                    Some(span),
                );
                if let Some(dst_reg) = dst
                    && dst_reg != r_val
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                        Some(span),
                    );
                }
                if rhs_is_owned {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                        Some(span),
                    );
                    if !self.try_temp_ref_stack.is_empty() {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                            Some(span),
                        );
                    }
                }
                self.allocator.free_temp(r_val);
                return Ok(());
            } else {
                let mangled_static = self.mangle_extern_static_symbol(&name);
                let const_idx = self.pool.add_string(&mangled_static)?;
                let mut r_val = self.emit_expression(value, None)?;
                let value_type = self.query_type(value.span());
                let target_type = self.query_type(target.span());
                let mut rhs_is_owned =
                    value_type.is_reference_type() && !self.is_borrowed_reference(value);
                if target_type.is_numeric() && value_type.is_numeric() && value_type != target_type
                {
                    r_val = self.convert_temp_if_numeric_differs(
                        r_val,
                        &value_type,
                        &target_type,
                        span,
                    )?;
                }
                if !matches!(operator, TokenKind::OperatorAssign) {
                    let r_cur = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStaticGlobal, 0, r_cur, const_idx as u32),
                        Some(span),
                    );
                    let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign)
                        && matches!(
                            target_type.unwrap_alias(),
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std::string"
                                    || symbol_name == "std.string"
                                    || symbol_name == "string"
                        ) {
                        let r_out = self.allocator.alloc_temp()?;
                        let win_base = self.allocator.alloc_window(2)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base, r_cur, 0),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base + 1, r_val, 0),
                            Some(span),
                        );
                        let concat_sym = self.pool.add_string("__builtin_str_concat")?;
                        self.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallSymbol,
                                r_out,
                                concat_sym,
                                win_base,
                                2,
                            ),
                            Some(span),
                        );
                        self.allocator.free_window(win_base, 2);
                        r_out
                    } else {
                        let op = self.select_compound_opcode(operator, &target_type);
                        let r_out = self.allocator.alloc_temp()?;
                        self.emit_instruction(
                            Instruction::format_a(op, 0, r_out, r_cur, r_val),
                            Some(span),
                        );
                        r_out
                    };
                    if rhs_is_owned {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_cur);
                    self.allocator.free_temp(r_val);
                    r_val = r_calc;
                    rhs_is_owned = target_type.is_reference_type();
                }
                self.emit_instruction(
                    Instruction::format_b(OpCode::SetStaticGlobal, 0, r_val, const_idx as u32),
                    Some(span),
                );
                if let Some(dst_reg) = dst
                    && dst_reg != r_val
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                        Some(span),
                    );
                }
                if rhs_is_owned {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                        Some(span),
                    );
                    if !self.try_temp_ref_stack.is_empty() {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                            Some(span),
                        );
                    }
                }
                self.allocator.free_temp(r_val);
                return Ok(());
            }
        } else if let Expression::MemberAccess {
            span: mem_span,
            object,
            member_span,
            is_scope_resolution: true,
        } = target
        {
            let obj_name = self.get_lexeme(object.span());
            let member_name = self.get_lexeme(*member_span);
            let full_sym = format!("{obj_name}::{member_name}");

            let mut r_val = self.emit_expression(value, None)?;
            let value_type = self.query_type(value.span());
            let target_type = self.query_type(target.span());
            let mut rhs_is_owned =
                value_type.is_reference_type() && !self.is_borrowed_reference(value);
            if target_type.is_numeric() && value_type.is_numeric() && value_type != target_type {
                r_val =
                    self.convert_temp_if_numeric_differs(r_val, &value_type, &target_type, span)?;
            }
            if let Some(slot) = self
                .static_layout
                .and_then(|layout| layout.lookup_slot(&full_sym))
            {
                if !matches!(operator, TokenKind::OperatorAssign) {
                    let r_cur = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStatic, 0, r_cur, slot),
                        Some(*mem_span),
                    );
                    let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign)
                        && matches!(
                            target_type.unwrap_alias(),
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std::string"
                                    || symbol_name == "std.string"
                                    || symbol_name == "string"
                        ) {
                        let r_out = self.allocator.alloc_temp()?;
                        let win_base = self.allocator.alloc_window(2)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base, r_cur, 0),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base + 1, r_val, 0),
                            Some(span),
                        );
                        let concat_sym = self.pool.add_string("__builtin_str_concat")?;
                        self.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallSymbol,
                                r_out,
                                concat_sym,
                                win_base,
                                2,
                            ),
                            Some(span),
                        );
                        self.allocator.free_window(win_base, 2);
                        r_out
                    } else {
                        let op = self.select_compound_opcode(operator, &target_type);
                        let r_out = self.allocator.alloc_temp()?;
                        self.emit_instruction(
                            Instruction::format_a(op, 0, r_out, r_cur, r_val),
                            Some(span),
                        );
                        r_out
                    };
                    if rhs_is_owned {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(*mem_span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(*mem_span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_cur);
                    self.allocator.free_temp(r_val);
                    r_val = r_calc;
                    rhs_is_owned = target_type.is_reference_type();
                }
                self.emit_instruction(
                    Instruction::format_b(OpCode::SetStatic, 0, r_val, slot),
                    Some(*mem_span),
                );
            } else {
                let mangled_static = self.mangle_extern_static_symbol(&full_sym);
                let const_idx = self.pool.add_string(&mangled_static)?;
                if !matches!(operator, TokenKind::OperatorAssign) {
                    let r_cur = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_b(OpCode::GetStaticGlobal, 0, r_cur, const_idx as u32),
                        Some(*mem_span),
                    );
                    let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign)
                        && matches!(
                            target_type.unwrap_alias(),
                            Type::Class { symbol_name, .. }
                                if symbol_name == "std::string"
                                    || symbol_name == "std.string"
                                    || symbol_name == "string"
                        ) {
                        let r_out = self.allocator.alloc_temp()?;
                        let win_base = self.allocator.alloc_window(2)?;
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base, r_cur, 0),
                            Some(span),
                        );
                        self.emit_instruction(
                            Instruction::format_a(OpCode::Mov, 0, win_base + 1, r_val, 0),
                            Some(span),
                        );
                        let concat_sym = self.pool.add_string("__builtin_str_concat")?;
                        self.emit_instruction(
                            Instruction::format_call(
                                OpCode::CallSymbol,
                                r_out,
                                concat_sym,
                                win_base,
                                2,
                            ),
                            Some(span),
                        );
                        self.allocator.free_window(win_base, 2);
                        r_out
                    } else {
                        let op = self.select_compound_opcode(operator, &target_type);
                        let r_out = self.allocator.alloc_temp()?;
                        self.emit_instruction(
                            Instruction::format_a(op, 0, r_out, r_cur, r_val),
                            Some(span),
                        );
                        r_out
                    };
                    if rhs_is_owned {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(*mem_span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(*mem_span),
                            );
                        }
                    }
                    self.allocator.free_temp(r_cur);
                    self.allocator.free_temp(r_val);
                    r_val = r_calc;
                    rhs_is_owned = target_type.is_reference_type();
                }
                self.emit_instruction(
                    Instruction::format_b(OpCode::SetStaticGlobal, 0, r_val, const_idx as u32),
                    Some(*mem_span),
                );
            }
            if let Some(dst_reg) = dst
                && dst_reg != r_val
            {
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                    Some(span),
                );
            }
            if rhs_is_owned {
                self.emit_instruction(
                    Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                    Some(*mem_span),
                );
                if !self.try_temp_ref_stack.is_empty() {
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                        Some(*mem_span),
                    );
                }
            }
            self.allocator.free_temp(r_val);
        } else if let Expression::MemberAccess {
            span: mem_span,
            object,
            member_span,
            is_scope_resolution: false,
        } = target
        {
            let r_obj = self.emit_expression(object, None)?;
            let target_type = self.query_type(target.span());
            let member_name = self.get_lexeme(*member_span);
            let offset = self.resolve_field_offset(object.span(), member_name);
            let field_tag = self.resolve_field_type_tag(object.span(), member_name);
            let is_weak = self.is_weak_field(object.span(), member_name);
            self.emit_instance_field_assignment(
                r_obj,
                offset,
                field_tag,
                is_weak,
                &target_type,
                operator,
                value,
                dst,
                *mem_span,
                span,
            )?;
            self.allocator.free_temp(r_obj);
        } else if let Expression::ArrayAccess {
            span: arr_span,
            array,
            index,
        } = target
        {
            let array_type = self.query_type(array.span());
            let index_type = self.query_type(index.span());
            let is_builtin_string = matches!(
                &array_type,
                Type::Class { symbol_name, .. }
                    if symbol_name == "std.string"
                        || symbol_name == "string"
                        || symbol_name == "std::string"
            );
            if !is_builtin_string && matches!(array_type, Type::Class { .. }) {
                let r_arr = self.emit_expression(array, None)?;
                let r_idx = self.emit_expression(index, None)?;
                let mut r_val = self.emit_expression(value, None)?;
                let value_type = self.query_type(value.span());
                let target_type = self.query_type(target.span());
                if target_type.is_floating_point()
                    && (value_type.is_signed_integer() || value_type.is_unsigned_integer())
                {
                    let converted_reg = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::ConvIToF, 0, converted_reg, r_val, 0),
                        Some(span),
                    );
                    self.allocator.free_temp(r_val);
                    r_val = converted_reg;
                }

                if !matches!(operator, TokenKind::OperatorAssign) {
                    let getter_reg = self.allocator.alloc_temp()?;
                    if let Some((getter_fid, getter_ext)) = self.resolve_class_operator_dispatch(
                        &array_type,
                        "[]",
                        std::slice::from_ref(&index_type),
                        &[index.as_ref()],
                    ) {
                        self.emit_class_operator_call(
                            getter_reg,
                            array,
                            r_arr,
                            &[(r_idx, index.as_ref())],
                            getter_fid,
                            getter_ext.as_deref(),
                            *arr_span,
                            false,
                        )?;
                    }
                    let op = self.select_compound_opcode(operator, &target_type);
                    let r_calc = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_a(op, 0, r_calc, getter_reg, r_val),
                        Some(span),
                    );
                    self.allocator.free_temp(getter_reg);
                    self.allocator.free_temp(r_val);
                    r_val = r_calc;
                }

                let setter_val_type = if target_type == Type::Error {
                    value_type.clone()
                } else {
                    target_type.clone()
                };
                if let Some(dst_reg) = dst
                    && dst_reg != r_val
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                        Some(span),
                    );
                }
                if let Some((setter_fid, setter_ext)) = self.resolve_class_operator_dispatch(
                    &array_type,
                    "[]",
                    &[index_type, setter_val_type],
                    &[index.as_ref(), value],
                ) {
                    let call_dst = self.allocator.alloc_temp()?;
                    self.emit_class_operator_call(
                        call_dst,
                        array,
                        r_arr,
                        &[(r_idx, index.as_ref()), (r_val, value)],
                        setter_fid,
                        setter_ext.as_deref(),
                        *arr_span,
                        true,
                    )?;
                    self.allocator.free_temp(call_dst);
                }
                self.allocator.free_temp(r_val);
                self.allocator.free_temp(r_idx);
                self.allocator.free_temp(r_arr);
                return Ok(());
            }

            let r_arr = self.emit_expression(array, None)?;
            let r_idx = self.emit_expression(index, None)?;
            let mut r_val = self.emit_expression(value, None)?;
            let value_type = self.query_type(value.span());
            let target_type = self.query_type(target.span());
            if target_type.is_numeric() && value_type.is_numeric() && value_type != target_type {
                r_val =
                    self.convert_temp_if_numeric_differs(r_val, &value_type, &target_type, span)?;
            }

            let mut rhs_is_owned =
                self.is_reference_expr(value) && !self.is_borrowed_reference(value);
            if !matches!(operator, TokenKind::OperatorAssign) {
                let r_cur = self.allocator.alloc_temp()?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::GetArray, 0, r_cur, r_arr, r_idx),
                    Some(*arr_span),
                );
                let is_string_elem = matches!(
                    target_type.unwrap_alias(),
                    Type::Class { symbol_name, .. }
                        if symbol_name == "std::string"
                            || symbol_name == "std.string"
                            || symbol_name == "string"
                );
                let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign) && is_string_elem
                {
                    let win_base = self.allocator.alloc_window(2)?;
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, win_base, r_cur, 0),
                        Some(span),
                    );
                    self.emit_instruction(
                        Instruction::format_a(OpCode::Mov, 0, win_base + 1, r_val, 0),
                        Some(span),
                    );
                    let concat_sym = self.pool.add_string("__builtin_str_concat")?;
                    let r_concat = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_call(
                            OpCode::CallSymbol,
                            r_concat,
                            concat_sym,
                            win_base,
                            2,
                        ),
                        Some(span),
                    );
                    self.allocator.free_window(win_base, 2);
                    if rhs_is_owned {
                        self.emit_instruction(
                            Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                            Some(span),
                        );
                        if !self.try_temp_ref_stack.is_empty() {
                            self.emit_instruction(
                                Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                                Some(span),
                            );
                        }
                    }
                    rhs_is_owned = true;
                    r_concat
                } else {
                    let operand_type = self.query_type(target.span());
                    let op = self.select_compound_opcode(operator, &operand_type);
                    let r_arith = self.allocator.alloc_temp()?;
                    self.emit_instruction(
                        Instruction::format_a(op, 0, r_arith, r_cur, r_val),
                        Some(span),
                    );
                    rhs_is_owned = false;
                    r_arith
                };
                self.allocator.free_temp(r_cur);
                self.allocator.free_temp(r_val);
                r_val = r_calc;
            }

            self.emit_instruction(
                Instruction::format_a(OpCode::SetArray, 0, r_arr, r_idx, r_val),
                Some(*arr_span),
            );

            if let Some(dst_reg) = dst
                && dst_reg != r_val
            {
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                    Some(span),
                );
            }
            if rhs_is_owned {
                self.emit_instruction(
                    Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                    Some(*arr_span),
                );
                if !self.try_temp_ref_stack.is_empty() {
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                        Some(*arr_span),
                    );
                }
            }
            self.allocator.free_temp(r_val);
            self.allocator.free_temp(r_idx);
            self.allocator.free_temp(r_arr);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_instance_field_assignment(
        &mut self,
        r_obj: u16,
        offset: u16,
        field_tag: u8,
        is_weak: bool,
        target_type: &Type,
        operator: TokenKind,
        value: &Expression,
        dst: Option<u16>,
        mem_span: Span,
        span: Span,
    ) -> Result<(), EmissionError> {
        let mut r_val = self.emit_expression(value, None)?;
        let value_type = self.query_type(value.span());
        if target_type.is_numeric() && value_type.is_numeric() && &value_type != target_type {
            r_val = self.convert_temp_if_numeric_differs(r_val, &value_type, target_type, span)?;
        }
        let weak_flag = if is_weak {
            solix_common::bytecode::instruction::FLAG_WEAK
        } else {
            0
        };
        let set_flags = if field_tag > 0 {
            (field_tag << 1) | weak_flag
        } else {
            weak_flag
        };
        let is_string_target = matches!(
            target_type,
            Type::Class { symbol_name, .. }
                if symbol_name == "std::string"
                    || symbol_name == "std.string"
                    || symbol_name == "string"
        );
        let mut rhs_is_owned =
            self.query_type(value.span()).is_reference_type() && !self.is_borrowed_reference(value);

        if !matches!(operator, TokenKind::OperatorAssign) {
            let r_cur = self.allocator.alloc_temp()?;
            self.emit_instruction(
                Instruction::format_a(
                    OpCode::GetField,
                    (field_tag << 1) | weak_flag,
                    r_cur,
                    r_obj,
                    offset,
                ),
                Some(mem_span),
            );
            let r_calc = if matches!(operator, TokenKind::OperatorPlusAssign) && is_string_target {
                let window_size = 2;
                let arg_base = self.allocator.alloc_window(window_size)?;
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base, r_cur, 0),
                    Some(span),
                );
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, arg_base + 1, r_val, 0),
                    Some(span),
                );
                let sym_idx = self.pool.add_string("__builtin_str_concat")?;
                let r_concat = self.allocator.alloc_temp()?;
                self.emit_instruction(
                    Instruction::format_call(
                        OpCode::CallSymbol,
                        r_concat,
                        sym_idx,
                        arg_base,
                        window_size as u8,
                    ),
                    Some(span),
                );
                self.allocator.free_window(arg_base, window_size);
                if rhs_is_owned {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                        Some(span),
                    );
                    if !self.try_temp_ref_stack.is_empty() {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                            Some(span),
                        );
                    }
                }
                rhs_is_owned = true;
                r_concat
            } else {
                let op = self.select_compound_opcode(operator, target_type);
                let r_arith = self.allocator.alloc_temp()?;
                self.emit_instruction(
                    Instruction::format_a(op, 0, r_arith, r_cur, r_val),
                    Some(span),
                );
                rhs_is_owned = false;
                r_arith
            };
            self.allocator.free_temp(r_cur);
            self.allocator.free_temp(r_val);
            r_val = r_calc;
        }

        self.emit_instruction(
            Instruction::format_a(OpCode::SetField, set_flags, r_val, r_obj, offset),
            Some(mem_span),
        );

        if let Some(dst_reg) = dst
            && dst_reg != r_val
        {
            self.emit_instruction(
                Instruction::format_a(OpCode::Mov, 0, dst_reg, r_val, 0),
                Some(span),
            );
        }
        let is_weak_field = (set_flags & solix_common::bytecode::instruction::FLAG_WEAK) != 0;
        if target_type.is_reference_type() && rhs_is_owned && !is_weak_field {
            self.emit_instruction(
                Instruction::format_a(OpCode::DecRef, 0, r_val, 0, 0),
                Some(mem_span),
            );
            if !self.try_temp_ref_stack.is_empty() {
                self.emit_instruction(
                    Instruction::format_b(OpCode::LoadNull, 0, r_val, 0),
                    Some(mem_span),
                );
            }
        }
        self.allocator.free_temp(r_val);
        Ok(())
    }

    fn emit_ternary(
        &mut self,
        dst: u16,
        condition: &Expression,
        then_branch: &Expression,
        else_branch: &Expression,
        span: Span,
    ) -> Result<(), EmissionError> {
        let condition_register = self.emit_expression(condition, None)?;
        let jump_false_pc = self.emit_instruction(
            Instruction::format_c(OpCode::JumpIfFalse, 0, condition_register, 0),
            Some(span),
        );
        self.allocator.free_temp(condition_register);

        let result_type = self.query_type(span);
        let result_unwrapped = result_type.unwrap_alias();
        let is_reference_result = result_type.is_reference_type()
            || matches!(
                result_unwrapped,
                solix_common::types::Type::GenericParameter { .. }
                    | solix_common::types::Type::Unresolved(_)
            );

        self.emit_expression(then_branch, Some(dst))?;
        let then_type = self.query_type(then_branch.span());
        let then_unwrapped = then_type.unwrap_alias();
        if Self::is_numeric_or_char(then_unwrapped)
            && Self::is_numeric_or_char(result_unwrapped)
            && then_unwrapped != result_unwrapped
        {
            self.emit_numeric_conversion(
                dst,
                dst,
                then_unwrapped,
                result_unwrapped,
                then_branch.span(),
            )?;
        }
        if is_reference_result && self.is_borrowed_reference(then_branch) {
            self.emit_instruction(
                Instruction::format_a(OpCode::IncRef, 0, dst, 0, 0),
                Some(then_branch.span()),
            );
        }
        let jump_exit_pc =
            self.emit_instruction(Instruction::format_c(OpCode::Jump, 0, 0, 0), Some(span));

        let else_start_pc = self.function.instructions.len() as i32;
        let false_offset = else_start_pc - jump_false_pc as i32;
        self.function.instructions[jump_false_pc as usize] =
            Instruction::format_c(OpCode::JumpIfFalse, 0, condition_register, false_offset);

        self.emit_expression(else_branch, Some(dst))?;
        let else_type = self.query_type(else_branch.span());
        let else_unwrapped = else_type.unwrap_alias();
        if Self::is_numeric_or_char(else_unwrapped)
            && Self::is_numeric_or_char(result_unwrapped)
            && else_unwrapped != result_unwrapped
        {
            self.emit_numeric_conversion(
                dst,
                dst,
                else_unwrapped,
                result_unwrapped,
                else_branch.span(),
            )?;
        }
        if is_reference_result && self.is_borrowed_reference(else_branch) {
            self.emit_instruction(
                Instruction::format_a(OpCode::IncRef, 0, dst, 0, 0),
                Some(else_branch.span()),
            );
        }

        let exit_pc = self.function.instructions.len() as i32;
        let exit_offset = exit_pc - jump_exit_pc as i32;
        self.function.instructions[jump_exit_pc as usize] =
            Instruction::format_c(OpCode::Jump, 0, 0, exit_offset);

        Ok(())
    }

    #[must_use]
    pub fn has_semantic_type(&self, span: Span) -> bool {
        if let Some(enclosing_class) = self.enclosing_class.as_deref()
            && let Some(mono_types) = self.monomorphized_node_types
            && mono_types.contains_key(&(enclosing_class.to_string(), span))
        {
            return true;
        }
        self.node_types
            .is_some_and(|types| types.contains_key(&span))
    }

    #[must_use]
    pub fn query_type(&self, span: Span) -> Type {
        if let Some(enclosing_class) = self.enclosing_class.as_deref()
            && let Some(mono_types) = self.monomorphized_node_types
            && let Some(mono_type) = mono_types.get(&(enclosing_class.to_string(), span))
        {
            return mono_type.clone();
        }
        if let Some(node_type) = self.node_types.and_then(|types| types.get(&span)) {
            return node_type.clone();
        }
        Type::Primitive(PrimitiveKind::Int32)
    }

    #[must_use]
    pub fn is_reference_expr(&self, expr: &Expression) -> bool {
        match expr {
            Expression::TupleCreation { .. }
            | Expression::ArrayCreation { .. }
            | Expression::ArrayLiteral { .. }
            | Expression::NewInstance { .. }
            | Expression::Lambda { .. } => true,
            _ => {
                let ty = self.query_type(expr.span());
                ty.is_reference_type()
                    || matches!(ty, Type::GenericParameter { .. } | Type::Unresolved(_))
            }
        }
    }

    #[must_use]
    pub(crate) fn is_borrowed_reference(&self, expr: &Expression) -> bool {
        match expr {
            Expression::Identifier { span } => {
                let name = self.get_lexeme(*span);
                if self.allocator.lookup_local(name).is_some() {
                    return true;
                }
                !self.function_ids.and_then(|ids| ids.get(name)).is_some()
            }
            Expression::MemberAccess {
                object,
                member_span,
                ..
            } => {
                let obj_name = self.get_lexeme(object.span());
                let member_name = self.get_lexeme(*member_span);
                let full_sym = format!("{obj_name}::{member_name}");
                !self
                    .function_ids
                    .and_then(|ids| ids.get(&full_sym))
                    .is_some()
            }
            Expression::ArrayAccess { .. } | Expression::Assignment { .. } => true,
            Expression::Cast { expression, .. } => self.is_borrowed_reference(expression),
            _ => false,
        }
    }

    fn resolve_dst(&mut self, target_reg: Option<u16>) -> Result<u16, EmissionError> {
        match target_reg {
            Some(dst) => Ok(dst),
            None => self.allocator.alloc_temp(),
        }
    }

    fn resolve_field_offset(&self, object_span: Span, member_name: &str) -> u16 {
        let obj_name = self.get_lexeme(object_span);
        if obj_name == "this"
            && let Some(ref cls) = self.enclosing_class
        {
            let simple = Type::simple_name_preserving_generics(cls);
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts.get(cls).or_else(|| layouts.get(simple))
                && let Some(&offset) = layout.field_offsets.get(member_name)
            {
                return offset as u16;
            }
        }

        let obj_type = self.query_type(object_span);
        if let Type::Class {
            symbol_name,
            type_arguments,
        } = obj_type
        {
            let generic_substitutions = self.get_enclosing_generic_substitutions();
            let resolved_arguments: Vec<String> = type_arguments
                .iter()
                .map(|type_argument| {
                    let argument_string = type_argument.to_string();
                    generic_substitutions
                        .get(&argument_string)
                        .cloned()
                        .unwrap_or(argument_string)
                })
                .collect();

            let mangled = if !resolved_arguments.is_empty() && !symbol_name.contains('<') {
                format!("{symbol_name}<{}>", resolved_arguments.join(", "))
            } else {
                symbol_name.clone()
            };
            let simple_base = Type::simple_name_preserving_generics(&symbol_name);
            let simple_mangled = if !resolved_arguments.is_empty() && !simple_base.contains('<') {
                format!("{simple_base}<{}>", resolved_arguments.join(", "))
            } else {
                simple_base.to_string()
            };

            let offset_opt = self
                .class_layouts
                .and_then(|layouts| {
                    layouts
                        .get(&mangled)
                        .or_else(|| layouts.get(&simple_mangled))
                        .or_else(|| layouts.get(&symbol_name))
                        .or_else(|| layouts.get(simple_base))
                })
                .and_then(|layout| layout.field_offsets.get(member_name))
                .copied();
            if let Some(offset) = offset_opt {
                return offset as u16;
            }
        }
        8
    }

    fn resolve_this_field_info(&self, field_name: &str) -> Option<(u16, u8, bool)> {
        let cls = self.enclosing_class.as_ref()?;
        let base_cls = cls.split('<').next().unwrap_or(cls);
        let simple = base_cls.rsplit(['.', ':']).next().unwrap_or(base_cls);
        let layouts = self.class_layouts?;
        let layout = layouts
            .get(cls)
            .or_else(|| layouts.get(base_cls))
            .or_else(|| layouts.get(simple))?;
        let &offset = layout.field_offsets.get(field_name)?;
        let tag = layout.field_types.get(&offset).copied().unwrap_or(8);
        let is_weak = layout.weak_field_offsets.contains(&offset);
        Some((offset as u16, tag, is_weak))
    }

    fn resolve_static_slot(&self, name: &str) -> Option<u32> {
        let layout = self.static_layout?;
        if let Some(ref cls) = self.enclosing_class {
            let base_cls = cls.split('<').next().unwrap_or(cls);
            let simple = base_cls.rsplit(['.', ':']).next().unwrap_or(base_cls);
            if let Some(slot) = layout
                .lookup_slot(&format!("{cls}::{name}"))
                .or_else(|| layout.lookup_slot(&format!("{base_cls}::{name}")))
                .or_else(|| layout.lookup_slot(&format!("{simple}::{name}")))
            {
                return Some(slot);
            }
        }
        if let Some(ref pkg) = self.package_prefix
            && !pkg.is_empty()
            && let Some(slot) = layout.lookup_slot(&format!("{pkg}::{name}"))
        {
            return Some(slot);
        }
        if let Some(aliased) = self.import_aliases.and_then(|aliases| aliases.get(name))
            && let Some(slot) = layout.lookup_slot(aliased)
        {
            return Some(slot);
        }
        layout.lookup_slot(name)
    }

    fn is_weak_field(&self, object_span: Span, member_name: &str) -> bool {
        let obj_name = self.get_lexeme(object_span);
        if obj_name == "this"
            && let Some(ref cls) = self.enclosing_class
        {
            let base_cls = cls.split('<').next().unwrap_or(cls);
            let simple = base_cls.rsplit(['.', ':']).next().unwrap_or(base_cls);
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts
                    .get(cls)
                    .or_else(|| layouts.get(base_cls))
                    .or_else(|| layouts.get(simple))
                && let Some(&offset) = layout.field_offsets.get(member_name)
            {
                return layout.weak_field_offsets.contains(&offset);
            }
        }

        let obj_type = self.query_type(object_span);
        if let Type::Class {
            symbol_name,
            type_arguments,
        } = obj_type
        {
            let generic_substitutions = self.get_enclosing_generic_substitutions();
            let resolved_arguments: Vec<String> = type_arguments
                .iter()
                .map(|argument_type| {
                    let argument_string = argument_type.to_string();
                    generic_substitutions
                        .get(&argument_string)
                        .cloned()
                        .unwrap_or(argument_string)
                })
                .collect();

            let mangled = if !resolved_arguments.is_empty() && !symbol_name.contains('<') {
                format!("{symbol_name}<{}>", resolved_arguments.join(", "))
            } else {
                symbol_name.clone()
            };
            let simple_base = Type::simple_name_preserving_generics(&symbol_name);
            let simple_mangled = if !resolved_arguments.is_empty() && !simple_base.contains('<') {
                format!("{simple_base}<{}>", resolved_arguments.join(", "))
            } else {
                simple_base.to_string()
            };
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts
                    .get(&mangled)
                    .or_else(|| layouts.get(&simple_mangled))
                    .or_else(|| layouts.get(&symbol_name))
                    .or_else(|| layouts.get(simple_base))
                && let Some(&offset) = layout.field_offsets.get(member_name)
            {
                return layout.weak_field_offsets.contains(&offset);
            }
        }
        false
    }

    fn resolve_field_type_tag(&self, object_span: Span, member_name: &str) -> u8 {
        let obj_name = self.get_lexeme(object_span);
        if obj_name == "this"
            && let Some(ref cls) = self.enclosing_class
        {
            let base_cls = cls.split('<').next().unwrap_or(cls);
            let simple = base_cls.rsplit(['.', ':']).next().unwrap_or(base_cls);
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts
                    .get(cls)
                    .or_else(|| layouts.get(base_cls))
                    .or_else(|| layouts.get(simple))
                && let Some(&offset) = layout.field_offsets.get(member_name)
                && let Some(&tag) = layout.field_types.get(&offset)
            {
                return tag;
            }
        }

        let obj_type = self.query_type(object_span);
        if let Type::Class {
            symbol_name,
            type_arguments,
        } = obj_type
        {
            let generic_substitutions = self.get_enclosing_generic_substitutions();
            let resolved_arguments: Vec<String> = type_arguments
                .iter()
                .map(|arg_type| {
                    let argument_string = arg_type.to_string();
                    generic_substitutions
                        .get(&argument_string)
                        .cloned()
                        .unwrap_or(argument_string)
                })
                .collect();

            let mangled = if !resolved_arguments.is_empty() && !symbol_name.contains('<') {
                format!("{symbol_name}<{}>", resolved_arguments.join(", "))
            } else {
                symbol_name.clone()
            };
            let simple_base = Type::simple_name_preserving_generics(&symbol_name);
            let simple_mangled = if !resolved_arguments.is_empty() && !simple_base.contains('<') {
                format!("{simple_base}<{}>", resolved_arguments.join(", "))
            } else {
                simple_base.to_string()
            };

            let tag_opt = self
                .class_layouts
                .and_then(|layouts| {
                    layouts
                        .get(&mangled)
                        .or_else(|| layouts.get(&simple_mangled))
                        .or_else(|| layouts.get(&symbol_name))
                        .or_else(|| layouts.get(simple_base))
                })
                .and_then(|layout| {
                    layout
                        .field_offsets
                        .get(member_name)
                        .and_then(|&offset| layout.field_types.get(&offset).copied())
                });
            if let Some(tag) = tag_opt {
                return tag;
            }
        }
        0
    }

    fn resolve_type_byte_size(&self, type_name: &str) -> usize {
        match type_name {
            "int8" | "uint8" | "i8" | "u8" | "bool" | "char" => 1,
            "int16" | "uint16" | "i16" | "u16" => 2,
            "int32" | "uint32" | "i32" | "u32" | "f32" | "float32" => 4,
            "int64" | "uint64" | "i64" | "u64" | "f64" | "float64" => 8,
            _ => {
                if let Some(layouts) = self.class_layouts
                    && let Some(layout) = layouts.get(type_name)
                {
                    return layout.instance_size_bytes;
                }
                8
            }
        }
    }

    /// Attaches an external array element class symbol recorder for static-linker resolution.
    #[must_use]
    pub fn with_extern_array_elem_symbols(
        mut self,
        extern_array_elem_symbols: &'ctx std::cell::RefCell<HashMap<(String, usize), String>>,
    ) -> Self {
        self.extern_array_elem_symbols = Some(extern_array_elem_symbols);
        self
    }

    /// Supplies per-function attributed block ordinals for exact post-optimization PC tracking.
    pub fn with_block_index_by_span(
        mut self,
        block_index_by_span: &'ctx HashMap<(u16, Span), u32>,
    ) -> Self {
        self.block_index_by_span = Some(block_index_by_span);
        self
    }

    pub(crate) fn resolve_extern_class_symbol(&self, type_name: &str) -> Option<String> {
        let layouts = self.class_layouts?;
        let find_layout = || -> Option<&ClassLayout> {
            if let Some(layout) = layouts.get(type_name) {
                return Some(layout);
            }
            let base_name = type_name.split('<').next().unwrap_or(type_name);
            let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
            let generic_part = type_name
                .split_once('<')
                .map(|(_, args)| format!("<{args}"))
                .unwrap_or_default();
            let simple = format!("{simple_base}{generic_part}");
            if let Some(layout) = layouts.get(&simple) {
                return Some(layout);
            }
            let enclosing_pkg = self.enclosing_class.as_deref().and_then(|cls| {
                let base = cls.split('<').next().unwrap_or(cls);
                base.rsplit_once("::").map(|(pkg, _)| pkg)
            });
            if let Some(pkg) = enclosing_pkg {
                let qualified_simple = format!("{pkg}::{simple}");
                if let Some(layout) = layouts.get(&qualified_simple) {
                    return Some(layout);
                }
            }
            None
        };
        let layout = find_layout()?;
        if layout.is_extern {
            Some(self.mangle_extern_class_symbol(&layout.class_name))
        } else {
            None
        }
    }

    fn resolve_extern_class_symbol_for_type(&self, ty: &Type) -> Option<String> {
        match ty.unwrap_alias() {
            Type::Class {
                symbol_name,
                type_arguments,
            } => {
                if !type_arguments.is_empty() {
                    let specialized_name = if !symbol_name.contains('<') {
                        format!(
                            "{symbol_name}<{}>",
                            type_arguments
                                .iter()
                                .map(|arg| arg.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    } else {
                        symbol_name.clone()
                    };
                    return self.resolve_extern_class_symbol(&specialized_name);
                }
                self.resolve_extern_class_symbol(symbol_name)
            }
            Type::Interface { symbol_name, .. } => self.resolve_extern_class_symbol(symbol_name),
            _ => None,
        }
    }

    pub(crate) fn resolve_vtable_id(&self, type_name: &str) -> u32 {
        if let Some(layouts) = self.class_layouts {
            if let Some(layout) = layouts.get(type_name) {
                return layout.vtable_id;
            }
            let base_name = type_name.split('<').next().unwrap_or(type_name);
            let simple_base = base_name.rsplit(['.', ':']).next().unwrap_or(base_name);
            let generic_part = type_name
                .split_once('<')
                .map(|(_, args)| format!("<{args}"))
                .unwrap_or_default();
            let simple = format!("{simple_base}{generic_part}");
            if let Some(layout) = layouts.get(&simple) {
                return layout.vtable_id;
            }
            let enclosing_pkg = self.enclosing_class.as_deref().and_then(|cls| {
                let base = cls.split('<').next().unwrap_or(cls);
                base.rsplit_once("::").map(|(pkg, _)| pkg)
            });
            if let Some(pkg) = enclosing_pkg {
                let qualified_simple = format!("{pkg}::{simple}");
                if let Some(layout) = layouts.get(&qualified_simple) {
                    return layout.vtable_id;
                }
            }
        }
        0
    }

    fn resolve_vtable_id_for_type(&self, ty: &Type) -> u32 {
        match ty.unwrap_alias() {
            Type::Class {
                symbol_name,
                type_arguments,
            } => {
                if !type_arguments.is_empty() {
                    let mut specialized_name = if !symbol_name.contains('<') {
                        format!(
                            "{symbol_name}<{}>",
                            type_arguments
                                .iter()
                                .map(|arg| arg.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    } else {
                        symbol_name.clone()
                    };
                    let generic_substitutions = self.get_enclosing_generic_substitutions();
                    if !generic_substitutions.is_empty() {
                        specialized_name = substitute_generic_type_string(
                            &specialized_name,
                            &generic_substitutions,
                        );
                    }
                    let specialized_vtable = self.resolve_vtable_id(&specialized_name);
                    if specialized_vtable > 0 {
                        return specialized_vtable;
                    }
                }
                self.resolve_vtable_id(symbol_name)
            }
            Type::Interface { symbol_name, .. } => self.resolve_vtable_id(symbol_name),
            Type::GenericParameter { name, .. } => {
                let substitutions = self.get_enclosing_generic_substitutions();
                if let Some(sub) = substitutions.get(name.as_str()) {
                    let vtable = self.resolve_vtable_id(sub);
                    if vtable > 0 {
                        return vtable;
                    }
                }
                0
            }
            Type::Unresolved(name) => {
                let substitutions = self.get_enclosing_generic_substitutions();
                if let Some(sub) = substitutions.get(name.as_str()) {
                    let vtable = self.resolve_vtable_id(sub);
                    if vtable > 0 {
                        return vtable;
                    }
                }
                self.resolve_vtable_id(name)
            }
            _ => 0,
        }
    }

    pub(crate) fn resolve_type_tag(&self, type_name: &str) -> u8 {
        match type_name {
            "int8" | "i8" => 1,
            "int16" | "i16" => 2,
            "int32" | "i32" | "int" => 3,
            "int64" | "i64" => 4,
            "uint8" | "u8" => 5,
            "uint16" | "u16" => 6,
            "uint32" | "u32" => 7,
            "uint64" | "u64" => 8,
            "float32" | "f32" => 9,
            "float64" | "f64" => 10,
            "bool" => 11,
            "char" => 12,
            "string" | "std.string" | "String" | "solix.core.String" | "solix::core::String" => 13,
            _ => {
                let vtable_id = self.resolve_vtable_id(type_name);
                if vtable_id > 0 {
                    return ((vtable_id as u8) & 0x7F) | 0x80;
                }
                0x80
            }
        }
    }

    fn get_enclosing_generic_substitutions(&self) -> HashMap<String, String> {
        let mut substitutions = HashMap::new();
        if let Some(enclosing_class_name) = self.enclosing_class.as_deref()
            && let Some((_base_name, args_part)) = enclosing_class_name.split_once('<')
            && let Some(args_string) = args_part.strip_suffix('>')
        {
            let concrete_arguments = split_top_level_generic_arguments(args_string);
            if concrete_arguments.len() == 1 {
                substitutions.insert("T".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("K".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("V".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("E".to_string(), concrete_arguments[0].to_string());
            } else if concrete_arguments.len() == 2 {
                substitutions.insert("K".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("V".to_string(), concrete_arguments[1].to_string());
                substitutions.insert("T".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("U".to_string(), concrete_arguments[1].to_string());
                substitutions.insert("E".to_string(), concrete_arguments[1].to_string());
            } else if concrete_arguments.len() >= 3 {
                substitutions.insert("T".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("U".to_string(), concrete_arguments[1].to_string());
                substitutions.insert("V".to_string(), concrete_arguments[2].to_string());
                substitutions.insert("K".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("E".to_string(), concrete_arguments[2].to_string());
            }
        }
        if let Some(method_part) = self.function.symbol.rsplit("::").next()
            && let Some((_method_name, args_part)) = method_part.split_once('<')
            && let Some(args_string) = args_part
                .split('(')
                .next()
                .and_then(|args_text| args_text.strip_suffix('>'))
        {
            let concrete_arguments = split_top_level_generic_arguments(args_string);
            if concrete_arguments.len() == 1 {
                if !substitutions.contains_key("T") {
                    substitutions.insert("T".to_string(), concrete_arguments[0].to_string());
                }
                substitutions.insert("U".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("R".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("TargetType".to_string(), concrete_arguments[0].to_string());
            } else if concrete_arguments.len() >= 2 {
                substitutions.insert("U".to_string(), concrete_arguments[0].to_string());
                substitutions.insert("R".to_string(), concrete_arguments[1].to_string());
            }
        }
        substitutions
    }

    pub(super) fn is_numeric_or_char(ty: &Type) -> bool {
        matches!(
            ty.unwrap_alias(),
            Type::Primitive(
                PrimitiveKind::Int8
                    | PrimitiveKind::Int16
                    | PrimitiveKind::Int32
                    | PrimitiveKind::Int64
                    | PrimitiveKind::UInt8
                    | PrimitiveKind::UInt16
                    | PrimitiveKind::UInt32
                    | PrimitiveKind::UInt64
                    | PrimitiveKind::Float32
                    | PrimitiveKind::Float64
                    | PrimitiveKind::Char
            )
        )
    }

    fn try_emit_folded_numeric_cast(
        &mut self,
        dst: u16,
        literal: &LiteralValue,
        target_type: &Type,
        span: Span,
    ) -> Result<bool, EmissionError> {
        let target_prim = match target_type.unwrap_alias() {
            Type::Primitive(prim) => *prim,
            _ => return Ok(false),
        };
        let emitted = match literal {
            LiteralValue::Int(val) => {
                match target_prim {
                    PrimitiveKind::Int8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int32 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(OpCode::LoadI32, 0, dst, *val as i32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt32 | PrimitiveKind::Char => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u32 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int64 | PrimitiveKind::UInt64 => {
                        let const_idx = self.pool.add_i64(*val)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Float32 => {
                        let const_idx = self.pool.add_f64((*val as f32) as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Float64 => {
                        let const_idx = self.pool.add_f64(*val as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    _ => return Ok(false),
                }
                true
            }
            LiteralValue::UInt(val) => {
                match target_prim {
                    PrimitiveKind::Int8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int32 | PrimitiveKind::UInt32 | PrimitiveKind::Char => {
                        self.emit_instruction(
                            Instruction::format_b_signed(OpCode::LoadI32, 0, dst, *val as i32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int64 | PrimitiveKind::UInt64 => {
                        let const_idx = self.pool.add_i64(*val as i64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Float32 => {
                        let const_idx = self.pool.add_f64((*val as f32) as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Float64 => {
                        let const_idx = self.pool.add_f64(*val as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    _ => return Ok(false),
                }
                true
            }
            LiteralValue::Float(val) => {
                match target_prim {
                    PrimitiveKind::Float32 => {
                        let const_idx = self.pool.add_f64((*val as f32) as f64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Float64 => {
                        let const_idx = self.pool.add_f64(*val)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadF64, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as i16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int32 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(OpCode::LoadI32, 0, dst, *val as i32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt8 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u8 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt16 => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u16 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt32 | PrimitiveKind::Char => {
                        self.emit_instruction(
                            Instruction::format_b_signed(
                                OpCode::LoadI32,
                                0,
                                dst,
                                *val as u32 as i32,
                            ),
                            Some(span),
                        );
                    }
                    PrimitiveKind::Int64 => {
                        let const_idx = self.pool.add_i64(*val as i64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    PrimitiveKind::UInt64 => {
                        let const_idx = self.pool.add_i64(*val as u64 as i64)?;
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadConst, 0, dst, const_idx as u32),
                            Some(span),
                        );
                    }
                    _ => return Ok(false),
                }
                true
            }
            _ => false,
        };
        Ok(emitted)
    }

    pub(super) fn emit_numeric_conversion(
        &mut self,
        dst: u16,
        src: u16,
        src_type: &Type,
        target_type: &Type,
        span: Span,
    ) -> Result<bool, EmissionError> {
        let src_unwrapped = src_type.unwrap_alias();
        let target_unwrapped = target_type.unwrap_alias();
        if !Self::is_numeric_or_char(src_unwrapped) || !Self::is_numeric_or_char(target_unwrapped) {
            return Ok(false);
        }
        if src_unwrapped == target_unwrapped
            || matches!(
                (src_unwrapped, target_unwrapped),
                (
                    Type::Primitive(PrimitiveKind::UInt8),
                    Type::Primitive(
                        PrimitiveKind::UInt16 | PrimitiveKind::UInt32 | PrimitiveKind::Int32
                    )
                ) | (
                    Type::Primitive(PrimitiveKind::UInt16),
                    Type::Primitive(PrimitiveKind::UInt32 | PrimitiveKind::Int32)
                ) | (
                    Type::Primitive(PrimitiveKind::Int8),
                    Type::Primitive(PrimitiveKind::Int16 | PrimitiveKind::Int32)
                ) | (
                    Type::Primitive(PrimitiveKind::Int16),
                    Type::Primitive(PrimitiveKind::Int32)
                ) | (
                    Type::Primitive(PrimitiveKind::Char),
                    Type::Primitive(PrimitiveKind::Int32 | PrimitiveKind::UInt32)
                )
            )
        {
            if dst != src {
                self.emit_instruction(
                    Instruction::format_a(OpCode::Mov, 0, dst, src, 0),
                    Some(span),
                );
            }
            return Ok(true);
        }
        if src_unwrapped.is_floating_point()
            && matches!(target_unwrapped, Type::Primitive(PrimitiveKind::Int64))
        {
            self.emit_instruction(
                Instruction::format_a(OpCode::ConvFToI, 0, dst, src, 0),
                Some(span),
            );
        } else if src_unwrapped.is_signed_integer()
            && !matches!(src_unwrapped, Type::Primitive(PrimitiveKind::Int64))
            && matches!(target_unwrapped, Type::Primitive(PrimitiveKind::Float64))
        {
            self.emit_instruction(
                Instruction::format_a(OpCode::ConvIToF, 0, dst, src, 0),
                Some(span),
            );
        } else {
            let type_tag = self.resolve_type_tag_for_type(target_unwrapped);
            let src_is_unsigned = if src_unwrapped.is_unsigned_integer()
                || matches!(src_unwrapped, Type::Primitive(PrimitiveKind::Char))
            {
                1
            } else {
                0
            };
            self.emit_instruction(
                Instruction::format_a(OpCode::CastCheck, type_tag, dst, src, src_is_unsigned),
                Some(span),
            );
        }
        Ok(true)
    }

    pub(super) fn convert_temp_if_numeric_differs(
        &mut self,
        reg: u16,
        src_type: &Type,
        target_type: &Type,
        span: Span,
    ) -> Result<u16, EmissionError> {
        let src_unwrapped = src_type.unwrap_alias();
        let target_unwrapped = target_type.unwrap_alias();
        if src_unwrapped == target_unwrapped
            || !Self::is_numeric_or_char(src_unwrapped)
            || !Self::is_numeric_or_char(target_unwrapped)
        {
            return Ok(reg);
        }
        let same_vm_rep = matches!(
            (src_unwrapped, target_unwrapped),
            (
                Type::Primitive(PrimitiveKind::Int8 | PrimitiveKind::Int16 | PrimitiveKind::Int32),
                Type::Primitive(PrimitiveKind::Int32)
            ) | (
                Type::Primitive(
                    PrimitiveKind::UInt8 | PrimitiveKind::UInt16 | PrimitiveKind::UInt32
                ),
                Type::Primitive(PrimitiveKind::UInt32)
            ) | (
                Type::Primitive(PrimitiveKind::Float32),
                Type::Primitive(PrimitiveKind::Float64)
            )
        );
        if same_vm_rep {
            return Ok(reg);
        }
        let converted_reg = self.allocator.alloc_temp()?;
        self.emit_numeric_conversion(converted_reg, reg, src_unwrapped, target_unwrapped, span)?;
        self.allocator.free_temp(reg);
        Ok(converted_reg)
    }

    fn resolve_type_tag_for_type(&self, ty: &Type) -> u8 {
        match ty.unwrap_alias() {
            Type::Primitive(pk) => match pk {
                PrimitiveKind::Int8 => 1,
                PrimitiveKind::Int16 => 2,
                PrimitiveKind::Int32 => 3,
                PrimitiveKind::Int64 => 4,
                PrimitiveKind::UInt8 => 5,
                PrimitiveKind::UInt16 => 6,
                PrimitiveKind::UInt32 => 7,
                PrimitiveKind::UInt64 => 8,
                PrimitiveKind::Float32 => 9,
                PrimitiveKind::Float64 => 10,
                PrimitiveKind::Bool => 11,
                PrimitiveKind::Char => 12,
                _ => 3,
            },
            Type::Class {
                symbol_name,
                type_arguments,
            } => {
                if !type_arguments.is_empty() {
                    let mut specialized_name = if !symbol_name.contains('<') {
                        format!(
                            "{symbol_name}<{}>",
                            type_arguments
                                .iter()
                                .map(|arg| arg.to_string())
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    } else {
                        symbol_name.clone()
                    };
                    let generic_substitutions = self.get_enclosing_generic_substitutions();
                    if !generic_substitutions.is_empty() {
                        specialized_name = substitute_generic_type_string(
                            &specialized_name,
                            &generic_substitutions,
                        );
                    }
                    let specialized_tag = self.resolve_type_tag(&specialized_name);
                    if specialized_tag != 0x80 {
                        return specialized_tag;
                    }
                }
                self.resolve_type_tag(symbol_name)
            }
            Type::Interface { symbol_name, .. } => self.resolve_type_tag(symbol_name),
            Type::GenericParameter { name, .. } => {
                let substitutions = self.get_enclosing_generic_substitutions();
                if let Some(sub) = substitutions.get(name.as_str()) {
                    let tag = self.resolve_type_tag(sub);
                    if tag != 0x80 {
                        return tag;
                    }
                }
                if let Some(ref enclosing) = self.enclosing_class
                    && let Some(pos) = enclosing.find('<')
                {
                    let inner = &enclosing[pos + 1..enclosing.len().saturating_sub(1)];
                    return self.resolve_type_tag(inner.trim());
                }
                0x80
            }
            Type::Unresolved(name) => {
                let substitutions = self.get_enclosing_generic_substitutions();
                if let Some(sub) = substitutions.get(name.as_str()) {
                    let tag = self.resolve_type_tag(sub);
                    if tag != 0x80 {
                        return tag;
                    }
                }
                let direct_tag = self.resolve_type_tag(name);
                if direct_tag != 0x80 {
                    return direct_tag;
                }
                if let Some(ref enclosing) = self.enclosing_class
                    && let Some(pos) = enclosing.find('<')
                {
                    let inner = &enclosing[pos + 1..enclosing.len().saturating_sub(1)];
                    return self.resolve_type_tag(inner.trim());
                }
                0x80
            }
            Type::Array { .. } | Type::Tuple(_) => 0x80,
            _ => 0x80,
        }
    }

    fn build_signature_variants(&self, arguments: &[Expression]) -> (String, String, String) {
        let mut full_parts = Vec::with_capacity(arguments.len());
        let mut spaced_parts = Vec::with_capacity(arguments.len());
        let mut compact_parts = Vec::with_capacity(arguments.len());
        for argument in arguments {
            let arg_type = self.query_type(argument.span());
            full_parts.push(arg_type.to_string());
            spaced_parts.push(crate::phases::emitter::pipeline::format_simple_type_name(
                &arg_type, false,
            ));
            compact_parts.push(crate::phases::emitter::pipeline::format_simple_type_name(
                &arg_type, true,
            ));
        }
        (
            full_parts.join(","),
            spaced_parts.join(","),
            compact_parts.join(","),
        )
    }

    pub(crate) fn resolve_typed_function_id(
        &self,
        bases: &[&str],
        member: &str,
        arguments: &[Expression],
        call_span: Span,
        use_resolved_span: bool,
    ) -> Option<u32> {
        let ids = self.function_ids?;
        let arity = arguments.len();
        if !arguments.is_empty() {
            let (full_sigs, spaced_sigs, compact_sigs) = self.build_signature_variants(arguments);
            for base in bases {
                for signature in [&full_sigs, &spaced_sigs, &compact_sigs] {
                    if let Some(&func_id) = ids.get(&format!("{base}::{member}({signature})")) {
                        return Some(func_id);
                    }
                }
            }
        }
        let is_monomorphized_target = bases.iter().any(|base| base.contains('<'));
        let is_monomorphized_enclosing = self
            .enclosing_class
            .as_deref()
            .is_some_and(|class_name| class_name.contains('<'));
        if use_resolved_span
            && !is_monomorphized_target
            && !is_monomorphized_enclosing
            && let Some(&func_id) = self
                .resolved_call_targets
                .and_then(|targets| targets.get(&call_span))
        {
            return Some(func_id);
        }
        for base in bases {
            if let Some(&func_id) = ids.get(&format!("{base}::{member}/{arity}")) {
                return Some(func_id);
            }
        }
        for base in bases {
            if let Some(&func_id) = ids.get(&format!("{base}::{member}")) {
                return Some(func_id);
            }
        }
        None
    }

    fn resolve_method_dispatch(
        &self,
        object_span: Span,
        method_name: &str,
        arg_types: &[Type],
    ) -> (u16, bool) {
        let param_sig = arg_types
            .iter()
            .map(|arg_type| arg_type.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let mangled_name = format!("{method_name}({param_sig})");
        let simple_param_sig = arg_types
            .iter()
            .map(|argument_type| {
                crate::phases::emitter::pipeline::format_simple_type_name(argument_type, false)
            })
            .collect::<Vec<_>>()
            .join(",");
        let compact_param_sig = arg_types
            .iter()
            .map(|argument_type| {
                crate::phases::emitter::pipeline::format_simple_type_name(argument_type, true)
            })
            .collect::<Vec<_>>()
            .join(",");
        let simple_mangled_name = format!("{method_name}({simple_param_sig})");
        let compact_mangled_name = format!("{method_name}({compact_param_sig})");
        let arity_name = format!("{method_name}/{}", arg_types.len());

        let obj_name = self.get_lexeme(object_span);
        if obj_name == "this"
            && let Some(ref cls) = self.enclosing_class
        {
            let simple = Type::simple_name_preserving_generics(cls);
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts.get(cls).or_else(|| layouts.get(simple))
                && let Some(&slot) = layout
                    .method_slots
                    .get(&mangled_name)
                    .or_else(|| layout.method_slots.get(&simple_mangled_name))
                    .or_else(|| layout.method_slots.get(&compact_mangled_name))
                    .or_else(|| layout.method_slots.get(&arity_name))
                    .or_else(|| layout.method_slots.get(method_name))
            {
                return (slot as u16, false);
            }
        }

        let obj_type = self.query_type(object_span);
        let is_interface = matches!(obj_type, Type::Interface { .. });
        if let Type::Class {
            ref symbol_name,
            ref type_arguments,
        }
        | Type::Interface {
            ref symbol_name,
            ref type_arguments,
        } = obj_type
        {
            let formatted_name = if !type_arguments.is_empty() && !symbol_name.contains('<') {
                format!(
                    "{symbol_name}<{}>",
                    type_arguments
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                symbol_name.clone()
            };
            let simple = Type::simple_name_preserving_generics(&formatted_name);
            let raw_simple = Type::simple_name_preserving_generics(symbol_name);
            let enclosing_match = self.enclosing_class.as_ref().filter(|enclosing| {
                let enc_base = enclosing.split('<').next().unwrap_or(enclosing);
                let enc_simple = enc_base.rsplit(['.', ':']).next().unwrap_or(enc_base);
                enc_base == symbol_name || enc_simple == raw_simple
            });
            if let Some(layouts) = self.class_layouts
                && let Some(layout) = layouts
                    .get(&formatted_name)
                    .or_else(|| layouts.get(simple))
                    .or_else(|| layouts.get(symbol_name))
                    .or_else(|| layouts.get(raw_simple))
                    .or_else(|| enclosing_match.and_then(|enc| layouts.get(enc)))
                && let Some(&slot) = layout
                    .method_slots
                    .get(&mangled_name)
                    .or_else(|| layout.method_slots.get(&simple_mangled_name))
                    .or_else(|| layout.method_slots.get(&compact_mangled_name))
                    .or_else(|| layout.method_slots.get(&arity_name))
                    .or_else(|| layout.method_slots.get(method_name))
            {
                if is_interface {
                    let target = ((layout.vtable_id as u16) << 8) | (slot as u16 & 0xFF);
                    return (target, true);
                } else {
                    return (slot as u16, false);
                }
            }
        }
        (0, is_interface)
    }

    fn resolve_receiver_vtable_id(&self, object_span: Span) -> Option<u32> {
        let layouts = self.class_layouts?;
        let obj_name = self.get_lexeme(object_span);
        if obj_name == "this"
            && let Some(ref cls) = self.enclosing_class
        {
            let simple = Type::simple_name_preserving_generics(cls);
            if let Some(layout) = layouts.get(cls).or_else(|| layouts.get(simple)) {
                return Some(layout.vtable_id);
            }
        }

        let queried_type = self.query_type(object_span);
        let obj_type = queried_type.unwrap_alias();
        if let Type::Class {
            symbol_name,
            type_arguments,
        } = obj_type
        {
            let formatted_name = if !type_arguments.is_empty() && !symbol_name.contains('<') {
                format!(
                    "{symbol_name}<{}>",
                    type_arguments
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                symbol_name.clone()
            };
            let simple = Type::simple_name_preserving_generics(&formatted_name);
            let raw_simple = Type::simple_name_preserving_generics(symbol_name);
            return layouts
                .get(&formatted_name)
                .or_else(|| layouts.get(simple))
                .or_else(|| layouts.get(symbol_name.as_str()))
                .or_else(|| layouts.get(raw_simple))
                .map(|layout| layout.vtable_id);
        }
        None
    }

    fn resolve_class_operator_dispatch(
        &self,
        receiver_type: &Type,
        operator_symbol: &str,
        arg_types: &[Type],
        arg_exprs: &[&Expression],
    ) -> Option<(Option<u32>, Option<String>)> {
        let Type::Class {
            symbol_name,
            type_arguments,
        } = receiver_type
        else {
            return None;
        };

        let effective_name = if !type_arguments.is_empty() {
            crate::phases::binder::monomorphizer::GenericBlueprintRegistry::mangle_name(
                symbol_name,
                type_arguments,
            )
        } else {
            symbol_name.clone()
        };
        let base_prefix_end = effective_name.find('<').unwrap_or(effective_name.len());
        let simple_class_name = effective_name[..base_prefix_end]
            .rfind(['.', ':'])
            .map_or(effective_name.as_str(), |sep| &effective_name[sep + 1..]);
        let is_builtin_string_class = matches!(simple_class_name, "string" | "String")
            && (symbol_name == "std.string"
                || symbol_name == "std::string"
                || symbol_name == "string");
        if is_builtin_string_class {
            return None;
        }

        let operator_member = solix_common::op_member_name(operator_symbol);
        let arg_sigs: Vec<Vec<String>> = if arg_types.is_empty() {
            vec![vec![String::new()]]
        } else {
            arg_types
                .iter()
                .map(|arg_ty| {
                    let full_ty = arg_ty.to_string();
                    let ty_prefix_end = full_ty.find('<').unwrap_or(full_ty.len());
                    let simple_ty = full_ty[..ty_prefix_end]
                        .rfind(['.', ':'])
                        .map_or(full_ty.as_str(), |sep| &full_ty[sep + 1..]);
                    let alt_ty = if simple_ty == "string" {
                        "String"
                    } else if simple_ty == "String" {
                        "string"
                    } else {
                        simple_ty
                    };
                    let mut variants = vec![full_ty.clone()];
                    for variant in [simple_ty, alt_ty] {
                        let owned = variant.to_string();
                        if !variants.contains(&owned) {
                            variants.push(owned);
                        }
                    }
                    variants
                })
                .collect()
        };

        let mut class_chain = Vec::new();
        let mut cur_name = Some(effective_name.clone());
        let mut visited_vtables = HashSet::new();
        while let Some(cname) = cur_name {
            let cur_prefix_end = cname.find('<').unwrap_or(cname.len());
            let cur_simple = cname[..cur_prefix_end]
                .rfind(['.', ':'])
                .map_or(cname.as_str(), |sep| &cname[sep + 1..]);
            class_chain.push(cname.replace('.', "::"));
            class_chain.push(cname.replace("::", "."));
            class_chain.push(cname.clone());
            class_chain.push(cur_simple.to_string());

            cur_name = self.class_layouts.and_then(|layouts| {
                let layout = layouts.get(&cname).or_else(|| layouts.get(cur_simple))?;
                if !visited_vtables.insert(layout.vtable_id) {
                    return None;
                }
                let base_vid = layout.base_vtable_id?;
                layouts
                    .values()
                    .find(|parent_layout| parent_layout.vtable_id == base_vid)
                    .map(|parent_layout| parent_layout.class_name.clone())
            });
        }
        if !type_arguments.is_empty() {
            class_chain.push(symbol_name.clone());
        }

        let mut operator_candidates = Vec::new();
        if arg_types.is_empty() {
            for prefix in &class_chain {
                operator_candidates.push(format!("{prefix}::{operator_member}()"));
                operator_candidates.push(format!("{prefix}::{operator_member}"));
            }
        } else if arg_types.len() == 1 {
            for prefix in &class_chain {
                for arg_variant in &arg_sigs[0] {
                    let cand = format!("{prefix}::{operator_member}({arg_variant})");
                    if !operator_candidates.contains(&cand) {
                        operator_candidates.push(cand);
                    }
                }
            }
            for prefix in &class_chain {
                let cand = format!("{prefix}::{operator_member}");
                if !operator_candidates.contains(&cand) {
                    operator_candidates.push(cand);
                }
            }
        } else if arg_types.len() == 2 {
            for prefix in &class_chain {
                for first_var in &arg_sigs[0] {
                    for second_var in &arg_sigs[1] {
                        let cand = format!("{prefix}::{operator_member}({first_var},{second_var})");
                        if !operator_candidates.contains(&cand) {
                            operator_candidates.push(cand);
                        }
                    }
                }
            }
            for prefix in &class_chain {
                let cand = format!("{prefix}::{operator_member}");
                if !operator_candidates.contains(&cand) {
                    operator_candidates.push(cand);
                }
            }
        }

        if let Some(callee_id) = self
            .function_ids
            .and_then(|ids| operator_candidates.iter().find_map(|cand| ids.get(cand)))
            .copied()
        {
            return Some((Some(callee_id), None));
        }

        // Only emit CallExtern if this external class actually declares the operator with matching arity
        let arity_key = format!("{operator_member}/{}", arg_types.len());
        let extern_declares_operator = self.class_layouts.is_some_and(|layouts| {
            class_chain.iter().any(|cname| {
                layouts.get(cname).is_some_and(|layout| {
                    layout.is_extern
                        && (layout.method_slots.contains_key(&arity_key)
                            || layout
                                .method_slots
                                .keys()
                                .any(|key| key.starts_with(&format!("{operator_member}("))))
                })
            })
        });
        if extern_declares_operator {
            let owned_exprs: Vec<Expression> =
                arg_exprs.iter().map(|expr| (*expr).clone()).collect();
            let mangled_op_sym = self.mangle_extern_function_call(
                &format!("{symbol_name}::{operator_member}"),
                &owned_exprs,
                arg_types.len(),
            );
            return Some((None, Some(mangled_op_sym)));
        }

        None
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_class_operator_call(
        &mut self,
        dst: u16,
        receiver_expr: &Expression,
        receiver_reg: u16,
        arg_regs: &[(u16, &Expression)],
        func_id: Option<u32>,
        extern_sym: Option<&str>,
        span: Span,
        release_operands: bool,
    ) -> Result<(), EmissionError> {
        let window_size = 1 + arg_regs.len();
        let arg_base = self.allocator.alloc_window(window_size)?;
        self.emit_instruction(
            Instruction::format_a(OpCode::Mov, 0, arg_base, receiver_reg, 0),
            Some(span),
        );
        for (idx, (arg_reg, _)) in arg_regs.iter().enumerate() {
            self.emit_instruction(
                Instruction::format_a(OpCode::Mov, 0, arg_base + 1 + idx as u16, *arg_reg, 0),
                Some(span),
            );
        }
        if let Some(callee_id) = func_id {
            self.emit_instruction(
                Instruction::format_call(
                    OpCode::CallDirect,
                    dst,
                    callee_id as u16,
                    arg_base,
                    window_size as u8,
                ),
                Some(span),
            );
        } else if let Some(mangled_op_sym) = extern_sym {
            let sym_idx = self.pool.add_string(mangled_op_sym)?;
            self.emit_instruction(
                Instruction::format_call(
                    OpCode::CallExtern,
                    dst,
                    sym_idx,
                    arg_base,
                    window_size as u8,
                ),
                Some(span),
            );
        }
        if release_operands {
            if self.query_type(receiver_expr.span()).is_reference_type()
                && !self.is_borrowed_reference(receiver_expr)
            {
                self.emit_instruction(
                    Instruction::format_a(OpCode::DecRef, 0, receiver_reg, 0, 0),
                    Some(span),
                );
                if !self.try_temp_ref_stack.is_empty() {
                    self.emit_instruction(
                        Instruction::format_b(OpCode::LoadNull, 0, receiver_reg, 0),
                        Some(span),
                    );
                }
            }
            for (arg_reg, arg_expr) in arg_regs {
                if self.query_type(arg_expr.span()).is_reference_type()
                    && !self.is_borrowed_reference(arg_expr)
                {
                    self.emit_instruction(
                        Instruction::format_a(OpCode::DecRef, 0, *arg_reg, 0, 0),
                        Some(span),
                    );
                    if !self.try_temp_ref_stack.is_empty() {
                        self.emit_instruction(
                            Instruction::format_b(OpCode::LoadNull, 0, *arg_reg, 0),
                            Some(span),
                        );
                    }
                }
            }
        }
        self.allocator.free_window(arg_base, window_size);
        Ok(())
    }
}

/// Checks whether evaluating `expr` directly into a target register is safe (no short-circuit/assignment/control-flow side effects).
fn is_direct_eval_safe(expr: &Expression) -> bool {
    match expr {
        Expression::Literal { .. } | Expression::Identifier { .. } => true,
        Expression::Unary {
            operator, operand, ..
        } => {
            !matches!(
                operator,
                TokenKind::OperatorIncrement | TokenKind::OperatorDecrement
            ) && is_direct_eval_safe(operand)
        }
        Expression::Binary {
            operator,
            left,
            right,
            ..
        } => {
            !matches!(
                operator,
                TokenKind::OperatorLogicalAnd | TokenKind::OperatorLogicalOr
            ) && is_direct_eval_safe(left)
                && is_direct_eval_safe(right)
        }
        Expression::MemberAccess { object, .. } => is_direct_eval_safe(object),
        Expression::ArrayAccess { array, index, .. } => {
            is_direct_eval_safe(array) && is_direct_eval_safe(index)
        }
        Expression::MethodCall {
            callee, arguments, ..
        } => is_direct_eval_safe(callee) && arguments.iter().all(is_direct_eval_safe),
        Expression::Cast { expression, .. } => is_direct_eval_safe(expression),
        _ => false,
    }
}

/// Returns `true` if `expr` inherently constructs or denotes a non-null heap reference.
fn is_static_non_null_literal_or_alloc(expr: &Expression) -> bool {
    matches!(
        expr,
        Expression::NewInstance { .. }
            | Expression::ArrayCreation { .. }
            | Expression::ArrayLiteral { .. }
            | Expression::Literal {
                value: LiteralValue::String(_),
                ..
            }
    )
}

/// Recursively substitutes generic type parameters in a type name string
/// (including nested generics like `List<KeyValuePair<K, V>>` and array suffixes `T[]`).
fn substitute_generic_type_string(
    type_name: &str,
    substitutions: &HashMap<String, String>,
) -> String {
    let trimmed = type_name.trim();
    if let Some(substituted) = substitutions.get(trimmed) {
        return substituted.clone();
    }
    if let Some(element_name) = trimmed.strip_suffix("[]") {
        let substituted_element = substitute_generic_type_string(element_name, substitutions);
        return format!("{substituted_element}[]");
    }
    if let Some((base_name, args_part)) = trimmed.split_once('<')
        && let Some(args_string) = args_part.strip_suffix('>')
    {
        let substituted_args: Vec<String> = split_top_level_generic_arguments(args_string)
            .into_iter()
            .map(|argument| substitute_generic_type_string(argument, substitutions))
            .collect();
        return format!("{base_name}<{}>", substituted_args.join(", "));
    }
    trimmed.to_string()
}

/// Splits generic arguments at top-level commas, respecting nested angle brackets.
fn split_top_level_generic_arguments(arguments_string: &str) -> Vec<&str> {
    let mut split_arguments = Vec::new();
    let mut nesting_depth: usize = 0;
    let mut slice_start_index: usize = 0;
    for (char_index, character) in arguments_string.char_indices() {
        match character {
            '<' => nesting_depth += 1,
            '>' => {
                nesting_depth = nesting_depth.saturating_sub(1);
            }
            ',' if nesting_depth == 0 => {
                split_arguments.push(arguments_string[slice_start_index..char_index].trim());
                slice_start_index = char_index + 1;
            }
            _ => {}
        }
    }
    if slice_start_index < arguments_string.len() {
        split_arguments.push(arguments_string[slice_start_index..].trim());
    }
    split_arguments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_substitute_generic_type_string_handles_nested_and_arrays() {
        let mut subs = HashMap::new();
        subs.insert("K".to_string(), "int32".to_string());
        subs.insert("V".to_string(), "string".to_string());
        subs.insert("T".to_string(), "float64".to_string());

        assert_eq!(
            substitute_generic_type_string("List<KeyValuePair<K, V>>", &subs),
            "List<KeyValuePair<int32, string>>"
        );
        assert_eq!(substitute_generic_type_string("T[]", &subs), "float64[]");
        assert_eq!(
            substitute_generic_type_string("T[][]", &subs),
            "float64[][]"
        );
    }
}
