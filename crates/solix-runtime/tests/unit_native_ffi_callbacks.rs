//! Unit tests for extended `SolixVmContext` native FFI host callbacks.

use solix_common::bytecode::BinaryProgram;
use solix_runtime::context::RuntimeContext;
use solix_runtime::native::ffi::{
    SOLIX_FFI_ABI_VERSION, SOLIX_VM_CONTEXT_MAGIC, SolixVmContext, solix_vm_alloc_array,
    solix_vm_alloc_byte_array, solix_vm_alloc_chars, solix_vm_alloc_object, solix_vm_alloc_string,
    solix_vm_array_get_u64, solix_vm_array_len, solix_vm_array_set_u64, solix_vm_collect_cycles,
    solix_vm_get_class_vtable_id, solix_vm_get_field_i32, solix_vm_get_field_i32_by_index,
    solix_vm_get_field_i32_by_offset, solix_vm_get_metric, solix_vm_read_bytes,
    solix_vm_read_field_u64, solix_vm_read_field_u64_by_index, solix_vm_read_field_u64_by_offset,
    solix_vm_set_cycle_threshold, solix_vm_set_field_i32, solix_vm_set_field_i32_by_index,
    solix_vm_set_field_i32_by_offset, solix_vm_write_field_u64, solix_vm_write_field_u64_by_index,
    solix_vm_write_field_u64_by_offset,
};
use solix_runtime::options::RuntimeOptions;
use solix_runtime::vm::VirtualMachine;
use std::ffi::c_void;

fn make_test_context(vm_pointer: *mut c_void) -> SolixVmContext {
    SolixVmContext {
        magic: SOLIX_VM_CONTEXT_MAGIC,
        abi_version: SOLIX_FFI_ABI_VERSION,
        struct_size: std::mem::size_of::<SolixVmContext>() as u32,
        vm_ptr: vm_pointer,
        get_field_i32: solix_vm_get_field_i32,
        set_field_i32: solix_vm_set_field_i32,
        read_bytes: solix_vm_read_bytes,
        alloc_string: solix_vm_alloc_string,
        alloc_chars: solix_vm_alloc_chars,
        alloc_byte_array: solix_vm_alloc_byte_array,
        alloc_array: solix_vm_alloc_array,
        array_len: solix_vm_array_len,
        array_get_u64: solix_vm_array_get_u64,
        array_set_u64: solix_vm_array_set_u64,
        alloc_object: solix_vm_alloc_object,
        read_field_u64: solix_vm_read_field_u64,
        write_field_u64: solix_vm_write_field_u64,
        get_class_vtable_id: solix_vm_get_class_vtable_id,
        get_vm_metric: solix_vm_get_metric,
        collect_cycles: solix_vm_collect_cycles,
        set_cycle_threshold: solix_vm_set_cycle_threshold,
        get_field_i32_by_index: solix_vm_get_field_i32_by_index,
        set_field_i32_by_index: solix_vm_set_field_i32_by_index,
        get_field_i32_by_offset: solix_vm_get_field_i32_by_offset,
        set_field_i32_by_offset: solix_vm_set_field_i32_by_offset,
        read_field_u64_by_index: solix_vm_read_field_u64_by_index,
        write_field_u64_by_index: solix_vm_write_field_u64_by_index,
        read_field_u64_by_offset: solix_vm_read_field_u64_by_offset,
        write_field_u64_by_offset: solix_vm_write_field_u64_by_offset,
        is_stop_requested: solix_runtime::native::ffi::solix_vm_is_stop_requested,
        is_fiber_mode: solix_runtime::native::ffi::solix_vm_is_fiber_mode,
        fiber_yield: solix_runtime::native::ffi::solix_vm_fiber_yield,
        fiber_sleep_ms: solix_runtime::native::ffi::solix_vm_fiber_sleep_ms,
        run_blocking: solix_runtime::native::ffi::solix_vm_run_blocking,
    }
}

