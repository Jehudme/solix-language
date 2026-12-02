//! Comprehensive unit and integration tests for `DependencyResolutionPhase`, `extern import`,
//! and root facade binding.

#![forbid(unsafe_code)]

use solix_common::bytecode::BinaryProgram;
use solix_common::bytecode::manifest::{
    DeclarationModifier, ExportManifest, ExportedFunction, ExportedParameter,
};
use solix_common::solver::{
    DependencyRequirement, InMemoryModuleSolver, PackageVersion, SolvedPackage,
};
use solix_common::{PrimitiveKind, Type};
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use std::sync::Arc;

fn create_dummy_library_binary(
    package_name: &str,
    package_version: &str,
    dependencies: Vec<DependencyRequirement>,
    exported_function_name: &str,
) -> BinaryProgram {
    let mut program = BinaryProgram::new();
    program.package_name = package_name.to_string();
    program.package_version = package_version.to_string();
    program.package_description = format!("Test package {package_name}");
    program.export_manifest = ExportManifest {
        entry_point: None,
        package_name: package_name.to_string(),
        package_version: package_version.to_string(),
        package_description: format!("Test package {package_name}"),
        build_profile: "debug".to_string(),
        native_library_checksums: std::collections::HashMap::new(),
        dependencies,
        dynamic_libraries: Vec::new(),
        exported_classes: Vec::new(),
        exported_enums: Vec::new(),
        exported_functions: vec![ExportedFunction {
            symbol: format!("{package_name}::{exported_function_name}"),
            simple_name: exported_function_name.to_string(),
            modifiers: vec![DeclarationModifier::Public],
            parameters: vec![
                ExportedParameter {
                    name: "first_value".to_string(),
                    param_type: Type::Primitive(PrimitiveKind::Int32),
                },
                ExportedParameter {
                    name: "second_value".to_string(),
                    param_type: Type::Primitive(PrimitiveKind::Int32),
                },
            ],
            return_type: Type::Primitive(PrimitiveKind::Int32),
            is_constructor: false,
            is_destructor: false,
            is_operator: false,
        }],
        exported_statics: Vec::new(),
        generic_templates: Vec::new(),
        source_files: Vec::new(),
        api_header: String::new(),
        exported_ast_bytes: Vec::new(),
        target_kind: solix_common::TargetKind::Library,
    };
    program.set_target_kind(solix_common::TargetKind::Library);
    program.set_has_export_ast(true);
    program
}

#[test]
fn test_dependency_resolution_phase_transitive_tree_resolution() {
    let math_v110 = create_dummy_library_binary("math", "1.1.0", Vec::new(), "add");
    let math_v130 = create_dummy_library_binary("math", "1.3.0", Vec::new(), "add");

    let engine_req = DependencyRequirement::new("math", PackageVersion::new(1, 1, 0))
        .with_visibility(solix_common::DependencyVisibility::Public);
    let engine_v100 =
        create_dummy_library_binary("engine", "1.0.0", vec![engine_req], "init_engine");

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "math",
        PackageVersion::new(1, 1, 0),
        math_v110,
    ));
    solver.add_package(SolvedPackage::new(
        "math",
        PackageVersion::new(1, 3, 0),
        math_v130,
    ));
    solver.add_package(SolvedPackage::new(
        "engine",
        PackageVersion::new(1, 0, 0),
        engine_v100,
    ));

    let consumer_code = r#"
        import engine.*;
        import math.*;

        class Main {
            public static int32 main() {
                int32 initial = init_engine(1, 2);
                int32 total = add(initial, 10);
                return total;
            }
        }
    "#;

    let app_dependency = DependencyRequirement::new("engine", PackageVersion::new(1, 0, 0));

    let options = CompilationOptions::new()
        .with_source("main.slx", consumer_code)
        .with_dependency_spec(app_dependency)
        .with_solver(Arc::new(solver));

    let mut context = CompilationContext::new(options);
    context
        .execute()
        .expect("Compilation with transitive dependency resolution must succeed");

    assert!(context.dependencies_map.contains_key("engine"));
    assert!(!context.dependencies_map.contains_key("math"));
    assert!(context.visible_packages.contains_key("engine"));
    assert!(context.visible_packages.contains_key("math"));
    // Math should be resolved to the highest compatible version: 1.3.0
    assert_eq!(
        context.visible_packages["math"].version,
        PackageVersion::new(1, 3, 0)
    );

    let artifacts = context
        .emission_artifacts
        .expect("Emission artifacts must be present");
    let recorded_dependencies = &artifacts.program.export_manifest.dependencies;
    assert_eq!(recorded_dependencies.len(), 1);
    assert!(
        recorded_dependencies
            .iter()
            .any(|dep| dep.name == "engine" && dep.version == PackageVersion::new(1, 0, 0))
    );
}

