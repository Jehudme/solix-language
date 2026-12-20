//! Comprehensive semantic analysis and type binding integration tests.

#![forbid(unsafe_code)]

use solix_common::{PrimitiveKind, Span, Type};
use solix_compilation::BindingError;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::phases::binder::bind;
use solix_compilation::phases::binder::symbols::{SymbolEntry, SymbolId};
use solix_compilation::phases::lexing::lex;
use solix_compilation::phases::parser::parse;
use solix_compilation::phases::parser::statements::declarations::Modifier;
use std::fs;
use std::path::Path;

#[test]
fn test_positive_multi_file_imports_and_generics_binding() {
    let lib_path = Path::new("tests/fixtures/semantics/positive/declarations_library.slx");
    let consumer_path = Path::new("tests/fixtures/semantics/positive/consumer_program.slx");

    let lib_code = fs::read_to_string(lib_path).expect("Failed to read declarations_library.slx");
    let consumer_code =
        fs::read_to_string(consumer_path).expect("Failed to read consumer_program.slx");

    let options = CompilationOptions::new()
        .with_source("declarations_library.slx", &lib_code)
        .with_source("consumer_program.slx", &consumer_code);

    let mut context = CompilationContext::new(options);

    let lex_meta = lex(&mut context).expect("Lexing multi-source context should succeed");
    assert!(lex_meta.tokens_count > 0);

    let parse_meta = parse(&mut context).expect("Parsing multi-source context should succeed");
    assert_eq!(parse_meta.files_parsed, 2);

    let bind_meta = bind(&mut context).expect("Binding multi-source context should succeed");
    assert!(bind_meta.symbols_bound > 0);
    assert!(bind_meta.classes_bound >= 4); // BaseEntity, User, Repository, ConsumerService

    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("Binding artifacts must be populated");

    // 1. Verify global symbol registration
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.library.BaseEntity")
            .is_some()
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.library.User")
            .is_some()
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.library.Repository")
            .is_some()
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.consumer.ConsumerService")
            .is_some()
    );

    // 2. Verify inheritance and VTable slots
    let user_symbol_id = artifacts
        .symbol_table
        .lookup_global("solix.tests.library.User")
        .expect("User symbol must exist");
    let user_layout = artifacts
        .layouts
        .get(&user_symbol_id)
        .expect("User class layout must exist");

    assert!(user_layout.base_vtable_id.is_some());
    assert!(user_layout.field_offsets.contains_key("id"));
    assert!(user_layout.field_offsets.contains_key("name"));
    assert!(user_layout.field_offsets.contains_key("status"));
    assert!(!user_layout.vtable_methods.is_empty());

    // 3. Verify on-the-fly generic monomorphization
    assert!(
        bind_meta.monomorphized_count >= 1,
        "Repository<User> must be monomorphized on the fly"
    );

    // 4. Verify expression type mapping
    assert!(
        !artifacts.node_types.is_empty(),
        "Node types must be recorded for LSP"
    );
}

#[test]
fn test_positive_master_all_statements_binding() {
    let fixture_path = Path::new("tests/fixtures/syntax/positive/master_all_statements.slx");
    let fixture_code =
        fs::read_to_string(fixture_path).expect("Failed to read master_all_statements.slx");

    let std_collections = r#"
        package std.collections;
        public class List<T> {}
        public class Map<K, V> {}
    "#;
    let std_io = r#"
        package std.io;
        public class File {}
    "#;

    let options = CompilationOptions::new()
        .with_source("master_all_statements.slx", &fixture_code)
        .with_source("std_collections.slx", std_collections)
        .with_source("std_io.slx", std_io);
    let mut context = CompilationContext::new(options);

    lex(&mut context).expect("Lexing master statements fixture should succeed");
    parse(&mut context).expect("Parsing master statements fixture should succeed");

    let bind_meta = bind(&mut context).expect("Binding master statements fixture should succeed");
    assert!(bind_meta.symbols_bound > 0);
    assert!(bind_meta.classes_bound >= 2);

    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("Binding artifacts must be present");

    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.master.BaseEntity")
            .is_some()
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix.tests.master.MasterContainer")
            .is_some()
    );
}

