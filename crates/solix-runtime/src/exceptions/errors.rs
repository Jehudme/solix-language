//! Runtime error types and diagnostic definitions.

#![forbid(unsafe_code)]

use thiserror::Error;

/// Enumeration of all runtime failure modes encountered during VM execution.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum RuntimeError {
    /// Out of memory during dynamic heap allocation.
    #[error("out of memory: failed to allocate {requested} bytes ({available} bytes available)")]
    OutOfMemory { requested: usize, available: usize },

    /// Call stack recursion limit exceeded.
    #[error(
        "call stack overflow: depth reached {current_depth} exceeding max limit of {max_depth}"
    )]
    StackOverflow {
        current_depth: usize,
        max_depth: usize,
    },

    /// Division or modulo by zero.
    #[error("division by zero")]
    DivideByZero,

    /// Array or tuple index out of bounds.
    #[error("index out of bounds: index {index} is invalid for collection of length {length}")]
    IndexOutOfBounds { index: i64, length: usize },

    /// Attempted dereference of a null reference pointer.
    #[error("null reference dereference")]
    NullReferenceAccess,

    /// Invalid dynamic type cast.
    #[error("invalid cast: cannot cast instance of '{from}' to '{to}'")]
    InvalidCast { from: String, to: String },

    /// Function identifier or symbol could not be resolved.
    #[error("function not found: '{symbol_or_id}'")]
    FunctionNotFound { symbol_or_id: String },

    /// Entry point could not be located or resolved.
    #[error("entry point '{symbol}' not found in loaded binaries")]
    EntryPointNotFound { symbol: String },

    /// Unrecognized opcode byte encountered.
    #[error("unrecognized opcode byte 0x{opcode:02X} at PC {pc}")]
    InvalidOpCode { pc: u32, opcode: u8 },

    /// Invalid VTable access or missing vtable entry.
    #[error("invalid vtable access for vtable ID {vtable_id}")]
    InvalidVTableAccess { vtable_id: u32 },

    /// Static variable slot offset out of bounds.
    #[error("invalid static slot offset {offset} (total static partition size {total_static})")]
    InvalidStaticOffset { offset: u32, total_static: u32 },

    /// Global static symbol could not be resolved in loaded binaries.
    #[error("unresolved static symbol '{symbol}' in loaded binaries")]
    UnresolvedStaticSymbol { symbol: String },

    /// Binary parsing or loading failure.
    #[error("binary load error: {reason}")]
    BinaryLoadError { reason: String },

    /// Unhandled user exception thrown in Solix code.
    #[error("unhandled exception: {message}")]
    UserException { message: String },

    /// Host native callback execution failed.
    #[error("native call error in '{name}': {reason}")]
    NativeFunctionError { name: String, reason: String },

    /// Sandboxed execution security policy violation.
    #[error("security violation: {action} is prohibited in sandboxed mode")]
    SecurityViolation { action: String },

    /// Value type mismatch encountered during instruction execution.
    #[error("type mismatch: expected {expected}, found {found}")]
    TypeMismatch { expected: String, found: String },

    /// Assertion failed via `assert` statement.
    #[error("assertion failed: {message}")]
    AssertionFailed { message: String },

    /// Unfreed memory leak detected upon shutdown audit.
    #[error("memory leak detected: {unallocated_count} live allocations remaining:\n{report}")]
    MemoryLeak {
        unallocated_count: usize,
        report: String,
    },

    /// Invalid entry point method signature.
    #[error("invalid entry point signature in '{symbol}': {reason}")]
    InvalidEntryPointSignature {
        symbol: String,
        param_count: u16,
        reason: String,
    },

    /// Duplicate symbol definition across loaded modules.
    #[error(
        "DuplicateSymbolDefinition: cannot define {kind} '{symbol}' in module '{second_module}': already defined in module '{first_module}'"
    )]
    DuplicateSymbolDefinition {
        kind: String,
        symbol: String,
        first_module: String,
        second_module: String,
    },

    /// Native shared library loading or symbol resolution failure.
    #[error("SharedLibraryException: Failed to load library '{path}': {reason}")]
    SharedLibraryError { path: String, reason: String },

    /// Runtime package dependency resolution or version incompatibility failure.
    #[error("DependencyException: {reason}")]
    DependencyError { reason: String },

    /// Native shared library checksum verification failure.
    #[error(
        "NativeLibraryChecksumMismatch: native library checksum verification failed for '{path}': expected {expected}, found {actual}"
    )]
    NativeLibraryChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    /// Invalid operand value encountered during instruction execution.
    #[error("invalid operand for {operation}: {reason}")]
    InvalidOperand {
        operation: &'static str,
        reason: String,
    },

    /// Array store check failure when assigning an incompatible subtype to an object array.
    #[error(
        "ArrayStoreMismatch: cannot store object of class {assigned_class} into array of element class {array_element_class}"
    )]
    ArrayStoreMismatch {
        assigned_class: u32,
        array_element_class: u32,
    },

    /// Cooperative Stage 1 thread interruption escaped the thread entry point.
    #[error("Thread {thread_id} was interrupted: {reason}")]
    ThreadInterrupted { thread_id: u64, reason: String },

    /// Forced Stage 2 thread abort terminated the thread.
    #[error("Thread {thread_id} was forcefully aborted: {reason}")]
    ThreadAborted { thread_id: u64, reason: String },

    /// Invalid thread lifecycle state transition or configuration.
    #[error("Invalid thread state operation: {reason}")]
    ThreadStateError { reason: String },

    /// Operating system failed to spawn a new native thread.
    #[error("Failed to spawn OS thread: {reason}")]
    ThreadSpawnFailed { reason: String },

    /// Thread join deadlock detected (self-join or circular join cycle).
    #[error("Thread join deadlock detected: {reason}")]
    ThreadDeadlock { reason: String },

    /// Mutex was poisoned when a writer thread aborted with `ThreadAbortError`.
    #[error("Mutex lock is poisoned: {reason}")]
    LockPoisoned { reason: String },

    /// Invalid lock state operation (e.g. unlocking unowned lock or upgrading read lock).
    #[error("Invalid lock state operation: {reason}")]
    LockStateError { reason: String },

    /// Execution exceeded the configured instruction / opcode budget.
    #[error("instruction budget exceeded: executed {executed} instructions (limit {budget})")]
    InstructionBudgetExceeded { budget: u64, executed: u64 },

    /// Host-side runtime control operation invoked when `controllable` and metering are disabled.
    #[error(
        "Runtime control operation '{operation}' requires RuntimeOptions::with_controllable(true) or active metering"
    )]
    ControlDisabled { operation: &'static str },
}

