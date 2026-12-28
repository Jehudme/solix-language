//! Built-in native implementations for `Atomic<T>`, `Mutex<T>`, `ReadLock<T>`,
//! `WriteLock<T>`, and `ConditionVariable` in `solix.core`.

use crate::exceptions::RuntimeError;
use crate::memory::shared_buffer::SharedHeapBuffer;
use crate::native::registry::NativeRegistry;
use crate::native::thread_builtins::check_current_safepoint_for_blocking;
use crate::register_c_builtin;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::thread::ThreadState;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const ATOMIC_LOCK_OFFSET: usize = 8;
const ATOMIC_VALUE_OFFSET: usize = 16;

const MUTEX_STATE_OFFSET: usize = 8;
const MUTEX_OWNER_OFFSET: usize = 16;
const MUTEX_QUEUE_OFFSET: usize = 24;
const MUTEX_VALUE_OFFSET: usize = 32;

const GUARD_MUTEX_OFFSET: usize = 8;
const GUARD_LOCKED_OFFSET: usize = 16;

const WRITER_BIT: u32 = 0x8000_0000;
const WAITER_BIT: u32 = 0x4000_0000;
const POISON_BIT: u32 = 0x2000_0000;
const READER_MASK: u32 = 0x1FFF_FFFF;

const WAIT_SLICE: Duration = Duration::from_millis(5);

/// Registers all `Atomic`, `Mutex`, and `ConditionVariable` native built-ins.
pub fn register_sync_builtins(registry: &mut NativeRegistry) {
    register_c_builtin!(registry, "Atomic::native_load", atomic_load);
    register_c_builtin!(registry, "Atomic::native_store", atomic_store);
    register_c_builtin!(registry, "Atomic::native_exchange", atomic_exchange);
    register_c_builtin!(
        registry,
        "Atomic::native_compare_exchange",
        atomic_compare_exchange
    );
    register_c_builtin!(registry, "Atomic::native_fetch_add", atomic_fetch_add);
    register_c_builtin!(registry, "Atomic::native_fetch_sub", atomic_fetch_sub);
    register_c_builtin!(registry, "Atomic::native_fetch_and", atomic_fetch_and);
    register_c_builtin!(registry, "Atomic::native_fetch_or", atomic_fetch_or);
    register_c_builtin!(registry, "Atomic::native_fetch_xor", atomic_fetch_xor);
    register_c_builtin!(registry, "Atomic::native_destroy", atomic_destroy);

    register_c_builtin!(registry, "Mutex::native_read_lock", mutex_read_lock);
    register_c_builtin!(registry, "Mutex::native_try_read_lock", mutex_try_read_lock);
    register_c_builtin!(
        registry,
        "Mutex::native_try_read_lock_for",
        mutex_try_read_lock_for
    );
    register_c_builtin!(registry, "ReadLock::native_read_unlock", mutex_read_unlock);
    register_c_builtin!(registry, "Mutex::native_write_lock", mutex_write_lock);
    register_c_builtin!(
        registry,
        "Mutex::native_try_write_lock",
        mutex_try_write_lock
    );
    register_c_builtin!(
        registry,
        "Mutex::native_try_write_lock_for",
        mutex_try_write_lock_for
    );
    register_c_builtin!(
        registry,
        "WriteLock::native_write_unlock",
        mutex_write_unlock
    );
    register_c_builtin!(registry, "Mutex::native_is_poisoned", mutex_is_poisoned);
    register_c_builtin!(registry, "Mutex::native_clear_poison", mutex_clear_poison);
    register_c_builtin!(registry, "Mutex::native_destroy", mutex_destroy);
    register_c_builtin!(registry, "ReadLock::native_read_value", mutex_read_value);
    register_c_builtin!(registry, "WriteLock::native_read_value", mutex_read_value);
    register_c_builtin!(registry, "WriteLock::native_write_value", mutex_write_value);

    register_c_builtin!(registry, "ConditionVariable::native_create", condvar_create);
    register_c_builtin!(
        registry,
        "ConditionVariable::native_destroy",
        condvar_destroy
    );
    register_c_builtin!(registry, "WriteLock::native_wait", condvar_wait);
    register_c_builtin!(registry, "WriteLock::native_wait_for", condvar_wait_for);
    register_c_builtin!(
        registry,
        "ConditionVariable::native_notify_one",
        condvar_notify_one
    );
    register_c_builtin!(
        registry,
        "ConditionVariable::native_notify_all",
        condvar_notify_all
    );
}

#[derive(Clone, Copy)]
enum FieldRepr {
    Int8,
    UInt8,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Float32,
    Float64,
    Bool,
    Ref,
}

fn resolve_field_repr(
    vm: &VirtualMachine,
    obj_addr: u32,
    field_offset: usize,
) -> Result<FieldRepr, RuntimeError> {
    let vtable_id = vm.heap.read_u32(obj_addr)?;
    let class_entry = vm
        .context
        .get_class_by_vtable_id(vtable_id)
        .ok_or_else(|| RuntimeError::InvalidCast {
            from: format!("vtable {vtable_id}"),
            to: "sync primitive".to_string(),
        })?;
    if class_entry.reference_field_offsets.contains(&field_offset) {
        return Ok(FieldRepr::Ref);
    }
    let tag = class_entry.get_field_type(field_offset).unwrap_or(7);
    let repr = match tag {
        1 => FieldRepr::Int8,
        2 => FieldRepr::UInt8,
        3 => FieldRepr::Int16,
        4 => FieldRepr::UInt16,
        5 => FieldRepr::Int32,
        6 => FieldRepr::UInt32,
        7 => FieldRepr::Int64,
        8 => FieldRepr::UInt64,
        9 => FieldRepr::Float32,
        10 => FieldRepr::Float64,
        11 => FieldRepr::Bool,
        _ => FieldRepr::Ref,
    };
    Ok(repr)
}

fn invalid_operand(operation: &'static str, reason: impl Into<String>) -> RuntimeError {
    RuntimeError::InvalidOperand {
        operation,
        reason: reason.into(),
    }
}

fn require_obj_addr(
    args: &[Value],
    index: usize,
    label: &'static str,
) -> Result<u32, RuntimeError> {
    match args.get(index) {
        Some(Value::Ref(addr)) if *addr != 0 => Ok(*addr),
        Some(Value::Null) | None => Err(RuntimeError::NullReferenceAccess),
        Some(other) => Err(invalid_operand(
            label,
            format!("{label} expected object reference, got {other:?}"),
        )),
    }
}

