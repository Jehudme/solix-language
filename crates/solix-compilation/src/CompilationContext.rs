//! Compilation context and options managing multi-file sources and compilation pipeline artifacts.

#![forbid(unsafe_code)]

use crate::diagnostics::{CompilationDiagnostic, LexingError, ParsingError};
use crate::phases::lexing::tokens::{Span, Token};
use crate::phases::parser::statements::ProgramAst;
use solix_common::bytecode::BinaryProgram;
use solix_common::solver::{DependencyRequirement, ModuleSolver};
use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Target build profile controlling compiler optimizations and pipeline stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BuildProfile {
    /// Fast compilation without AST inlining or bytecode peephole optimizations.
    Debug,
    /// Full compiler optimizations enabled (AST inlining and bytecode optimizer).
    #[default]
    Release,
    /// Fast compilation with test harness entry point and exact assertion traces.
    Test,
}

/// Binary linking mode for compiled executables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkMode {
    /// Deserializes external signatures and links dynamically via `OpCode::CallExtern`.
    #[default]
    Dynamic,
    /// Merges reachable dependency functions into a single standalone binary.
    Static,
}

impl std::str::FromStr for LinkMode {
    type Err = String;

    fn from_str(input_str: &str) -> Result<Self, Self::Err> {
        match input_str.to_ascii_lowercase().as_str() {
            "dynamic" => Ok(Self::Dynamic),
            "static" => Ok(Self::Static),
            other => Err(format!(
                "Invalid link mode '{other}', expected 'dynamic' or 'static'"
            )),
        }
    }
}

impl std::str::FromStr for BuildProfile {
    type Err = String;

    fn from_str(input_str: &str) -> Result<Self, Self::Err> {
        match input_str.to_ascii_lowercase().as_str() {
            "debug" => Ok(Self::Debug),
            "release" => Ok(Self::Release),
            "test" => Ok(Self::Test),
            other => Err(format!(
                "Invalid build profile '{other}', expected 'debug', 'release', or 'test'"
            )),
        }
    }
}

impl std::fmt::Display for BuildProfile {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Debug => write!(formatter, "debug"),
            Self::Release => write!(formatter, "release"),
            Self::Test => write!(formatter, "test"),
        }
    }
}

