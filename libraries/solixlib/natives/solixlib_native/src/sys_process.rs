//! Operating system environment and child process native functions.

use crate::{
    alloc_solix_chars, read_solix_chars, register_symbol_variants, NativeCFunctionPtr,
    RegisterNativeCallback, SolixCValue, SolixVmContext, SOLIX_VM_CONTEXT_MAGIC,
};
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex, RwLock};

struct ProcessHandleEntry {
    child_process: Option<Child>,
    exit_status: Option<i32>,
    standard_output: String,
    standard_error: String,
}

static NEXT_PROCESS_HANDLE: LazyLock<Mutex<i64>> = LazyLock::new(|| Mutex::new(1));
static PROCESS_TABLE: LazyLock<Mutex<HashMap<i64, ProcessHandleEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static VIRTUAL_ENV_OVERRIDES: LazyLock<RwLock<BTreeMap<String, String>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));

pub(crate) fn snapshot_virtual_env_overrides() -> Vec<(String, String)> {
    let guard = VIRTUAL_ENV_OVERRIDES
        .read()
        .unwrap_or_else(|poisoned_guard| poisoned_guard.into_inner());
    guard
        .iter()
        .map(|(env_key, env_value)| (env_key.clone(), env_value.clone()))
        .collect()
}

// --- Environment Natives ---

pub unsafe extern "C-unwind" fn env_native_get_env(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::null();
    }
    let key_address = unsafe { (*args.add(0)).as_ref() };
    let key_string = unsafe { read_solix_chars(vm_context, key_address) };
    let virtual_match = {
        let guard = VIRTUAL_ENV_OVERRIDES
            .read()
            .unwrap_or_else(|poisoned_guard| poisoned_guard.into_inner());
        guard.get(&key_string).cloned()
    };
    if let Some(value_string) = virtual_match {
        let allocated_address = unsafe { alloc_solix_chars(vm_context, &value_string) };
        SolixCValue::ref_val(allocated_address)
    } else if let Ok(value_string) = std::env::var(key_string) {
        let allocated_address = unsafe { alloc_solix_chars(vm_context, &value_string) };
        SolixCValue::ref_val(allocated_address)
    } else {
        SolixCValue::null()
    }
}

pub unsafe extern "C-unwind" fn env_native_set_env(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count >= 2 && !args.is_null() {
        let key_address = unsafe { (*args.add(0)).as_ref() };
        let value_address = unsafe { (*args.add(1)).as_ref() };
        let key_string = unsafe { read_solix_chars(vm_context, key_address) };
        let value_string = unsafe { read_solix_chars(vm_context, value_address) };
        if !key_string.is_empty() && !key_string.contains('\0') && !value_string.contains('\0') {
            let mut guard = VIRTUAL_ENV_OVERRIDES
                .write()
                .unwrap_or_else(|poisoned_guard| poisoned_guard.into_inner());
            guard.insert(key_string, value_string);
        }
    }
    SolixCValue::null()
}

pub unsafe extern "C-unwind" fn env_native_get_all_env(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let mut merged: BTreeMap<String, String> = std::env::vars().collect();
    for (env_key, env_value) in snapshot_virtual_env_overrides() {
        merged.insert(env_key, env_value);
    }
    let entries: Vec<String> = merged
        .into_iter()
        .map(|(env_key, env_value)| format!("{env_key}={env_value}"))
        .collect();
    let combined_env = entries.join("\0");
    let allocated_address = unsafe { alloc_solix_chars(vm_context, &combined_env) };
    SolixCValue::ref_val(allocated_address)
}

pub unsafe extern "C-unwind" fn env_native_get_args(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if vm_context.is_null() {
        return SolixCValue::null();
    }
    let cli_arguments: Vec<String> = std::env::args().collect();
    let context_ref = unsafe { &*(vm_context as *const SolixVmContext) };
    if context_ref.magic != SOLIX_VM_CONTEXT_MAGIC {
        return SolixCValue::null();
    }

    let array_length = cli_arguments.len() as u32;
    let array_address = unsafe { (context_ref.alloc_array)(context_ref.vm_ptr, array_length, 13) };
    for (arg_index, arg_text) in cli_arguments.iter().enumerate() {
        let string_address = unsafe { alloc_solix_chars(vm_context, arg_text) };
        unsafe {
            (context_ref.array_set_u64)(
                context_ref.vm_ptr,
                array_address,
                arg_index as u32,
                string_address as u64,
            );
        }
    }

    SolixCValue::ref_val(array_address)
}

pub unsafe extern "C-unwind" fn env_native_os_name(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let os_string = std::env::consts::OS;
    let allocated_address = unsafe { alloc_solix_chars(vm_context, os_string) };
    SolixCValue::ref_val(allocated_address)
}

