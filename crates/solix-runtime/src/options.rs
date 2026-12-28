//! Runtime configuration options and builder API.

#![forbid(unsafe_code)]

use crate::exceptions::RuntimeError;
use crate::native::NativeCFunctionPtr;
use solix_common::bytecode::BinaryProgram;
use solix_common::solver::ModuleSolver;
pub use solix_common::{JitMode, ThreadMode};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Default dynamic heap size: 64 megabytes.
pub const DEFAULT_HEAP_SIZE: usize = 64 * 1024 * 1024;

/// Default maximum call stack depth: 65,536 call frames.
pub const DEFAULT_MAX_CALL_STACK_DEPTH: usize = 65_536;

/// Configuration options governing virtual machine execution.
#[derive(Debug, Clone)]
pub struct RuntimeOptions {
    /// Optional symbol override for the entry point function (e.g. `"main"` or `"my_module::run"`).
    pub entry_point: Option<String>,
    /// Permits `bool` return types on entry points (used by `solix test` for `test_*` functions).
    pub allow_bool_entry_point: bool,
    /// In-memory binary programs loaded directly into the runtime context.
    pub binaries: Vec<BinaryProgram>,
    /// File paths of `.slxb` compiled binaries to load upon context creation.
    pub binary_paths: Vec<PathBuf>,
    /// File paths of native dynamic shared libraries (`.so`, `.dll`, `.dylib`) to load upon context creation.
    pub native_libraries: Vec<PathBuf>,
    /// Optional ownership map linking a native shared library path to the `binaries` index that owns it.
    /// Owned libraries have their checksums verified against their owning binary and their native
    /// symbols scoped to that `binary_id` so multiple package versions can coexist cleanly.
    pub native_library_owners: std::collections::HashMap<PathBuf, usize>,
    /// Dynamic heap memory capacity in bytes.
    pub heap_size: usize,
    /// Whether `heap_size` was explicitly overridden by the caller (e.g. `solix run --heap-size`).
    /// When `false`, `RuntimeContext::resolve_heap_size()` uses the largest `recommended_heap_size`
    /// recorded in the loaded `.slxb` binaries (falling back to `heap_size`).
    pub heap_size_explicit: bool,
    /// Optional total instruction / opcode budget enforced across VM execution (shared across threads/fibers).
    pub instruction_budget: Option<u64>,
    /// Optional execution speed / rate limit (ops per second).
    pub rate_limit: Option<u64>,
    /// Whether `rate_limit` was explicitly overridden by the caller (e.g. `solix run --rate-limit`).
    /// When `false`, `RuntimeContext::resolve_rate_limit()` uses the smallest non-zero
    /// `recommended_rate_limit` recorded in the loaded `.slxb` binaries (falling back to `rate_limit`).
    pub rate_limit_explicit: bool,
    /// Maximum allowable call frame recursion depth before triggering a stack overflow.
    pub max_call_stack_depth: usize,
    /// Command line arguments forwarded into the guest VM program.
    pub args: Vec<String>,
    /// Execution mode: when `true`, bounds-checking and defensive invariant validations are enforced;
    /// when `false` (default), the high-performance raw-pointer inlined engine is used.
    pub safe_mode: bool,
    /// Optional global Cranelift JIT override (`Off`, `Tiered`, or `Eager`).
    /// When `None` (default), each function uses its own compiled `JitMode`.
    pub jit_mode: Option<JitMode>,
    /// When `true`, any non-native Solix function that fails JIT compilation traps immediately
    /// instead of silently falling back to the interpreter (also enabled by `SOLIX_JIT_STRICT=1`).
    pub jit_strict: bool,
    /// Optional explicit override from [`Self::with_jit_strict`] that takes precedence over `SOLIX_JIT_STRICT`.
    pub jit_strict_override: Option<bool>,
    /// When `true` (default), records instruction dispatch counts and peak stack depth telemetry.
    pub track_metrics: bool,
    /// Sandboxing flag disabling non-sandboxed host native operations and filesystem access.
    pub sandboxed: bool,
    /// Flag enabling the Bacon & Rajan (2001) ARC cycle collector (default: true).
    pub cycle_collector: bool,
    /// Candidate buffer size threshold triggering cycle collection (default: 1024).
    pub cycle_threshold: usize,
    /// Optional execution time budget in microseconds before deferring cycle roots.
    pub cycle_budget_us: Option<u64>,
    /// Container packaging kind (e.g. "slxpac", "slxarc", "slxb", "source").
    pub container_kind: Option<String>,
    /// Root directory path holding extracted container resources.
    pub container_resource_root: Option<PathBuf>,
    /// Total count of bundled resources in the active container.
    pub container_resource_count: u32,
    /// Total byte length of bundled resources in the active container.
    pub container_resource_bytes: u64,
    /// Custom host C-ABI native functions registered for execution.
    pub native_functions: HashMap<String, NativeCFunctionPtr>,
    /// Optional pluggable module solver for auto-fetching dependencies on PC B.
    pub solver: Option<Arc<dyn ModuleSolver>>,
    /// Whether to verify cryptographic SHA-256 checksums on dependencies and native libraries (default true; false when --no-verify).
    pub verify_checksums: bool,
    /// Optional thread-safe output sink for capturing guest standard output.
    pub output_sink: Option<OutputSink>,
    /// Wall-clock grace period (ms) between Stage 1 interrupt and Stage 2 forced abort (default: 5000).
    pub thread_stop_timeout_ms: i64,
    /// Safepoint tick budget (back-edges/calls) allowed after Stage 1 interrupt before Stage 2 forced abort (default: 10000).
    pub thread_stop_budget: i64,
    /// Optional maximum concurrent VM threads cap (defaults to 64 in sandboxed mode).
    pub max_threads: Option<usize>,
    /// Execution mode for host entrypoints (`run()` / `spawn_entry()`). Defaults to `ThreadMode::Fiber`.
    pub entry_thread_mode: ThreadMode,
    /// Optional override for guest Solix `new Thread()` execution mode.
    /// When `None`, inherits the `.slxb` binary's preferred `thread_mode` (defaulting to `ThreadMode::Os`).
    pub guest_thread_mode: Option<ThreadMode>,
    /// Enables the host-side `RuntimeController` (`pause`, `resume`, `stop`, `restart`,
    /// and live `rate_limit` / `instruction_budget` updates). Auto-enabled when either
    /// `instruction_budget` or `rate_limit` is set.
    pub controllable: bool,
}