/// Configuration options provided to the compilation driver.
#[derive(Debug)]
pub struct CompilationOptions {
    /// Target build profile controlling optimization passes.
    pub profile: BuildProfile,
    /// Mapping of source identifiers/paths to their source code contents.
    pub codes: HashMap<String, String>,
    /// Package or library name.
    pub package_name: String,
    /// Package semantic version.
    pub package_version: String,
    /// Human-readable library description.
    pub package_description: String,
    /// Optional customized compilation pipeline. If None, defaults to [`crate::pipeline::CompilationPipeline::standard()`].
    pub pipeline: Option<crate::pipeline::CompilationPipeline>,
    /// Maximum statement threshold for automatic AST inlining (default 8). Set to 0 to disable automatic inlining.
    pub inline_threshold: usize,
    /// Whether to execute post-emission bytecode optimizations (default true).
    pub bytecode_optimization: bool,
    /// Pre-loaded binary programs to link as external dependencies.
    pub dependency_binaries: Vec<BinaryProgram>,
    /// Explicit dependency requirements (e.g. from `--deps raylib@1.0.0`).
    pub dependency_specs: Vec<DependencyRequirement>,
    /// Pluggable module solver for fetching missing/transitive dependencies.
    pub solver: Option<Arc<dyn ModuleSolver>>,
    /// Pluggable package resolver for external `import` statements (Manifest vs On-the-Fly mode).
    pub package_resolver: Option<Arc<dyn crate::PackageResolver>>,
    /// Optional explicit entry point symbol (e.g. from `--entry <symbol>`).
    pub entry_point: Option<String>,
    /// Linking mode for dependencies and executable emission (`dynamic` or `static`).
    pub link_mode: LinkMode,
    /// Whether to enforce cryptographic SHA-256 checksum verification (and hash embedding when dynamic) on dependencies (default true; false when --no-verify).
    pub verify_checksums: bool,
    /// Whether to emit source maps and local variable debug metadata into compiled binaries.
    pub debug_symbols: bool,
    /// Compile-time JIT policy stamped onto emitted functions (`Off`, `Tiered`, or `Eager`).
    pub jit_mode: solix_common::JitMode,
    /// Preferred guest thread execution mode stamped into emitted `.slxb` binaries (`Os` or `Fiber`).
    pub thread_mode: solix_common::ThreadMode,
    /// Optional recommended dynamic heap size hint (in bytes) stamped into emitted `.slxb` binaries.
    pub heap_size: Option<u64>,
    /// Optional recommended bytecode rate limit (ops per second) stamped into emitted `.slxb` binaries.
    pub rate_limit: Option<u64>,
    /// Whether to generate and serialize exported API header AST bytes and per-source disassembly snapshots (default true; false for executables unless overridden).
    pub emit_export_metadata: bool,
    /// Explicit compilation target kind (`Executable` or `Library`). Defaults to `Library` in raw compiler options; CLI/manifest resolution defaults to `Executable`.
    pub target_kind: solix_common::TargetKind,
    /// Whether unreachable local declarations are stripped prior to bytecode emission when an entrypoint exists.
    pub strip_dead_code: bool,
    /// Whether package documentation (`docs/`) is enabled for bundling (default false).
    pub docs: bool,
    /// Declared dynamic shared library dependencies required by this compilation.
    pub dynamic_libraries: Vec<String>,
    /// Whether `dependency_binaries` are treated as implicitly linked CLI packages (default true).
    /// Language servers set this to false so cached manifest dependencies still require explicit `import`.
    pub implicit_link_dependency_binaries: bool,
    /// Verbosity level for compiler logging (`off`, `error`, `warn`, `info`, `debug`, `trace`).
    pub log_level: solix_common::LogLevel,
    /// Optional file path for exporting compiler logs (console logging remains active).
    pub log_output: solix_common::LogOutput,
    /// Format used when exporting compiler logs to a file (`text` or `json`).
    pub log_format: solix_common::LogFormat,
    /// Treat emitted warning diagnostics as fatal build errors.
    pub deny_warnings: bool,
    /// Compilation flags evaluated by `@Conditional` (`__<PROFILE>_PROFILE` is auto-injected).
    pub cfg_flags: std::collections::BTreeSet<String>,
}