/// Canonical numerical error codes emitted on abnormal VM termination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RuntimeErrorCode {
    /// Normal successful execution.
    Success = 0,
    /// Out of memory during dynamic allocation.
    OutOfMemory = 1,
    /// Stack recursion limit exceeded.
    StackOverflow = 2,
    /// Division or modulo by zero.
    DivideByZero = 3,
    /// Array or tuple index out of bounds.
    IndexOutOfBounds = 4,
    /// Null reference access.
    NullReferenceAccess = 5,
    /// Invalid class/type cast.
    InvalidCast = 6,
    /// Function not found.
    FunctionNotFound = 7,
    /// Entry point symbol not found.
    EntryPointNotFound = 8,
    /// Unrecognized opcode byte.
    InvalidOpCode = 10,
    /// Invalid static variable slot offset.
    InvalidStaticOffset = 12,
    /// Binary parsing or loading failure.
    BinaryLoadError = 13,
    /// Unhandled user exception.
    UserException = 14,
    /// Native host function error.
    NativeFunctionError = 15,
    /// Security violation in sandboxed mode.
    SecurityViolation = 16,
    /// Value type mismatch.
    TypeMismatch = 17,
    /// Assertion failed.
    AssertionFailed = 18,
    /// Memory leak upon shutdown.
    MemoryLeak = 19,
    /// Invalid entry point method signature.
    InvalidEntryPointSignature = 20,
    /// Native shared library load or invocation failure.
    SharedLibraryError = 22,
    /// Dependency resolution or SemVer compatibility failure.
    DependencyError = 23,
    /// Duplicate symbol definition across loaded modules.
    DuplicateSymbolDefinition = 24,
    /// Native shared library checksum verification failure.
    NativeLibraryChecksumMismatch = 25,
    /// Invalid operand for operation.
    InvalidOperand = 26,
    /// Array store check failure.
    ArrayStoreMismatch = 27,
    /// Unhandled Stage 1 cooperative thread interruption.
    ThreadInterrupted = 28,
    /// Forced Stage 2 thread abort.
    ThreadAborted = 29,
    /// Invalid thread lifecycle state operation.
    ThreadStateError = 30,
    /// OS thread spawn failure.
    ThreadSpawnFailed = 31,
    /// Thread join deadlock detected.
    ThreadDeadlock = 32,
    /// Mutex lock poisoned by an aborted writer thread.
    LockPoisoned = 33,
    /// Invalid lock state operation.
    LockStateError = 34,
    /// Execution exceeded the configured instruction / opcode budget.
    InstructionBudgetExceeded = 35,
    /// Host-side runtime control operation invoked while disabled.
    ControlDisabled = 36,
}