#[test]
fn test_negative_master_semantics_fixture_detects_all_errors_with_recovery() {
    let fixture_path = Path::new("tests/fixtures/semantics/negative/master_invalid_semantics.slx");
    let fixture_code =
        fs::read_to_string(fixture_path).expect("Failed to read master_invalid_semantics.slx");

    let options =
        CompilationOptions::new().with_source("master_invalid_semantics.slx", &fixture_code);
    let mut context = CompilationContext::new(options);

    lex(&mut context).expect("Lexing negative semantics fixture should succeed");
    parse(&mut context).expect("Parsing negative semantics fixture should succeed");

    let bind_result = bind(&mut context);
    assert!(
        bind_result.is_err(),
        "master_invalid_semantics.slx must fail binding and return errors"
    );

    let errors = bind_result.unwrap_err();
    assert!(
        errors.len() >= 5,
        "Binder error recovery must report multiple errors across the file, got: {}",
        errors.len()
    );

    let mut found_invalid_base = false;
    let mut found_cyclic = false;
    let mut found_duplicate = false;
    let mut found_undefined = false;
    let mut found_type_mismatch = false;
    let mut found_break_outside_loop = false;
    let mut found_non_indexable = false;
    let mut found_return_type_mismatch = false;
    let mut found_static_access_via_dot = false;
    let mut found_instance_access_via_scope = false;

    for error in &errors {
        match error {
            BindingError::InvalidBaseClass { .. } => found_invalid_base = true,
            BindingError::CyclicInheritance { .. } => found_cyclic = true,
            BindingError::DuplicateSymbol { .. } => found_duplicate = true,
            BindingError::UndefinedSymbol { .. } => found_undefined = true,
            BindingError::TypeMismatch { .. } => found_type_mismatch = true,
            BindingError::BreakOrContinueOutsideLoop { .. } => found_break_outside_loop = true,
            BindingError::NonIndexableType { .. } => found_non_indexable = true,
            BindingError::ReturnTypeMismatch { .. } => found_return_type_mismatch = true,
            BindingError::StaticAccessViaDot { .. } => found_static_access_via_dot = true,
            BindingError::InstanceAccessViaScopeResolution { .. } => {
                found_instance_access_via_scope = true;
            }
            _ => {}
        }

        // Assert all error codes are standard E0201..E0227 format
        let code = error.error_code();
        assert!(
            code.starts_with("E02"),
            "Error code '{code}' must match standard semantic format 'E02xx'"
        );
        assert!(
            !error.source_span().is_empty(),
            "Error source span must not be empty"
        );
    }

    assert!(
        found_invalid_base,
        "E0205 InvalidBaseClass must be detected"
    );
    assert!(found_cyclic, "E0204 CyclicInheritance must be detected");
    assert!(found_duplicate, "E0202 DuplicateSymbol must be detected");
    assert!(found_undefined, "E0201 UndefinedSymbol must be detected");
    assert!(found_type_mismatch, "E0203 TypeMismatch must be detected");
    assert!(
        found_break_outside_loop,
        "E0219 BreakOrContinueOutsideLoop must be detected"
    );
    assert!(
        found_non_indexable,
        "E0221 NonIndexableType must be detected"
    );
    assert!(
        found_return_type_mismatch,
        "E0213 ReturnTypeMismatch must be detected"
    );
    assert!(
        found_static_access_via_dot,
        "E0226 StaticAccessViaDot must be detected"
    );
    assert!(
        found_instance_access_via_scope,
        "E0227 InstanceAccessViaScopeResolution must be detected"
    );
}

