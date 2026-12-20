//! Integration tests verifying Milestone 023 Pillar 2: Pre-Generated API Headers,
//! Pruned `ExportedAst` serialization, and Local-Only dependency isolation.

#![forbid(unsafe_code)]

use solix_common::bytecode::{
    BinaryProgram, DeclarationModifier, ExportManifest, PUBLIC_API_AST_MAGIC,
    PUBLIC_API_AST_VERSION, PublicApiAst, PublicApiItem, PublicClassDecl, PublicMethodDecl,
    PublicTypeRef,
};
use solix_compilation::CompilationContext::{BuildProfile, CompilationContext, CompilationOptions};
use solix_compilation::CompilationPipeline;
use solix_compilation::diagnostics::BindingError;
use solix_compilation::phases::export_api::generate_public_api_ast;

#[test]
fn test_export_api_header_qualified_names_and_field_layout_preservation() {
    let source_code = r#"
package solix.io;

public class Console {
    private int32 internal_descriptor;
    protected int32 buffer_size;
    public string device_name;

    public Console(int32 descriptor) {
        this.internal_descriptor = descriptor;
    }

    public static void print(string message) {
    }

    public static void println(string message) {
    }

    private void internal_flush() {
    }

    ~Console() {
    }
}
"#;

    let options = CompilationOptions::new().with_source("Console.slx", source_code);
    let mut context = CompilationContext::new(options);
    let mut pipeline = CompilationPipeline::standard();
    let compilation_result = pipeline.execute(&mut context);
    assert!(
        compilation_result.is_ok(),
        "Compilation of Console must succeed: {compilation_result:?}"
    );

    let (public_api, exported_ast_bytes) = generate_public_api_ast(&context);
    let rendered = public_api.render_api_signature_summary();

    // 1. Check qualified class name
    assert!(
        rendered.contains("public class solix::io::Console"),
        "Rendered Light-AST summary must contain namespace-qualified class declaration: {rendered}"
    );

    // 2. Check that instance fields (private, protected, public) are preserved for sizeof/layout
    assert!(
        rendered.contains("private int32 internal_descriptor;"),
        "Private instance field must be retained for memory layout: {rendered}"
    );
    assert!(
        rendered.contains("protected int32 buffer_size;"),
        "Protected instance field must be retained for memory layout: {rendered}"
    );
    assert!(
        rendered.contains("public string device_name;"),
        "Public instance field must be retained for memory layout: {rendered}"
    );

    // 3. Check public methods and constructors are emitted as bodiless extern signatures
    assert!(
        rendered.contains("public Console(int32 descriptor);"),
        "Public constructor signature must be emitted: {rendered}"
    );
    assert!(
        rendered.contains("public static void print(string message);"),
        "Public static method must be emitted: {rendered}"
    );

    // 4. Check that private methods and destructors are stripped
    assert!(
        !rendered.contains("internal_flush"),
        "Private method internal_flush must NOT be in PublicApiAst: {rendered}"
    );
    assert!(
        !rendered.contains("~Console"),
        "Destructor ~Console must NOT be in PublicApiAst: {rendered}"
    );

    // 5. Check binary SLXAPI01 Light-AST serialization
    assert!(
        exported_ast_bytes.starts_with(PUBLIC_API_AST_MAGIC),
        "Exported AST bytes must start with SLXAPI01 magic"
    );
    let decoded_ast = PublicApiAst::decode(&exported_ast_bytes);
    assert!(
        decoded_ast.is_some(),
        "Exported AST bytes must decode cleanly into PublicApiAst"
    );
}