pub unsafe extern "C-unwind" fn env_native_os_version(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let version_info = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|content| {
            content
                .lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                .map(|val| val.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH));
    let allocated_address = unsafe { alloc_solix_chars(vm_context, &version_info) };
    SolixCValue::ref_val(allocated_address)
}

pub unsafe extern "C-unwind" fn env_native_is_windows(
    _vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue::bool_val(cfg!(target_os = "windows"))
}

pub unsafe extern "C-unwind" fn env_native_is_linux(
    _vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue::bool_val(cfg!(target_os = "linux"))
}

pub unsafe extern "C-unwind" fn env_native_is_macos(
    _vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue::bool_val(cfg!(target_os = "macos"))
}

pub unsafe extern "C-unwind" fn env_native_processor_count(
    _vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let core_count = std::thread::available_parallelism()
        .map(|parallelism| parallelism.get() as i32)
        .unwrap_or(1);
    SolixCValue::i32_val(core_count)
}

pub unsafe extern "C-unwind" fn env_native_exit(
    _vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let exit_code = if arg_count > 0 && !args.is_null() {
        unsafe { (*args.add(0)).as_i32() }
    } else {
        0
    };
    std::process::exit(exit_code);
}

pub unsafe extern "C-unwind" fn env_native_pid(
    _vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue::i64_val(std::process::id() as i64)
}

pub unsafe extern "C-unwind" fn vm_native_get_metric(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::i64_val(0);
    }
    let metric_id = unsafe { (*args.add(0)).as_i32() as u32 };
    let metric_value = unsafe { crate::read_vm_metric(vm_context, metric_id) };
    SolixCValue::i64_val(metric_value as i64)
}

pub unsafe extern "C-unwind" fn vm_native_collect_cycles(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let collected_count = unsafe { crate::invoke_collect_cycles(vm_context) };
    SolixCValue::i64_val(collected_count as i64)
}

pub unsafe extern "C-unwind" fn vm_native_set_cycle_threshold(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::null();
    }
    let threshold = unsafe { (*args.add(0)).as_i32() as u32 };
    unsafe { crate::invoke_set_cycle_threshold(vm_context, threshold) };
    SolixCValue::null()
}

pub unsafe extern "C-unwind" fn env_native_is_slxpac(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let metric_value = unsafe { crate::read_vm_metric(vm_context, 36) };
    if metric_value == 1 {
        return SolixCValue::bool_val(true);
    }
    let is_slxpac = std::env::var("SOLIX_CONTAINER_KIND").as_deref() == Ok("slxpac");
    SolixCValue::bool_val(is_slxpac)
}

pub unsafe extern "C-unwind" fn env_native_is_slxarc(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let metric_value = unsafe { crate::read_vm_metric(vm_context, 37) };
    if metric_value == 1 {
        return SolixCValue::bool_val(true);
    }
    let is_slxarc = std::env::var("SOLIX_CONTAINER_KIND").as_deref() == Ok("slxarc");
    SolixCValue::bool_val(is_slxarc)
}

pub unsafe extern "C-unwind" fn env_native_get_container_kind(
    vm_context: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    let is_slxpac = unsafe { crate::read_vm_metric(vm_context, 36) } == 1;
    let is_slxarc = unsafe { crate::read_vm_metric(vm_context, 37) } == 1;
    let is_slxb = unsafe { crate::read_vm_metric(vm_context, 38) } == 1;
    let kind = if is_slxpac {
        "slxpac"
    } else if is_slxarc {
        "slxarc"
    } else if is_slxb {
        "slxb"
    } else if let Ok(kind_str) = std::env::var("SOLIX_CONTAINER_KIND") {
        return SolixCValue::ref_val(unsafe { alloc_solix_chars(vm_context, &kind_str) });
    } else {
        "source"
    };
    SolixCValue::ref_val(unsafe { alloc_solix_chars(vm_context, kind) })
}

// --- Process Natives ---