#[test]
fn test_symbol_signature_string_canonical_format() {
    let symbol = SymbolEntry {
        id: SymbolId(1),
        name: "find_user_by_email".to_string(),
        fully_qualified_name: "solix::models::UserService::find_user_by_email".to_string(),
        source_id: 0,
        span: Span::new(0, 0, 10),
        modifiers: vec![Modifier::Public],
        symbol_type: Type::FunctionPointer {
            return_type: Box::new(Type::Class {
                symbol_name: "solix::models::User".to_string(),
                type_arguments: Vec::new(),
            }),
            parameter_types: vec![
                Type::Primitive(PrimitiveKind::Int64),
                Type::Class {
                    symbol_name: "std::string".to_string(),
                    type_arguments: Vec::new(),
                },
                Type::Primitive(PrimitiveKind::Bool),
            ],
        },
        parent_symbol: None,
        members: Vec::new(),
        is_static: false,
        is_const: false,
        slot_index: None,
        parameter_names: Vec::new(),
    };

    assert_eq!(
        symbol.to_signature_string(),
        "solix::models::User find_user_by_email(int64, string, bool)"
    );
}

#[test]
fn test_symbol_signature_string_with_parameter_names() {
    let symbol = SymbolEntry {
        id: SymbolId(2),
        name: "DrawRectangleRounded".to_string(),
        fully_qualified_name: "raylib::DrawRectangleRounded".to_string(),
        source_id: 0,
        span: Span::new(0, 0, 10),
        modifiers: vec![Modifier::Public, Modifier::Static],
        symbol_type: Type::FunctionPointer {
            return_type: Box::new(Type::Primitive(PrimitiveKind::Void)),
            parameter_types: vec![
                Type::Class {
                    symbol_name: "Rectangle".to_string(),
                    type_arguments: Vec::new(),
                },
                Type::Primitive(PrimitiveKind::Float32),
                Type::Primitive(PrimitiveKind::Int32),
                Type::Class {
                    symbol_name: "Color".to_string(),
                    type_arguments: Vec::new(),
                },
            ],
        },
        parent_symbol: None,
        members: Vec::new(),
        is_static: true,
        is_const: false,
        slot_index: None,
        parameter_names: vec![
            "rec".to_string(),
            "roundness".to_string(),
            "segments".to_string(),
            "color".to_string(),
        ],
    };

    assert_eq!(
        symbol.to_signature_string(),
        "void DrawRectangleRounded(Rectangle rec, float32 roundness, int32 segments, Color color)"
    );
}

#[test]
fn test_namespace_qualified_declarations_binding_and_emission() {
    let source_header = r#"
alias solix::types::Count = int32;

enum solix::io::FileMode {
    Read,
    Write
}

interface solix::io::IStream {
    void close();
}

class solix::io::Console {
    public static void print_message(string message) {
    }
}
"#;

    let source_consumer = r#"
import solix.io.Console;
import solix.io.FileMode;
import solix.types.Count;

public int32 main() {
    Console::print_message("Hello from qualified namespace!");
    Count counter = 42;
    FileMode mode = FileMode.Read;
    return counter;
}
"#;

    let options = CompilationOptions::new()
        .with_source("header.slx", source_header)
        .with_source("consumer.slx", source_consumer);

    let mut context = CompilationContext::new(options);

    let lex_result = lex(&mut context).expect("Lexing qualified declarations must succeed");
    assert!(lex_result.tokens_count > 0);

    let parse_result = parse(&mut context).expect("Parsing qualified declarations must succeed");
    assert_eq!(parse_result.files_parsed, 2);

    let bind_result = bind(&mut context).expect("Binding qualified declarations must succeed");
    assert!(bind_result.symbols_bound > 0);

    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("Binding artifacts must be present");

    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix::io::Console")
            .is_some(),
        "solix::io::Console must be registered globally"
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix::io::IStream")
            .is_some(),
        "solix::io::IStream must be registered globally"
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix::io::FileMode")
            .is_some(),
        "solix::io::FileMode must be registered globally"
    );
    assert!(
        artifacts
            .symbol_table
            .lookup_global("solix::types::Count")
            .is_some(),
        "solix::types::Count must be registered globally"
    );
}