#[test]
fn test_dependency_resolution_phase_diamond_incompatible_conflict_fails() {
    let core_v100 = create_dummy_library_binary("core", "1.0.0", Vec::new(), "core_init");
    let core_v200 = create_dummy_library_binary("core", "2.0.0", Vec::new(), "core_init");

    let lib_a_req = DependencyRequirement::new("core", PackageVersion::new(1, 0, 0))
        .with_visibility(solix_common::DependencyVisibility::Public);
    let lib_a = create_dummy_library_binary("lib_a", "1.0.0", vec![lib_a_req], "do_a");

    let lib_b_req = DependencyRequirement::new("core", PackageVersion::new(2, 0, 0))
        .with_visibility(solix_common::DependencyVisibility::Public);
    let lib_b = create_dummy_library_binary("lib_b", "1.0.0", vec![lib_b_req], "do_b");

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "core",
        PackageVersion::new(1, 0, 0),
        core_v100,
    ));
    solver.add_package(SolvedPackage::new(
        "core",
        PackageVersion::new(2, 0, 0),
        core_v200,
    ));
    solver.add_package(SolvedPackage::new(
        "lib_a",
        PackageVersion::new(1, 0, 0),
        lib_a,
    ));
    solver.add_package(SolvedPackage::new(
        "lib_b",
        PackageVersion::new(1, 0, 0),
        lib_b,
    ));

    let consumer_code = r#"
        class Main {
            public static int32 main() {
                return 0;
            }
        }
    "#;

    let options = CompilationOptions::new()
        .with_source("main.slx", consumer_code)
        .with_dependency_spec(DependencyRequirement::new(
            "lib_a",
            PackageVersion::new(1, 0, 0),
        ))
        .with_dependency_spec(DependencyRequirement::new(
            "lib_b",
            PackageVersion::new(1, 0, 0),
        ))
        .with_solver(Arc::new(solver));

    let mut context = CompilationContext::new(options);
    let result = context.execute();
    assert!(
        result.is_err(),
        "Diamond dependency major version conflict must fail compilation"
    );
    let diagnostics = result.unwrap_err();
    let has_incompatible_error = diagnostics.iter().any(|diagnostic| {
        let rendered = diagnostic.to_string();
        rendered.contains("E0327")
            || rendered.contains("VisiblePackageConflict")
            || rendered.contains("visible")
    });
    assert!(
        has_incompatible_error,
        "Must report E0289 incompatible dependency version"
    );
}

#[test]
fn test_dependency_resolution_phase_missing_package_fails() {
    let consumer_code = r#"
        class Main {
            public static int32 main() {
                return 0;
            }
        }
    "#;

    let solver = InMemoryModuleSolver::new();

    let options = CompilationOptions::new()
        .with_source("main.slx", consumer_code)
        .with_dependency_spec(DependencyRequirement::new(
            "non_existent_package",
            PackageVersion::new(1, 0, 0),
        ))
        .with_solver(Arc::new(solver));

    let mut context = CompilationContext::new(options);
    let result = context.execute();
    assert!(result.is_err(), "Missing package must fail compilation");
    let diagnostics = result.unwrap_err();
    let has_not_found_error = diagnostics.iter().any(|diagnostic| {
        diagnostic.to_string().contains("E0290")
            || diagnostic
                .to_string()
                .contains("not found in package store")
    });
    assert!(
        has_not_found_error,
        "Must report E0290 external package not found"
    );
}