#[test]
fn test_export_manifest_local_only_invariant() {
    let mut dependency_program = BinaryProgram::new();
    dependency_program.package_name = "dep_lib".to_string();
    dependency_program.package_version = "1.0.0".to_string();
    let dep_light_ast = PublicApiAst {
        version: PUBLIC_API_AST_VERSION,
        package_name: "dep_lib".to_string(),
        package_version: "1.0.0".to_string(),
        package_description: "External Dependency".to_string(),
        public_dependencies: Vec::new(),
        items: vec![PublicApiItem::Class(PublicClassDecl {
            qualified_name: "dep_lib::DepClass".to_string(),
            simple_name: "DepClass".to_string(),
            namespace: "dep_lib".to_string(),
            modifiers: vec![DeclarationModifier::Public],
            generic_params: Vec::new(),
            base_class: None,
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: vec![PublicMethodDecl {
                name: "dep_method".to_string(),
                modifiers: vec![DeclarationModifier::Public],
                generic_params: Vec::new(),
                params: Vec::new(),
                return_type: PublicTypeRef::Void,
                is_constructor: false,
                is_destructor: false,
                is_operator: false,
                operator_symbol: None,
                is_native: false,
                body_ast: None,
            }],
            is_extern: true,
        })],
    };
    let dep_ast_bytes = dep_light_ast.encode().expect("encode dep PublicApiAst");

    dependency_program.export_manifest = ExportManifest {
        entry_point: None,
        package_name: "dep_lib".to_string(),
        package_version: "1.0.0".to_string(),
        package_description: "External Dependency".to_string(),
        build_profile: "debug".to_string(),
        native_library_checksums: std::collections::HashMap::new(),
        dependencies: Vec::new(),
        dynamic_libraries: Vec::new(),
        exported_classes: Vec::new(),
        exported_enums: Vec::new(),
        exported_functions: Vec::new(),
        exported_statics: Vec::new(),
        generic_templates: Vec::new(),
        source_files: Vec::new(),
        exported_ast_bytes: dep_ast_bytes,
        target_kind: solix_common::TargetKind::Library,
    };
    dependency_program.set_target_kind(solix_common::TargetKind::Library);
    dependency_program.set_has_export_ast(true);

    let user_source = r#"
package user_app;

public class App {
    public static int32 run() {
        return 42;
    }
}
"#;

    let options = CompilationOptions::new()
        .with_source("App.slx", user_source)
        .with_dependency_binary(dependency_program);

    let mut context = CompilationContext::new(options);
    let mut pipeline = CompilationPipeline::standard();
    let compilation_result = pipeline.execute(&mut context);
    assert!(
        compilation_result.is_ok(),
        "Compilation with dependency must succeed: {compilation_result:?}"
    );

    let emission_artifacts = context
        .emission_artifacts
        .expect("Emission artifacts must be produced");

    // The output binary program must ONLY export user_app::App, NOT dep_lib::DepClass!
    let exported_class_names: Vec<&str> = emission_artifacts
        .program
        .export_manifest
        .exported_classes
        .iter()
        .map(|exported_class| exported_class.name.as_str())
        .collect();

    assert!(
        exported_class_names.contains(&"App"),
        "Local class 'App' must be exported: {exported_class_names:?}"
    );
    assert!(
        !exported_class_names.contains(&"DepClass"),
        "External dependency class 'DepClass' must NOT be re-exported (local-only invariant): {exported_class_names:?}"
    );

    let output_api_summary = emission_artifacts
        .program
        .export_manifest
        .resolve_public_api_ast()
        .render_api_signature_summary();
    assert!(
        output_api_summary.contains("user_app::App"),
        "PublicApiAst must contain user_app::App: {output_api_summary}"
    );
    assert!(
        !output_api_summary.contains("DepClass"),
        "API header must NOT contain external DepClass: {output_api_summary}"
    );
}

#[test]
fn test_dependency_pre_parsed_ast_injection_and_resolution() {
    let dep_source = r#"
package math.core;

public class Calculator {
    public static int32 add(int32 left_operand, int32 right_operand) {
        return left_operand + right_operand;
    }
}
"#;

    let dep_options = CompilationOptions::new()
        .with_package_metadata("math", "1.0.0", "Math Library")
        .with_source("Calculator.slx", dep_source);
    let mut dep_context = CompilationContext::new(dep_options);
    let mut dep_pipeline = CompilationPipeline::standard();
    let dep_result = dep_pipeline.execute(&mut dep_context);
    assert!(dep_result.is_ok(), "Library compilation must succeed");

    let dep_program = dep_context
        .emission_artifacts
        .expect("Emission artifacts must exist")
        .program;

    assert!(
        !dep_program.export_manifest.exported_ast_bytes.is_empty(),
        "Exported AST bytes must be present in library container"
    );

    let consumer_source = r#"
package client;

import math.core.Calculator;

public class Main {
    public static int32 main() {
        return Calculator::add(10, 20);
    }
}
"#;

    let consumer_options = CompilationOptions::new()
        .with_source("Main.slx", consumer_source)
        .with_dependency_binary(dep_program);

    let mut consumer_context = CompilationContext::new(consumer_options);
    let mut consumer_pipeline = CompilationPipeline::standard();
    let consumer_result = consumer_pipeline.execute(&mut consumer_context);
    assert!(
        consumer_result.is_ok(),
        "Consumer compiling against pre-parsed AST dependency must succeed: {consumer_result:?}"
    );

    // Verify external source was marked as external and didn't re-lex or re-parse from scratch
    let dep_source_id = consumer_context
        .get_source_id("math@1.0.0.slx")
        .expect("Dependency synthetic source must be registered");
    assert!(
        consumer_context.is_external_source(dep_source_id),
        "Dependency source must be marked as external source"
    );
}

