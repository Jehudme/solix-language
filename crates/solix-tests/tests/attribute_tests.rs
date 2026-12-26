//! Integration tests for the core `Attribute` system:
//! lexing, parsing, semantic validation (`E0340`–`E0348`), retention policies,
//! `@Target`, `@Repeatable(min, max)`, `@Requires<T>`, `@ConflictsWith<T>`, meta-attribute flattening, `.slxb` v1.4
//! round-trip (including `from_bytes_manifest_only`), and runtime `Reflect` builtins.

use solix_common::bytecode::{
    ATTR_FLAG_KEEP, AttributeRetention, AttributeTargetKind, AttributeValue, BinaryProgram,
    FLAG_HAS_ATTRIBUTES, LocalVariableDebugInfo, VERSION_MAJOR, VERSION_MINOR,
};
use solix_common::types::{PrimitiveKind, Type};
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_compilation::{BuildProfile, CompilationDiagnostic};
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, VirtualMachine};

fn compile_source(
    source: &str,
    profile: BuildProfile,
) -> Result<BinaryProgram, Vec<CompilationDiagnostic>> {
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(profile);
    let mut context = CompilationContext::new(options);
    CompilationPipeline::for_profile(profile).execute(&mut context)?;
    let artifacts = context
        .emission_artifacts
        .take()
        .expect("emission artifacts");
    Ok(artifacts.program)
}

fn assert_compile_error(source: &str, expected_code: &str) {
    let result = compile_source(source, BuildProfile::Debug);
    match result {
        Ok(_) => panic!("expected compile error {expected_code}, but compilation succeeded"),
        Err(diagnostics) => {
            let codes: Vec<&str> = diagnostics
                .iter()
                .map(CompilationDiagnostic::error_code)
                .collect();
            assert!(
                codes.contains(&expected_code),
                "expected error code {expected_code}, got {codes:?}\nfull diagnostics: {diagnostics:#?}"
            );
        }
    }
}

fn run_source(source: &str, jit_mode: JitMode) -> (i32, Vec<String>) {
    let program = compile_source(source, BuildProfile::Debug).expect("program should compile");
    let options = RuntimeOptions::new()
        .with_binary(program)
        .with_jit_override(Some(jit_mode));
    let context = RuntimeContext::new(options).expect("runtime context");
    let mut vm = VirtualMachine::new(context);
    let exit = match vm.run() {
        Ok(solix_runtime::Value::I32(code)) => code,
        Ok(solix_runtime::Value::I64(code)) => code as i32,
        Ok(_) => vm.exit_code.unwrap_or(0),
        Err(err) => panic!(
            "runtime error under {jit_mode:?}: {}\nstdout={:?}",
            vm.format_runtime_error(&err),
            vm.stdout
        ),
    };
    let stdout = vm.stdout.clone();
    vm.verify_clean_memory()
        .unwrap_or_else(|leak| panic!("ARC leak under {jit_mode:?}: {leak:?}"));
    (exit, stdout)
}

#[test]
fn test_positive_parse_and_emit_all_target_kinds() {
    let source = r#"
package demo;

@Repeatable(max = -1)
public abstract class Tag extends Attribute {
    public string label = "default";
}

public enum Severity {
    LOW = 0,
    HIGH = 5
}

public abstract class Meta extends Attribute {
    public string name;
    public int32 count = 1;
    public bool enabled = true;
    public Severity level = Severity::HIGH;
    public string[] tags = ["a", "b"];
}

@Tag("iface")
public interface IService {
    @Tag("iface_method")
    void ping(@Tag("iface_param") int32 code);
}

@Tag("enum_decl")
public enum Mode {
    @Tag("variant_a")
    FAST = 1,
    SLOW = 2
}

@Tag("first")
@Tag("second")
@Meta(name = "worker", count = 2 + 3, enabled = false, level = Severity::LOW, tags = ["x", "y"])
public class Worker implements IService {
    @Tag("field_attr")
    public int32 value = 0;

    @Tag("ctor_attr")
    public Worker(@Tag("ctor_param") int32 initial) {
        this.value = initial;
    }

    @Tag("dtor_attr")
    ~Worker() {}

    @Tag("op_attr")
    public Worker operator +(Worker other) {
        return new Worker(this.value + other.value);
    }

    @Tag("method_attr")
    public void ping(@Tag("method_param") int32 code) {
        this.value = code;
    }
}

public int32 main() {
    Worker worker = new Worker(10);
    worker.ping(20);
    return worker.value;
}
"#;

    let program = compile_source(source, BuildProfile::Debug).expect("should compile");
    assert_eq!(program.version_major, VERSION_MAJOR);
    assert_eq!(program.version_minor, VERSION_MINOR);
    assert_ne!(program.flags & FLAG_HAS_ATTRIBUTES, 0);
    assert!(!program.attributes.entries.is_empty());

    // Confirm class has 2 stacked @Tag entries and 1 @Meta entry with folded constant fields.
    let worker_tags: Vec<_> = program
        .attributes
        .entries
        .iter()
        .filter(|entry| {
            entry.target_kind == AttributeTargetKind::Class
                && entry.target_symbol.ends_with("Worker")
                && entry.attribute.attr_short_name == "Tag"
        })
        .collect();
    assert_eq!(worker_tags.len(), 2, "expected 2 stacked @Tag attributes");

    let worker_meta = program
        .attributes
        .entries
        .iter()
        .find(|entry| {
            entry.target_kind == AttributeTargetKind::Class
                && entry.target_symbol.ends_with("Worker")
                && entry.attribute.attr_short_name == "Meta"
        })
        .expect("expected @Meta on Worker");
    assert_eq!(
        worker_meta.attribute.field("name"),
        Some(&AttributeValue::String("worker".to_string()))
    );
    assert_eq!(
        worker_meta.attribute.field("count"),
        Some(&AttributeValue::Int(5))
    );
    assert_eq!(
        worker_meta.attribute.field("enabled"),
        Some(&AttributeValue::Bool(false))
    );
    assert_eq!(
        worker_meta.attribute.field("level"),
        Some(&AttributeValue::Enum {
            type_symbol: "demo::Severity".to_string(),
            variant_name: "LOW".to_string(),
            value: 0,
        })
    );
    assert_eq!(
        worker_meta.attribute.field("tags"),
        Some(&AttributeValue::Array(vec![
            AttributeValue::String("x".to_string()),
            AttributeValue::String("y".to_string()),
        ]))
    );

    // Confirm field, interface, enum, enum variant, and parameter entries were emitted.
    assert!(
        program
            .attributes
            .entries
            .iter()
            .any(|entry| entry.target_kind == AttributeTargetKind::Field
                && entry.member_name == "value")
    );
    assert!(
        program
            .attributes
            .entries
            .iter()
            .any(|entry| entry.target_kind == AttributeTargetKind::Interface)
    );
    assert!(
        program
            .attributes
            .entries
            .iter()
            .any(|entry| entry.target_kind == AttributeTargetKind::Enum)
    );
    assert!(
        program
            .attributes
            .entries
            .iter()
            .any(
                |entry| entry.target_kind == AttributeTargetKind::EnumVariant
                    && entry.member_name == "FAST"
            )
    );
    assert!(
        program
            .attributes
            .entries
            .iter()
            .any(|entry| entry.target_kind == AttributeTargetKind::Parameter)
    );

    // Verify full .slxb v1.4 round-trip and manifest-only skip path.
    let bytes = program.try_to_bytes().expect("serialize v1.4");
    let decoded = BinaryProgram::from_bytes(&bytes).expect("decode full v1.4");
    assert_eq!(decoded.version_minor, 5);
    assert_eq!(decoded.attributes, program.attributes);

    let manifest_only =
        BinaryProgram::from_bytes_manifest_only(&bytes).expect("decode manifest-only v1.4");
    assert_eq!(manifest_only.attributes, program.attributes);
}