#[test]
fn test_extern_import_on_the_fly_resolution_and_root_facade() {
    let raylib_binary = create_dummy_library_binary("raylib", "1.2.0", Vec::new(), "initWindow");

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "raylib",
        PackageVersion::new(1, 2, 0),
        raylib_binary,
    ));

    // Notice: no --deps option passed! The file uses 'extern import raylib.*;'
    let consumer_code = r#"
        extern import raylib.*;

        class Main {
            public static int32 main() {
                int32 handle_a = initWindow(800, 600);
                int32 handle_b = raylib.initWindow(1024, 768);
                return handle_a + handle_b;
            }
        }
    "#;

    let options = CompilationOptions::new()
        .with_source("app.slx", consumer_code)
        .with_solver(Arc::new(solver));

    let mut context = CompilationContext::new(options);
    context
        .execute()
        .expect("Compilation with extern import must resolve and compile cleanly");

    assert!(context.dependencies_map.contains_key("raylib"));
    assert_eq!(
        context.dependencies_map["raylib"].version,
        PackageVersion::new(1, 2, 0)
    );

    let artifacts = context
        .emission_artifacts
        .expect("Emission artifacts must be present");
    let dependencies = &artifacts.program.export_manifest.dependencies;
    assert_eq!(dependencies.len(), 1);
    assert_eq!(dependencies[0].name, "raylib");
    assert_eq!(dependencies[0].version, PackageVersion::new(1, 2, 0));
}

#[test]
fn test_extern_import_specific_symbol_and_root_facade() {
    let math_binary = create_dummy_library_binary("math", "2.0.0", Vec::new(), "compute_sum");

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "math",
        PackageVersion::new(2, 0, 0),
        math_binary,
    ));

    let consumer_code = r#"
        extern import math.compute_sum;

        class Main {
            public static int32 main() {
                int32 result_unqualified = compute_sum(4, 5);
                int32 result_qualified = math.compute_sum(10, 20);
                return result_unqualified + result_qualified;
            }
        }
    "#;

    let options = CompilationOptions::new()
        .with_source("calc.slx", consumer_code)
        .with_solver(Arc::new(solver));

    let mut context = CompilationContext::new(options);
    context
        .execute()
        .expect("Compilation with extern import specific symbol must succeed");

    assert_eq!(
        context.dependencies_map["math"].version,
        PackageVersion::new(2, 0, 0)
    );
}

#[test]
fn test_wildcard_import_prunes_unreferenced_external_ast() {
    let lib_source = r#"
package gfx;

public class UsedColor {
    public int32 rgba;
    public UsedColor(int32 value) {
        this.rgba = value;
    }
}

public class UnusedMesh {
    public int32 vertices;
}

public UsedColor make_color(int32 value) {
    return new UsedColor(value);
}

public void unused_helper() {
    return;
}
"#;
    let lib_options = CompilationOptions::new()
        .with_emit_export_metadata(true)
        .with_package_metadata("gfx", "1.0.0", "Graphics")
        .with_source("gfx.slx", lib_source);
    let mut lib_context = CompilationContext::new(lib_options);
    lib_context
        .execute()
        .expect("Library compilation must succeed");
    let lib_program = lib_context
        .emission_artifacts
        .expect("Library artifacts")
        .program;

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "gfx",
        PackageVersion::new(1, 0, 0),
        lib_program,
    ));

    let consumer_code = r#"
import gfx.*;

class Main {
    public static int32 main() {
        UsedColor color = make_color(42);
        return color.rgba;
    }
}
"#;
    let options = CompilationOptions::new()
        .with_source("app.slx", consumer_code)
        .with_dependency_spec(DependencyRequirement::new(
            "gfx",
            PackageVersion::new(1, 0, 0),
        ))
        .with_solver(Arc::new(solver));
    let mut context = CompilationContext::new(options);
    context
        .execute()
        .expect("Consumer using wildcard import must compile cleanly");

    let external_ast = context
        .ast
        .iter()
        .flatten()
        .find(|ast| context.is_external_source(ast.source_id))
        .expect("External AST must be present");
    assert_eq!(
        external_ast.declarations.len(),
        2,
        "Unreferenced UnusedMesh and unused_helper should be pruned, keeping UsedColor and make_color"
    );
}

