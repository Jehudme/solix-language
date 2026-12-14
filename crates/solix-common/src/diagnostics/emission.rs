//! Bytecode emission and binary container diagnostics.

#![forbid(unsafe_code)]

use miette::Diagnostic;

fn format_magic_bytes(bytes: &[u8; 4]) -> String {
    let ascii: String = bytes
        .iter()
        .map(|byte| {
            if byte.is_ascii_graphic() {
                char::from(*byte).to_string()
            } else {
                format!("\\x{byte:02x}")
            }
        })
        .collect();
    format!(
        "'{ascii}' (0x{:02X} 0x{:02X} 0x{:02X} 0x{:02X})",
        bytes[0], bytes[1], bytes[2], bytes[3]
    )
}

/// Structured diagnostic errors emitted during bytecode emission and binary container serialization/deserialization.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Diagnostic)]
pub enum EmissionError {
    #[error("Constant pool limit exceeded: {count} exceeds maximum of {max} constants")]
    #[diagnostic(
        code(solix::emitter::constant_pool_overflow),
        help("Reduce the number of distinct constants in the compilation unit.")
    )]
    ConstantPoolOverflow { count: usize, max: usize },

    #[error(
        "Register limit exceeded: register index {register_index} exceeds maximum register ceiling of {max}"
    )]
    #[diagnostic(
        code(solix::emitter::register_overflow),
        help("Refactor complex expressions or deep local variable scopes into smaller functions.")
    )]
    RegisterOverflow { register_index: usize, max: usize },

    #[error(
        "Argument count limit exceeded: function call has {argument_count} arguments (maximum allowed is {max})"
    )]
    #[diagnostic(
        code(solix::emitter::argument_count_overflow),
        help("Reduce the parameter list or pass complex parameters inside an object or struct.")
    )]
    ArgumentCountOverflow { argument_count: usize, max: usize },

    #[error("Jump offset out of bounds: offset {offset} exceeds signed 32-bit branch range")]
    #[diagnostic(
        code(solix::emitter::jump_offset_overflow),
        help("Split very large function bodies into smaller helper routines.")
    )]
    JumpOffsetOverflow { offset: i64 },

    #[error("Invalid binary magic header: expected 'SLXB', found {}", format_magic_bytes(.found))]
    #[diagnostic(
        code(solix::emitter::invalid_magic),
        help("Ensure the input file is a valid Solix compiled binary (*.slxb).")
    )]
    InvalidMagic { found: [u8; 4] },

    #[error(
        "Unsupported binary container version: expected version {expected_major}.{expected_minor}, found {found_major}.{found_minor}"
    )]
    #[diagnostic(
        code(solix::emitter::unsupported_version),
        help("Recompile the source files using the current compiler version.")
    )]
    UnsupportedVersion {
        expected_major: u16,
        expected_minor: u16,
        found_major: u16,
        found_minor: u16,
    },

    #[error(
        "Unexpected end of binary stream while decoding section '{section}': required {required} bytes, available {available}"
    )]
    #[diagnostic(
        code(solix::emitter::unexpected_eof),
        help("The compiled binary file appears truncated or corrupted.")
    )]
    UnexpectedEof {
        section: String,
        required: usize,
        available: usize,
    },

    #[error("Invalid opcode byte {raw_byte:#04x} at instruction offset {instruction_index}")]
    #[diagnostic(
        code(solix::emitter::invalid_opcode),
        help("The binary file contains an invalid or unrecognized virtual machine opcode.")
    )]
    InvalidOpcode {
        raw_byte: u8,
        instruction_index: usize,
    },

    #[error("Corrupt binary container in section '{section}': {details}")]
    #[diagnostic(
        code(solix::emitter::corrupt_binary),
        help("The binary file does not conform to the SLXB format specification.")
    )]
    CorruptBinaryContainer { section: String, details: String },

    #[error("Program entry point '{entry_symbol}' could not be resolved")]
    #[diagnostic(
        code(solix::emitter::missing_entry_point),
        help(
            "Ensure a valid entry point function is declared or configured via 'profiles.<profile>.entrypoint' or '--entry'."
        )
    )]
    MissingEntryPoint { entry_symbol: String },

    #[error("Function ID {function_id} exceeds the 16-bit direct-call limit of {max}")]
    #[diagnostic(
        code(solix::emitter::function_id_overflow),
        help(
            "Reduce the number of functions in the compilation unit or split it into smaller modules."
        )
    )]
    FunctionIdOverflow { function_id: u32, max: usize },

    #[error("Symbol '{symbol}' not found in binary unit symbol table")]
    #[diagnostic(
        code(solix::emitter::symbol_not_found),
        help("Verify that the referenced function or static variable is exported.")
    )]
    SymbolNotFound { symbol: String },

    #[error("Malformed export manifest in binary container: {reason}")]
    #[diagnostic(
        code(solix::emitter::malformed_export_manifest),
        help("Ensure the binary container has a valid serialized export manifest.")
    )]
    MalformedExportManifest { reason: String },

    #[error("Project archive or container error: {reason}")]
    #[diagnostic(
        code(solix::emitter::container_serialization_failed),
        help("Check project structure, manifest.yaml, or archive container integrity.")
    )]
    ContainerSerializationFailed { reason: String },

    #[error(
        "Binary was compiled with newer Solix compiler v{found_major}.{found_minor}.{found_patch}, which exceeds the active toolchain v{current_major}.{current_minor}.{current_patch}"
    )]
    #[diagnostic(
        code(solix::emitter::incompatible_compiler_version),
        help(
            "Upgrade your Solix toolchain to v{found_major}.{found_minor}.{found_patch} or newer."
        )
    )]
    IncompatibleCompilerVersion {
        found_major: u16,
        found_minor: u16,
        found_patch: u16,
        current_major: u16,
        current_minor: u16,
        current_patch: u16,
    },

    #[error("{0}")]
    #[diagnostic(transparent)]
    Manifest(Box<crate::diagnostics::manifest::ManifestError>),
}

impl From<crate::diagnostics::manifest::ManifestError> for EmissionError {
    fn from(error: crate::diagnostics::manifest::ManifestError) -> Self {
        Self::Manifest(Box::new(error))
    }
}

impl EmissionError {
    /// Returns the standardized compiler error code string (e.g. `"E0301"`).
    #[must_use]
    pub const fn error_code(&self) -> &'static str {
        match self {
            Self::ConstantPoolOverflow { .. } => "E0301",
            Self::RegisterOverflow { .. } => "E0302",
            Self::ArgumentCountOverflow { .. } => "E0303",
            Self::JumpOffsetOverflow { .. } => "E0304",
            Self::InvalidMagic { .. } => "E0305",
            Self::UnsupportedVersion { .. } => "E0306",
            Self::UnexpectedEof { .. } => "E0307",
            Self::InvalidOpcode { .. } => "E0308",
            Self::CorruptBinaryContainer { .. } => "E0309",
            Self::MissingEntryPoint { .. } => "E0310",
            Self::FunctionIdOverflow { .. } => "E0311",
            Self::SymbolNotFound { .. } => "E0312",
            Self::MalformedExportManifest { .. } => "E0313",
            Self::ContainerSerializationFailed { .. } => "E0314",
            Self::IncompatibleCompilerVersion { .. } => "E0335",
            Self::Manifest(manifest_error) => manifest_error.error_code(),
        }
    }
}
