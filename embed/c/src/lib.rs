//! C embedding library (`libsolix`) wrapping `solix-compilation` and `solix-runtime`.
//!
//! Every `extern "C"` entrypoint wraps its body in `std::panic::catch_unwind`
//! so Rust panics never unwind across the C ABI boundary.

#![deny(unsafe_op_in_unsafe_fn)]

use solix_common::bytecode::BinaryProgram;
use solix_common::{JitMode, TargetKind, ThreadMode};
use solix_compilation::{BuildProfile, CompilationOptions, CompilationPipeline};
use solix_runtime::{
    NativeCFunctionPtr, RuntimeContext, RuntimeOptions, SolixCValue, VirtualMachine,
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
    let res = catch_unwind(|| Box::into_raw(Box::new(SolixCompiler { last_error: None })));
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

/// Compiles a Solix source string into an in-memory `.slxb` buffer.
///
/// # Safety
/// All non-null pointers must be valid for the duration of the call.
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

        let options = CompilationOptions::new()
            .with_target_kind(TargetKind::Executable)
            .with_strip_dead_code(false)
            .with_source(name_str, code_str);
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
        if !options.is_null() {
            // SAFETY: Caller guarantees `options` is valid when non-null.
            let opts_ref = unsafe { &*options };
            if opts_ref.abi_version != SOLIX_EMBED_ABI_VERSION
                || (opts_ref.struct_size as usize) < SOLIX_VM_OPTIONS_V1_SIZE
            {
                write_error_buffer(
                    err_buf,
                    err_cap,
                    "SolixVmOptions abi_version or struct_size mismatch",
                );
                return std::ptr::null_mut();
            }
            if opts_ref.heap_size > 0 {
                rt_opts = rt_opts.with_heap_size(opts_ref.heap_size as usize);
            }
            rt_opts.jit_mode = Some(match opts_ref.jit_mode {
                1 => JitMode::Tiered,
                2 => JitMode::Eager,
                _ => JitMode::Off,
            });
            rt_opts.cycle_collector = opts_ref.cycle_collector != 0;
            if let Some(entry) = c_str_to_str(opts_ref.entry_point)
                && !entry.is_empty()
            {
                rt_opts.entry_point = Some(entry.to_string());
            }
            let supplied_size = opts_ref.struct_size as usize;
            if supplied_size >= std::mem::size_of::<SolixVmOptions>() {
                match opts_ref.thread_mode {
                    1 => rt_opts = rt_opts.with_guest_thread_mode(ThreadMode::Os),
                    2 => rt_opts = rt_opts.with_guest_thread_mode(ThreadMode::Fiber),
                    _ => {}
                }
                match opts_ref.entry_thread_mode {
                    1 => rt_opts = rt_opts.with_entry_thread_mode(ThreadMode::Os),
                    2 => rt_opts = rt_opts.with_entry_thread_mode(ThreadMode::Fiber),
                    _ => {}
                }
                if opts_ref.instruction_budget > 0 {
                    rt_opts = rt_opts.with_instruction_budget(opts_ref.instruction_budget);
                }
                if opts_ref.rate_limit > 0 {
                    rt_opts = rt_opts.with_rate_limit(opts_ref.rate_limit);
                }
            }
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

        if !options.is_null() {
            // SAFETY: Caller guarantees `options` is valid when non-null.
            let opts_ref = unsafe { &*options };
            if opts_ref.abi_version != SOLIX_EMBED_ABI_VERSION
                || (opts_ref.struct_size as usize) < std::mem::size_of::<SolixCompileOptions>()
            {
                compiler_ref.last_error = Some(make_c_string_lossy(
                    "SolixCompileOptions abi_version or struct_size mismatch",
                ));
                return STATUS_ERR_INVALID_ARG;
            }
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