#[test]
fn test_negative_import_executable_without_export_ast_fails_e0325() {
    let exe_code = r#"
package closed_app;

public class Main {
    public static int32 main() {
        return 7;
    }
}
"#;
    let mut exe_context = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("closed_app", "1.0.0", "Executable without AST")
            .with_target_kind(solix_common::TargetKind::Executable)
            .with_emit_export_metadata(false)
            .with_source("closed_app.slx", exe_code),
    );
    exe_context
        .execute()
        .expect("Compiling executable with main must succeed");
    let exe_program = exe_context
        .emission_artifacts
        .expect("Executable artifacts")
        .program;
    assert_eq!(
        exe_program.target_kind(),
        solix_common::TargetKind::Executable
    );
    assert!(!exe_program.has_export_ast());

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "closed_app",
        PackageVersion::new(1, 0, 0),
        exe_program,
    ));

    let consumer_code = r#"
import closed_app.*;

public class Main {
    public static int32 main() {
        return 0;
    }
}
"#;
    let mut consumer_context = CompilationContext::new(
        CompilationOptions::new()
            .with_source("consumer.slx", consumer_code)
            .with_target_kind(solix_common::TargetKind::Executable)
            .with_emit_export_metadata(false)
            .with_dependency_spec(DependencyRequirement::new(
                "closed_app",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(Arc::new(solver)),
    );
    let diagnostics = consumer_context
        .execute()
        .expect_err("Importing executable without export AST must fail with E0325");
    assert!(
        diagnostics.iter().any(|diag| diag.error_code() == "E0325"),
        "Expected E0325 DependencyMissingExportedAst, got: {diagnostics:?}"
    );
}

#[test]
fn test_issue_391_root_package_ownership_enforcement_and_subpackage_inheritance() {
    // 1. Negative: foreign top-level `package` declaration rejected with E0326.
    let foreign_src = r#"
package rogue_other;

public class Helper {
    public static int32 value() {
        return 11;
    }
}
"#;
    let main_src = r#"
package my_app;

public class Main {
    public static int32 main() {
        return 0;
    }
}
"#;
    let mut bad_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("my_app", "1.0.0", "Root ownership test")
            .with_source("foreign.slx", foreign_src)
            .with_source("main.slx", main_src),
    );
    let err_diags = bad_ctx
        .execute()
        .expect_err("Foreign package declaration must fail with E0326");
    assert!(
        err_diags.iter().any(|diag| diag.error_code() == "E0326"),
        "Expected E0326 PackageOwnershipMismatch, got: {err_diags:?}"
    );

    // 2. Positive: subpackage (`my_app.physics`) and omitted `package` both inherit root `my_app`.
    let subpkg_src = r#"
package my_app.physics;

public class Body {
    public int32 mass;
    public Body(int32 initial_mass) {
        this.mass = initial_mass;
    }
    public int32 momentum() {
        return this.mass * 2;
    }
}
"#;
    let entry_no_pkg_src = r#"
import my_app.physics.Body;

public class Main {
    public static int32 main() {
        Body body = new Body(21);
        return body.momentum();
    }
}
"#;
    let mut ok_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("my_app", "1.0.0", "Root ownership test")
            .with_source("physics.slx", subpkg_src)
            .with_source("main.slx", entry_no_pkg_src),
    );
    ok_ctx
        .execute()
        .expect("Subpackage and omitted package must compile under root package");
    let program = ok_ctx.emission_artifacts.expect("artifacts").program;
    assert!(
        program
            .classes
            .iter()
            .any(|cls| cls.symbol == "my_app::physics::Body"),
        "Expected my_app::physics::Body, got: {:?}",
        program
            .classes
            .iter()
            .map(|cls| &cls.symbol)
            .collect::<Vec<_>>()
    );
    assert!(
        program
            .classes
            .iter()
            .any(|cls| cls.symbol == "my_app::Main"),
        "Omitted package declaration must default to root package my_app"
    );
    assert!(
        program
            .functions
            .iter()
            .any(|func| func.symbol == "my_app::@init"),
        "Module initializer must be qualified with root package @init"
    );
}

