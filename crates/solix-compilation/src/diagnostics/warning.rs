//! Non-fatal compiler warning diagnostics (`W01xx`–`W05xx`).

#![forbid(unsafe_code)]

use miette::{Diagnostic, Severity, SourceSpan};

/// Structured non-fatal compiler warning emitted during semantic analysis, optimization, or emission.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Diagnostic)]
pub enum CompilationWarning {
    // ------------------------------------------------------------------------
    // W01xx: Unused Code & Dead Declarations
    // ------------------------------------------------------------------------
    #[error("Unused local variable '{name}'")]
    #[diagnostic(
        code(solix::warning::unused_variable),
        severity(Warning),
        help("Remove the variable or prefix its name with '_' if intentionally unused.")
    )]
    UnusedVariable {
        name: String,
        #[label("never read")]
        span: SourceSpan,
    },

    #[error("Unused parameter '{name}'")]
    #[diagnostic(
        code(solix::warning::unused_parameter),
        severity(Warning),
        help("Prefix the parameter name with '_' if intentionally unused.")
    )]
    UnusedParameter {
        name: String,
        #[label("parameter is never read")]
        span: SourceSpan,
    },

    #[error("Unused import '{import_path}'")]
    #[diagnostic(
        code(solix::warning::unused_import),
        severity(Warning),
        help("Remove the unused import directive.")
    )]
    UnusedImport {
        import_path: String,
        #[label("unused import")]
        span: SourceSpan,
    },

    #[error("Unused private field '{field_name}' in class '{class_name}'")]
    #[diagnostic(
        code(solix::warning::unused_private_field),
        severity(Warning),
        help("Remove the unused private field or read it within the class.")
    )]
    UnusedPrivateField {
        class_name: String,
        field_name: String,
        #[label("private field is never read")]
        span: SourceSpan,
    },

    #[error("Unused private method '{method_name}' in class '{class_name}'")]
    #[diagnostic(
        code(solix::warning::unused_private_method),
        severity(Warning),
        help("Remove the unused private method.")
    )]
    UnusedPrivateMethod {
        class_name: String,
        method_name: String,
        #[label("private method is never called")]
        span: SourceSpan,
    },

    #[error("Unreachable dead code statement")]
    #[diagnostic(
        code(solix::warning::dead_code),
        severity(Warning),
        help("Remove code following an unconditional return, throw, break, or continue.")
    )]
    DeadCode {
        #[label("unreachable statement")]
        span: SourceSpan,
    },

    #[error("Return value of non-void call '{callee}' is discarded")]
    #[diagnostic(
        code(solix::warning::unused_return_value),
        severity(Warning),
        help("Assign the returned value to a variable or use it in an expression.")
    )]
    UnusedReturnValue {
        callee: String,
        #[label("discarded return value")]
        span: SourceSpan,
    },

    #[error("Duplicate import '{import_path}'")]
    #[diagnostic(
        code(solix::warning::duplicate_import),
        severity(Warning),
        help("Remove the redundant import statement.")
    )]
    DuplicateImport {
        import_path: String,
        #[label("already imported")]
        span: SourceSpan,
    },

    // ------------------------------------------------------------------------
    // W02xx: Correctness & Suspicious Patterns
    // ------------------------------------------------------------------------
    #[error("Self-assignment to '{target}' has no effect")]
    #[diagnostic(
        code(solix::warning::self_assignment),
        severity(Warning),
        help("Remove the redundant self-assignment or verify the intended variable name.")
    )]
    SelfAssignment {
        target: String,
        #[label("assigned to itself")]
        span: SourceSpan,
    },

    #[error("Constant condition always evaluates to '{value}'")]
    #[diagnostic(
        code(solix::warning::constant_condition),
        severity(Warning),
        help("Simplify the branch or remove dead conditional logic.")
    )]
    ConstantCondition {
        value: bool,
        #[label("always '{value}'")]
        span: SourceSpan,
    },

    #[error("Method '{method_name}' hides base virtual method without 'override'")]
    #[diagnostic(
        code(solix::warning::missing_override),
        severity(Warning),
        help("Add the 'override' modifier to make overriding explicit.")
    )]
    MissingOverride {
        method_name: String,
        #[label("missing 'override' modifier")]
        span: SourceSpan,
    },

    #[error(
        "Narrowing cast from '{source_type}' to '{target_type}' may lose precision or truncate"
    )]
    #[diagnostic(
        code(solix::warning::narrowing_conversion),
        severity(Warning),
        help("Ensure values fit within '{target_type}' before casting.")
    )]
    NarrowingConversion {
        source_type: String,
        target_type: String,
        #[label("narrowing conversion")]
        span: SourceSpan,
    },

    #[error("Empty catch block silently swallows exceptions")]
    #[diagnostic(
        code(solix::warning::empty_catch),
        severity(Warning),
        help("Log, handle, or rethrow the caught exception.")
    )]
    EmptyCatch {
        #[label("empty catch handler")]
        span: SourceSpan,
    },

    #[error("Empty standalone statement ';'")]
    #[diagnostic(
        code(solix::warning::empty_statement),
        severity(Warning),
        help("Remove the redundant semicolon.")
    )]
    EmptyStatement {
        #[label("redundant ';'")]
        span: SourceSpan,
    },

    #[error("Redundant cast: expression is already of type '{target_type}'")]
    #[diagnostic(
        code(solix::warning::redundant_cast),
        severity(Warning),
        help("Remove the unnecessary cast.")
    )]
    RedundantCast {
        target_type: String,
        #[label("redundant cast")]
        span: SourceSpan,
    },

    #[error("Integer division converted to floating-point '{target_type}' may truncate")]
    #[diagnostic(
        code(solix::warning::integer_division_to_float),
        severity(Warning),
        help("Cast at least one operand to '{target_type}' before dividing.")
    )]
    IntegerDivisionToFloat {
        target_type: String,
        #[label("integer division truncates before conversion")]
        span: SourceSpan,
    },

    #[error("Unreachable catch clause for '{catch_type}' (already caught earlier)")]
    #[diagnostic(
        code(solix::warning::unreachable_catch),
        severity(Warning),
        help("Order more specific exception types before broader base classes.")
    )]
    UnreachableCatch {
        catch_type: String,
        #[label("unreachable catch block")]
        span: SourceSpan,
    },

    // ------------------------------------------------------------------------
    // W03xx: Performance Hints
    // ------------------------------------------------------------------------
    #[error("String concatenation inside a loop may cause repeated heap allocations")]
    #[diagnostic(
        code(solix::warning::string_concat_in_loop),
        severity(Warning),
        help(
            "Accumulate segments in a builder/buffer outside the loop when iterating many times."
        )
    )]
    StringConcatInLoop {
        #[label("string concat inside loop")]
        span: SourceSpan,
    },

    #[error("Heap allocation inside a loop may increase ARC churn")]
    #[diagnostic(
        code(solix::warning::alloc_in_loop),
        severity(Warning),
        help("Hoist or reuse the allocation outside the loop when possible.")
    )]
    AllocInLoop {
        #[label("allocation inside loop")]
        span: SourceSpan,
    },

    #[error("Virtual method call '{method_name}' inside a loop prevents direct dispatch")]
    #[diagnostic(
        code(solix::warning::virtual_call_in_loop),
        severity(Warning),
        help(
            "Consider marking the class or method 'final', or hoisting dispatch outside the loop."
        )
    )]
    VirtualCallInLoop {
        method_name: String,
        #[label("virtual dispatch in loop")]
        span: SourceSpan,
    },

    #[error(
        "Inlined function '{function_name}' has {instruction_count} instructions (threshold: {threshold})"
    )]
    #[diagnostic(
        code(solix::warning::large_inline),
        severity(Warning),
        help("Consider removing 'inline' from large functions to reduce bytecode bloat.")
    )]
    LargeInline {
        function_name: String,
        instruction_count: usize,
        threshold: usize,
        #[label("large inline body")]
        span: SourceSpan,
    },

    #[error("Modifier 'inline' on '{function_name}' could not be applied: {reason}")]
    #[diagnostic(
        code(solix::warning::inline_ignored),
        severity(Warning),
        help("Remove 'inline' or simplify the function body so it is eligible for inlining.")
    )]
    InlineIgnored {
        function_name: String,
        reason: String,
        #[label("inline ignored")]
        span: SourceSpan,
    },

    #[error("Closure allocation inside a loop captures outer variables on every iteration")]
    #[diagnostic(
        code(solix::warning::closure_in_loop),
        severity(Warning),
        help(
            "Hoist the lambda outside the loop if the captured values do not change per iteration."
        )
    )]
    ClosureInLoop {
        #[label("closure created in loop")]
        span: SourceSpan,
    },

    #[error(
        "High register pressure in '{function_name}': {register_count} registers (threshold: {threshold})"
    )]
    #[diagnostic(
        code(solix::warning::high_register_pressure),
        severity(Warning),
        help(
            "Split large functions into smaller helpers to improve frame setup and JIT performance."
        )
    )]
    HighRegisterPressure {
        function_name: String,
        register_count: u16,
        threshold: u16,
        #[label("high register usage")]
        span: SourceSpan,
    },

    #[error("Potential ARC reference cycle involving class '{class_name}' and '{target_class}'")]
    #[diagnostic(
        code(solix::warning::potential_arc_cycle),
        severity(Warning),
        help("Consider marking back-reference fields 'weak' to avoid cycle collector overhead.")
    )]
    PotentialArcCycle {
        class_name: String,
        target_class: String,
        #[label("strong cyclic reference")]
        span: SourceSpan,
    },

    #[error(
        "Large class layout for '{class_name}': {instance_size} bytes (threshold: {threshold})"
    )]
    #[diagnostic(
        code(solix::warning::large_class_layout),
        severity(Warning),
        help("Consider decomposing cold fields into a nested helper object.")
    )]
    LargeClassLayout {
        class_name: String,
        instance_size: usize,
        threshold: usize,
        #[label("large instance layout")]
        span: SourceSpan,
    },

    #[error("Exception handler wraps a loop, which may inhibit loop optimizations and SRA")]
    #[diagnostic(
        code(solix::warning::exception_as_control_flow),
        severity(Warning),
        help("Move try/catch outside the hot loop or use explicit bounds/error checks inside.")
    )]
    ExceptionAsControlFlow {
        #[label("try block wrapping loop")]
        span: SourceSpan,
    },

    #[error("Constant pool utilization is high: {used} / {limit} entries ({percent}%)")]
    #[diagnostic(
        code(solix::warning::constant_pool_pressure),
        severity(Warning),
        help(
            "Split the module into smaller packages before hitting the 65,535 constant pool ceiling."
        )
    )]
    ConstantPoolPressure {
        used: usize,
        limit: usize,
        percent: usize,
        #[label("constant pool pressure")]
        span: SourceSpan,
    },

    #[error(
        "Deep inheritance chain on class '{class_name}': depth {depth} (threshold: {threshold})"
    )]
    #[diagnostic(
        code(solix::warning::deep_inheritance),
        severity(Warning),
        help("Prefer composition over deep inheritance hierarchies.")
    )]
    DeepInheritance {
        class_name: String,
        depth: usize,
        threshold: usize,
        #[label("deep inheritance chain")]
        span: SourceSpan,
    },

    #[error("Callable '{name}' declares {param_count} parameters (threshold: {threshold})")]
    #[diagnostic(
        code(solix::warning::excessive_parameters),
        severity(Warning),
        help("Group related parameters into a parameter class or struct.")
    )]
    ExcessiveParameters {
        name: String,
        param_count: usize,
        threshold: usize,
        #[label("many parameters")]
        span: SourceSpan,
    },

    #[error("Recursive call in '{function_name}' is not in tail position")]
    #[diagnostic(
        code(solix::warning::non_tail_recursion),
        severity(Warning),
        help("Rewrite as a loop or tail-recursive accumulator to avoid stack growth.")
    )]
    NonTailRecursion {
        function_name: String,
        #[label("non-tail recursive call")]
        span: SourceSpan,
    },

    // ------------------------------------------------------------------------
    // W04xx: Object, Memory & Concurrency Lifecycle Hints
    // ------------------------------------------------------------------------
    #[error("Empty destructor on class '{class_name}' adds unnecessary teardown overhead")]
    #[diagnostic(
        code(solix::warning::non_trivial_destructor_overhead),
        severity(Warning),
        help("Remove the empty destructor; ARC frees objects automatically without dispatch.")
    )]
    NonTrivialDestructorOverhead {
        class_name: String,
        #[label("empty destructor")]
        span: SourceSpan,
    },

    #[error("Weak field '{field_name}' on acyclic class '{class_name}' may be redundant")]
    #[diagnostic(
        code(solix::warning::weak_field_unused_or_redundant),
        severity(Warning),
        help("Keep 'weak' only where breaking an ownership cycle or avoiding retention.")
    )]
    WeakFieldUnusedOrRedundant {
        class_name: String,
        field_name: String,
        #[label("weak field on acyclic class")]
        span: SourceSpan,
    },

    #[error("Local Thread '{name}' is started without a join() or detach() call in scope")]
    #[diagnostic(
        code(solix::warning::thread_handle_not_joined),
        severity(Warning),
        help("Call 'join()' or 'detach()' explicitly for deterministic thread shutdown.")
    )]
    ThreadHandleNotJoined {
        name: String,
        #[label("thread never joined or detached")]
        span: SourceSpan,
    },

    #[error("Mutable static reference field '{field_name}' stays alive until VM shutdown")]
    #[diagnostic(
        code(solix::warning::static_ref_lifetime),
        severity(Warning),
        help("Clear large static caches explicitly when no longer needed to release ARC memory.")
    )]
    StaticRefLifetime {
        field_name: String,
        #[label("long-lived mutable static reference")]
        span: SourceSpan,
    },

    #[error("Throwing an exception inside destructor '~{class_name}()' risks aborted teardown")]
    #[diagnostic(
        code(solix::warning::throwing_in_destructor),
        severity(Warning),
        help("Handle errors locally inside destructors instead of throwing.")
    )]
    ThrowingInDestructor {
        class_name: String,
        #[label("throw inside destructor")]
        span: SourceSpan,
    },

    #[error("Complex initializer on static field '{field_name}' executes during module '@init'")]
    #[diagnostic(
        code(solix::warning::heavy_module_init),
        severity(Warning),
        help("Consider lazy initialization if this work is not required before main().")
    )]
    HeavyModuleInit {
        field_name: String,
        #[label("heavy static initializer")]
        span: SourceSpan,
    },

    #[error("Static field '{field_name}' initializer depends on '{referenced_target}'")]
    #[diagnostic(
        code(solix::warning::cyclic_static_order_risk),
        severity(Warning),
        help("Cross-class static initializer reads are sensitive to '@init' execution ordering.")
    )]
    CyclicStaticOrderRisk {
        field_name: String,
        referenced_target: String,
        #[label("cross-class static initializer dependency")]
        span: SourceSpan,
    },

    // ------------------------------------------------------------------------
    // W05xx: Attribute Diagnostics & Implicit Narrowing
    // ------------------------------------------------------------------------
    #[error("Use of deprecated symbol '{symbol}'{detail}")]
    #[diagnostic(
        code(solix::warning::deprecated_usage),
        severity(Warning),
        help("Migrate away from '{symbol}' or suppress this warning with @Suppress([\"W0500\"]).")
    )]
    DeprecatedUsage {
        symbol: String,
        detail: String,
        #[label("deprecated symbol")]
        span: SourceSpan,
    },

    #[error("Unused return value of @MustUse function '{symbol}'{detail}")]
    #[diagnostic(
        code(solix::warning::unused_must_use_result),
        severity(Warning),
        help("Use the returned value from '{symbol}' or explicitly ignore it.")
    )]
    UnusedMustUseResult {
        symbol: String,
        detail: String,
        #[label("return value discarded")]
        span: SourceSpan,
    },

    #[error("Use of experimental symbol '{symbol}'{detail}")]
    #[diagnostic(
        code(solix::warning::experimental_usage),
        severity(Warning),
        help("This API may change; acknowledge with @Suppress([\"W0502\"]) if intentional.")
    )]
    ExperimentalUsage {
        symbol: String,
        detail: String,
        #[label("experimental symbol")]
        span: SourceSpan,
    },

    #[error("Implicit narrowing conversion from '{source_type}' to '{target_type}' may lose data")]
    #[diagnostic(
        code(solix::warning::implicit_narrowing_conversion),
        severity(Warning),
        help(
            "Add an explicit cast '({target_type})' if truncation or precision loss is intentional."
        )
    )]
    ImplicitNarrowingConversion {
        source_type: String,
        target_type: String,
        #[label("implicit narrowing conversion")]
        span: SourceSpan,
    },
}