#[test]
fn test_top_level_const_and_root_native_export_across_package_boundary() {
    let raylib_source = r#"
package raylib;

const int32 RAYLIB_VERSION_MAJOR = 6;
public native void InitWindow(int32 width, int32 height, string title);
"#;

    let raylib_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_package_metadata("raylib", "5.6.1", "Raylib Bindings")
        .with_source("raylib.slx", raylib_source);

    let mut raylib_context = CompilationContext::new(raylib_options);
    let mut raylib_pipeline = CompilationPipeline::standard();
    let raylib_result = raylib_pipeline.execute(&mut raylib_context);
    assert!(
        raylib_result.is_ok(),
        "Release library compilation must succeed: {raylib_result:?}"
    );

    let raylib_program = raylib_context
        .emission_artifacts
        .expect("Raylib emission artifacts must exist")
        .program;
    let raylib_summary = raylib_program
        .export_manifest
        .resolve_public_api_ast()
        .render_api_signature_summary();
    assert!(
        raylib_summary.contains("const int32 raylib::RAYLIB_VERSION_MAJOR;"),
        "Release PublicApiAst must preserve top-level const export: {raylib_summary}"
    );
    assert!(
        raylib_summary
            .contains("public void raylib::InitWindow(int32 width, int32 height, string title);"),
        "Release PublicApiAst must preserve root PascalCase native export: {raylib_summary}"
    );

    // Positive: consumer importing `raylib.*` accesses both root constant and root PascalCase native function
    let positive_consumer = r#"
package game;

import raylib.*;

public class Main {
    public static int32 main() {
        InitWindow(800, 600, "Title");
        raylib::InitWindow(320, 240, "Qualified");
        return RAYLIB_VERSION_MAJOR;
    }
}
"#;
    let positive_options = CompilationOptions::new()
        .with_source("main.slx", positive_consumer)
        .with_dependency_binary(raylib_program.clone());
    let mut positive_context = CompilationContext::new(positive_options);
    let mut positive_pipeline = CompilationPipeline::standard();
    let positive_result = positive_pipeline.execute(&mut positive_context);
    assert!(
        positive_result.is_ok(),
        "Consumer importing raylib.* must resolve root const and PascalCase functions: {positive_result:?}"
    );

    // Negative 1: mutating an imported top-level const must trigger E0210
    let const_mutation_consumer = r#"
package game;

import raylib.*;

public class Main {
    public static int32 main() {
        RAYLIB_VERSION_MAJOR = 7;
        return 0;
    }
}
"#;
    let mutation_options = CompilationOptions::new()
        .with_source("main.slx", const_mutation_consumer)
        .with_dependency_binary(raylib_program.clone());
    let mut mutation_context = CompilationContext::new(mutation_options);
    let mut mutation_pipeline = CompilationPipeline::standard();
    let mutation_result = mutation_pipeline.execute(&mut mutation_context);
    assert!(
        mutation_result.is_err() || !mutation_context.binding_errors.is_empty(),
        "Assigning to imported top-level const must fail binding"
    );
    let has_e0210 = mutation_context
        .binding_errors
        .iter()
        .any(|(_, binding_error)| {
            matches!(binding_error, BindingError::CannotAssignToConst { .. })
        });
    assert!(
        has_e0210,
        "Expected E0210 CannotAssignToConst, got: {:?}",
        mutation_context.binding_errors
    );

    // Negative 2: removed Raylib:: wrapper class and snake_case duplicate must be rejected
    let legacy_consumer = r#"
package game;

import raylib.*;

public class Main {
    public static int32 main() {
        Raylib::InitWindow(800, 600, "Legacy");
        init_window(800, 600, "Snake");
        return 0;
    }
}
"#;
    let legacy_options = CompilationOptions::new()
        .with_source("main.slx", legacy_consumer)
        .with_dependency_binary(raylib_program);
    let mut legacy_context = CompilationContext::new(legacy_options);
    let mut legacy_pipeline = CompilationPipeline::standard();
    let legacy_result = legacy_pipeline.execute(&mut legacy_context);
    assert!(
        legacy_result.is_err() || !legacy_context.binding_errors.is_empty(),
        "Removed Raylib:: wrapper and snake_case duplicates must be rejected"
    );
}

