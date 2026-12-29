//! C embedding library (`libsolix`) wrapping `solix-compilation` and `solix-runtime`.
//!
//! Every `extern "C"` entrypoint wraps its body in `std::panic::catch_unwind`
//! so Rust panics never unwind across the C ABI boundary.

#![deny(unsafe_op_in_unsafe_fn)]

mod lsp_embed;
pub use lsp_embed::{solix_lsp_complete, solix_lsp_diagnostics, solix_lsp_hover};

use solix_common::bytecode::BinaryProgram;
use solix_common::{JitMode, TargetKind, ThreadMode};
use solix_compilation::{BuildProfile, CompilationOptions, CompilationPipeline};
use solix_runtime::{
    ManagedRuntime, NativeCFunctionPtr, RuntimeContext, RuntimeController, RuntimeOptions,
    SolixCValue, VirtualMachine,
};
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

/// Canonical ABI version for `solix_embed.h`.
pub const SOLIX_EMBED_ABI_VERSION: u32 = 1;

const STATUS_OK: i32 = 0;
const STATUS_ERR_INVALID_ARG: i32 = 1;
const STATUS_ERR_COMPILE: i32 = 2;
const STATUS_ERR_RUNTIME: i32 = 3;
const STATUS_ERR_PANIC: i32 = 4;

/// Original v1 prefix size of `SolixVmOptions` (for backward-compatible `struct_size` checks).
const SOLIX_VM_OPTIONS_V1_SIZE: usize = std::mem::offset_of!(SolixVmOptions, thread_mode);

/// C-ABI `SolixVmOptions` matching `embed/c/include/solix_embed.h`.
#[repr(C)]
pub struct SolixVmOptions {
    pub abi_version: u32,
    pub struct_size: u32,
    pub heap_size: u64,
    pub jit_mode: u32,
    pub cycle_collector: u32,
    pub entry_point: *const c_char,
    pub thread_mode: u32,
    pub entry_thread_mode: u32,
    pub instruction_budget: u64,
    pub rate_limit: u64,
    pub controllable: u32,
    pub disable_verify_checksums: u32,
}

/// C-ABI `SolixCompileOptions` matching `embed/c/include/solix_embed.h`.
#[repr(C)]
pub struct SolixCompileOptions {
    pub abi_version: u32,
    pub struct_size: u32,
    pub jit_mode: u32,
    pub thread_mode: u32,
    pub heap_size: u64,
    pub rate_limit: u64,
    pub debug_symbols: u32,
    pub optimization_level: u32,
    pub target_kind: u32,
    pub strip_dead_code: u32,
    pub entry_point: *const c_char,
    pub package_name: *const c_char,
}

/// Opaque compiler handle exposed to C callers.
pub struct SolixCompiler {
    dependencies: Vec<BinaryProgram>,
    last_error: Option<CString>,
}

/// Opaque VM handle exposed to C callers.
pub struct SolixVm {
    options: RuntimeOptions,
    pending_natives: Vec<(String, NativeCFunctionPtr)>,
    vm: Option<VirtualMachine>,
    last_error: Option<CString>,
}

fn make_c_string_lossy(message: &str) -> CString {
    let sanitized = message.replace('\0', " ");
    CString::new(sanitized).unwrap_or_else(|_| CString::new("error").unwrap_or_default())
}

fn write_error_buffer(err_buf: *mut c_char, err_cap: usize, message: &str) {
    if err_buf.is_null() || err_cap == 0 {
        return;
    }
    let bytes = message.as_bytes();
    let copy_len = bytes.len().min(err_cap.saturating_sub(1));
    // SAFETY: Caller guarantees `err_buf` is writable for `err_cap` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), err_buf.cast::<u8>(), copy_len);
        *err_buf.add(copy_len) = 0;
    }
}

fn c_str_to_str<'src>(ptr: *const c_char) -> Option<&'src str> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller guarantees `ptr` points to a valid NUL-terminated C string.
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

fn convert_c_value_to_runtime(val: SolixCValue) -> solix_runtime::Value {
    match val.tag {
        0 => solix_runtime::Value::Null,
        1 => solix_runtime::Value::Bool(val.payload != 0),
        2 => solix_runtime::Value::I32(val.payload as i32),
        3 => solix_runtime::Value::I64(val.payload as i64),
        4 => solix_runtime::Value::F64(f64::from_bits(val.payload)),
        5 => {
            let addr = val.payload as u32;
            if addr == 0 {
                solix_runtime::Value::Null
            } else {
                solix_runtime::Value::Ref(addr)
            }
        }
        6 => solix_runtime::Value::FnPtr(val.payload as u32),
        _ => solix_runtime::Value::Null,
    }
}

fn convert_runtime_value_to_c(val: &solix_runtime::Value) -> SolixCValue {
    SolixCValue::from_value(val)
}

/// Returns the ABI version of `libsolix`.
#[unsafe(no_mangle)]
pub extern "C" fn solix_embed_abi_version() -> u32 {
    SOLIX_EMBED_ABI_VERSION
}

/// Allocates a new opaque `SolixCompiler` handle.
#[unsafe(no_mangle)]
pub extern "C" fn solix_compiler_new() -> *mut SolixCompiler {
    let res = catch_unwind(|| {
        Box::into_raw(Box::new(SolixCompiler {
            dependencies: Vec::new(),
            last_error: None,
        }))
    });
    res.unwrap_or(std::ptr::null_mut())
}

/// Frees a `SolixCompiler` handle.
///
/// # Safety
/// `compiler` must be `NULL` or a pointer returned by `solix_compiler_new` that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_free(compiler: *mut SolixCompiler) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !compiler.is_null() {
            // SAFETY: Caller transfers ownership of the heap-allocated `SolixCompiler`.
            drop(unsafe { Box::from_raw(compiler) });
        }
    }));
}

/// Clears all dependency binaries registered on `compiler`.
///
/// # Safety
/// `compiler` must be `NULL` or a valid `SolixCompiler` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_clear_dependencies(compiler: *mut SolixCompiler) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !compiler.is_null() {
            // SAFETY: `compiler` was checked non-null.
            unsafe { &mut *compiler }.dependencies.clear();
        }
    }));
}