impl Default for CompilationOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl CompilationOptions {
    /// Creates a new empty compilation options set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            profile: BuildProfile::Release,
            codes: HashMap::new(),
            package_name: String::new(),
            package_version: "0.1.0".to_string(),
            package_description: String::new(),
            pipeline: None,
            inline_threshold: 8,
            bytecode_optimization: true,
            dependency_binaries: Vec::new(),
            dependency_specs: Vec::new(),
            solver: None,
            package_resolver: None,
            entry_point: None,
            link_mode: LinkMode::Dynamic,
            verify_checksums: true,
            debug_symbols: true,
            jit_mode: solix_common::JitMode::Tiered,
            thread_mode: solix_common::ThreadMode::Os,
            heap_size: None,
            rate_limit: None,
            emit_export_metadata: true,
            target_kind: solix_common::TargetKind::Library,
            strip_dead_code: false,
            docs: false,
            dynamic_libraries: Vec::new(),
            implicit_link_dependency_binaries: true,
            log_level: solix_common::LogLevel::Warn,
            log_output: solix_common::LogOutput::Console,
            log_format: solix_common::LogFormat::Text,
            deny_warnings: false,
            cfg_flags: std::collections::BTreeSet::new(),
        }
    }

    /// Sets the compiler logging verbosity level.
    #[must_use]
    pub fn with_log_level(mut self, log_level: solix_common::LogLevel) -> Self {
        self.log_level = log_level;
        self
    }

    /// Sets the compiler log output destination (`Console` or `File(path)`).
    #[must_use]
    pub fn with_log_output(mut self, log_output: solix_common::LogOutput) -> Self {
        self.log_output = log_output;
        self
    }

    /// Sets the format used when exporting compiler logs to a file (`Text` or `Json`).
    #[must_use]
    pub fn with_log_format(mut self, log_format: solix_common::LogFormat) -> Self {
        self.log_format = log_format;
        self
    }

    /// Sets whether warning diagnostics fail compilation.
    #[must_use]
    pub fn with_deny_warnings(mut self, deny_warnings: bool) -> Self {
        self.deny_warnings = deny_warnings;
        self
    }

    /// Adds a single compilation flag for `@Conditional`.
    #[must_use]
    pub fn with_cfg_flag(mut self, flag: impl Into<String>) -> Self {
        let value = flag.into();
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            self.cfg_flags.insert(trimmed.to_string());
        }
        self
    }

    /// Adds multiple compilation flags for `@Conditional`.
    #[must_use]
    pub fn with_cfg_flags(mut self, flags: impl IntoIterator<Item = String>) -> Self {
        for flag in flags {
            let trimmed = flag.trim();
            if !trimmed.is_empty() {
                self.cfg_flags.insert(trimmed.to_string());
            }
        }
        self
    }

    /// Sets whether preloaded `dependency_binaries` bypass explicit `import` checks.
    #[must_use]
    pub fn with_implicit_link_dependency_binaries(mut self, implicit_link: bool) -> Self {
        self.implicit_link_dependency_binaries = implicit_link;
        self
    }

    /// Sets declared dynamic shared library dependencies.
    #[must_use]
    pub fn with_dynamic_libraries(mut self, libraries: Vec<String>) -> Self {
        self.dynamic_libraries = libraries;
        self
    }

    /// Sets the preferred guest thread mode stamped into emitted `.slxb` binaries.
    #[must_use]
    pub fn with_thread_mode(mut self, thread_mode: solix_common::ThreadMode) -> Self {
        self.thread_mode = thread_mode;
        self
    }

    /// Sets the optional recommended dynamic heap size hint (in bytes) stamped into emitted `.slxb` binaries.
    #[must_use]
    pub fn with_heap_size(mut self, heap_size: Option<u64>) -> Self {
        self.heap_size = heap_size;
        self
    }

    /// Sets the optional recommended bytecode rate limit (ops per second) stamped into emitted `.slxb` binaries.
    #[must_use]
    pub fn with_rate_limit(mut self, rate_limit: Option<u64>) -> Self {
        self.rate_limit = rate_limit;
        self
    }

    /// Sets whether to generate and serialize exported API header AST bytes and per-source snapshots.
    #[must_use]
    pub fn with_emit_export_metadata(mut self, emit: bool) -> Self {
        self.emit_export_metadata = emit;
        self
    }

    /// Sets the explicit compilation target kind (`executable` or `library`).
    #[must_use]
    pub fn with_target_kind(mut self, target_kind: solix_common::TargetKind) -> Self {
        self.target_kind = target_kind;
        self
    }

    /// Sets whether unreachable local declarations are stripped before bytecode emission.
    #[must_use]
    pub fn with_strip_dead_code(mut self, strip_dead_code: bool) -> Self {
        self.strip_dead_code = strip_dead_code;
        self
    }

    /// Sets whether package documentation (`docs/`) is enabled for bundling.
    #[must_use]
    pub fn with_docs(mut self, docs: bool) -> Self {
        self.docs = docs;
        self
    }

    /// Sets the explicit entry point symbol for the output binary.
    #[must_use]
    pub fn with_entry_point(mut self, entry_point: Option<String>) -> Self {
        self.entry_point = entry_point;
        self
    }

    /// Sets whether to enforce cryptographic checksum verification on dependencies.
    #[must_use]
    pub fn with_verify_checksums(mut self, verify: bool) -> Self {
        self.verify_checksums = verify;
        self
    }

    /// Sets whether to retain debug line maps and local variable tables in emitted bytecode.
    #[must_use]
    pub fn with_debug_symbols(mut self, enabled: bool) -> Self {
        self.debug_symbols = enabled;
        self
    }

    /// Sets the compile-time JIT execution policy stamped onto emitted functions.
    #[must_use]
    pub fn with_jit_mode(mut self, jit_mode: solix_common::JitMode) -> Self {
        self.jit_mode = jit_mode;
        self
    }

    /// Sets the binary linking mode (`dynamic` or `static`).
    #[must_use]
    pub fn with_link_mode(mut self, link_mode: LinkMode) -> Self {
        self.link_mode = link_mode;
        self
    }

    /// Sets the build profile, automatically configuring optimization passes.
    #[must_use]
    pub fn with_profile(mut self, profile: BuildProfile) -> Self {
        self.profile = profile;
        match profile {
            BuildProfile::Debug | BuildProfile::Test => {
                self.inline_threshold = 0;
                self.bytecode_optimization = false;
                self.debug_symbols = true;
                self.jit_mode = solix_common::JitMode::Off;
            }
            BuildProfile::Release => {
                self.inline_threshold = 8;
                self.bytecode_optimization = true;
                self.debug_symbols = false;
                self.jit_mode = solix_common::JitMode::Tiered;
            }
        }
        self
    }

    /// Sets whether to run post-emission bytecode peephole optimizations.
    #[must_use]
    pub fn with_bytecode_optimization(mut self, enabled: bool) -> Self {
        self.bytecode_optimization = enabled;
        self
    }

    /// Sets the maximum statement count threshold for automatic AST inlining.
    #[must_use]
    pub fn with_inline_threshold(mut self, threshold: usize) -> Self {
        self.inline_threshold = threshold;
        self
    }

    /// Appends an in-memory source file to the compilation options.
    #[must_use]
    pub fn with_source(mut self, name: impl Into<String>, code: impl Into<String>) -> Self {
        self.codes.insert(name.into(), code.into());
        self
    }

    /// Sets package metadata for this compilation unit.
    #[must_use]
    pub fn with_package_metadata(
        mut self,
        name: impl Into<String>,
        version: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        self.package_name = name.into();
        self.package_version = version.into();
        self.package_description = description.into();
        self
    }

    /// Appends a pre-loaded dependency binary program.
    #[must_use]
    pub fn with_dependency_binary(mut self, program: BinaryProgram) -> Self {
        self.dependency_binaries.push(program);
        self
    }

    /// Appends an explicit dependency requirement specification.
    #[must_use]
    pub fn with_dependency_spec(mut self, spec: DependencyRequirement) -> Self {
        self.dependency_specs.push(spec);
        self
    }

    /// Configures the pluggable module solver for dependency resolution.
    #[must_use]
    pub fn with_solver(mut self, solver: Arc<dyn ModuleSolver>) -> Self {
        self.solver = Some(solver);
        self
    }

    /// Configures the pluggable external package resolver (`ManifestPackageResolver` or `InstalledPackageResolver`).
    #[must_use]
    pub fn with_package_resolver(mut self, resolver: Arc<dyn crate::PackageResolver>) -> Self {
        self.package_resolver = Some(resolver);
        self
    }

    /// Sets a customized compilation pipeline for this compilation context.
    #[must_use]
    pub fn with_pipeline(mut self, pipeline: crate::pipeline::CompilationPipeline) -> Self {
        self.pipeline = Some(pipeline);
        self
    }

    /// Appends a custom compilation phase to the pipeline.
    #[must_use]
    pub fn with_phase<PhaseType: crate::phases::phase::CompilationPhase + 'static>(
        mut self,
        phase: PhaseType,
    ) -> Self {
        let mut pipeline = self.pipeline.unwrap_or_default();
        pipeline = pipeline.add_phase(phase);
        self.pipeline = Some(pipeline);
        self
    }
}