#[test]
fn test_positive_slxb_manifest_only_skips_local_variables_with_type_json() {
    let source = r#"
package demo;
public abstract class Marker extends Attribute {
    public string label = "ok";
}
@Marker("present")
public class Item {}
public int32 main() {
    int32 local_val = 42;
    return local_val;
}
"#;
    let mut program = compile_source(source, BuildProfile::Debug).expect("compile");
    // Ensure at least one LocalVarDebugEntry is present so the 3-string skip path is exercised.
    program.functions[0]
        .local_variables
        .push(LocalVariableDebugInfo {
            register: 0,
            name: "local_val".to_string(),
            type_name: "int32".to_string(),
            var_type: Type::Primitive(PrimitiveKind::Int32),
            start_pc: 0,
            end_pc: 1,
            is_parameter: false,
        });
    program.functions[0].attr_flags = ATTR_FLAG_KEEP;

    let bytes = program.try_to_bytes().expect("serialize");
    let full = BinaryProgram::from_bytes(&bytes).expect("full decode");
    assert_eq!(full.functions[0].attr_flags, ATTR_FLAG_KEEP);

    let manifest_only =
        BinaryProgram::from_bytes_manifest_only(&bytes).expect("manifest-only decode");
    assert_eq!(manifest_only.attributes, program.attributes);
}

#[test]
fn test_positive_retention_source_class_runtime_and_inherited_and_meta_flatten() {
    let source = r#"
package demo;

@Retention(RetentionPolicy::SOURCE)
public abstract class SourceOnly extends Attribute {
    public string note = "drop";
}

@Retention(RetentionPolicy::CLASS)
public abstract class ClassOnly extends Attribute {
    public string note = "hidden_at_runtime";
}

@Retention(RetentionPolicy::RUNTIME)
public abstract class ServiceTag extends Attribute {
    public string role = "base";
}

public abstract class TestAttr extends Attribute {
    public string label = "case";
}

@ServiceTag("composed")
public abstract class ComposedService extends Attribute {
}

@SourceOnly("gone")
@ClassOnly("in_slxb_only")
@ServiceTag("root")
public class BaseSvc {
}

public class DerivedSvc extends BaseSvc {
}

@ComposedService
public class FlatSvc {
}

public class Runner {
    private static int32 executed = 0;

    @TestAttr("adds_one")
    public static void run_test() {
        Runner::executed = Runner::executed + 7;
    }

    public static int32 get_executed() {
        return Runner::executed;
    }
}

native bool __solix_reflect_has_class_attr(string cls_name, string attr_name);
native bool __solix_reflect_has_method_attr(string fn_name, string attr_name);
native int64[] __solix_reflect_find_classes_with_attr(string attr_name);
native int64[] __solix_reflect_find_methods_with_attr(string attr_name);
native int64 __solix_reflect_get_attr_count(int64 target_kind, int64 target_id, string attr_name);
native string __solix_reflect_get_attr_field_string(int64 target_kind, int64 target_id, string attr_name, string field_name);
native void __solix_reflect_invoke_static(int64 func_id);

public int32 main() {
    if (__solix_reflect_has_class_attr("demo::BaseSvc", "SourceOnly")) {
        return 1;
    }
    if (__solix_reflect_has_class_attr("demo::BaseSvc", "ClassOnly")) {
        return 2;
    }
    if (!__solix_reflect_has_class_attr("demo::BaseSvc", "ServiceTag")) {
        return 3;
    }
    if (__solix_reflect_has_class_attr("demo::DerivedSvc", "ServiceTag")) {
        return 4;
    }
    if (!__solix_reflect_has_class_attr("demo::FlatSvc", "ServiceTag")) {
        return 5;
    }
    if (!__solix_reflect_has_method_attr("demo::Runner::run_test", "TestAttr")) {
        return 6;
    }

    // BaseSvc, FlatSvc (flattened meta-attr), and ComposedService itself (@Inherited removed).
    int64[] service_classes = __solix_reflect_find_classes_with_attr("ServiceTag");
    if (service_classes.length != 3) {
        return 7;
    }

    int64[] tests = __solix_reflect_find_methods_with_attr("TestAttr");
    if (tests.length != 1) {
        return 8;
    }
    int64 test_id = tests[0];
    if (__solix_reflect_get_attr_count(1L, test_id, "TestAttr") != 1L) {
        return 9;
    }
    string label = __solix_reflect_get_attr_field_string(1L, test_id, "TestAttr", "label");
    if (label != "adds_one") {
        return 10;
    }

    __solix_reflect_invoke_static(test_id);
    if (Runner::get_executed() != 7) {
        return 11;
    }

    BaseSvc b = new BaseSvc();
    DerivedSvc d = new DerivedSvc();
    FlatSvc f = new FlatSvc();
    return 42;
}
"#;

    // Check binary retention rules first.
    let program = compile_source(source, BuildProfile::Debug).expect("compile");
    assert!(
        !program
            .attributes
            .entries
            .iter()
            .any(|entry| entry.attribute.attr_short_name == "SourceOnly"),
        "SOURCE retention must be omitted from .slxb"
    );
    let class_only = program
        .attributes
        .entries
        .iter()
        .find(|entry| entry.attribute.attr_short_name == "ClassOnly")
        .expect("CLASS retention must remain in .slxb");
    assert_eq!(class_only.attribute.retention, AttributeRetention::Class);

    // Run under both interpreter and eager JIT.
    for jit_mode in [JitMode::Off, JitMode::Eager] {
        let (exit, stdout) = run_source(source, jit_mode);
        assert_eq!(
            exit, 42,
            "unexpected exit code under {jit_mode:?}; stdout={stdout:?}"
        );
    }
}

