//! Native runtime builtins for querying `RUNTIME`-retained `Attribute` metadata.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::memory::BlockTag;
use crate::native::registry::NativeRegistry;
use crate::register_c_builtin;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::fast::alloc_array_trap;
use solix_common::bytecode::{AttributeTargetKind, AttributeValue};

/// Registers all lightweight `Reflect` attribute-query builtins into `registry`.
pub fn register_reflect_builtins(registry: &mut NativeRegistry) {
    register_c_builtin!(
        registry,
        "__solix_reflect_has_class_attr",
        reflect_has_class_attr
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_has_method_attr",
        reflect_has_method_attr
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_find_classes_with_attr",
        reflect_find_classes_with_attr
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_find_methods_with_attr",
        reflect_find_methods_with_attr
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_count",
        reflect_get_attr_count
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_field_string",
        reflect_get_attr_field_string
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_field_string_at",
        reflect_get_attr_field_string
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_field_int",
        reflect_get_attr_field_int
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_field_bool",
        reflect_get_attr_field_bool
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_attr_type_args",
        reflect_get_attr_type_args
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_method_name",
        reflect_get_method_name
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_class_name",
        reflect_get_class_name
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_method_owner_class",
        reflect_get_method_owner_class
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_get_exception_type_name",
        reflect_get_exception_type_name
    );
    register_c_builtin!(
        registry,
        "__solix_reflect_invoke_static",
        reflect_invoke_static
    );
}

fn value_to_i64(val: Value) -> Option<i64> {
    match val {
        Value::I64(num) => Some(num),
        Value::I32(num) => Some(i64::from(num)),
        _ => None,
    }
}

fn read_string_arg(vm: &VirtualMachine, val: Value) -> Result<String, RuntimeError> {
    match val {
        Value::Ref(addr) if addr > 0 => {
            let header = vm.heap.read_header(addr)?;
            if header.tag == BlockTag::String {
                return vm.heap.read_string(addr);
            }
            if (header.tag == BlockTag::Object || header.tag == BlockTag::ObjectPod)
                && let Ok(vtable_id) = vm.heap.read_u32(addr)
                && let Some(cls) = vm.context.get_class_by_vtable_id(vtable_id)
                && cls.symbol.ends_with("String")
                && let Ok(raw) = vm.heap.read_u64(addr + 8)
                && let Value::Ref(str_addr) = Value::from_raw_u64(raw)
                && str_addr > 0
                && vm
                    .heap
                    .read_header(str_addr)
                    .is_ok_and(|str_hdr| str_hdr.tag == BlockTag::String)
            {
                return vm.heap.read_string(str_addr);
            }
            Ok(String::new())
        }
        _ => Ok(String::new()),
    }
}

fn target_kind_from_int(raw: i64) -> Option<AttributeTargetKind> {
    match raw {
        0 => Some(AttributeTargetKind::Class),
        1 => Some(AttributeTargetKind::Function),
        2 => Some(AttributeTargetKind::Field),
        3 => Some(AttributeTargetKind::Interface),
        4 => Some(AttributeTargetKind::Enum),
        5 => Some(AttributeTargetKind::EnumVariant),
        6 => Some(AttributeTargetKind::Parameter),
        7 => Some(AttributeTargetKind::Block),
        _ => None,
    }
}

fn alloc_string(vm: &mut VirtualMachine, text: &str) -> Result<Value, RuntimeError> {
    let bytes = text.as_bytes();
    let str_addr = vm.heap.allocate(bytes.len(), BlockTag::String)?;
    if let Err(err) = vm.heap.write_bytes(str_addr, bytes) {
        let _ = vm.release_reference(str_addr);
        return Err(err);
    }
    Ok(Value::Ref(str_addr))
}