/// Pre-compilation entry in the flat visible-package dictionary for the active unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisiblePackageEntry {
    /// Bare package name (`"solix"`, `"raylib"`).
    pub package_name: String,
    /// Resolved semantic package version.
    pub version: solix_common::solver::PackageVersion,
    /// Optional resolved build profile.
    pub profile: Option<String>,
    /// Full 64-hex-char SHA-256 digest computed once from container raw bytes.
    pub sha256: String,
    /// Truncated 16-hex-char SHA-256 identity prefix used in `<pkg>#<hash16>::...`.
    pub hash16: String,
    /// `true` when declared directly by this compilation unit.
    pub is_direct: bool,
    /// `true` when exposed along an unbroken `public` chain (safe for `kind: library` public APIs).
    pub is_public_reexport: bool,
}

/// Global compilation state tracking registered source files and pipeline artifacts.
#[derive(Debug)]
pub struct CompilationContext {
    /// User-supplied compilation options.
    pub options: CompilationOptions,
    /// List of registered source file names/paths indexed by `source_id`.
    pub source_names: Vec<String>,
    /// List of source file contents indexed by `source_id`.
    pub sources: Vec<String>,
    /// Accumulated token streams produced by the lexer, indexed by `source_id`.
    pub tokens: Vec<Vec<Token>>,
    /// Abstract Syntax Trees produced by the parser, indexed by `source_id`.
    pub ast: Vec<Option<ProgramAst>>,
    /// Forward dependency graph: `dependencies[source_id]` contains `source_id`s that `source_id` imports.
    pub dependencies: Vec<Vec<u16>>,
    /// Reverse dependency graph: `dependents[source_id]` contains `source_id`s that import `source_id`.
    pub dependents: Vec<Vec<u16>>,
    /// Semantic analysis artifacts (symbol table, layouts, expression types), populated by the binder.
    pub binding_artifacts: Option<crate::phases::binder::BindingArtifacts>,
    /// Bytecode emission artifacts (per-source compiled functions and SLXB binary program).
    pub emission_artifacts: Option<crate::phases::emitter::pipeline::EmissionArtifacts>,
    /// Telemetry and stage throughput measurements recorded across pipeline execution.
    pub telemetry: Option<crate::telemetry::CompilerTelemetry>,
    /// Generic type-map blackboard for arbitrary phase and plugin state.
    pub extensions: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
    /// Direct dependency requirements recorded for this compilation unit's `export_manifest.dependencies`.
    pub dependencies_map: HashMap<String, DependencyRequirement>,
    /// Pre-compile visible-package dictionary mapping bare package names to their unique active identity.
    pub visible_packages: HashMap<String, VisiblePackageEntry>,
    /// Maps external API `source_id` -> originating normalized package name.
    pub external_source_packages: HashMap<u16, String>,
    /// Set of package names whose API sources have already been synthesized and loaded into context.
    pub loaded_api_packages: HashSet<String>,
    /// Set of package names provided directly via CLI dependency binaries (`-l` or positional CLI binaries).
    pub cli_linked_packages: HashSet<String>,
    /// Set of source IDs originating from external dependency packages.
    pub external_source_ids: HashSet<u16>,
    /// Accumulated binding diagnostics annotated with their originating `source_id`.
    pub binding_errors: Vec<(u16, crate::diagnostics::BindingError)>,
    /// Accumulated non-fatal compiler warnings (`W01xx`–`W04xx`).
    pub warnings: Vec<crate::diagnostics::LocatedWarning>,
    /// Pluggable module solver reference for resolving external modules.
    pub solver: Option<Arc<dyn ModuleSolver>>,
    /// Pluggable external package resolver reference.
    pub package_resolver: Option<Arc<dyn crate::PackageResolver>>,
}