fn encode_value_bits(repr: FieldRepr, val: &Value) -> Result<u64, RuntimeError> {
    match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 | FieldRepr::Int16 | FieldRepr::UInt16 => {
            Ok(val.as_i64()? as u64)
        }
        FieldRepr::Int32 | FieldRepr::UInt32 => Ok((val.as_i64()? as u32) as u64),
        FieldRepr::Int64 | FieldRepr::UInt64 => Ok(val.as_i64()? as u64),
        FieldRepr::Float32 => Ok((val.as_f64()? as f32).to_bits() as u64),
        FieldRepr::Float64 => Ok(val.as_f64()?.to_bits()),
        FieldRepr::Bool => match val {
            Value::Bool(flag) => Ok(u64::from(*flag)),
            Value::I32(int_val) => Ok(u64::from(*int_val != 0)),
            Value::I64(int_val) => Ok(u64::from(*int_val != 0)),
            other => Err(invalid_operand(
                "sync_encode",
                format!("Expected bool, got {other:?}"),
            )),
        },
        FieldRepr::Ref => match val {
            Value::Null => Ok(Value::Null.to_raw_u64()),
            Value::Ref(addr) => Ok(Value::Ref(*addr).to_raw_u64()),
            other => Err(invalid_operand(
                "sync_encode",
                format!("Expected reference or null, got {other:?}"),
            )),
        },
    }
}

fn decode_value_bits(repr: FieldRepr, bits: u64) -> Value {
    match repr {
        FieldRepr::Int8 => Value::I32((bits as u8 as i8) as i32),
        FieldRepr::UInt8 => Value::I32((bits as u8) as i32),
        FieldRepr::Int16 => Value::I32((bits as u16 as i16) as i32),
        FieldRepr::UInt16 => Value::I32((bits as u16) as i32),
        FieldRepr::Int32 | FieldRepr::UInt32 => Value::I32(bits as i32),
        FieldRepr::Int64 | FieldRepr::UInt64 => Value::I64(bits as i64),
        FieldRepr::Float32 => Value::F64(f64::from(f32::from_bits(bits as u32))),
        FieldRepr::Float64 => Value::F64(f64::from_bits(bits)),
        FieldRepr::Bool => Value::Bool(bits != 0),
        FieldRepr::Ref => {
            let addr = (bits & 0xFFFF_FFFF) as u32;
            if addr == 0 {
                Value::Null
            } else {
                Value::Ref(addr)
            }
        }
    }
}

fn acquire_spin_lock(buffer: &SharedHeapBuffer, lock_offset: usize) -> Result<(), RuntimeError> {
    let lock_atomic = buffer.atomic_u32_ref(lock_offset)?;
    let mut spin_count: u32 = 0;
    loop {
        if lock_atomic
            .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            return Ok(());
        }
        spin_count = spin_count.wrapping_add(1);
        if spin_count < 64 {
            std::hint::spin_loop();
        } else {
            std::thread::yield_now();
        }
    }
}

fn release_spin_lock(buffer: &SharedHeapBuffer, lock_offset: usize) -> Result<(), RuntimeError> {
    let lock_atomic = buffer.atomic_u32_ref(lock_offset)?;
    lock_atomic.store(0, Ordering::Release);
    Ok(())
}

fn atomic_load_primitive(
    buffer: &SharedHeapBuffer,
    abs_offset: usize,
    repr: FieldRepr,
) -> Result<u64, RuntimeError> {
    let bits = match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 | FieldRepr::Bool => {
            u64::from(buffer.atomic_u8_ref(abs_offset)?.load(Ordering::SeqCst))
        }
        FieldRepr::Int16 | FieldRepr::UInt16 => {
            u64::from(buffer.atomic_u16_ref(abs_offset)?.load(Ordering::SeqCst))
        }
        FieldRepr::Int32 | FieldRepr::UInt32 | FieldRepr::Float32 => {
            u64::from(buffer.atomic_u32_ref(abs_offset)?.load(Ordering::SeqCst))
        }
        FieldRepr::Int64 | FieldRepr::UInt64 | FieldRepr::Float64 | FieldRepr::Ref => {
            buffer.atomic_u64_ref(abs_offset)?.load(Ordering::SeqCst)
        }
    };
    Ok(bits)
}

fn atomic_store_primitive(
    buffer: &SharedHeapBuffer,
    abs_offset: usize,
    repr: FieldRepr,
    bits: u64,
) -> Result<(), RuntimeError> {
    match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 | FieldRepr::Bool => {
            buffer
                .atomic_u8_ref(abs_offset)?
                .store(bits as u8, Ordering::SeqCst);
        }
        FieldRepr::Int16 | FieldRepr::UInt16 => {
            buffer
                .atomic_u16_ref(abs_offset)?
                .store(bits as u16, Ordering::SeqCst);
        }
        FieldRepr::Int32 | FieldRepr::UInt32 | FieldRepr::Float32 => {
            buffer
                .atomic_u32_ref(abs_offset)?
                .store(bits as u32, Ordering::SeqCst);
        }
        FieldRepr::Int64 | FieldRepr::UInt64 | FieldRepr::Float64 | FieldRepr::Ref => {
            buffer
                .atomic_u64_ref(abs_offset)?
                .store(bits, Ordering::SeqCst);
        }
    }
    Ok(())
}

fn atomic_exchange_primitive(
    buffer: &SharedHeapBuffer,
    abs_offset: usize,
    repr: FieldRepr,
    bits: u64,
) -> Result<u64, RuntimeError> {
    let prev = match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 | FieldRepr::Bool => u64::from(
            buffer
                .atomic_u8_ref(abs_offset)?
                .swap(bits as u8, Ordering::SeqCst),
        ),
        FieldRepr::Int16 | FieldRepr::UInt16 => u64::from(
            buffer
                .atomic_u16_ref(abs_offset)?
                .swap(bits as u16, Ordering::SeqCst),
        ),
        FieldRepr::Int32 | FieldRepr::UInt32 | FieldRepr::Float32 => u64::from(
            buffer
                .atomic_u32_ref(abs_offset)?
                .swap(bits as u32, Ordering::SeqCst),
        ),
        FieldRepr::Int64 | FieldRepr::UInt64 | FieldRepr::Float64 | FieldRepr::Ref => buffer
            .atomic_u64_ref(abs_offset)?
            .swap(bits, Ordering::SeqCst),
    };
    Ok(prev)
}

