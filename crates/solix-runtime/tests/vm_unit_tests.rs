//! Pure virtual machine and memory runtime unit test suites.

#![deny(unsafe_op_in_unsafe_fn)]

#[path = "vm_unit/test_virtual_heap.rs"]
mod test_virtual_heap;

#[path = "vm_unit/test_object_model.rs"]
mod test_object_model;

#[path = "vm_unit/test_error_codes_and_entry_point.rs"]
mod test_error_codes_and_entry_point;

#[path = "vm_unit/test_exceptions.rs"]
mod test_exceptions;

#[path = "vm_unit/test_call_and_returns.rs"]
mod test_call_and_returns;

#[path = "vm_unit/test_closures_lambdas.rs"]
mod test_closures_lambdas;

#[path = "vm_unit/test_options_and_context.rs"]
mod test_options_and_context;

#[path = "vm_unit/test_control_flow.rs"]
mod test_control_flow;

#[path = "vm_unit/test_basic_dispatch.rs"]
mod test_basic_dispatch;

#[path = "vm_unit/test_arc_lifecycle.rs"]
mod test_arc_lifecycle;

#[path = "vm_unit/test_arithmetic_bitwise.rs"]
mod test_arithmetic_bitwise;

#[path = "vm_unit/test_arrays_tuples.rs"]
mod test_arrays_tuples;

#[path = "vm_unit/test_runtime_trap_coverage.rs"]
mod test_runtime_trap_coverage;