/// Adds an in-memory `.slxb` dependency binary to `compiler`.
///
/// # Safety
/// `compiler` must be valid; `bytes` must be valid for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_add_dependency_slxb(
    compiler: *mut SolixCompiler,
    bytes: *const u8,
    len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if compiler.is_null() || bytes.is_null() || len == 0 {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `compiler` was checked non-null.
        let compiler_ref = unsafe { &mut *compiler };
        compiler_ref.last_error = None;
        // SAFETY: Caller guarantees `bytes[..len]` is valid for the duration of the call.
        let raw = unsafe { slice::from_raw_parts(bytes, len) };
        match BinaryProgram::from_bytes(raw) {
            Ok(prog) => {
                compiler_ref.dependencies.push(prog);
                STATUS_OK
            }
            Err(err) => {
                compiler_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_COMPILE
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Loads every `.slxb` binary inside a `.slxp` / `.slxarc` package archive on disk
/// and registers them as dependencies on `compiler`.
///
/// # Safety
/// `compiler` and `path` must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_add_dependency_slxp(
    compiler: *mut SolixCompiler,
    path: *const c_char,
) -> i32 {
    // SAFETY: Forward to shared loader helper.
    unsafe { add_dependency_slxp_impl(compiler, path, false) }
}

/// Loads only header metadata (classes, function signatures, attributes, exports) from every
/// `.slxb` inside a `.slxp` / `.slxarc` archive on disk, clearing bytecode instruction bodies.
///
/// # Safety
/// `compiler` and `path` must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_add_dependency_header_slxp(
    compiler: *mut SolixCompiler,
    path: *const c_char,
) -> i32 {
    // SAFETY: Forward to shared loader helper with header-only stripping enabled.
    unsafe { add_dependency_slxp_impl(compiler, path, true) }
}

unsafe fn add_dependency_slxp_impl(
    compiler: *mut SolixCompiler,
    path: *const c_char,
    header_only: bool,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if compiler.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `compiler` was checked non-null.
        let compiler_ref = unsafe { &mut *compiler };
        compiler_ref.last_error = None;
        let Some(path_str) = c_str_to_str(path) else {
            compiler_ref.last_error = Some(make_c_string_lossy("Invalid or null archive path"));
            return STATUS_ERR_INVALID_ARG;
        };
        let archive_path = std::path::Path::new(path_str);
        let temp_dir = match create_unique_temp_dir("solix-embed-dep") {
            Ok(dir) => dir,
            Err(err) => {
                compiler_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_COMPILE;
            }
        };
        let loaded = solix_common::SlxarcArchive::extract_and_load_with_options(
            archive_path,
            &temp_dir,
            true,
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
        match loaded {
            Ok(archive) => {
                if archive.binaries.is_empty() {
                    compiler_ref.last_error = Some(make_c_string_lossy(&format!(
                        "Archive '{path_str}' contains no .slxb binaries"
                    )));
                    return STATUS_ERR_COMPILE;
                }
                for mut bin in archive.binaries {
                    if header_only {
                        for func in &mut bin.functions {
                            func.instructions.clear();
                            func.source_map.clear();
                        }
                        bin.constant_pool.values.clear();
                    }
                    compiler_ref.dependencies.push(bin);
                }
                STATUS_OK
            }
            Err(err) => {
                compiler_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_COMPILE
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Compiles a Solix source string into an in-memory `.slxb` buffer.
///
/// # Safety
/// All non-null pointers must be valid for the duration of the call.
/// Atomically creates a unique temporary directory with `create_dir` (no race or overwrite).
fn create_unique_temp_dir(prefix: &str) -> std::io::Result<std::path::PathBuf> {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let base = std::env::temp_dir();
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |dur| dur.as_nanos());
        let candidate = base.join(format!("{prefix}-{pid}-{stamp}-{seq}"));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "Failed to allocate unique temporary directory",
    ))
}

/// Safely reads versioned fields from a caller-provided `SolixVmOptions` pointer
/// without forming a Rust reference over truncated or unaligned storage.
unsafe fn parse_vm_options(
    options: *const SolixVmOptions,
    rt_opts: &mut RuntimeOptions,
    err_buf: *mut c_char,
    err_cap: usize,
) -> bool {
    if options.is_null() {
        return true;
    }
    if !options.is_aligned() {
        write_error_buffer(err_buf, err_cap, "SolixVmOptions pointer is unaligned");
        return false;
    }
    // SAFETY: Caller guarantees at least the V1 header fields (`abi_version`, `struct_size`)
    // are readable when `options` is non-null.
    let abi_version = unsafe { std::ptr::addr_of!((*options).abi_version).read() };
    let struct_size = unsafe { std::ptr::addr_of!((*options).struct_size).read() };
    let supplied_size = struct_size as usize;
    if abi_version != SOLIX_EMBED_ABI_VERSION || supplied_size < SOLIX_VM_OPTIONS_V1_SIZE {
        write_error_buffer(
            err_buf,
            err_cap,
            "SolixVmOptions abi_version or struct_size mismatch",
        );
        return false;
    }
    // SAFETY: Verified `supplied_size >= SOLIX_VM_OPTIONS_V1_SIZE`.
    let heap_size_raw = unsafe { std::ptr::addr_of!((*options).heap_size).read() };
    let jit_mode_raw = unsafe { std::ptr::addr_of!((*options).jit_mode).read() };
    let cycle_collector_raw = unsafe { std::ptr::addr_of!((*options).cycle_collector).read() };
    let entry_point_ptr = unsafe { std::ptr::addr_of!((*options).entry_point).read() };

    if heap_size_raw > 0 {
        let Ok(heap_size) = usize::try_from(heap_size_raw) else {
            write_error_buffer(err_buf, err_cap, "SolixVmOptions heap_size overflows usize");
            return false;
        };
        *rt_opts = rt_opts.clone().with_heap_size(heap_size);
    }
    rt_opts.jit_mode = Some(match jit_mode_raw {
        1 => JitMode::Tiered,
        2 => JitMode::Eager,
        _ => JitMode::Off,
    });
    rt_opts.cycle_collector = cycle_collector_raw != 0;
    if let Some(entry) = c_str_to_str(entry_point_ptr)
        && !entry.is_empty()
    {
        rt_opts.entry_point = Some(entry.to_string());
    }
    if supplied_size >= std::mem::offset_of!(SolixVmOptions, controllable) {
        // SAFETY: Verified `supplied_size` covers fields up to `controllable`.
        let thread_mode = unsafe { std::ptr::addr_of!((*options).thread_mode).read() };
        let entry_thread_mode = unsafe { std::ptr::addr_of!((*options).entry_thread_mode).read() };
        let instruction_budget =
            unsafe { std::ptr::addr_of!((*options).instruction_budget).read() };
        let rate_limit = unsafe { std::ptr::addr_of!((*options).rate_limit).read() };
        match thread_mode {
            1 => *rt_opts = rt_opts.clone().with_guest_thread_mode(ThreadMode::Os),
            2 => *rt_opts = rt_opts.clone().with_guest_thread_mode(ThreadMode::Fiber),
            _ => {}
        }
        match entry_thread_mode {
            1 => *rt_opts = rt_opts.clone().with_entry_thread_mode(ThreadMode::Os),
            2 => *rt_opts = rt_opts.clone().with_entry_thread_mode(ThreadMode::Fiber),
            _ => {}
        }
        if instruction_budget > 0 {
            *rt_opts = rt_opts.clone().with_instruction_budget(instruction_budget);
        }
        if rate_limit > 0 {
            *rt_opts = rt_opts.clone().with_rate_limit(rate_limit);
        }
    }
    if supplied_size
        >= std::mem::offset_of!(SolixVmOptions, controllable) + std::mem::size_of::<u32>()
    {
        // SAFETY: Verified `supplied_size` covers `controllable`.
        let controllable = unsafe { std::ptr::addr_of!((*options).controllable).read() };
        *rt_opts = rt_opts.clone().with_controllable(controllable != 0);
    }
    if supplied_size
        >= std::mem::offset_of!(SolixVmOptions, disable_verify_checksums)
            + std::mem::size_of::<u32>()
    {
        // SAFETY: Verified `supplied_size` covers `disable_verify_checksums`.
        let disable_verify =
            unsafe { std::ptr::addr_of!((*options).disable_verify_checksums).read() };
        rt_opts.verify_checksums = disable_verify == 0;
    }
    true
}

/// # Safety
/// `compiler` must be a valid `SolixCompiler` pointer; `source_name` and `source_code` must be
/// valid null-terminated UTF-8 C strings; `out_bytes` and `out_len` must be valid writable pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_compile_source(
    compiler: *mut SolixCompiler,
    source_name: *const c_char,
    source_code: *const c_char,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if compiler.is_null() || out_bytes.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `out_bytes` and `out_len` were checked non-null.
        unsafe {
            *out_bytes = std::ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: `compiler` was checked non-null and points to a live `SolixCompiler`.
        let compiler_ref = unsafe { &mut *compiler };
        compiler_ref.last_error = None;

        let Some(name_str) = c_str_to_str(source_name) else {
            compiler_ref.last_error = Some(make_c_string_lossy("Invalid or null source_name"));
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(code_str) = c_str_to_str(source_code) else {
            compiler_ref.last_error = Some(make_c_string_lossy("Invalid or null source_code"));
            return STATUS_ERR_INVALID_ARG;
        };

        let mut options = CompilationOptions::new()
            .with_target_kind(TargetKind::Executable)
            .with_strip_dead_code(false)
            .with_source(name_str, code_str);
        options.dependency_binaries = compiler_ref.dependencies.clone();
        let mut context = solix_compilation::CompilationContext::CompilationContext::new(options);
        let mut pipeline = CompilationPipeline::for_profile(BuildProfile::Release);
        if let Err(diags) = pipeline.execute(&mut context) {
            let msg = diags
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            compiler_ref.last_error = Some(make_c_string_lossy(&msg));
            return STATUS_ERR_COMPILE;
        }

        let Some(artifacts) = context.emission_artifacts.as_ref() else {
            compiler_ref.last_error = Some(make_c_string_lossy(
                "Compilation produced no bytecode output",
            ));
            return STATUS_ERR_COMPILE;
        };
        let bytes = match artifacts.program.try_to_bytes() {
            Ok(encoded) => encoded,
            Err(err) => {
                compiler_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_COMPILE;
            }
        };

        let mut boxed = bytes.into_boxed_slice();
        let len = boxed.len();
        let raw_ptr = boxed.as_mut_ptr();
        std::mem::forget(boxed);

        // SAFETY: `out_bytes` and `out_len` were checked non-null.
        unsafe {
            *out_bytes = raw_ptr;
            *out_len = len;
        }
        STATUS_OK
    }));

    match res {
        Ok(code) => code,
        Err(_) => STATUS_ERR_PANIC,
    }
}