fn atomic_cas_primitive(
    buffer: &SharedHeapBuffer,
    abs_offset: usize,
    repr: FieldRepr,
    expected_bits: u64,
    desired_bits: u64,
) -> Result<bool, RuntimeError> {
    let swapped = match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 | FieldRepr::Bool => buffer
            .atomic_u8_ref(abs_offset)?
            .compare_exchange(
                expected_bits as u8,
                desired_bits as u8,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok(),
        FieldRepr::Int16 | FieldRepr::UInt16 => buffer
            .atomic_u16_ref(abs_offset)?
            .compare_exchange(
                expected_bits as u16,
                desired_bits as u16,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok(),
        FieldRepr::Int32 | FieldRepr::UInt32 | FieldRepr::Float32 => buffer
            .atomic_u32_ref(abs_offset)?
            .compare_exchange(
                expected_bits as u32,
                desired_bits as u32,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok(),
        FieldRepr::Int64 | FieldRepr::UInt64 | FieldRepr::Float64 | FieldRepr::Ref => buffer
            .atomic_u64_ref(abs_offset)?
            .compare_exchange(
                expected_bits,
                desired_bits,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok(),
    };
    Ok(swapped)
}

/// RAII guard for per-object atomic spinlocks so early error returns always release the lock.
struct SpinLockGuard<'a> {
    buffer: &'a SharedHeapBuffer,
    lock_offset: usize,
}

impl<'a> SpinLockGuard<'a> {
    fn acquire(buffer: &'a SharedHeapBuffer, lock_offset: usize) -> Result<Self, RuntimeError> {
        acquire_spin_lock(buffer, lock_offset)?;
        Ok(Self {
            buffer,
            lock_offset,
        })
    }
}

impl Drop for SpinLockGuard<'_> {
    fn drop(&mut self) {
        let _ = release_spin_lock(self.buffer, self.lock_offset);
    }
}

fn atomic_load(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_load")?;
    let repr = resolve_field_repr(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    let abs_offset = obj_addr as usize + ATOMIC_VALUE_OFFSET;
    if matches!(repr, FieldRepr::Ref) {
        let lock_offset = obj_addr as usize + ATOMIC_LOCK_OFFSET;
        let _guard = SpinLockGuard::acquire(&vm.heap.buffer, lock_offset)?;
        let raw_bits = vm
            .heap
            .buffer
            .atomic_u64_ref(abs_offset)?
            .load(Ordering::Relaxed);
        let child_addr = (raw_bits & 0xFFFF_FFFF) as u32;
        if child_addr != 0 {
            vm.heap.buffer.atomic_inc_ref(child_addr)?;
        }
        return Ok(if child_addr == 0 {
            Value::Null
        } else {
            Value::Ref(child_addr)
        });
    }
    let bits = atomic_load_primitive(&vm.heap.buffer, abs_offset, repr)?;
    Ok(decode_value_bits(repr, bits))
}

fn atomic_store(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_store")?;
    let desired = args
        .get(1)
        .ok_or_else(|| invalid_operand("Atomic::native_store", "missing value argument"))?;
    let repr = resolve_field_repr(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    let abs_offset = obj_addr as usize + ATOMIC_VALUE_OFFSET;
    let desired_bits = encode_value_bits(repr, desired)?;
    if matches!(repr, FieldRepr::Ref) {
        let new_addr = (desired_bits & 0xFFFF_FFFF) as u32;
        if new_addr != 0 {
            vm.heap.buffer.atomic_inc_ref(new_addr)?;
        }
        let lock_offset = obj_addr as usize + ATOMIC_LOCK_OFFSET;
        let old_bits = {
            let _guard = SpinLockGuard::acquire(&vm.heap.buffer, lock_offset)?;
            vm.heap
                .buffer
                .atomic_u64_ref(abs_offset)?
                .swap(desired_bits, Ordering::Relaxed)
        };
        let old_addr = (old_bits & 0xFFFF_FFFF) as u32;
        if old_addr != 0 {
            vm.release_reference_cold(old_addr)
                .map_err(|trap| trap.into_runtime_error())?;
        }
        return Ok(Value::Null);
    }
    atomic_store_primitive(&vm.heap.buffer, abs_offset, repr, desired_bits)?;
    Ok(Value::Null)
}

fn atomic_exchange(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_exchange")?;
    let desired = args
        .get(1)
        .ok_or_else(|| invalid_operand("Atomic::native_exchange", "missing value argument"))?;
    let repr = resolve_field_repr(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    let abs_offset = obj_addr as usize + ATOMIC_VALUE_OFFSET;
    let desired_bits = encode_value_bits(repr, desired)?;
    if matches!(repr, FieldRepr::Ref) {
        let new_addr = (desired_bits & 0xFFFF_FFFF) as u32;
        if new_addr != 0 {
            vm.heap.buffer.atomic_inc_ref(new_addr)?;
        }
        let lock_offset = obj_addr as usize + ATOMIC_LOCK_OFFSET;
        let old_bits = {
            let _guard = SpinLockGuard::acquire(&vm.heap.buffer, lock_offset)?;
            vm.heap
                .buffer
                .atomic_u64_ref(abs_offset)?
                .swap(desired_bits, Ordering::Relaxed)
        };
        let old_addr = (old_bits & 0xFFFF_FFFF) as u32;
        // Ownership of `old_addr`'s stored reference transfers directly to the returned `Value`.
        return Ok(if old_addr == 0 {
            Value::Null
        } else {
            Value::Ref(old_addr)
        });
    }
    let prev_bits = atomic_exchange_primitive(&vm.heap.buffer, abs_offset, repr, desired_bits)?;
    Ok(decode_value_bits(repr, prev_bits))
}

fn atomic_compare_exchange(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_compare_exchange")?;
    let expected = args.get(1).ok_or_else(|| {
        invalid_operand(
            "Atomic::native_compare_exchange",
            "missing expected argument",
        )
    })?;
    let desired = args.get(2).ok_or_else(|| {
        invalid_operand(
            "Atomic::native_compare_exchange",
            "missing desired argument",
        )
    })?;
    let repr = resolve_field_repr(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    let abs_offset = obj_addr as usize + ATOMIC_VALUE_OFFSET;
    let expected_bits = encode_value_bits(repr, expected)?;
    let desired_bits = encode_value_bits(repr, desired)?;
    if matches!(repr, FieldRepr::Ref) {
        let new_addr = (desired_bits & 0xFFFF_FFFF) as u32;
        let lock_offset = obj_addr as usize + ATOMIC_LOCK_OFFSET;
        let _guard = SpinLockGuard::acquire(&vm.heap.buffer, lock_offset)?;
        let slot = vm.heap.buffer.atomic_u64_ref(abs_offset)?;
        let current_bits = slot.load(Ordering::Relaxed);
        let matched = (current_bits & 0xFFFF_FFFF) == (expected_bits & 0xFFFF_FFFF);
        if matched {
            if new_addr != 0 {
                vm.heap.buffer.atomic_inc_ref(new_addr)?;
            }
            slot.store(desired_bits, Ordering::Relaxed);
        }
        drop(_guard);
        if matched {
            let old_addr = (current_bits & 0xFFFF_FFFF) as u32;
            if old_addr != 0 {
                vm.release_reference_cold(old_addr)
                    .map_err(|trap| trap.into_runtime_error())?;
            }
        }
        return Ok(Value::Bool(matched));
    }
    let swapped = atomic_cas_primitive(
        &vm.heap.buffer,
        abs_offset,
        repr,
        expected_bits,
        desired_bits,
    )?;
    Ok(Value::Bool(swapped))
}

#[derive(Clone, Copy)]
enum RmwOp {
    Add,
    Sub,
    And,
    Or,
    Xor,
}

fn atomic_rmw_dispatch(
    vm: &mut VirtualMachine,
    args: &[Value],
    op: RmwOp,
) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_fetch_*")?;
    let arg_val = args
        .get(1)
        .ok_or_else(|| invalid_operand("Atomic::native_fetch_*", "missing operand"))?;
    let repr = resolve_field_repr(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    let abs_offset = obj_addr as usize + ATOMIC_VALUE_OFFSET;
    let operand_bits = encode_value_bits(repr, arg_val)?;
    let prev_bits = match repr {
        FieldRepr::Int8 | FieldRepr::UInt8 => {
            let atomic = vm.heap.buffer.atomic_u8_ref(abs_offset)?;
            let rhs = operand_bits as u8;
            u64::from(match op {
                RmwOp::Add => atomic.fetch_add(rhs, Ordering::SeqCst),
                RmwOp::Sub => atomic.fetch_sub(rhs, Ordering::SeqCst),
                RmwOp::And => atomic.fetch_and(rhs, Ordering::SeqCst),
                RmwOp::Or => atomic.fetch_or(rhs, Ordering::SeqCst),
                RmwOp::Xor => atomic.fetch_xor(rhs, Ordering::SeqCst),
            })
        }
        FieldRepr::Int16 | FieldRepr::UInt16 => {
            let atomic = vm.heap.buffer.atomic_u16_ref(abs_offset)?;
            let rhs = operand_bits as u16;
            u64::from(match op {
                RmwOp::Add => atomic.fetch_add(rhs, Ordering::SeqCst),
                RmwOp::Sub => atomic.fetch_sub(rhs, Ordering::SeqCst),
                RmwOp::And => atomic.fetch_and(rhs, Ordering::SeqCst),
                RmwOp::Or => atomic.fetch_or(rhs, Ordering::SeqCst),
                RmwOp::Xor => atomic.fetch_xor(rhs, Ordering::SeqCst),
            })
        }
        FieldRepr::Int32 | FieldRepr::UInt32 => {
            let atomic = vm.heap.buffer.atomic_u32_ref(abs_offset)?;
            let rhs = operand_bits as u32;
            u64::from(match op {
                RmwOp::Add => atomic.fetch_add(rhs, Ordering::SeqCst),
                RmwOp::Sub => atomic.fetch_sub(rhs, Ordering::SeqCst),
                RmwOp::And => atomic.fetch_and(rhs, Ordering::SeqCst),
                RmwOp::Or => atomic.fetch_or(rhs, Ordering::SeqCst),
                RmwOp::Xor => atomic.fetch_xor(rhs, Ordering::SeqCst),
            })
        }
        FieldRepr::Int64 | FieldRepr::UInt64 => {
            let atomic = vm.heap.buffer.atomic_u64_ref(abs_offset)?;
            match op {
                RmwOp::Add => atomic.fetch_add(operand_bits, Ordering::SeqCst),
                RmwOp::Sub => atomic.fetch_sub(operand_bits, Ordering::SeqCst),
                RmwOp::And => atomic.fetch_and(operand_bits, Ordering::SeqCst),
                RmwOp::Or => atomic.fetch_or(operand_bits, Ordering::SeqCst),
                RmwOp::Xor => atomic.fetch_xor(operand_bits, Ordering::SeqCst),
            }
        }
        _ => {
            return Err(invalid_operand(
                "Atomic::native_fetch_*",
                "Atomic fetch_* arithmetic/bitwise operations require an integer Atomic<T>",
            ));
        }
    };
    Ok(decode_value_bits(repr, prev_bits))
}

fn atomic_fetch_add(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    atomic_rmw_dispatch(vm, args, RmwOp::Add)
}
fn atomic_fetch_sub(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    atomic_rmw_dispatch(vm, args, RmwOp::Sub)
}
fn atomic_fetch_and(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    atomic_rmw_dispatch(vm, args, RmwOp::And)
}
fn atomic_fetch_or(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    atomic_rmw_dispatch(vm, args, RmwOp::Or)
}
fn atomic_fetch_xor(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    atomic_rmw_dispatch(vm, args, RmwOp::Xor)
}

fn release_untraced_string_slot(
    vm: &mut VirtualMachine,
    obj_addr: u32,
    field_offset: usize,
) -> Result<(), RuntimeError> {
    let vtable_id = vm.heap.read_u32(obj_addr)?;
    let Some(class_entry) = vm.context.get_class_by_vtable_id(vtable_id) else {
        return Ok(());
    };
    if class_entry.reference_field_offsets.contains(&field_offset) {
        return Ok(());
    }
    let tag = class_entry.get_field_type(field_offset).unwrap_or(0);
    if tag != 12 {
        return Ok(());
    }
    let raw_bits = vm
        .heap
        .buffer
        .atomic_u64_ref(obj_addr as usize + field_offset)?
        .swap(Value::Null.to_raw_u64(), Ordering::AcqRel);
    let child_addr = (raw_bits & 0xFFFF_FFFF) as u32;
    if child_addr != 0 {
        vm.release_reference_cold(child_addr)
            .map_err(|trap| trap.into_runtime_error())?;
    }
    Ok(())
}

fn atomic_destroy(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let obj_addr = require_obj_addr(args, 0, "Atomic::native_destroy")?;
    release_untraced_string_slot(vm, obj_addr, ATOMIC_VALUE_OFFSET)?;
    Ok(Value::Null)
}

fn current_thread_id(vm: &VirtualMachine) -> u64 {
    vm.thread_handle.thread_id
}

fn wait_on_queue_fiber_or_os(
    manager: &crate::vm::thread::ThreadManager,
    queue: &Arc<crate::vm::thread::VmSyncWaitQueue>,
    epoch: u64,
    slice: Duration,
    already_counted: bool,
) -> bool {
    if crate::vm::fiber::is_in_fiber() {
        if queue.try_consume_signal(epoch) {
            return true;
        }
        let deadline = Instant::now().checked_add(slice);
        let _ = crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::WaitQueue {
            queue: Arc::clone(queue),
            epoch,
            already_counted,
            deadline,
        });
        return queue.try_consume_signal(epoch);
    }
    manager.wait_on_queue_slice(queue, epoch, slice)
}

fn poll_sync_safepoint(vm: &mut VirtualMachine, context_label: &str) -> Result<(), RuntimeError> {
    let handle = vm.thread_handle.clone();
    check_current_safepoint_for_blocking(vm, &handle, context_label)
}

fn get_or_create_mutex_queue(vm: &VirtualMachine, mutex_addr: u32) -> Result<u64, RuntimeError> {
    let queue_atomic = vm
        .heap
        .buffer
        .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?;
    let existing = queue_atomic.load(Ordering::Acquire);
    if existing != 0 {
        return Ok(existing);
    }
    let created = vm.thread_manager.create_wait_queue();
    match queue_atomic.compare_exchange(0, created, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => Ok(created),
        Err(winner) => {
            vm.thread_manager.destroy_wait_queue(created);
            Ok(winner)
        }
    }
}

fn set_thread_waiting_state(vm: &VirtualMachine, waiting: bool) {
    if waiting {
        vm.thread_handle.enter_blocked_state(ThreadState::Waiting);
    } else {
        vm.thread_handle
            .resume_from_blocked(&vm.thread_manager, ThreadState::Waiting);
    }
}

struct ActiveSyncQueueGuard {
    handle: Arc<crate::vm::thread::VmThreadHandle>,
}

impl ActiveSyncQueueGuard {
    fn register(vm: &VirtualMachine, queue: &Arc<crate::vm::thread::VmSyncWaitQueue>) -> Self {
        *vm.thread_handle
            .active_sync_queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(queue));
        Self {
            handle: Arc::clone(&vm.thread_handle),
        }
    }
}

impl Drop for ActiveSyncQueueGuard {
    fn drop(&mut self) {
        *self
            .handle
            .active_sync_queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

fn acquire_read_lock_impl(
    vm: &mut VirtualMachine,
    mutex_addr: u32,
    timeout_ms: Option<i64>,
) -> Result<bool, RuntimeError> {
    let state_offset = mutex_addr as usize + MUTEX_STATE_OFFSET;
    let owner_offset = mutex_addr as usize + MUTEX_OWNER_OFFSET;
    let self_tid = current_thread_id(vm);
    let deadline = timeout_ms
        .and_then(|ms| Instant::now().checked_add(Duration::from_millis(ms.max(0) as u64)));

    loop {
        let state_atomic = vm.heap.buffer.atomic_u32_ref(state_offset)?;
        let current = state_atomic.load(Ordering::Acquire);
        if (current & POISON_BIT) != 0 {
            return Err(RuntimeError::LockPoisoned {
                reason: "Cannot acquire ReadLock on a poisoned Mutex".to_string(),
            });
        }
        if (current & WRITER_BIT) != 0 {
            let owner_tid = vm
                .heap
                .buffer
                .atomic_u64_ref(owner_offset)?
                .load(Ordering::Acquire);
            if owner_tid == self_tid {
                return Err(RuntimeError::LockStateError {
                    reason: format!(
                        "Thread {self_tid} cannot acquire ReadLock while holding WriteLock on the same Mutex"
                    ),
                });
            }
        }
        // Writer-preference: allow new readers only when no writer holds the lock and no writer is waiting.
        if (current & (WRITER_BIT | WAITER_BIT)) == 0 {
            let reader_count = current & READER_MASK;
            if reader_count >= READER_MASK {
                return Err(RuntimeError::LockStateError {
                    reason: "Maximum concurrent ReadLock count exceeded".to_string(),
                });
            }
            if state_atomic
                .compare_exchange_weak(current, current + 1, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                return Ok(true);
            }
            continue;
        }

        if let Some(limit) = deadline
            && Instant::now() >= limit
        {
            return Ok(false);
        }

        let queue_id = get_or_create_mutex_queue(vm, mutex_addr)?;
        let manager = vm.thread_manager.clone();
        let Some(queue) = manager.get_wait_queue(queue_id) else {
            poll_sync_safepoint(vm, "Mutex::read_lock")?;
            continue;
        };
        let epoch = manager.current_broadcast_epoch(&queue);
        let refreshed = state_atomic.load(Ordering::Acquire);
        if (refreshed & (WRITER_BIT | POISON_BIT)) == 0 && (refreshed & WAITER_BIT) == 0 {
            continue;
        }
        let slice = match deadline {
            Some(limit) => limit
                .saturating_duration_since(Instant::now())
                .min(WAIT_SLICE),
            None => WAIT_SLICE,
        };
        set_thread_waiting_state(vm, true);
        let _active_queue_guard = ActiveSyncQueueGuard::register(vm, &queue);
        let _ = wait_on_queue_fiber_or_os(&manager, &queue, epoch, slice, false);
        drop(_active_queue_guard);
        set_thread_waiting_state(vm, false);
        poll_sync_safepoint(vm, "Mutex::read_lock")?;
    }
}

struct SyncJoinWaitGuard {
    manager: Arc<crate::vm::thread::ThreadManager>,
    tid: u64,
    owner: u64,
}

impl SyncJoinWaitGuard {
    fn new(manager: Arc<crate::vm::thread::ThreadManager>, tid: u64) -> Self {
        Self {
            manager,
            tid,
            owner: 0,
        }
    }

    fn clear(&mut self) {
        if self.owner != 0 {
            self.manager.end_join_wait(self.tid);
            self.owner = 0;
        }
    }

    fn set_owner(&mut self, new_owner: u64) -> Result<(), RuntimeError> {
        if new_owner == self.owner {
            return Ok(());
        }
        if self.owner != 0 {
            self.manager.end_join_wait(self.tid);
            self.owner = 0;
        }
        if new_owner != 0 {
            self.manager.begin_join_wait(self.tid, new_owner)?;
            self.owner = new_owner;
        }
        Ok(())
    }
}

impl Drop for SyncJoinWaitGuard {
    fn drop(&mut self) {
        if self.owner != 0 {
            self.manager.end_join_wait(self.tid);
            self.owner = 0;
        }
    }
}

fn acquire_write_lock_impl(
    vm: &mut VirtualMachine,
    mutex_addr: u32,
    timeout_ms: Option<i64>,
) -> Result<bool, RuntimeError> {
    let state_offset = mutex_addr as usize + MUTEX_STATE_OFFSET;
    let owner_offset = mutex_addr as usize + MUTEX_OWNER_OFFSET;
    let self_tid = current_thread_id(vm);
    let deadline = timeout_ms
        .and_then(|ms| Instant::now().checked_add(Duration::from_millis(ms.max(0) as u64)));
    let mut wait_edge_guard = SyncJoinWaitGuard::new(vm.thread_manager.clone(), self_tid);

    // WAITER_BIT lifecycle: track active waiting writers via an RAII guard held across
    // WAIT_SLICE retries so any writer exit (grant, timeout, ThreadDeadlock, or abort)
    // clears WAITER_BIT when the last waiting writer leaves and no writer holds WRITER_BIT.
    struct WriterWaiterGuard {
        queue: Arc<crate::vm::thread::VmSyncWaitQueue>,
        heap_buffer: crate::memory::shared_buffer::SharedHeapBuffer,
        state_offset: usize,
        manager: Arc<crate::vm::thread::ThreadManager>,
        queue_id: u64,
    }
    impl Drop for WriterWaiterGuard {
        fn drop(&mut self) {
            if self.queue.waiting_writers.fetch_sub(1, Ordering::AcqRel) == 1
                && self.queue.waiting_writers.load(Ordering::Acquire) == 0
                && let Ok(state_atomic) = self.heap_buffer.atomic_u32_ref(self.state_offset)
            {
                let mut current = state_atomic.load(Ordering::Acquire);
                loop {
                    if (current & (WRITER_BIT | WAITER_BIT)) != WAITER_BIT
                        || self.queue.waiting_writers.load(Ordering::Acquire) > 0
                    {
                        break;
                    }
                    if state_atomic
                        .compare_exchange_weak(
                            current,
                            current & !WAITER_BIT,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        self.manager.notify_all_wait_queue(self.queue_id);
                        break;
                    }
                    current = state_atomic.load(Ordering::Acquire);
                }
            }
        }
    }
    let mut _writer_waiter_guard: Option<WriterWaiterGuard> = None;
    loop {
        let state_atomic = vm.heap.buffer.atomic_u32_ref(state_offset)?;
        let current = state_atomic.load(Ordering::Acquire);
        if (current & POISON_BIT) != 0 {
            return Err(RuntimeError::LockPoisoned {
                reason: "Cannot acquire WriteLock on a poisoned Mutex".to_string(),
            });
        }
        if (current & WRITER_BIT) != 0 {
            let observed_owner = vm
                .heap
                .buffer
                .atomic_u64_ref(owner_offset)?
                .load(Ordering::Acquire);
            if observed_owner == self_tid {
                return Err(RuntimeError::LockStateError {
                    reason: format!(
                        "Thread {self_tid} attempted recursive WriteLock acquisition on non-reentrant Mutex"
                    ),
                });
            }
        }

        if (current & (WRITER_BIT | READER_MASK)) == 0 {
            wait_edge_guard.clear();
            let desired = (current & WAITER_BIT) | WRITER_BIT;
            if state_atomic
                .compare_exchange_weak(current, desired, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                vm.heap
                    .buffer
                    .atomic_u64_ref(owner_offset)?
                    .store(self_tid, Ordering::Release);
                return Ok(true);
            }
            continue;
        }

        if let Some(limit) = deadline
            && Instant::now() >= limit
        {
            return Ok(false);
        }

        let queue_id = get_or_create_mutex_queue(vm, mutex_addr)?;
        let manager = vm.thread_manager.clone();
        let Some(queue) = manager.get_wait_queue(queue_id) else {
            poll_sync_safepoint(vm, "Mutex::write_lock")?;
            continue;
        };
        if _writer_waiter_guard.is_none() {
            queue.waiting_writers.fetch_add(1, Ordering::AcqRel);
            _writer_waiter_guard = Some(WriterWaiterGuard {
                queue: Arc::clone(&queue),
                heap_buffer: vm.heap.buffer.clone(),
                state_offset,
                manager: Arc::clone(&manager),
                queue_id,
            });
        }
        let epoch = manager.current_broadcast_epoch(&queue);
        state_atomic.fetch_or(WAITER_BIT, Ordering::AcqRel);
        let refreshed = state_atomic.load(Ordering::Acquire);
        if (refreshed & (WRITER_BIT | READER_MASK | POISON_BIT)) == 0 {
            continue;
        }
        // Re-verify writer ownership after setting WAITER_BIT so a fast lock handoff
        // cannot record a stale owner_tid in the deadlock wait-for graph.
        let current_owner = if (refreshed & WRITER_BIT) != 0 {
            vm.heap
                .buffer
                .atomic_u64_ref(owner_offset)?
                .load(Ordering::Acquire)
        } else {
            0
        };
        wait_edge_guard.set_owner(current_owner)?;
        let slice = match deadline {
            Some(limit) => limit
                .saturating_duration_since(Instant::now())
                .min(WAIT_SLICE),
            None => WAIT_SLICE,
        };
        set_thread_waiting_state(vm, true);
        let _active_queue_guard = ActiveSyncQueueGuard::register(vm, &queue);
        let _ = wait_on_queue_fiber_or_os(&manager, &queue, epoch, slice, false);
        drop(_active_queue_guard);
        set_thread_waiting_state(vm, false);
        poll_sync_safepoint(vm, "Mutex::write_lock")?;
    }
}

fn release_read_lock_impl(vm: &VirtualMachine, mutex_addr: u32) -> Result<(), RuntimeError> {
    let state_atomic = vm
        .heap
        .buffer
        .atomic_u32_ref(mutex_addr as usize + MUTEX_STATE_OFFSET)?;
    loop {
        let current = state_atomic.load(Ordering::Acquire);
        let readers = current & READER_MASK;
        if readers == 0 {
            return Err(RuntimeError::LockStateError {
                reason: "Attempted to unlock ReadLock when no readers are active".to_string(),
            });
        }
        let next = if readers == 1 && (current & WAITER_BIT) != 0 {
            let queue_id = vm
                .heap
                .buffer
                .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?
                .load(Ordering::Acquire);
            let keep_waiter = queue_id != 0
                && vm
                    .thread_manager
                    .get_wait_queue(queue_id)
                    .is_some_and(|queue| queue.waiting_writers.load(Ordering::Acquire) > 0);
            if keep_waiter {
                current.wrapping_sub(1)
            } else {
                current.wrapping_sub(1) & !WAITER_BIT
            }
        } else {
            current.wrapping_sub(1)
        };
        if state_atomic
            .compare_exchange_weak(current, next, Ordering::Release, Ordering::Relaxed)
            .is_ok()
        {
            if readers == 1 && (current & WAITER_BIT) != 0 {
                let queue_id = vm
                    .heap
                    .buffer
                    .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?
                    .load(Ordering::Acquire);
                if queue_id != 0 {
                    vm.thread_manager.notify_all_wait_queue(queue_id);
                }
            }
            return Ok(());
        }
    }
}

fn release_write_lock_impl(
    vm: &VirtualMachine,
    mutex_addr: u32,
    check_abort_poison: bool,
) -> Result<(), RuntimeError> {
    let state_offset = mutex_addr as usize + MUTEX_STATE_OFFSET;
    let owner_offset = mutex_addr as usize + MUTEX_OWNER_OFFSET;
    let self_tid = current_thread_id(vm);
    let owner_atomic = vm.heap.buffer.atomic_u64_ref(owner_offset)?;
    let owner_tid = owner_atomic.load(Ordering::Acquire);
    if owner_tid != self_tid {
        return Err(RuntimeError::LockStateError {
            reason: format!(
                "Thread {self_tid} attempted to unlock WriteLock owned by thread {owner_tid}"
            ),
        });
    }
    let poison_flag = if check_abort_poison && vm.pending_abort {
        POISON_BIT
    } else {
        0
    };
    owner_atomic.store(0, Ordering::Release);
    let state_atomic = vm.heap.buffer.atomic_u32_ref(state_offset)?;
    loop {
        let current = state_atomic.load(Ordering::Acquire);
        if (current & WRITER_BIT) == 0 {
            return Err(RuntimeError::LockStateError {
                reason: "Attempted to unlock WriteLock that is not held".to_string(),
            });
        }
        let next = if (current & WAITER_BIT) != 0 {
            let queue_id = vm
                .heap
                .buffer
                .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?
                .load(Ordering::Acquire);
            let keep_waiter = queue_id != 0
                && vm
                    .thread_manager
                    .get_wait_queue(queue_id)
                    .is_some_and(|queue| queue.waiting_writers.load(Ordering::Acquire) > 0);
            let cleared = current & !WRITER_BIT;
            if keep_waiter {
                (cleared | WAITER_BIT) | poison_flag
            } else {
                (cleared & !WAITER_BIT) | poison_flag
            }
        } else {
            (current & !(WRITER_BIT | WAITER_BIT)) | poison_flag
        };
        if state_atomic
            .compare_exchange_weak(current, next, Ordering::Release, Ordering::Relaxed)
            .is_ok()
        {
            let queue_id = vm
                .heap
                .buffer
                .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?
                .load(Ordering::Acquire);
            if queue_id != 0 {
                vm.thread_manager.notify_all_wait_queue(queue_id);
            }
            return Ok(());
        }
    }
}

fn mutex_read_lock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_read_lock")?;
    acquire_read_lock_impl(vm, mutex_addr, None)?;
    Ok(Value::Null)
}

fn mutex_try_read_lock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_try_read_lock")?;
    let acquired = acquire_read_lock_impl(vm, mutex_addr, Some(0))?;
    Ok(Value::Bool(acquired))
}

fn mutex_try_read_lock_for(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_try_read_lock_for")?;
    let timeout_ms = args
        .get(1)
        .ok_or_else(|| invalid_operand("Mutex::native_try_read_lock_for", "missing timeout_ms"))?
        .as_i64()?;
    let acquired = acquire_read_lock_impl(vm, mutex_addr, Some(timeout_ms))?;
    Ok(Value::Bool(acquired))
}

fn mutex_read_unlock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_read_unlock")?;
    release_read_lock_impl(vm, mutex_addr)?;
    Ok(Value::Null)
}

fn mutex_write_lock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_write_lock")?;
    acquire_write_lock_impl(vm, mutex_addr, None)?;
    Ok(Value::Null)
}

fn mutex_try_write_lock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_try_write_lock")?;
    let acquired = acquire_write_lock_impl(vm, mutex_addr, Some(0))?;
    Ok(Value::Bool(acquired))
}