#[test]
fn test_ffi_string_allocation_and_read() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    let sample_text = b"Hello Solix Standard Library!";
    let string_address = unsafe {
        (context_wrapper.alloc_string)(context_ptr, sample_text.as_ptr(), sample_text.len() as u32)
    };
    assert_ne!(string_address, 0, "String address must not be zero");

    let string_length = unsafe { (context_wrapper.array_len)(context_ptr, string_address) };
    assert_eq!(string_length as usize, sample_text.len());

    let mut read_buffer = vec![0u8; sample_text.len()];
    let bytes_read = unsafe {
        (context_wrapper.read_bytes)(
            context_ptr,
            string_address,
            read_buffer.as_mut_ptr(),
            read_buffer.len() as u32,
        )
    };
    assert_eq!(bytes_read as usize, sample_text.len());
    assert_eq!(&read_buffer[..], sample_text);
}

#[test]
fn test_ffi_char_and_byte_arrays() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    let sample_chars = b"SolixChars";
    let char_array_address = unsafe {
        (context_wrapper.alloc_chars)(
            context_ptr,
            sample_chars.as_ptr(),
            sample_chars.len() as u32,
        )
    };
    assert_ne!(char_array_address, 0);

    let char_array_length = unsafe { (context_wrapper.array_len)(context_ptr, char_array_address) };
    assert_eq!(char_array_length as usize, sample_chars.len());

    let mut char_buffer = vec![0u8; sample_chars.len()];
    let read_count = unsafe {
        (context_wrapper.read_bytes)(
            context_ptr,
            char_array_address,
            char_buffer.as_mut_ptr(),
            char_buffer.len() as u32,
        )
    };
    assert_eq!(read_count as usize, sample_chars.len());
    assert_eq!(&char_buffer[..], sample_chars);

    // Test byte array (int8[])
    let sample_bytes: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
    let byte_array_address = unsafe {
        (context_wrapper.alloc_byte_array)(
            context_ptr,
            sample_bytes.as_ptr(),
            sample_bytes.len() as u32,
        )
    };
    assert_ne!(byte_array_address, 0);

    let mut byte_buffer = vec![0u8; sample_bytes.len()];
    let bytes_read = unsafe {
        (context_wrapper.read_bytes)(
            context_ptr,
            byte_array_address,
            byte_buffer.as_mut_ptr(),
            byte_buffer.len() as u32,
        )
    };
    assert_eq!(bytes_read as usize, sample_bytes.len());
    assert_eq!(&byte_buffer[..], &sample_bytes);
}

#[test]
fn test_ffi_generic_array_manipulation() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    // Allocate an array of 5 int64 elements (type tag 4)
    let array_address = unsafe { (context_wrapper.alloc_array)(context_ptr, 5, 4) };
    assert_ne!(array_address, 0);

    let length = unsafe { (context_wrapper.array_len)(context_ptr, array_address) };
    assert_eq!(length, 5);

    unsafe {
        (context_wrapper.array_set_u64)(context_ptr, array_address, 0, 100);
        (context_wrapper.array_set_u64)(context_ptr, array_address, 1, 200);
        (context_wrapper.array_set_u64)(context_ptr, array_address, 2, 300);
        (context_wrapper.array_set_u64)(context_ptr, array_address, 3, 400);
        (context_wrapper.array_set_u64)(context_ptr, array_address, 4, 500);
    }

    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 0) },
        100
    );
    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 1) },
        200
    );
    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 2) },
        300
    );
    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 3) },
        400
    );
    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 4) },
        500
    );
    assert_eq!(
        unsafe { (context_wrapper.array_get_u64)(context_ptr, array_address, 5) },
        0
    );
}

#[test]
fn test_ffi_object_allocation_and_u64_fields() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    let target_vtable_id: u32 = 42;
    let field_slot_count: u32 = 4;
    let object_address =
        unsafe { (context_wrapper.alloc_object)(context_ptr, target_vtable_id, field_slot_count) };
    assert_ne!(
        object_address, 0,
        "Object allocation must return non-zero address"
    );

    // Write 64-bit field values at explicit byte offsets 8, 16, 24, 32 (payload starts at +8)
    unsafe {
        (context_wrapper.write_field_u64)(context_ptr, object_address, 8, 0x1122_3344_5566_7788);
        (context_wrapper.write_field_u64)(context_ptr, object_address, 16, 0xAABB_CCDD_EEFF_0011);
        (context_wrapper.write_field_u64)(context_ptr, object_address, 24, 1024);
        (context_wrapper.write_field_u64)(context_ptr, object_address, 32, 2048);
    }

    assert_eq!(
        unsafe { (context_wrapper.read_field_u64)(context_ptr, object_address, 8) },
        0x1122_3344_5566_7788
    );
    assert_eq!(
        unsafe { (context_wrapper.read_field_u64)(context_ptr, object_address, 16) },
        0xAABB_CCDD_EEFF_0011
    );
    assert_eq!(
        unsafe { (context_wrapper.read_field_u64)(context_ptr, object_address, 24) },
        1024
    );
    assert_eq!(
        unsafe { (context_wrapper.read_field_u64)(context_ptr, object_address, 32) },
        2048
    );
}

