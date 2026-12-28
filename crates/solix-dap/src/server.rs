//! DAP JSON-RPC server loop over stdio or TCP socket.

#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use dap::events::{BreakpointEventBody, Event, ExitedEventBody, OutputEventBody, StoppedEventBody};
use dap::requests::{Command, LaunchRequestArguments, Request, SetBreakpointsArguments};
use dap::responses::{
    ContinueResponse, DisassembleResponse, EvaluateResponse, ModulesResponse, ResponseBody,
    ScopesResponse, SetBreakpointsResponse, SetExceptionBreakpointsResponse,
    SetFunctionBreakpointsResponse, SetVariableResponse, StackTraceResponse, ThreadsResponse,
    VariablesResponse,
};
use dap::server::Server;
use dap::types::{
    Breakpoint, BreakpointEventReason, Capabilities, DisassembledInstruction, Module,
    OutputEventCategory, Scope, Source, StackFrame, StoppedEventReason, Thread, Variable,
};

use solix_common::bytecode::BinaryProgram;
use solix_common::project::SlxarcArchive;
use solix_common::solver::{ClientModuleSolver, resolve_package_store_dir};
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_runtime::memory::BlockTag;
use solix_runtime::value::Value;
use solix_runtime::vm::debug::DebugSignal;
use solix_runtime::{JitMode, OutputSink, RuntimeContext, RuntimeOptions, VirtualMachine};

use crate::controller::DapController;
use crate::evaluator::evaluate_expression_in_frame;
use crate::state::{
    BreakpointEntry, FunctionBreakpointEntry, SteppingState, VariableReferenceManager,
    VariableScopeType,
};

/// Runs the Solix DAP server on stdio or over a TCP port.
///
/// # Errors
/// Returns an error if socket binding, standard stream access, or execution fails.
pub fn run_dap_server_blocking(
    port_number: Option<u16>,
    _project_directory: Option<PathBuf>,
) -> anyhow::Result<()> {
    let is_tcp_terminal_mode = port_number.is_some();
    if let Some(port) = port_number {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        tracing::info!("Solix DAP listening on 127.0.0.1:{}", port);
        for stream_result in listener.incoming() {
            let socket_stream = stream_result?;
            let shutdown_handle = socket_stream.try_clone()?;
            let reader = BufReader::new(socket_stream.try_clone()?);
            let writer = BufWriter::new(socket_stream);
            let mut dap_server = Server::new(BufReader::new(io::empty()), writer);
            let session_result =
                handle_client_session(reader, &mut dap_server, is_tcp_terminal_mode);
            let _ = shutdown_handle.shutdown(std::net::Shutdown::Both);
            if let Err(err) = session_result {
                tracing::warn!("DAP client session ended with error: {err}");
            }
        }
    } else {
        let reader = BufReader::new(io::stdin());
        let writer = BufWriter::new(io::stdout());
        let mut dap_server = Server::new(BufReader::new(io::empty()), writer);
        handle_client_session(reader, &mut dap_server, is_tcp_terminal_mode)?;
    }

    Ok(())
}

/// Stateful Debug Adapter Protocol session handler.
pub struct DapServer {
    /// Shared flag set by `pause` requests to interrupt VM execution.
    pub async_pause_requested: Arc<AtomicBool>,
    /// Execution controller managing breakpoints, stepping, and exception filters.
    pub controller: DapController,
    /// Manager for transient variable/scope/object reference IDs.
    pub reference_manager: VariableReferenceManager,
    /// Queue of stdout and logpoint messages pending emission as DAP output events.
    pub pending_console_outputs: Arc<Mutex<Vec<String>>>,
    /// Active virtual machine instance once `launch` succeeds.
    pub virtual_machine: Option<VirtualMachine>,
    /// Whether execution should pause on entry during `configurationDone`.
    pub stop_on_entry_flag: bool,
    /// Whether a target program has been successfully launched.
    pub execution_launched: bool,
    /// Enclosing project root directory for canonicalizing source paths.
    pub launch_project_root: Option<PathBuf>,
    /// Whether the server is running in TCP terminal mode.
    pub is_tcp_terminal_mode: bool,
    has_background_reader: bool,
    session_temp_dir: Option<tempfile::TempDir>,
}

impl DapServer {
    /// Constructs a new `DapServer` session handler.
    #[must_use]
    pub fn new(is_tcp_terminal_mode: bool) -> Self {
        let async_pause_requested = Arc::new(AtomicBool::new(false));
        let mut controller = DapController::new(async_pause_requested.clone());
        let pending_console_outputs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let log_output_queue = pending_console_outputs.clone();
        controller.logpoint_output_callback = Some(Arc::new(move |message: String| {
            if let Ok(mut output_guard) = log_output_queue.lock() {
                output_guard.push(format!("{message}\n"));
            }
        }));

        Self {
            async_pause_requested,
            controller,
            reference_manager: VariableReferenceManager::new(),
            pending_console_outputs,
            virtual_machine: None,
            stop_on_entry_flag: false,
            execution_launched: false,
            launch_project_root: None,
            is_tcp_terminal_mode,
            has_background_reader: false,
            session_temp_dir: None,
        }
    }

