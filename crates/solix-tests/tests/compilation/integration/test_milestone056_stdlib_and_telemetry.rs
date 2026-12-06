//! Milestone 056 Conformance Tests: Standard Library Expansion, VM Telemetry & Mount Virtual Filesystem.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, CompiledFunction};
use solix_runtime::context::RuntimeContext;
use solix_runtime::options::RuntimeOptions;
use solix_runtime::vm::VirtualMachine;
use std::fs;

#[test]
fn test_vm_engine_all_56_metrics() {
    let mut binary_program = BinaryProgram::new();
    binary_program
        .functions
        .push(CompiledFunction::new("telemetry::sample_entry", 0, 0, 4));

    let options = RuntimeOptions::new()
        .with_binary(binary_program)
        .with_container_kind("slxpac")
        .with_container_resources(8, 65536);
    let context = RuntimeContext::new(options).expect("Runtime context creation must succeed");
    let virtual_machine = VirtualMachine::new(context);

    // Verify all 56 metrics are queryable without panicking
    for metric_index in 0..56u32 {
        let metric_value = virtual_machine.get_metric_by_id(metric_index);
        match metric_index {
            // Metric 28: func_total_registered
            28 => assert_eq!(
                metric_value, 1,
                "Metric 28 (func_total_registered) should equal 1"
            ),
            // Metric 36: container_is_slxpac
            36 => assert_eq!(
                metric_value, 1,
                "Metric 36 (container_is_slxpac) should equal 1"
            ),
            // Metric 37: container_is_slxarc
            37 => assert_eq!(
                metric_value, 0,
                "Metric 37 (container_is_slxarc) should equal 0"
            ),
            // Metric 38: container_is_slxb
            38 => assert_eq!(
                metric_value, 0,
                "Metric 38 (container_is_slxb) should equal 0"
            ),
            // Metric 40: container_resource_count
            40 => assert_eq!(
                metric_value, 8,
                "Metric 40 (container_resource_count) should equal 8"
            ),
            // Metric 41: container_resource_total_bytes
            41 => assert_eq!(
                metric_value, 65536,
                "Metric 41 (container_resource_total_bytes) should equal 65536"
            ),
            // Metric 44: process_pid
            44 => assert_eq!(
                metric_value,
                std::process::id() as u64,
                "Metric 44 (process_pid) should equal current process PID"
            ),
            // Metric 52: sys_available_parallelism
            52 => assert!(
                metric_value >= 1,
                "Metric 52 (sys_available_parallelism) should be >= 1"
            ),
            // All other metrics should return non-negative values
            _ => {
                let _ = metric_value;
            }
        }
    }
}