fn alloc_string_array(vm: &mut VirtualMachine, items: &[String]) -> Result<Value, RuntimeError> {
    let payload_len = items
        .len()
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add(8))
        .ok_or(RuntimeError::OutOfMemory {
            requested: usize::MAX,
            available: 0,
        })?;
    let arr_addr = vm.heap.allocate(payload_len, BlockTag::ArrayRef)?;
    if let Err(err) = (|| -> Result<(), RuntimeError> {
        vm.heap.write_u32(arr_addr, items.len() as u32)?;
        vm.heap.write_u8(arr_addr + 4, 8)?;
        vm.heap.write_u8(arr_addr + 7, 13)?; // String ref tag
        for (idx, item) in items.iter().enumerate() {
            let bytes = item.as_bytes();
            let str_addr = vm.heap.allocate(bytes.len(), BlockTag::String)?;
            if let Err(err) = vm.heap.write_bytes(str_addr, bytes) {
                let _ = vm.release_reference(str_addr);
                return Err(err);
            }
            let elem_addr = arr_addr + 8 + (idx * 8) as u32;
            if let Err(err) = vm
                .heap
                .write_u64(elem_addr, Value::Ref(str_addr).to_raw_u64())
            {
                let _ = vm.release_reference(str_addr);
                return Err(err);
            }
        }
        Ok(())
    })() {
        let _ = vm.release_reference(arr_addr);
        return Err(err);
    }
    Ok(Value::Ref(arr_addr))
}

fn alloc_i64_array(vm: &mut VirtualMachine, values: &[u32]) -> Result<Value, RuntimeError> {
    let arr_addr =
        alloc_array_trap(&mut vm.heap, values.len(), 8, 7, 0).map_err(|trap| trap.into_inner())?;
    for (idx, &item) in values.iter().enumerate() {
        let elem_addr = arr_addr + 8 + (idx * 8) as u32;
        if let Err(err) = vm.heap.write_u64(elem_addr, u64::from(item)) {
            let _ = vm.release_reference(arr_addr);
            return Err(err);
        }
    }
    Ok(Value::Ref(arr_addr))
}

fn reflect_has_class_attr(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    if args.len() < 2 {
        return Ok(Value::Bool(false));
    }
    let vtable_id = if let Some(num) = value_to_i64(args[0]) {
        u32::try_from(num).ok()
    } else if matches!(args[0], Value::Ref(_)) {
        let name = read_string_arg(vm, args[0])?;
        vm.context
            .symbol_to_vtable_id
            .get(&name)
            .map(|(vt_id, _)| *vt_id)
            .or_else(|| {
                vm.context
                    .all_classes
                    .iter()
                    .find(|cls| cls.symbol == name || cls.symbol.ends_with(&format!("::{name}")))
                    .map(|cls| cls.vtable_id)
            })
    } else {
        None
    };
    let attr_name = read_string_arg(vm, args[1])?;
    let Some(vt_id) = vtable_id else {
        return Ok(Value::Bool(false));
    };
    let found = !vm
        .context
        .runtime_attrs_for_target(AttributeTargetKind::Class, vt_id, &attr_name)
        .is_empty();
    Ok(Value::Bool(found))
}

fn reflect_has_method_attr(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    if args.len() < 2 {
        return Ok(Value::Bool(false));
    }
    let func_id = if let Some(num) = value_to_i64(args[0]) {
        u32::try_from(num).ok()
    } else if matches!(args[0], Value::Ref(_)) {
        let name = read_string_arg(vm, args[0])?;
        vm.context
            .symbol_to_function_id
            .get(&name)
            .copied()
            .or_else(|| {
                vm.context
                    .all_functions
                    .iter()
                    .position(|func| {
                        let base = func.symbol.split('(').next().unwrap_or(&func.symbol);
                        func.symbol == name || base == name || base.ends_with(&format!("::{name}"))
                    })
                    .and_then(|idx| u32::try_from(idx).ok())
            })
    } else {
        None
    };
    let attr_name = read_string_arg(vm, args[1])?;
    let Some(fid) = func_id else {
        return Ok(Value::Bool(false));
    };
    let found = !vm
        .context
        .runtime_attrs_for_target(AttributeTargetKind::Function, fid, &attr_name)
        .is_empty();
    Ok(Value::Bool(found))
}

