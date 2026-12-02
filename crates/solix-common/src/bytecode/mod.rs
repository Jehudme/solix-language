//! Register-based bytecode instruction set, function descriptors, and SLXB binary format.

#![forbid(unsafe_code)]

pub mod binary;
pub mod class;
pub mod function;
pub mod instruction;
pub mod manifest;
pub mod opcodes;

pub use binary::{
    BinaryProgram, ConstantPool, ConstantPoolValue, FLAG_HAS_EXPORT_AST, FLAG_KIND_LIBRARY, MAGIC,
    VERSION_MAJOR, VERSION_MINOR,
};
pub use class::CompiledClass;
pub use function::{
    CompiledFunction, ExceptionHandlerEntry, JitMode, LocalVariableDebugInfo, SourceMapEntry,
};
pub use instruction::Instruction;
pub use manifest::{
    DeclarationModifier, ExportManifest, ExportedClass, ExportedEnum, ExportedField,
    ExportedFunction, ExportedGenericTemplate, ExportedParameter, ExportedStatic, TargetKind,
    extract_api_manifest,
};
pub use opcodes::OpCode;
