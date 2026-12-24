//! Content-addressed `<pkg>#<sha256_16>::...` external symbol mangling for emitted bytecode.

#![forbid(unsafe_code)]

use solix_common::bytecode::{
    BinaryProgram, CTOR_SYMBOL, mangle_external_symbol, parse_hashed_symbol_prefix,
    qualify_with_package,
};
use solix_common::types::Type;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
struct DepTarget {
    package_name: String,
    sha256_16: String,
    canonical_symbol: String,
}

/// Resolves and mangles external dependency class, function, static, and parameter type references
/// with `<pkg>#<sha256_16>::...` using each dependency binary's single-pass `content_sha256`.
#[derive(Debug, Clone, Default)]
pub struct ExternalSymbolMangler {
    dep_hashes: HashMap<String, String>,
    class_targets: HashMap<String, DepTarget>,
    enum_targets: HashMap<String, DepTarget>,
    function_targets: HashMap<String, DepTarget>,
    static_targets: HashMap<String, DepTarget>,
    local_symbols: HashSet<String>,
}

fn is_builtin_or_primitive_name(name: &str) -> bool {
    matches!(
        name,
        "void"
            | "bool"
            | "char"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "float32"
            | "float64"
            | "f32"
            | "f64"
            | "i32"
            | "i64"
            | "string"
            | "String"
            | "std::string"
            | "std.string"
            | "any"
            | "null"
    )
}

fn is_builtin_prelude_symbol(normalized: &str) -> bool {
    let base = normalized.split('<').next().unwrap_or(normalized);
    [
        "Object",
        "Exception",
        "RuntimeException",
        "ArithmeticException",
        "NullPointerException",
        "IndexOutOfBoundsException",
        "InvalidCastException",
        "ArrayStoreException",
        "OutOfMemoryException",
        "StackOverflowError",
        "AssertionError",
        "ThreadState",
        "ThreadPriority",
        "ThreadInterruptedException",
        "ThreadAbortError",
        "ThreadStateException",
        "Thread",
        "LockPoisonedException",
        "LockStateException",
        "Atomic",
        "Mutex",
        "ReadLock",
        "WriteLock",
        "ConditionVariable",
        "Attribute",
        "RetentionPolicy",
        "AttributeTarget",
        "Retention",
        "Target",
        "Repeatable",
        "Requires",
        "ConflictsWith",
        "Conditional",
        "InlineMode",
        "JitMode",
        "Keep",
        "Inline",
        "Jit",
        "EntryPoint",
        "Deprecated",
        "Suppress",
        "MustUse",
        "Experimental",
        "Generated",
        "PrimitiveNumber",
        "PrimitiveArray",
        "PrimitiveNumberArray",
    ]
    .iter()
    .any(|name| {
        let core_prefix = format!("solix::core::{name}");
        let pkg_prefix = format!("solix::{name}");
        base == *name
            || base.starts_with(&format!("{name}::"))
            || base == core_prefix
            || base.starts_with(&format!("{core_prefix}::"))
            || base == pkg_prefix
            || base.starts_with(&format!("{pkg_prefix}::"))
    })
}

fn clean_function_base(symbol: &str) -> &str {
    let without_sig = symbol.split('(').next().unwrap_or(symbol);
    if let Some((base_part, arity_part)) = without_sig.rsplit_once('/')
        && arity_part.parse::<usize>().is_ok()
    {
        return base_part;
    }
    without_sig
}

fn insert_target_aliases(
    map: &mut HashMap<String, DepTarget>,
    package_name: &str,
    sha256_16: &str,
    raw_symbol: &str,
) {
    let normalized = raw_symbol.replace('.', "::");
    if is_builtin_prelude_symbol(&normalized) {
        return;
    }
    let canonical = qualify_with_package(package_name, &normalized);
    let target = DepTarget {
        package_name: package_name.to_string(),
        sha256_16: sha256_16.to_string(),
        canonical_symbol: canonical.clone(),
    };
    map.insert(canonical.clone(), target.clone());
    map.insert(normalized.clone(), target.clone());

    if let Some(after_pkg) = canonical.strip_prefix(&format!("{package_name}::")) {
        map.entry(after_pkg.to_string())
            .or_insert_with(|| target.clone());
    }
    if let Some(leaf) = canonical.rsplit("::").next()
        && leaf != CTOR_SYMBOL
        && !leaf.starts_with('@')
    {
        map.entry(leaf.to_string()).or_insert(target);
    }
}