#[test]
fn test_strict_foreign_package_symbol_isolation() {
    let foreign_source = r#"
package raylib;

public native void InitWindow(int32 width, int32 height, string title);
"#;

    let unimported_consumer = r#"
public int32 main() {
    InitWindow(800, 600, "test");
    return 0;
}
"#;

    let options_unimported = CompilationOptions::new()
        .with_source("raylib.slx", foreign_source)
        .with_source("consumer.slx", unimported_consumer);

    let mut context_unimported = CompilationContext::new(options_unimported);
    lex(&mut context_unimported).expect("Lexing must succeed");
    parse(&mut context_unimported).expect("Parsing must succeed");
    let bind_unimported_result = bind(&mut context_unimported);

    assert!(
        bind_unimported_result.is_err() || !context_unimported.binding_errors.is_empty(),
        "Using foreign package symbol 'InitWindow' without import must fail binding"
    );

    let imported_consumer = r#"
import raylib.*;

public int32 main() {
    InitWindow(800, 600, "test");
    return 0;
}
"#;

    let options_imported = CompilationOptions::new()
        .with_source("raylib.slx", foreign_source)
        .with_source("consumer.slx", imported_consumer);

    let mut context_imported = CompilationContext::new(options_imported);
    lex(&mut context_imported).expect("Lexing must succeed");
    parse(&mut context_imported).expect("Parsing must succeed");
    let bind_imported_result = bind(&mut context_imported);

    assert!(
        bind_imported_result.is_ok(),
        "Using foreign package symbol 'Raylib' with wildcard import must succeed: {:?}",
        context_imported.binding_errors
    );
}

#[test]
fn test_generic_class_monomorphization_across_namespaces_no_collision() {
    let game_source = r#"
package game.collections;

public class Box<T> {
    public T value;

    public void set_value(T new_value) {
        this.value = new_value;
    }
}
"#;

    let ui_source = r#"
package ui.components;

public class Box<T> {
    public T item;

    public void set_item(T new_item) {
        this.item = new_item;
    }
}
"#;

    let consumer_source = r#"
import game.collections.Box as GameBox;
import ui.components.Box as UiBox;

public int32 main() {
    GameBox<int32> game_container = new GameBox<int32>();
    game_container.value = 42;
    UiBox<int32> ui_container = new UiBox<int32>();
    ui_container.item = 84;
    return game_container.value + ui_container.item;
}
"#;

    let options = CompilationOptions::new()
        .with_source("game_box.slx", game_source)
        .with_source("ui_box.slx", ui_source)
        .with_source("consumer.slx", consumer_source);

    let mut context = CompilationContext::new(options);
    lex(&mut context).expect("Lexing must succeed");
    parse(&mut context).expect("Parsing must succeed");
    let bind_result = bind(&mut context);

    assert!(
        bind_result.is_ok(),
        "Binding generic classes across namespaces must succeed without collision: {:?}",
        context.binding_errors
    );

    // Verify both layouts were monomorphized distinctly with their unique fields
    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("Binding artifacts must be populated");
    let game_box_layout = artifacts
        .layouts
        .values()
        .find(|layout| {
            (layout.class_name.contains("game::collections")
                || layout.class_name.contains("game.collections"))
                && layout.class_name.contains("Box")
        })
        .expect("game::collections::Box<int32> layout must be registered");

    assert!(
        game_box_layout.field_offsets.contains_key("value"),
        "game::collections::Box must contain field 'value'"
    );
    assert!(
        !game_box_layout.field_offsets.contains_key("item"),
        "game::collections::Box must not contain field 'item'"
    );

    let ui_box_layout = artifacts
        .layouts
        .values()
        .find(|layout| {
            (layout.class_name.contains("ui::components")
                || layout.class_name.contains("ui.components"))
                && layout.class_name.contains("Box")
        })
        .expect("ui::components::Box<int32> layout must be registered");

    assert!(
        ui_box_layout.field_offsets.contains_key("item"),
        "ui::components::Box must contain field 'item'"
    );
    assert!(
        !ui_box_layout.field_offsets.contains_key("value"),
        "ui::components::Box must not contain field 'value'"
    );
}

