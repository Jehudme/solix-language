//! Automated 1-to-1 C/Rust ABI layout and version parity tests for `solix_ffi.h` and `solix-ffi`.

use solix_ffi::{SOLIX_FFI_ABI_VERSION, SOLIX_VM_CONTEXT_MAGIC, SolixCValue, SolixVmContext};
use std::ffi::c_void;
use std::fs;
use std::mem::{offset_of, size_of};
use std::path::Path;

fn parse_c_vm_context_fields(header: &str) -> Vec<String> {
    let start = header
        .find("typedef struct SolixVmContext {")
        .expect("SolixVmContext typedef in solix_ffi.h");
    let body_start = start + "typedef struct SolixVmContext {".len();
    let end = header[body_start..]
        .find("} SolixVmContext;")
        .expect("end of SolixVmContext typedef");
    let body = &header[body_start..body_start + end];

    let mut fields = Vec::new();
    let mut depth = 0usize;
    let mut current = String::new();
    for ch in body.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(ch);
            }
            ';' if depth == 0 => {
                let stmt = current.trim();
                if !stmt.is_empty() {
                    // Either `type name` or `ret (*name)(args...)`
                    if let Some(fn_idx) = stmt.find("(*") {
                        let rest = &stmt[fn_idx + 2..];
                        let end_name = rest.find(')').expect("closing paren on fn ptr");
                        fields.push(rest[..end_name].trim().to_string());
                    } else {
                        let name = stmt
                            .split_whitespace()
                            .last()
                            .expect("field name")
                            .trim_start_matches('*');
                        fields.push(name.to_string());
                    }
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    fields
}

#[test]
fn test_solix_vm_context_c_header_parity_and_offsets() {
    let header_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ffi/c/include/solix_ffi.h");
    let header = fs::read_to_string(&header_path).expect("read ffi/c/include/solix_ffi.h");

    assert!(
        header.contains(&format!(
            "#define SOLIX_FFI_ABI_VERSION  UINT32_C({SOLIX_FFI_ABI_VERSION})"
        )) || header.contains(&format!(
            "#define SOLIX_FFI_ABI_VERSION UINT32_C({SOLIX_FFI_ABI_VERSION})"
        )),
        "SOLIX_FFI_ABI_VERSION mismatch between solix_ffi.h and solix-ffi"
    );

    let c_fields = parse_c_vm_context_fields(&header);
    let expected_rust_fields = vec![
        "magic",
        "abi_version",
        "struct_size",
        "vm_ptr",
        "get_field_i32",
        "set_field_i32",
        "read_bytes",
        "alloc_string",
        "alloc_chars",
        "alloc_byte_array",
        "alloc_array",
        "array_len",
        "array_get_u64",
        "array_set_u64",
        "alloc_object",
        "read_field_u64",
        "write_field_u64",
        "get_class_vtable_id",
        "get_vm_metric",
        "collect_cycles",
        "set_cycle_threshold",
        "get_field_i32_by_index",
        "set_field_i32_by_index",
        "get_field_i32_by_offset",
        "set_field_i32_by_offset",
        "read_field_u64_by_index",
        "write_field_u64_by_index",
        "read_field_u64_by_offset",
        "write_field_u64_by_offset",
        "is_stop_requested",
        "is_fiber_mode",
        "fiber_yield",
        "fiber_sleep_ms",
        "run_blocking",
    ];
    assert_eq!(
        c_fields, expected_rust_fields,
        "SolixVmContext field list drifted from ffi/c/include/solix_ffi.h"
    );

    assert_eq!(size_of::<SolixCValue>(), 16);
    assert_eq!(offset_of!(SolixCValue, tag), 0);
    assert_eq!(offset_of!(SolixCValue, flags), 4);
    assert_eq!(offset_of!(SolixCValue, payload), 8);

    assert_eq!(offset_of!(SolixVmContext, magic), 0);
    assert_eq!(offset_of!(SolixVmContext, abi_version), 8);
    assert_eq!(offset_of!(SolixVmContext, struct_size), 12);
    assert_eq!(offset_of!(SolixVmContext, vm_ptr), 16);
    assert_eq!(
        size_of::<SolixVmContext>(),
        size_of::<u64>() * 2 + size_of::<*const c_void>() * 31
    );
    assert_eq!(offset_of!(SolixVmContext, is_stop_requested), 224);
    assert_eq!(offset_of!(SolixVmContext, is_fiber_mode), 232);
    assert_eq!(offset_of!(SolixVmContext, fiber_yield), 240);
    assert_eq!(offset_of!(SolixVmContext, fiber_sleep_ms), 248);
    assert_eq!(offset_of!(SolixVmContext, run_blocking), 256);
}

#[test]
fn test_negative_vm_context_rejects_bad_abi_version_or_undersized_struct() {
    extern "C" fn stub_get_i32(_: *mut c_void, _: u32, _: u32) -> i32 {
        0
    }
    extern "C" fn stub_set_i32(_: *mut c_void, _: u32, _: u32, _: i32) {}
    extern "C" fn stub_read_bytes(_: *mut c_void, _: u32, _: *mut u8, _: u32) -> u32 {
        0
    }
    extern "C" fn stub_alloc_bytes(_: *mut c_void, _: *const u8, _: u32) -> u32 {
        0
    }
    extern "C" fn stub_alloc_arr(_: *mut c_void, _: u32, _: u8) -> u32 {
        0
    }
    extern "C" fn stub_arr_len(_: *mut c_void, _: u32) -> u32 {
        0
    }
    extern "C" fn stub_arr_get(_: *mut c_void, _: u32, _: u32) -> u64 {
        0
    }
    extern "C" fn stub_arr_set(_: *mut c_void, _: u32, _: u32, _: u64) {}
    extern "C" fn stub_alloc_obj(_: *mut c_void, _: u32, _: u32) -> u32 {
        0
    }
    extern "C" fn stub_read_u64(_: *mut c_void, _: u32, _: u32) -> u64 {
        0
    }
    extern "C" fn stub_write_u64(_: *mut c_void, _: u32, _: u32, _: u64) {}
    extern "C" fn stub_vtable(_: *mut c_void, _: *const std::ffi::c_char) -> u32 {
        0
    }
    extern "C" fn stub_metric(_: *mut c_void, _: u32) -> u64 {
        0
    }
    extern "C" fn stub_collect(_: *mut c_void) -> u64 {
        0
    }
    extern "C" fn stub_threshold(_: *mut c_void, _: u32) {}
    extern "C" fn stub_stop(_: *mut c_void) -> i32 {
        0
    }
    extern "C" fn stub_yield(_: *mut c_void) {}
    extern "C" fn stub_sleep(_: *mut c_void, _: u64) {}
    extern "C" fn stub_run_blocking(
        _: *mut c_void,
        _: unsafe extern "C" fn(*mut c_void),
        _: *mut c_void,
    ) {
    }

    let mut dummy_vm = 1u8;
    let mut ctx = SolixVmContext {
        magic: SOLIX_VM_CONTEXT_MAGIC,
        abi_version: SOLIX_FFI_ABI_VERSION + 1,
        struct_size: size_of::<SolixVmContext>() as u32,
        vm_ptr: (&mut dummy_vm as *mut u8).cast::<c_void>(),
        get_field_i32: stub_get_i32,
        set_field_i32: stub_set_i32,
        read_bytes: stub_read_bytes,
        alloc_string: stub_alloc_bytes,
        alloc_chars: stub_alloc_bytes,
        alloc_byte_array: stub_alloc_bytes,
        alloc_array: stub_alloc_arr,
        array_len: stub_arr_len,
        array_get_u64: stub_arr_get,
        array_set_u64: stub_arr_set,
        alloc_object: stub_alloc_obj,
        read_field_u64: stub_read_u64,
        write_field_u64: stub_write_u64,
        get_class_vtable_id: stub_vtable,
        get_vm_metric: stub_metric,
        collect_cycles: stub_collect,
        set_cycle_threshold: stub_threshold,
        get_field_i32_by_index: stub_get_i32,
        set_field_i32_by_index: stub_set_i32,
        get_field_i32_by_offset: stub_get_i32,
        set_field_i32_by_offset: stub_set_i32,
        read_field_u64_by_index: stub_read_u64,
        write_field_u64_by_index: stub_write_u64,
        read_field_u64_by_offset: stub_read_u64,
        write_field_u64_by_offset: stub_write_u64,
        is_stop_requested: stub_stop,
        is_fiber_mode: stub_stop,
        fiber_yield: stub_yield,
        fiber_sleep_ms: stub_sleep,
        run_blocking: stub_run_blocking,
    };

    assert!(
        unsafe { SolixVmContext::validate((&mut ctx as *mut SolixVmContext).cast()) }.is_none(),
        "mismatched abi_version must be rejected"
    );

    ctx.abi_version = SOLIX_FFI_ABI_VERSION;
    ctx.struct_size = (size_of::<SolixVmContext>() - 8) as u32;
    assert!(
        unsafe { SolixVmContext::validate((&mut ctx as *mut SolixVmContext).cast()) }.is_none(),
        "undersized struct_size must be rejected"
    );
}