/// Returns the last diagnostic error string on `compiler`.
///
/// # Safety
/// `compiler` must be `NULL` or a valid `SolixCompiler` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_last_error(
    compiler: *const SolixCompiler,
) -> *const c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if compiler.is_null() {
            return std::ptr::null();
        }
        // SAFETY: `compiler` was checked non-null.
        let compiler_ref = unsafe { &*compiler };
        compiler_ref
            .last_error
            .as_ref()
            .map_or(std::ptr::null(), |err| err.as_ptr())
    }));
    res.unwrap_or(std::ptr::null())
}

/// Frees a byte buffer allocated by `solix_compiler_compile_source`.
///
/// # Safety
/// `ptr` and `len` must match a buffer returned by `solix_compiler_compile_source`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_free_buffer(ptr: *mut u8, len: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !ptr.is_null() && len > 0 {
            // SAFETY: Reconstructs the boxed slice forgotten in `solix_compiler_compile_source`.
            let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
            drop(unsafe { Box::from_raw(slice_ptr) });
        }
    }));
}

/// Creates a new opaque `SolixVm` handle.
///
/// # Safety
/// `options` may be `NULL`; if non-null it must point to a valid `SolixVmOptions`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_new(
    options: *const SolixVmOptions,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut SolixVm {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let mut rt_opts = RuntimeOptions::default();
        // SAFETY: `parse_vm_options` checks null, alignment, and `struct_size` before reading.
        if !unsafe { parse_vm_options(options, &mut rt_opts, err_buf, err_cap) } {
            return std::ptr::null_mut();
        }

        Box::into_raw(Box::new(SolixVm {
            options: rt_opts,
            pending_natives: Vec::new(),
            vm: None,
            last_error: None,
        }))
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Destroys a `SolixVm` handle.
///
/// # Safety
/// `vm` must be `NULL` or a pointer returned by `solix_vm_new` that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_free(vm: *mut SolixVm) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !vm.is_null() {
            // SAFETY: Caller transfers ownership of the heap-allocated `SolixVm`.
            drop(unsafe { Box::from_raw(vm) });
        }
    }));
}

/// Registers a host C callback function under `symbol`.
///
/// # Safety
/// `vm` and `symbol` must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_register_native(
    vm: *mut SolixVm,
    symbol: *const c_char,
    callback: Option<NativeCFunctionPtr>,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &mut *vm };
        vm_ref.last_error = None;
        let Some(sym_str) = c_str_to_str(symbol) else {
            vm_ref.last_error = Some(make_c_string_lossy("Invalid or null native symbol"));
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(cb_fn) = callback else {
            vm_ref.last_error = Some(make_c_string_lossy("Null native callback pointer"));
            return STATUS_ERR_INVALID_ARG;
        };

        if vm_ref.vm.is_some() {
            vm_ref.last_error = Some(make_c_string_lossy(
                "Native callbacks must be registered before solix_vm_load_slxb",
            ));
            return STATUS_ERR_INVALID_ARG;
        }
        vm_ref.pending_natives.push((sym_str.to_string(), cb_fn));
        STATUS_OK
    }));
    res.unwrap_or(STATUS_ERR_PANIC)
}

/// Loads a compiled `.slxb` binary buffer into `vm` and initializes execution state.
///
/// # Safety
/// `vm` and `bytes` (`len` bytes) must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_load_slxb(vm: *mut SolixVm, bytes: *const u8, len: usize) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() || bytes.is_null() || len == 0 {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &mut *vm };
        vm_ref.last_error = None;

        // SAFETY: Caller guarantees `bytes` is readable for `len` bytes.
        let raw_slice = unsafe { slice::from_raw_parts(bytes, len) };
        let program = match BinaryProgram::from_bytes(raw_slice) {
            Ok(prog) => prog,
            Err(err) => {
                vm_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_RUNTIME;
            }
        };

        let mut rt_opts = vm_ref.options.clone();
        rt_opts.binaries.push(program);
        let mut context = match RuntimeContext::new(rt_opts) {
            Ok(ctx) => ctx,
            Err(err) => {
                vm_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_RUNTIME;
            }
        };
        for (sym, cb_fn) in &vm_ref.pending_natives {
            context.native_registry.register_c(sym.clone(), *cb_fn);
        }
        let initialized_vm = match VirtualMachine::new_initialized(context) {
            Ok(machine) => machine,
            Err(err) => {
                vm_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_RUNTIME;
            }
        };
        vm_ref.vm = Some(initialized_vm);
        STATUS_OK
    }));
    res.unwrap_or(STATUS_ERR_PANIC)
}

/// Executes the loaded program entrypoint and writes the return value into `out_result`.
///
/// # Safety
/// `vm` must be a valid `SolixVm` pointer; `out_result` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_run(vm: *mut SolixVm, out_result: *mut SolixCValue) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &mut *vm };
        vm_ref.last_error = None;
        let Some(live_vm) = vm_ref.vm.as_mut() else {
            vm_ref.last_error = Some(make_c_string_lossy("No .slxb binary loaded in SolixVm"));
            return STATUS_ERR_RUNTIME;
        };

        match live_vm.run() {
            Ok(val) => {
                if !out_result.is_null() {
                    // SAFETY: `out_result` was checked non-null.
                    unsafe {
                        *out_result = convert_runtime_value_to_c(&val);
                    }
                }
                STATUS_OK
            }
            Err(err) => {
                vm_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }));
    res.unwrap_or(STATUS_ERR_PANIC)
}

/// Invokes a named function symbol with `args[0..arg_count]` and writes `out_result`.
///
/// # Safety
/// `vm`, `symbol`, and `args` (when `arg_count > 0`) must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_invoke(
    vm: *mut SolixVm,
    symbol: *const c_char,
    args: *const SolixCValue,
    arg_count: u32,
    out_result: *mut SolixCValue,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &mut *vm };
        vm_ref.last_error = None;
        let Some(sym_str) = c_str_to_str(symbol) else {
            vm_ref.last_error = Some(make_c_string_lossy("Invalid or null invoke symbol"));
            return STATUS_ERR_INVALID_ARG;
        };
        if arg_count > 0 && args.is_null() {
            vm_ref.last_error = Some(make_c_string_lossy(
                "Null args pointer with non-zero arg_count",
            ));
            return STATUS_ERR_INVALID_ARG;
        }
        let Some(live_vm) = vm_ref.vm.as_mut() else {
            vm_ref.last_error = Some(make_c_string_lossy("No .slxb binary loaded in SolixVm"));
            return STATUS_ERR_RUNTIME;
        };

        let mut rt_args = Vec::with_capacity(arg_count as usize);
        if arg_count > 0 {
            // SAFETY: Caller guarantees `args` is readable for `arg_count` elements.
            let c_slice = unsafe { slice::from_raw_parts(args, arg_count as usize) };
            for item in c_slice {
                rt_args.push(convert_c_value_to_runtime(*item));
            }
        }

        match live_vm.invoke_entry(sym_str, &rt_args) {
            Ok(val) => {
                if !out_result.is_null() {
                    // SAFETY: `out_result` was checked non-null.
                    unsafe {
                        *out_result = convert_runtime_value_to_c(&val);
                    }
                }
                STATUS_OK
            }
            Err(err) => {
                vm_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }));
    res.unwrap_or(STATUS_ERR_PANIC)
}