fn mutex_try_write_lock_for(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_try_write_lock_for")?;
    let timeout_ms = args
        .get(1)
        .ok_or_else(|| invalid_operand("Mutex::native_try_write_lock_for", "missing timeout_ms"))?
        .as_i64()?;
    let acquired = acquire_write_lock_impl(vm, mutex_addr, Some(timeout_ms))?;
    Ok(Value::Bool(acquired))
}

fn mutex_write_unlock(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_write_unlock")?;
    let check_abort = args.get(1).is_some_and(|flag| match flag {
        Value::Bool(val) => *val,
        Value::I32(num) => *num != 0,
        Value::I64(num) => *num != 0,
        _ => false,
    });
    release_write_lock_impl(vm, mutex_addr, check_abort)?;
    Ok(Value::Null)
}

fn mutex_is_poisoned(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_is_poisoned")?;
    let state = vm
        .heap
        .buffer
        .atomic_u32_ref(mutex_addr as usize + MUTEX_STATE_OFFSET)?
        .load(Ordering::Acquire);
    Ok(Value::Bool((state & POISON_BIT) != 0))
}

fn mutex_clear_poison(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_clear_poison")?;
    let state_atomic = vm
        .heap
        .buffer
        .atomic_u32_ref(mutex_addr as usize + MUTEX_STATE_OFFSET)?;
    state_atomic.fetch_and(!POISON_BIT, Ordering::AcqRel);
    Ok(Value::Null)
}