#[test]
fn test_call_normalizer_does_not_contaminate_unrelated_class_methods() {
    use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
    use solix_compilation::phases::parser::statements::Statement;
    use solix_compilation::phases::parser::statements::declarations::{ClassMember, Declaration};
    use solix_compilation::phases::parser::statements::expressions::Expression;

    let source = r#"
public class Logger {
    public void write(string text, int32 level = 0) {
    }
}

public class FileWriter {
    public void write(string text) {
    }
}

public class MainApp {
    public static int32 main() {
        FileWriter writer = new FileWriter();
        writer.write("hi");

        Logger logger = new Logger();
        logger.write("boot");
        return 0;
    }
}
"#;

    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_entry_point(Some("MainApp::main".to_string()));
    let mut context = CompilationContext::new(options);
    let result = context.execute();
    assert!(
        result.is_ok(),
        "FileWriter::write('hi') must not fail due to Logger::write default arg pollution: {result:?}"
    );

    let program_ast = context.ast[0].as_ref().expect("AST present");
    let main_body = program_ast
        .declarations
        .iter()
        .find_map(|decl| {
            if let Declaration::Class(cls) = decl
                && &source[cls.name_span.start as usize..cls.name_span.end as usize] == "MainApp"
            {
                for member in &cls.members {
                    if let ClassMember::Method(method) = member {
                        return method.body.as_ref();
                    }
                }
            }
            None
        })
        .expect("MainApp::main body");

    let arg_counts: Vec<usize> = main_body
        .statements
        .iter()
        .filter_map(|stmt| match stmt {
            Statement::Expression(expr_stmt) => match &expr_stmt.expression {
                Expression::MethodCall { arguments, .. } => Some(arguments.len()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(
        arg_counts,
        vec![1, 2],
        "writer.write('hi') must stay at 1 arg while logger.write('boot') injects default arg (2 args)"
    );
}

#[test]
fn test_generic_static_fields_excluded_from_instance_layout_and_overrides_reuse_vtable_slot() {
    use solix_compilation::{BuildProfile, pipeline::CompilationPipeline};

    let source = r#"
public class Box<T> {
    public static int32 count = 10;
    public T value;
    public Box(T value) {
        this.value = value;
    }
}

public class Base {
    public virtual int32 foo() { return 1; }
}

public class Child<T> extends Base {
    public T item;
    public Child(T item) { this.item = item; }
    public override int32 foo() { return 2; }
}

public class Main {
    public static int32 main() {
        Box<int32> b = new Box<int32>(42);
        Base poly = new Child<int32>(7);
        return b.value + poly.foo();
    }
}
"#;
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(BuildProfile::Debug);
    let mut context = CompilationContext::new(options);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut context)
        .expect("generic static field + override should compile");
    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("binding artifacts");
    let find_layout = |needle: &str| {
        artifacts
            .layouts
            .iter()
            .find(|(sym_id, _)| {
                artifacts
                    .symbol_table
                    .get_symbol(**sym_id)
                    .is_some_and(|sym| {
                        sym.name.contains(needle) || sym.fully_qualified_name.contains(needle)
                    })
            })
            .map(|(_, layout)| layout)
    };
    let box_layout = find_layout("Box<").expect("Box<int32> layout");
    assert!(
        !box_layout.field_offsets.contains_key("count"),
        "static field 'count' must not appear in instance field_offsets: {:?}",
        box_layout.field_offsets
    );
    assert_eq!(box_layout.field_offsets.get("value"), Some(&8));

    let base_layout = find_layout("Base").expect("Base layout");
    let child_layout = find_layout("Child<").expect("Child<int32> layout");
    assert_eq!(
        base_layout.method_slots.get("foo()"),
        child_layout.method_slots.get("foo()"),
        "override foo() in Child<T> must reuse Base::foo()'s vtable slot"
    );
    assert_eq!(
        base_layout.vtable_methods.len(),
        child_layout.vtable_methods.len(),
        "override foo() must not append a duplicate vtable slot"
    );
}

#[test]
fn test_audit_group4_alignment_overrides_marker_interface_and_array_literal() {
    let source = r#"
package audit::test;

alias MyInt = int32;

interface Marker {}

class Base {
    public int32 id;
    public float64 score;
    public virtual MyInt compute(MyInt value) { return value; }
}

class Derived extends Base implements Marker {
    public override int32 compute(int32 value) { return value + 1; }
}

enum WideEnum {
    Neg = -1,
    Small = 5
}

class Main {
    public static void main() {
        int32[] bad = ["oops"];
        int32[][] nested = [[1, 2], [3, 4]];
    }
}
"#;
    let options = CompilationOptions::new().with_source("audit_group4.slx", source);
    let mut context = CompilationContext::new(options);
    lex(&mut context).expect("lex");
    parse(&mut context).expect("parse");
    let _ = bind(&mut context);
    let errors = &context.binding_errors;
    let artifacts = context
        .binding_artifacts
        .as_ref()
        .expect("binding artifacts");

    // #7: 8-byte float64 field after 4-byte int32 at offset 8 must align to offset 16 (not 12).
    let base_layout = artifacts
        .layouts
        .iter()
        .find(|(sym_id, _)| {
            artifacts
                .symbol_table
                .get_symbol(**sym_id)
                .is_some_and(|sym| sym.name == "Base")
        })
        .map(|(_, layout)| layout)
        .expect("Base layout");
    assert_eq!(base_layout.field_offsets.get("id"), Some(&8));
    assert_eq!(base_layout.field_offsets.get("score"), Some(&16));

    // #15.2: 0-method marker interface must not copy concrete class vtable into itable_methods.
    let derived_layout = artifacts
        .layouts
        .iter()
        .find(|(sym_id, _)| {
            artifacts
                .symbol_table
                .get_symbol(**sym_id)
                .is_some_and(|sym| sym.name == "Derived")
        })
        .map(|(_, layout)| layout)
        .expect("Derived layout");
    if let Some(marker_slots) = derived_layout.itable_methods.get("Marker") {
        assert!(
            marker_slots.is_empty(),
            "marker interface must have empty itable_methods, got {marker_slots:?}"
        );
    }

    // #15.4: negative enum value must not silently truncate into Some(u32::MAX).
    let neg_variant = artifacts
        .symbol_table
        .lookup_global("audit::test::WideEnum::Neg")
        .and_then(|sym_id| artifacts.symbol_table.get_symbol(sym_id))
        .expect("WideEnum::Neg");
    assert_eq!(neg_variant.slot_index, None);
    let small_variant = artifacts
        .symbol_table
        .lookup_global("audit::test::WideEnum::Small")
        .and_then(|sym_id| artifacts.symbol_table.get_symbol(sym_id))
        .expect("WideEnum::Small");
    assert_eq!(small_variant.slot_index, Some(5));

    // #15.1: override matching across type alias `MyInt` vs `int32` must not emit MethodOverrideMismatch.
    assert!(
        !errors
            .iter()
            .any(|(_, err)| matches!(err, BindingError::MethodOverrideMismatch { .. })),
        "unexpected MethodOverrideMismatch with alias: {errors:?}"
    );

    // #14: array literal element errors must not duplicate across multiple evaluation passes.
    let bad_type_errors = errors
        .iter()
        .filter(|(_, err)| matches!(err, BindingError::TypeMismatch { .. }))
        .count();
    assert!(
        bad_type_errors <= 1,
        "expected at most 1 error for single bad element, got {bad_type_errors}: {errors:?}"
    );
}

#[test]
fn test_group1_static_fields_excluded_and_itable_deduped() {
    let source = r#"
package group1::test;

interface IBase {
    int32 get_id();
}

interface IDerived extends IBase {
    int32 get_id();
}

class PodWithStatics implements IDerived, IBase {
    public static string label = "pod";
    public static int64 counter = 0;
    public int32 id;

    public int32 get_id() {
        return this.id;
    }
}
"#;
    let options = CompilationOptions::new().with_source("group1.slx", source);
    let mut context = CompilationContext::new(options);
    lex(&mut context).expect("lex");
    parse(&mut context).expect("parse");
    let _ = bind(&mut context);
    let artifacts = context.binding_artifacts.expect("binding artifacts");

    let pod_layout = artifacts
        .layouts
        .iter()
        .find(|(sym_id, _)| {
            artifacts
                .symbol_table
                .get_symbol(**sym_id)
                .is_some_and(|sym| sym.name == "PodWithStatics")
        })
        .map(|(_, layout)| layout)
        .expect("PodWithStatics layout");

    // Static fields must not occupy instance offsets or disqualify POD layout.
    assert!(!pod_layout.field_offsets.contains_key("label"));
    assert!(!pod_layout.field_offsets.contains_key("counter"));
    assert!(pod_layout.reference_field_offsets.is_empty());
    assert_eq!(pod_layout.field_offsets.get("id"), Some(&8));
    assert_eq!(pod_layout.instance_size_bytes, 12);

    // Duplicate interface method declarations across IBase/IDerived must not duplicate method slots.
    if let Some(methods) = pod_layout.itable_methods.get("IDerived") {
        let mut unique = methods.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(
            methods.len(),
            unique.len(),
            "duplicate itable method: {methods:?}"
        );
    }

    // compile_class_layout must deduplicate aliased itable keys and emit u32::MAX for unresolved slots.
    let mut iface_to_id = std::collections::HashMap::new();
    iface_to_id.insert("IDerived".to_string(), 7u32);
    iface_to_id.insert("group1::test::IDerived".to_string(), 7u32);
    let compiled = solix_compilation::phases::emitter::object_model::compile_class_layout(
        pod_layout,
        &std::collections::HashMap::new(),
        &iface_to_id,
        None,
    );
    assert!(compiled.vtable.iter().all(|&slot| slot == u32::MAX));
    let iface_7_count = compiled.itable.iter().filter(|(id, _)| *id == 7).count();
    assert_eq!(
        iface_7_count, 1,
        "expected deduplicated iface 7: {:?}",
        compiled.itable
    );

    // qualify_with_package must never prepend a downstream package onto `solix::core::*`.
    assert_eq!(
        solix_common::bytecode::qualify_with_package(
            "solixcube",
            "solix::core::Atomic::native_load"
        ),
        "solix::core::Atomic::native_load"
    );
}

#[test]
fn test_static_aliased_field_assignment_and_prelude_fqn_visibility() {
    let source = r#"
package alias_static_test;

alias TextureHandle = int32;

class Atlas {
    public static TextureHandle handle = 0;

    public static void init() {
        Atlas::handle = 7;
    }
}

class CustomError extends solix::core::RuntimeException {
    public CustomError(string message) : super(message) {}
}
"#;
    let options = CompilationOptions::new()
        .with_source(
            solix_compilation::phases::standard::BUILTIN_PRELUDE_NAME,
            solix_compilation::phases::standard::BUILTIN_PRELUDE_SOURCE,
        )
        .with_source("alias_static.slx", source);
    let mut context = CompilationContext::new(options);
    lex(&mut context).expect("lex");
    parse(&mut context).expect("parse");
    let res = bind(&mut context);
    assert!(
        res.is_ok(),
        "expected static aliased field assignment and prelude FQN inheritance to bind cleanly: {res:?}"
    );
}