#[test]
fn test_indexed_slxast01_lazy_deserialization_prunes_unused_declarations() {
    let mut lib_source = String::from("package biglib;\n\n");
    for idx in 0..20 {
        lib_source.push_str(&format!(
            "public class Widget{idx} {{ public int32 value = {idx}; public Widget{idx}() {{}} }}\n"
        ));
    }

    let lib_options = CompilationOptions::new()
        .with_package_metadata("biglib", "1.0.0", "Large Library")
        .with_source("Widgets.slx", &lib_source);
    let mut lib_context = CompilationContext::new(lib_options);
    let mut lib_pipeline = CompilationPipeline::standard();
    assert!(
        lib_pipeline.execute(&mut lib_context).is_ok(),
        "Large library compilation must succeed"
    );

    let lib_program = lib_context
        .emission_artifacts
        .expect("Emission artifacts must exist")
        .program;
    assert!(
        lib_program
            .export_manifest
            .exported_ast_bytes
            .starts_with(PUBLIC_API_AST_MAGIC),
        "Libraries must emit SLXAPI01 binary Light-AST bytes"
    );

    let consumer_source = r#"
package client;

import biglib.*;

public class Main {
    public static int32 main() {
        Widget3 widget = new Widget3();
        return widget.value;
    }
}
"#;
    let consumer_options = CompilationOptions::new()
        .with_source("Main.slx", consumer_source)
        .with_dependency_binary(lib_program);
    let mut consumer_context = CompilationContext::new(consumer_options);
    let mut consumer_pipeline = CompilationPipeline::standard();
    let consumer_result = consumer_pipeline.execute(&mut consumer_context);
    assert!(
        consumer_result.is_ok(),
        "Consumer compiling against SLXAST01 indexed AST must succeed: {consumer_result:?}"
    );

    let dep_source_id = consumer_context
        .source_names
        .iter()
        .position(|name| name.contains("biglib"))
        .expect("biglib external source must exist");
    let dep_ast = consumer_context.ast[dep_source_id]
        .as_ref()
        .expect("biglib AST must be present");
    assert!(
        dep_ast.declarations.len() < 10,
        "Lazy SLXAST01 deserialization should retain only Widget3 and skip unused widgets (got {})",
        dep_ast.declarations.len()
    );
}

#[test]
fn test_issue_441_cross_package_ctor_default_args_and_extern_super() {
    let lib_source = r#"
package camlib;

public class BaseCamera {
    public int32 x;
    public int32 y;

    public BaseCamera(int32 init_x, int32 init_y = 45) {
        this.x = init_x;
        this.y = init_y;
    }
}

public class ChildBox<T> extends BaseCamera {
    public T item;

    public ChildBox(int32 init_x, T init_item) : super(init_x) {
        this.item = init_item;
    }
}
"#;
    let lib_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_package_metadata("camlib", "1.0.0", "Camera Lib")
        .with_source("camlib.slx", lib_source);
    let mut lib_context = CompilationContext::new(lib_options);
    let mut lib_pipeline = CompilationPipeline::standard();
    lib_pipeline
        .execute(&mut lib_context)
        .expect("camlib compilation must succeed");
    let lib_program = lib_context
        .emission_artifacts
        .expect("camlib artifacts must exist")
        .program;

    let lib_api = lib_program.export_manifest.resolve_public_api_ast();
    let lib_summary = lib_api.render_api_signature_summary();
    assert!(
        lib_summary.contains("int32 init_y = 45"),
        "PublicApiAst must preserve default parameter value: {lib_summary}"
    );
    let has_super_args = lib_api.items.iter().any(|item| match item {
        PublicApiItem::Class(cls) => cls.methods.iter().any(|method| {
            method.is_constructor
                && method
                    .body_ast
                    .as_ref()
                    .is_some_and(|body| !body.serialized_super_args.is_empty())
        }),
        _ => false,
    });
    assert!(
        has_super_args,
        "PublicApiAst must preserve generic constructor super() AST arguments"
    );

    let consumer_source = r#"
package app;

import camlib.*;

class SubCamera extends BaseCamera {
    public SubCamera(int32 init_x) : super(init_x) {
    }
}

public class Main {
    public static int32 main() {
        BaseCamera cam = new BaseCamera(10);
        SubCamera sub = new SubCamera(20);
        ChildBox<int32> box = new ChildBox<int32>(30, 5);
        return cam.y + sub.y + box.item;
    }
}
"#;
    let consumer_options = CompilationOptions::new()
        .with_source("Main.slx", consumer_source)
        .with_dependency_binary(lib_program);
    let mut consumer_context = CompilationContext::new(consumer_options);
    let mut consumer_pipeline = CompilationPipeline::standard();
    let consumer_result = consumer_pipeline.execute(&mut consumer_context);
    assert!(
        consumer_result.is_ok(),
        "Consumer using cross-package default ctor args and extern super() must compile: {consumer_result:?}"
    );
}