/// Callback type for capturing guest standard output streams.
pub type OutputCallback = Arc<dyn Fn(&str, bool) + Send + Sync>;

/// Thread-safe sink for capturing guest standard output streams (e.g. for DAP events).
#[derive(Clone)]
pub struct OutputSink(pub OutputCallback);

impl std::fmt::Debug for OutputSink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "OutputSink(<closure>)")
    }
}

impl PartialEq for OutputSink {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl PartialEq for RuntimeOptions {
    fn eq(&self, other: &Self) -> bool {
        self.entry_point == other.entry_point
            && self.allow_bool_entry_point == other.allow_bool_entry_point
            && self.binaries == other.binaries
            && self.binary_paths == other.binary_paths
            && self.native_libraries == other.native_libraries
            && self.native_library_owners == other.native_library_owners
            && self.heap_size == other.heap_size
            && self.heap_size_explicit == other.heap_size_explicit
            && self.instruction_budget == other.instruction_budget
            && self.rate_limit == other.rate_limit
            && self.rate_limit_explicit == other.rate_limit_explicit
            && self.max_call_stack_depth == other.max_call_stack_depth
            && self.args == other.args
            && self.safe_mode == other.safe_mode
            && self.jit_mode == other.jit_mode
            && self.track_metrics == other.track_metrics
            && self.sandboxed == other.sandboxed
            && self.native_functions == other.native_functions
            && self.verify_checksums == other.verify_checksums
            && self.thread_stop_timeout_ms == other.thread_stop_timeout_ms
            && self.thread_stop_budget == other.thread_stop_budget
            && self.max_threads == other.max_threads
            && self.entry_thread_mode == other.entry_thread_mode
            && self.guest_thread_mode == other.guest_thread_mode
            && self.controllable == other.controllable
            && match (&self.solver, &other.solver) {
                (Some(solver_a), Some(solver_b)) => Arc::ptr_eq(solver_a, solver_b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl Default for RuntimeOptions {
    fn default() -> Self {
        Self {
            entry_point: None,
            allow_bool_entry_point: false,
            binaries: Vec::new(),
            binary_paths: Vec::new(),
            native_libraries: Vec::new(),
            native_library_owners: std::collections::HashMap::new(),
            heap_size: DEFAULT_HEAP_SIZE,
            heap_size_explicit: false,
            instruction_budget: None,
            rate_limit: None,
            rate_limit_explicit: false,
            max_call_stack_depth: DEFAULT_MAX_CALL_STACK_DEPTH,
            args: Vec::new(),
            safe_mode: false,
            jit_mode: None,
            jit_strict: false,
            jit_strict_override: None,
            track_metrics: false,
            sandboxed: false,
            cycle_collector: true,
            cycle_threshold: 1024,
            cycle_budget_us: None,
            container_kind: None,
            container_resource_root: None,
            container_resource_count: 0,
            container_resource_bytes: 0,
            native_functions: HashMap::new(),
            solver: None,
            verify_checksums: true,
            output_sink: None,
            thread_stop_timeout_ms: 5000,
            thread_stop_budget: 10_000,
            max_threads: None,
            entry_thread_mode: ThreadMode::Fiber,
            guest_thread_mode: None,
            controllable: false,
        }
    }
}

impl RuntimeOptions {
    /// Creates a new default configuration with 64MB heap and 65,536 frame call stack depth.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a custom host C-ABI native function.
    #[must_use]
    pub fn with_native_function(
        mut self,
        name: impl Into<String>,
        func: NativeCFunctionPtr,
    ) -> Self {
        self.native_functions.insert(name.into(), func);
        self
    }

    /// Sets the wall-clock grace period (ms) between Stage 1 interrupt and Stage 2 forced abort.
    #[must_use]
    pub fn with_thread_stop_timeout_ms(mut self, timeout_ms: i64) -> Self {
        self.thread_stop_timeout_ms = timeout_ms;
        self
    }

    /// Sets the safepoint tick budget allowed after Stage 1 interrupt before Stage 2 forced abort.
    #[must_use]
    pub fn with_thread_stop_budget(mut self, budget_ticks: i64) -> Self {
        self.thread_stop_budget = budget_ticks;
        self
    }

    /// Sets the maximum concurrent VM threads limit.
    #[must_use]
    pub fn with_max_threads(mut self, max_threads: usize) -> Self {
        self.max_threads = Some(max_threads);
        self
    }

    /// Sets the host entry execution mode (`ThreadMode::Fiber` default, or `ThreadMode::Os`).
    #[must_use]
    pub fn with_entry_thread_mode(mut self, mode: ThreadMode) -> Self {
        self.entry_thread_mode = mode;
        self
    }

    /// Overrides the guest `new Thread()` execution mode (`None` inherits `.slxb` header preference).
    #[must_use]
    pub fn with_guest_thread_mode(mut self, mode: ThreadMode) -> Self {
        self.guest_thread_mode = Some(mode);
        self
    }

    /// Sets the custom entry point symbol override.
    #[must_use]
    pub fn with_entry_point(mut self, symbol: impl Into<String>) -> Self {
        self.entry_point = Some(symbol.into());
        self
    }

    /// Sets an optional entry point symbol.
    #[must_use]
    pub fn with_optional_entry_point(mut self, symbol: Option<String>) -> Self {
        self.entry_point = symbol;
        self
    }

    /// Permits `bool` return types for test-runner entry points (`solix test`).
    #[must_use]
    pub fn with_allow_bool_entry_point(mut self, allow: bool) -> Self {
        self.allow_bool_entry_point = allow;
        self
    }

    /// Appends a compiled `BinaryProgram` directly to the execution unit list.
    #[must_use]
    pub fn with_binary(mut self, binary: BinaryProgram) -> Self {
        self.binaries.push(binary);
        self
    }

    /// Appends multiple compiled `BinaryProgram` instances.
    #[must_use]
    pub fn with_binaries(mut self, binaries: impl IntoIterator<Item = BinaryProgram>) -> Self {
        self.binaries.extend(binaries);
        self
    }

    /// Deserializes a binary from raw `SLXB` bytes and adds it to the unit list.
    ///
    /// # Errors
    /// Returns `RuntimeError::BinaryLoadError` if deserialization fails.
    pub fn with_binary_bytes(mut self, bytes: &[u8]) -> Result<Self, RuntimeError> {
        let binary =
            BinaryProgram::from_bytes(bytes).map_err(|err| RuntimeError::BinaryLoadError {
                reason: format!("{err}"),
            })?;
        binary
            .check_compiler_compatibility()
            .map_err(|err| RuntimeError::BinaryLoadError {
                reason: format!("{err}"),
            })?;
        self.binaries.push(binary);
        Ok(self)
    }

    /// Appends a binary file path to load during context creation.
    #[must_use]
    pub fn with_binary_path(mut self, path: impl AsRef<Path>) -> Self {
        self.binary_paths.push(path.as_ref().to_path_buf());
        self
    }

    /// Appends a native dynamic shared library path to load during context creation.
    #[must_use]
    pub fn with_native_library(mut self, path: impl AsRef<Path>) -> Self {
        self.native_libraries.push(path.as_ref().to_path_buf());
        self
    }

    /// Appends multiple native dynamic shared library paths to load during context creation.
    #[must_use]
    pub fn with_native_libraries(
        mut self,
        paths: impl IntoIterator<Item = impl AsRef<Path>>,
    ) -> Self {
        self.native_libraries
            .extend(paths.into_iter().map(|path| path.as_ref().to_path_buf()));
        self
    }

    /// Configures whether to enforce cryptographic checksum validation.
    #[must_use]
    pub fn with_verify_checksums(mut self, verify: bool) -> Self {
        self.verify_checksums = verify;
        self
    }

    /// Configures the dynamic heap memory capacity in bytes, overriding any binary hint.
    #[must_use]
    pub fn with_heap_size(mut self, heap_size: usize) -> Self {
        self.heap_size = heap_size;
        self.heap_size_explicit = true;
        self
    }

    /// Configures a total bytecode instruction / opcode budget shared across threads and fibers.
    #[must_use]
    pub fn with_instruction_budget(mut self, budget: u64) -> Self {
        self.instruction_budget = Some(budget);
        self
    }

    /// Configures an execution speed / rate limit (ops per second), overriding any binary hint.
    #[must_use]
    pub fn with_rate_limit(mut self, ops_per_sec: u64) -> Self {
        self.rate_limit = Some(ops_per_sec);
        self.rate_limit_explicit = true;
        self
    }

    /// Configures the maximum allowable call frame stack depth.
    #[must_use]
    pub fn with_max_call_stack_depth(mut self, max_depth: usize) -> Self {
        self.max_call_stack_depth = max_depth;
        self
    }

    /// Configures the command line arguments forwarded into the guest VM.
    #[must_use]
    pub fn with_args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Sets whether safe mode (bounds-checked execution) is enabled.
    #[must_use]
    pub fn with_safe_mode(mut self, safe_mode: bool) -> Self {
        self.safe_mode = safe_mode;
        self
    }

    /// Sets an explicit global Cranelift JIT compilation mode override (`Off`, `Tiered`, or `Eager`).
    #[must_use]
    pub fn with_jit_mode(mut self, jit_mode: JitMode) -> Self {
        self.jit_mode = Some(jit_mode);
        self
    }

    /// Sets or clears the optional global Cranelift JIT override (`None` dispatches per-function).
    #[must_use]
    pub fn with_jit_override(mut self, jit_mode: Option<JitMode>) -> Self {
        self.jit_mode = jit_mode;
        self
    }

    /// Enables or disables strict JIT mode (fail immediately when a non-native function cannot be JIT-compiled).
    #[must_use]
    pub fn with_jit_strict(mut self, jit_strict: bool) -> Self {
        self.jit_strict = jit_strict;
        self.jit_strict_override = Some(jit_strict);
        self
    }

    /// Sets whether per-instruction execution metrics and peak stack depth are recorded.
    #[must_use]
    pub fn with_metrics_tracking(mut self, track_metrics: bool) -> Self {
        self.track_metrics = track_metrics;
        self
    }

    /// Sets whether the runtime executes in sandboxed mode.
    #[must_use]
    pub fn with_sandboxed(mut self, sandboxed: bool) -> Self {
        self.sandboxed = sandboxed;
        self
    }

    /// Configures the pluggable module solver for runtime dependency resolution.
    #[must_use]
    pub fn with_solver(mut self, solver: Arc<dyn ModuleSolver>) -> Self {
        self.solver = Some(solver);
        self
    }

    /// Sets the container packaging kind (e.g. "slxpac", "slxarc", "slxb").
    #[must_use]
    pub fn with_container_kind(mut self, kind: impl Into<String>) -> Self {
        self.container_kind = Some(kind.into());
        self
    }

    /// Sets the root directory path holding extracted container resources.
    #[must_use]
    pub fn with_container_resource_root(mut self, path: impl Into<PathBuf>) -> Self {
        self.container_resource_root = Some(path.into());
        self
    }

    /// Sets the container resource count and total bytes.
    #[must_use]
    pub fn with_container_resources(mut self, count: u32, total_bytes: u64) -> Self {
        self.container_resource_count = count;
        self.container_resource_bytes = total_bytes;
        self
    }

    /// Configures the thread-safe output sink for capturing guest standard output streams.
    #[must_use]
    pub fn with_output_sink(mut self, sink: OutputSink) -> Self {
        self.output_sink = Some(sink);
        self
    }

    /// Configures whether the Bacon & Rajan (2001) ARC cycle collector is enabled.
    #[must_use]
    pub fn with_cycle_collector(mut self, enabled: bool) -> Self {
        self.cycle_collector = enabled;
        self
    }

    /// Configures the candidate buffer size threshold triggering cycle collection.
    #[must_use]
    pub fn with_cycle_threshold(mut self, threshold: usize) -> Self {
        self.cycle_threshold = threshold;
        self
    }

    /// Configures the execution budget in microseconds before deferring remaining cycle roots.
    #[must_use]
    pub fn with_cycle_budget_us(mut self, budget_us: u64) -> Self {
        self.cycle_budget_us = Some(budget_us);
        self
    }

    /// Enables or disables the host-side `RuntimeController` (`pause`, `resume`, `stop`,
    /// `restart`, and live `rate_limit` / `instruction_budget` modification).
    #[must_use]
    pub fn with_controllable(mut self, controllable: bool) -> Self {
        self.controllable = controllable;
        self
    }
}