impl ExternalSymbolMangler {
    /// Builds a mangler index from loaded dependency binaries and the local binary's symbol set.
    #[must_use]
    pub fn from_dependencies(
        dependency_binaries: &[BinaryProgram],
        local_symbols: HashSet<String>,
    ) -> Self {
        let mut mangler = Self {
            dep_hashes: HashMap::new(),
            class_targets: HashMap::new(),
            enum_targets: HashMap::new(),
            function_targets: HashMap::new(),
            static_targets: HashMap::new(),
            local_symbols,
        };

        for dep in dependency_binaries {
            let raw_pkg = if !dep.package_name.trim().is_empty() {
                dep.package_name.as_str()
            } else {
                dep.export_manifest.package_name.as_str()
            };
            let pkg = raw_pkg.trim().replace('.', "::");
            if pkg.is_empty() {
                continue;
            }
            let sha256_16 = dep.sha256_prefix_16();
            if sha256_16.is_empty() {
                continue;
            }
            mangler.dep_hashes.insert(pkg.clone(), sha256_16.clone());

            for cls in &dep.classes {
                let base_cls = cls.symbol.split('<').next().unwrap_or(&cls.symbol);
                insert_target_aliases(&mut mangler.class_targets, &pkg, &sha256_16, base_cls);
            }
            for cls in &dep.export_manifest.exported_classes {
                insert_target_aliases(&mut mangler.class_targets, &pkg, &sha256_16, &cls.symbol);
            }
            for enum_decl in &dep.export_manifest.exported_enums {
                insert_target_aliases(&mut mangler.enum_targets, &pkg, &sha256_16, &enum_decl.name);
            }
            for func in &dep.functions {
                let base_fn = clean_function_base(&func.symbol);
                insert_target_aliases(&mut mangler.function_targets, &pkg, &sha256_16, base_fn);
            }
            for exp_fn in &dep.export_manifest.exported_functions {
                let base_fn = clean_function_base(&exp_fn.symbol);
                insert_target_aliases(&mut mangler.function_targets, &pkg, &sha256_16, base_fn);
            }
            for cls in &dep.export_manifest.exported_classes {
                for method in &cls.methods {
                    let base_fn = clean_function_base(&method.symbol);
                    insert_target_aliases(&mut mangler.function_targets, &pkg, &sha256_16, base_fn);
                }
            }
            for (static_sym, _) in &dep.static_symbols_map {
                insert_target_aliases(&mut mangler.static_targets, &pkg, &sha256_16, static_sym);
            }
            for exp_static in &dep.export_manifest.exported_statics {
                insert_target_aliases(
                    &mut mangler.static_targets,
                    &pkg,
                    &sha256_16,
                    &exp_static.symbol,
                );
            }
        }

        mangler
    }

    fn find_package_owner(&self, normalized_symbol: &str) -> Option<(&str, &str)> {
        if is_builtin_prelude_symbol(normalized_symbol) {
            return None;
        }
        let mut best_match: Option<(&str, &str)> = None;
        for (pkg, hash16) in &self.dep_hashes {
            if (normalized_symbol == pkg || normalized_symbol.starts_with(&format!("{pkg}::")))
                && best_match.is_none_or(|(best_pkg, _)| pkg.len() > best_pkg.len())
            {
                best_match = Some((pkg.as_str(), hash16.as_str()));
            }
        }
        best_match
    }

    fn is_local_name(&self, name: &str) -> bool {
        let normalized = name.replace('.', "::");
        self.local_symbols.contains(name) || self.local_symbols.contains(&normalized)
    }

    fn mangle_type_name(&self, raw_name: &str) -> String {
        let trimmed = raw_name.trim();
        if trimmed.is_empty()
            || is_builtin_or_primitive_name(trimmed)
            || parse_hashed_symbol_prefix(trimmed).is_some()
        {
            return trimmed.to_string();
        }
        let normalized = trimmed.replace('.', "::");
        if is_builtin_prelude_symbol(&normalized) {
            return trimmed.to_string();
        }
        if let Some((pkg, hash16)) = self.find_package_owner(&normalized) {
            return mangle_external_symbol(pkg, hash16, &normalized);
        }
        if self.is_local_name(&normalized) {
            return trimmed.to_string();
        }
        let simple = normalized.rsplit("::").next().unwrap_or(&normalized);
        if let Some(target) = self
            .class_targets
            .get(&normalized)
            .or_else(|| self.enum_targets.get(&normalized))
            .or_else(|| self.class_targets.get(simple))
            .or_else(|| self.enum_targets.get(simple))
        {
            return mangle_external_symbol(
                &target.package_name,
                &target.sha256_16,
                &target.canonical_symbol,
            );
        }
        trimmed.to_string()
    }