/// Returns the last runtime error message on `vm`, or `NULL` if none.
///
/// # Safety
/// `vm` must be `NULL` or a valid `SolixVm` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_last_error(vm: *const SolixVm) -> *const c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return std::ptr::null();
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &*vm };
        vm_ref
            .last_error
            .as_ref()
            .map_or(std::ptr::null(), |err| err.as_ptr())
    }));
    res.unwrap_or(std::ptr::null())
}

/// Returns the total bytecode instructions executed by `vm` when metering is active.
///
/// # Safety
/// `vm` must be `NULL` or a valid `SolixVm` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_executed_instructions(vm: *const SolixVm) -> u64 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return 0;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &*vm };
        vm_ref
            .vm
            .as_ref()
            .map_or(0, VirtualMachine::executed_instructions)
    }));
    res.unwrap_or(0)
}

/// Returns the remaining instruction budget on `vm`.
///
/// # Safety
/// `vm` and `out_has_budget` may be `NULL`; if non-null they must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_remaining_instruction_budget(
    vm: *const SolixVm,
    out_has_budget: *mut bool,
) -> u64 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if !out_has_budget.is_null() {
            // SAFETY: `out_has_budget` was checked non-null.
            unsafe {
                *out_has_budget = false;
            }
        }
        if vm.is_null() {
            return 0;
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &*vm };
        let Some(remaining) = vm_ref
            .vm
            .as_ref()
            .and_then(VirtualMachine::remaining_instruction_budget)
        else {
            return 0;
        };
        if !out_has_budget.is_null() {
            // SAFETY: `out_has_budget` was checked non-null.
            unsafe {
                *out_has_budget = true;
            }
        }
        remaining
    }));
    res.unwrap_or(0)
}

/// Compiles a Solix source string using explicit `SolixCompileOptions`.
///
/// # Safety
/// `compiler`, `source_name`, `source_code`, `out_bytes`, and `out_len` must be valid pointers;
/// `options` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_compiler_compile_source_with_options(
    compiler: *mut SolixCompiler,
    source_name: *const c_char,
    source_code: *const c_char,
    options: *const SolixCompileOptions,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if compiler.is_null() || out_bytes.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: Checked non-null above.
        unsafe {
            *out_bytes = std::ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: `compiler` was checked non-null.
        let compiler_ref = unsafe { &mut *compiler };
        compiler_ref.last_error = None;

        let Some(name_str) = c_str_to_str(source_name) else {
            compiler_ref.last_error = Some(make_c_string_lossy("Invalid or null source_name"));
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(code_str) = c_str_to_str(source_code) else {
            compiler_ref.last_error = Some(make_c_string_lossy("Invalid or null source_code"));
            return STATUS_ERR_INVALID_ARG;
        };

        let mut comp_options = CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_target_kind(TargetKind::Executable)
            .with_source(name_str, code_str);
        comp_options.dependency_binaries = compiler_ref.dependencies.clone();

        if !options.is_null() {
            if !options.is_aligned() {
                compiler_ref.last_error = Some(make_c_string_lossy(
                    "SolixCompileOptions pointer is unaligned",
                ));
                return STATUS_ERR_INVALID_ARG;
            }
            // SAFETY: Caller guarantees at least `abi_version` and `struct_size` are readable.
            let abi_version = unsafe { std::ptr::addr_of!((*options).abi_version).read() };
            let struct_size = unsafe { std::ptr::addr_of!((*options).struct_size).read() };
            if abi_version != SOLIX_EMBED_ABI_VERSION
                || (struct_size as usize) < std::mem::size_of::<SolixCompileOptions>()
            {
                compiler_ref.last_error = Some(make_c_string_lossy(
                    "SolixCompileOptions abi_version or struct_size mismatch",
                ));
                return STATUS_ERR_INVALID_ARG;
            }
            // SAFETY: Alignment and `struct_size >= size_of::<SolixCompileOptions>()` verified above.
            let opts_ref = unsafe { &*options };
            comp_options = comp_options
                .with_jit_mode(match opts_ref.jit_mode {
                    0 => JitMode::Off,
                    2 => JitMode::Eager,
                    _ => JitMode::Tiered,
                })
                .with_thread_mode(match opts_ref.thread_mode {
                    1 => ThreadMode::Fiber,
                    _ => ThreadMode::Os,
                })
                .with_debug_symbols(opts_ref.debug_symbols != 0)
                .with_bytecode_optimization(opts_ref.optimization_level >= 1)
                .with_target_kind(match opts_ref.target_kind {
                    0 => TargetKind::Library,
                    _ => TargetKind::Executable,
                })
                .with_strip_dead_code(opts_ref.strip_dead_code != 0)
                .with_heap_size((opts_ref.heap_size > 0).then_some(opts_ref.heap_size))
                .with_rate_limit((opts_ref.rate_limit > 0).then_some(opts_ref.rate_limit));
            if let Some(entry) = c_str_to_str(opts_ref.entry_point)
                && !entry.is_empty()
            {
                comp_options = comp_options.with_entry_point(Some(entry.to_string()));
            }
            if let Some(pkg) = c_str_to_str(opts_ref.package_name)
                && !pkg.is_empty()
            {
                comp_options = comp_options.with_package_metadata(pkg, "0.1.0", "");
            }
        }

        let mut context =
            solix_compilation::CompilationContext::CompilationContext::new(comp_options);
        let mut pipeline = CompilationPipeline::standard();
        if let Err(diags) = pipeline.execute(&mut context) {
            let msg = diags
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            compiler_ref.last_error = Some(make_c_string_lossy(&msg));
            return STATUS_ERR_COMPILE;
        }
        let Some(artifacts) = context.emission_artifacts.as_ref() else {
            compiler_ref.last_error = Some(make_c_string_lossy(
                "Compilation produced no bytecode output",
            ));
            return STATUS_ERR_COMPILE;
        };
        let bytes = match artifacts.program.try_to_bytes() {
            Ok(encoded) => encoded,
            Err(err) => {
                compiler_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                return STATUS_ERR_COMPILE;
            }
        };
        let mut boxed = bytes.into_boxed_slice();
        let len = boxed.len();
        let raw_ptr = boxed.as_mut_ptr();
        std::mem::forget(boxed);
        // SAFETY: Checked non-null above.
        unsafe {
            *out_bytes = raw_ptr;
            *out_len = len;
        }
        STATUS_OK
    }));
    res.unwrap_or(STATUS_ERR_PANIC)
}

/// Opaque cloneable controller handle exposed to C callers.
pub struct SolixController {
    inner: RuntimeController,
}

/// Opaque managed runtime handle exposed to C callers.
pub struct SolixManagedRuntime {
    inner: ManagedRuntime,
    last_error: Option<CString>,
}