#[test]
fn test_negative_binder_attribute_error_codes() {
    // E0340: NotAnAttribute
    assert_compile_error(
        r#"
public class Plain {}
@Plain
public class Target {}
public int32 main() { return 0; }
"#,
        "E0340",
    );

    // E0341: AttributeMustBeAbstract
    assert_compile_error(
        r#"
public class ConcreteAttr extends Attribute {}
public int32 main() { return 0; }
"#,
        "E0341",
    );

    // E0342: InvalidAttributeTarget
    assert_compile_error(
        r#"
@Target(AttributeTarget::CLASS)
public abstract class OnlyClass extends Attribute {}
public class Holder {
    @OnlyClass
    public void run() {}
}
public int32 main() { return 0; }
"#,
        "E0342",
    );

    // E0343: DuplicateAttribute (non-Repeatable)
    assert_compile_error(
        r#"
public abstract class Once extends Attribute {}
@Once
@Once
public class Holder {}
public int32 main() { return 0; }
"#,
        "E0343",
    );

    // E0344: UnknownAttributeArgument
    assert_compile_error(
        r#"
public abstract class Info extends Attribute {
    public string name = "";
}
@Info(bogus = "x")
public class Holder {}
public int32 main() { return 0; }
"#,
        "E0344",
    );

    // E0345: MissingAttributeArgument
    assert_compile_error(
        r#"
public abstract class Info extends Attribute {
    public string name;
}
@Info
public class Holder {}
public int32 main() { return 0; }
"#,
        "E0345",
    );

    // E0346: NonConstantAttributeArg
    assert_compile_error(
        r#"
public abstract class Info extends Attribute {
    public int32 num = 0;
}
public int32 compute() { return 5; }
@Info(compute())
public class Holder {}
public int32 main() { return 0; }
"#,
        "E0346",
    );

    // E0347: InvalidAttributeFieldType
    assert_compile_error(
        r#"
public class Payload {}
public abstract class BadAttr extends Attribute {
    public Payload data;
}
public int32 main() { return 0; }
"#,
        "E0347",
    );

    // E0348: CyclicMetaAttribute
    assert_compile_error(
        r#"
@MetaB
public abstract class MetaA extends Attribute {}
@MetaA
public abstract class MetaB extends Attribute {}
public int32 main() { return 0; }
"#,
        "E0348",
    );

    // E0217: Cannot instantiate Attribute subclass with `new`
    assert_compile_error(
        r#"
public abstract class MyAttr extends Attribute {}
public int32 main() {
    MyAttr inst = new MyAttr();
    return 0;
}
"#,
        "E0217",
    );
}

#[test]
fn test_positive_generic_attributes_explicit_deduced_and_prelude_bounds() {
    let source = r#"
package demo;

public abstract class RequiresAttr<T : Attribute> extends Attribute {}

public abstract class UUID<Format> extends Attribute {
    public Format uuid;
}

public abstract class NumTag<T : PrimitiveNumber> extends Attribute {
    public T value;
}

public abstract class ArrTag<T : PrimitiveArray> extends Attribute {
    public T items;
}

public abstract class NumArrTag<T : PrimitiveNumberArray> extends Attribute {
    public T nums;
}

public abstract class MarkerSvc extends Attribute {}

@RequiresAttr<MarkerSvc>
@UUID<string>(uuid = "abc-123")
@NumTag<int32>(value = 7)
@ArrTag<string[]>(items = ["a", "b"])
@NumArrTag<int32[]>(nums = [1, 2, 3])
public class ExplicitTarget {}

@UUID<uint64>(uuid = 73827483)
public class ExplicitUIntTarget {}

@UUID(uuid = 998738974)
public class DeducedIntTarget {}

@UUID(uuid = "deduced-str")
public class DeducedStrTarget {}

@UUID(uuid = (uint64)42)
public class DeducedCastUIntTarget {}

public class NumBox<T : PrimitiveNumber> {
    public T held;
}

public class ArrBox<T : PrimitiveArray> {
    public T held;
}

public class NumArrBox<T : PrimitiveNumberArray> {
    public T held;
}

public int32 main() {
    NumBox<int32> num_box = new NumBox<int32>();
    num_box.held = 5;
    ArrBox<string[]> arr_box = new ArrBox<string[]>();
    NumArrBox<float64[]> num_arr_box = new NumArrBox<float64[]>();
    if (arr_box != null && num_arr_box != null) {
        return num_box.held;
    }
    return 0;
}
"#;
    let program = compile_source(source, BuildProfile::Debug).expect("compile generic attrs");
    assert_eq!(program.version_minor, 5);

    let find_attr = |cls_suffix: &str, attr_short: &str| {
        program
            .attributes
            .entries
            .iter()
            .find(|entry| {
                entry.target_kind == AttributeTargetKind::Class
                    && entry.target_symbol.ends_with(cls_suffix)
                    && entry.attribute.attr_short_name == attr_short
            })
            .unwrap_or_else(|| panic!("missing @{attr_short} on {cls_suffix}"))
    };

    assert_eq!(
        find_attr("ExplicitTarget", "RequiresAttr")
            .attribute
            .type_args,
        vec!["demo::MarkerSvc".to_string()]
    );
    assert_eq!(
        find_attr("ExplicitTarget", "UUID").attribute.type_args,
        vec!["string".to_string()]
    );
    assert_eq!(
        find_attr("ExplicitUIntTarget", "UUID").attribute.type_args,
        vec!["uint64".to_string()]
    );
    assert_eq!(
        find_attr("DeducedIntTarget", "UUID").attribute.type_args,
        vec!["int32".to_string()]
    );
    assert_eq!(
        find_attr("DeducedStrTarget", "UUID").attribute.type_args,
        vec!["string".to_string()]
    );
    assert_eq!(
        find_attr("DeducedCastUIntTarget", "UUID")
            .attribute
            .type_args,
        vec!["uint64".to_string()]
    );

    // Verify v1.4 round-trip preserves type_args.
    let bytes = program.try_to_bytes().expect("serialize v1.4");
    let decoded = BinaryProgram::from_bytes(&bytes).expect("decode v1.4");
    assert_eq!(decoded.attributes, program.attributes);
}

#[test]
fn test_negative_generic_attribute_and_marker_bound_errors() {
    // Non-Attribute passed to <T : Attribute>
    assert_compile_error(
        r#"
public class NotAnAttr {}
public abstract class RequiresAttr<T : Attribute> extends Attribute {}
@RequiresAttr<NotAnAttr>
public class Sample {}
public int32 main() { return 0; }
"#,
        "E0352",
    );

    // Wrong type argument arity
    assert_compile_error(
        r#"
public abstract class UUID<T> extends Attribute {
    public T uuid;
}
@UUID<string, int32>(uuid = "x")
public class Sample {}
public int32 main() { return 0; }
"#,
        "E0352",
    );

    // Conflicting deduced types across two fields sharing T
    assert_compile_error(
        r#"
public abstract class Range<T> extends Attribute {
    public T start;
    public T end;
}
@Range(start = 1, end = "two")
public class Sample {}
public int32 main() { return 0; }
"#,
        "E0352",
    );

    // Mutable class substituted into generic field T fails E0347 at use site
    assert_compile_error(
        r#"
public class MutableBox {}
public abstract class UUID<T> extends Attribute {
    public T uuid;
}
@UUID<MutableBox>(uuid = 1)
public class Sample {}
public int32 main() { return 0; }
"#,
        "E0347",
    );

    // PrimitiveNumber rejects string
    assert_compile_error(
        r#"
public abstract class NumAttr<T : PrimitiveNumber> extends Attribute {
    public T val;
}
@NumAttr<string>(val = "bad")
public class Sample {}
public int32 main() { return 0; }
"#,
        "E0352",
    );

    // PrimitiveArray rejects non-array
    assert_compile_error(
        r#"
public class ArrBox<T : PrimitiveArray> {
    public T held;
}
public int32 main() {
    ArrBox<int32> bad_box = new ArrBox<int32>();
    return 0;
}
"#,
        "E0297",
    );

    // PrimitiveNumberArray rejects string[]
    assert_compile_error(
        r#"
public class NumArrBox<T : PrimitiveNumberArray> {
    public T held;
}
public int32 main() {
    NumArrBox<string[]> bad_box = new NumArrBox<string[]>();
    return 0;
}
"#,
        "E0297",
    );
}

