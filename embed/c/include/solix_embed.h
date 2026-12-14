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

/** @brief Configuration options for creating an embedded `SolixVm`. */
typedef struct SolixVmOptions {
    uint32_t abi_version;
    uint32_t struct_size;
    uint64_t heap_size;
    uint32_t jit_mode;        /* 0 = off, 1 = tiered, 2 = eager */
    uint32_t cycle_collector; /* 0 = off, 1 = on */
    const char* entry_point;  /* optional NULL */
} SolixVmOptions;

static inline SolixVmOptions solix_vm_options_default(void) {
    SolixVmOptions opts;
    opts.abi_version = SOLIX_EMBED_ABI_VERSION;
    opts.struct_size = (uint32_t)sizeof(SolixVmOptions);
    opts.heap_size = 0;
    opts.jit_mode = 0;
    opts.cycle_collector = 1;
    opts.entry_point = NULL;
    return opts;
}

/** @brief Returns the ABI version of the linked `libsolix` embedding library. */
uint32_t solix_embed_abi_version(void);

/** @brief Allocates a new opaque `SolixCompiler` handle. */
SolixCompiler* solix_compiler_new(void);

/** @brief Frees a `SolixCompiler` handle. Safe to call with `NULL`. */
void solix_compiler_free(SolixCompiler* compiler);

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

#ifdef __cplusplus
}
#endif

#endif /* SOLIX_EMBED_H */