fn reflect_find_classes_with_attr(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    if args.is_empty() {
        return alloc_i64_array(vm, &[]);
    }
    let attr_name = read_string_arg(vm, args[0])?;
    let ids = vm.context.find_classes_with_attr(&attr_name);
    alloc_i64_array(vm, &ids)
}

fn reflect_find_methods_with_attr(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    if args.is_empty() {
        return alloc_i64_array(vm, &[]);
    }
    let attr_name = read_string_arg(vm, args[0])?;
    let ids = vm.context.find_methods_with_attr(&attr_name);
    alloc_i64_array(vm, &ids)
}

fn reflect_get_attr_count(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    if args.len() < 3 {
        return Ok(Value::I64(0));
    }
    let Some(target_kind) = value_to_i64(args[0]).and_then(target_kind_from_int) else {
        return Ok(Value::I64(0));
    };
    let Some(target_id) = value_to_i64(args[1]).and_then(|num| u32::try_from(num).ok()) else {
        return Ok(Value::I64(0));
    };
    let attr_name = read_string_arg(vm, args[2])?;
    let count = vm
        .context
        .runtime_attrs_for_target(target_kind, target_id, &attr_name)
        .len();
    Ok(Value::I64(count as i64))
}

fn lookup_field<'a>(
    vm: &'a VirtualMachine,
    args: &[Value],
) -> Result<Option<&'a AttributeValue>, RuntimeError> {
    if args.len() < 4 {
        return Ok(None);
    }
    let Some(target_kind) = value_to_i64(args[0]).and_then(target_kind_from_int) else {
        return Ok(None);
    };
    let Some(target_id) = value_to_i64(args[1]).and_then(|num| u32::try_from(num).ok()) else {
        return Ok(None);
    };
    let attr_name = read_string_arg(vm, args[2])?;
    let field_name = read_string_arg(vm, args[3])?;
    let rec_idx = args
        .get(4)
        .copied()
        .and_then(value_to_i64)
        .and_then(|num| usize::try_from(num).ok())
        .unwrap_or(0);
    let recs = vm
        .context
        .runtime_attrs_for_target(target_kind, target_id, &attr_name);
    Ok(recs.get(rec_idx).and_then(|rec| rec.field(&field_name)))
}

fn reflect_get_attr_field_string(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let text = match lookup_field(vm, args)? {
        Some(AttributeValue::String(val)) => val.clone(),
        Some(AttributeValue::Char(ch)) => ch.to_string(),
        Some(AttributeValue::Enum { variant_name, .. }) => variant_name.clone(),
        _ => String::new(),
    };
    let bytes = text.as_bytes();
    let str_addr = vm.heap.allocate(bytes.len(), BlockTag::String)?;
    vm.heap.write_bytes(str_addr, bytes)?;
    Ok(Value::Ref(str_addr))
}

fn reflect_get_attr_field_int(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let num = match lookup_field(vm, args)? {
        Some(AttributeValue::Int(val)) => *val,
        Some(AttributeValue::UInt(val)) => *val as i64,
        Some(AttributeValue::Enum { value, .. }) => *value,
        Some(AttributeValue::Char(ch)) => i64::from(*ch as u32),
        _ => 0,
    };
    Ok(Value::I64(num))
}

fn reflect_get_attr_field_bool(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let flag = matches!(lookup_field(vm, args)?, Some(AttributeValue::Bool(true)));
    Ok(Value::Bool(flag))
}