#[test]
fn test_positive_repeatable_bounds_requires_and_conflicts() {
    let source = r#"
package demo;

public abstract class Service extends Attribute {}
public abstract class Singleton extends Attribute {}
public abstract class Transient extends Attribute {}

@Requires<Service>
@ConflictsWith<Singleton>
public abstract class RequestScoped extends Attribute {}

@RequestScoped
public abstract class ComposedRequest extends Attribute {}

@Repeatable(min = 2, max = 3)
public abstract class Tag extends Attribute {
    public string label;
}

@Service
@RequestScoped
@Tag("one")
@Tag("two")
public class ValidHandler {}

@Service
@ComposedRequest
@Tag("a")
@Tag("b")
@Tag("c")
public class ValidComposed {}

@Singleton
@Transient
public class ValidUnrelated {}

public int32 main() { return 0; }
"#;
    let program = compile_source(source, BuildProfile::Debug).expect("compile meta-attrs");
    assert!(!program.attributes.entries.is_empty());
}

#[test]
fn test_negative_meta_attribute_errors_and_inherited_removed() {
    // @ConflictsWith<T> symmetric check (E0349)
    assert_compile_error(
        r#"
public abstract class Alpha extends Attribute {}
@ConflictsWith<Alpha>
public abstract class Beta extends Attribute {}
@Alpha
@Beta
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0349",
    );

    // @ConflictsWith<T> via composed meta-attribute (E0349)
    assert_compile_error(
        r#"
public abstract class Singleton extends Attribute {}
@ConflictsWith<Singleton>
public abstract class RequestScoped extends Attribute {}
@RequestScoped
public abstract class ComposedReq extends Attribute {}
@Singleton
@ComposedReq
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0349",
    );

    // @Requires<T> missing required attribute (E0350)
    assert_compile_error(
        r#"
public abstract class Service extends Attribute {}
@Requires<Service>
public abstract class Route extends Attribute {}
@Route
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0350",
    );

    // @Repeatable(min = 2, max = 3) too few (E0351)
    assert_compile_error(
        r#"
@Repeatable(min = 2, max = 3)
public abstract class Tag extends Attribute { public string label; }
@Tag("only_one")
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0351",
    );

    // @Repeatable(min = 1, max = 2) too many (E0351)
    assert_compile_error(
        r#"
@Repeatable(min = 1, max = 2)
public abstract class Tag extends Attribute { public string label; }
@Tag("1")
@Tag("2")
@Tag("3")
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0351",
    );

    // @Inherited has been removed
    assert_compile_error(
        r#"
@Inherited
public abstract class OldTag extends Attribute {}
public int32 main() { return 0; }
"#,
        "E0201",
    );
}

#[test]
fn test_positive_conditional_flags_and_profile_injection() {
    let source = r#"
package demo;

@Conditional("__DEBUG_PROFILE")
public class DebugOnlyHelper {
    public static int32 value() {
        return 7;
    }
}

@Conditional("FEATURE_A")
@Conditional("FEATURE_B")
public class BothRequired {
    public static int32 value() { return 99; }
}

@Conditional("DISABLED_FLAG", enabled = false)
public class EnabledWhenFlagAbsent {
    public static int32 value() { return 11; }
}

@Conditional("NONEXISTENT_A")
public class DeadRefA {}

@Conditional("NONEXISTENT_A")
public class DeadRefB {
    public DeadRefA other;
    public int32 unused_method() {
        int32 never_used = 123;
        return never_used;
    }
}

public int32 main() {
    return 0;
}
"#;

    // Debug profile auto-injects __DEBUG_PROFILE; FEATURE_A+FEATURE_B absent.
    let debug_prog = compile_source(source, BuildProfile::Debug).expect("compile debug");
    assert!(
        debug_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("DebugOnlyHelper"))
    );
    assert!(
        debug_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("EnabledWhenFlagAbsent"))
    );
    assert!(
        !debug_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("BothRequired"))
    );
    assert!(
        !debug_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("DeadRefA") || cls.symbol.ends_with("DeadRefB"))
    );

    // Release profile omits __DEBUG_PROFILE.
    let release_prog = compile_source(source, BuildProfile::Release).expect("compile release");
    assert!(
        !release_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("DebugOnlyHelper"))
    );

    // AND semantics: only ONE flag does NOT enable BothRequired; BOTH flags DO.
    let mut ctx_one = CompilationContext::new(
        CompilationOptions::new()
            .with_source("main.slx", source)
            .with_profile(BuildProfile::Debug)
            .with_cfg_flag("FEATURE_A")
            .with_cfg_flag("DISABLED_FLAG"),
    );
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut ctx_one)
        .expect("compile one flag");
    let prog_one = ctx_one.emission_artifacts.expect("artifacts").program;
    assert!(
        !prog_one
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("BothRequired"))
    );
    assert!(
        !prog_one
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("EnabledWhenFlagAbsent"))
    );

    let mut ctx_both = CompilationContext::new(
        CompilationOptions::new()
            .with_source("main.slx", source)
            .with_profile(BuildProfile::Debug)
            .with_cfg_flags(vec!["FEATURE_A".to_string(), "FEATURE_B".to_string()]),
    );
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut ctx_both)
        .expect("compile both flags");
    let prog_both = ctx_both.emission_artifacts.expect("artifacts").program;
    assert!(
        prog_both
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("BothRequired"))
    );

    // Manifest `flags` + auto `__CUSTOM_PROFILE`.
    let yaml = r#"
manifest_version: 1
configuration:
  name: flagged_app
  version: 0.1.0
profiles:
  release:
    entrypoint: Main::main
  custom:
    entrypoint: Main::main
    flags:
      - TRACE_NET
"#;
    let manifest = solix_common::project::ProjectManifest::from_yaml_str(yaml).expect("manifest");
    let resolved = manifest.resolve_profile("custom").expect("custom profile");
    assert!(resolved.flags.contains("__CUSTOM_PROFILE"));
    assert!(resolved.flags.contains("TRACE_NET"));
}

#[test]
fn test_negative_conditional_disabled_symbol_and_non_constant_flag() {
    // Active code referencing disabled function fails to bind (E0201).
    assert_compile_error(
        r#"
@Conditional("ONLY_ON")
public int32 helper() { return 1; }
public int32 main() { return helper(); }
"#,
        "E0201",
    );

    // Non-constant flag argument fails with E0346.
    assert_compile_error(
        r#"
public class Holder { public static string F = "X"; }
@Conditional(Holder::F)
public class Bad {}
public int32 main() { return 0; }
"#,
        "E0346",
    );
}