fn mutex_destroy(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_destroy")?;
    release_untraced_string_slot(vm, mutex_addr, MUTEX_VALUE_OFFSET)?;
    let queue_id = vm
        .heap
        .buffer
        .atomic_u64_ref(mutex_addr as usize + MUTEX_QUEUE_OFFSET)?
        .swap(0, Ordering::AcqRel);
    if queue_id != 0 {
        vm.thread_manager.destroy_wait_queue(queue_id);
    }
    Ok(Value::Null)
}

/// Striped host mutexes protecting `FieldRepr::Ref` loads/swaps inside `Mutex::native_read_value`
/// and `Mutex::native_write_value` without altering the guest `Mutex` object layout.
fn ref_mutex_stripe(mutex_addr: u32) -> &'static std::sync::Mutex<()> {
    static STRIPES: std::sync::OnceLock<Vec<std::sync::Mutex<()>>> = std::sync::OnceLock::new();
    let pool = STRIPES.get_or_init(|| (0..64).map(|_| std::sync::Mutex::new(())).collect());
    &pool[((mutex_addr as usize) >> 4) & 63]
}

fn mutex_read_value(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_read_value")?;
    let repr = resolve_field_repr(vm, mutex_addr, MUTEX_VALUE_OFFSET)?;
    let abs_offset = mutex_addr as usize + MUTEX_VALUE_OFFSET;
    if matches!(repr, FieldRepr::Ref) {
        let _guard = ref_mutex_stripe(mutex_addr)
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let bits = atomic_load_primitive(&vm.heap.buffer, abs_offset, repr)?;
        let child_addr = (bits & 0xFFFF_FFFF) as u32;
        if child_addr != 0 {
            vm.heap.buffer.atomic_inc_ref(child_addr)?;
        }
        return Ok(decode_value_bits(repr, bits));
    }
    let bits = atomic_load_primitive(&vm.heap.buffer, abs_offset, repr)?;
    Ok(decode_value_bits(repr, bits))
}