/// Returns a new owned `SolixController` handle bound to `vm`.
///
/// # Safety
/// `vm` must be a valid pointer returned by `solix_vm_new` after `solix_vm_load_slxb`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_vm_controller(vm: *const SolixVm) -> *mut SolixController {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if vm.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: `vm` was checked non-null.
        let vm_ref = unsafe { &*vm };
        let Some(inner_vm) = vm_ref.vm.as_ref() else {
            return std::ptr::null_mut();
        };
        Box::into_raw(Box::new(SolixController {
            inner: inner_vm.controller(),
        }))
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Destroys a `SolixController` handle. Safe to call with `NULL`.
///
/// # Safety
/// `controller` must be `NULL` or returned by `solix_vm_controller` / `solix_managed_controller`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_free(controller: *mut SolixController) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: Caller transfers ownership of `controller`.
            drop(unsafe { Box::from_raw(controller) });
        }
    }));
}

/// Returns `true` when host control / metering is enabled on `controller`.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_is_enabled(controller: *const SolixController) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return false;
        }
        // SAFETY: `controller` was checked non-null.
        unsafe { &*controller }.inner.is_enabled()
    }))
    .unwrap_or(false)
}

/// Returns the current `SolixLifecycleState` ordinal.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_state(controller: *const SolixController) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return 0;
        }
        // SAFETY: `controller` was checked non-null.
        u32::from(unsafe { &*controller }.inner.state() as u8)
    }))
    .unwrap_or(0)
}

/// Requests pause and waits until all runnable threads/fibers park.
///
/// # Safety
/// `controller` must be a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_pause(controller: *mut SolixController) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `controller` was checked non-null.
        match unsafe { &*controller }.inner.pause() {
            Ok(()) => STATUS_OK,
            Err(_) => STATUS_ERR_RUNTIME,
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Requests pause and waits up to `timeout_ms` milliseconds.
///
/// # Safety
/// `controller` must be a valid `SolixController` pointer; `out_paused` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_pause_timeout_ms(
    controller: *mut SolixController,
    timeout_ms: u64,
    out_paused: *mut bool,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `controller` was checked non-null.
        match unsafe { &*controller }
            .inner
            .pause_timeout(std::time::Duration::from_millis(timeout_ms))
        {
            Ok(paused) => {
                if !out_paused.is_null() {
                    // SAFETY: `out_paused` was checked non-null.
                    unsafe {
                        *out_paused = paused;
                    }
                }
                STATUS_OK
            }
            Err(_) => STATUS_ERR_RUNTIME,
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Resumes all paused threads/fibers.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_resume(controller: *mut SolixController) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: `controller` was checked non-null.
            unsafe { &*controller }.inner.resume();
        }
    }));
}

/// Requests immediate uncatchable termination.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_stop(controller: *mut SolixController) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: `controller` was checked non-null.
            unsafe { &*controller }.inner.stop();
        }
    }));
}

/// Requests stop and waits up to `timeout_ms` milliseconds for terminal state.
///
/// # Safety
/// `controller` must be a valid `SolixController` pointer; `out_stopped` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_stop_and_wait_ms(
    controller: *mut SolixController,
    timeout_ms: u64,
    out_stopped: *mut bool,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `controller` was checked non-null.
        match unsafe { &*controller }
            .inner
            .stop_and_wait(std::time::Duration::from_millis(timeout_ms))
        {
            Ok(stopped) => {
                if !out_stopped.is_null() {
                    // SAFETY: `out_stopped` was checked non-null.
                    unsafe {
                        *out_stopped = stopped;
                    }
                }
                STATUS_OK
            }
            Err(_) => STATUS_ERR_RUNTIME,
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Modifies the live rate limit (`ops_per_sec == 0` disables pacing).
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_set_rate_limit(
    controller: *mut SolixController,
    ops_per_sec: u64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: `controller` was checked non-null.
            unsafe { &*controller }
                .inner
                .set_rate_limit((ops_per_sec > 0).then_some(ops_per_sec));
        }
    }));
}

/// Returns the current live rate limit (`0` means unlimited).
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_rate_limit(controller: *const SolixController) -> u64 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return 0;
        }
        // SAFETY: `controller` was checked non-null.
        unsafe { &*controller }.inner.rate_limit().unwrap_or(0)
    }))
    .unwrap_or(0)
}

/// Replaces the live instruction budget (`enabled == false` disables budget enforcement).
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_set_instruction_budget(
    controller: *mut SolixController,
    limit: u64,
    enabled: bool,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: `controller` was checked non-null.
            unsafe { &*controller }
                .inner
                .set_instruction_budget(enabled.then_some(limit));
        }
    }));
}

/// Adds `extra_ops` instructions to the active shared budget pool.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_add_instruction_budget(
    controller: *mut SolixController,
    extra_ops: u64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !controller.is_null() {
            // SAFETY: `controller` was checked non-null.
            unsafe { &*controller }
                .inner
                .add_instruction_budget(extra_ops);
        }
    }));
}

/// Returns remaining budget instructions; sets `*out_has_budget` if non-NULL.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer; `out_has_budget` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_remaining_budget(
    controller: *const SolixController,
    out_has_budget: *mut bool,
) -> u64 {
    catch_unwind(AssertUnwindSafe(|| {
        if !out_has_budget.is_null() {
            // SAFETY: `out_has_budget` was checked non-null.
            unsafe {
                *out_has_budget = false;
            }
        }
        if controller.is_null() {
            return 0;
        }
        // SAFETY: `controller` was checked non-null.
        if let Some(rem) = unsafe { &*controller }.inner.remaining_budget() {
            if !out_has_budget.is_null() {
                // SAFETY: `out_has_budget` was checked non-null.
                unsafe {
                    *out_has_budget = true;
                }
            }
            rem
        } else {
            0
        }
    }))
    .unwrap_or(0)
}

/// Returns total executed instructions flushed across all threads/fibers.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_executed_instructions(
    controller: *const SolixController,
) -> u64 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return 0;
        }
        // SAFETY: `controller` was checked non-null.
        unsafe { &*controller }.inner.executed_instructions()
    }))
    .unwrap_or(0)
}

/// Returns the most recently sampled live heap usage in bytes.
///
/// # Safety
/// `controller` must be `NULL` or a valid `SolixController` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_controller_heap_used_bytes(
    controller: *const SolixController,
) -> u64 {
    catch_unwind(AssertUnwindSafe(|| {
        if controller.is_null() {
            return 0;
        }
        // SAFETY: `controller` was checked non-null.
        unsafe { &*controller }.inner.heap_used_bytes()
    }))
    .unwrap_or(0)
}

/// Creates a `SolixManagedRuntime` loaded from an in-memory `.slxb` buffer.
///
/// # Safety
/// `slxb_bytes` must be valid for `slxb_len` bytes; `options` and `err_buf` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_new(
    options: *const SolixVmOptions,
    slxb_bytes: *const u8,
    slxb_len: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut SolixManagedRuntime {
    // SAFETY: Forward to `solix_managed_new_with_addons` with zero addon paths.
    unsafe {
        solix_managed_new_with_addons(
            options,
            slxb_bytes,
            slxb_len,
            std::ptr::null(),
            0,
            err_buf,
            err_cap,
        )
    }
}

/// Creates a `SolixManagedRuntime` loaded from an in-memory `.slxb` buffer plus
/// `addon_count` dependency `.slxp` / `.slxb` file paths on disk.
///
/// # Safety
/// `slxb_bytes` must be valid for `slxb_len` bytes; when `addon_count > 0`,
/// `addon_paths` must point to `addon_count` valid NUL-terminated C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_new_with_addons(
    options: *const SolixVmOptions,
    slxb_bytes: *const u8,
    slxb_len: usize,
    addon_paths: *const *const c_char,
    addon_count: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut SolixManagedRuntime {
    if slxb_bytes.is_null() || slxb_len == 0 {
        write_error_buffer(err_buf, err_cap, "slxb_bytes is null or empty");
        return std::ptr::null_mut();
    }
    let ptrs = [slxb_bytes];
    let lens = [slxb_len];
    // SAFETY: Forward single-buffer slice to `solix_managed_new_with_binaries`.
    unsafe {
        solix_managed_new_with_binaries(
            options,
            ptrs.as_ptr(),
            lens.as_ptr(),
            1,
            addon_paths,
            addon_count,
            err_buf,
            err_cap,
        )
    }
}