#[test]
fn test_positive_keep_inline_and_jit_attributes() {
    use solix_common::JitMode;
    use solix_common::bytecode::{
        ATTR_FLAG_FORCE_JIT, ATTR_FLAG_INLINE, ATTR_FLAG_NO_INLINE, ATTR_FLAG_NO_JIT, TargetKind,
    };

    let source = r#"
package demo;

@Keep("reflection target")
public int32 kept_helper() {
    return 99;
}

public int32 dead_helper() {
    return 123;
}

@Inline(InlineMode::ON)
public int32 big_inlined(int32 val) {
    int32 acc = val;
    acc = acc + 1;
    acc = acc + 2;
    acc = acc + 3;
    acc = acc + 4;
    acc = acc + 5;
    acc = acc + 6;
    acc = acc + 7;
    acc = acc + 8;
    return acc;
}

@Inline(InlineMode::OFF)
public int32 tiny_no_inline(int32 val) {
    return val + 1;
}

@Jit(JitMode::EAGER)
@Inline(InlineMode::OFF)
public int32 eager_fn(int32 val) {
    return val * 2;
}

@Jit(JitMode::OFF)
@Inline(InlineMode::OFF)
public int32 interp_fn(int32 val) {
    return val * 3;
}

@Keep
@Inline(InlineMode::ON)
@Jit(JitMode::EAGER)
public class FastOps {
    @Keep
    public static int32 inherited_fast(int32 val) {
        return val + 10;
    }

    @Inline(InlineMode::OFF)
    @Jit(JitMode::OFF)
    public static int32 overridden_slow(int32 val) {
        return val + 20;
    }
}

public int32 main() {
    return big_inlined(1)
        + tiny_no_inline(2)
        + eager_fn(3)
        + interp_fn(4)
        + FastOps::inherited_fast(5)
        + FastOps::overridden_slow(6);
}
"#;
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(BuildProfile::Release)
        .with_target_kind(TargetKind::Executable)
        .with_strip_dead_code(true)
        .with_inline_threshold(2)
        .with_jit_mode(JitMode::Tiered);
    let mut ctx = CompilationContext::new(options);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut ctx)
        .expect("compile hints");
    let method_attrs: Vec<_> = ctx
        .binding_artifacts
        .as_ref()
        .expect("binding artifacts")
        .resolved_attributes
        .by_method_fqn
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                v.iter()
                    .map(|r| r.attr_short_name.clone())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let program = ctx.emission_artifacts.expect("artifacts").program;

    let all_syms: Vec<&str> = program
        .functions
        .iter()
        .map(|func| func.symbol.as_str())
        .collect();
    let find_fn = |suffix: &str| {
        program.functions.iter().find(|func| {
            let base = func.symbol.split('(').next().unwrap_or(&func.symbol);
            base.ends_with(suffix)
        })
    };

    let kept =
        find_fn("kept_helper").unwrap_or_else(|| panic!("kept_helper missing in {all_syms:?}"));
    assert_ne!(kept.attr_flags & ATTR_FLAG_KEEP, 0);
    assert!(
        find_fn("dead_helper").is_none(),
        "dead_helper should be pruned"
    );

    let no_inline = find_fn("tiny_no_inline").unwrap_or_else(|| {
        panic!("tiny_no_inline missing in {all_syms:?}; method_attrs={method_attrs:?}");
    });
    assert_ne!(no_inline.attr_flags & ATTR_FLAG_NO_INLINE, 0);

    let eager = find_fn("eager_fn").unwrap_or_else(|| panic!("eager_fn missing in {all_syms:?}"));
    assert_eq!(eager.jit_mode, JitMode::Eager);
    assert_ne!(eager.attr_flags & ATTR_FLAG_FORCE_JIT, 0);

    let interp =
        find_fn("interp_fn").unwrap_or_else(|| panic!("interp_fn missing in {all_syms:?}"));
    assert_eq!(interp.jit_mode, JitMode::Off);
    assert_ne!(interp.attr_flags & ATTR_FLAG_NO_JIT, 0);

    let inherited_fast = find_fn("FastOps::inherited_fast")
        .unwrap_or_else(|| panic!("FastOps::inherited_fast missing in {all_syms:?}"));
    assert_eq!(inherited_fast.jit_mode, JitMode::Eager);
    assert_ne!(inherited_fast.attr_flags & ATTR_FLAG_INLINE, 0);

    let overridden_slow = find_fn("FastOps::overridden_slow")
        .unwrap_or_else(|| panic!("FastOps::overridden_slow missing in {all_syms:?}"));
    assert_eq!(overridden_slow.jit_mode, JitMode::Off);
    assert_ne!(overridden_slow.attr_flags & ATTR_FLAG_NO_INLINE, 0);
}

#[test]
fn test_positive_and_negative_entry_point_priority_and_validation() {
    use solix_common::bytecode::TargetKind;

    // 1. Single @EntryPoint stamps binary entry_point and survives strip_dead_code.
    let single_src = r#"
package demo;
@EntryPoint
public int32 start_app() {
    return 42;
}
"#;
    let single_opts = CompilationOptions::new()
        .with_source("main.slx", single_src)
        .with_profile(BuildProfile::Release)
        .with_target_kind(TargetKind::Executable)
        .with_strip_dead_code(true);
    let mut single_ctx = CompilationContext::new(single_opts);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut single_ctx)
        .expect("single @EntryPoint compiles");
    let single_prog = single_ctx.emission_artifacts.expect("artifacts").program;
    assert_eq!(single_prog.entry_point.as_deref(), Some("demo::start_app"));

    // 2. Multiple @EntryPoint with distinct priorities: strictly highest wins, both survive pruning.
    let prio_src = r#"
package demo;
@EntryPoint(priority = 1)
public void low_entry() {}

@EntryPoint(priority = 10)
public int32 high_entry() { return 0; }
"#;
    let prio_opts = CompilationOptions::new()
        .with_source("main.slx", prio_src)
        .with_profile(BuildProfile::Release)
        .with_target_kind(TargetKind::Executable)
        .with_strip_dead_code(true);
    let mut prio_ctx = CompilationContext::new(prio_opts);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut prio_ctx)
        .expect("priority @EntryPoint compiles");
    let prio_prog = prio_ctx.emission_artifacts.expect("artifacts").program;
    assert_eq!(prio_prog.entry_point.as_deref(), Some("demo::high_entry"));
    assert!(
        prio_prog
            .functions
            .iter()
            .any(|func| func.symbol == "demo::low_entry"),
        "lower-priority @EntryPoint must still survive strip_dead_code"
    );

    // 3. Tie at highest priority: entry_point is left unset (None) for runtime --entry.
    let tie_src = r#"
package demo;
@EntryPoint(priority = 5)
public void entry_a() {}

@EntryPoint(priority = 5)
public void entry_b() {}
"#;
    let tie_opts = CompilationOptions::new()
        .with_source("main.slx", tie_src)
        .with_profile(BuildProfile::Release)
        .with_target_kind(TargetKind::Executable)
        .with_strip_dead_code(true);
    let mut tie_ctx = CompilationContext::new(tie_opts);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut tie_ctx)
        .expect("tied @EntryPoint compiles with unset entry_point");
    let tie_prog = tie_ctx.emission_artifacts.expect("artifacts").program;
    assert!(tie_prog.entry_point.is_none());
    assert!(tie_prog.entry_point_id.is_none());

    // 4. Library with 0 @EntryPoint and strip_dead_code=false preserves public functions.
    let lib_src = r#"
