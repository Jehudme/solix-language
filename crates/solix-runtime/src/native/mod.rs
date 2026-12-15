//! Host native FFI and core built-in functions.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod builtins;
pub mod ffi;
pub mod registry;
pub mod sync_builtins;
pub mod thread_builtins;

pub use ffi::{
    LoadedSharedLibrary, NativeCFunctionPtr, RegisterNativeCallback, SharedLibraryLoader,
    SolixCValue, SolixRegisterNativesHook, SolixVmContext, invoke_c_native, solix_vm_alloc_object,
    solix_vm_get_class_vtable_id, solix_vm_get_field_i32, solix_vm_get_field_i32_by_index,
    solix_vm_get_field_i32_by_offset, solix_vm_read_field_u64, solix_vm_read_field_u64_by_index,
    solix_vm_read_field_u64_by_offset, solix_vm_set_field_i32, solix_vm_set_field_i32_by_index,
    solix_vm_set_field_i32_by_offset, solix_vm_write_field_u64, solix_vm_write_field_u64_by_index,
    solix_vm_write_field_u64_by_offset, validate_platform_library_path,
};
pub use registry::{
    NativeCallback, NativeFunction, NativeRegistry, UnboxedAbiType, UnboxedNativeSignature,
};