    /// Dispatches a single DAP request and writes responses/events to `server`.
    ///
    /// Returns `Ok(true)` to keep the session active, or `Ok(false)` when `disconnect`
    /// or `terminate` ends the session.
    ///
    /// # Errors
    /// Returns an error if writing responses/events or executing the VM fails.
    pub fn handle_request<ReaderType: io::Read, WriterType: io::Write>(
        &mut self,
        request: Request,
        server: &mut Server<ReaderType, WriterType>,
    ) -> anyhow::Result<bool> {
        let Self {
            async_pause_requested,
            controller,
            reference_manager,
            pending_console_outputs,
            virtual_machine,
            stop_on_entry_flag,
            execution_launched,
            launch_project_root,
            is_tcp_terminal_mode,
            has_background_reader,
            session_temp_dir,
        } = self;
        let is_tcp_terminal_mode = *is_tcp_terminal_mode;

        match request.command {
            Command::Initialize(_) => {
                let capabilities = Capabilities {
                    supports_configuration_done_request: Some(true),
                    supports_function_breakpoints: Some(true),
                    supports_conditional_breakpoints: Some(true),
                    supports_hit_conditional_breakpoints: Some(true),
                    supports_log_points: Some(true),
                    supports_evaluate_for_hovers: Some(true),
                    supports_set_variable: Some(true),
                    supports_modules_request: Some(true),
                    supports_disassemble_request: Some(true),
                    supports_terminate_request: Some(true),
                    ..Default::default()
                };

                server.respond(request.success(ResponseBody::Initialize(capabilities)))?;
                server.send_event(Event::Initialized)?;
            }

            Command::Launch(ref launch_arguments) => {
                let parsed_program_path = extract_launch_string(launch_arguments, "program");
                let parsed_cwd = extract_launch_string(launch_arguments, "cwd");
                if let Some(configured_cwd) = parsed_cwd {
                    *launch_project_root = Some(PathBuf::from(configured_cwd));
                }

                let stop_on_entry =
                    extract_launch_boolean(launch_arguments, "stopOnEntry").unwrap_or(false);
                *stop_on_entry_flag = stop_on_entry;
                let test_mode =
                    extract_launch_boolean(launch_arguments, "testMode").unwrap_or(false);
                let requested_profile =
                    extract_launch_string(launch_arguments, "profile").or_else(|| {
                        if test_mode {
                            Some("test".to_string())
                        } else {
                            None
                        }
                    });

                if let Some(target_program) = parsed_program_path {
                    let target_path = PathBuf::from(&target_program);
                    if launch_project_root.is_none() {
                        *launch_project_root = find_enclosing_project_root(&target_path);
                    }

                    let (runtime_options, extracted_temp_dir) =
                        match setup_runtime_for_target_with_profile(
                            &target_path,
                            pending_console_outputs.clone(),
                            is_tcp_terminal_mode,
                            requested_profile.as_deref(),
                            test_mode,
                        ) {
                            Ok(result) => result,
                            Err(setup_error) => {
                                server.respond(request.error(&setup_error.to_string()))?;
                                return Ok(true);
                            }
                        };
                    // Defer replacing *session_temp_dir until VM initialization succeeds so a failed
                    // second Launch never drops native libraries used by the previous VM.
                    let runtime_context = match RuntimeContext::new(runtime_options) {
                        Ok(context) => context,
                        Err(context_error) => {
                            server.respond(request.error(&context_error.to_string()))?;
                            return Ok(true);
                        }
                    };
                    let mut created_vm = match VirtualMachine::try_new(runtime_context) {
                        Ok(vm_instance) => vm_instance,
                        Err(init_error) => {
                            server.respond(request.error(&format!(
                                "Virtual machine initialization failed: {init_error}"
                            )))?;
                            return Ok(true);
                        }
                    };

                    // Centralize static initialization (BUG-04)
                    if let Err(init_error) = created_vm.initialize_statics() {
                        server.respond(
                            request.error(&format!("Static initialization failed: {init_error}")),
                        )?;
                        return Ok(true);
                    }

                    // Prepare entry point
                    let Some(entry_id) = created_vm.context.entry_point_function_id else {
                        let missing_symbol = created_vm
                            .context
                            .options
                            .entry_point
                            .clone()
                            .unwrap_or_else(|| "Main::main".to_string());
                        let err = solix_runtime::RuntimeError::EntryPointNotFound {
                            symbol: missing_symbol,
                        };
                        server.respond(request.error(&format!(
                            "Launch failed: [{}] {err}",
                            err.error_code().code_str()
                        )))?;
                        return Ok(true);
                    };
                    let entry_args: Vec<Value> = if created_vm
                        .context
                        .all_functions
                        .get(entry_id as usize)
                        .is_some_and(|func_info| func_info.param_count >= 1)
                    {
                        if let Ok(arr_addr) = created_vm.heap.allocate(8, BlockTag::ArrayRef) {
                            let _ = created_vm.heap.write_u32(arr_addr, 0);
                            let _ = created_vm.heap.write_u8(arr_addr + 4, 8);
                            let _ = created_vm.heap.write_u16(arr_addr + 5, 0);
                            let _ = created_vm.heap.write_u8(arr_addr + 7, 13);
                            vec![Value::Ref(arr_addr)]
                        } else {
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    };
                    if let Err(push_err) = created_vm.push_frame(entry_id, 0, &entry_args) {
                        server.respond(
                            request.error(&format!("Failed to push entry frame: {push_err}")),
                        )?;
                        return Ok(true);
                    }

                    // Re-resolve any breakpoints registered before launch
                    for line_breakpoint in &mut controller.line_breakpoints {
                        if line_breakpoint.function_id.is_none() {
                            if let Some((snapped_line, snapped_pc, candidate_function_id)) =
                                resolve_breakpoint_location(
                                    &line_breakpoint.source_path,
                                    line_breakpoint.requested_line,
                                    &created_vm,
                                )
                            {
                                line_breakpoint.verified_line = snapped_line;
                                line_breakpoint.instruction_pc = snapped_pc;
                                line_breakpoint.function_id = Some(candidate_function_id);

                                let _ = server.send_event(Event::Breakpoint(BreakpointEventBody {
                                    reason: BreakpointEventReason::Changed,
                                    breakpoint: Breakpoint {
                                        id: None,
                                        verified: true,
                                        message: None,
                                        source: Some(Source {
                                            name: Some(
                                                Path::new(&line_breakpoint.source_path)
                                                    .file_name()
                                                    .unwrap_or_default()
                                                    .to_string_lossy()
                                                    .to_string(),
                                            ),
                                            path: Some(line_breakpoint.source_path.clone()),
                                            source_reference: None,
                                            presentation_hint: None,
                                            origin: None,
                                            sources: None,
                                            adapter_data: None,
                                            checksums: None,
                                        }),
                                        line: Some(snapped_line as i64),
                                        column: Some(1),
                                        end_line: None,
                                        end_column: None,
                                        instruction_reference: None,
                                        offset: None,
                                    },
                                }));
                            }
                        }
                    }

                    // Drop the old VM (releasing native libraries) before dropping the old temp dir.
                    *virtual_machine = Some(created_vm);
                    *session_temp_dir = extracted_temp_dir;
                    *execution_launched = true;
                }

                server.respond(request.success(ResponseBody::Launch))?;
            }

            Command::ConfigurationDone => {
                server.respond(request.success(ResponseBody::ConfigurationDone))?;

                if *execution_launched {
                    if *stop_on_entry_flag {
                        server.send_event(Event::Stopped(StoppedEventBody {
                            reason: StoppedEventReason::Entry,
                            description: Some("Paused on program entry point".to_string()),
                            thread_id: Some(1),
                            preserve_focus_hint: Some(false),
                            text: None,
                            all_threads_stopped: Some(true),
                            hit_breakpoint_ids: None,
                        }))?;
                    } else if let Some(vm_ref) = virtual_machine.as_mut() {
                        run_until_stop(
                            vm_ref,
                            controller,
                            reference_manager,
                            pending_console_outputs,
                            server,
                        )?;
                    }
                }
            }

            Command::SetBreakpoints(ref breakpoints_arguments) => {
                let (source_path, registered_breakpoints) =
                    process_set_breakpoints(breakpoints_arguments, virtual_machine.as_ref());

                controller.line_breakpoints.retain(|existing_bp| {
                    !crate::state::source_paths_match(&existing_bp.source_path, &source_path)
                });
                controller
                    .line_breakpoints
                    .extend(registered_breakpoints.clone());

                let response_breakpoints: Vec<Breakpoint> = registered_breakpoints
                    .iter()
                    .map(|entry| Breakpoint {
                        id: None,
                        verified: entry.function_id.is_some(),
                        message: None,
                        source: Some(Source {
                            name: Some(
                                Path::new(&entry.source_path)
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                            ),
                            path: Some(entry.source_path.clone()),
                            source_reference: None,
                            presentation_hint: None,
                            origin: None,
                            sources: None,
                            adapter_data: None,
                            checksums: None,
                        }),
                        line: Some(entry.verified_line as i64),
                        column: Some(1),
                        end_line: None,
                        end_column: None,
                        instruction_reference: None,
                        offset: None,
                    })
                    .collect();

                server.respond(request.success(ResponseBody::SetBreakpoints(
                    SetBreakpointsResponse {
                        breakpoints: response_breakpoints,
                    },
                )))?;
            }

            Command::SetFunctionBreakpoints(ref func_breakpoints_args) => {
                let mut registered_func_breakpoints = Vec::new();
                for func_bp in &func_breakpoints_args.breakpoints {
                    registered_func_breakpoints.push(FunctionBreakpointEntry {
                        function_name: func_bp.name.clone(),
                        condition_expression: func_bp.condition.clone(),
                        hit_condition_expression: func_bp.hit_condition.clone(),
                        current_hit_count: 0,
                    });
                }
                controller.function_breakpoints = registered_func_breakpoints.clone();

                let verified_breakpoints: Vec<Breakpoint> = registered_func_breakpoints
                    .iter()
                    .map(|func_entry| Breakpoint {
                        id: None,
                        verified: true,
                        message: Some(format!("Function '{}'", func_entry.function_name)),
                        source: None,
                        line: None,
                        column: None,
                        end_line: None,
                        end_column: None,
                        instruction_reference: None,
                        offset: None,
                    })
                    .collect();

                server.respond(request.success(ResponseBody::SetFunctionBreakpoints(
                    SetFunctionBreakpointsResponse {
                        breakpoints: verified_breakpoints,
                    },
                )))?;
            }

            Command::SetExceptionBreakpoints(ref exception_breakpoints_args) => {
                controller.break_on_thrown_exceptions = exception_breakpoints_args
                    .filters
                    .contains(&"thrown".to_string());
                controller.break_on_uncaught_exceptions = exception_breakpoints_args
                    .filters
                    .contains(&"uncaught".to_string());
                server.respond(request.success(ResponseBody::SetExceptionBreakpoints(
                    SetExceptionBreakpointsResponse { breakpoints: None },
                )))?;
            }

            Command::Threads => {
                let threads_list = if let Some(vm_ref) = virtual_machine.as_ref() {
                    let ids = vm_ref.thread_manager.all_thread_ids();
                    if ids.is_empty() {
                        vec![Thread {
                            id: 1,
                            name: "Solix Main Thread".to_string(),
                        }]
                    } else {
                        ids.into_iter()
                            .map(|tid| {
                                let raw_name = vm_ref.thread_manager.get_thread(tid).map_or_else(
                                    || format!("Thread-{tid}"),
                                    |handle| handle.get_name(),
                                );
                                let name = if tid == 1 && raw_name == "main" {
                                    "Solix Main Thread".to_string()
                                } else {
                                    raw_name
                                };
                                Thread {
                                    id: tid as i64,
                                    name,
                                }
                            })
                            .collect()
                    }
                } else {
                    vec![Thread {
                        id: 1,
                        name: "Solix Main Thread".to_string(),
                    }]
                };
                server.respond(request.success(ResponseBody::Threads(ThreadsResponse {
                    threads: threads_list,
                })))?;
            }

            Command::StackTrace(_) => {
                let mut stack_frames = Vec::new();
                if let Some(vm_ref) = virtual_machine.as_ref() {
                    for (frame_index, active_frame) in vm_ref.call_frames.iter().enumerate().rev() {
                        let function_id = active_frame.function_id;
                        let function_symbol = vm_ref
                            .context
                            .all_functions
                            .get(function_id as usize)
                            .map(|func| func.symbol.clone())
                            .unwrap_or_else(|| format!("func_{function_id}"));

                        let (raw_file_path, line_number) = DapController::resolve_source_location(
                            vm_ref,
                            function_id,
                            active_frame.pc,
                        )
                        .unwrap_or((String::new(), 1));

                        let mut canonical_file_path = raw_file_path;
                        if !canonical_file_path.is_empty()
                            && !Path::new(&canonical_file_path).is_absolute()
                        {
                            if let Some(project_root) = &launch_project_root {
                                let candidate_path = project_root.join(&canonical_file_path);
                                if candidate_path.exists() {
                                    if let Ok(canonical) = candidate_path.canonicalize() {
                                        canonical_file_path =
                                            canonical.to_string_lossy().to_string();
                                    } else {
                                        canonical_file_path =
                                            candidate_path.to_string_lossy().to_string();
                                    }
                                }
                            }
                        }

                        let file_name = Path::new(&canonical_file_path)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();

                        stack_frames.push(StackFrame {
                            id: frame_index as i64,
                            name: function_symbol,
                            source: Some(Source {
                                name: Some(file_name),
                                path: Some(canonical_file_path),
                                source_reference: None,
                                presentation_hint: None,
                                origin: None,
                                sources: None,
                                adapter_data: None,
                                checksums: None,
                            }),
                            line: (line_number.max(1)) as i64,
                            column: 1,
                            end_line: None,
                            end_column: None,
                            can_restart: Some(false),
                            instruction_pointer_reference: Some(format!("0x{:X}", active_frame.pc)),
                            module_id: None,
                            presentation_hint: None,
                        });
                    }
                }

                let total_frames = stack_frames.len() as i64;
                server.respond(
                    request.success(ResponseBody::StackTrace(StackTraceResponse {
                        stack_frames,
                        total_frames: Some(total_frames),
                    })),
                )?;
            }

            Command::Scopes(ref scopes_arguments) => {
                let frame_index = usize::try_from(scopes_arguments.frame_id).unwrap_or(0);

                let locals_ref = reference_manager
                    .allocate_reference(VariableScopeType::FrameLocals(frame_index));
                let statics_ref =
                    reference_manager.allocate_reference(VariableScopeType::GlobalStatics);
                let registers_ref = reference_manager
                    .allocate_reference(VariableScopeType::VmRegisters(frame_index));

                let scopes_list = vec![
                    Scope {
                        name: "Locals & Parameters".to_string(),
                        presentation_hint: None,
                        variables_reference: locals_ref,
                        named_variables: None,
                        indexed_variables: None,
                        expensive: false,
                        source: None,
                        line: None,
                        column: None,
                        end_line: None,
                        end_column: None,
                    },
                    Scope {
                        name: "Static & Global Variables".to_string(),
                        presentation_hint: None,
                        variables_reference: statics_ref,
                        named_variables: None,
                        indexed_variables: None,
                        expensive: false,
                        source: None,
                        line: None,
                        column: None,
                        end_line: None,
                        end_column: None,
                    },
                    Scope {
                        name: "VM Registers & Telemetry".to_string(),
                        presentation_hint: None,
                        variables_reference: registers_ref,
                        named_variables: None,
                        indexed_variables: None,
                        expensive: false,
                        source: None,
                        line: None,
                        column: None,
                        end_line: None,
                        end_column: None,
                    },
                ];

                server.respond(request.success(ResponseBody::Scopes(ScopesResponse {
                    scopes: scopes_list,
                })))?;
            }

            Command::Variables(ref variables_arguments) => {
                let mut variables_list = Vec::new();
                if let Some(vm_ref) = virtual_machine.as_ref() {
                    let requested_scope = reference_manager
                        .resolve_reference(variables_arguments.variables_reference)
                        .cloned();
                    if let Some(scope_type) = requested_scope {
                        match scope_type {
                            VariableScopeType::FrameLocals(frame_idx) => {
                                let locals = vm_ref.inspect_frame_locals(frame_idx);
                                for (var_name, var_type, var_val) in locals {
                                    let child_reference = match var_val {
                                        Value::Ref(object_address) if object_address > 0 => {
                                            if let Ok(header) =
                                                vm_ref.heap.read_header(object_address)
                                            {
                                                match header.tag {
                                                    BlockTag::ArrayRef
                                                    | BlockTag::ArrayPrimitive => reference_manager
                                                        .allocate_reference(
                                                            VariableScopeType::ArrayElements(
                                                                object_address,
                                                            ),
                                                        ),
                                                    BlockTag::Object | BlockTag::ObjectPod => {
                                                        reference_manager.allocate_reference(
                                                            VariableScopeType::ObjectFields(
                                                                object_address,
                                                            ),
                                                        )
                                                    }
                                                    _ => 0,
                                                }
                                            } else {
                                                0
                                            }
                                        }
                                        _ => 0,
                                    };

                                    variables_list.push(Variable {
                                        name: var_name,
                                        value: format_runtime_value_with_vm(Some(vm_ref), &var_val),
                                        type_field: Some(var_type),
                                        presentation_hint: None,
                                        evaluate_name: None,
                                        variables_reference: child_reference,
                                        named_variables: None,
                                        indexed_variables: None,
                                        memory_reference: None,
                                    });
                                }
                            }
                            VariableScopeType::GlobalStatics => {
                                for (slot_index, slot_val) in vm_ref.static_slots.iter().enumerate()
                                {
                                    let child_reference = match slot_val {
                                        Value::Ref(object_address) if *object_address > 0 => {
                                            if let Ok(header) =
                                                vm_ref.heap.read_header(*object_address)
                                            {
                                                match header.tag {
                                                    BlockTag::ArrayRef
                                                    | BlockTag::ArrayPrimitive => reference_manager
                                                        .allocate_reference(
                                                            VariableScopeType::ArrayElements(
                                                                *object_address,
                                                            ),
                                                        ),
                                                    BlockTag::Object | BlockTag::ObjectPod => {
                                                        reference_manager.allocate_reference(
                                                            VariableScopeType::ObjectFields(
                                                                *object_address,
                                                            ),
                                                        )
                                                    }
                                                    _ => 0,
                                                }
                                            } else {
                                                0
                                            }
                                        }
                                        _ => 0,
                                    };

                                    variables_list.push(Variable {
                                        name: format!("static_{slot_index}"),
                                        value: format_runtime_value_with_vm(Some(vm_ref), slot_val),
                                        type_field: Some(slot_val.type_name().to_string()),
                                        presentation_hint: None,
                                        evaluate_name: None,
                                        variables_reference: child_reference,
                                        named_variables: None,
                                        indexed_variables: None,
                                        memory_reference: None,
                                    });
                                }
                            }
                            VariableScopeType::VmRegisters(frame_idx) => {
                                if let Some(frame) = vm_ref.call_frames.get(frame_idx) {
                                    for register_idx in 0..16 {
                                        let absolute_idx =
                                            frame.register_base as usize + register_idx;
                                        if let Some(register_val) =
                                            vm_ref.register_stack.get(absolute_idx)
                                        {
                                            variables_list.push(Variable {
                                                name: format!("r{register_idx}"),
                                                value: format_runtime_value_with_vm(
                                                    Some(vm_ref),
                                                    register_val,
                                                ),
                                                type_field: Some(
                                                    register_val.type_name().to_string(),
                                                ),
                                                presentation_hint: None,
                                                evaluate_name: None,
                                                variables_reference: 0,
                                                named_variables: None,
                                                indexed_variables: None,
                                                memory_reference: None,
                                            });
                                        }
                                    }
                                }
                            }
                            VariableScopeType::ObjectFields(object_addr) => {
                                if let Ok(fields) = vm_ref.inspect_object_fields(object_addr) {
                                    for (field_name, field_type, field_val) in fields {
                                        let child_reference = match field_val {
                                            Value::Ref(nested_addr) if nested_addr > 0 => {
                                                if let Ok(header) =
                                                    vm_ref.heap.read_header(nested_addr)
                                                {
                                                    match header.tag {
                                                        BlockTag::ArrayRef
                                                        | BlockTag::ArrayPrimitive => {
                                                            reference_manager.allocate_reference(
                                                                VariableScopeType::ArrayElements(
                                                                    nested_addr,
                                                                ),
                                                            )
                                                        }
                                                        BlockTag::Object | BlockTag::ObjectPod => {
                                                            reference_manager.allocate_reference(
                                                                VariableScopeType::ObjectFields(
                                                                    nested_addr,
                                                                ),
                                                            )
                                                        }
                                                        _ => 0,
                                                    }
                                                } else {
                                                    0
                                                }
                                            }
                                            _ => 0,
                                        };

                                        variables_list.push(Variable {
                                            name: field_name,
                                            value: format_runtime_value_with_vm(
                                                Some(vm_ref),
                                                &field_val,
                                            ),
                                            type_field: Some(field_type),
                                            presentation_hint: None,
                                            evaluate_name: None,
                                            variables_reference: child_reference,
                                            named_variables: None,
                                            indexed_variables: None,
                                            memory_reference: None,
                                        });
                                    }
                                }
                            }
                            VariableScopeType::ArrayElements(array_addr) => {
                                if let Ok(elements) = vm_ref.inspect_array_elements(array_addr) {
                                    for (element_name, element_type, element_val) in elements {
                                        let child_reference = match element_val {
                                            Value::Ref(nested_addr) if nested_addr > 0 => {
                                                if let Ok(header) =
                                                    vm_ref.heap.read_header(nested_addr)
                                                {
                                                    match header.tag {
                                                        BlockTag::ArrayRef
                                                        | BlockTag::ArrayPrimitive => {
                                                            reference_manager.allocate_reference(
                                                                VariableScopeType::ArrayElements(
                                                                    nested_addr,
                                                                ),
                                                            )
                                                        }
                                                        BlockTag::Object | BlockTag::ObjectPod => {
                                                            reference_manager.allocate_reference(
                                                                VariableScopeType::ObjectFields(
                                                                    nested_addr,
                                                                ),
                                                            )
                                                        }
                                                        _ => 0,
                                                    }
                                                } else {
                                                    0
                                                }
                                            }
                                            _ => 0,
                                        };

                                        variables_list.push(Variable {
                                            name: element_name,
                                            value: format_runtime_value_with_vm(
                                                Some(vm_ref),
                                                &element_val,
                                            ),
                                            type_field: Some(element_type),
                                            presentation_hint: None,
                                            evaluate_name: None,
                                            variables_reference: child_reference,
                                            named_variables: None,
                                            indexed_variables: None,
                                            memory_reference: None,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                server.respond(request.success(ResponseBody::Variables(VariablesResponse {
                    variables: variables_list,
                })))?;
            }

            Command::SetVariable(ref set_variable_arguments) => {
                let updated_value_string = set_variable_arguments.value.clone();
                let mut mutated_ok = false;
                let mut final_value = Value::Null;
                let mut error_msg: Option<String> = None;

                if let Some(vm_ref) = virtual_machine.as_mut() {
                    match parse_literal_to_value(&updated_value_string, vm_ref) {
                        Ok(parsed_value) => {
                            final_value = parsed_value;
                            let requested_scope = reference_manager
                                .resolve_reference(set_variable_arguments.variables_reference)
                                .cloned();
                            if let Some(scope_type) = requested_scope {
                                match scope_type {
                                    VariableScopeType::FrameLocals(frame_idx) => {
                                        let mut resolved_register = None;
                                        if let Some(frame) = vm_ref.call_frames.get(frame_idx)
                                            && let Some(compiled_func) = vm_ref
                                                .context
                                                .all_functions
                                                .get(frame.function_id as usize)
                                        {
                                            for local_var in &compiled_func.local_variables {
                                                if local_var.name == set_variable_arguments.name
                                                    && frame.pc >= local_var.start_pc
                                                    && frame.pc <= local_var.end_pc
                                                {
                                                    resolved_register = Some(local_var.register);
                                                    break;
                                                }
                                            }
                                            if resolved_register.is_none() {
                                                for local_var in &compiled_func.local_variables {
                                                    if local_var.name == set_variable_arguments.name
                                                    {
                                                        resolved_register =
                                                            Some(local_var.register);
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                        if resolved_register.is_none()
                                            && set_variable_arguments.name.starts_with('r')
                                        {
                                            resolved_register = set_variable_arguments.name[1..]
                                                .parse::<u16>()
                                                .ok();
                                        }
                                        if let Some(reg_num) = resolved_register {
                                            if vm_ref
                                                .mutate_register(frame_idx, reg_num, parsed_value)
                                                .is_ok()
                                            {
                                                mutated_ok = true;
                                            } else {
                                                error_msg = Some(format!(
                                                    "Failed to mutate local '{}'",
                                                    set_variable_arguments.name
                                                ));
                                            }
                                        } else {
                                            error_msg = Some(format!(
                                                "Variable '{}' not found in frame",
                                                set_variable_arguments.name
                                            ));
                                        }
                                    }
                                    VariableScopeType::VmRegisters(frame_idx) => {
                                        if let Some(reg_str) =
                                            set_variable_arguments.name.strip_prefix('r')
                                            && let Ok(reg_num) = reg_str.parse::<u16>()
                                            && vm_ref
                                                .mutate_register(frame_idx, reg_num, parsed_value)
                                                .is_ok()
                                        {
                                            mutated_ok = true;
                                        } else {
                                            error_msg = Some(format!(
                                                "Invalid register '{}'",
                                                set_variable_arguments.name
                                            ));
                                        }
                                    }
                                    VariableScopeType::ObjectFields(object_addr) => {
                                        let target_field = vm_ref
                                            .heap
                                            .read_u32(object_addr)
                                            .ok()
                                            .and_then(|vtable_id| {
                                                vm_ref
                                                    .context
                                                    .vtable_lookup
                                                    .get(vtable_id as usize)
                                                    .and_then(|class_opt| class_opt.as_ref())
                                            })
                                            .map(|compiled_class| {
                                                compiled_class
                                                    .field_names
                                                    .iter()
                                                    .find(|(_, name, _)| {
                                                        name == &set_variable_arguments.name
                                                    })
                                                    .map(|(offset, name, ftype)| {
                                                        let is_ref_field = compiled_class
                                                            .reference_field_offsets
                                                            .contains(offset);
                                                        (
                                                            *offset,
                                                            name.clone(),
                                                            ftype.clone(),
                                                            is_ref_field,
                                                        )
                                                    })
                                            });
                                        match target_field {
                                            Some(Some((
                                                field_offset,
                                                field_name,
                                                field_type,
                                                is_ref_field,
                                            ))) => {
                                                let field_addr =
                                                    object_addr + (field_offset as u32);
                                                let write_res =
                                                    match (field_type.as_str(), parsed_value) {
                                                        (
                                                            "bool" | "int8" | "uint8",
                                                            Value::Bool(flag),
                                                        ) => vm_ref
                                                            .heap
                                                            .write_u8(field_addr, u8::from(flag)),
                                                        (
                                                            "bool" | "int8" | "uint8",
                                                            Value::I32(val),
                                                        ) => vm_ref
                                                            .heap
                                                            .write_u8(field_addr, val as u8),
                                                        (
                                                            "bool" | "int8" | "uint8",
                                                            Value::I64(val),
                                                        ) => vm_ref
                                                            .heap
                                                            .write_u8(field_addr, val as u8),
                                                        ("char", Value::I32(val)) => vm_ref
                                                            .heap
                                                            .write_u32(field_addr, val as u32),
                                                        ("char", Value::I64(val)) => vm_ref
                                                            .heap
                                                            .write_u32(field_addr, val as u32),
                                                        ("int16" | "uint16", Value::I32(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u16(field_addr, val as u16)
                                                        }
                                                        ("int16" | "uint16", Value::I64(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u16(field_addr, val as u16)
                                                        }
                                                        ("int32" | "uint32", Value::I32(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u32(field_addr, val as u32)
                                                        }
                                                        ("int32" | "uint32", Value::I64(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u32(field_addr, val as u32)
                                                        }
                                                        ("float32" | "f32", Value::F64(val)) => {
                                                            vm_ref.heap.write_u32(
                                                                field_addr,
                                                                (val as f32).to_bits(),
                                                            )
                                                        }
                                                        ("float32" | "f32", Value::I32(val)) => {
                                                            vm_ref.heap.write_u32(
                                                                field_addr,
                                                                (val as f32).to_bits(),
                                                            )
                                                        }
                                                        ("float32" | "f32", Value::I64(val)) => {
                                                            vm_ref.heap.write_u32(
                                                                field_addr,
                                                                (val as f32).to_bits(),
                                                            )
                                                        }
                                                        ("float64" | "f64", Value::F64(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u64(field_addr, val.to_bits())
                                                        }
                                                        ("float64" | "f64", Value::I32(val)) => {
                                                            vm_ref.heap.write_u64(
                                                                field_addr,
                                                                f64::from(val).to_bits(),
                                                            )
                                                        }
                                                        ("float64" | "f64", Value::I64(val)) => {
                                                            vm_ref.heap.write_u64(
                                                                field_addr,
                                                                (val as f64).to_bits(),
                                                            )
                                                        }
                                                        ("int64" | "uint64", Value::I32(val)) => {
                                                            vm_ref.heap.write_u64(
                                                                field_addr,
                                                                i64::from(val) as u64,
                                                            )
                                                        }
                                                        ("int64" | "uint64", Value::I64(val)) => {
                                                            vm_ref
                                                                .heap
                                                                .write_u64(field_addr, val as u64)
                                                        }
                                                        (_, Value::Null) if is_ref_field => {
                                                            let old_raw = vm_ref
                                                                .heap
                                                                .read_u64(field_addr)
                                                                .unwrap_or(0);
                                                            let res = vm_ref.heap.write_u64(
                                                                field_addr,
                                                                Value::Null.to_raw_u64(),
                                                            );
                                                            if res.is_ok()
                                                                && let Value::Ref(old_addr) =
                                                                    Value::from_raw_u64(old_raw)
                                                                && old_addr > 0
                                                            {
                                                                let _ = vm_ref
                                                                    .release_reference(old_addr);
                                                            }
                                                            res
                                                        }
                                                        (_, Value::Ref(heap_addr))
                                                            if is_ref_field =>
                                                        {
                                                            let old_raw = vm_ref
                                                                .heap
                                                                .read_u64(field_addr)
                                                                .unwrap_or(0);
                                                            let new_word = if heap_addr == 0 {
                                                                Value::Null.to_raw_u64()
                                                            } else {
                                                                Value::Ref(heap_addr).to_raw_u64()
                                                            };
                                                            let inc_res = if heap_addr > 0 {
                                                                solix_runtime::memory::arc::inc_ref(
                                                                    &mut vm_ref.heap,
                                                                    heap_addr,
                                                                )
                                                            } else {
                                                                Ok(0)
                                                            };
                                                            if let Err(err) = inc_res {
                                                                Err(err)
                                                            } else {
                                                                let res = vm_ref
                                                                    .heap
                                                                    .write_u64(field_addr, new_word);
                                                                if res.is_ok() {
                                                                    if let Value::Ref(old_addr) =
                                                                        Value::from_raw_u64(old_raw)
                                                                        && old_addr > 0
                                                                    {
                                                                        let _ = vm_ref
                                                                            .release_reference(
                                                                                old_addr,
                                                                            );
                                                                    }
                                                                } else if heap_addr > 0 {
                                                                    let _ = vm_ref
                                                                        .release_reference(
                                                                            heap_addr,
                                                                        );
                                                                }
                                                                res
                                                            }
                                                        }
                                                            _ => Err(
                                                                solix_runtime::RuntimeError::InvalidOperand {
                                                                    operation: "setVariable",
                                                                    reason: format!(
                                                                        "incompatible value type for field '{field_name}' of type '{field_type}'"
                                                                    ),
                                                                },
                                                            ),
                                                        };
                                                if write_res.is_ok() {
                                                    mutated_ok = true;
                                                } else {
                                                    error_msg = Some(format!(
                                                        "Failed to write field '{field_name}'"
                                                    ));
                                                }
                                            }
                                            Some(None) => {
                                                error_msg = Some(format!(
                                                    "Field '{}' not found",
                                                    set_variable_arguments.name
                                                ));
                                            }
                                            None => {
                                                error_msg =
                                                    Some("Invalid object reference".to_string());
                                            }
                                        }
                                    }
                                    _ => {
                                        error_msg = Some(
                                            "setVariable is not supported for this scope"
                                                .to_string(),
                                        );
                                    }
                                }
                            } else {
                                error_msg = Some("Unknown variablesReference".to_string());
                            }
                        }
                        Err(parse_err) => {
                            error_msg = Some(parse_err);
                        }
                    }
                } else {
                    error_msg = Some("Virtual machine not running".to_string());
                }

                if let Some(err) = error_msg {
                    server.respond(request.error(&err))?;
                } else if mutated_ok {
                    server.respond(request.success(ResponseBody::SetVariable(
                        SetVariableResponse {
                            value: updated_value_string,
                            type_field: Some(final_value.type_name().to_string()),
                            variables_reference: None,
                            named_variables: None,
                            indexed_variables: None,
                        },
                    )))?;
                } else {
                    server.respond(request.error("Unable to set variable"))?;
                }
            }

            Command::Evaluate(ref evaluate_arguments) => {
                let frame_index = evaluate_arguments.frame_id.unwrap_or(0) as usize;
                let evaluation_result = if let Some(vm_ref) = virtual_machine.as_ref() {
                    evaluate_expression_in_frame(
                        &evaluate_arguments.expression,
                        vm_ref,
                        frame_index,
                    )
                } else {
                    Err("Virtual machine not running".to_string())
                };

                match evaluation_result {
                    Ok(evaluated_value) => {
                        let child_reference = match evaluated_value {
                            Value::Ref(object_address) if object_address > 0 => {
                                if let Some(vm_ref) = virtual_machine.as_ref() {
                                    if let Ok(header) = vm_ref.heap.read_header(object_address) {
                                        match header.tag {
                                            BlockTag::ArrayRef | BlockTag::ArrayPrimitive => {
                                                reference_manager.allocate_reference(
                                                    VariableScopeType::ArrayElements(
                                                        object_address,
                                                    ),
                                                )
                                            }
                                            BlockTag::Object | BlockTag::ObjectPod => {
                                                reference_manager.allocate_reference(
                                                    VariableScopeType::ObjectFields(object_address),
                                                )
                                            }
                                            _ => 0,
                                        }
                                    } else {
                                        0
                                    }
                                } else {
                                    0
                                }
                            }
                            _ => 0,
                        };

                        server.respond(request.success(ResponseBody::Evaluate(
                            EvaluateResponse {
                                result: format_runtime_value_with_vm(
                                    virtual_machine.as_ref(),
                                    &evaluated_value,
                                ),
                                type_field: Some(evaluated_value.type_name().to_string()),
                                presentation_hint: None,
                                variables_reference: child_reference,
                                named_variables: None,
                                indexed_variables: None,
                                memory_reference: None,
                            },
                        )))?;
                    }
                    Err(error_string) => {
                        server.respond(request.error(&error_string))?;
                    }
                }
            }

            Command::Continue(_) => {
                server.respond(request.success(ResponseBody::Continue(ContinueResponse {
                    all_threads_continued: Some(true),
                })))?;

                if let Some(vm_ref) = virtual_machine.as_mut() {
                    controller.stepping_state = SteppingState::None;
                    run_until_stop(
                        vm_ref,
                        controller,
                        reference_manager,
                        pending_console_outputs,
                        server,
                    )?;
                }
            }

            Command::Next(_) => {
                server.respond(request.success(ResponseBody::Next))?;

                if let Some(vm_ref) = virtual_machine.as_mut() {
                    let current_depth = vm_ref.call_frames.len();
                    let (current_file, current_line) = vm_ref
                        .call_frames
                        .last()
                        .and_then(|frame| {
                            DapController::resolve_source_location(
                                vm_ref,
                                frame.function_id,
                                frame.pc,
                            )
                        })
                        .unwrap_or((String::new(), 0));

                    controller.stepping_state = SteppingState::StepOver {
                        start_call_depth: current_depth,
                        start_file_path: current_file,
                        start_line_number: current_line,
                    };
                    run_until_stop(
                        vm_ref,
                        controller,
                        reference_manager,
                        pending_console_outputs,
                        server,
                    )?;
                }
            }

            Command::StepIn(_) => {
                server.respond(request.success(ResponseBody::StepIn))?;

                if let Some(vm_ref) = virtual_machine.as_mut() {
                    let (current_file, current_line) = vm_ref
                        .call_frames
                        .last()
                        .and_then(|frame| {
                            DapController::resolve_source_location(
                                vm_ref,
                                frame.function_id,
                                frame.pc,
                            )
                        })
                        .unwrap_or((String::new(), 0));

                    controller.stepping_state = SteppingState::StepIn {
                        start_file_path: current_file,
                        start_line_number: current_line,
                    };
                    run_until_stop(
                        vm_ref,
                        controller,
                        reference_manager,
                        pending_console_outputs,
                        server,
                    )?;
                }
            }

            Command::StepOut(_) => {
                server.respond(request.success(ResponseBody::StepOut))?;

                if let Some(vm_ref) = virtual_machine.as_mut() {
                    let current_depth = vm_ref.call_frames.len();
                    controller.stepping_state = SteppingState::StepOut {
                        target_call_depth: current_depth,
                    };
                    run_until_stop(
                        vm_ref,
                        controller,
                        reference_manager,
                        pending_console_outputs,
                        server,
                    )?;
                }
            }

            Command::Pause(_) => {
                // In `handle_client_session`, the background reader thread already set
                // `async_pause_requested` when `Command::Pause` arrived; clear it when already
                // stopped so the next Continue/Step does not immediately re-pause.
                if *has_background_reader {
                    async_pause_requested.store(false, Ordering::SeqCst);
                } else if virtual_machine.is_some() {
                    async_pause_requested.store(true, Ordering::SeqCst);
                }
                server.respond(request.success(ResponseBody::Pause))?;
            }

            Command::Modules(_) => {
                let mut modules_list = Vec::new();
                if let Some(vm_ref) = virtual_machine.as_ref() {
                    for (binary_idx, loaded_binary) in
                        vm_ref.context.loaded_binaries.iter().enumerate()
                    {
                        let module_name = loaded_binary
                            .source_files
                            .first()
                            .cloned()
                            .unwrap_or_else(|| format!("binary_{binary_idx}"));
                        let has_source_maps = vm_ref.context.all_functions.iter().enumerate().any(
                            |(func_idx, compiled_fn)| {
                                !compiled_fn.source_map.is_empty()
                                    && vm_ref
                                        .context
                                        .function_meta
                                        .get(func_idx)
                                        .is_some_and(|meta| meta.binary_id == binary_idx)
                            },
                        );
                        let has_debug_symbols = loaded_binary.is_debug_profile || has_source_maps;
                        modules_list.push(Module {
                            id: dap::types::ModuleId::String(format!("mod_{binary_idx}")),
                            name: module_name,
                            path: loaded_binary.source_files.first().cloned(),
                            is_optimized: Some(!loaded_binary.is_debug_profile),
                            is_user_code: Some(has_debug_symbols),
                            version: Some("2.0".to_string()),
                            symbol_status: Some(if has_debug_symbols {
                                "Debug Symbols Loaded".to_string()
                            } else {
                                "Release Optimized (Skipped)".to_string()
                            }),
                            symbol_file_path: None,
                            date_time_stamp: None,
                            address_range: None,
                        });
                    }
                }

                server.respond(request.success(ResponseBody::Modules(ModulesResponse {
                    modules: modules_list,
                    total_modules: None,
                })))?;
            }

            Command::Disassemble(_) => {
                let mut instructions = Vec::new();
                if let Some(vm_ref) = virtual_machine.as_ref() {
                    if let Some(active_frame) = vm_ref.call_frames.last() {
                        if let Some(compiled_func) = vm_ref
                            .context
                            .all_functions
                            .get(active_frame.function_id as usize)
                        {
                            for (pc_index, instruction) in
                                compiled_func.instructions.iter().enumerate()
                            {
                                instructions.push(DisassembledInstruction {
                                    address: format!("0x{:X}", pc_index),
                                    instruction_bytes: None,
                                    instruction: format!("{instruction:?}"),
                                    symbol: None,
                                    location: None,
                                    line: None,
                                    column: None,
                                    end_line: None,
                                    end_column: None,
                                });
                            }
                        }
                    }
                }

                server.respond(request.success(ResponseBody::Disassemble(
                    DisassembleResponse { instructions },
                )))?;
            }

            Command::Disconnect(_) => {
                server.respond(request.success(ResponseBody::Disconnect))?;
                return Ok(false);
            }

            Command::Terminate(_) => {
                server.respond(request.success(ResponseBody::Terminate))?;
                server.send_event(Event::Terminated(None))?;
                server.send_event(Event::Exited(ExitedEventBody { exit_code: 0 }))?;
                return Ok(false);
            }

            _ => {
                server.respond(request.error("Unsupported DAP command"))?;
            }
        }

        Ok(true)
    }
}

/// Deserializes a DAP request JSON payload while normalizing camelCase breakpoint
/// fields (`hitCondition`, `logMessage`) omitted by `dap 0.4.1-alpha1`.
///
/// # Errors
/// Returns an error if the JSON payload does not match the DAP request schema.
pub fn deserialize_dap_request(
    mut raw_request: serde_json::Value,
) -> Result<Request, serde_json::Error> {
    if let Some(breakpoints) = raw_request
        .get_mut("arguments")
        .and_then(|args| args.get_mut("breakpoints"))
        .and_then(|bps| bps.as_array_mut())
    {
        for bp_obj in breakpoints {
            if let Some(map) = bp_obj.as_object_mut() {
                if let Some(hit_cond) = map.remove("hitCondition") {
                    map.entry("hit_condition").or_insert(hit_cond);
                }
                if let Some(log_msg) = map.remove("logMessage") {
                    map.entry("log_message").or_insert(log_msg);
                }
            }
        }
    }
    serde_json::from_value(raw_request)
}

fn read_next_dap_request<ReaderType: io::BufRead>(
    reader: &mut ReaderType,
) -> anyhow::Result<Option<Request>> {
    const MAX_DAP_HEADER_LINE_BYTES: usize = 64 * 1024;
    const MAX_DAP_HEADERS: usize = 64;
    let mut header_bytes = Vec::new();
    let mut header_count: usize = 0;
    let mut content_length: Option<usize> = None;

    loop {
        header_bytes.clear();
        let bytes_read = io::Read::take(&mut *reader, (MAX_DAP_HEADER_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut header_bytes)?;
        if bytes_read == 0 {
            return Ok(None);
        }
        if bytes_read > MAX_DAP_HEADER_LINE_BYTES
            || (bytes_read == MAX_DAP_HEADER_LINE_BYTES && !header_bytes.ends_with(b"\n"))
        {
            anyhow::bail!(
                "DAP header line exceeds maximum length of {MAX_DAP_HEADER_LINE_BYTES} bytes"
            );
        }
        let header_line = std::str::from_utf8(&header_bytes)
            .map_err(|err| anyhow::anyhow!("Invalid UTF-8 in DAP header: {err}"))?;
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            continue;
        }
        header_count += 1;
        if header_count > MAX_DAP_HEADERS {
            anyhow::bail!("DAP request exceeded maximum header count of {MAX_DAP_HEADERS}");
        }
        if let Some((header_name, header_value)) = trimmed.split_once(':') {
            if header_name.trim().eq_ignore_ascii_case("Content-Length") {
                if content_length.is_some() {
                    anyhow::bail!("Duplicate Content-Length header in DAP request");
                }
                content_length = Some(header_value.trim().parse::<usize>()?);
            }
        }
    }

    let payload_len =
        content_length.ok_or_else(|| anyhow::anyhow!("Missing Content-Length header"))?;
    const MAX_DAP_CONTENT_LENGTH: usize = 64 * 1024 * 1024;
    if payload_len > MAX_DAP_CONTENT_LENGTH {
        anyhow::bail!(
            "DAP Content-Length {payload_len} exceeds maximum limit of {MAX_DAP_CONTENT_LENGTH} bytes"
        );
    }
    let mut payload_bytes = vec![0u8; payload_len];
    reader.read_exact(&mut payload_bytes)?;
    let raw_json: serde_json::Value = serde_json::from_slice(&payload_bytes)?;
    let parsed_request = deserialize_dap_request(raw_json)?;
    Ok(Some(parsed_request))
}

/// Handles a complete DAP client session using a background reader thread so `pause`,
/// `disconnect`, and `terminate` requests can interrupt a running VM immediately.
fn handle_client_session<
    InputReaderType: io::BufRead + Send + 'static,
    DummyReaderType: io::Read,
    WriterType: io::Write,
>(
    mut input_reader: InputReaderType,
    server: &mut Server<DummyReaderType, WriterType>,
    is_tcp_terminal_mode: bool,
) -> anyhow::Result<()> {
    let mut dap_server = DapServer::new(is_tcp_terminal_mode);
    dap_server.has_background_reader = true;
    let pause_flag = dap_server.async_pause_requested.clone();
    let (request_tx, request_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        loop {
            match read_next_dap_request(&mut input_reader) {
                Ok(Some(request)) => {
                    let is_stop_cmd = matches!(
                        request.command,
                        Command::Pause(_) | Command::Disconnect(_) | Command::Terminate(_)
                    );
                    let is_exit_cmd = matches!(
                        request.command,
                        Command::Disconnect(_) | Command::Terminate(_)
                    );
                    if is_stop_cmd {
                        pause_flag.store(true, Ordering::SeqCst);
                    }
                    if request_tx.send(Ok(Some(request))).is_err() || is_exit_cmd {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = request_tx.send(Ok(None));
                    break;
                }
                Err(err) => {
                    let _ = request_tx.send(Err(err));
                    break;
                }
            }
        }
    });
    while let Ok(item) = request_rx.recv() {
        let Some(request) = item? else {
            break;
        };
        if !dap_server.handle_request(request, server)? {
            break;
        }
    }
    Ok(())
}

/// Drains and flushes any pending console output messages to the DAP client.
fn flush_pending_outputs<ReaderType: io::Read, WriterType: io::Write>(
    pending_console_outputs: &Arc<Mutex<Vec<String>>>,
    server: &mut Server<ReaderType, WriterType>,
) -> anyhow::Result<()> {
    let output_messages: Vec<String> = {
        let mut guard = pending_console_outputs
            .lock()
            .map_err(|poison_err| anyhow::anyhow!("{poison_err}"))?;
        guard.drain(..).collect()
    };
    for message in output_messages {
        server.send_event(Event::Output(OutputEventBody {
            category: Some(OutputEventCategory::Stdout),
            output: message,
            ..Default::default()
        }))?;
    }
    Ok(())
}

/// Runs the VM step loop under controller supervision until a pause signal or program halt.
fn run_until_stop<ReaderType: io::Read, WriterType: io::Write>(
    virtual_machine: &mut VirtualMachine,
    controller: &mut DapController,
    reference_manager: &mut VariableReferenceManager,
    pending_console_outputs: &Arc<Mutex<Vec<String>>>,
    server: &mut Server<ReaderType, WriterType>,
) -> anyhow::Result<()> {
    reference_manager.reset_transient_references();

    let debug_signal = virtual_machine
        .run_debug(controller)
        .map_err(|runtime_error| anyhow::anyhow!("{runtime_error}"))?;

    flush_pending_outputs(pending_console_outputs, server)?;

    match debug_signal {
        DebugSignal::Pause => {
            let pause_reason = match controller.last_pause_reason.as_str() {
                "breakpoint" => StoppedEventReason::Breakpoint,
                "function breakpoint" => StoppedEventReason::Function,
                "step" => StoppedEventReason::Step,
                "pause" => StoppedEventReason::Pause,
                "exception" => StoppedEventReason::Exception,
                _ => StoppedEventReason::Step,
            };

            server.send_event(Event::Stopped(StoppedEventBody {
                reason: pause_reason,
                description: Some(format!(
                    "Execution paused ({})",
                    controller.last_pause_reason
                )),
                thread_id: Some(1),
                preserve_focus_hint: Some(false),
                text: None,
                all_threads_stopped: Some(true),
                hit_breakpoint_ids: None,
            }))?;
        }
        DebugSignal::Continue => {
            if virtual_machine.halted || virtual_machine.call_frames.is_empty() {
                let exit_code = virtual_machine.exit_code.unwrap_or(0);
                server.send_event(Event::Terminated(None))?;
                server.send_event(Event::Exited(ExitedEventBody {
                    exit_code: i64::from(exit_code),
                }))?;
            }
        }
        DebugSignal::Terminate => {
            server.send_event(Event::Terminated(None))?;
            server.send_event(Event::Exited(ExitedEventBody { exit_code: 0 }))?;
        }
    }

    Ok(())
}

/// Searches parent directories for an enclosing `manifest.yaml` (or `manifest.toml`) root.
fn find_enclosing_project_root(target_path: &Path) -> Option<PathBuf> {
    let mut current_directory = if target_path.is_dir() {
        target_path.to_path_buf()
    } else {
        target_path.parent()?.to_path_buf()
    };

    for _depth_index in 0..10 {
        if solix_common::project::find_manifest_path(&current_directory).is_some() {
            return Some(current_directory);
        }
        let parent = current_directory.parent()?;
        if parent == current_directory {
            break;
        }
        current_directory = parent.to_path_buf();
    }
    None
}

fn collect_slx_files_recursive(dir: &Path, result: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&entry_path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_slx_files_recursive(&entry_path, result);
        } else if entry_path.extension().and_then(|ext| ext.to_str()) == Some("slx") {
            result.push(entry_path);
        }
    }
}

/// Sets up binary programs and runtime options for the given launch target.
pub fn setup_runtime_for_target(
    target_path: &Path,
    pending_console_outputs: Arc<Mutex<Vec<String>>>,
    is_tcp_terminal_mode: bool,
) -> anyhow::Result<(RuntimeOptions, Option<tempfile::TempDir>)> {
    setup_runtime_for_target_with_profile(
        target_path,
        pending_console_outputs,
        is_tcp_terminal_mode,
        None,
        false,
    )
}

/// Sets up binary programs and runtime options with explicit profile and test-mode routing.
pub fn setup_runtime_for_target_with_profile(
    target_path: &Path,
    pending_console_outputs: Arc<Mutex<Vec<String>>>,
    is_tcp_terminal_mode: bool,
    requested_profile: Option<&str>,
    test_mode: bool,
) -> anyhow::Result<(RuntimeOptions, Option<tempfile::TempDir>)> {
    let store_directory = resolve_package_store_dir(None);
    let solver = Arc::new(ClientModuleSolver::with_store_dir(store_directory));

    let mut runtime_options = RuntimeOptions::new()
        .with_heap_size(32 * 1024 * 1024)
        .with_max_call_stack_depth(1024)
        .with_jit_mode(JitMode::Off)
        .with_solver(solver.clone());

    if !is_tcp_terminal_mode {
        let output_queue = pending_console_outputs.clone();
        let output_sink = OutputSink(Arc::new(move |message: &str, is_newline: bool| {
            if let Ok(mut output_guard) = output_queue.lock() {
                if is_newline {
                    output_guard.push(format!("{message}\n"));
                } else {
                    output_guard.push(message.to_string());
                }
            }
        }));
        runtime_options = runtime_options.with_output_sink(output_sink);
    }

    let extension = target_path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("");

    let mut session_temp_dir: Option<tempfile::TempDir> = None;
    if extension.eq_ignore_ascii_case("slx") {
        let source_content = fs::read_to_string(target_path)?;
        let file_stem = target_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("app");

        let mut collected_sources = vec![(target_path.display().to_string(), source_content)];
        let mut seen_canonical_paths = std::collections::HashSet::new();
        seen_canonical_paths
            .insert(fs::canonicalize(target_path).unwrap_or_else(|_| target_path.to_path_buf()));
        let project_root = find_enclosing_project_root(target_path);
        // If part of an enclosing project, recursively add sibling source files from src/
        if let Some(ref root_dir) = project_root {
            let src_directory = root_dir.join("src");
            if src_directory.is_dir() {
                let mut sibling_paths = Vec::new();
                collect_slx_files_recursive(&src_directory, &mut sibling_paths);
                sibling_paths.sort();
                for sibling_path in sibling_paths {
                    let canonical =
                        fs::canonicalize(&sibling_path).unwrap_or_else(|_| sibling_path.clone());
                    if seen_canonical_paths.insert(canonical)
                        && let Ok(sibling_content) = fs::read_to_string(&sibling_path)
                    {
                        collected_sources
                            .push((sibling_path.display().to_string(), sibling_content));
                    }
                }
            }
        }

        let manifest_package = project_root
            .as_ref()
            .and_then(|root_dir| solix_common::project::find_manifest_path(root_dir))
            .and_then(|manifest_path| {
                solix_common::project::ProjectManifest::from_file(&manifest_path).ok()
            })
            .filter(|manifest| !manifest.configuration.name.is_empty());

        let selected_profile_name =
            requested_profile.unwrap_or(if test_mode { "test" } else { "debug" });
        let resolved_profile_opt = manifest_package.as_ref().and_then(|manifest| {
            if manifest.profiles.contains_key(selected_profile_name) {
                manifest.resolve_profile(selected_profile_name).ok()
            } else if test_mode && manifest.profiles.contains_key("test") {
                manifest.resolve_profile("test").ok()
            } else if manifest.profiles.contains_key("release") {
                manifest.resolve_profile("release").ok()
            } else {
                None
            }
        });

        if let Some(ref root_dir) = project_root {
            let mut extra_dirs = Vec::new();
            if test_mode {
                extra_dirs.push(root_dir.join("tests"));
            }
            if let Some(ref prof) = resolved_profile_opt {
                for src_entry in &prof.sources {
                    let src_path = Path::new(src_entry);
                    let dir = if src_path.extension().is_some() || src_entry.contains('*') {
                        src_path
                            .parent()
                            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
                    } else {
                        src_path.to_path_buf()
                    };
                    extra_dirs.push(if dir.is_absolute() {
                        dir
                    } else {
                        root_dir.join(dir)
                    });
                }
            }
            for extra_dir in extra_dirs {
                if extra_dir.is_dir() {
                    let mut extra_paths = Vec::new();
                    collect_slx_files_recursive(&extra_dir, &mut extra_paths);
                    extra_paths.sort();
                    for extra_path in extra_paths {
                        let canonical =
                            fs::canonicalize(&extra_path).unwrap_or_else(|_| extra_path.clone());
                        if seen_canonical_paths.insert(canonical)
                            && let Ok(extra_content) = fs::read_to_string(&extra_path)
                        {
                            collected_sources
                                .push((extra_path.display().to_string(), extra_content));
                        }
                    }
                }
            }
        }

        let package_name = if let Some(ref manifest) = manifest_package {
            manifest.configuration.name.clone()
        } else {
            solix_common::infer_root_package_from_sources(
                collected_sources
                    .iter()
                    .map(|(_, content)| content.as_str()),
                file_stem,
            )
        };
        let package_version = manifest_package
            .as_ref()
            .filter(|manifest| !manifest.configuration.version.is_empty())
            .map_or("0.1.0", |manifest| manifest.configuration.version.as_str());

        let mut compilation_options = CompilationOptions::new()
            .with_profile(if test_mode {
                solix_compilation::BuildProfile::Test
            } else {
                solix_compilation::BuildProfile::Debug
            })
            .with_package_metadata(&package_name, package_version, "")
            .with_solver(solver);
        if let Some(ref manifest) = manifest_package {
            if let Some(resolved_profile) = resolved_profile_opt {
                compilation_options = compilation_options
                    .with_target_kind(resolved_profile.kind)
                    .with_entry_point(resolved_profile.entrypoint.clone());
                for resolved_dep in resolved_profile.resolved_dependencies() {
                    if let Ok(req) = resolved_dep.to_requirement() {
                        compilation_options = compilation_options.with_dependency_spec(req);
                    }
                }
            } else {
                for resolved_dep in manifest.resolved_dependencies() {
                    if let Ok(req) = resolved_dep.to_requirement() {
                        compilation_options = compilation_options.with_dependency_spec(req);
                    }
                }
            }
        }
        for (source_name, content) in collected_sources {
            compilation_options = compilation_options.with_source(source_name, content);
        }

        let mut pipeline = CompilationPipeline::standard();
        let mut compilation_context = CompilationContext::new(compilation_options);
        pipeline
            .execute(&mut compilation_context)
            .map_err(|diagnostics| {
                let error_details: Vec<String> =
                    diagnostics.iter().map(ToString::to_string).collect();
                anyhow::anyhow!(
                    "Compilation failed with {} diagnostics: {}",
                    diagnostics.len(),
                    error_details.join(", ")
                )
            })?;

        let artifacts = compilation_context
            .emission_artifacts
            .take()
            .ok_or_else(|| anyhow::anyhow!("Bytecode emission phase produced no artifacts"))?;
        runtime_options = runtime_options.with_binary(artifacts.program);
    } else if extension.eq_ignore_ascii_case("slxp") || extension.eq_ignore_ascii_case("slxarc") {
        let scoped_temp = tempfile::Builder::new().prefix("solix_dap_").tempdir()?;
        let loaded_archive = SlxarcArchive::extract_and_load(target_path, scoped_temp.path())?;
        session_temp_dir = Some(scoped_temp);
        for native_lib in loaded_archive.native_libraries {
            runtime_options = runtime_options.with_native_library(native_lib);
        }
        for binary_prog in loaded_archive.binaries {
            runtime_options = runtime_options.with_binary(binary_prog);
        }
        for secondary_prog in loaded_archive.secondary_binaries {
            runtime_options = runtime_options.with_binary(secondary_prog);
        }
    } else if extension.eq_ignore_ascii_case("slxb") {
        let binary_bytes = fs::read(target_path)?;
        let program = BinaryProgram::from_bytes(&binary_bytes)?;
        runtime_options = runtime_options.with_binary(program);
    } else {
        anyhow::bail!(
            "Unsupported DAP debug target '{}' (expected .slx, .slxb, .slxarc, or .slxp)",
            target_path.display()
        );
    }

    Ok((runtime_options, session_temp_dir))
}

/// Snaps a requested source coordinate to the nearest enclosing compiled function, instruction PC, and line.
fn resolve_breakpoint_location(
    source_path: &str,
    requested_line: u32,
    virtual_machine: &VirtualMachine,
) -> Option<(u32, u32, u32)> {
    let mut best_candidate: Option<(u32, u32, u32)> = None;

    for (function_index, compiled_function) in
        virtual_machine.context.all_functions.iter().enumerate()
    {
        if compiled_function.source_map.is_empty() {
            continue;
        }

        let function_metadata = match virtual_machine.context.function_meta.get(function_index) {
            Some(metadata) => metadata,
            None => continue,
        };
        let loaded_binary = match virtual_machine
            .context
            .loaded_binaries
            .get(function_metadata.binary_id)
        {
            Some(binary) => binary,
            None => continue,
        };
        let function_source_file = match loaded_binary
            .source_files
            .get(compiled_function.source_id as usize)
        {
            Some(file_name) => file_name,
            None => continue,
        };

        if !crate::state::source_paths_match(function_source_file, source_path) {
            continue;
        }

        let func_min_line = compiled_function
            .source_map
            .iter()
            .map(|entry| entry.line)
            .min()
            .unwrap_or(0);
        let func_max_line = compiled_function
            .source_map
            .iter()
            .map(|entry| entry.line)
            .max()
            .unwrap_or(0);

        if requested_line < func_min_line.saturating_sub(1)
            || requested_line > func_max_line.saturating_add(1)
        {
            continue;
        }

        for source_map_entry in &compiled_function.source_map {
            if source_map_entry.line >= requested_line {
                match best_candidate {
                    None => {
                        best_candidate = Some((
                            source_map_entry.line,
                            source_map_entry.instruction_pc,
                            function_index as u32,
                        ));
                    }
                    Some((best_line, _, _)) => {
                        if source_map_entry.line < best_line {
                            best_candidate = Some((
                                source_map_entry.line,
                                source_map_entry.instruction_pc,
                                function_index as u32,
                            ));
                        }
                    }
                }
            }
        }
    }

    best_candidate
}

/// Processes breakpoint registrations for a source document.
fn process_set_breakpoints(
    arguments: &SetBreakpointsArguments,
    virtual_machine: Option<&VirtualMachine>,
) -> (String, Vec<BreakpointEntry>) {
    let source_path = arguments
        .source
        .path
        .clone()
        .unwrap_or_else(|| arguments.source.name.clone().unwrap_or_default());

    let mut registered_breakpoints = Vec::new();
    if let Some(requested_breakpoints) = &arguments.breakpoints {
        for requested_breakpoint in requested_breakpoints {
            let requested_line = u32::try_from(requested_breakpoint.line).unwrap_or(0);
            let mut snapped_pc = 0;
            let mut snapped_line = requested_line;
            let mut matched_function_id = None;

            if let Some(virtual_machine_ref) = virtual_machine {
                if let Some((candidate_line, candidate_pc, candidate_function_id)) =
                    resolve_breakpoint_location(&source_path, requested_line, virtual_machine_ref)
                {
                    snapped_line = candidate_line;
                    snapped_pc = candidate_pc;
                    matched_function_id = Some(candidate_function_id);
                }
            }

            registered_breakpoints.push(BreakpointEntry {
                source_path: source_path.clone(),
                requested_line,
                verified_line: snapped_line,
                instruction_pc: snapped_pc,
                function_id: matched_function_id,
                condition_expression: requested_breakpoint.condition.clone(),
                hit_condition_expression: requested_breakpoint.hit_condition.clone(),
                log_message_template: requested_breakpoint.log_message.clone(),
                current_hit_count: 0,
            });
        }
    }

    (source_path, registered_breakpoints)
}

/// Formats a runtime value with virtual machine context for display in the DAP Variables and Watch panes.
fn format_runtime_value_with_vm(virtual_machine: Option<&VirtualMachine>, value: &Value) -> String {
    match value {
        Value::Null => "null".to_string(),
        Value::Bool(bool_val) => bool_val.to_string(),
        Value::I32(int_val) => int_val.to_string(),
        Value::I64(long_val) => long_val.to_string(),
        Value::F64(float_val) => float_val.to_string(),
        Value::Ref(heap_addr) => {
            if *heap_addr == 0 {
                return "null".to_string();
            }
            if let Some(vm_ref) = virtual_machine {
                if let Ok(header) = vm_ref.heap.read_header(*heap_addr) {
                    match header.tag {
                        BlockTag::String => {
                            if let Ok(string_content) = vm_ref.heap.read_string(*heap_addr) {
                                return format!("\"{string_content}\"");
                            }
                        }
                        BlockTag::ArrayRef | BlockTag::ArrayPrimitive => {
                            let array_len = vm_ref.heap.read_u32(*heap_addr).unwrap_or(0);
                            return format!("Array(len={array_len})@0x{heap_addr:08X}");
                        }
                        BlockTag::Object | BlockTag::ObjectPod => {
                            let vtable_id = vm_ref.heap.read_u32(*heap_addr).unwrap_or(0);
                            if let Some(compiled_class) = vm_ref
                                .context
                                .vtable_lookup
                                .get(vtable_id as usize)
                                .and_then(|class_opt| class_opt.as_ref())
                            {
                                return format!("{}@0x{heap_addr:08X}", compiled_class.symbol);
                            }
                        }
                        _ => {}
                    }
                }
            }
            format!("Object@0x{heap_addr:08X}")
        }
        Value::FnPtr(fn_idx) => format!("fn#{fn_idx}"),
    }
}

fn allocate_heap_string(vm: &mut VirtualMachine, text: &str) -> Result<u32, String> {
    let bytes = text.as_bytes();
    let addr = vm
        .heap
        .allocate(bytes.len(), BlockTag::String)
        .map_err(|err| err.message())?;
    vm.heap
        .write_bytes(addr, bytes)
        .map_err(|err| err.message())?;
    Ok(addr)
}

/// Parses a string literal into a typed runtime `Value`.
fn parse_literal_to_value(
    literal_text: &str,
    virtual_machine: &mut VirtualMachine,
) -> Result<Value, String> {
    let trimmed = literal_text.trim();
    if trimmed == "true" {
        Ok(Value::Bool(true))
    } else if trimmed == "false" {
        Ok(Value::Bool(false))
    } else if trimmed == "null" {
        Ok(Value::Null)
    } else if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        allocate_heap_string(virtual_machine, inner).map(Value::Ref)
    } else if trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.chars().count() == 3 {
        let ch = trimmed.chars().nth(1).unwrap_or('\0');
        Ok(Value::I32(ch as i32))
    } else if let Ok(int_val) = trimmed.parse::<i32>() {
        Ok(Value::I32(int_val))
    } else if let Ok(long_val) = trimmed.parse::<i64>() {
        Ok(Value::I64(long_val))
    } else if let Ok(float_val) = trimmed.parse::<f64>() {
        Ok(Value::F64(float_val))
    } else {
        Err(format!("Invalid literal value: '{trimmed}'"))
    }
}

/// Extracts a string parameter from LaunchRequestArguments additional data.
fn extract_launch_string(arguments: &LaunchRequestArguments, key_name: &str) -> Option<String> {
    arguments
        .additional_data
        .as_ref()
        .and_then(|json_val| json_val.get(key_name))
        .and_then(|field_val| field_val.as_str())
        .map(|str_slice| str_slice.to_string())
}

/// Extracts a boolean parameter from LaunchRequestArguments additional data.
fn extract_launch_boolean(arguments: &LaunchRequestArguments, key_name: &str) -> Option<bool> {
    arguments
        .additional_data
        .as_ref()
        .and_then(|json_val| json_val.get(key_name))
        .and_then(|field_val| field_val.as_bool())
}