package test_target;
public void unreferenced_test_fn() {}
"#;
    let lib_opts = CompilationOptions::new()
        .with_source("lib.slx", lib_src)
        .with_profile(BuildProfile::Debug)
        .with_target_kind(TargetKind::Library)
        .with_strip_dead_code(false);
    let mut lib_ctx = CompilationContext::new(lib_opts);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut lib_ctx)
        .expect("library compiles");
    let lib_prog = lib_ctx.emission_artifacts.expect("artifacts").program;
    assert!(lib_prog.entry_point.is_none());
    assert!(
        lib_prog
            .functions
            .iter()
            .any(|func| func.symbol.ends_with("unreferenced_test_fn"))
    );

    // 5. Invalid @EntryPoint signatures emit E0353.
    assert_compile_error(
        r#"
public class PrivApp {
    @EntryPoint
    private static int32 bad_priv() { return 0; }
}
"#,
        "E0353",
    );
    assert_compile_error(
        r#"
@EntryPoint
public string bad_ret() { return "nope"; }
"#,
        "E0353",
    );
    assert_compile_error(
        r#"
@EntryPoint
public int32 bad_param(int32 num) { return num; }
"#,
        "E0353",
    );
    assert_compile_error(
        r#"
public class App {
    @EntryPoint
    public int32 instance_entry() { return 0; }
}
"#,
        "E0353",
    );
}

#[test]
fn test_positive_diagnostic_attributes_and_suppressions() {
    let source = r#"
package demo;

@Deprecated(message = "use new_fn", since = "2.0")
public int32 old_fn() {
    return 1;
}

@Experimental(message = "API may change", since = "3.11")
public int32 beta_fn() {
    return 2;
}

@MustUse("do not ignore result")
public int32 important_val() {
    return 3;
}

public class Holder {
    @Keep
    private static int32 kept_unused() {
        return 4;
    }
}

@Generated("codegen")
public int32 generated_fn() {
    int32 never_read = 5;
    return old_fn();
}

@Suppress(["W0500"])
public int32 suppressed_deprecated() {
    return old_fn();
}

@Suppress(["unused_variable"])
public int32 suppressed_by_alias() {
    int32 unused_alias_var = 9;
    return 0;
}

public int32 main() {
    int32 first = old_fn();
    int32 second = beta_fn();
    important_val();
    int32 third = important_val();
    return first + second + third + generated_fn() + suppressed_deprecated() + suppressed_by_alias();
}
"#;
    let options = CompilationOptions::new()
        .with_source("main.slx", source)
        .with_profile(BuildProfile::Debug);
    let mut ctx = CompilationContext::new(options);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut ctx)
        .expect("diagnostic attrs compile");

    let codes: Vec<String> = ctx
        .warnings
        .iter()
        .map(|loc| loc.warning.error_code().to_string())
        .collect();
    assert!(
        codes.contains(&"W0500".to_string()),
        "expected W0500 (DeprecatedUsage) in {codes:?}"
    );
    assert!(
        codes.contains(&"W0501".to_string()),
        "expected W0501 (UnusedMustUseResult) in {codes:?}"
    );
    assert!(
        codes.contains(&"W0502".to_string()),
        "expected W0502 (ExperimentalUsage) in {codes:?}"
    );
    // Count W0500: only main() should emit it (generated_fn and suppressed_deprecated suppress it).
    let w0500_count = codes.iter().filter(|code| code.as_str() == "W0500").count();
    assert_eq!(
        w0500_count, 1,
        "expected exactly 1 unsuppressed W0500, got {codes:?}"
    );
    // Count W0501: only the discarded call should emit it.
    let w0501_count = codes.iter().filter(|code| code.as_str() == "W0501").count();
    assert_eq!(w0501_count, 1, "expected exactly 1 W0501, got {codes:?}");
    // @Generated and @Suppress(["unused_variable"]) suppressed W0100.
    assert!(
        !codes.contains(&"W0100".to_string()),
        "did not expect W0100 in {codes:?}"
    );
    // @Keep suppressed W0104 (unused_private_method).
    assert!(
        !codes.contains(&"W0104".to_string()),
        "did not expect W0104 in {codes:?}"
    );
}