    /// Formats a `Type` for an external signature, mangling external classes/enums with `<pkg>#<sha256_16>::...`.
    #[must_use]
    pub fn mangle_type(&self, target_type: &Type) -> String {
        match target_type {
            Type::Class {
                symbol_name,
                type_arguments,
            }
            | Type::Interface {
                symbol_name,
                type_arguments,
            } => {
                if symbol_name == "std.string"
                    || symbol_name == "std::string"
                    || symbol_name == "string"
                {
                    return "string".to_string();
                }
                let base_name = symbol_name.split('<').next().unwrap_or(symbol_name);
                let mangled_base = self.mangle_type_name(base_name);
                if type_arguments.is_empty() {
                    mangled_base
                } else {
                    let mangled_args: Vec<String> = type_arguments
                        .iter()
                        .map(|arg| self.mangle_type(arg))
                        .collect();
                    format!("{mangled_base}<{}>", mangled_args.join(","))
                }
            }
            Type::Enum { symbol_name } => self.mangle_type_name(symbol_name),
            Type::Array {
                element_type,
                depth,
            } => format!("{}{}", self.mangle_type(element_type), "[]".repeat(*depth)),
            Type::Tuple(elements) => {
                let mangled_elems: Vec<String> =
                    elements.iter().map(|elem| self.mangle_type(elem)).collect();
                format!("({})", mangled_elems.join(","))
            }
            _ => target_type.to_string(),
        }
    }

    /// Mangles an external class symbol (`AllocObjectExtern`) as `<pkg>#<sha256_16>::<Class>`.
    #[must_use]
    pub fn mangle_extern_class(&self, class_symbol: &str) -> String {
        if parse_hashed_symbol_prefix(class_symbol).is_some() {
            return class_symbol.to_string();
        }
        let (base_part, generic_suffix) = match class_symbol.split_once('<') {
            Some((base, rest)) => (base, format!("<{rest}")),
            None => (class_symbol, String::new()),
        };
        let normalized_base = base_part.replace('.', "::");
        if let Some((pkg, hash16)) = self.find_package_owner(&normalized_base) {
            return format!(
                "{}{generic_suffix}",
                mangle_external_symbol(pkg, hash16, &normalized_base)
            );
        }
        if !self.is_local_name(&normalized_base) {
            let simple = normalized_base
                .rsplit("::")
                .next()
                .unwrap_or(&normalized_base);
            if let Some(target) = self
                .class_targets
                .get(&normalized_base)
                .or_else(|| self.class_targets.get(simple))
            {
                return format!(
                    "{}{generic_suffix}",
                    mangle_external_symbol(
                        &target.package_name,
                        &target.sha256_16,
                        &target.canonical_symbol
                    )
                );
            }
        }
        class_symbol.to_string()
    }

    /// Mangles an external static symbol (`GetStaticGlobal` / `SetStaticGlobal`) as `<pkg>#<sha256_16>::<Static>`.
    #[must_use]
    pub fn mangle_extern_static(&self, static_symbol: &str) -> String {
        if parse_hashed_symbol_prefix(static_symbol).is_some() {
            return static_symbol.to_string();
        }
        let normalized = static_symbol.replace('.', "::");
        if let Some((pkg, hash16)) = self.find_package_owner(&normalized) {
            return mangle_external_symbol(pkg, hash16, &normalized);
        }
        if !self.is_local_name(&normalized)
            && let Some(target) = self.static_targets.get(&normalized)
        {
            return mangle_external_symbol(
                &target.package_name,
                &target.sha256_16,
                &target.canonical_symbol,
            );
        }
        static_symbol.to_string()
    }

