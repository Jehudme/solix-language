//! Official Foreign Function Interface (FFI) SDK and safe abstractions for Solix.
//!
//! Provides the stable C-ABI tagged value structure (`SolixCValue`), VM context
//! accessor functions, safe marshaling helpers, and the `solix_export!` registration
//! macro for authoring native shared library extensions in Rust.

pub mod context;
pub mod registry;
pub mod value;

pub use context::{
    SOLIX_ARRAY_TAG_BOOL, SOLIX_ARRAY_TAG_CHAR, SOLIX_ARRAY_TAG_F32, SOLIX_ARRAY_TAG_F64,
    SOLIX_ARRAY_TAG_I8, SOLIX_ARRAY_TAG_I16, SOLIX_ARRAY_TAG_I32, SOLIX_ARRAY_TAG_I64,
    SOLIX_ARRAY_TAG_REF, SOLIX_ARRAY_TAG_U8, SOLIX_ARRAY_TAG_U16, SOLIX_ARRAY_TAG_U32,
    SOLIX_ARRAY_TAG_U64, SOLIX_FFI_ABI_VERSION, SOLIX_VM_CONTEXT_MAGIC, SolixVmContext,
};
pub use registry::{
    AbiType, JitIntrinsic, JitIntrinsicRegistry, NativeCFunctionPtr, NativeRegistry,
    RegisterJitIntrinsicCallback, RegisterNativeCallback, SOLIX_ABI_FLAG_INSTANCE,
    SOLIX_ABI_FLAG_THIS_REF, SOLIX_ABI_FLAG_VM_CTX, invoke_caught,
};
pub use value::{SolixCValue, TAG_BOOL, TAG_F64, TAG_FNPTR, TAG_I32, TAG_I64, TAG_NULL, TAG_REF};