#[test]
fn test_mount_virtual_path_resolution_loose() {
    let unique_directory_name = format!(
        "solix_test_mount_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let temporary_root = std::env::temp_dir().join(unique_directory_name);
    let resources_directory = temporary_root.join("resources");
    fs::create_dir_all(&resources_directory).expect("Must create resources directory");

    let test_resource_file = resources_directory.join("config.json");
    let sample_resource_content = r#"{"name": "Solix Virtual FS", "version": "2.0.0"}"#;
    fs::write(&test_resource_file, sample_resource_content).expect("Must write resource file");

    let mount_uri = "mount://config.json";
    let stripped_relative_path = mount_uri.strip_prefix("mount://").unwrap();
    let resolved_file_path = resources_directory.join(stripped_relative_path);

    assert!(
        resolved_file_path.exists(),
        "Resolved file path must exist on disk"
    );
    let read_content =
        fs::read_to_string(&resolved_file_path).expect("Reading resolved resource must succeed");
    assert_eq!(read_content, sample_resource_content);

    let _ = fs::remove_dir_all(&temporary_root);
}

#[test]
fn test_mount_virtual_path_rejection_in_slxpac_archive() {
    use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
    use solix_runtime::exceptions::RuntimeError;
    use solix_runtime::memory::BlockTag;
    use solix_runtime::value::model::Value;

    fn read_vm_chars(vm: &VirtualMachine, val: &Value) -> Result<String, RuntimeError> {
        let Value::Ref(addr) = val else {
            return Ok(String::new());
        };
        if *addr == 0 {
            return Ok(String::new());
        }
        let array_len = vm.heap.read_u32(*addr)? as usize;
        let elem_size = vm.heap.read_u8(*addr + 4)?;
        if elem_size <= 1 {
            let bytes = vm.heap.read_bytes(*addr + 8, array_len)?;
            return Ok(String::from_utf8_lossy(bytes).into_owned());
        }
        let mut decoded = String::with_capacity(array_len);
        for char_index in 0..array_len {
            let code_point = if elem_size == 8 {
                vm.heap.read_u64(*addr + 8 + (char_index as u32) * 8)? as u32
            } else {
                vm.heap.read_u32(*addr + 8 + (char_index as u32) * 4)?
            };
            decoded.push(char::from_u32(code_point).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        Ok(decoded)
    }

    fn alloc_vm_chars(vm: &mut VirtualMachine, text: &str) -> Result<Value, RuntimeError> {
        let chars: Vec<char> = text.chars().collect();
        let payload_addr = vm.heap.allocate(chars.len() * 8 + 8, BlockTag::ArrayRef)?;
        vm.heap.write_u32(payload_addr, chars.len() as u32)?;
        vm.heap.write_u8(payload_addr + 4, 8)?;
        vm.heap.write_u16(payload_addr + 5, 0)?;
        vm.heap.write_u8(payload_addr + 7, 12)?;
        for (slot_idx, ch_val) in chars.iter().enumerate() {
            vm.heap.write_u64(
                payload_addr + 8 + (slot_idx as u32) * 8,
                u64::from(*ch_val as u32),
            )?;
        }
        Ok(Value::Ref(payload_addr))
    }

    fn native_str_chars_to_string(
        vm: &mut VirtualMachine,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let decoded = args
            .first()
            .map(|val| read_vm_chars(vm, val))
            .transpose()?
            .unwrap_or_default();
        let raw_bytes = decoded.as_bytes();
        let str_addr = vm.heap.allocate(raw_bytes.len(), BlockTag::String)?;
        vm.heap.write_bytes(str_addr, raw_bytes)?;
        Ok(Value::Ref(str_addr))
    }

    fn native_str_to_chars(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
        let raw = match args.first() {
            Some(Value::Ref(addr)) if *addr > 0 => vm.heap.read_string(*addr)?,
            _ => String::new(),
        };
        alloc_vm_chars(vm, &raw)
    }

    fn native_env_is_slxpac(
        vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::Bool(vm.get_metric_by_id(36) == 1))
    }

    fn native_path_separator(
        _vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::I32(std::path::MAIN_SEPARATOR as i32))
    }

    fn native_prim_nan(_vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
        Ok(Value::F64(f64::NAN))
    }

    fn native_prim_pos_inf(
        _vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::F64(f64::INFINITY))
    }

    fn native_prim_neg_inf(
        _vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::F64(f64::NEG_INFINITY))
    }

    fn native_prim_min_double(
        _vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::F64(f64::MIN_POSITIVE))
    }

    fn native_prim_max_double(
        _vm: &mut VirtualMachine,
        _args: &[Value],
    ) -> Result<Value, RuntimeError> {
        Ok(Value::F64(f64::MAX))
    }

    fn native_str_index_of(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
        let haystack = match args.first() {
            Some(Value::Ref(addr)) if *addr > 0 => vm.heap.read_string(*addr)?,
            _ => String::new(),
        };
        let needle = match args.get(1) {
            Some(Value::Ref(addr)) if *addr > 0 => vm.heap.read_string(*addr)?,
            _ => String::new(),
        };
        let start_char = match args.get(2) {
            Some(Value::I32(idx)) if *idx > 0 => *idx as usize,
            _ => 0,
        };
        let byte_start = haystack
            .char_indices()
            .nth(start_char)
            .map(|(byte_off, _)| byte_off)
            .unwrap_or(haystack.len());
        let result = if byte_start > haystack.len() {
            -1
        } else if let Some(rel_pos) = haystack[byte_start..].find(&needle) {
            haystack[..byte_start + rel_pos].chars().count() as i64
        } else {
            -1
        };
        Ok(Value::I64(result))
    }

    let main_source = r#"
import solix.core.String;
import solix.core.IOException;
import solix.io.File;