    /// Mangles an external constructor call (`<pkg>#<sha256_16>::<Class>::@ctor/0` or `(...)`).
    #[must_use]
    pub fn mangle_extern_constructor(
        &self,
        class_symbol: &str,
        arg_types: &[Type],
        fallback_sig: Option<&str>,
    ) -> String {
        let mangled_cls = self.mangle_extern_class(class_symbol);
        if arg_types.is_empty() {
            return format!("{mangled_cls}::{CTOR_SYMBOL}/0");
        }
        let param_sig = if !arg_types.is_empty() {
            arg_types
                .iter()
                .map(|arg_type| self.mangle_type(arg_type))
                .collect::<Vec<_>>()
                .join(",")
        } else {
            fallback_sig.unwrap_or_default().to_string()
        };
        format!("{mangled_cls}::{CTOR_SYMBOL}({param_sig})")
    }

    /// Mangles an external function/method call (`<pkg>#<sha256_16>::<Fn>/0` or `(<params>)`).
    #[must_use]
    pub fn mangle_extern_call(
        &self,
        base_symbol: &str,
        arg_types: &[Type],
        arity: usize,
        fallback_sig: Option<&str>,
    ) -> String {
        if base_symbol.starts_with("__builtin_") {
            return if arity == 0 {
                format!("{base_symbol}/{arity}")
            } else {
                let sig = fallback_sig.unwrap_or_default();
                format!("{base_symbol}({sig})")
            };
        }

        let mangled_base = self.mangle_function_base(base_symbol);
        if arity == 0 {
            format!("{mangled_base}/0")
        } else {
            let param_sig = if arg_types.len() == arity {
                arg_types
                    .iter()
                    .map(|arg_type| self.mangle_type(arg_type))
                    .collect::<Vec<_>>()
                    .join(",")
            } else {
                fallback_sig.unwrap_or_default().to_string()
            };
            format!("{mangled_base}({param_sig})")
        }
    }

    /// Returns `true` if `class_symbol` resolves to an external dependency class.
    #[must_use]
    pub fn is_external_class(&self, class_symbol: &str) -> bool {
        let base_part = class_symbol.split('<').next().unwrap_or(class_symbol);
        let normalized = base_part.replace('.', "::");
        if is_builtin_prelude_symbol(&normalized) {
            return false;
        }
        if self.find_package_owner(&normalized).is_some() {
            return true;
        }
        if self.is_local_name(&normalized) {
            return false;
        }
        let simple = normalized.rsplit("::").next().unwrap_or(&normalized);
        self.class_targets.contains_key(&normalized) || self.class_targets.contains_key(simple)
    }

    fn mangle_function_base(&self, base_symbol: &str) -> String {
        if parse_hashed_symbol_prefix(base_symbol).is_some() {
            return base_symbol.to_string();
        }
        let normalized = base_symbol.replace('.', "::");
        if is_builtin_prelude_symbol(&normalized) {
            return base_symbol.to_string();
        }
        if let Some((pkg, hash16)) = self.find_package_owner(&normalized) {
            return mangle_external_symbol(pkg, hash16, &normalized);
        }
        if !self.is_local_name(&normalized)
            && let Some(target) = self.function_targets.get(&normalized)
        {
            return mangle_external_symbol(
                &target.package_name,
                &target.sha256_16,
                &target.canonical_symbol,
            );
        }
        if let Some((cls_part, member_part)) = normalized.rsplit_once("::") {
            let mangled_cls = self.mangle_extern_class(cls_part);
            if parse_hashed_symbol_prefix(&mangled_cls).is_some() {
                return format!("{mangled_cls}::{member_part}");
            }
        }
        base_symbol.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solix_common::bytecode::manifest::ExportedClass;

    #[test]
    fn test_exported_class_simple_name_does_not_drop_subpackage() {
        let mut dep = BinaryProgram::new();
        dep.package_name = "solix".to_string();
        dep.export_manifest.package_name = "solix".to_string();
        dep.export_manifest.exported_classes.push(ExportedClass {
            symbol: "solix::core::String".to_string(),
            name: "String".to_string(),
            modifiers: Vec::new(),
            is_interface: false,
            generic_parameters: Vec::new(),
            base_class: None,
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            attributes: Vec::new(),
        });
        let mangler = ExternalSymbolMangler::from_dependencies(&[dep], HashSet::new());
        let mangled = mangler.mangle_extern_class("String");
        assert!(
            mangled.ends_with("::core::String"),
            "expected ::core::String preserved, got {mangled}"
        );
        assert!(
            !mangled.ends_with("::String") || mangled.ends_with("::core::String"),
            "bare cls.name must not overwrite qualified symbol: {mangled}"
        );
    }
}
