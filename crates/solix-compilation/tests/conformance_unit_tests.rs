//! Pure compiler diagnostic, modifier, and pipeline unit test suites.

#![forbid(unsafe_code)]

pub mod common;

#[path = "conformance/test_diagnostics_consistency.rs"]
mod test_diagnostics_consistency;

#[path = "conformance/test_error_code_coverage.rs"]
mod test_error_code_coverage;

#[path = "conformance/test_extern_declarations.rs"]
mod test_extern_declarations;

#[path = "conformance/test_granular_binder_diagnostics.rs"]
mod test_granular_binder_diagnostics;

#[path = "conformance/test_granular_parser_diagnostics.rs"]
mod test_granular_parser_diagnostics;

#[path = "conformance/test_modifier_matrix.rs"]
mod test_modifier_matrix;

#[path = "conformance/test_pipeline_customization.rs"]
mod test_pipeline_customization;