impl CompilationContext {
    /// Initializes a new compilation context from the provided options.
    #[must_use]
    pub fn new(options: CompilationOptions) -> Self {
        let capacity = options.codes.len();
        let mut source_names = Vec::with_capacity(capacity);
        let mut sources = Vec::with_capacity(capacity);
        let mut tokens = Vec::with_capacity(capacity);
        let mut ast = Vec::with_capacity(capacity);
        let mut dependencies = Vec::with_capacity(capacity);
        let mut dependents = Vec::with_capacity(capacity);

        // Sort keys for deterministic source_id indexing
        let mut sorted_keys: Vec<_> = options.codes.keys().cloned().collect();
        sorted_keys.sort();

        for key in sorted_keys {
            if let Some(code) = options.codes.get(&key) {
                source_names.push(key);
                sources.push(code.clone());
                tokens.push(Vec::new());
                ast.push(None);
                dependencies.push(Vec::new());
                dependents.push(Vec::new());
            }
        }

        let solver = options.solver.clone();
        let package_resolver = options.package_resolver.clone();

        let mut cli_linked_packages = HashSet::new();
        if options.implicit_link_dependency_binaries {
            for binary in &options.dependency_binaries {
                let package_name = if !binary.package_name.is_empty() {
                    &binary.package_name
                } else {
                    &binary.export_manifest.package_name
                };
                if !package_name.is_empty() {
                    cli_linked_packages.insert(package_name.clone());
                }
            }
        }

        Self {
            options,
            source_names,
            sources,
            tokens,
            ast,
            dependencies,
            dependents,
            binding_artifacts: None,
            emission_artifacts: None,
            telemetry: None,
            extensions: HashMap::new(),
            dependencies_map: HashMap::new(),
            visible_packages: HashMap::new(),
            external_source_packages: HashMap::new(),
            loaded_api_packages: HashSet::new(),
            cli_linked_packages,
            external_source_ids: HashSet::new(),
            binding_errors: Vec::new(),
            warnings: Vec::new(),
            solver,
            package_resolver,
        }
    }

