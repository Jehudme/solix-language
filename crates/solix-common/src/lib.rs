//! Solix common types, source coordinate spans, and shared diagnostic error models.

#![forbid(unsafe_code)]

pub mod bytecode;
pub mod cache;
pub mod diagnostics;
pub mod hash;
pub mod logging;
pub mod project;
pub mod solver;
pub mod span;
pub mod tokens;
pub mod types;

pub use bytecode::{
    BinaryProgram, CTOR_SYMBOL, CompiledClass, CompiledFunction, ConstantPool, ConstantPoolValue,
    DTOR_SYMBOL, DeclarationModifier, EXTERNAL_HASH_PREFIX_LEN, ExceptionHandlerEntry,
    ExportManifest, ExportedClass, ExportedField, ExportedFunction, ExportedGenericTemplate,
    ExportedParameter, ExportedStatic, FLAG_HAS_EXPORT_AST, FLAG_KIND_LIBRARY,
    FLAG_THREAD_MODE_FIBER, INIT_SYMBOL, Instruction, JitMode, LAMBDA_PREFIX, OP_PREFIX, OpCode,
    PUBLIC_API_AST_MAGIC, PUBLIC_API_AST_VERSION, PublicApiAst, PublicApiItem, PublicBodyAst,
    PublicClassDecl, PublicEnumDecl, PublicEnumVariant, PublicFieldDecl, PublicFunctionDecl,
    PublicGenericParam, PublicGenericTemplateDecl, PublicInterfaceDecl, PublicMethodDecl,
    PublicParam, PublicStaticDecl, PublicTypeAliasDecl, PublicTypeRef, SourceMapEntry, TargetKind,
    ThreadMode, extract_api_manifest, infer_root_package_from_sources, is_ctor_symbol,
    is_dtor_symbol, is_init_symbol, is_module_synthetic_symbol, lambda_member_name,
    mangle_external_symbol, op_member_name, parse_hashed_symbol_prefix, qualify_with_package,
    sha256_prefix_16, split_signature_parameters, strip_hashed_symbol_prefixes,
};
pub use cache::{
    CachedPackageMeta, FilesystemPackageCache, InMemoryPackageCache, NoopPackageCache,
    PackageCache, resolve_packages_cache_dir,
};
pub use diagnostics::EmissionError;
pub use hash::{Sha256Hasher, format_hex_digest, sha256_bytes, sha256_file, sha256_hex};
pub use logging::{LogFormat, LogLevel, LogOutput};
pub use project::{
    DependencySpec, LoadedSlxarc, LockedPackageEntry, ProfileConfig, ProjectConfiguration,
    ProjectInfo, ProjectManifest, ResolvedDependency, ResolvedProfile, SlxarcArchive,
    SlxarcFileEntry, SlxarcInspection, SolixLockfile, canonicalize_host_path,
    matches_native_target_subdir, native_checksum_key_applies_to_host,
    native_target_subdir_priority, parse_byte_size, resolve_expected_native_checksum,
    strip_windows_verbatim_prefix,
};
pub use solver::{
    ClientModuleSolver, DependencyRequirement, DependencyVisibility, InMemoryModuleSolver,
    ModuleSolver, PackageVersion, SolvedPackage, SolverError, resolve_native_cache_dir,
    resolve_package_store_dir,
};
pub use span::Span;
pub use tokens::{KEYWORDS, Token, TokenKind, lookup_keyword};
pub use types::{PrimitiveKind, Type};