impl CompilationWarning {
    /// Returns the standardized `W`-band warning code string.
    #[must_use]
    pub const fn error_code(&self) -> &'static str {
        match self {
            Self::UnusedVariable { .. } => "W0100",
            Self::UnusedParameter { .. } => "W0101",
            Self::UnusedImport { .. } => "W0102",
            Self::UnusedPrivateField { .. } => "W0103",
            Self::UnusedPrivateMethod { .. } => "W0104",
            Self::DeadCode { .. } => "W0105",
            Self::UnusedReturnValue { .. } => "W0106",
            Self::DuplicateImport { .. } => "W0107",
            Self::SelfAssignment { .. } => "W0201",
            Self::ConstantCondition { .. } => "W0202",
            Self::MissingOverride { .. } => "W0203",
            Self::NarrowingConversion { .. } => "W0204",
            Self::EmptyCatch { .. } => "W0205",
            Self::EmptyStatement { .. } => "W0206",
            Self::RedundantCast { .. } => "W0207",
            Self::IntegerDivisionToFloat { .. } => "W0208",
            Self::UnreachableCatch { .. } => "W0209",
            Self::StringConcatInLoop { .. } => "W0300",
            Self::AllocInLoop { .. } => "W0301",
            Self::VirtualCallInLoop { .. } => "W0302",
            Self::LargeInline { .. } => "W0303",
            Self::InlineIgnored { .. } => "W0304",
            Self::ClosureInLoop { .. } => "W0305",
            Self::HighRegisterPressure { .. } => "W0306",
            Self::PotentialArcCycle { .. } => "W0307",
            Self::LargeClassLayout { .. } => "W0309",
            Self::ExceptionAsControlFlow { .. } => "W0310",
            Self::ConstantPoolPressure { .. } => "W0311",
            Self::DeepInheritance { .. } => "W0312",
            Self::ExcessiveParameters { .. } => "W0313",
            Self::NonTailRecursion { .. } => "W0314",
            Self::NonTrivialDestructorOverhead { .. } => "W0400",
            Self::WeakFieldUnusedOrRedundant { .. } => "W0401",
            Self::ThreadHandleNotJoined { .. } => "W0403",
            Self::StaticRefLifetime { .. } => "W0404",
            Self::ThrowingInDestructor { .. } => "W0405",
            Self::HeavyModuleInit { .. } => "W0406",
            Self::CyclicStaticOrderRisk { .. } => "W0409",
            Self::DeprecatedUsage { .. } => "W0500",
            Self::UnusedMustUseResult { .. } => "W0501",
            Self::ExperimentalUsage { .. } => "W0502",
            Self::ImplicitNarrowingConversion { .. } => "W0503",
        }
    }

    /// Returns the human-readable warning alias.
    #[must_use]
    pub const fn alias(&self) -> &'static str {
        match self {
            Self::UnusedVariable { .. } => "unused_variable",
            Self::UnusedParameter { .. } => "unused_parameter",
            Self::UnusedImport { .. } => "unused_import",
            Self::UnusedPrivateField { .. } => "unused_private_field",
            Self::UnusedPrivateMethod { .. } => "unused_private_method",
            Self::DeadCode { .. } => "dead_code",
            Self::UnusedReturnValue { .. } => "unused_return_value",
            Self::DuplicateImport { .. } => "duplicate_import",
            Self::SelfAssignment { .. } => "self_assignment",
            Self::ConstantCondition { .. } => "constant_condition",
            Self::MissingOverride { .. } => "missing_override",
            Self::NarrowingConversion { .. } => "narrowing_conversion",
            Self::EmptyCatch { .. } => "empty_catch",
            Self::EmptyStatement { .. } => "empty_statement",
            Self::RedundantCast { .. } => "redundant_cast",
            Self::IntegerDivisionToFloat { .. } => "integer_division_to_float",
            Self::UnreachableCatch { .. } => "unreachable_catch",
            Self::StringConcatInLoop { .. } => "string_concat_in_loop",
            Self::AllocInLoop { .. } => "alloc_in_loop",
            Self::VirtualCallInLoop { .. } => "virtual_call_in_loop",
            Self::LargeInline { .. } => "large_inline",
            Self::InlineIgnored { .. } => "inline_ignored",
            Self::ClosureInLoop { .. } => "closure_in_loop",
            Self::HighRegisterPressure { .. } => "high_register_pressure",
            Self::PotentialArcCycle { .. } => "potential_arc_cycle",
            Self::LargeClassLayout { .. } => "large_class_layout",
            Self::ExceptionAsControlFlow { .. } => "exception_as_control_flow",
            Self::ConstantPoolPressure { .. } => "constant_pool_pressure",
            Self::DeepInheritance { .. } => "deep_inheritance",
            Self::ExcessiveParameters { .. } => "excessive_parameters",
            Self::NonTailRecursion { .. } => "non_tail_recursion",
            Self::NonTrivialDestructorOverhead { .. } => "non_trivial_destructor_overhead",
            Self::WeakFieldUnusedOrRedundant { .. } => "weak_field_unused_or_redundant",
            Self::ThreadHandleNotJoined { .. } => "thread_handle_not_joined",
            Self::StaticRefLifetime { .. } => "static_ref_lifetime",
            Self::ThrowingInDestructor { .. } => "throwing_in_destructor",
            Self::HeavyModuleInit { .. } => "heavy_module_init",
            Self::CyclicStaticOrderRisk { .. } => "cyclic_static_order_risk",
            Self::DeprecatedUsage { .. } => "deprecated_usage",
            Self::UnusedMustUseResult { .. } => "unused_must_use_result",
            Self::ExperimentalUsage { .. } => "experimental_usage",
            Self::ImplicitNarrowingConversion { .. } => "implicit_narrowing_conversion",
        }
    }

    /// Returns the source span anchored to this warning.
    #[must_use]
    pub const fn source_span(&self) -> SourceSpan {
        match self {
            Self::UnusedVariable { span, .. }
            | Self::UnusedParameter { span, .. }
            | Self::UnusedImport { span, .. }
            | Self::UnusedPrivateField { span, .. }
            | Self::UnusedPrivateMethod { span, .. }
            | Self::DeadCode { span }
            | Self::UnusedReturnValue { span, .. }
            | Self::DuplicateImport { span, .. }
            | Self::SelfAssignment { span, .. }
            | Self::ConstantCondition { span, .. }
            | Self::MissingOverride { span, .. }
            | Self::NarrowingConversion { span, .. }
            | Self::EmptyCatch { span }
            | Self::EmptyStatement { span }
            | Self::RedundantCast { span, .. }
            | Self::IntegerDivisionToFloat { span, .. }
            | Self::UnreachableCatch { span, .. }
            | Self::StringConcatInLoop { span }
            | Self::AllocInLoop { span }
            | Self::VirtualCallInLoop { span, .. }
            | Self::LargeInline { span, .. }
            | Self::InlineIgnored { span, .. }
            | Self::ClosureInLoop { span }
            | Self::HighRegisterPressure { span, .. }
            | Self::PotentialArcCycle { span, .. }
            | Self::LargeClassLayout { span, .. }
            | Self::ExceptionAsControlFlow { span }
            | Self::ConstantPoolPressure { span, .. }
            | Self::DeepInheritance { span, .. }
            | Self::ExcessiveParameters { span, .. }
            | Self::NonTailRecursion { span, .. }
            | Self::NonTrivialDestructorOverhead { span, .. }
            | Self::WeakFieldUnusedOrRedundant { span, .. }
            | Self::ThreadHandleNotJoined { span, .. }
            | Self::StaticRefLifetime { span, .. }
            | Self::ThrowingInDestructor { span, .. }
            | Self::HeavyModuleInit { span, .. }
            | Self::CyclicStaticOrderRisk { span, .. }
            | Self::DeprecatedUsage { span, .. }
            | Self::UnusedMustUseResult { span, .. }
            | Self::ExperimentalUsage { span, .. }
            | Self::ImplicitNarrowingConversion { span, .. } => *span,
        }
    }

    /// Returns the miette severity (`Severity::Warning`).
    #[must_use]
    pub const fn severity_level(&self) -> Severity {
        Severity::Warning
    }
}

/// Warning diagnostic bound to a specific originating `source_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedWarning {
    /// Originating source file index.
    pub source_id: u16,
    /// Structured warning payload.
    pub warning: CompilationWarning,
}

impl LocatedWarning {
    /// Constructs a new located warning.
    #[must_use]
    pub const fn new(source_id: u16, warning: CompilationWarning) -> Self {
        Self { source_id, warning }
    }
}