#[test]
fn test_positive_block_attributes_conditional_suppress_generated_and_slxb_pc_range() {
    use solix_common::bytecode::AttributeTargetKind;
    use solix_compilation::BuildProfile;

    let source = r#"
package demo;

@Target(AttributeTarget::BLOCK)
@Retention(RetentionPolicy::RUNTIME)
public abstract class TraceBlock extends Attribute {
    public string label = "default";
}

@Conditional("DEBUG_TOOLS")
public class DebugTools {
    public static int32 measure() {
        return 7;
    }
}

public class Main {
    public static int32 compute(int64 big_value) {
        int32 acc = 10;

        // Stripped completely when DEBUG_TOOLS is absent (references stripped class + non-void call).
        @Conditional("DEBUG_TOOLS") {
            int32 measured = DebugTools::measure();
            acc = acc + measured;
        }

        // Scoped warning suppression: only suppresses W0503 inside this block.
        @Suppress(["W0503"]) {
            int32 quiet_narrow = big_value;
            acc = acc + quiet_narrow;
        }

        // Scoped @Generated: suppresses W0100/W0503 inside the block and stores Block metadata in .slxb.
        @Generated("codegen-v1") {
            int32 unused_gen = big_value;
        }

        // Custom RUNTIME block attribute with exact post-optimization PC range.
        @TraceBlock(label = "hot-section") {
            acc = acc + 1;
        }

        // Outside the suppressed/generated blocks, W0503 must still fire!
        int32 loud_narrow = big_value;
        return acc + loud_narrow;
    }

    public static int32 main() {
        return Main::compute(1L);
    }
}
"#;

    // 1. Without DEBUG_TOOLS (release opt pipeline exercises post-opt PC range remapping).
    let opts_off = CompilationOptions::new()
        .with_source("block_attrs.slx", source)
        .with_profile(BuildProfile::Release);
    let mut ctx_off = CompilationContext::new(opts_off);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut ctx_off)
        .expect("block attributes should compile without DEBUG_TOOLS");

    let warn_codes: Vec<&str> = ctx_off
        .warnings
        .iter()
        .map(|loc| loc.warning.error_code())
        .collect();
    let w0503_count = warn_codes.iter().filter(|code| **code == "W0503").count();
    assert_eq!(
        w0503_count, 1,
        "expected exactly 1 unsuppressed W0503 (loud_narrow outside blocks), got {:?}",
        ctx_off.warnings
    );
    assert!(
        !warn_codes.contains(&"W0100"),
        "expected @Generated block to suppress W0100 on unused_gen, got {:?}",
        ctx_off.warnings
    );

    let program = ctx_off
        .emission_artifacts
        .as_ref()
        .expect("emission artifacts")
        .program
        .clone();
    assert_eq!(program.version_minor, 5);

    // @Conditional and @Suppress are SOURCE-retained and must not appear in .slxb Section 8.
    let block_entries: Vec<_> = program
        .attributes
        .entries
        .iter()
        .filter(|entry| entry.target_kind == AttributeTargetKind::Block)
        .collect();
    assert!(
        block_entries
            .iter()
            .all(|entry| entry.attribute.attr_short_name != "Conditional"
                && entry.attribute.attr_short_name != "Suppress"),
        "SOURCE attributes must not be serialized in Section 8: {block_entries:?}"
    );
    let gen_entry = block_entries
        .iter()
        .find(|entry| entry.attribute.attr_short_name == "Generated")
        .expect("expected @Generated block entry in .slxb Section 8");
    assert_eq!(gen_entry.member_index, 1);
    let trace_entry = block_entries
        .iter()
        .find(|entry| entry.attribute.attr_short_name == "TraceBlock")
        .expect("expected @TraceBlock block entry in .slxb Section 8");
    assert_eq!(trace_entry.member_index, 2);
    let pc_parts: Vec<&str> = trace_entry.member_name.split("..").collect();
    assert_eq!(
        pc_parts.len(),
        2,
        "expected 'start_pc..end_pc' in member_name, got '{}'",
        trace_entry.member_name
    );
    let start_pc: u32 = pc_parts[0].parse().expect("start_pc u32");
    let end_pc: u32 = pc_parts[1].parse().expect("end_pc u32");
    let func = &program.functions[trace_entry.target_id as usize];
    assert!(
        start_pc <= end_pc && (end_pc as usize) <= func.instructions.len(),
        "post-optimization PC range {start_pc}..{end_pc} out of bounds for {} instructions",
        func.instructions.len()
    );

    // Round-trip through .slxb v1.5 serialization.
    let bytes = program.to_bytes();
    let decoded = BinaryProgram::from_bytes(&bytes).expect("deserialize v1.5");
    assert!(
        decoded
            .attributes
            .entries
            .iter()
            .any(|entry| entry.target_kind == AttributeTargetKind::Block
                && entry.attribute.attr_short_name == "TraceBlock"
                && entry.member_name == trace_entry.member_name)
    );

    // Execute without DEBUG_TOOLS: 10 + 1 + 1 + 1 = 13.
    let rt_off = RuntimeContext::new(RuntimeOptions::new().with_binary(program))
        .expect("runtime context off");
    let mut vm_off = VirtualMachine::new(rt_off);
    assert_eq!(
        vm_off.run().expect("run off"),
        solix_runtime::Value::I32(13)
    );

    // 2. With DEBUG_TOOLS enabled: 10 + 7 + 1 + 1 + 1 = 20.
    let opts_on = CompilationOptions::new()
        .with_source("block_attrs.slx", source)
        .with_profile(BuildProfile::Debug)
        .with_cfg_flag("DEBUG_TOOLS");
    let mut ctx_on = CompilationContext::new(opts_on);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut ctx_on)
        .expect("block attributes should compile with DEBUG_TOOLS");
    let program_on = ctx_on
        .emission_artifacts
        .as_ref()
        .expect("emission artifacts")
        .program
        .clone();
    let rt_on = RuntimeContext::new(RuntimeOptions::new().with_binary(program_on))
        .expect("runtime context on");
    let mut vm_on = VirtualMachine::new(rt_on);
    assert_eq!(vm_on.run().expect("run on"), solix_runtime::Value::I32(20));
}

#[test]
fn test_negative_inline_rejected_on_block_and_non_block_statement_attr_rejected() {
    // @Inline must be rejected on blocks with E0342 (InvalidAttributeTarget).
    let inline_block = r#"
package demo;
public int32 main() {
    @Inline(InlineMode::ON) {
        return 1;
    }
    return 0;
}
"#;
    let opts = CompilationOptions::new().with_source("inline_block.slx", inline_block);
    let mut ctx = CompilationContext::new(opts);
    let err = CompilationPipeline::default()
        .execute(&mut ctx)
        .expect_err("@Inline on block must fail with E0342");
    assert!(
        err.iter().any(|diag| diag.error_code() == "E0342"),
        "expected E0342, got {err:?}"
    );

    // Attribute before a non-block statement must fail parsing (ExpectedBlock).
    let non_block = r#"
package demo;
public int32 main() {
    @Generated("tool")
    int32 bad = 1;
    return bad;
}
"#;
    let opts_nb = CompilationOptions::new().with_source("non_block.slx", non_block);
    let mut ctx_nb = CompilationContext::new(opts_nb);
    let err_nb = CompilationPipeline::default()
        .execute(&mut ctx_nb)
        .expect_err("attribute before non-block statement must fail parsing");
    assert!(
        err_nb.iter().any(|diag| diag.error_code() == "E0139"),
        "expected E0139 (ExpectedBlock), got {err_nb:?}"
    );
}

#[test]
fn test_positive_extended_reflect_builtins_for_test_runner() {
    let source = r#"
package demo;

native int64[] __solix_reflect_find_methods_with_attr(string attr_name);
native int64 __solix_reflect_get_attr_count(int64 target_kind, int64 target_id, string attr_name);
native string __solix_reflect_get_attr_field_string_at(int64 target_kind, int64 target_id, string attr_name, string field_name, int64 index);
native string[] __solix_reflect_get_attr_type_args(int64 target_kind, int64 target_id, string attr_name);
native string __solix_reflect_get_method_name(int64 func_id);
native string __solix_reflect_get_class_name(int64 class_id);
native int64 __solix_reflect_get_method_owner_class(int64 func_id);
native string __solix_reflect_get_exception_type_name(Exception err);

@Keep
@Retention(RetentionPolicy::RUNTIME)
@Target(AttributeTarget::METHOD)
public abstract class TestCase extends Attribute {}

@Repeatable(max = -1)
@Retention(RetentionPolicy::RUNTIME)
@Target(AttributeTarget::METHOD)
public abstract class Tag extends Attribute {
    public string name;
}

@Retention(RetentionPolicy::RUNTIME)
@Target(AttributeTarget::METHOD)
public abstract class ExpectErr<T : Exception> extends Attribute {}

public class SampleSuite {
    @TestCase
    @Tag("fast")
    @Tag("unit")
    @ExpectErr<NullPointerException>
    public static void check_thing() {}
}

public class Main {
    public static int32 main() {
        int64[] methods = __solix_reflect_find_methods_with_attr("TestCase");
        if (methods.length != 1) { return 1; }
        int64 method_id = methods[0];

        string method_name = __solix_reflect_get_method_name(method_id);
        if (method_name != "demo::SampleSuite::check_thing") {
            return 2;
        }

        int64 owner_id = __solix_reflect_get_method_owner_class(method_id);
        if (owner_id < 0L) { return 3; }
        string class_name = __solix_reflect_get_class_name(owner_id);
        if (class_name != "demo::SampleSuite") {
            return 4;
        }

        int64 tag_count = __solix_reflect_get_attr_count(1L, method_id, "Tag");
        if (tag_count != 2L) { return 5; }
        string tag_zero = __solix_reflect_get_attr_field_string_at(1L, method_id, "Tag", "name", 0L);
        string tag_one = __solix_reflect_get_attr_field_string_at(1L, method_id, "Tag", "name", 1L);
        if (tag_zero != "fast" || tag_one != "unit") {
            return 6;
        }

        string[] type_args = __solix_reflect_get_attr_type_args(1L, method_id, "ExpectErr");
        if (type_args.length != 1) { return 7; }
        if (type_args[0] != "solix::core::NullPointerException" && type_args[0] != "NullPointerException") {
            return 8;
        }

        try {
            throw new NullPointerException("boom");
        } catch (Exception err) {
            string exc_name = __solix_reflect_get_exception_type_name(err);
            if (exc_name != "solix::core::NullPointerException" && exc_name != "NullPointerException") {
                return 9;
            }
        }
        return 0;
    }
}
"#;
    let (exit_code, stdout) = run_source(source, JitMode::Off);
    assert_eq!(exit_code, 0, "stdout={stdout:?}");
}