/// Creates a `SolixManagedRuntime` loaded from `binary_count` in-memory `.slxb` buffers
/// plus `addon_count` dependency `.slxp` / `.slxb` file paths on disk.
///
/// # Safety
/// When `binary_count > 0`, `slxb_ptrs` and `slxb_lens` must point to `binary_count` valid
/// buffer pointers and byte lengths. When `addon_count > 0`, `addon_paths` must point to
/// `addon_count` valid NUL-terminated C strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_new_with_binaries(
    options: *const SolixVmOptions,
    slxb_ptrs: *const *const u8,
    slxb_lens: *const usize,
    binary_count: usize,
    addon_paths: *const *const c_char,
    addon_count: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut SolixManagedRuntime {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if slxb_ptrs.is_null() || slxb_lens.is_null() || binary_count == 0 {
            write_error_buffer(err_buf, err_cap, "No .slxb binaries provided");
            return std::ptr::null_mut();
        }
        let mut rt_opts = RuntimeOptions::new();
        // SAFETY: `parse_vm_options` checks null, alignment, and `struct_size` before reading.
        if !unsafe { parse_vm_options(options, &mut rt_opts, err_buf, err_cap) } {
            return std::ptr::null_mut();
        }
        // Load addon dependency binaries first so discs can resolve them.
        if addon_count > 0 && addon_paths.is_null() {
            write_error_buffer(
                err_buf,
                err_cap,
                "Null addon_paths with non-zero addon_count",
            );
            return std::ptr::null_mut();
        }
        if !addon_paths.is_null() && addon_count > 0 {
            // SAFETY: Caller guarantees `addon_paths[..addon_count]` are valid pointers.
            let path_ptrs = unsafe { slice::from_raw_parts(addon_paths, addon_count) };
            for &path_ptr in path_ptrs {
                let Some(path_str) = c_str_to_str(path_ptr) else {
                    write_error_buffer(err_buf, err_cap, "Invalid or null addon path");
                    return std::ptr::null_mut();
                };
                let archive_path = std::path::Path::new(path_str);
                let lower = path_str.to_lowercase();
                if lower.ends_with(".slxb") {
                    match std::fs::read(archive_path) {
                        Ok(raw) => match BinaryProgram::from_bytes(&raw) {
                            Ok(dep_prog) => rt_opts = rt_opts.with_binary(dep_prog),
                            Err(err) => {
                                write_error_buffer(err_buf, err_cap, &err.to_string());
                                return std::ptr::null_mut();
                            }
                        },
                        Err(err) => {
                            write_error_buffer(err_buf, err_cap, &err.to_string());
                            return std::ptr::null_mut();
                        }
                    }
                } else {
                    let temp_dir = match create_unique_temp_dir("solix-embed-rt-dep") {
                        Ok(dir) => dir,
                        Err(err) => {
                            write_error_buffer(err_buf, err_cap, &err.to_string());
                            return std::ptr::null_mut();
                        }
                    };
                    let loaded = solix_common::SlxarcArchive::extract_and_load_with_options(
                        archive_path,
                        &temp_dir,
                        rt_opts.verify_checksums,
                    );
                    let _ = std::fs::remove_dir_all(&temp_dir);
                    match loaded {
                        Ok(archive) => {
                            for dep_prog in archive.binaries {
                                rt_opts = rt_opts.with_binary(dep_prog);
                            }
                        }
                        Err(err) => {
                            write_error_buffer(err_buf, err_cap, &err.to_string());
                            return std::ptr::null_mut();
                        }
                    }
                }
            }
        }
        // SAFETY: Caller guarantees `slxb_ptrs[..binary_count]` and `slxb_lens[..binary_count]` are valid.
        let ptr_slice = unsafe { slice::from_raw_parts(slxb_ptrs, binary_count) };
        let len_slice = unsafe { slice::from_raw_parts(slxb_lens, binary_count) };
        let mut best_entry: Option<(i32, String)> = None;
        for idx in 0..binary_count {
            let ptr = ptr_slice[idx];
            let len = len_slice[idx];
            if ptr.is_null() || len == 0 {
                continue;
            }
            // SAFETY: Caller guarantees `ptr[..len]` is valid for the duration of the call.
            let bytes = unsafe { slice::from_raw_parts(ptr, len) };
            match BinaryProgram::from_bytes(bytes) {
                Ok(prog) => {
                    if rt_opts.entry_point.is_none() {
                        for entry in &prog.attributes.entries {
                            if entry.target_kind
                                != solix_common::bytecode::AttributeTargetKind::Function
                                || entry.attribute.attr_symbol != "solix::core::EntryPoint"
                            {
                                continue;
                            }
                            let priority = match entry.attribute.field("priority") {
                                Some(solix_common::bytecode::AttributeValue::Int(raw_prio)) => {
                                    i32::try_from(*raw_prio).unwrap_or(0)
                                }
                                _ => 0,
                            };
                            let symbol = if !entry.target_symbol.is_empty() {
                                entry.target_symbol.clone()
                            } else if let Some(func) = prog.functions.get(entry.target_id as usize)
                            {
                                func.symbol.clone()
                            } else {
                                continue;
                            };
                            if best_entry
                                .as_ref()
                                .is_none_or(|(best_prio, _)| priority > *best_prio)
                            {
                                best_entry = Some((priority, symbol));
                            }
                        }
                    }
                    rt_opts = rt_opts.with_binary(prog);
                }
                Err(err) => {
                    write_error_buffer(err_buf, err_cap, &err.to_string());
                    return std::ptr::null_mut();
                }
            }
        }
        if rt_opts.entry_point.is_none()
            && let Some((_, sym)) = best_entry
        {
            rt_opts.entry_point = Some(sym);
        }
        let context = match RuntimeContext::new(rt_opts) {
            Ok(ctx) => std::sync::Arc::new(ctx),
            Err(err) => {
                write_error_buffer(err_buf, err_cap, &err.to_string());
                return std::ptr::null_mut();
            }
        };
        Box::into_raw(Box::new(SolixManagedRuntime {
            inner: ManagedRuntime::new(context),
            last_error: None,
        }))
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Destroys a `SolixManagedRuntime` handle. Safe to call with `NULL`.
///
/// # Safety
/// `runtime` must be `NULL` or returned by `solix_managed_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_free(runtime: *mut SolixManagedRuntime) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !runtime.is_null() {
            // SAFETY: Caller transfers ownership of `runtime`.
            drop(unsafe { Box::from_raw(runtime) });
        }
    }));
}

