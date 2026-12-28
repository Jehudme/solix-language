//! Compiled function representation, exception tables, and instruction source mapping.

#![forbid(unsafe_code)]

use crate::bytecode::instruction::Instruction;
use crate::span::Span;
use serde::{Deserialize, Serialize};

/// Execution mode for the Cranelift JIT backend.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JitMode {
    /// Interpreter only (`fast.rs`).
    Off = 0,
    /// Start in `fast.rs` and JIT-compile hot or loop-bearing functions (default).
    #[default]
    Tiered = 1,
    /// JIT-compile eligible functions immediately on first invocation.
    Eager = 2,
}

impl JitMode {
    /// Converts a serialized 1-byte `SLXB` JIT mode tag into a [`JitMode`].
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Off),
            1 => Some(Self::Tiered),
            2 => Some(Self::Eager),
            _ => None,
        }
    }

    /// Parses a case-insensitive CLI or manifest JIT mode string (`"off"`, `"tiered"`, `"eager"`).
    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "tiered" => Some(Self::Tiered),
            "eager" => Some(Self::Eager),
            _ => None,
        }
    }
}

/// Execution mode for VM threads and host script entries.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreadMode {
    /// Real OS-backed threads (`std::thread::spawn`).
    #[default]
    Os = 0,
    /// Cooperative/preemptive stackful fibers (`corosensei`) multiplexed on a single OS thread.
    Fiber = 1,
}

impl ThreadMode {
    /// Converts a serialized 1-byte tag into a [`ThreadMode`].
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Os),
            1 => Some(Self::Fiber),
            _ => None,
        }
    }

    /// Parses a case-insensitive CLI or manifest thread mode string (`"os"`, `"fiber"`).
    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "os" => Some(Self::Os),
            "fiber" => Some(Self::Fiber),
            _ => None,
        }
    }

    /// Returns the canonical lowercase name (`"os"` or `"fiber"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Os => "os",
            Self::Fiber => "fiber",
        }
    }
}

/// Zero-cost exception handler table entry defining PC ranges and catch/finally targets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExceptionHandlerEntry {
    /// Start instruction index of the protected `try` block (inclusive).
    pub try_start_pc: u32,
    /// End instruction index of the protected `try` block (exclusive).
    pub try_end_pc: u32,
    /// Catch type symbol name, or `None` if this entry handles all exceptions (catch-all).
    pub catch_type_symbol: Option<String>,
    /// Register allocated to hold the caught exception object in the handler block.
    pub catch_reg: u16,
    /// Instruction PC of the catch handler block.
    pub handler_pc: u32,
    /// Instruction PC of the finally block for stack unwinding, if present.
    pub finally_pc: Option<u32>,
    /// Registers allocated for reference-counted values inside this try block for RAII unwinding.
    pub try_ref_regs: Vec<u16>,
}

/// Source coordinate mapping linking an emitted instruction PC to its original source code span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceMapEntry {
    /// Zero-based instruction offset within the compiled function.
    pub instruction_pc: u32,
    /// Source code token span corresponding to the instruction.
    pub span: Span,
    /// 1-based source line number.
    #[serde(default)]
    pub line: u32,
    /// 1-based source column number.
    #[serde(default)]
    pub column: u32,
}

/// Maps a virtual register within a compiled function to its source variable name and type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalVariableDebugInfo {
    /// Virtual register index (`r0..rN`).
    pub register: u16,
    /// User-declared variable or parameter name.
    pub name: String,
    /// Static type name (e.g. `"int32"`, `"sample_workspace::Point"`).
    pub type_name: String,
    /// Static compiler `Type`.
    pub var_type: crate::types::Type,
    /// Inclusive starting bytecode PC where this variable enters scope.
    pub start_pc: u32,
    /// Exclusive ending bytecode PC where this variable exits scope.
    pub end_pc: u32,
    /// Whether this register is a function/method parameter (`r0` = `this` for instance methods).
    pub is_parameter: bool,
}

