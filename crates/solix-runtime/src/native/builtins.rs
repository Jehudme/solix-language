//! Core language built-in functions: print, println, assert, clock.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::native::registry::{NativeRegistry, UnboxedAbiType, UnboxedNativeSignature};
use crate::register_c_builtin;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use std::time::{SystemTime, UNIX_EPOCH};

/// Registers all standard built-in functions into the target `NativeRegistry`.
pub fn register_all_builtins(registry: &mut NativeRegistry) {
    register_c_builtin!(registry, "print", builtin_print);
    register_c_builtin!(registry, "println", builtin_println);
    register_c_builtin!(registry, "Console::print", builtin_print);
    register_c_builtin!(registry, "Console::println", builtin_println);
    register_c_builtin!(registry, "assert", builtin_assert);
    register_c_builtin!(registry, "clock", builtin_clock);
    register_c_builtin!(registry, "now", builtin_clock);
    register_c_builtin!(registry, "__builtin_str_concat", builtin_str_concat);

    let clock_sig =
        UnboxedNativeSignature::new(Vec::new(), UnboxedAbiType::I64).with_uniform_c_abi(false);
    registry.register_unboxed_c(
        "clock",
        unboxed_clock as *const () as *const u8,
        clock_sig.clone(),
    );
    registry.register_unboxed_c("now", unboxed_clock as *const () as *const u8, clock_sig);
    registry.register_unboxed_c(
        "__builtin_str_concat",
        unboxed_str_concat as *const () as *const u8,
        UnboxedNativeSignature::new(
            vec![UnboxedAbiType::Ref, UnboxedAbiType::Ref],
            UnboxedAbiType::Ref,
        )
        .with_uniform_c_abi(false),
    );

    crate::native::thread_builtins::register_thread_builtins(registry);
    crate::native::sync_builtins::register_sync_builtins(registry);
}

unsafe extern "C" fn unboxed_str_concat(
    vm_ctx: *mut std::ffi::c_void,
    _this_ref: u32,
    lhs_ref: u32,
    rhs_ref: u32,
) -> u32 {
    let Some(mut vm) = (unsafe { crate::native::ffi::resolve_vm(vm_ctx) }) else {
        return 0;
    };
    let lhs_val = if lhs_ref == 0 {
        Value::Null
    } else {
        Value::Ref(lhs_ref)
    };
    let rhs_val = if rhs_ref == 0 {
        Value::Null
    } else {
        Value::Ref(rhs_ref)
    };
    match builtin_str_concat(&mut vm, &[lhs_val, rhs_val]) {
        Ok(Value::Ref(addr)) => addr,
        _ => 0,
    }
}

unsafe extern "C" fn unboxed_clock(_vm_ctx: *mut std::ffi::c_void, _this_ref: u32) -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_millis() as i64)
}

fn format_vm_value(vm: &VirtualMachine, val: &Value) -> String {
    match val {
        Value::Ref(addr) if *addr > 0 => {
            if let Ok(header) = vm.heap.read_header(*addr) {
                if header.tag == crate::memory::BlockTag::String {
                    return vm
                        .heap
                        .read_string(*addr)
                        .unwrap_or_else(|_| format!("{val}"));
                }
                if (header.tag == crate::memory::BlockTag::Object
                    || header.tag == crate::memory::BlockTag::ObjectPod)
                    && let Ok(vtable_id) = vm.heap.read_u32(*addr)
                    && let Some(class_def) = vm.context.get_class_by_vtable_id(vtable_id)
                    && class_def.symbol.ends_with("String")
                    && let Ok(raw_field) = vm.heap.read_u64(*addr + 8)
                {
                    let inner_val = Value::from_raw_u64(raw_field);
                    if let Value::Ref(str_addr) = inner_val
                        && str_addr > 0
                        && let Ok(str_header) = vm.heap.read_header(str_addr)
                        && str_header.tag == crate::memory::BlockTag::String
                    {
                        return vm
                            .heap
                            .read_string(str_addr)
                            .unwrap_or_else(|_| format!("{val}"));
                    }
                }
                format!("{val} (tag={})", header.tag)
            } else {
                format!("{val}")
            }
        }
        _ => format!("{val}"),
    }
}

/// Standard print builtin: prints values without trailing newline.
pub fn builtin_print(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mut parts = Vec::new();
    for arg in args {
        parts.push(format_vm_value(vm, arg));
    }
    let text = parts.join(" ");
    if vm.heap.is_multithreaded() {
        let _out_guard = vm
            .thread_manager
            .shared_stdout_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(sink_handler) = &vm.output_sink {
            (sink_handler.0)(&text, false);
        } else {
            print!("{text}");
        }
        vm.thread_manager.record_stdout(text, true);
    } else {
        if let Some(sink_handler) = &vm.output_sink {
            (sink_handler.0)(&text, false);
        } else {
            print!("{text}");
        }
        if let Some(last) = vm.stdout.last_mut() {
            last.push_str(&text);
        } else {
            vm.stdout.push(text);
        }
    }
    Ok(Value::Null)
}

/// Standard println builtin: prints values followed by newline.
pub fn builtin_println(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mut parts = Vec::new();
    for arg in args {
        parts.push(format_vm_value(vm, arg));
    }
    let line = parts.join(" ");
    if vm.heap.is_multithreaded() {
        let _out_guard = vm
            .thread_manager
            .shared_stdout_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(sink_handler) = &vm.output_sink {
            (sink_handler.0)(&line, true);
        } else {
            println!("{line}");
        }
        vm.thread_manager.record_stdout(line, false);
    } else {
        if let Some(sink_handler) = &vm.output_sink {
            (sink_handler.0)(&line, true);
        } else {
            println!("{line}");
        }
        vm.stdout.push(line);
    }
    Ok(Value::Null)
}

/// Standard assert builtin: raises `AssertionFailed` if condition is falsy.
pub fn builtin_assert(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let cond = args.first().is_some_and(Value::is_truthy);
    if !cond {
        let msg = if args.len() > 1 {
            format_vm_value(vm, &args[1])
        } else {
            "assertion failed in guest VM".to_string()
        };
        return Err(RuntimeError::AssertionFailed { message: msg });
    }
    Ok(Value::Null)
}

/// Standard clock builtin: returns milliseconds elapsed since the Unix epoch.
pub fn builtin_clock(_vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| RuntimeError::NativeFunctionError {
            name: "clock".to_string(),
            reason: format!("{error}"),
        })?;
    Ok(Value::I64(now.as_millis() as i64))
}

/// Built-in string concatenation helper: concatenates two VM values into a new string.
pub fn builtin_str_concat(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let first_text = args
        .first()
        .map(|first_arg| format_vm_value(vm, first_arg))
        .unwrap_or_default();
    let second_text = args
        .get(1)
        .map(|second_arg| format_vm_value(vm, second_arg))
        .unwrap_or_default();
    let concatenated = format!("{first_text}{second_text}");
    let string_bytes = concatenated.as_bytes();
    let allocated_address = vm
        .heap
        .allocate(string_bytes.len(), crate::memory::BlockTag::String)?;
    vm.heap.write_bytes(allocated_address, string_bytes)?;
    Ok(Value::Ref(allocated_address))
}