#[test]
fn test_ffi_get_class_vtable_id_lookup() {
    let mut binary_program = BinaryProgram::new();
    binary_program
        .classes
        .push(solix_common::CompiledClass::new(
            "models::Vector2",
            105,
            None,
            16,
        ));
    binary_program
        .classes
        .push(solix_common::CompiledClass::new("Color", 106, None, 16));

    let options = RuntimeOptions::new().with_binary(binary_program);
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    let vector2_vtable =
        unsafe { (context_wrapper.get_class_vtable_id)(context_ptr, c"Vector2".as_ptr()) };
    assert_eq!(vector2_vtable, 105);

    let full_symbol_vtable =
        unsafe { (context_wrapper.get_class_vtable_id)(context_ptr, c"models::Vector2".as_ptr()) };
    assert_eq!(full_symbol_vtable, 105);

    let color_vtable =
        unsafe { (context_wrapper.get_class_vtable_id)(context_ptr, c"Color".as_ptr()) };
    assert_eq!(color_vtable, 106);

    let unknown_vtable =
        unsafe { (context_wrapper.get_class_vtable_id)(context_ptr, c"NonExistentClass".as_ptr()) };
    assert_eq!(unknown_vtable, 0);
}

#[test]
fn test_ffi_get_vm_metric_telemetry() {
    let mut binary_program = BinaryProgram::new();
    binary_program
        .functions
        .push(solix_common::bytecode::CompiledFunction::new(
            "test::sample_function",
            0,
            0,
            4,
        ));

    let options = RuntimeOptions::new()
        .with_binary(binary_program)
        .with_container_kind("slxpac")
        .with_container_resources(5, 4096);
    let context = RuntimeContext::new(options).expect("failed to construct context");
    let mut virtual_machine = VirtualMachine::new(context);

    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut context_wrapper = make_test_context(vm_pointer);
    let context_ptr = &mut context_wrapper as *mut SolixVmContext as *mut c_void;

    // Metric 28: func_total_registered
    let func_count = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 28) };
    assert_eq!(func_count, 1);

    // Metric 36: container_is_slxpac
    let is_slxpac = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 36) };
    assert_eq!(is_slxpac, 1);

    // Metric 37: container_is_slxarc
    let is_slxarc = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 37) };
    assert_eq!(is_slxarc, 0);

    // Metric 40: container_resource_count
    let resource_count = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 40) };
    assert_eq!(resource_count, 5);

    // Metric 41: container_resource_total_bytes
    let resource_bytes = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 41) };
    assert_eq!(resource_bytes, 4096);

    // Metric 44: process_pid
    let process_pid = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 44) };
    assert_eq!(process_pid, std::process::id() as u64);

    // Metric 52: sys_available_parallelism
    let parallelism = unsafe { (context_wrapper.get_vm_metric)(context_ptr, 52) };
    assert!(parallelism >= 1);
}