impl RuntimeErrorCode {
    /// Returns the signed 32-bit integer error code value.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Returns the standardized runtime trap identifier string (e.g. `"R0005"`).
    #[must_use]
    pub const fn code_str(self) -> &'static str {
        match self {
            Self::Success => "R0000",
            Self::OutOfMemory => "R0001",
            Self::StackOverflow => "R0002",
            Self::DivideByZero => "R0003",
            Self::IndexOutOfBounds => "R0004",
            Self::NullReferenceAccess => "R0005",
            Self::InvalidCast => "R0006",
            Self::FunctionNotFound => "R0007",
            Self::EntryPointNotFound => "R0008",
            Self::InvalidOpCode => "R0010",
            Self::InvalidStaticOffset => "R0012",
            Self::BinaryLoadError => "R0013",
            Self::UserException => "R0014",
            Self::NativeFunctionError => "R0015",
            Self::SecurityViolation => "R0016",
            Self::TypeMismatch => "R0017",
            Self::AssertionFailed => "R0018",
            Self::MemoryLeak => "R0019",
            Self::InvalidEntryPointSignature => "R0020",
            Self::SharedLibraryError => "R0022",
            Self::DependencyError => "R0023",
            Self::DuplicateSymbolDefinition => "R0024",
            Self::NativeLibraryChecksumMismatch => "R0025",
            Self::InvalidOperand => "R0026",
            Self::ArrayStoreMismatch => "R0027",
            Self::ThreadInterrupted => "R0028",
            Self::ThreadAborted => "R0029",
            Self::ThreadStateError => "R0030",
            Self::ThreadSpawnFailed => "R0031",
            Self::ThreadDeadlock => "R0032",
            Self::LockPoisoned => "R0033",
            Self::LockStateError => "R0034",
            Self::InstructionBudgetExceeded => "R0035",
            Self::ControlDisabled => "R0036",
        }
    }
}

impl std::fmt::Display for RuntimeErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code_str())
    }
}

impl RuntimeError {
    /// Formats a concise error string.
    #[must_use]
    pub fn message(&self) -> String {
        format!("{self}")
    }

    /// Returns the canonical numerical `RuntimeErrorCode` associated with this runtime failure mode.
    #[must_use]
    pub const fn error_code(&self) -> RuntimeErrorCode {
        match self {
            Self::OutOfMemory { .. } => RuntimeErrorCode::OutOfMemory,
            Self::StackOverflow { .. } => RuntimeErrorCode::StackOverflow,
            Self::DivideByZero => RuntimeErrorCode::DivideByZero,
            Self::IndexOutOfBounds { .. } => RuntimeErrorCode::IndexOutOfBounds,
            Self::NullReferenceAccess => RuntimeErrorCode::NullReferenceAccess,
            Self::InvalidCast { .. } => RuntimeErrorCode::InvalidCast,
            Self::FunctionNotFound { .. } => RuntimeErrorCode::FunctionNotFound,
            Self::EntryPointNotFound { .. } => RuntimeErrorCode::EntryPointNotFound,
            Self::InvalidOpCode { .. } => RuntimeErrorCode::InvalidOpCode,
            Self::InvalidVTableAccess { .. } => RuntimeErrorCode::InvalidCast,
            Self::InvalidStaticOffset { .. } | Self::UnresolvedStaticSymbol { .. } => {
                RuntimeErrorCode::InvalidStaticOffset
            }
            Self::BinaryLoadError { .. } => RuntimeErrorCode::BinaryLoadError,
            Self::UserException { .. } => RuntimeErrorCode::UserException,
            Self::NativeFunctionError { .. } => RuntimeErrorCode::NativeFunctionError,
            Self::SecurityViolation { .. } => RuntimeErrorCode::SecurityViolation,
            Self::TypeMismatch { .. } => RuntimeErrorCode::TypeMismatch,
            Self::AssertionFailed { .. } => RuntimeErrorCode::AssertionFailed,
            Self::MemoryLeak { .. } => RuntimeErrorCode::MemoryLeak,
            Self::InvalidEntryPointSignature { .. } => RuntimeErrorCode::InvalidEntryPointSignature,
            Self::SharedLibraryError { .. } => RuntimeErrorCode::SharedLibraryError,
            Self::DependencyError { .. } => RuntimeErrorCode::DependencyError,
            Self::DuplicateSymbolDefinition { .. } => RuntimeErrorCode::DuplicateSymbolDefinition,
            Self::NativeLibraryChecksumMismatch { .. } => {
                RuntimeErrorCode::NativeLibraryChecksumMismatch
            }
            Self::InvalidOperand { .. } => RuntimeErrorCode::InvalidOperand,
            Self::ArrayStoreMismatch { .. } => RuntimeErrorCode::ArrayStoreMismatch,
            Self::ThreadInterrupted { .. } => RuntimeErrorCode::ThreadInterrupted,
            Self::ThreadAborted { .. } => RuntimeErrorCode::ThreadAborted,
            Self::ThreadStateError { .. } => RuntimeErrorCode::ThreadStateError,
            Self::ThreadSpawnFailed { .. } => RuntimeErrorCode::ThreadSpawnFailed,
            Self::ThreadDeadlock { .. } => RuntimeErrorCode::ThreadDeadlock,
            Self::LockPoisoned { .. } => RuntimeErrorCode::LockPoisoned,
            Self::LockStateError { .. } => RuntimeErrorCode::LockStateError,
            Self::InstructionBudgetExceeded { .. } => RuntimeErrorCode::InstructionBudgetExceeded,
            Self::ControlDisabled { .. } => RuntimeErrorCode::ControlDisabled,
        }
    }
}