    /// Records a non-fatal compiler warning and logs it via `tracing::warn!` when enabled.
    pub fn push_warning(
        &mut self,
        source_id: u16,
        warning: crate::diagnostics::CompilationWarning,
    ) {
        if self.options.log_level.allows(solix_common::LogLevel::Warn) {
            tracing::warn!(
                code = warning.error_code(),
                alias = warning.alias(),
                source_id = source_id,
                "{warning}"
            );
        }
        self.warnings
            .push(crate::diagnostics::LocatedWarning::new(source_id, warning));
    }

    /// Returns whether a given `source_id` originated from an external dependency.
    #[must_use]
    pub fn is_external_source(&self, source_id: u16) -> bool {
        self.external_source_ids.contains(&source_id)
    }

    /// Marks a given `source_id` as originating from an external dependency.
    pub fn mark_external_source(&mut self, source_id: u16) {
        self.external_source_ids.insert(source_id);
    }

    /// Registers an additional source file dynamically, returning its assigned `source_id`.
    ///
    /// # Errors
    /// Returns [`CompilationDiagnostic`] (`E0018`) if more than 65,536 sources would be registered.
    pub fn add_source(
        &mut self,
        name: impl Into<String>,
        code: impl Into<String>,
    ) -> Result<u16, CompilationDiagnostic> {
        let source_id = u16::try_from(self.sources.len()).map_err(|_| {
            CompilationDiagnostic::from(crate::LexingError::source_limit_exceeded())
        })?;
        self.source_names.push(name.into());
        self.sources.push(code.into());
        self.tokens.push(Vec::new());
        self.ast.push(None);
        self.dependencies.push(Vec::new());
        self.dependents.push(Vec::new());
        Ok(source_id)
    }

    /// Resolves the exact string slice from the source code corresponding to a token span.
    #[must_use]
    pub fn get_lexeme(&self, span: Span) -> &str {
        let Some(source) = self.sources.get(span.id as usize) else {
            return "";
        };
        let start = span.start as usize;
        let end = span.end as usize;
        source.get(start..end).unwrap_or("")
    }

    /// Returns the source file name/path associated with a given `source_id`.
    #[must_use]
    pub fn get_source_name(&self, source_id: u16) -> Option<&str> {
        self.source_names
            .get(source_id as usize)
            .map(|name| name.as_str())
    }

    /// Resolves the numeric `source_id` associated with a registered source name or path.
    #[must_use]
    pub fn get_source_id(&self, name: &str) -> Option<u16> {
        self.source_names
            .iter()
            .position(|name_str| name_str == name)
            .and_then(|index| u16::try_from(index).ok())
    }

    /// Returns the raw source code text associated with a given `source_id`.
    #[must_use]
    pub fn get_source_code(&self, source_id: u16) -> Option<&str> {
        self.sources
            .get(source_id as usize)
            .map(|code| code.as_str())
    }