#[test]
fn test_issue_391_unified_at_symbols_and_user_constructor_coexistence() {
    let source = r#"
package sample_pkg;

public class GenericBox<ItemType> {
    public ItemType value;
    public GenericBox(ItemType initial_value) {
        this.value = initial_value;
    }
    ~GenericBox() {}
}

public class Device {
    public int32 seed;
    public Device(int32 initial_seed) {
        this.seed = initial_seed;
    }
    ~Device() {}
    public int32 constructor() {
        return this.seed + 5;
    }
    public Device operator+(Device rhs) {
        return new Device(this.seed + rhs.seed);
    }
}

public class Main {
    public static int32 main() {
        Device first_dev = new Device(10);
        Device second_dev = new Device(20);
        Device combined = first_dev + second_dev;
        GenericBox<int32> boxed = new GenericBox<int32>(7);
        int32(*)(int32) adder = [boxed](int32 delta) => delta + boxed.value;
        int32 fn_result = adder(combined.constructor());
        return fn_result;
    }
}
"#;
    let mut context = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("sample_pkg", "1.0.0", "Unified @-symbol test")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_source("device.slx", source),
    );
    context.execute().expect("Compilation must succeed");
    let raw_bytes = context
        .emission_artifacts
        .expect("artifacts")
        .program
        .to_bytes();
    let decoded = BinaryProgram::from_bytes(&raw_bytes).expect("decode SLXB");
    assert!(!decoded.compute_sha256().is_empty());

    let func_symbols: Vec<&str> = decoded
        .functions
        .iter()
        .map(|func| func.symbol.as_str())
        .collect();
    assert!(
        func_symbols
            .iter()
            .any(|sym| sym.starts_with("sample_pkg::Device::@ctor(")),
        "Expected real Device @ctor symbol, got: {func_symbols:?}"
    );
    assert!(
        func_symbols.contains(&"sample_pkg::Device::constructor"),
        "User method literally named constructor() must remain distinct, got: {func_symbols:?}"
    );
    assert!(
        func_symbols.contains(&"sample_pkg::Device::@dtor"),
        "Expected Device @dtor symbol, got: {func_symbols:?}"
    );
    assert!(
        func_symbols
            .iter()
            .any(|sym| sym.starts_with("sample_pkg::Device::@op_+")),
        "Expected Device @op_+ operator symbol, got: {func_symbols:?}"
    );
    assert!(
        func_symbols
            .iter()
            .any(|sym| sym.starts_with("sample_pkg::GenericBox<int32>::@ctor")),
        "Expected specialized GenericBox<int32>::@ctor, got: {func_symbols:?}"
    );
    assert!(
        func_symbols
            .iter()
            .any(|sym| sym.starts_with("sample_pkg::@lambda_")),
        "Expected package-qualified @lambda_ symbol, got: {func_symbols:?}"
    );

    let device_export = decoded
        .export_manifest
        .exported_classes
        .iter()
        .find(|cls| cls.name == "Device")
        .expect("Device exported");
    assert!(
        device_export
            .methods
            .iter()
            .any(|method| method.is_operator && method.symbol.contains("::@op_+")),
        "ExportManifest operators must use @op_<token>, got: {:?}",
        device_export.methods
    );
    assert!(
        device_export
            .methods
            .iter()
            .any(|method| method.is_constructor && method.symbol.contains("::@ctor")),
        "ExportManifest constructors must use @ctor, got: {:?}",
        device_export.methods
    );

    // Execute compiled bytecode to verify @ctor and user constructor() execute independently (30 + 5 + 7 = 42).
    let vm_context = solix_runtime::context::RuntimeContext::new(
        solix_runtime::RuntimeOptions::new()
            .with_binary(decoded)
            .with_entry_point("sample_pkg::Main::main"),
    )
    .expect("construct RuntimeContext");
    let mut vm = solix_runtime::VirtualMachine::new(vm_context);
    assert_eq!(
        vm.run().expect("execute"),
        solix_runtime::value::Value::I32(42)
    );
}

