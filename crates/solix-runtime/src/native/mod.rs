//! Host native FFI and core built-in functions.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod builtins;
pub mod ffi;
pub mod reflect_builtins;
pub mod registry;
pub mod sync_builtins;
pub mod thread_builtins;

pub use ffi::{
    LoadedSharedLibrary, NativeCFunctionPtr, RegisterJitIntrinsicCallback, RegisterNativeCallback,
    SharedLibraryLoader, SolixCValue, SolixRegisterJitIntrinsicsHook, SolixRegisterNativesHook,
    SolixVmContext, invoke_c_native, solix_vm_alloc_object, solix_vm_get_class_vtable_id,
    solix_vm_get_field_i32, solix_vm_get_field_i32_by_index, solix_vm_get_field_i32_by_offset,
    solix_vm_read_field_u64, solix_vm_read_field_u64_by_index, solix_vm_read_field_u64_by_offset,
    solix_vm_set_field_i32, solix_vm_set_field_i32_by_index, solix_vm_set_field_i32_by_offset,
    solix_vm_write_field_u64, solix_vm_write_field_u64_by_index,
    solix_vm_write_field_u64_by_offset, validate_platform_library_path,
};
pub use registry::{NativeCallback, NativeRegistry, UnboxedAbiType, UnboxedNativeSignature};

/// Registers an internal runtime builtin as an `extern "C-unwind"` C-ABI callback.
#[macro_export]
macro_rules! register_c_builtin {
    ($registry:expr, $name:expr, $impl_fn:ident) => {{
        unsafe extern "C-unwind" fn c_builtin_wrapper(
            vm_context: *mut std::ffi::c_void,
            args: *const $crate::native::SolixCValue,
            arg_count: u32,
            out_error: *mut $crate::native::SolixCValue,
        ) -> $crate::native::SolixCValue {
            unsafe {
                $crate::native::ffi::dispatch_internal_c_builtin(
                    vm_context, args, arg_count, out_error, $impl_fn,
                )
            }
        }
        $registry.register($name, c_builtin_wrapper);
    }};
}