#[test]
fn test_issue_442_external_slxp_generic_list_size_and_for_each() {
    let lib_source = r#"
package solixlib::collections;

public class List<T> {
    private T[] data;
    private int32 count;

    public List() {
        this.data = new T[4];
        this.count = 0;
    }

    private void grow() {
        T[] next = new T[this.data.length * 2];
        int32 idx = 0;
        while (idx < this.count) {
            next[idx] = this.data[idx];
            idx = idx + 1;
        }
        this.data = next;
    }

    public int32 size() {
        return this.count;
    }

    public void add(T item) {
        if (this.count == this.data.length) {
            this.grow();
        }
        this.data[this.count] = item;
        this.count = this.count + 1;
    }

    public void for_each(void(*)(T) action) {
        int32 idx = 0;
        while (idx < this.count) {
            action(this.data[idx]);
            idx = idx + 1;
        }
    }

    public List<U> map<U>(U(*)(T) transform) {
        List<U> out = new List<U>();
        int32 idx = 0;
        while (idx < this.count) {
            out.add(transform(this.data[idx]));
            idx = idx + 1;
        }
        return out;
    }
}
"#;
    let lib_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_package_metadata("solixlib", "1.0.0", "Std Collections")
        .with_source("List.slx", lib_source);
    let mut lib_context = CompilationContext::new(lib_options);
    let mut lib_pipeline = CompilationPipeline::standard();
    lib_pipeline
        .execute(&mut lib_context)
        .expect("solixlib::collections must compile");
    let lib_program = lib_context
        .emission_artifacts
        .expect("solixlib artifacts must exist")
        .program;

    let consumer_source = r#"
package game;

import solixlib::collections::*;

public class Entity {
    public int32 hp;
    public Entity(int32 hp) { this.hp = hp; }
}

public class Main {
    private List<Entity> entities;

    public static int32 main() {
        List children = new List<Entity>();
        children.add(new Entity(10));
        children.add(new Entity(20));
        int32 n = children.size();
        children.for_each((entity) => { int32 x = entity.hp; });
        children.for_each((game::Entity entity) => { int32 y = entity.hp; });
        List<int32> hps = children.map<int32>((entity) => entity.hp);
        return n + hps.size();
    }
}
"#;
    let consumer_options = CompilationOptions::new()
        .with_source("Main.slx", consumer_source)
        .with_dependency_binary(lib_program);
    let mut consumer_context = CompilationContext::new(consumer_options);
    let mut consumer_pipeline = CompilationPipeline::standard();
    let consumer_result = consumer_pipeline.execute(&mut consumer_context);
    assert!(
        consumer_result.is_ok(),
        "External .slxp List<Entity> size/add/for_each/map/deduction must compile: {consumer_result:?}"
    );
}