#[test]
fn test_call_symbol_does_not_quicken_native_wrapper_stub_into_self_recursion() {
    use solix_common::bytecode::{
        BinaryProgram, CompiledFunction, ConstantPoolValue, Instruction, OpCode,
    };

    // Build a binary containing a package-scoped native stub wrapper `demo_pkg::println`
    // that delegates via CallSymbol("demo_pkg::println"), plus `demo_pkg::main` calling it twice.
    let mut program = BinaryProgram::new();
    program.package_name = "demo_pkg".to_string();
    program
        .constant_pool
        .values
        .push(ConstantPoolValue::String("demo_pkg::println".to_string()));
    program
        .constant_pool
        .values
        .push(ConstantPoolValue::String("hello_once".to_string()));
    program
        .constant_pool
        .values
        .push(ConstantPoolValue::String("hello_twice".to_string()));
    program.entry_point = Some("demo_pkg::main".to_string());
    program.entry_point_id = Some(1);

    let mut stub_func = CompiledFunction::new("demo_pkg::println", 0, 1, 2);
    stub_func.instructions = vec![
        Instruction::format_call(OpCode::CallSymbol, 1, 0, 0, 1),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    program.functions.push(stub_func);

    let mut main_func = CompiledFunction::new("demo_pkg::main", 0, 0, 2);
    main_func.is_public = true;
    main_func.instructions = vec![
        Instruction::format_b(OpCode::LoadConst, 0, 0, 1),
        Instruction::format_call(OpCode::CallDirect, 1, 0, 0, 1),
        Instruction::format_b(OpCode::LoadConst, 0, 0, 2),
        Instruction::format_call(OpCode::CallDirect, 1, 0, 0, 1),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    program.functions.push(main_func);

    let options = RuntimeOptions::new().with_binary(program);
    let context = RuntimeContext::new(options).expect("construct runtime context");
    let mut vm_instance = VirtualMachine::new(context);
    vm_instance
        .run()
        .expect("repeated calls to package-scoped native stub must not stack overflow");
    assert_eq!(
        vm_instance.stdout,
        vec!["hello_once".to_string(), "hello_twice".to_string()]
    );
}

#[test]
fn test_ffi_allocators_checked_arithmetic_overflow_guards() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("construct runtime context");
    let mut virtual_machine = VirtualMachine::new(context);
    let raw_vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut ctx_wrapper = make_test_context(raw_vm_pointer);
    let vm_pointer = &mut ctx_wrapper as *mut SolixVmContext as *mut c_void;

    let sample_bytes = [65u8, 66u8, 67u8];
    // Positive checks
    let valid_chars = unsafe {
        solix_vm_alloc_chars(vm_pointer, sample_bytes.as_ptr(), sample_bytes.len() as u32)
    };
    assert!(valid_chars > 0, "Valid char allocation must succeed");

    let valid_byte_array = unsafe {
        solix_vm_alloc_byte_array(vm_pointer, sample_bytes.as_ptr(), sample_bytes.len() as u32)
    };
    assert!(
        valid_byte_array > 0,
        "Valid byte array allocation must succeed"
    );

    let valid_array = unsafe { solix_vm_alloc_array(vm_pointer, 10, 4) };
    assert!(valid_array > 0, "Valid array allocation must succeed");

    let valid_object = unsafe { solix_vm_alloc_object(vm_pointer, 0, 4) };
    assert!(valid_object > 0, "Valid object allocation must succeed");

    // Negative overflow checks
    let overflow_count = u32::MAX;
    let overflow_chars =
        unsafe { solix_vm_alloc_chars(vm_pointer, std::ptr::null(), overflow_count) };
    assert_eq!(overflow_chars, 0, "Overflowing char count must return null");

    let overflow_byte_array =
        unsafe { solix_vm_alloc_byte_array(vm_pointer, std::ptr::null(), overflow_count) };
    assert_eq!(
        overflow_byte_array, 0,
        "Overflowing byte count must return null"
    );

    let overflow_array = unsafe { solix_vm_alloc_array(vm_pointer, (u32::MAX / 8) + 10, 1) };
    assert_eq!(
        overflow_array, 0,
        "Overflowing array count must return null"
    );

    let overflow_object = unsafe { solix_vm_alloc_object(vm_pointer, 0, (u32::MAX / 8) + 10) };
    assert_eq!(
        overflow_object, 0,
        "Overflowing object count must return null"
    );
}

#[test]
fn test_ffi_explicit_field_index_and_offset_with_many_fields() {
    let mut binary_program = BinaryProgram::new();
    let mut class_def = solix_common::CompiledClass::new("BigStruct", 55, None, 72);
    // 12 fields starting at offset 8 (offsets: 8, 12, 16, ..., 64)
    class_def.field_types = vec![
        (8, 5),   // index 0: i32
        (12, 5),  // index 1: i32
        (16, 5),  // index 2: i32
        (20, 5),  // index 3: i32
        (24, 5),  // index 4: i32
        (28, 5),  // index 5: i32
        (32, 5),  // index 6: i32
        (36, 5),  // index 7: i32
        (40, 5),  // index 8: i32 (collides with legacy < 8 threshold!)
        (44, 6),  // index 9: u32
        (48, 7),  // index 10: i64
        (56, 12), // index 11: ref
    ];
    binary_program.classes.push(class_def);

    let options = RuntimeOptions::new().with_binary(binary_program);
    let context = RuntimeContext::new(options).expect("construct runtime context");
    let mut virtual_machine = VirtualMachine::new(context);
    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut ctx = make_test_context(vm_pointer);
    let ctx_ptr = &mut ctx as *mut SolixVmContext as *mut c_void;

    let obj = unsafe { (ctx.alloc_object)(ctx_ptr, 55, 12) };
    assert_ne!(obj, 0);

    unsafe {
        // Indices >= 8 and small byte offsets (< 64) remain completely unambiguous.
        (ctx.set_field_i32_by_index)(ctx_ptr, obj, 8, -987_654);
        assert_eq!((ctx.get_field_i32_by_index)(ctx_ptr, obj, 8), -987_654);
        assert_eq!((ctx.get_field_i32_by_offset)(ctx_ptr, obj, 40), -987_654);

        (ctx.set_field_i32_by_offset)(ctx_ptr, obj, 8, 123_456);
        assert_eq!((ctx.get_field_i32_by_index)(ctx_ptr, obj, 0), 123_456);

        (ctx.write_field_u64_by_index)(ctx_ptr, obj, 10, 0x1122_3344_5566_7788);
        assert_eq!(
            (ctx.read_field_u64_by_index)(ctx_ptr, obj, 10),
            0x1122_3344_5566_7788
        );
        assert_eq!(
            (ctx.read_field_u64_by_offset)(ctx_ptr, obj, 48),
            0x1122_3344_5566_7788
        );

        let str_addr = (ctx.alloc_string)(ctx_ptr, b"field-ref".as_ptr(), 9);
        (ctx.write_field_u64_by_offset)(ctx_ptr, obj, 56, str_addr as u64);
        assert_eq!(
            (ctx.read_field_u64_by_index)(ctx_ptr, obj, 11),
            str_addr as u64
        );

        // Out-of-bounds index safely returns 0 without corrupting heap.
        assert_eq!((ctx.get_field_i32_by_index)(ctx_ptr, obj, 99), 0);
        assert_eq!((ctx.read_field_u64_by_index)(ctx_ptr, obj, 99), 0);
    }
}

#[test]
fn test_ffi_utf8_char_array_and_array_checked_overflow_guards() {
    let options = RuntimeOptions::new().with_binary(BinaryProgram::new());
    let context = RuntimeContext::new(options).expect("construct runtime context");
    let mut virtual_machine = VirtualMachine::new(context);
    let vm_pointer = &mut virtual_machine as *mut VirtualMachine as *mut c_void;
    let mut ctx = make_test_context(vm_pointer);
    let ctx_ptr = &mut ctx as *mut SolixVmContext as *mut c_void;

    let sample = "café 🚀 Solix Ω";
    let utf8_bytes = sample.as_bytes();
    let expected_chars = sample.chars().count() as u32;
    let chars_addr =
        unsafe { (ctx.alloc_chars)(ctx_ptr, utf8_bytes.as_ptr(), utf8_bytes.len() as u32) };
    assert_ne!(chars_addr, 0);

    // Element count matches Unicode scalar count (not UTF-8 byte count).
    assert_eq!(
        unsafe { (ctx.array_len)(ctx_ptr, chars_addr) },
        expected_chars
    );
    // Element 5 is '🚀' (U+1F680), preserving full Unicode scalar value.
    assert_eq!(
        unsafe { (ctx.array_get_u64)(ctx_ptr, chars_addr, 5) },
        '🚀' as u64
    );

    // Querying byte length returns exact UTF-8 byte length; partial & full reads succeed cleanly.
    let queried_len = unsafe { (ctx.read_bytes)(ctx_ptr, chars_addr, std::ptr::null_mut(), 0) };
    assert_eq!(queried_len as usize, utf8_bytes.len());

    let mut read_back = vec![0u8; queried_len as usize];
    let copied_len = unsafe {
        (ctx.read_bytes)(
            ctx_ptr,
            chars_addr,
            read_back.as_mut_ptr(),
            read_back.len() as u32,
        )
    };
    assert_eq!(copied_len as usize, utf8_bytes.len());
    assert_eq!(std::str::from_utf8(&read_back).ok(), Some(sample));

    // Checked arithmetic guards prevent overflow on huge array indices/addresses.
    assert_eq!(
        unsafe { (ctx.array_get_u64)(ctx_ptr, u32::MAX - 2, u32::MAX) },
        0
    );
    unsafe {
        (ctx.array_set_u64)(ctx_ptr, u32::MAX - 2, u32::MAX, 42);
    }
}

#[test]
fn test_issue_391_native_vtable_lookup_prefers_active_call_frame_binary() {
    use solix_common::bytecode::{CompiledClass, CompiledFunction, Instruction, OpCode};
    use solix_runtime::SolixCValue;
    use solix_runtime::value::Value;

    unsafe extern "C-unwind" fn probe_widget_vtable(
        vm_context: *mut c_void,
        _args: *const SolixCValue,
        _arg_count: u32,
        _out_error: *mut SolixCValue,
    ) -> SolixCValue {
        let class_name = std::ffi::CString::new("Widget").expect("valid cstr");
        let resolved_vtable =
            unsafe { solix_vm_get_class_vtable_id(vm_context, class_name.as_ptr()) };
        SolixCValue::i32_val(resolved_vtable as i32)
    }

    let mut alpha_bin = BinaryProgram::new();
    alpha_bin.package_name = "alpha_pkg".to_string();
    alpha_bin
        .classes
        .push(CompiledClass::new("alpha_pkg::Widget", 0, None, 8));
    let mut alpha_probe = CompiledFunction::new("alpha_pkg::run_probe", 0, 0, 2);
    let sym_idx = alpha_bin
        .constant_pool
        .add_string("alpha_pkg::probe_widget_vtable")
        .expect("cpool");
    alpha_probe.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        0,
        sym_idx,
        0,
        0,
    ));
    alpha_probe
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    alpha_bin.functions.push(alpha_probe);

    let mut beta_bin = BinaryProgram::new();
    beta_bin.package_name = "beta_pkg".to_string();
    beta_bin
        .classes
        .push(CompiledClass::new("beta_pkg::Helper", 0, None, 8));
    beta_bin
        .classes
        .push(CompiledClass::new("beta_pkg::Widget", 1, None, 16));
    let mut beta_probe = CompiledFunction::new("beta_pkg::run_probe", 0, 0, 2);
    let beta_sym_idx = beta_bin
        .constant_pool
        .add_string("beta_pkg::probe_widget_vtable")
        .expect("cpool");
    beta_probe.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        0,
        beta_sym_idx,
        0,
        0,
    ));
    beta_probe
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    beta_bin.functions.push(beta_probe);

    let options = RuntimeOptions::new()
        .with_binary(alpha_bin)
        .with_binary(beta_bin)
        .with_native_function("alpha_pkg::probe_widget_vtable", probe_widget_vtable)
        .with_native_function("beta_pkg::probe_widget_vtable", probe_widget_vtable);
    let context = RuntimeContext::new(options).expect("construct context");
    let alpha_expected_vtable = context
        .symbol_to_vtable_id
        .get("alpha_pkg::Widget")
        .expect("alpha Widget vtable")
        .0;
    let beta_expected_vtable = context
        .symbol_to_vtable_id
        .get("beta_pkg::Widget")
        .expect("beta Widget vtable")
        .0;
    assert_ne!(alpha_expected_vtable, beta_expected_vtable);

    let mut virtual_machine = VirtualMachine::new(context);
    let alpha_observed = virtual_machine
        .invoke_entry("alpha_pkg::run_probe", &[])
        .expect("invoke alpha_pkg::run_probe");
    assert_eq!(alpha_observed, Value::I32(alpha_expected_vtable as i32));

    let beta_observed = virtual_machine
        .invoke_entry("beta_pkg::run_probe", &[])
        .expect("invoke beta_pkg::run_probe");
    assert_eq!(beta_observed, Value::I32(beta_expected_vtable as i32));
}