#[test]
fn test_issue_395_transitive_visibility_chain_break_and_reexport() {
    let leaf_bin = create_dummy_library_binary("leaf", "1.0.0", Vec::new(), "leaf_compute");

    // mid_private imports leaf privately (default); public chain to leaf is broken.
    let mid_private_bin = create_dummy_library_binary(
        "mid_private",
        "1.0.0",
        vec![
            DependencyRequirement::new("leaf", PackageVersion::new(1, 0, 0))
                .with_visibility(solix_common::DependencyVisibility::Private),
        ],
        "mid_priv_call",
    );

    // mid_public imports leaf publicly; unbroken public chain propagates leaf to consumers.
    let mid_public_bin = create_dummy_library_binary(
        "mid_public",
        "1.0.0",
        vec![
            DependencyRequirement::new("leaf", PackageVersion::new(1, 0, 0))
                .with_visibility(solix_common::DependencyVisibility::Public),
        ],
        "mid_pub_call",
    );

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "leaf",
        PackageVersion::new(1, 0, 0),
        leaf_bin,
    ));
    solver.add_package(SolvedPackage::new(
        "mid_private",
        PackageVersion::new(1, 0, 0),
        mid_private_bin,
    ));
    solver.add_package(SolvedPackage::new(
        "mid_public",
        PackageVersion::new(1, 0, 0),
        mid_public_bin,
    ));
    let solver_arc = Arc::new(solver);

    // 1. Positive: depending on mid_private mounts leaf for linker, keeps visible_packages clean.
    let ok_priv_src = r#"
import mid_private.*;
public class App {
    public static int32 main() {
        return mid_priv_call(3, 4);
    }
}
"#;
    let mut ok_priv_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_source("ok_priv.slx", ok_priv_src)
            .with_dependency_spec(DependencyRequirement::new(
                "mid_private",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(solver_arc.clone()),
    );
    ok_priv_ctx
        .execute()
        .expect("mid_private direct usage must succeed");
    assert!(ok_priv_ctx.visible_packages.contains_key("mid_private"));
    assert!(
        !ok_priv_ctx.visible_packages.contains_key("leaf"),
        "private transitive dependency leaf must stay hidden from consumer visible_packages"
    );
    assert!(
        ok_priv_ctx
            .options
            .dependency_binaries
            .iter()
            .any(|bin| bin.package_name == "leaf"),
        "private transitive binary must remain mounted for static linking"
    );

    // 2. Negative: consumer importing broken-chain transitive leaf must fail with E0201.
    let broken_import_src = r#"
import mid_private.*;
import leaf.*;
public class App {
    public static int32 main() {
        return leaf_compute(1, 2);
    }
}
"#;
    let mut broken_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_source("broken_import.slx", broken_import_src)
            .with_dependency_spec(DependencyRequirement::new(
                "mid_private",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(solver_arc.clone()),
    );
    let broken_errs = broken_ctx
        .execute()
        .expect_err("importing broken-chain private transitive package must fail");
    assert!(
        broken_errs.iter().any(|diag| diag.error_code() == "E0201"),
        "Expected E0201 CannotResolveImport for hidden transitive dep, got: {broken_errs:?}"
    );

    // 3. Positive: unbroken public chain through mid_public exposes leaf directly to consumer.
    let reexported_src = r#"
import mid_public.*;
import leaf.*;
public class App {
    public static int32 main() {
        return mid_pub_call(1, 2) + leaf_compute(3, 4);
    }
}
"#;
    let mut reexported_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_source("reexported.slx", reexported_src)
            .with_dependency_spec(DependencyRequirement::new(
                "mid_public",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(solver_arc),
    );
    reexported_ctx
        .execute()
        .expect("unbroken public chain must expose leaf cleanly");
    assert!(reexported_ctx.visible_packages.contains_key("leaf"));
}

#[test]
fn test_issue_395_pre_compile_visible_package_conflict_e0327() {
    // Even with identical version "1.0.0", two differing content SHA-256 digests claiming
    // the same visible package name in the pre-compile dictionary must fail with E0327.
    let shared_build_alpha = create_dummy_library_binary("shared", "1.0.0", Vec::new(), "alpha_fn");
    let shared_build_beta = create_dummy_library_binary("shared", "1.0.0", Vec::new(), "beta_fn");
    let hash_alpha = shared_build_alpha.compute_sha256();
    let hash_beta = shared_build_beta.compute_sha256();
    assert_ne!(hash_alpha, hash_beta);

    let bridge_bin = create_dummy_library_binary(
        "bridge",
        "1.0.0",
        vec![
            DependencyRequirement::new("shared", PackageVersion::new(1, 0, 0))
                .with_sha256(hash_beta.clone())
                .with_visibility(solix_common::DependencyVisibility::Public),
        ],
        "bridge_fn",
    );

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "shared",
        PackageVersion::new(1, 0, 0),
        shared_build_alpha,
    ));
    solver.add_package(SolvedPackage::new(
        "shared",
        PackageVersion::new(1, 0, 0),
        shared_build_beta,
    ));
    solver.add_package(SolvedPackage::new(
        "bridge",
        PackageVersion::new(1, 0, 0),
        bridge_bin,
    ));

    let consumer_src = r#"
import shared.*;
import bridge.*;
public class App {
    public static int32 main() {
        return 0;
    }
}
"#;
    let mut ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_source("main.slx", consumer_src)
            .with_dependency_spec(
                DependencyRequirement::new("shared", PackageVersion::new(1, 0, 0))
                    .with_sha256(hash_alpha),
            )
            .with_dependency_spec(DependencyRequirement::new(
                "bridge",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(Arc::new(solver)),
    );
    let errs = ctx
        .execute()
        .expect_err("two differing SHA-256 hashes claiming visible 'shared' must fail E0327");
    assert!(
        errs.iter().any(|diag| diag.error_code() == "E0327"),
        "Expected exact error code E0327 VisiblePackageConflict, got: {errs:?}"
    );
}

#[test]
fn test_issue_395_library_private_dependency_type_leak_e0328() {
    let secret_source = r#"
package secret_mod;
public class SecretToken {
    public int32 code;
    public SecretToken(int32 initial_code) {
        this.code = initial_code;
    }
}
"#;
    let mut secret_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("secret_mod", "1.0.0", "Secret token package")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_source("secret.slx", secret_source),
    );
    secret_ctx.execute().expect("compile secret_mod");
    let secret_prog = secret_ctx
        .emission_artifacts
        .expect("secret artifacts")
        .program;
    let secret_sha256 = secret_prog.compute_sha256();

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "secret_mod",
        PackageVersion::new(1, 0, 0),
        secret_prog,
    ));
    let solver_arc = Arc::new(solver);

    // 1. Negative: TargetKind::Library exposing SecretToken in a public method triggers E0328.
    let leaky_lib_source = r#"