pub unsafe extern "C-unwind" fn process_native_start(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count < 2 || args.is_null() {
        return SolixCValue::i64_val(-1);
    }
    let command_address = unsafe { (*args.add(0)).as_ref() };
    let arguments_address = unsafe { (*args.add(1)).as_ref() };

    let command_string = unsafe { read_solix_chars(vm_context, command_address) };
    let mut command_runner = Command::new(&command_string);

    if arguments_address != 0 && !vm_context.is_null() {
        let args_str = unsafe { read_solix_chars(vm_context, arguments_address) };
        if !args_str.is_empty() {
            if args_str.contains('\0') {
                for arg_part in args_str.split('\0') {
                    command_runner.arg(arg_part);
                }
            } else {
                for arg_part in args_str.split('\t') {
                    if !arg_part.is_empty() {
                        command_runner.arg(arg_part);
                    }
                }
            }
        }
    }

    command_runner.stdout(Stdio::piped());
    command_runner.stderr(Stdio::piped());
    for (env_key, env_value) in snapshot_virtual_env_overrides() {
        command_runner.env(env_key, env_value);
    }

    match command_runner.spawn() {
        Ok(spawned_child) => {
            let mut next_handle_guard = crate::lock_poison_safe(&NEXT_PROCESS_HANDLE);
            let assigned_handle = *next_handle_guard;
            *next_handle_guard += 1;

            let process_entry = ProcessHandleEntry {
                child_process: Some(spawned_child),
                exit_status: None,
                standard_output: String::new(),
                standard_error: String::new(),
            };

            crate::lock_poison_safe(&PROCESS_TABLE).insert(assigned_handle, process_entry);
            SolixCValue::i64_val(assigned_handle)
        }
        Err(_) => SolixCValue::i64_val(-1),
    }
}

pub unsafe extern "C-unwind" fn process_native_wait_for_exit(
    _vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::i32_val(-1);
    }
    let process_handle = unsafe { (*args.add(0)).as_i64() };
    let taken_child = {
        let mut process_table_guard = crate::lock_poison_safe(&PROCESS_TABLE);
        if let Some(entry) = process_table_guard.get_mut(&process_handle) {
            if let Some(child) = entry.child_process.take() {
                Some(child)
            } else if let Some(cached_status) = entry.exit_status {
                return SolixCValue::i32_val(cached_status);
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some(child) = taken_child {
        if let Ok(process_output) = child.wait_with_output() {
            let exit_code =
                process_output
                    .status
                    .code()
                    .unwrap_or(if process_output.status.success() {
                        0
                    } else {
                        1
                    });
            let stdout_str = String::from_utf8_lossy(&process_output.stdout).to_string();
            let stderr_str = String::from_utf8_lossy(&process_output.stderr).to_string();
            let mut process_table_guard = crate::lock_poison_safe(&PROCESS_TABLE);
            if let Some(entry) = process_table_guard.get_mut(&process_handle) {
                entry.exit_status = Some(exit_code);
                entry.standard_output = stdout_str;
                entry.standard_error = stderr_str;
            }
            return SolixCValue::i32_val(exit_code);
        }
    }
    SolixCValue::i32_val(-1)
}

pub unsafe extern "C-unwind" fn process_native_get_stdout(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::null();
    }
    let process_handle = unsafe { (*args.add(0)).as_i64() };
    let process_table_guard = crate::lock_poison_safe(&PROCESS_TABLE);
    if let Some(entry) = process_table_guard.get(&process_handle) {
        let allocated_address = unsafe { alloc_solix_chars(vm_context, &entry.standard_output) };
        SolixCValue::ref_val(allocated_address)
    } else {
        SolixCValue::null()
    }
}

pub unsafe extern "C-unwind" fn process_native_get_stderr(
    vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::null();
    }
    let process_handle = unsafe { (*args.add(0)).as_i64() };
    let process_table_guard = crate::lock_poison_safe(&PROCESS_TABLE);
    if let Some(entry) = process_table_guard.get(&process_handle) {
        let allocated_address = unsafe { alloc_solix_chars(vm_context, &entry.standard_error) };
        SolixCValue::ref_val(allocated_address)
    } else {
        SolixCValue::null()
    }
}

pub unsafe extern "C-unwind" fn process_native_kill(
    _vm_context: *mut c_void,
    args: *const SolixCValue,
    arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    if arg_count == 0 || args.is_null() {
        return SolixCValue::bool_val(false);
    }
    let process_handle = unsafe { (*args.add(0)).as_i64() };
    let taken_child = {
        let mut process_table_guard = crate::lock_poison_safe(&PROCESS_TABLE);
        process_table_guard
            .remove(&process_handle)
            .and_then(|mut entry| entry.child_process.take())
    };
    if let Some(mut child) = taken_child {
        let kill_success = child.kill().is_ok();
        let _ = child.wait();
        return SolixCValue::bool_val(kill_success);
    }
    SolixCValue::bool_val(false)
}