    /// Updates the source text of an existing source file and invalidates its cached artifacts.
    pub fn update_source(&mut self, source_id: u16, new_code: impl Into<String>) {
        let index = source_id as usize;
        if index < self.sources.len() {
            self.sources[index] = new_code.into();
            self.tokens[index].clear();
            self.ast[index] = None;
            self.binding_artifacts = None;
            self.emission_artifacts = None;
            self.warnings.retain(|item| item.source_id != source_id);
            self.binding_errors.retain(|(id, _)| *id != source_id);
            self.clear_dependencies_for(source_id);
        }
    }

    /// Inserts a typed extension into the context blackboard.
    pub fn insert_extension<ExtensionType: Send + Sync + 'static>(&mut self, value: ExtensionType) {
        self.extensions
            .insert(TypeId::of::<ExtensionType>(), Box::new(value));
    }

    /// Retrieves an immutable reference to a typed extension from the blackboard.
    #[must_use]
    pub fn get_extension<ExtensionType: 'static>(&self) -> Option<&ExtensionType> {
        self.extensions
            .get(&TypeId::of::<ExtensionType>())
            .and_then(|boxed| boxed.downcast_ref::<ExtensionType>())
    }

    /// Retrieves a mutable reference to a typed extension from the blackboard.
    pub fn get_extension_mut<ExtensionType: 'static>(&mut self) -> Option<&mut ExtensionType> {
        self.extensions
            .get_mut(&TypeId::of::<ExtensionType>())
            .and_then(|boxed| boxed.downcast_mut::<ExtensionType>())
    }

    /// Removes and returns a typed extension from the blackboard.
    pub fn remove_extension<ExtensionType: 'static>(&mut self) -> Option<ExtensionType> {
        self.extensions
            .remove(&TypeId::of::<ExtensionType>())
            .and_then(|boxed| {
                boxed
                    .downcast::<ExtensionType>()
                    .ok()
                    .map(|unboxed| *unboxed)
            })
    }

    /// Executes the compilation pipeline (either configured in options or the default standard pipeline).
    ///
    /// # Errors
    /// Returns accumulated [`CompilationDiagnostic`]s if any phase fails and halts.
    pub fn execute(&mut self) -> Result<(), Vec<CompilationDiagnostic>> {
        let mut pipeline = self.options.pipeline.take().unwrap_or_default();
        let result = pipeline.execute(self);
        self.options.pipeline = Some(pipeline);
        result
    }

    /// Executes a specific compilation pipeline against this context.
    ///
    /// # Errors
    /// Returns accumulated [`CompilationDiagnostic`]s if any phase fails and halts.
    pub fn execute_pipeline(
        &mut self,
        pipeline: &mut crate::pipeline::CompilationPipeline,
    ) -> Result<(), Vec<CompilationDiagnostic>> {
        pipeline.execute(self)
    }

    /// Executes full bytecode emission across all sources, returning the emitted artifacts.
    ///
    /// # Errors
    /// Returns `EmissionError` if bytecode emission fails.
    pub fn emit_context(
        &mut self,
    ) -> Result<
        &crate::phases::emitter::pipeline::EmissionArtifacts,
        solix_common::diagnostics::EmissionError,
    > {
        if self.emission_artifacts.is_none() {
            let artifacts = crate::phases::emitter::pipeline::emit_context(self)?;
            self.emission_artifacts = Some(artifacts);
        }
        self.emission_artifacts.as_ref().ok_or_else(|| {
            solix_common::diagnostics::EmissionError::CorruptBinaryContainer {
                section: "emission_artifacts".to_string(),
                details: "Bytecode emission completed without populating artifacts".to_string(),
            }
        })
    }

    /// Returns the compiled functions for a specific source file index.
    ///
    /// # Errors
    /// Returns `EmissionError` if bytecode emission fails.
    pub fn emit_source(
        &mut self,
        source_id: u16,
    ) -> Result<&[solix_common::bytecode::CompiledFunction], solix_common::diagnostics::EmissionError>
    {
        let artifacts = self.emit_context()?;
        let index = source_id as usize;
        if index < artifacts.functions_by_source.len() {
            Ok(&artifacts.functions_by_source[index])
        } else {
            Ok(&[])
        }
    }

    /// Incrementally tokenizes a single source file in the context.
    ///
    /// # Errors
    /// Returns lexing errors if unrecognized tokens were encountered in the specified source file.
    pub fn lex_source(&mut self, source_id: u16) -> Result<(), Vec<LexingError>> {
        let index = source_id as usize;
        let Some(source_text) = self.sources.get(index) else {
            return Err(Vec::new());
        };
        match crate::phases::lexing::lex_source(source_id, source_text) {
            Ok(tokens) => {
                self.tokens[index] = tokens;
                Ok(())
            }
            Err(errors) => {
                self.tokens[index].clear();
                Err(errors)
            }
        }
    }

    /// Incrementally parses a single source file in the context.
    ///
    /// # Errors
    /// Returns parsing errors if syntax violations were encountered in the specified source file.
    pub fn parse_source(&mut self, source_id: u16) -> Result<(), Vec<ParsingError>> {
        let index = source_id as usize;
        let (Some(source_text), Some(tokens)) = (self.sources.get(index), self.tokens.get(index))
        else {
            return Err(Vec::new());
        };
        match crate::phases::parser::parse_source(source_id, tokens, source_text) {
            Ok(program_ast) => {
                self.ast[index] = Some(program_ast);
                Ok(())
            }
            Err(errors) => {
                self.ast[index] = None;
                Err(errors)
            }
        }
    }

    /// Retrieves a reference to the parsed AST for a given `source_id`, if available.
    #[must_use]
    pub fn get_ast(&self, source_id: u16) -> Option<&ProgramAst> {
        self.ast
            .get(source_id as usize)
            .and_then(|opt| opt.as_ref())
    }

    /// Returns an iterator yielding references to all successfully parsed [`ProgramAst`]s in the context.
    pub fn valid_asts(&self) -> impl Iterator<Item = &ProgramAst> {
        self.ast.iter().filter_map(|opt| opt.as_ref())
    }

    /// Registers a dependency edge indicating that `from_source` imports/depends on `to_source`.
    pub fn register_dependency(&mut self, from_source: u16, to_source: u16) {
        let from_idx = from_source as usize;
        let to_idx = to_source as usize;
        if from_idx < self.dependencies.len() && to_idx < self.dependents.len() {
            if !self.dependencies[from_idx].contains(&to_source) {
                self.dependencies[from_idx].push(to_source);
            }
            if !self.dependents[to_idx].contains(&from_source) {
                self.dependents[to_idx].push(from_source);
            }
        }
    }

    /// Clears outbound dependency edges originating from `from_source`.
    pub fn clear_dependencies_for(&mut self, from_source: u16) {
        let from_idx = from_source as usize;
        if from_idx < self.dependencies.len() {
            let previous_deps = std::mem::take(&mut self.dependencies[from_idx]);
            for target_id in previous_deps {
                let target_idx = target_id as usize;
                if target_idx < self.dependents.len() {
                    self.dependents[target_idx].retain(|&id| id != from_source);
                }
            }
        }
    }

    /// Returns the immediate dependent source IDs that import `source_id`.
    #[must_use]
    pub fn get_dependents(&self, source_id: u16) -> &[u16] {
        self.dependents
            .get(source_id as usize)
            .map(|deps| deps.as_slice())
            .unwrap_or(&[])
    }

    /// Computes the transitive topological closure of all sources that directly or indirectly
    /// depend on `source_id` (the set of sources that must be rebound when `source_id` changes).
    #[must_use]
    pub fn get_transitive_dependents(&self, source_id: u16) -> Vec<u16> {
        let mut visited = HashSet::new();
        let mut queue = vec![source_id];

        while let Some(current) = queue.pop() {
            for &dependent in self.get_dependents(current) {
                if visited.insert(dependent) {
                    queue.push(dependent);
                }
            }
        }

        let mut result: Vec<u16> = visited.into_iter().collect();
        result.sort_unstable();
        result
    }
}

/// Unified error enum representing failure at any stage of the compilation pipeline.
#[derive(Debug, thiserror::Error)]
pub enum CompilationError {
    #[error("Lexical analysis error")]
    LexingError,
    #[error("Syntax parsing error")]
    ParsingError,
    #[error("Semantic binding error")]
    BindingError,
    #[error("Bytecode emission error")]
    EmitterError,
}
