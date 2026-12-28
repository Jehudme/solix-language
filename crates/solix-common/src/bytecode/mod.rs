//! Register-based bytecode instruction set, function descriptors, and SLXB binary format.

#![forbid(unsafe_code)]

pub mod attributes;
pub mod binary;
pub mod class;
pub mod function;
pub mod instruction;
pub mod light_ast;
pub mod manifest;
pub mod opcodes;
pub mod symbols;

pub use attributes::{
    ATTR_FLAG_COLD, ATTR_FLAG_DEINITIALIZE, ATTR_FLAG_EXPORT, ATTR_FLAG_FORCE_JIT,
    ATTR_FLAG_INITIALIZE, ATTR_FLAG_INLINE, ATTR_FLAG_KEEP, ATTR_FLAG_NO_INLINE, ATTR_FLAG_NO_JIT,
    AttributeEntry, AttributeMetadataTable, AttributeRecord, AttributeRetention,
    AttributeTargetKind, AttributeValue, LifecycleHook,
};
pub use binary::{
    BinaryProgram, ConstantPool, ConstantPoolValue, FLAG_HAS_ATTRIBUTES, FLAG_HAS_EXPORT_AST,
    FLAG_KIND_LIBRARY, FLAG_THREAD_MODE_FIBER, MAGIC, VERSION_MAJOR, VERSION_MINOR,
};
pub use class::CompiledClass;
pub use function::{
    BlockRangeEntry, CompiledFunction, ExceptionHandlerEntry, JitMode, LocalVariableDebugInfo,
    SourceMapEntry, ThreadMode,
};
pub use instruction::Instruction;
pub use light_ast::{
    PUBLIC_API_AST_MAGIC, PUBLIC_API_AST_VERSION, PublicApiAst, PublicApiItem, PublicBodyAst,
    PublicClassDecl, PublicEnumDecl, PublicEnumVariant, PublicFieldDecl, PublicFunctionDecl,
    PublicGenericParam, PublicGenericTemplateDecl, PublicInterfaceDecl, PublicMethodDecl,
    PublicParam, PublicStaticDecl, PublicTypeAliasDecl, PublicTypeRef,
};
pub use manifest::{
    DeclarationModifier, ExportManifest, ExportedClass, ExportedEnum, ExportedField,
    ExportedFunction, ExportedGenericTemplate, ExportedParameter, ExportedStatic, TargetKind,
    extract_api_manifest,
};
pub use opcodes::OpCode;
pub use symbols::{
    CTOR_SYMBOL, DTOR_SYMBOL, EXTERNAL_HASH_PREFIX_LEN, INIT_SYMBOL, LAMBDA_PREFIX, OP_PREFIX,
    infer_root_package_from_sources, is_ctor_symbol, is_dtor_symbol, is_init_symbol,
    is_module_synthetic_symbol, lambda_member_name, mangle_external_symbol, op_member_name,
    parse_hashed_symbol_prefix, qualify_with_package, sha256_prefix_16, split_signature_parameters,
    strip_hashed_symbol_prefixes,
};