fn mutex_write_value(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let mutex_addr = require_obj_addr(args, 0, "Mutex::native_write_value")?;
    let next_value = args
        .get(1)
        .ok_or_else(|| invalid_operand("Mutex::native_write_value", "missing value argument"))?;
    let repr = resolve_field_repr(vm, mutex_addr, MUTEX_VALUE_OFFSET)?;
    let abs_offset = mutex_addr as usize + MUTEX_VALUE_OFFSET;
    let desired_bits = encode_value_bits(repr, next_value)?;
    if matches!(repr, FieldRepr::Ref) {
        let old_addr = {
            let _guard = ref_mutex_stripe(mutex_addr)
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let new_addr = (desired_bits & 0xFFFF_FFFF) as u32;
            if new_addr != 0 {
                vm.heap.buffer.atomic_inc_ref(new_addr)?;
            }
            let old_bits = match vm.heap.buffer.atomic_u64_ref(abs_offset) {
                Ok(slot) => slot.swap(desired_bits, Ordering::AcqRel),
                Err(err) => {
                    if new_addr != 0 {
                        let _ = vm.release_reference_cold(new_addr);
                    }
                    return Err(err);
                }
            };
            (old_bits & 0xFFFF_FFFF) as u32
        };
        if old_addr != 0 {
            vm.release_reference_cold(old_addr)
                .map_err(|trap| trap.into_runtime_error())?;
        }
        return Ok(Value::Null);
    }
    atomic_store_primitive(&vm.heap.buffer, abs_offset, repr, desired_bits)?;
    Ok(Value::Null)
}