pub unsafe fn register_sys_process_natives(
    collector: *mut c_void,
    callback: RegisterNativeCallback,
) {
    let env_mappings: &[(&[&str], NativeCFunctionPtr)] = &[
        (
            &[
                "Environment_native_get_env",
                "solix_system_Environment_native_get_env",
                "Environment::native_get_env",
            ],
            env_native_get_env,
        ),
        (
            &[
                "Environment_native_set_env",
                "solix_system_Environment_native_set_env",
                "Environment::native_set_env",
            ],
            env_native_set_env,
        ),
        (
            &[
                "Environment_native_get_all_env",
                "solix_system_Environment_native_get_all_env",
                "Environment::native_get_all_env",
            ],
            env_native_get_all_env,
        ),
        (
            &[
                "Environment_native_get_args",
                "solix_system_Environment_native_get_args",
                "Environment::native_get_args",
            ],
            env_native_get_args,
        ),
        (
            &[
                "Environment_native_os_name",
                "solix_system_Environment_native_os_name",
                "Environment::native_os_name",
            ],
            env_native_os_name,
        ),
        (
            &[
                "Environment_native_os_version",
                "solix_system_Environment_native_os_version",
                "Environment::native_os_version",
            ],
            env_native_os_version,
        ),
        (
            &[
                "Environment_native_is_windows",
                "solix_system_Environment_native_is_windows",
                "Environment::native_is_windows",
            ],
            env_native_is_windows,
        ),
        (
            &[
                "Environment_native_is_linux",
                "solix_system_Environment_native_is_linux",
                "Environment::native_is_linux",
            ],
            env_native_is_linux,
        ),
        (
            &[
                "Environment_native_is_macos",
                "solix_system_Environment_native_is_macos",
                "Environment::native_is_macos",
            ],
            env_native_is_macos,
        ),
        (
            &[
                "Environment_native_processor_count",
                "solix_system_Environment_native_processor_count",
                "Environment::native_processor_count",
            ],
            env_native_processor_count,
        ),
        (
            &[
                "Environment_native_exit",
                "solix_system_Environment_native_exit",
                "Environment::native_exit",
            ],
            env_native_exit,
        ),
        (
            &[
                "Environment_native_pid",
                "solix_system_Environment_native_pid",
                "Environment::native_pid",
            ],
            env_native_pid,
        ),
        (
            &[
                "Environment_native_is_slxpac",
                "solix_system_Environment_native_is_slxpac",
                "Environment::native_is_slxpac",
            ],
            env_native_is_slxpac,
        ),
        (
            &[
                "Environment_native_is_slxarc",
                "solix_system_Environment_native_is_slxarc",
                "Environment::native_is_slxarc",
            ],
            env_native_is_slxarc,
        ),
        (
            &[
                "Environment_native_get_container_kind",
                "solix_system_Environment_native_get_container_kind",
                "Environment::native_get_container_kind",
            ],
            env_native_get_container_kind,
        ),
    ];

    for (variants, func) in env_mappings {
        unsafe { register_symbol_variants(collector, callback, variants, *func) };
    }

    let vm_mappings: &[(&[&str], NativeCFunctionPtr)] = &[
        (
            &[
                "Vm_native_get_metric",
                "solix_system_Vm_native_get_metric",
                "Vm::native_get_metric",
            ],
            vm_native_get_metric,
        ),
        (
            &[
                "Vm_native_collect_cycles",
                "solix_system_Vm_native_collect_cycles",
                "Vm::native_collect_cycles",
            ],
            vm_native_collect_cycles,
        ),
        (
            &[
                "Vm_native_set_cycle_threshold",
                "solix_system_Vm_native_set_cycle_threshold",
                "Vm::native_set_cycle_threshold",
            ],
            vm_native_set_cycle_threshold,
        ),
    ];

    for (variants, func) in vm_mappings {
        unsafe { register_symbol_variants(collector, callback, variants, *func) };
    }

    let process_mappings: &[(&[&str], NativeCFunctionPtr)] = &[
        (
            &[
                "Process_native_start",
                "solix_system_Process_native_start",
                "Process::native_start",
            ],
            process_native_start,
        ),
        (
            &[
                "Process_native_wait_for_exit",
                "solix_system_Process_native_wait_for_exit",
                "Process::native_wait_for_exit",
            ],
            process_native_wait_for_exit,
        ),
        (
            &[
                "Process_native_get_stdout",
                "solix_system_Process_native_get_stdout",
                "Process::native_get_stdout",
            ],
            process_native_get_stdout,
        ),
        (
            &[
                "Process_native_get_stderr",
                "solix_system_Process_native_get_stderr",
                "Process::native_get_stderr",
            ],
            process_native_get_stderr,
        ),
        (
            &[
                "Process_native_kill",
                "solix_system_Process_native_kill",
                "Process::native_kill",
            ],
            process_native_kill,
        ),
    ];

    for (variants, func) in process_mappings {
        unsafe { register_symbol_variants(collector, callback, variants, *func) };
    }
}