#[test]
fn test_dependency_entry_point_resolves_and_beats_default_test_entry() {
    let dep_source = r#"
package test_fw;
public class FrameworkHelper {
    public static int32 uncalled_api() {
        return 99;
    }
}
public class FrameworkRunner {
    @EntryPoint(priority = 100)
    public static int32 run(string[] args) {
        return 77;
    }
}
"#;
    let dep_opts = CompilationOptions::new()
        .with_source("framework.slx", dep_source)
        .with_package_metadata("test_fw", "0.1.0", "test framework")
        .with_target_kind(solix_common::TargetKind::Library)
        .with_strip_dead_code(false)
        .with_link_mode(solix_compilation::CompilationContext::LinkMode::Static)
        .with_profile(BuildProfile::Release);
    let mut dep_ctx = CompilationContext::new(dep_opts);
    CompilationPipeline::for_profile(BuildProfile::Release)
        .execute(&mut dep_ctx)
        .expect("framework library should compile");
    let dep_program = dep_ctx
        .emission_artifacts
        .as_ref()
        .expect("dep emission artifacts")
        .program
        .clone();
    assert!(
        dep_program
            .functions
            .iter()
            .any(|func| func.symbol.contains("FrameworkHelper::uncalled_api")),
        "library with @EntryPoint must retain uncalled public API even in static release builds"
    );

    // Consumer with no local entrypoint and default `TestRunner::test` entry configured.
    let consumer_source = r#"
package app_tests;
public class MathTests {
    public static int32 helper() {
        return 42;
    }
}
"#;
    let consumer_opts = CompilationOptions::new()
        .with_source("math_tests.slx", consumer_source)
        .with_package_metadata("app_tests", "0.1.0", "consumer tests")
        .with_target_kind(solix_common::TargetKind::Executable)
        .with_strip_dead_code(false)
        .with_entry_point(Some("TestRunner::test".to_string()))
        .with_dependency_binary(dep_program.clone())
        .with_profile(BuildProfile::Debug);
    let mut consumer_ctx = CompilationContext::new(consumer_opts);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut consumer_ctx)
        .expect("consumer should resolve @EntryPoint from dependency");
    let consumer_program = consumer_ctx
        .emission_artifacts
        .as_ref()
        .expect("consumer emission artifacts")
        .program
        .clone();
    let entry_sym = consumer_program
        .entry_point_symbol
        .as_deref()
        .expect("entry_point_symbol must be set from dependency @EntryPoint");
    assert!(
        entry_sym.contains("FrameworkRunner::run"),
        "expected FrameworkRunner::run, got {entry_sym}"
    );
    assert_eq!(
        consumer_program.entry_point,
        consumer_program.entry_point_symbol
    );

    // Consumer with a local TestRunner::test (virtual priority 0) still loses to dep priority 100.
    let consumer_with_local = r#"
package app_tests;
public class TestRunner {
    public static int32 test() {
        return 1;
    }
}
"#;
    let local_opts = CompilationOptions::new()
        .with_source("local_runner.slx", consumer_with_local)
        .with_package_metadata("app_tests", "0.1.0", "consumer tests")
        .with_target_kind(solix_common::TargetKind::Executable)
        .with_strip_dead_code(false)
        .with_entry_point(Some("TestRunner::test".to_string()))
        .with_dependency_binary(dep_program)
        .with_profile(BuildProfile::Debug);
    let mut local_ctx = CompilationContext::new(local_opts);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut local_ctx)
        .expect("consumer with local fallback should still pick higher-priority dep @EntryPoint");
    let local_entry = local_ctx
        .emission_artifacts
        .as_ref()
        .expect("local emission artifacts")
        .program
        .entry_point_symbol
        .clone()
        .expect("entry_point_symbol must be set");
    assert!(
        local_entry.contains("FrameworkRunner::run"),
        "expected priority 100 dep entry to beat priority 0 local entry, got {local_entry}"
    );

    // Negative: without the dependency binary and without a local entrypoint, emission must fail.
    let orphan_opts = CompilationOptions::new()
        .with_source("math_tests.slx", consumer_source)
        .with_package_metadata("app_tests", "0.1.0", "consumer tests")
        .with_target_kind(solix_common::TargetKind::Executable)
        .with_strip_dead_code(false)
        .with_entry_point(Some("TestRunner::test".to_string()))
        .with_profile(BuildProfile::Debug);
    let mut orphan_ctx = CompilationContext::new(orphan_opts);
    let orphan_err = CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut orphan_ctx)
        .expect_err("consumer with neither local nor dependency entrypoint must fail");
    assert!(
        orphan_err.iter().any(|diag| diag.error_code() == "E0341"
            || diag.to_string().contains("MissingEntryPoint")
            || diag.to_string().contains("could not be resolved")),
        "expected missing entry point error, got {orphan_err:?}"
    );
}

#[test]
fn test_reflect_invoke_static_propagates_guest_exception_to_catch() {
    let source = r#"
package demo;

native int64[] __solix_reflect_find_methods_with_attr(string attr_name);
native void __solix_reflect_invoke_static(int64 func_id);
native string __solix_reflect_get_exception_type_name(Exception err);

@Keep
@Retention(RetentionPolicy::RUNTIME)
@Target(AttributeTarget::METHOD)
public abstract class FailingTest extends Attribute {}

public class Suite {
    @FailingTest
    public static void boom() {
        throw new NullPointerException("reflect boom");
    }
}

public class Main {
    public static int32 main() {
        int64[] methods = __solix_reflect_find_methods_with_attr("FailingTest");
        if (methods.length != 1) { return 1; }
        bool caught = false;
        try {
            __solix_reflect_invoke_static(methods[0]);
        } catch (Exception err) {
            string exc_name = __solix_reflect_get_exception_type_name(err);
            if (exc_name == "solix::core::NullPointerException" || exc_name == "NullPointerException") {
                caught = true;
            } else {
                return 2;
            }
        }
        if (!caught) { return 3; }
        return 0;
    }
}
"#;
    let (exit_off, stdout_off) = run_source(source, JitMode::Off);
    assert_eq!(exit_off, 0, "JitMode::Off stdout={stdout_off:?}");
    let (exit_tiered, stdout_tiered) = run_source(source, JitMode::Tiered);
    assert_eq!(exit_tiered, 0, "JitMode::Tiered stdout={stdout_tiered:?}");
}