#[test]
fn test_issue_446_ffi_cvalue_error_release_signed_array_and_arc_safety() {
    use solix_common::bytecode::CompiledClass;
    use solix_runtime::native::ffi::{SolixCValue, invoke_c_native};
    use solix_runtime::value::Value;

    // 1. SolixCValue(TAG_REF=5, 0) maps to Value::Null
    let null_ref_cval = SolixCValue {
        tag: 5,
        flags: 0,
        payload: 0,
    };
    assert_eq!(null_ref_cval.to_value(), Value::Null);

    // 2. invoke_c_native releases out_error guest string (zero leak)
    unsafe extern "C-unwind" fn c_error_callback(
        vm_ctx: *mut c_void,
        _args: *const SolixCValue,
        _arg_count: u32,
        out_error: *mut SolixCValue,
    ) -> SolixCValue {
        let ctx = unsafe { &*(vm_ctx as *const SolixVmContext) };
        let msg = b"boom from C";
        let err_addr = unsafe { (ctx.alloc_string)(ctx.vm_ptr, msg.as_ptr(), msg.len() as u32) };
        unsafe {
            *out_error = SolixCValue::ref_val(err_addr);
        }
        SolixCValue::null()
    }

    let mut binary = BinaryProgram::new();
    let mut cls = CompiledClass::new("Box", 1, None, 16);
    cls.reference_field_offsets.push(8);
    cls.field_names
        .push((8, "inner".to_string(), "string".to_string()));
    binary.classes.push(cls);

    let ctx =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("construct context");
    let mut vm = VirtualMachine::new(ctx);

    let err = invoke_c_native(c_error_callback, &mut vm, &[]).unwrap_err();
    assert!(matches!(
        err,
        solix_runtime::exceptions::RuntimeError::NativeFunctionError { .. }
    ));
    vm.verify_clean_memory()
        .expect("out_error guest string must be released without leaking");

    // 3. solix_vm_array_get_u64 sign-extends int8[] and int16[]
    let raw_vm_ptr = &mut vm as *mut VirtualMachine as *mut c_void;
    let mut ctx_wrapper = make_test_context(raw_vm_ptr);
    let ctx_ptr = &mut ctx_wrapper as *mut SolixVmContext as *mut c_void;

    let i8_arr = unsafe { solix_vm_alloc_array(ctx_ptr, 1, 1) };
    unsafe { solix_vm_array_set_u64(ctx_ptr, i8_arr, 0, (-7_i64) as u64) };
    let got_i8 = unsafe { solix_vm_array_get_u64(ctx_ptr, i8_arr, 0) } as i64;
    assert_eq!(got_i8, -7);
    vm.release_reference(i8_arr).expect("release i8_arr");

    // 4. solix_vm_array_set_u64 and solix_vm_write_field_u64 manage ARC cleanly
    let obj_addr = unsafe { solix_vm_alloc_object(ctx_ptr, 1, 2) };
    let s1 = unsafe { solix_vm_alloc_string(ctx_ptr, b"one".as_ptr(), 3) };
    let s2 = unsafe { solix_vm_alloc_string(ctx_ptr, b"two".as_ptr(), 3) };
    unsafe { solix_vm_write_field_u64_by_offset(ctx_ptr, obj_addr, 8, u64::from(s1)) };
    unsafe { solix_vm_write_field_u64_by_offset(ctx_ptr, obj_addr, 8, u64::from(s2)) };
    // Release local refs to s1, s2, and obj_addr; obj_addr's field holds s2 cleanly
    vm.release_reference(s1).expect("release s1 local");
    vm.release_reference(s2).expect("release s2 local");
    vm.release_reference(obj_addr).expect("release obj");

    vm.verify_clean_memory()
        .expect("FFI field overwrite must release old ref and inc_ref new ref");
}