fn reflect_invoke_static(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    if args.is_empty() {
        return Ok(Value::Null);
    }
    let Some(func_id) = value_to_i64(args[0]).and_then(|num| u32::try_from(num).ok()) else {
        return Err(RuntimeError::IndexOutOfBounds {
            index: -1,
            length: vm.context.all_functions.len(),
        });
    };
    if func_id as usize >= vm.context.all_functions.len() {
        return Err(RuntimeError::IndexOutOfBounds {
            index: i64::from(func_id),
            length: vm.context.all_functions.len(),
        });
    }
    let prev_capture = vm.capture_pending_exception;
    vm.capture_pending_exception = true;
    let invoke_result = (|| -> Result<Value, RuntimeError> {
        let target_depth = vm.call_frames.len();
        vm.push_frame(func_id, 0, &[])?;
        vm.run_loop(target_depth)?;
        Ok(Value::Null)
    })();
    vm.capture_pending_exception = prev_capture;
    invoke_result
}

fn reflect_get_attr_type_args(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    if args.len() < 3 {
        return alloc_string_array(vm, &[]);
    }
    let Some(target_kind) = value_to_i64(args[0]).and_then(target_kind_from_int) else {
        return alloc_string_array(vm, &[]);
    };
    let Some(target_id) = value_to_i64(args[1]).and_then(|num| u32::try_from(num).ok()) else {
        return alloc_string_array(vm, &[]);
    };
    let attr_name = read_string_arg(vm, args[2])?;
    let rec_idx = args
        .get(3)
        .copied()
        .and_then(value_to_i64)
        .and_then(|num| usize::try_from(num).ok())
        .unwrap_or(0);
    let type_args = vm
        .context
        .runtime_attrs_for_target(target_kind, target_id, &attr_name)
        .get(rec_idx)
        .map(|rec| rec.type_args.clone())
        .unwrap_or_default();
    alloc_string_array(vm, &type_args)
}

fn reflect_get_method_name(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let name = args
        .first()
        .copied()
        .and_then(value_to_i64)
        .and_then(|num| usize::try_from(num).ok())
        .and_then(|idx| vm.context.all_functions.get(idx))
        .map(|func| func.symbol.split('(').next().unwrap_or(&func.symbol))
        .unwrap_or("");
    let owned = name.to_string();
    alloc_string(vm, &owned)
}

fn reflect_get_class_name(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let name = args
        .first()
        .copied()
        .and_then(value_to_i64)
        .and_then(|num| u32::try_from(num).ok())
        .and_then(|vt_id| vm.context.get_class_by_vtable_id(vt_id))
        .map(|cls| cls.symbol.clone())
        .unwrap_or_default();
    alloc_string(vm, &name)
}

fn reflect_get_method_owner_class(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let Some(func_idx) = args
        .first()
        .copied()
        .and_then(value_to_i64)
        .and_then(|num| usize::try_from(num).ok())
    else {
        return Ok(Value::I64(-1));
    };
    let Some(func) = vm.context.all_functions.get(func_idx) else {
        return Ok(Value::I64(-1));
    };
    let base = func.symbol.split('(').next().unwrap_or(&func.symbol);
    let Some((owner_sym, _)) = base.rsplit_once("::") else {
        return Ok(Value::I64(-1));
    };
    let owner_id = vm
        .context
        .symbol_to_vtable_id
        .get(owner_sym)
        .map(|(vt_id, _)| i64::from(*vt_id))
        .or_else(|| {
            vm.context
                .all_classes
                .iter()
                .find(|cls| cls.symbol == owner_sym)
                .map(|cls| i64::from(cls.vtable_id))
        })
        .unwrap_or(-1);
    Ok(Value::I64(owner_id))
}

fn reflect_get_exception_type_name(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let name = match args.first().copied() {
        Some(Value::Ref(addr)) if addr > 0 => vm
            .heap
            .read_header(addr)
            .ok()
            .filter(|header| header.tag == BlockTag::Object || header.tag == BlockTag::ObjectPod)
            .and_then(|_| vm.heap.read_u32(addr).ok())
            .and_then(|vt_id| vm.context.get_class_by_vtable_id(vt_id))
            .map(|cls| cls.symbol.clone())
            .unwrap_or_default(),
        _ => String::new(),
    };
    alloc_string(vm, &name)
}
