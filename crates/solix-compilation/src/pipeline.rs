//! Sequential compilation pipeline executor managing phase lifecycles and flow control.

#![forbid(unsafe_code)]

use crate::CompilationContext::CompilationContext;
use crate::CompilationDiagnostic;
use crate::phases::phase::{CompilationPhase, PhaseDecision};
use crate::phases::standard::{
    AstInlinerPhase, BinderPhase, BytecodeOptimizerPhase, DependencyResolutionPhase, EmitterPhase,
    LexerPhase, ParserPhase,
};
use crate::telemetry::{CompilerTelemetry, PhaseMetric};

/// Sequential pipeline holding an ordered sequence of compilation phases.
#[derive(Debug)]
pub struct CompilationPipeline {
    phases: Vec<Box<dyn CompilationPhase>>,
}

impl Default for CompilationPipeline {
    fn default() -> Self {
        Self::standard()
    }
}

impl CompilationPipeline {
    /// Creates an empty compilation pipeline without any phases.
    #[must_use]
    pub fn empty() -> Self {
        Self { phases: Vec::new() }
    }

    /// Appends a new phase to the pipeline sequence.
    #[must_use]
    pub fn add_phase<PhaseType: CompilationPhase + 'static>(mut self, phase: PhaseType) -> Self {
        self.phases.push(Box::new(phase));
        self
    }

    /// Appends a boxed dynamic phase to the pipeline sequence.
    pub fn push_phase(&mut self, phase: Box<dyn CompilationPhase>) {
        self.phases.push(phase);
    }

    /// Returns the number of registered phases in the pipeline.
    #[must_use]
    pub fn len(&self) -> usize {
        self.phases.len()
    }

    /// Returns whether the pipeline has no registered phases.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.phases.is_empty()
    }

    /// Pre-configured full compilation pipeline:
    /// Dependency Resolution -> Lexical Analysis -> Syntax Parsing -> Semantic Binding -> Bytecode Emission.
    #[must_use]
    pub fn standard() -> Self {
        Self::empty()
            .add_phase(DependencyResolutionPhase::new())
            .add_phase(LexerPhase::new())
            .add_phase(ParserPhase::new())
            .add_phase(BinderPhase::new())
            .add_phase(AstInlinerPhase::new())
            .add_phase(EmitterPhase::new())
            .add_phase(BytecodeOptimizerPhase::new())
    }

    /// Pre-configured compilation pipeline tailored for a specific build profile.
    #[must_use]
    pub fn for_profile(profile: crate::CompilationContext::BuildProfile) -> Self {
        match profile {
            crate::CompilationContext::BuildProfile::Release => Self::standard(),
            crate::CompilationContext::BuildProfile::Debug
            | crate::CompilationContext::BuildProfile::Test => Self::empty()
                .add_phase(DependencyResolutionPhase::new())
                .add_phase(LexerPhase::new())
                .add_phase(ParserPhase::new())
                .add_phase(BinderPhase::new())
                .add_phase(EmitterPhase::new()),
        }
    }

    /// Pre-configured syntax and semantic verification pipeline (omits bytecode emission):
    /// Dependency Resolution -> Lexical Analysis -> Syntax Parsing -> Semantic Binding.
    #[must_use]
    pub fn check() -> Self {
        Self::empty()
            .add_phase(DependencyResolutionPhase::new())
            .add_phase(LexerPhase::new())
            .add_phase(ParserPhase::new())
            .add_phase(BinderPhase::new())
    }

    /// Pre-configured language server (LSP) pipeline:
    /// Lexical Analysis -> Syntax Parsing -> Semantic Binding (omits bytecode emission).
    #[must_use]
    pub fn lsp() -> Self {
        Self::empty()
            .add_phase(LexerPhase::new())
            .add_phase(ParserPhase::new())
            .add_phase(BinderPhase::new())
    }

    /// Pre-configured syntax-only pipeline:
    /// Lexical Analysis -> Syntax Parsing.
    #[must_use]
    pub fn syntax_only() -> Self {
        Self::empty()
            .add_phase(LexerPhase::new())
            .add_phase(ParserPhase::new())
    }

    /// Pre-configured lexer-only pipeline:
    /// Dependency Resolution -> Lexical Analysis.
    #[must_use]
    pub fn lex_only() -> Self {
        Self::empty()
            .add_phase(DependencyResolutionPhase::new())
            .add_phase(LexerPhase::new())
    }

    /// Executes all registered phases in sequence against the compilation context.
    ///
    /// At each phase:
    /// - If the phase succeeds (`Ok`), its `on_success` hook is invoked.
    ///   If `on_success` returns [`PhaseDecision::Halt`], execution stops early with `Ok(())`.
    /// - If the phase fails (`Err`), its `on_failure` hook is invoked.
    ///   If `on_failure` returns [`PhaseDecision::Halt`], execution halts immediately and
    ///   returns the accumulated diagnostics. If it returns [`PhaseDecision::Continue`],
    ///   diagnostics are accumulated and subsequent phases are attempted.
    ///
    /// # Errors
    /// Returns the accumulated list of [`CompilationDiagnostic`]s if any phase fails and halts,
    /// or if errors were accumulated during pipeline execution.
    pub fn execute(
        &mut self,
        context: &mut CompilationContext,
    ) -> Result<(), Vec<CompilationDiagnostic>> {
        let total_timer = std::time::Instant::now();
        let mut accumulated_diagnostics = Vec::new();
        let mut phase_metrics = Vec::with_capacity(self.phases.len());
        let log_level = context.options.log_level;

        if log_level.allows(solix_common::LogLevel::Info) {
            tracing::info!(
                package = %context.options.package_name,
                version = %context.options.package_version,
                profile = %context.options.profile,
                target_kind = %context.options.target_kind,
                jit_mode = ?context.options.jit_mode,
                source_count = context.sources.len(),
                "compilation started"
            );
        }

        for phase in &mut self.phases {
            let phase_name = phase.name().to_string();
            if log_level.allows(solix_common::LogLevel::Trace) {
                tracing::trace!(phase = %phase_name, "phase entered");
            }
            let phase_timer = std::time::Instant::now();
            let phase_result = phase.run(context);
            let phase_duration_us = phase_timer.elapsed().as_micros() as u64;
            if log_level.allows(solix_common::LogLevel::Info) {
                tracing::info!(
                    phase = %phase_name,
                    duration_us = phase_duration_us,
                    "phase completed"
                );
            }
            phase_metrics.push(PhaseMetric {
                name: phase_name,
                duration_us: phase_duration_us,
            });

            match phase_result {
                Ok(()) => {
                    let decision = phase.on_success(context);
                    if decision == PhaseDecision::Halt {
                        break;
                    }
                }
                Err(diagnostics) => {
                    let decision = phase.on_failure(context, &diagnostics);
                    accumulated_diagnostics.extend(diagnostics);

                    if decision == PhaseDecision::Halt {
                        break;
                    }
                }
            }
        }

        let total_time_us = total_timer.elapsed().as_micros() as u64;
        let source_bytes = context
            .sources
            .iter()
            .zip(&context.source_names)
            .filter(|(_, source_name)| source_name.as_str() != "<inliner_synthetic>")
            .map(|(code, _)| code.len())
            .sum();
        let total_tokens = context.tokens.iter().map(|stream| stream.len()).sum();
        let total_instructions = context.emission_artifacts.as_ref().map_or(0, |artifacts| {
            artifacts
                .program
                .functions
                .iter()
                .map(|func| func.instructions.len())
                .sum()
        });
        let binary_size_bytes = context
            .emission_artifacts
            .as_ref()
            .map_or(0, |artifacts| artifacts.program.to_bytes().len());

        let throughput_mb_s = if total_time_us > 0 {
            (source_bytes as f64 / 1_000_000.0) / (total_time_us as f64 / 1_000_000.0)
        } else {
            0.0
        };

        context.telemetry = Some(CompilerTelemetry {
            package_name: context.options.package_name.clone(),
            total_time_us,
            source_bytes,
            total_tokens,
            total_instructions,
            binary_size_bytes,
            throughput_mb_s,
            phases: phase_metrics,
        });

        // Emit post-emission layout/pressure warnings and debug telemetry when artifacts exist.
        let mut post_warnings = Vec::new();
        if let Some(artifacts) = &context.emission_artifacts {
            let program = &artifacts.program;
            let const_used = program.constant_pool.values.len();
            let const_limit = usize::from(u16::MAX);
            if const_used.saturating_mul(100) >= const_limit.saturating_mul(80) {
                let percent = const_used.saturating_mul(100) / const_limit;
                post_warnings.push((
                    0u16,
                    crate::diagnostics::CompilationWarning::ConstantPoolPressure {
                        used: const_used,
                        limit: const_limit,
                        percent,
                        span: miette::SourceSpan::new(0.into(), 1),
                    },
                ));
            }
            if log_level.allows(solix_common::LogLevel::Debug) {
                let show_prelude = log_level.allows(solix_common::LogLevel::Trace);
                for cls in &program.classes {
                    if !show_prelude && cls.symbol.starts_with("solix::core::") {
                        continue;
                    }
                    tracing::debug!(
                        class = %cls.symbol,
                        vtable_id = cls.vtable_id,
                        instance_size_bytes = cls.instance_size,
                        ref_field_count = cls.reference_field_offsets.len(),
                        weak_field_count = cls.weak_field_offsets.len(),
                        vtable_slots = cls.vtable.len(),
                        itable_count = cls.itable.len(),
                        has_destructor = cls.destructor_id.is_some(),
                        is_pod = cls.is_pod(),
                        "class layout"
                    );
                }
                tracing::debug!(
                    classes = program.classes.len(),
                    functions = program.functions.len(),
                    constants = const_used,
                    static_slots = program.static_space_size,
                    total_bytes = binary_size_bytes,
                    "binary size breakdown"
                );
            }
            for func in &program.functions {
                if func.num_registers >= 96 {
                    post_warnings.push((
                        func.source_id,
                        crate::diagnostics::CompilationWarning::HighRegisterPressure {
                            function_name: func.symbol.clone(),
                            register_count: func.num_registers,
                            threshold: 96,
                            span: miette::SourceSpan::new(0.into(), 1),
                        },
                    ));
                }
            }
        }
        for (src_id, warning) in post_warnings {
            context.push_warning(src_id, warning);
        }

        if log_level.allows(solix_common::LogLevel::Info) {
            let (classes_count, functions_count, constants_count, static_slots) = context
                .emission_artifacts
                .as_ref()
                .map_or((0, 0, 0, 0), |artifacts| {
                    (
                        artifacts.program.classes.len(),
                        artifacts.program.functions.len(),
                        artifacts.program.constant_pool.values.len(),
                        artifacts.program.static_space_size,
                    )
                });
            let status = if accumulated_diagnostics.is_empty()
                && !(context.options.deny_warnings && !context.warnings.is_empty())
            {
                "ok"
            } else {
                "failed"
            };
            tracing::info!(
                status = status,
                total_ms = total_time_us / 1000,
                files = context.sources.len(),
                classes = classes_count,
                functions = functions_count,
                errors = accumulated_diagnostics.len(),
                warnings = context.warnings.len(),
                binary_bytes = binary_size_bytes,
                constants = constants_count,
                static_slots = static_slots,
                "compilation summary"
            );
        }

        if accumulated_diagnostics.is_empty()
            && context.options.deny_warnings
            && !context.warnings.is_empty()
        {
            let denied: Vec<CompilationDiagnostic> = context
                .warnings
                .iter()
                .map(|loc_warn| {
                    CompilationDiagnostic::Custom {
                        code: loc_warn.warning.error_code().to_string(),
                        message: format!("Warning denied: {}", loc_warn.warning),
                        span: Some(loc_warn.warning.source_span()),
                    }
                    .with_source_id(loc_warn.source_id)
                })
                .collect();
            return Err(denied);
        }

        if accumulated_diagnostics.is_empty() {
            Ok(())
        } else {
            Err(accumulated_diagnostics)
        }
    }
}