fn condvar_create(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = vm.thread_manager.create_wait_queue();
    Ok(Value::I64(queue_id as i64))
}

fn condvar_destroy(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = args
        .first()
        .ok_or_else(|| invalid_operand("ConditionVariable::native_destroy", "missing queue_id"))?
        .as_i64()? as u64;
    if queue_id != 0 {
        vm.thread_manager.destroy_wait_queue(queue_id);
    }
    Ok(Value::Null)
}

fn condvar_wait_impl(
    vm: &mut VirtualMachine,
    queue_id: u64,
    guard_addr: u32,
    timeout_ms: Option<i64>,
) -> Result<bool, RuntimeError> {
    let mutex_bits = vm
        .heap
        .buffer
        .atomic_u64_ref(guard_addr as usize + GUARD_MUTEX_OFFSET)?
        .load(Ordering::Acquire);
    let mutex_addr = (mutex_bits & 0xFFFF_FFFF) as u32;
    if mutex_addr == 0 {
        return Err(RuntimeError::NullReferenceAccess);
    }
    let manager = vm.thread_manager.clone();
    let Some(queue) = manager.get_wait_queue(queue_id) else {
        return Err(RuntimeError::LockStateError {
            reason: "ConditionVariable wait queue has been destroyed".to_string(),
        });
    };

    let start_epoch = manager.current_broadcast_epoch(&queue);
    let _waiter_registration = manager.register_waiter(Arc::clone(&queue));
    release_write_lock_impl(vm, mutex_addr, false)?;
    vm.heap
        .buffer
        .write_at(guard_addr as usize + GUARD_LOCKED_OFFSET, &[0])?;

    let deadline = timeout_ms
        .and_then(|ms| Instant::now().checked_add(Duration::from_millis(ms.max(0) as u64)));
    let mut signaled = false;
    let mut wait_err: Option<RuntimeError> = None;

    set_thread_waiting_state(vm, true);
    let _active_queue_guard = ActiveSyncQueueGuard::register(vm, &queue);
    loop {
        let slice = match deadline {
            Some(limit) => {
                let remaining = limit.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                remaining.min(WAIT_SLICE)
            }
            None => WAIT_SLICE,
        };
        if wait_on_queue_fiber_or_os(&manager, &queue, start_epoch, slice, true) {
            signaled = true;
            break;
        }
        if let Err(err) = poll_sync_safepoint(vm, "ConditionVariable::wait") {
            wait_err = Some(err);
            break;
        }
        if let Some(limit) = deadline
            && Instant::now() >= limit
        {
            break;
        }
    }
    set_thread_waiting_state(vm, false);

    // Always re-acquire the WriteLock before returning (even if interrupted/timed out),
    // unless the thread is already in a Stage 2 forced abort. Keep `WriteLock.locked`
    // synchronized with actual ownership so `~WriteLock()` never unlocks an unowned mutex.
    if !vm.pending_abort {
        match acquire_write_lock_impl(vm, mutex_addr, None) {
            Ok(_) => {
                vm.heap
                    .buffer
                    .write_at(guard_addr as usize + GUARD_LOCKED_OFFSET, &[1])?;
            }
            Err(reacquire_err) => {
                if matches!(
                    reacquire_err,
                    RuntimeError::ThreadAborted { .. }
                        | RuntimeError::LockPoisoned { .. }
                        | RuntimeError::ThreadDeadlock { .. }
                ) {
                    return Err(reacquire_err);
                }
                return Err(wait_err.unwrap_or(reacquire_err));
            }
        }
    }

    if let Some(err) = wait_err {
        return Err(err);
    }
    Ok(signaled)
}