package wrapper_lib;
import secret_mod.SecretToken;

public class Gate {
    public static SecretToken issue_token() {
        return new SecretToken(7);
    }
}
"#;
    let mut leaky_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("wrapper_lib", "1.0.0", "Leaky wrapper")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_dependency_spec(
                DependencyRequirement::new("secret_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(secret_sha256.clone())
                    .with_visibility(solix_common::DependencyVisibility::Private),
            )
            .with_solver(solver_arc.clone())
            .with_source("leaky.slx", leaky_lib_source),
    );
    let leak_errs = leaky_ctx
        .execute()
        .expect_err("library exposing private dependency type in public API must fail E0328");
    assert!(
        leak_errs.iter().any(|diag| diag.error_code() == "E0328"),
        "Expected exact error code E0328 PrivateDependencyTypeLeak, got: {leak_errs:?}"
    );

    // 2. Positive A: encapsulating SecretToken solely in private members compiles cleanly.
    let encapsulated_lib_source = r#"
package wrapper_lib;
import secret_mod.SecretToken;

public class Gate {
    private SecretToken hidden;
    public Gate() {
        this.hidden = new SecretToken(9);
    }
    public int32 read_code() {
        return this.hidden.code;
    }
}
"#;
    let mut enc_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("wrapper_lib", "1.0.0", "Encapsulated wrapper")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_dependency_spec(
                DependencyRequirement::new("secret_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(secret_sha256.clone())
                    .with_visibility(solix_common::DependencyVisibility::Private),
            )
            .with_solver(solver_arc.clone())
            .with_source("encapsulated.slx", encapsulated_lib_source),
    );
    enc_ctx
        .execute()
        .expect("library using private dependency privately must compile cleanly");

    // 3. Positive B: elevating dependency to `visibility: public` allows public API re-export cleanly.
    let mut pub_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("wrapper_lib", "1.0.0", "Publicly re-exporting wrapper")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_dependency_spec(
                DependencyRequirement::new("secret_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(secret_sha256)
                    .with_visibility(solix_common::DependencyVisibility::Public),
            )
            .with_solver(solver_arc)
            .with_source("public_reexport.slx", leaky_lib_source),
    );
    pub_ctx
        .execute()
        .expect("library marking dependency visibility=public must re-export SecretToken cleanly");
}
