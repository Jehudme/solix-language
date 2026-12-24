//! Semantic analysis (binder) phase module.

#![forbid(unsafe_code)]

pub mod attr_diagnostics;
pub mod attributes;
#[allow(clippy::module_inception)]
pub mod binder;
pub mod call_normalizer;
pub mod conditional;
pub mod layout;
pub mod monomorphizer;
pub mod passes;
pub mod symbols;
pub mod type_resolver;
pub mod warnings;

pub use attributes::ResolvedAttributeMap;
pub use binder::{BindingArtifacts, BindingMetaData, bind, bind_context, bind_incremental};
pub use call_normalizer::normalize_call_sites;
pub use layout::ClassLayout;
pub use monomorphizer::{GenericBlueprint, GenericBlueprintRegistry};
pub use symbols::{ImportEntry, LocalSymbolEntry, SymbolEntry, SymbolId, SymbolKind, SymbolTable};
pub use type_resolver::resolve_type_annotation;
pub use warnings::analyze_warnings;