fn condvar_wait(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = args
        .first()
        .ok_or_else(|| invalid_operand("ConditionVariable::native_wait", "missing queue_id"))?
        .as_i64()? as u64;
    let guard_addr = require_obj_addr(args, 1, "ConditionVariable::native_wait")?;
    let _ = condvar_wait_impl(vm, queue_id, guard_addr, None)?;
    Ok(Value::Null)
}

fn condvar_wait_for(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = args
        .first()
        .ok_or_else(|| invalid_operand("ConditionVariable::native_wait_for", "missing queue_id"))?
        .as_i64()? as u64;
    let guard_addr = require_obj_addr(args, 1, "ConditionVariable::native_wait_for")?;
    let timeout_ms = args
        .get(2)
        .ok_or_else(|| invalid_operand("ConditionVariable::native_wait_for", "missing timeout_ms"))?
        .as_i64()?;
    let signaled = condvar_wait_impl(vm, queue_id, guard_addr, Some(timeout_ms))?;
    Ok(Value::Bool(signaled))
}

fn condvar_notify_one(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = args
        .first()
        .ok_or_else(|| invalid_operand("ConditionVariable::native_notify_one", "missing queue_id"))?
        .as_i64()? as u64;
    if queue_id != 0 {
        vm.thread_manager.notify_one_wait_queue(queue_id);
    }
    Ok(Value::Null)
}

fn condvar_notify_all(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let queue_id = args
        .first()
        .ok_or_else(|| invalid_operand("ConditionVariable::native_notify_all", "missing queue_id"))?
        .as_i64()? as u64;
    if queue_id != 0 {
        vm.thread_manager.notify_all_wait_queue(queue_id);
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_spin_lock_guard_releases_on_early_error() {
        let buffer = SharedHeapBuffer::new_zeroed(32);
        let lock_offset = 0usize;
        let res: Result<(), RuntimeError> = (|| {
            let _guard = SpinLockGuard::acquire(&buffer, lock_offset)?;
            assert_eq!(
                buffer.atomic_u32_ref(lock_offset)?.load(Ordering::Acquire),
                1
            );
            // Simulate an early `?` error such as out-of-bounds atomic_u64_ref.
            let _ = buffer.atomic_u64_ref(64)?;
            Ok(())
        })();
        assert!(res.is_err());
        assert_eq!(
            buffer
                .atomic_u32_ref(lock_offset)
                .expect("lock word")
                .load(Ordering::Acquire),
            0,
            "SpinLockGuard must release spinlock on early error return"
        );
    }
}