/// Tracks the bytecode PC range of an attributed `{ ... }` block inside a compiled function
/// during emission and optimization so Section 8 `AttributeTargetKind::Block` entries record
/// exact post-optimization instruction boundaries.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BlockRangeEntry {
    /// Per-function block ordinal matching `AttributeEntry::member_index`.
    pub block_index: u32,
    /// Inclusive starting bytecode PC of the block.
    pub start_pc: u32,
    /// Exclusive ending bytecode PC of the block.
    pub end_pc: u32,
}

fn default_true() -> bool {
    true
}

/// Self-contained compiled function metadata and bytecode chunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledFunction {
    /// Fully qualified function signature symbol (e.g. `solix::models::User::calculate_total(int64, f64)`).
    pub symbol: String,
    /// Identifier of the source file from which this function was compiled.
    pub source_id: u16,
    /// Number of parameters accepted by this function.
    pub param_count: u16,
    /// Total peak register frame size allocated for this function's call frame.
    pub num_registers: u16,
    /// Base offset into the runtime's contiguous static memory partition.
    pub static_base_offset: u32,
    /// 64-bit aligned virtual machine instructions.
    pub instructions: Vec<Instruction>,
    /// Sorted list of register indices that hold reference-counted heap values (used for ARC stack cleanup).
    pub reference_registers: Vec<u16>,
    /// Table of zero-cost exception handlers.
    pub exception_handlers: Vec<ExceptionHandlerEntry>,
    /// Instruction-to-source debug mapping.
    pub source_map: Vec<SourceMapEntry>,
    /// Local variables and parameters debug information.
    #[serde(default)]
    pub local_variables: Vec<LocalVariableDebugInfo>,
    /// Whether this function or method was declared `public`.
    #[serde(default = "default_true")]
    pub is_public: bool,
    /// Per-function JIT compilation policy (`Off`, `Tiered`, or `Eager`).
    #[serde(default)]
    pub jit_mode: JitMode,
    /// Declared return type of this function/method.
    #[serde(default)]
    pub return_type: crate::types::Type,
    /// Declared parameter types of this function/method (excluding implicit `this`).
    #[serde(default)]
    pub parameter_types: Vec<crate::types::Type>,
    /// Bitmask of compiler/runtime attribute flags (`ATTR_FLAG_*`).
    #[serde(default)]
    pub attr_flags: u32,
    /// In-memory PC ranges for attributed blocks, remapped across optimization passes.
    #[serde(skip)]
    pub block_ranges: Vec<BlockRangeEntry>,
}

impl CompiledFunction {
    /// Creates a new compiled function with the specified metadata.
    #[must_use]
    pub fn new(
        symbol: impl Into<String>,
        source_id: u16,
        param_count: u16,
        num_registers: u16,
    ) -> Self {
        Self {
            symbol: symbol.into(),
            source_id,
            param_count,
            num_registers,
            static_base_offset: 0,
            instructions: Vec::new(),
            reference_registers: Vec::new(),
            exception_handlers: Vec::new(),
            source_map: Vec::new(),
            local_variables: Vec::new(),
            is_public: true,
            jit_mode: JitMode::Tiered,
            return_type: crate::types::Type::default(),
            parameter_types: Vec::new(),
            attr_flags: 0,
            block_ranges: Vec::new(),
        }
    }

    /// Appends an instruction and records its optional source span in the source map.
    pub fn emit(&mut self, instruction: Instruction, span: Option<Span>) -> u32 {
        self.emit_with_location(instruction, span, 0, 0)
    }

    /// Appends an instruction and records its source span, line, and column coordinates.
    pub fn emit_with_location(
        &mut self,
        instruction: Instruction,
        span: Option<Span>,
        line: u32,
        column: u32,
    ) -> u32 {
        let pc = self.instructions.len() as u32;
        self.instructions.push(instruction);
        if let Some(source_span) = span {
            self.source_map.push(SourceMapEntry {
                instruction_pc: pc,
                span: source_span,
                line,
                column,
            });
        }
        pc
    }
}