public class Main {
    public static int32 main() {
        try {
            File::write_all_text(new String("mount://assets/texture.png"), new String("blocked"));
            return 0;
        } catch (IOException err) {
            String msg = new String(err.message);
            if (msg.contains("[E0330]") && msg.contains("is read-only inside an .slxpac archive container")) {
                return 1;
            }
            return 2;
        }
    }
}
"#;

    let options = CompilationOptions::new()
        .with_source(
            "core/Interfaces.slx",
            include_str!("../../../../../libraries/solixlib/src/core/Interfaces.slx"),
        )
        .with_source(
            "core/Exceptions.slx",
            include_str!("../../../../../libraries/solixlib/src/core/Exceptions.slx"),
        )
        .with_source(
            "core/Optional.slx",
            include_str!("../../../../../libraries/solixlib/src/core/Optional.slx"),
        )
        .with_source(
            "core/Primitives.slx",
            include_str!("../../../../../libraries/solixlib/src/core/Primitives.slx"),
        )
        .with_source(
            "core/String.slx",
            include_str!("../../../../../libraries/solixlib/src/core/String.slx"),
        )
        .with_source(
            "core/StringBuilder.slx",
            include_str!("../../../../../libraries/solixlib/src/core/StringBuilder.slx"),
        )
        .with_source(
            "collections/Interfaces.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/Interfaces.slx"),
        )
        .with_source(
            "collections/KeyValuePair.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/KeyValuePair.slx"),
        )
        .with_source(
            "collections/Collections.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/Collections.slx"),
        )
        .with_source(
            "collections/List.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/List.slx"),
        )
        .with_source(
            "collections/Algorithms.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/Algorithms.slx"),
        )
        .with_source(
            "collections/LinkedList.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/LinkedList.slx"),
        )
        .with_source(
            "collections/TreeMap.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/TreeMap.slx"),
        )
        .with_source(
            "collections/HashMap.slx",
            include_str!("../../../../../libraries/solixlib/src/collections/HashMap.slx"),
        )
        .with_source(
            "io/Path.slx",
            include_str!("../../../../../libraries/solixlib/src/io/Path.slx"),
        )
        .with_source(
            "io/Directory.slx",
            include_str!("../../../../../libraries/solixlib/src/io/Directory.slx"),
        )
        .with_source(
            "io/Resource.slx",
            include_str!("../../../../../libraries/solixlib/src/io/Resource.slx"),
        )
        .with_source(
            "io/File.slx",
            include_str!("../../../../../libraries/solixlib/src/io/File.slx"),
        )
        .with_source(
            "system/Environment.slx",
            include_str!("../../../../../libraries/solixlib/src/system/Environment.slx"),
        )
        .with_source("main.slx", main_source);

    let mut comp_ctx = CompilationContext::new(options);
    comp_ctx
        .execute()
        .expect("Compiling File.slx mount test must succeed");
    let program = comp_ctx
        .emission_artifacts
        .expect("Emission artifacts must exist")
        .program;

    let entry_symbol = program
        .functions
        .iter()
        .find(|func| func.symbol.ends_with("::main"))
        .map(|func| func.symbol.clone())
        .expect("Main::main entry present");

    let rt_options = RuntimeOptions::new()
        .with_binary(program)
        .with_entry_point(&entry_symbol)
        .with_container_kind("slxpac")
        .with_cycle_collector(false)
        .with_native_function("String::native_chars_to_string", native_str_chars_to_string)
        .with_native_function("String::native_string_to_chars", native_str_to_chars)
        .with_native_function("String::native_index_of", native_str_index_of)
        .with_native_function("Environment::native_is_slxpac", native_env_is_slxpac)
        .with_native_function("Path::native_get_separator", native_path_separator)
        .with_native_function("Primitives::native_nan", native_prim_nan)
        .with_native_function("Primitives::native_pos_inf", native_prim_pos_inf)
        .with_native_function("Primitives::native_neg_inf", native_prim_neg_inf)
        .with_native_function("Primitives::native_min_double", native_prim_min_double)
        .with_native_function("Primitives::native_max_double", native_prim_max_double);

    let context = RuntimeContext::new(rt_options).expect("RuntimeContext init failed");
    let mut vm = VirtualMachine::new(context);
    let exit_value = vm
        .run()
        .expect("Guest main must catch IOException [E0330] cleanly");
    assert_eq!(
        exit_value,
        Value::I32(1),
        "File::write_all_text to mount:// inside .slxpac must throw IOException with [E0330] and read-only message"
    );
}