/// Returns a new owned `SolixController` handle bound to `runtime`.
///
/// # Safety
/// `runtime` must be `NULL` or a valid `SolixManagedRuntime` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_controller(
    runtime: *const SolixManagedRuntime,
) -> *mut SolixController {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: `runtime` was checked non-null.
        Box::into_raw(Box::new(SolixController {
            inner: unsafe { &*runtime }.inner.controller(),
        }))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Starts execution on a dedicated managed host thread.
///
/// # Safety
/// `runtime` must be a valid `SolixManagedRuntime` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_start(runtime: *mut SolixManagedRuntime) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref.inner.start() {
            Ok(()) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Waits for the active managed run to finish and writes `out_result` if non-NULL.
///
/// # Safety
/// `runtime` must be a valid `SolixManagedRuntime` pointer; `out_result` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_wait(
    runtime: *mut SolixManagedRuntime,
    out_result: *mut SolixCValue,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref.inner.wait() {
            Ok(val) => {
                if !out_result.is_null() {
                    // SAFETY: `out_result` was checked non-null.
                    unsafe {
                        *out_result = convert_runtime_value_to_c(&val);
                    }
                }
                STATUS_OK
            }
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Stops the active managed run and waits up to `timeout_ms` milliseconds.
///
/// # Safety
/// `runtime` must be a valid `SolixManagedRuntime` pointer; `out_stopped` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_stop_ms(
    runtime: *mut SolixManagedRuntime,
    timeout_ms: u64,
    out_stopped: *mut bool,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref
            .inner
            .stop(std::time::Duration::from_millis(timeout_ms))
        {
            Ok(stopped) => {
                if !out_stopped.is_null() {
                    // SAFETY: `out_stopped` was checked non-null.
                    unsafe {
                        *out_stopped = stopped;
                    }
                }
                STATUS_OK
            }
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Stops any active run, resets controller/budget/heap state, and starts a fresh VM.
///
/// # Safety
/// `runtime` must be a valid `SolixManagedRuntime` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_restart_ms(
    runtime: *mut SolixManagedRuntime,
    timeout_ms: u64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref
            .inner
            .restart(std::time::Duration::from_millis(timeout_ms))
        {
            Ok(()) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Returns `true` if the managed execution thread is currently running.
///
/// # Safety
/// `runtime` must be `NULL` or a valid `SolixManagedRuntime` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_is_running(runtime: *const SolixManagedRuntime) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return false;
        }
        // SAFETY: `runtime` was checked non-null.
        unsafe { &*runtime }.inner.is_running()
    }))
    .unwrap_or(false)
}

/// Returns the last error string on `runtime`, or `NULL`.
///
/// # Safety
/// `runtime` must be `NULL` or a valid `SolixManagedRuntime` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_last_error(
    runtime: *const SolixManagedRuntime,
) -> *const c_char {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return std::ptr::null();
        }
        // SAFETY: `runtime` was checked non-null.
        unsafe { &*runtime }
            .last_error
            .as_ref()
            .map_or(std::ptr::null(), |err| err.as_ptr())
    }))
    .unwrap_or(std::ptr::null())
}

/// Serializes a paused `SolixManagedRuntime` VM state to a versioned, SHA-256-checksummed byte buffer.
///
/// On `SOLIX_EMBED_OK`, `*out_bytes` and `*out_len` receive the snapshot buffer, which the
/// caller must release via `solix_managed_snapshot_free(*out_bytes, *out_len)` (or `solix_free_buffer`).
///
/// # Safety
/// `runtime`, `out_bytes`, and `out_len` must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_snapshot(
    runtime: *mut SolixManagedRuntime,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() || out_bytes.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `out_bytes` and `out_len` were checked non-null.
        unsafe {
            *out_bytes = std::ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref.inner.snapshot() {
            Ok(bytes) => {
                let mut boxed = bytes.into_boxed_slice();
                let len = boxed.len();
                let raw_ptr = boxed.as_mut_ptr();
                std::mem::forget(boxed);
                // SAFETY: `out_bytes` and `out_len` were checked non-null.
                unsafe {
                    *out_bytes = raw_ptr;
                    *out_len = len;
                }
                STATUS_OK
            }
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Releases a snapshot byte buffer returned by `solix_managed_snapshot`.
///
/// # Safety
/// `ptr` and `len` must match a buffer returned by `solix_managed_snapshot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_snapshot_free(ptr: *mut u8, len: usize) {
    // SAFETY: Same allocation scheme as `solix_free_buffer`.
    unsafe {
        solix_free_buffer(ptr, len);
    }
}

/// Restores a paused `SolixManagedRuntime` from a snapshot byte buffer produced by
/// `solix_managed_snapshot`.
///
/// The returned runtime starts in `SOLIX_LIFECYCLE_PAUSED` state. Re-register any required
/// host native callbacks via `solix_managed_register_native`, then call `solix_managed_start`
/// and `solix_controller_resume` (in either order) followed by `solix_managed_wait`.
///
/// # Safety
/// `snapshot_bytes` must be valid for `snapshot_len` bytes; `err_buf` may be `NULL`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_restore(
    snapshot_bytes: *const u8,
    snapshot_len: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> *mut SolixManagedRuntime {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if snapshot_bytes.is_null() || snapshot_len == 0 {
            write_error_buffer(err_buf, err_cap, "snapshot_bytes is null or empty");
            return std::ptr::null_mut();
        }
        // SAFETY: Caller guarantees `snapshot_bytes[..snapshot_len]` is readable.
        let raw = unsafe { slice::from_raw_parts(snapshot_bytes, snapshot_len) };
        match ManagedRuntime::restore(raw) {
            Ok(inner) => Box::into_raw(Box::new(SolixManagedRuntime {
                inner,
                last_error: None,
            })),
            Err(err) => {
                write_error_buffer(err_buf, err_cap, &err.to_string());
                std::ptr::null_mut()
            }
        }
    }));
    res.unwrap_or(std::ptr::null_mut())
}

/// Registers a host C callback function under `symbol` on a `SolixManagedRuntime`.
///
/// Call before `solix_managed_start` so the VM binds the symbol into its native registry.
///
/// # Safety
/// `runtime` and `symbol` must be valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_register_native(
    runtime: *mut SolixManagedRuntime,
    symbol: *const c_char,
    callback: Option<NativeCFunctionPtr>,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        let Some(sym_str) = c_str_to_str(symbol) else {
            rt_ref.last_error = Some(make_c_string_lossy("Invalid or null native symbol"));
            return STATUS_ERR_INVALID_ARG;
        };
        let Some(cb_fn) = callback else {
            rt_ref.last_error = Some(make_c_string_lossy("Null native callback pointer"));
            return STATUS_ERR_INVALID_ARG;
        };
        match rt_ref.inner.register_native_c(sym_str.to_string(), cb_fn) {
            Ok(()) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Registers a suspendable host C-ABI callback under `symbol` on a `SolixManagedRuntime`.
///
/// Runs `work_callback` off-thread on the blocking pool (with `vm_ctx == NULL`), invokes
/// `on_pause` when a host pause/snapshot is requested (persisting payload bytes inside
/// `native_payloads`), and invokes `on_resume` with those exact bytes on resume.
///
/// # Safety
/// `runtime`, `symbol`, `work_callback`, `on_pause`, and `on_resume` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_register_native_suspendable(
    runtime: *mut SolixManagedRuntime,
    symbol: *const c_char,
    work_callback: Option<NativeCFunctionPtr>,
    on_pause: Option<solix_runtime::native::ffi::NativePauseCFunctionPtr>,
    on_resume: Option<solix_runtime::native::ffi::NativeResumeCFunctionPtr>,
    user_data: *mut std::ffi::c_void,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        let Some(sym_str) = c_str_to_str(symbol) else {
            rt_ref.last_error = Some(make_c_string_lossy("Invalid or null native symbol"));
            return STATUS_ERR_INVALID_ARG;
        };
        let (Some(work), Some(pause_cb), Some(resume_cb)) = (work_callback, on_pause, on_resume)
        else {
            rt_ref.last_error = Some(make_c_string_lossy(
                "Null suspendable native callback pointer",
            ));
            return STATUS_ERR_INVALID_ARG;
        };
        let spec = solix_runtime::native::ffi::SuspendableNativeSpec {
            work,
            on_pause: pause_cb,
            on_resume: resume_cb,
            user_data_addr: user_data as usize,
        };
        match rt_ref
            .inner
            .register_native_suspendable_c(sym_str.to_string(), spec)
        {
            Ok(()) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Stores a serialized native suspend/resume payload for `(thread_id, call_depth)`
/// on a restored (idle) `SolixManagedRuntime`.
///
/// # Safety
/// `runtime` must be valid; when `payload_len > 0`, `payload` must be readable for `payload_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_set_native_payload(
    runtime: *mut SolixManagedRuntime,
    thread_id: u64,
    call_depth: u32,
    payload: *const u8,
    payload_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        let bytes = if payload_len == 0 {
            Vec::new()
        } else if payload.is_null() {
            rt_ref.last_error = Some(make_c_string_lossy(
                "Null payload pointer with non-zero payload_len",
            ));
            return STATUS_ERR_INVALID_ARG;
        } else {
            // SAFETY: Caller guarantees `payload[..payload_len]` is readable.
            unsafe { slice::from_raw_parts(payload, payload_len) }.to_vec()
        };
        match rt_ref
            .inner
            .set_native_payload(thread_id, call_depth, bytes)
        {
            Ok(()) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Removes and returns a saved native suspend/resume payload for `(thread_id, call_depth)`
/// from a restored (idle) `SolixManagedRuntime`.
///
/// On `SOLIX_EMBED_OK`, `*out_bytes` / `*out_len` receive the buffer (`NULL` / `0` if absent).
/// Free with `solix_free_buffer(*out_bytes, *out_len)`.
///
/// # Safety
/// `runtime`, `out_bytes`, and `out_len` must be valid non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_managed_take_native_payload(
    runtime: *mut SolixManagedRuntime,
    thread_id: u64,
    call_depth: u32,
    out_bytes: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if runtime.is_null() || out_bytes.is_null() || out_len.is_null() {
            return STATUS_ERR_INVALID_ARG;
        }
        // SAFETY: `out_bytes` and `out_len` were checked non-null.
        unsafe {
            *out_bytes = std::ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: `runtime` was checked non-null.
        let rt_ref = unsafe { &mut *runtime };
        rt_ref.last_error = None;
        match rt_ref.inner.take_native_payload(thread_id, call_depth) {
            Ok(Some(bytes)) => {
                if !bytes.is_empty() {
                    let mut boxed = bytes.into_boxed_slice();
                    let len = boxed.len();
                    let raw_ptr = boxed.as_mut_ptr();
                    std::mem::forget(boxed);
                    // SAFETY: `out_bytes` and `out_len` were checked non-null.
                    unsafe {
                        *out_bytes = raw_ptr;
                        *out_len = len;
                    }
                }
                STATUS_OK
            }
            Ok(None) => STATUS_OK,
            Err(err) => {
                rt_ref.last_error = Some(make_c_string_lossy(&err.to_string()));
                STATUS_ERR_RUNTIME
            }
        }
    }))
    .unwrap_or(STATUS_ERR_PANIC)
}

