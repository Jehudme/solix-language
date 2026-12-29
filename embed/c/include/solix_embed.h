/**
 * @file solix_embed.h
 * @brief Official C11 / C++17 embedding API for the Solix compiler and virtual machine (`libsolix`).
 */

#ifndef SOLIX_EMBED_H
#define SOLIX_EMBED_H

#include "solix_ffi.h"

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define SOLIX_EMBED_ABI_VERSION UINT32_C(1)

#ifdef __cplusplus
extern "C" {
#endif

/** @brief Status codes returned by `solix_*` embedding APIs. */
typedef enum SolixEmbedStatus {
    SOLIX_EMBED_OK = 0,
    SOLIX_EMBED_ERR_INVALID_ARG = 1,
    SOLIX_EMBED_ERR_COMPILE = 2,
    SOLIX_EMBED_ERR_RUNTIME = 3,
    SOLIX_EMBED_ERR_PANIC = 4
} SolixEmbedStatus;

/** @brief Opaque handle to a Solix compiler instance. */
typedef struct SolixCompiler SolixCompiler;

/** @brief Opaque handle to an embedded Solix virtual machine instance. */
typedef struct SolixVm SolixVm;

/** @brief Configuration options for creating an embedded `SolixVm`.
 *
 * New fields are appended strictly at the end and gated on `struct_size` so
 * `SOLIX_EMBED_ABI_VERSION` remains 1 and older callers stay binary-compatible.
 */
typedef struct SolixVmOptions {
    uint32_t abi_version;
    uint32_t struct_size;
    uint64_t heap_size;          /* 0 = binary hint or runtime default */
    uint32_t jit_mode;           /* 0 = off, 1 = tiered, 2 = eager */
    uint32_t cycle_collector;    /* 0 = off, 1 = on */
    const char* entry_point;     /* optional NULL */
    uint32_t thread_mode;        /* 0 = binary default, 1 = os, 2 = fiber */
    uint32_t entry_thread_mode;  /* 0 = default (fiber), 1 = os, 2 = fiber */
    uint64_t instruction_budget; /* 0 = unlimited */
    uint64_t rate_limit;         /* ops/sec; 0 = binary hint or unlimited */
    uint32_t controllable;             /* 0 = off, 1 = enable RuntimeController */
    uint32_t disable_verify_checksums; /* 0 = verify checksums (default), 1 = skip verification */
} SolixVmOptions;

static inline SolixVmOptions solix_vm_options_default(void) {
    SolixVmOptions opts;
    opts.abi_version = SOLIX_EMBED_ABI_VERSION;
    opts.struct_size = (uint32_t)sizeof(SolixVmOptions);
    opts.heap_size = 0;
    opts.jit_mode = 0;
    opts.cycle_collector = 1;
    opts.entry_point = NULL;
    opts.thread_mode = 0;
    opts.entry_thread_mode = 0;
    opts.instruction_budget = 0;
    opts.rate_limit = 0;
    opts.controllable = 0;
    opts.disable_verify_checksums = 0;
    return opts;
}

/** @brief Configuration options for `solix_compiler_compile_source_with_options`. */
typedef struct SolixCompileOptions {
    uint32_t abi_version;
    uint32_t struct_size;
    uint32_t jit_mode;           /* 0 = off, 1 = tiered, 2 = eager */
    uint32_t thread_mode;        /* 0 = os, 1 = fiber */
    uint64_t heap_size;          /* recommended heap size in bytes; 0 = unset */
    uint64_t rate_limit;         /* recommended ops/sec hint; 0 = unset */
    uint32_t debug_symbols;      /* 0 = off, 1 = on */
    uint32_t optimization_level; /* 0..=3 */
    uint32_t target_kind;        /* 0 = library, 1 = executable */
    uint32_t strip_dead_code;    /* 0 = off, 1 = on */
    const char* entry_point;     /* optional NULL */
    const char* package_name;    /* optional NULL */
} SolixCompileOptions;

static inline SolixCompileOptions solix_compile_options_default(void) {
    SolixCompileOptions opts;
    opts.abi_version = SOLIX_EMBED_ABI_VERSION;
    opts.struct_size = (uint32_t)sizeof(SolixCompileOptions);
    opts.jit_mode = 1;
    opts.thread_mode = 0;
    opts.heap_size = 0;
    opts.rate_limit = 0;
    opts.debug_symbols = 1;
    opts.optimization_level = 0;
    opts.target_kind = 1;
    opts.strip_dead_code = 0;
    opts.entry_point = NULL;
    opts.package_name = NULL;
    return opts;
}

/** @brief Returns the ABI version of the linked `libsolix` embedding library. */
uint32_t solix_embed_abi_version(void);

/** @brief Allocates a new opaque `SolixCompiler` handle. */
SolixCompiler* solix_compiler_new(void);

/** @brief Frees a `SolixCompiler` handle. Safe to call with `NULL`. */
void solix_compiler_free(SolixCompiler* compiler);

/** @brief Clears all dependency binaries registered on `compiler`. */
void solix_compiler_clear_dependencies(SolixCompiler* compiler);

/**
 * @brief Adds an in-memory `.slxb` dependency binary to `compiler`.
 *
 * Added dependencies are automatically linked during subsequent compile calls.
 */
int32_t solix_compiler_add_dependency_slxb(
    SolixCompiler* compiler,
    const uint8_t* bytes,
    size_t len
);

/**
 * @brief Loads every `.slxb` binary inside a `.slxp` / `.slxarc` package archive on disk
 * and registers them as dependencies on `compiler`.
 */
int32_t solix_compiler_add_dependency_slxp(
    SolixCompiler* compiler,
    const char* path
);

/**
 * @brief Loads only the header metadata (classes, function signatures, attributes, exports)
 * of every `.slxb` inside a `.slxp` / `.slxarc` archive on disk, clearing function bytecode
 * bodies so compile-time linking never carries addon implementation bytecode.
 */
int32_t solix_compiler_add_dependency_header_slxp(
    SolixCompiler* compiler,
    const char* path
);

/**
 * @brief Compiles a Solix source string into an in-memory `.slxb` byte buffer.
 *
 * On `SOLIX_EMBED_OK`, `*out_bytes` and `*out_len` receive the compiled `.slxb`
 * buffer, which the caller must release via `solix_free_buffer(*out_bytes, *out_len)`.
 */
int32_t solix_compiler_compile_source(
    SolixCompiler* compiler,
    const char* source_name,
    const char* source_code,
    uint8_t** out_bytes,
    size_t* out_len
);

/**
 * @brief Compiles a Solix source string using explicit `SolixCompileOptions`.
 *
 * When `options` is `NULL`, behaves identically to `solix_compiler_compile_source`.
 */
int32_t solix_compiler_compile_source_with_options(
    SolixCompiler* compiler,
    const char* source_name,
    const char* source_code,
    const SolixCompileOptions* options,
    uint8_t** out_bytes,
    size_t* out_len
);

/** @brief Returns the last diagnostic error string on `compiler` (NUL-terminated), or `NULL`. */
const char* solix_compiler_last_error(const SolixCompiler* compiler);

/** @brief Releases a `.slxb` byte buffer allocated by `solix_compiler_compile_source`. */
void solix_free_buffer(uint8_t* ptr, size_t len);

/** @brief Creates a new opaque `SolixVm` handle configured by `options` (may be `NULL` for defaults). */
SolixVm* solix_vm_new(const SolixVmOptions* options, char* err_buf, size_t err_cap);

/** @brief Destroys a `SolixVm` handle. Safe to call with `NULL`. */
void solix_vm_free(SolixVm* vm);

/**
 * @brief Registers a host C callback function under `symbol` (e.g. `"Host::add"`).
 *
 * Call before `solix_vm_load_slxb` so the VM binds the symbol into its native registry.
 */
int32_t solix_vm_register_native(
    SolixVm* vm,
    const char* symbol,
    SolixNativeFunctionPtr callback
);

/** @brief Loads a compiled `.slxb` binary buffer into `vm` and initializes execution state. */
int32_t solix_vm_load_slxb(SolixVm* vm, const uint8_t* bytes, size_t len);

/** @brief Runs the loaded program's entrypoint and stores its return value in `out_result` (if non-NULL). */
int32_t solix_vm_run(SolixVm* vm, SolixCValue* out_result);

/** @brief Invokes a named function symbol with `args[0..arg_count]` and writes `out_result`. */
int32_t solix_vm_invoke(
    SolixVm* vm,
    const char* symbol,
    const SolixCValue* args,
    uint32_t arg_count,
    SolixCValue* out_result
);

/** @brief Returns the last runtime/loader error message on `vm` (NUL-terminated), or `NULL`. */
const char* solix_vm_last_error(const SolixVm* vm);

/** @brief Opaque handle to a cloneable host-side `RuntimeController`. */
typedef struct SolixController SolixController;

/** @brief Opaque handle to a `ManagedRuntime` (`start`/`wait`/`stop`/`restart`). */
typedef struct SolixManagedRuntime SolixManagedRuntime;

/** @brief Lifecycle states returned by `solix_controller_state`. */
typedef enum SolixLifecycleState {
    SOLIX_LIFECYCLE_IDLE = 0,
    SOLIX_LIFECYCLE_RUNNING = 1,
    SOLIX_LIFECYCLE_PAUSING = 2,
    SOLIX_LIFECYCLE_PAUSED = 3,
    SOLIX_LIFECYCLE_STOPPING = 4,
    SOLIX_LIFECYCLE_STOPPED = 5,
    SOLIX_LIFECYCLE_FAULTED = 6
} SolixLifecycleState;

/** @brief Returns a new owned `SolixController` handle bound to `vm` (free with `solix_controller_free`). */
SolixController* solix_vm_controller(const SolixVm* vm);

/** @brief Releases a `SolixController` handle. Safe to call with `NULL`. */
void solix_controller_free(SolixController* controller);

/** @brief Returns `true` when host control / metering is enabled on `controller`. */
bool solix_controller_is_enabled(const SolixController* controller);

/** @brief Returns the current `SolixLifecycleState` ordinal. */
uint32_t solix_controller_state(const SolixController* controller);

/** @brief Requests pause and waits until all runnable threads/fibers park. */
int32_t solix_controller_pause(SolixController* controller);

/** @brief Requests pause and waits up to `timeout_ms` milliseconds. */
int32_t solix_controller_pause_timeout_ms(
    SolixController* controller,
    uint64_t timeout_ms,
    bool* out_paused
);

/** @brief Resumes all paused threads/fibers. */
void solix_controller_resume(SolixController* controller);

/** @brief Requests immediate uncatchable termination (wakes paused threads). */
void solix_controller_stop(SolixController* controller);

/** @brief Requests stop and waits up to `timeout_ms` milliseconds for terminal state. */
int32_t solix_controller_stop_and_wait_ms(
    SolixController* controller,
    uint64_t timeout_ms,
    bool* out_stopped
);

/** @brief Modifies the live rate limit (`ops_per_sec == 0` disables pacing). */
void solix_controller_set_rate_limit(SolixController* controller, uint64_t ops_per_sec);

/** @brief Returns the current live rate limit (`0` means unlimited). */
uint64_t solix_controller_rate_limit(const SolixController* controller);

/** @brief Replaces the live instruction budget (`enabled == false` disables budget enforcement). */
void solix_controller_set_instruction_budget(
    SolixController* controller,
    uint64_t limit,
    bool enabled
);

/** @brief Adds `extra_ops` instructions to the active shared budget pool. */
void solix_controller_add_instruction_budget(SolixController* controller, uint64_t extra_ops);

/** @brief Returns remaining budget instructions; sets `*out_has_budget` if non-NULL. */
uint64_t solix_controller_remaining_budget(
    const SolixController* controller,
    bool* out_has_budget
);

/** @brief Returns total executed instructions flushed across all threads/fibers. */
uint64_t solix_controller_executed_instructions(const SolixController* controller);

/** @brief Returns the most recently sampled live heap usage in bytes. */
uint64_t solix_controller_heap_used_bytes(const SolixController* controller);

/**
 * @brief Runs headless `solix-lsp` diagnostics on `source_code` using `compiler`'s
 * registered header-only addon & disc dependencies.
 *
 * Writes a UTF-8 JSON array of `{startLine,startCol,endLine,endCol,severity,message}`
 * into `*out_json` / `*out_len`. Free with `solix_free_buffer(*out_json, *out_len)`.
 */
int32_t solix_lsp_diagnostics(
    const SolixCompiler* compiler,
    const char* source_name,
    const char* source_code,
    uint8_t** out_json,
    size_t* out_len
);

/**
 * @brief Returns context-aware completions as a UTF-8 JSON array of
 * `{label,kind,detail,insertText}` at `(line, col)` (0-based).
 *
 * Free with `solix_free_buffer(*out_json, *out_len)`.
 */
int32_t solix_lsp_complete(
    const SolixCompiler* compiler,
    const char* source_name,
    const char* source_code,
    uint32_t line,
    uint32_t col,
    uint8_t** out_json,
    size_t* out_len
);

/**
 * @brief Returns hover signature/documentation text as UTF-8 JSON `{"text":"..."}`
 * at `(line, col)` (0-based).
 *
 * Free with `solix_free_buffer(*out_json, *out_len)`.
 */
int32_t solix_lsp_hover(
    const SolixCompiler* compiler,
    const char* source_name,
    const char* source_code,
    uint32_t line,
    uint32_t col,
    uint8_t** out_json,
    size_t* out_len
);

/** @brief Creates a `SolixManagedRuntime` loaded from an in-memory `.slxb` buffer. */
SolixManagedRuntime* solix_managed_new(
    const SolixVmOptions* options,
    const uint8_t* slxb_bytes,
    size_t slxb_len,
    char* err_buf,
    size_t err_cap
);

/**
 * @brief Creates a `SolixManagedRuntime` from an in-memory `.slxb` buffer plus
 * `addon_count` dependency `.slxp` / `.slxb` file paths on disk.
 */
SolixManagedRuntime* solix_managed_new_with_addons(
    const SolixVmOptions* options,
    const uint8_t* slxb_bytes,
    size_t slxb_len,
    const char* const* addon_paths,
    size_t addon_count,
    char* err_buf,
    size_t err_cap
);

/**
 * @brief Creates a `SolixManagedRuntime` from `binary_count` in-memory `.slxb` buffers
 * (e.g. multiple inserted Program Discs) plus `addon_count` `.slxp` / `.slxb` file paths.
 *
 * All binaries are loaded into the same `RuntimeContext`; the runtime automatically resolves
 * the highest-priority `@EntryPoint(priority)` across the loaded binaries.
 */
SolixManagedRuntime* solix_managed_new_with_binaries(
    const SolixVmOptions* options,
    const uint8_t* const* slxb_ptrs,
    const size_t* slxb_lens,
    size_t binary_count,
    const char* const* addon_paths,
    size_t addon_count,
    char* err_buf,
    size_t err_cap
);

/** @brief Destroys a `SolixManagedRuntime` handle (stops and joins if still running). */
void solix_managed_free(SolixManagedRuntime* runtime);

/** @brief Returns a new owned `SolixController` handle bound to `runtime`. */
SolixController* solix_managed_controller(const SolixManagedRuntime* runtime);

/** @brief Starts execution on a dedicated managed host thread. */
int32_t solix_managed_start(SolixManagedRuntime* runtime);

/** @brief Waits for the active managed run to finish and writes `out_result` if non-NULL. */
int32_t solix_managed_wait(SolixManagedRuntime* runtime, SolixCValue* out_result);

/** @brief Stops the active managed run and waits up to `timeout_ms` milliseconds. */
int32_t solix_managed_stop_ms(
    SolixManagedRuntime* runtime,
    uint64_t timeout_ms,
    bool* out_stopped
);

/** @brief Stops any active run, resets controller/budget/heap state, and starts a fresh VM. */
int32_t solix_managed_restart_ms(SolixManagedRuntime* runtime, uint64_t timeout_ms);

/** @brief Returns `true` if the managed execution thread is currently running. */
bool solix_managed_is_running(const SolixManagedRuntime* runtime);

/** @brief Returns the last error string on `runtime` (NUL-terminated), or `NULL`. */
const char* solix_managed_last_error(const SolixManagedRuntime* runtime);

/**
 * @brief Serializes a paused `SolixManagedRuntime` VM state to a versioned,
 * SHA-256-checksummed byte buffer.
 *
 * The runtime must be paused (via `solix_controller_pause` / `solix_controller_pause_timeout_ms`
 * or freshly returned by `solix_managed_restore`).
 * On `SOLIX_EMBED_OK`, `*out_bytes` and `*out_len` receive the snapshot buffer, which the
 * caller must release via `solix_managed_snapshot_free(*out_bytes, *out_len)` (or `solix_free_buffer`).
 */
int32_t solix_managed_snapshot(
    SolixManagedRuntime* runtime,
    uint8_t** out_bytes,
    size_t* out_len
);

/**
 * @brief Releases a snapshot byte buffer allocated by `solix_managed_snapshot`.
 *
 * Safe to call with `NULL` / `0`.
 */
void solix_managed_snapshot_free(uint8_t* ptr, size_t len);

/**
 * @brief Restores a paused `SolixManagedRuntime` from a snapshot byte buffer produced by
 * `solix_managed_snapshot`.
 *
 * The returned runtime is in `SOLIX_LIFECYCLE_PAUSED` state with controller metrics restored.
 * Before resuming, re-register any required host native callbacks via
 * `solix_managed_register_native`, then call `solix_managed_start` followed by
 * `solix_controller_resume` (or `solix_controller_resume` then `solix_managed_start`)
 * and `solix_managed_wait` to continue execution from the exact paused instruction.
 */
SolixManagedRuntime* solix_managed_restore(
    const uint8_t* snapshot_bytes,
    size_t snapshot_len,
    char* err_buf,
    size_t err_cap
);

/**
 * @brief Registers a host C callback function under `symbol` on a `SolixManagedRuntime`.
 *
 * Call before `solix_managed_start` so the VM binds the symbol into its native registry.
 */
int32_t solix_managed_register_native(
    SolixManagedRuntime* runtime,
    const char* symbol,
    SolixNativeFunctionPtr callback
);

/**
 * @brief Callback invoked on the agent thread when a host pause or snapshot is requested
 * while a suspendable native call is executing on the blocking worker pool.
 *
 * Writes serialized state bytes into `out_payload` (up to `out_cap`) and returns the total
 * byte length required. Returning a value greater than `out_cap` prompts a single retry with
 * a larger buffer.
 */
typedef size_t (*SolixNativePauseCallback)(
    void* user_data,
    uint64_t thread_id,
    uint32_t call_depth,
    uint8_t* out_payload,
    size_t out_cap
);

/**
 * @brief Callback invoked on the blocking worker pool when resuming a suspended native call
 * (either in-memory after `solix_controller_resume` or after `solix_managed_restore`).
 */
typedef SolixCValue (*SolixNativeResumeCallback)(
    void* user_data,
    uint64_t thread_id,
    uint32_t call_depth,
    const uint8_t* payload,
    size_t payload_len,
    SolixCValue* out_error
);

/**
 * @brief Registers a suspendable host native callback under `symbol` on a
 * `SolixManagedRuntime`.
 *
 * Runs `work_callback` off-thread on the blocking worker pool with `vm_ctx == NULL`,
 * invokes `on_pause` when a host pause/snapshot is requested (persisting the returned bytes
 * inside `native_payloads` keyed by `(thread_id, call_depth)`), and invokes `on_resume`
 * with those exact bytes upon resume.
 *
 * `user_data` must be thread-safe (accessed from both the agent thread in `on_pause` and
 * the blocking worker pool in `on_resume`) and remain valid until `solix_managed_free` completes.
 */
int32_t solix_managed_register_native_suspendable(
    SolixManagedRuntime* runtime,
    const char* symbol,
    SolixNativeFunctionPtr work_callback,
    SolixNativePauseCallback on_pause,
    SolixNativeResumeCallback on_resume,
    void* user_data
);

/**
 * @brief Stores a serialized native suspend/resume payload for `(thread_id, call_depth)`
 * on a restored (idle) `SolixManagedRuntime` prior to `solix_managed_start`.
 */
int32_t solix_managed_set_native_payload(
    SolixManagedRuntime* runtime,
    uint64_t thread_id,
    uint32_t call_depth,
    const uint8_t* payload,
    size_t payload_len
);

/**
 * @brief Removes and returns a saved native suspend/resume payload for `(thread_id, call_depth)`
 * from a restored (idle) `SolixManagedRuntime`.
 *
 * On `SOLIX_EMBED_OK`, `*out_bytes` / `*out_len` receive the buffer (`NULL` / `0` if absent or empty).
 * Free with `solix_free_buffer(*out_bytes, *out_len)`.
 */
int32_t solix_managed_take_native_payload(
    SolixManagedRuntime* runtime,
    uint64_t thread_id,
    uint32_t call_depth,
    uint8_t** out_bytes,
    size_t* out_len
);

/**
 * @brief Reads a guest UTF-8 string from `vm_ctx` at `heap_addr` into `out_buf`.
 *
 * Returns the full byte length of the guest string (even if `out_buf` is NULL or smaller).
 * Returns 0 if `vm_ctx` is invalid or `heap_addr` is not a readable string.
 */
size_t solix_ctx_read_string(
    const void* vm_ctx,
    uint32_t heap_addr,
    uint8_t* out_buf,
    size_t out_cap
);

/**
 * @brief Allocates a guest UTF-8 string on the VM heap and returns its `u32` heap address.
 *
 * Returns 0 if `vm_ctx` is invalid or allocation fails.
 */
uint32_t solix_ctx_alloc_string(
    const void* vm_ctx,
    const uint8_t* utf8,
    size_t len
);

/** @brief Returns the total bytecode instructions executed by `vm` when metering is active. */
uint64_t solix_vm_executed_instructions(const SolixVm* vm);

/**
 * @brief Returns the remaining instruction budget on `vm`.
 *
 * If `out_has_budget` is non-NULL, it is set to `true` when an instruction budget is configured.
 */
uint64_t solix_vm_remaining_instruction_budget(const SolixVm* vm, bool* out_has_budget);

#ifdef __cplusplus
}
#endif

#endif /* SOLIX_EMBED_H */