#[test]
fn test_transitive_public_dependency_detection_and_resolution() {
    use solix_common::solver::{
        DependencyRequirement, DependencyVisibility, InMemoryModuleSolver, PackageVersion,
        SolvedPackage,
    };
    use std::sync::Arc;

    // 1. Base library: math_core
    let math_src = r#"
package math_core;

public class Vec2 {
    public float64 x;
    public float64 y;
    public Vec2(float64 x, float64 y) {
        this.x = x;
        this.y = y;
    }
}
"#;
    let math_opts = CompilationOptions::new()
        .with_package_metadata("math_core", "1.0.0", "Math Core")
        .with_profile(BuildProfile::Release)
        .with_source("Vec2.slx", math_src);
    let mut math_ctx = CompilationContext::new(math_opts);
    let mut math_pipe = CompilationPipeline::standard();
    assert!(math_pipe.execute(&mut math_ctx).is_ok());
    let math_prog = math_ctx.emission_artifacts.expect("math_core").program;

    // 2. Middle library: physics (publicly re-exports math_core in a signature)
    let mut math_req = DependencyRequirement::new("math_core", PackageVersion::new(1, 0, 0));
    math_req.visibility = DependencyVisibility::Public;

    let mut solver = InMemoryModuleSolver::new();
    solver.add_package(SolvedPackage::new(
        "math_core",
        PackageVersion::new(1, 0, 0),
        math_prog,
    ));
    let solver_arc: Arc<dyn solix_common::solver::ModuleSolver> = Arc::new(solver.clone());

    let physics_src = r#"
package physics;

import math_core.Vec2;

public class Body {
    public Vec2 pos;
    public Body(Vec2 pos) {
        this.pos = pos;
    }
    public Vec2 get_pos() {
        return this.pos;
    }
}
"#;
    let physics_opts = CompilationOptions::new()
        .with_package_metadata("physics", "1.0.0", "Physics")
        .with_profile(BuildProfile::Release)
        .with_dependency_spec(math_req)
        .with_solver(solver_arc.clone())
        .with_source("Body.slx", physics_src);
    let mut physics_ctx = CompilationContext::new(physics_opts);
    let mut physics_pipe = CompilationPipeline::standard();
    let phys_res = physics_pipe.execute(&mut physics_ctx);
    assert!(
        phys_res.is_ok(),
        "physics compilation must succeed: {phys_res:?}"
    );
    let physics_prog = physics_ctx.emission_artifacts.expect("physics").program;

    // Verify PublicApiAst automatically recorded math_core in public_dependencies!
    let physics_api = physics_prog.export_manifest.resolve_public_api_ast();
    assert!(
        physics_api
            .public_dependencies
            .iter()
            .any(|dep| dep.name == "math_core" && dep.visibility == DependencyVisibility::Public),
        "PublicApiAst must automatically record transitive public dependency 'math_core': {:?}",
        physics_api.public_dependencies
    );

    // 3. Downstream app depends only on physics and resolves math_core::Vec2 transitively
    solver.add_package(SolvedPackage::new(
        "physics",
        PackageVersion::new(1, 0, 0),
        physics_prog,
    ));
    let app_solver: Arc<dyn solix_common::solver::ModuleSolver> = Arc::new(solver);
    let physics_req = DependencyRequirement::new("physics", PackageVersion::new(1, 0, 0));

    let app_src = r#"
package game;

import physics.Body;
import math_core.Vec2;

public class Main {
    public static int32 main() {
        Body body = new Body(new Vec2(3.0, 4.0));
        Vec2 pos = body.get_pos();
        return (int32)(pos.x + pos.y);
    }
}
"#;
    let app_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_dependency_spec(physics_req)
        .with_solver(app_solver)
        .with_source("Main.slx", app_src);
    let mut app_ctx = CompilationContext::new(app_opts);
    let mut app_pipe = CompilationPipeline::standard();
    let app_res = app_pipe.execute(&mut app_ctx);
    assert!(
        app_res.is_ok(),
        "Consumer app must resolve transitive public dependency math_core::Vec2: {app_res:?}"
    );
}

#[test]
fn test_generic_class_destructor_preserved_in_public_api_ast() {
    let source = r#"
package sync_lib;

public class Guard<T> {
    private T value;
    public int32 released;

    public Guard(T value) {
        this.value = value;
        this.released = 0;
    }

    ~Guard() {
        this.released = 1;
    }
}
"#;
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_source("guard.slx", source);
    let mut context = CompilationContext::new(options);
    let mut pipeline = CompilationPipeline::standard();
    pipeline
        .execute(&mut context)
        .expect("compile generic guard");

    let api_bytes = context
        .emission_artifacts
        .expect("emission artifacts")
        .program
        .exported_ast_bytes;
    let api_ast = PublicApiAst::decode(&api_bytes).expect("decode PublicApiAst");
    let guard_dtor = api_ast.items.iter().find_map(|item| match item {
        solix_common::bytecode::light_ast::PublicApiItem::Class(cls)
            if cls.simple_name == "Guard" =>
        {
            cls.methods.iter().find(|method| method.is_destructor)
        }
        _ => None,
    });
    let guard_dtor = guard_dtor.expect("generic class destructor must be exported");
    assert!(
        guard_dtor.body_ast.is_some(),
        "generic class destructor body_ast must be serialized"
    );
}
