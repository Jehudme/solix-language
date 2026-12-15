//! Cross-crate compile-to-runtime E2E integration tests.

#![deny(unsafe_op_in_unsafe_fn)]

#[path = "runtime/test_native_ffi.rs"]
mod test_native_ffi;

#[path = "runtime/test_multi_binary_dynamic_linking.rs"]
mod test_multi_binary_dynamic_linking;

#[path = "runtime/test_stdlib_collections_weak_arc.rs"]
mod test_stdlib_collections_weak_arc;
