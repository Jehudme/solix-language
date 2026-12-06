//! End-to-end tests for multi-file `.slx` inheritance and cross-package `.slxb`/`.slxp` consumption.
//! Covers GitHub issue #455 with strict `GL-0011` identifier hygiene.

#![forbid(unsafe_code)]

use std::sync::Arc;

use clap::Parser;
use solix_common::bytecode::BinaryProgram;
use solix_common::solver::{
    DependencyRequirement, InMemoryModuleSolver, PackageVersion, SolvedPackage,
};
use solix_common::{DependencyVisibility, TargetKind};
use solix_compilation::CompilationContext::{
    BuildProfile, CompilationContext, CompilationOptions, LinkMode,
};
use solix_runtime::native::builtins::{builtin_print, builtin_println};
use solix_runtime::{RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use solix_tests::common::compile_and_run_multi;
use solix_toolchain::{
    Cli, Commands, NewSubcommand, execute_build, execute_new_package, execute_run,
};

/// Compiles a library package with export metadata enabled for cross-package consumption.
fn compile_library_package(
    package_name: &str,
    version_str: &str,
    sources: &[(&str, &str)],
    dependency_specs: Vec<DependencyRequirement>,
    solver: Option<Arc<InMemoryModuleSolver>>,
    dependency_binaries: &[BinaryProgram],
) -> BinaryProgram {
    let mut options = CompilationOptions::new()
        .with_package_metadata(package_name, version_str, "Test library package")
        .with_target_kind(TargetKind::Library)
        .with_emit_export_metadata(true);

    for (file_name, source_code) in sources {
        options = options.with_source(*file_name, *source_code);
    }
    for spec in dependency_specs {
        options = options.with_dependency_spec(spec);
    }
    if let Some(module_solver) = solver {
        options = options.with_solver(module_solver);
    }
    for dep_bin in dependency_binaries {
        options = options.with_dependency_binary(dep_bin.clone());
    }

    let mut context = CompilationContext::new(options);
    context
        .execute()
        .unwrap_or_else(|diags| panic!("Library '{package_name}' compilation failed: {diags:?}"));

    context
        .emission_artifacts
        .expect("Emission artifacts must be present")
        .program
}

/// Runs a consumer binary alongside its dependency binaries and verifies clean memory.
fn run_with_dependencies(
    consumer_program: BinaryProgram,
    dependency_programs: &[BinaryProgram],
    entry_point: &str,
) -> (Value, VirtualMachine) {
    let mut runtime_options = RuntimeOptions::new();
    for dep_program in dependency_programs {
        runtime_options = runtime_options.with_binary(dep_program.clone());
    }
    runtime_options = runtime_options
        .with_binary(consumer_program)
        .with_entry_point(entry_point)
        .with_native_function("println", builtin_println)
        .with_native_function("print", builtin_print)
        .with_native_function("Console::println", builtin_println)
        .with_native_function("Console::print", builtin_print);

    let runtime_context =
        RuntimeContext::new(runtime_options).expect("RuntimeContext creation failed");
    let mut virtual_machine = VirtualMachine::new(runtime_context);

    let execution_result = virtual_machine.run().expect("VM execution failed");
    if let Err(ref memory_error) = virtual_machine.verify_clean_memory() {
        panic!("CLEAN MEMORY FAILED: {memory_error:?}");
    }

    (execution_result, virtual_machine)
}

// ============================================================================
// 1. Multi-File `.slx` Inheritance (2-Level and 3-Level Chains)
// ============================================================================

#[test]
fn test_multifile_two_level_inheritance_and_interface_dispatch() {
    let sources = [
        (
            "contracts/calculable.slx",
            r#"
            package app.contracts;

            public interface Calculable {
                public int32 compute(int32 input_value);
            }
            "#,
        ),
        (
            "models/base_unit.slx",
            r#"
            package app.models;
            import app.contracts.Calculable;

            public class BaseUnit implements Calculable {
                protected int32 base_offset;

                public BaseUnit(int32 initial_offset) {
                    this.base_offset = initial_offset;
                }

                public virtual int32 compute(int32 input_value) {
                    return input_value + this.base_offset;
                }
            }
            "#,
        ),
        (
            "models/scaled_unit.slx",
            r#"
            package app.models;

            public class ScaledUnit extends BaseUnit {
                private int32 scale_factor;

                public ScaledUnit(int32 initial_offset, int32 initial_scale) : super(initial_offset) {
                    this.scale_factor = initial_scale;
                }

                public override int32 compute(int32 input_value) {
                    return (input_value * this.scale_factor) + this.base_offset;
                }
            }
            "#,
        ),
        (
            "main.slx",
            r#"
            package app;
            import app.contracts.Calculable;
            import app.models.BaseUnit;
            import app.models.ScaledUnit;

            public class Main {
                public static int32 evaluate(Calculable target_unit, int32 sample_value) {
                    return target_unit.compute(sample_value);
                }

                public static int32 main() {
                    BaseUnit base_instance = new BaseUnit(5);
                    BaseUnit derived_as_base = new ScaledUnit(5, 3);
                    Calculable derived_as_iface = new ScaledUnit(2, 4);

                    int32 first_score = base_instance.compute(10);
                    int32 second_score = derived_as_base.compute(10);
                    int32 third_score = Main::evaluate(derived_as_iface, 10);

                    return first_score + second_score + third_score;
                }
            }
            "#,
        ),
    ];

    let (execution_result, _virtual_machine) = compile_and_run_multi(&sources);
    // (10 + 5) + (10 * 3 + 5) + (10 * 4 + 2) = 15 + 35 + 42 = 92
    assert_eq!(execution_result, Value::I32(92));
}

#[test]
fn test_multifile_three_level_abstract_virtual_override_chain() {
    let sources = [
        (
            "contracts/pipeline_step.slx",
            r#"
            package pipeline.contracts;

            public interface PipelineStep {
                public int32 step_weight();
            }
            "#,
        ),
        (
            "core/abstract_processor.slx",
            r#"
            package pipeline.core;
            import pipeline.contracts.PipelineStep;

            public abstract class AbstractProcessor implements PipelineStep {
                protected int32 seed_value;

                public AbstractProcessor(int32 initial_seed) {
                    this.seed_value = initial_seed;
                }

                public abstract int32 transform(int32 payload_value);

                public virtual int32 step_weight() {
                    return 1;
                }
            }
            "#,
        ),
        (
            "stages/intermediate_processor.slx",
            r#"
            package pipeline.stages;
            import pipeline.core.AbstractProcessor;

            public class IntermediateProcessor extends AbstractProcessor {
                protected int32 bias_value;

                public IntermediateProcessor(int32 initial_seed, int32 initial_bias) : super(initial_seed) {
                    this.bias_value = initial_bias;
                }

                public virtual override int32 transform(int32 payload_value) {
                    return payload_value + this.seed_value + this.bias_value;
                }

                public virtual override int32 step_weight() {
                    return 2;
                }
            }
            "#,
        ),
        (
            "stages/final_processor.slx",
            r#"
            package pipeline.stages;

            public class FinalProcessor extends IntermediateProcessor {
                private int32 multiplier_value;

                public FinalProcessor(int32 initial_seed, int32 initial_bias, int32 initial_multiplier)
                    : super(initial_seed, initial_bias) {
                    this.multiplier_value = initial_multiplier;
                }

                public override int32 transform(int32 payload_value) {
                    return (payload_value + this.seed_value + this.bias_value) * this.multiplier_value;
                }

                public override int32 step_weight() {
                    return 3;
                }
            }
            "#,
        ),
        (
            "main.slx",
            r#"
            package pipeline;
            import pipeline.contracts.PipelineStep;
            import pipeline.core.AbstractProcessor;
            import pipeline.stages.IntermediateProcessor;
            import pipeline.stages.FinalProcessor;

            public class Main {
                public static int32 main() {
                    AbstractProcessor mid_node = new IntermediateProcessor(10, 5);
                    AbstractProcessor leaf_node = new FinalProcessor(10, 5, 2);
                    PipelineStep step_ref = leaf_node;

                    int32 mid_output = mid_node.transform(5);
                    int32 leaf_output = leaf_node.transform(5);
                    int32 weight_total = mid_node.step_weight() + step_ref.step_weight();

                    return mid_output + leaf_output + weight_total;
                }
            }
            "#,
        ),
    ];

    let (execution_result, _virtual_machine) = compile_and_run_multi(&sources);
    // mid_output = 5 + 10 + 5 = 20
    // leaf_output = (5 + 10 + 5) * 2 = 40
    // weight_total = 2 + 3 = 5
    // total = 65
    assert_eq!(execution_result, Value::I32(65));
}

// ============================================================================
// 2. Cross-Package `.slxb` Consumption
// ============================================================================

#[test]
fn test_cross_package_inheritance_and_override_dispatch() {
    let base_pkg_source = r#"
package geometry_base;

public class ShapeBase {
    public ShapeBase() {}

    public virtual int32 area() {
        return 16;
    }
}
"#;
    let base_pkg = compile_library_package(
        "geometry_base",
        "1.0.0",
        &[("shape_base.slx", base_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package geometry_app;
import geometry_base.ShapeBase;

class ScaledRectangle extends ShapeBase {
    private int32 width_dimension;
    private int32 height_dimension;

    public ScaledRectangle(int32 initial_width, int32 initial_height) : super() {
        this.width_dimension = initial_width;
        this.height_dimension = initial_height;
    }

    public override int32 area() {
        return this.width_dimension * this.height_dimension;
    }
}

class Main {
    private static int32 compute_area(ShapeBase shape_instance) {
        return shape_instance.area();
    }

    public static int32 main() {
        ShapeBase square_shape = new ShapeBase();
        ShapeBase rect_shape = new ScaledRectangle(5, 7);
        return Main::compute_area(square_shape) + Main::compute_area(rect_shape);
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("geometry_app", "1.0.0", "Geometry consumer")
            .with_dependency_binary(base_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package inheritance must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[base_pkg], "geometry_app::Main::main");
    // 16 + (5 * 7) = 51
    assert_eq!(execution_result, Value::I32(51));
}

#[test]
fn test_cross_package_super_constructor_chaining() {
    let base_pkg_source = r#"
package geometry_base;

public class ShapeBase {
    protected int32 base_dimension;

    public ShapeBase(int32 initial_dimension) {
        this.base_dimension = initial_dimension;
    }

    public virtual int32 area() {
        return this.base_dimension * this.base_dimension;
    }
}
"#;
    let base_pkg = compile_library_package(
        "geometry_base",
        "1.0.0",
        &[("shape_base.slx", base_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package geometry_app;
import geometry_base.ShapeBase;

class ScaledRectangle extends ShapeBase {
    private int32 height_dimension;

    public ScaledRectangle(int32 width_dimension, int32 initial_height) : super(width_dimension) {
        this.height_dimension = initial_height;
    }

    public override int32 area() {
        return this.base_dimension * this.height_dimension;
    }
}

class Main {
    private static int32 compute_area(ShapeBase shape_instance) {
        return shape_instance.area();
    }

    public static int32 main() {
        ShapeBase square_shape = new ShapeBase(4);
        ShapeBase rect_shape = new ScaledRectangle(5, 7);
        return Main::compute_area(square_shape) + Main::compute_area(rect_shape);
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("geometry_app", "1.0.0", "Geometry consumer")
            .with_dependency_binary(base_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package super(...) must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[base_pkg], "geometry_app::Main::main");
    // 4*4 + 5*7 = 16 + 35 = 51
    assert_eq!(execution_result, Value::I32(51));
}

#[test]
fn test_cross_package_generics_instantiation_and_methods() {
    let generics_pkg_source = r#"
package containers_core;

public class Box<ItemType> {
    private ItemType stored_item;

    public Box(ItemType initial_item) {
        this.stored_item = initial_item;
    }

    public ItemType get_item() {
        return this.stored_item;
    }

    public void set_item(ItemType next_item) {
        this.stored_item = next_item;
    }
}
"#;
    let generics_pkg = compile_library_package(
        "containers_core",
        "1.0.0",
        &[("box.slx", generics_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package containers_app;
import containers_core.Box;

public class Main {
    public static int32 main() {
        Box<int32> number_box = new Box<int32>(12);
        number_box.set_item(25);
        int32 box_value = number_box.get_item();

        Box<string> text_box = new Box<string>("solix");
        string label_text = text_box.get_item();

        int32 bonus_value = label_text == "solix" ? 8 : 0;

        return box_value + bonus_value;
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("containers_app", "1.0.0", "Generics consumer")
            .with_dependency_binary(generics_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package generics must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[generics_pkg], "containers_app::Main::main");
    // 25 + 8 = 33
    assert_eq!(execution_result, Value::I32(33));
}

#[test]
fn test_cross_package_generic_static_method() {
    let generics_pkg_source = r#"
package containers_core;

public class GenericOps {
    public static ValueType pick_second<ValueType>(ValueType first_val, ValueType second_val) {
        return second_val;
    }
}
"#;
    let generics_pkg = compile_library_package(
        "containers_core",
        "1.0.0",
        &[("generic_ops.slx", generics_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package containers_app;
import containers_core.GenericOps;

public class Main {
    public static int32 main() {
        return GenericOps::pick_second<int32>(100, 17);
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("containers_app", "1.0.0", "Generic method consumer")
            .with_dependency_binary(generics_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package generic method must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[generics_pkg], "containers_app::Main::main");
    assert_eq!(execution_result, Value::I32(17));
}

#[test]
fn test_cross_package_exception_throw_and_catch() {
    let errors_pkg_source = r#"
package faults_core;

public class Exception {
    public string message;

    public Exception(string initial_message) {
        this.message = initial_message;
    }
}

public class ServiceException extends Exception {
    public int32 error_code;

    public ServiceException(string initial_message, int32 initial_code) : super(initial_message) {
        this.error_code = initial_code;
    }
}

public class RemoteService {
    public static int32 invoke_risky(bool should_fail) {
        if (should_fail) {
            throw new ServiceException("remote failure", 73);
        }
        return 10;
    }
}
"#;
    let errors_pkg = compile_library_package(
        "faults_core",
        "1.0.0",
        &[("service_errors.slx", errors_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package faults_app;
import faults_core.Exception;
import faults_core.ServiceException;
import faults_core.RemoteService;

public class Main {
    public static int32 main() {
        int32 captured_code = 0;
        int32 ok_result = RemoteService::invoke_risky(false);
        try {
            RemoteService::invoke_risky(true);
        } catch (ServiceException caught_err) {
            captured_code = caught_err.error_code;
        }
        return ok_result + captured_code;
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("faults_app", "1.0.0", "Exceptions consumer")
            .with_dependency_binary(errors_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package exceptions must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[errors_pkg], "faults_app::Main::main");
    // 10 + 73 = 83
    assert_eq!(execution_result, Value::I32(83));
}

#[test]
fn test_cross_package_operator_overloads() {
    let math_pkg_source = r#"
package math_vectors;

public class Vector2D {
    public int32 coord_x;
    public int32 coord_y;

    public Vector2D(int32 initial_x, int32 initial_y) {
        this.coord_x = initial_x;
        this.coord_y = initial_y;
    }

    public Vector2D operator +(Vector2D other_vector) {
        return new Vector2D(this.coord_x + other_vector.coord_x, this.coord_y + other_vector.coord_y);
    }

    public bool operator ==(Vector2D other_vector) {
        return this.coord_x == other_vector.coord_x && this.coord_y == other_vector.coord_y;
    }
}
"#;
    let math_pkg = compile_library_package(
        "math_vectors",
        "1.0.0",
        &[("vector2d.slx", math_pkg_source)],
        Vec::new(),
        None,
        &[],
    );

    let consumer_source = r#"
package math_app;
import math_vectors.Vector2D;

public class Main {
    public static int32 main() {
        Vector2D first_vec = new Vector2D(3, 4);
        Vector2D second_vec = new Vector2D(7, 11);
        Vector2D sum_vec = first_vec + second_vec;
        Vector2D expected_vec = new Vector2D(10, 15);

        if (sum_vec == expected_vec) {
            return sum_vec.coord_x + sum_vec.coord_y;
        }
        return 0;
    }
}
"#;
    let mut consumer_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("math_app", "1.0.0", "Operator overload consumer")
            .with_dependency_binary(math_pkg.clone())
            .with_source("main.slx", consumer_source),
    );
    consumer_ctx
        .execute()
        .expect("Consumer compilation with cross-package operator overloads must succeed");
    let consumer_bin = consumer_ctx
        .emission_artifacts
        .expect("Consumer artifacts must exist")
        .program;

    let (execution_result, _virtual_machine) =
        run_with_dependencies(consumer_bin, &[math_pkg], "math_app::Main::main");
    // 10 + 15 = 25
    assert_eq!(execution_result, Value::I32(25));
}

// ============================================================================
// 3. Diamond Transitive `public` vs `private` Dependency Visibility
// ============================================================================

#[test]
fn test_diamond_transitive_public_vs_private_dependency_visibility() {
    let core_pkg = compile_library_package(
        "core_tokens",
        "1.0.0",
        &[(
            "core_token.slx",
            r#"
package core_tokens;

public class CoreToken {
    public static int32 token_value() {
        return 10;
    }
}
"#,
        )],
        Vec::new(),
        None,
        &[],
    );
    let core_hash = core_pkg.compute_sha256();

    let mut mid_solver = InMemoryModuleSolver::new();
    mid_solver.add_package(SolvedPackage::new(
        "core_tokens",
        PackageVersion::new(1, 0, 0),
        core_pkg.clone(),
    ));
    let mid_solver_arc = Arc::new(mid_solver);

    // public_mid re-exports core_tokens via DependencyVisibility::Public
    let public_mid = compile_library_package(
        "public_mid",
        "1.0.0",
        &[(
            "public_bridge.slx",
            r#"
package public_mid;
import core_tokens.CoreToken;

public class PublicBridge {
    public static int32 bridge_value() {
        return CoreToken::token_value() + 20;
    }
}
"#,
        )],
        vec![
            DependencyRequirement::new("core_tokens", PackageVersion::new(1, 0, 0))
                .with_sha256(core_hash.clone())
                .with_visibility(DependencyVisibility::Public),
        ],
        Some(mid_solver_arc.clone()),
        &[],
    );

    // private_mid encapsulates core_tokens via DependencyVisibility::Private
    let private_mid = compile_library_package(
        "private_mid",
        "1.0.0",
        &[(
            "private_bridge.slx",
            r#"
package private_mid;
import core_tokens.CoreToken;

public class PrivateBridge {
    public static int32 secret_value() {
        return CoreToken::token_value() + 30;
    }
}
"#,
        )],
        vec![
            DependencyRequirement::new("core_tokens", PackageVersion::new(1, 0, 0))
                .with_sha256(core_hash)
                .with_visibility(DependencyVisibility::Private),
        ],
        Some(mid_solver_arc),
        &[],
    );

    let mut combined_solver = InMemoryModuleSolver::new();
    combined_solver.add_package(SolvedPackage::new(
        "core_tokens",
        PackageVersion::new(1, 0, 0),
        core_pkg,
    ));
    combined_solver.add_package(SolvedPackage::new(
        "public_mid",
        PackageVersion::new(1, 0, 0),
        public_mid,
    ));
    combined_solver.add_package(SolvedPackage::new(
        "private_mid",
        PackageVersion::new(1, 0, 0),
        private_mid,
    ));
    let combined_solver_arc = Arc::new(combined_solver);

    // 1. Negative check: consumer depending ONLY on private_mid cannot import encapsulated core_tokens
    let encapsulated_app_source = r#"
package app_encapsulated;
import core_tokens.CoreToken;
import private_mid.PrivateBridge;

public class Main {
    public static int32 main() {
        return CoreToken::token_value() + PrivateBridge::secret_value();
    }
}
"#;
    let mut encapsulated_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_link_mode(LinkMode::Dynamic)
            .with_package_metadata("app_encapsulated", "1.0.0", "Encapsulated check")
            .with_dependency_spec(DependencyRequirement::new(
                "private_mid",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(combined_solver_arc.clone())
            .with_source("main.slx", encapsulated_app_source),
    );
    let encapsulated_res = encapsulated_ctx.execute();
    assert!(
        encapsulated_res.is_err(),
        "Private transitive dependency 'core_tokens' must be encapsulated and invisible to downstream consumers"
    );

    // 2. Positive diamond check: consumer depends on public_mid (exposing core_tokens) and private_mid
    let diamond_app_source = r#"
package app_diamond;
import core_tokens.CoreToken;
import public_mid.PublicBridge;
import private_mid.PrivateBridge;

public class Main {
    public static int32 main() {
        return CoreToken::token_value() + PublicBridge::bridge_value() + PrivateBridge::secret_value();
    }
}
"#;
    let mut diamond_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_link_mode(LinkMode::Dynamic)
            .with_package_metadata("app_diamond", "1.0.0", "Diamond visibility consumer")
            .with_dependency_spec(DependencyRequirement::new(
                "public_mid",
                PackageVersion::new(1, 0, 0),
            ))
            .with_dependency_spec(DependencyRequirement::new(
                "private_mid",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(combined_solver_arc.clone())
            .with_source("main.slx", diamond_app_source),
    );
    diamond_ctx
        .execute()
        .expect("Diamond consumer using public re-exported dependency must compile");
    let diamond_bin = diamond_ctx
        .emission_artifacts
        .expect("Diamond artifacts must exist")
        .program;

    let runtime_context = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(diamond_bin)
            .with_entry_point("app_diamond::Main::main")
            .with_verify_checksums(true)
            .with_solver(combined_solver_arc),
    )
    .expect("RuntimeContext for diamond app must initialize");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let execution_result = virtual_machine
        .run()
        .expect("Diamond execution must succeed");
    // 10 + 30 + 40 = 80
    assert_eq!(execution_result, Value::I32(80));
    assert!(
        virtual_machine.verify_clean_memory().is_ok(),
        "Diamond execution must leave clean memory"
    );
}

// ============================================================================
// 4. `.slxp` Package Build + Run E2E
// ============================================================================

#[test]
fn test_slxp_multifile_package_build_and_run_e2e() {
    let temp_workspace = tempfile::tempdir().expect("create temp workspace");
    let pkg_dir = temp_workspace.path().join("slxp_e2e_pkg");
    let pkg_dir_str = pkg_dir.to_str().expect("valid utf8 package path");

    let new_cli = Cli::try_parse_from([
        "solix",
        "new",
        "package",
        pkg_dir_str,
        "--name",
        "slxp_e2e_pkg",
        "--no-std",
        "--no-native",
    ])
    .expect("parse solix new package");
    match new_cli.command {
        Commands::New(new_args) => match new_args.subcommand {
            Some(NewSubcommand::Package(pkg_args)) => {
                execute_new_package(pkg_args).expect("execute solix new package");
            }
            _ => panic!("expected NewSubcommand::Package"),
        },
        _ => panic!("expected Commands::New"),
    }

    let base_slx_path = pkg_dir.join("src").join("base_worker.slx");
    std::fs::write(
        &base_slx_path,
        r#"
package slxp_e2e_pkg;

public class BaseWorker {
    protected int32 base_points;

    public BaseWorker(int32 initial_points) {
        this.base_points = initial_points;
    }

    public virtual int32 score(int32 bonus_points) {
        return this.base_points + bonus_points;
    }
}
"#,
    )
    .expect("write base_worker.slx");

    let main_slx_path = pkg_dir.join("src").join("main.slx");
    std::fs::write(
        &main_slx_path,
        r#"
package slxp_e2e_pkg;

class BonusWorker extends BaseWorker {
    private int32 multiplier_factor;

    public BonusWorker(int32 initial_points, int32 initial_multiplier) : super(initial_points) {
        this.multiplier_factor = initial_multiplier;
    }

    public override int32 score(int32 bonus_points) {
        return (this.base_points + bonus_points) * this.multiplier_factor;
    }
}

public class Main {
    public static int32 main() {
        BaseWorker worker_ref = new BonusWorker(10, 3);
        return worker_ref.score(4);
    }
}
"#,
    )
    .expect("write main.slx");

    let build_cli =
        Cli::try_parse_from(["solix", "build", pkg_dir_str]).expect("parse solix build");
    match build_cli.command {
        Commands::Build(build_args) => {
            execute_build(build_args).expect("execute solix build");
        }
        _ => panic!("expected Commands::Build"),
    }

    let slxp_path_to_run = pkg_dir
        .join("build")
        .join("release")
        .join("slxp_e2e_pkg.slxp");
    assert!(
        slxp_path_to_run.exists(),
        "built .slxp artifact must exist at {}",
        slxp_path_to_run.display()
    );

    let run_cli = Cli::try_parse_from([
        "solix",
        "run",
        slxp_path_to_run.to_str().expect("valid utf8 slxp path"),
    ])
    .expect("parse solix run");
    let exit_code = match run_cli.command {
        Commands::Run(run_args) => execute_run(run_args).expect("execute solix run on .slxp"),
        _ => panic!("expected Commands::Run"),
    };
    // (10 + 4) * 3 = 42
    assert_eq!(exit_code, 42);
}