/// Reads a guest UTF-8 string from `vm_ctx` at `heap_addr` into `out_buf`.
///
/// Returns the full byte length of the guest string (even if `out_buf` is NULL or smaller).
///
/// # Safety
/// `vm_ctx` must be a valid `SolixVmContext` pointer passed to a native callback;
/// when `out_buf` is non-null, it must be writable for `out_cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_ctx_read_string(
    vm_ctx: *const std::ffi::c_void,
    heap_addr: u32,
    out_buf: *mut u8,
    out_cap: usize,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        if vm_ctx.is_null() || heap_addr == 0 {
            return 0;
        }
        let ctx_ptr = vm_ctx.cast::<solix_runtime::SolixVmContext>();
        if !ctx_ptr.is_aligned() {
            return 0;
        }
        // SAFETY: Caller passes the `SolixVmContext` provided by the VM.
        let ctx = unsafe { &*ctx_ptr };
        if ctx.magic != solix_runtime::native::ffi::SOLIX_VM_CONTEXT_MAGIC {
            return 0;
        }
        // SAFETY: `ctx.read_bytes` is initialized by the VM.
        let total_len = unsafe { (ctx.read_bytes)(ctx.vm_ptr, heap_addr, std::ptr::null_mut(), 0) };
        if total_len == u32::MAX {
            return 0;
        }
        if !out_buf.is_null() && out_cap > 0 && total_len > 0 {
            let cap = total_len.min(out_cap.min(u32::MAX as usize) as u32);
            // SAFETY: Caller guarantees `out_buf` is writable for `out_cap` bytes.
            let _ = unsafe { (ctx.read_bytes)(ctx.vm_ptr, heap_addr, out_buf, cap) };
        }
        total_len as usize
    }))
    .unwrap_or(0)
}

/// Allocates a guest UTF-8 string on the VM heap and returns its `u32` heap address.
///
/// # Safety
/// `vm_ctx` must be a valid `SolixVmContext` pointer passed to a native callback;
/// when `utf8` is non-null and `len > 0`, `utf8` must be readable for `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn solix_ctx_alloc_string(
    vm_ctx: *const std::ffi::c_void,
    utf8: *const u8,
    len: usize,
) -> u32 {
    catch_unwind(AssertUnwindSafe(|| {
        if vm_ctx.is_null() {
            return 0;
        }
        let ctx_ptr = vm_ctx.cast::<solix_runtime::SolixVmContext>();
        if !ctx_ptr.is_aligned() {
            return 0;
        }
        // SAFETY: Caller passes the `SolixVmContext` provided by the VM.
        let ctx = unsafe { &*ctx_ptr };
        if ctx.magic != solix_runtime::native::ffi::SOLIX_VM_CONTEXT_MAGIC {
            return 0;
        }
        if len == 0 {
            // SAFETY: Empty slice pointer is valid for length 0.
            return unsafe { (ctx.alloc_string)(ctx.vm_ptr, b"".as_ptr(), 0) };
        }
        if utf8.is_null() {
            return 0;
        }
        let Ok(str_len) = u32::try_from(len) else {
            return 0;
        };
        // SAFETY: `ctx.alloc_string` is initialized by the VM and `utf8` is valid for `str_len`.
        unsafe { (ctx.alloc_string)(ctx.vm_ptr, utf8, str_len) }
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_vm_options() -> SolixVmOptions {
        SolixVmOptions {
            abi_version: SOLIX_EMBED_ABI_VERSION,
            struct_size: std::mem::size_of::<SolixVmOptions>() as u32,
            heap_size: 0,
            jit_mode: 0,
            cycle_collector: 1,
            entry_point: std::ptr::null(),
            thread_mode: 0,
            entry_thread_mode: 0,
            instruction_budget: 0,
            rate_limit: 0,
            controllable: 0,
            disable_verify_checksums: 0,
        }
    }

    #[test]
    fn vm_options_disable_verify_checksums_default_and_opt_out() {
        let mut opts = default_vm_options();
        // SAFETY: `opts` is valid for the duration of `solix_vm_new`.
        let default_vm = unsafe { solix_vm_new(&opts, std::ptr::null_mut(), 0) };
        assert!(!default_vm.is_null());
        // SAFETY: `default_vm` was returned non-null by `solix_vm_new`.
        assert!(unsafe { &*default_vm }.options.verify_checksums);
        // SAFETY: `default_vm` is owned by this test and freed once.
        unsafe { solix_vm_free(default_vm) };

        opts.disable_verify_checksums = 1;
        // SAFETY: `opts` is valid for the duration of `solix_vm_new`.
        let no_verify_vm = unsafe { solix_vm_new(&opts, std::ptr::null_mut(), 0) };
        assert!(!no_verify_vm.is_null());
        // SAFETY: `no_verify_vm` was returned non-null by `solix_vm_new`.
        assert!(!unsafe { &*no_verify_vm }.options.verify_checksums);
        // SAFETY: `no_verify_vm` is owned by this test and freed once.
        unsafe { solix_vm_free(no_verify_vm) };

        // Older callers passing a smaller `struct_size` keep default verification enabled.
        opts.struct_size = std::mem::offset_of!(SolixVmOptions, disable_verify_checksums) as u32;
        // SAFETY: `opts` is valid for the duration of `solix_vm_new`.
        let legacy_vm = unsafe { solix_vm_new(&opts, std::ptr::null_mut(), 0) };
        assert!(!legacy_vm.is_null());
        // SAFETY: `legacy_vm` was returned non-null by `solix_vm_new`.
        assert!(unsafe { &*legacy_vm }.options.verify_checksums);
        // SAFETY: `legacy_vm` is owned by this test and freed once.
        unsafe { solix_vm_free(legacy_vm) };
    }
}
