//! Protocol-level tests for `DapServer::handle_request` across all 21 DAP commands.

#![forbid(unsafe_code)]

use std::io::{self, BufReader, BufWriter, Cursor};
use std::sync::{Arc, Mutex};

use dap::requests::Request;
use dap::server::Server;
use serde_json::{Value, json};
use solix_common::project::SlxpPackage;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_dap::{DapServer, deserialize_dap_request};
use solix_runtime::vm::debug::{DebugSignal, VmDebugHook};

#[derive(Clone, Default)]
struct SharedOutputBuffer {
    bytes: Arc<Mutex<Vec<u8>>>,
}

impl io::Write for SharedOutputBuffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let mut guard = self
            .bytes
            .lock()
            .map_err(|_| io::Error::other("output lock poisoned"))?;
        guard.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct ProtocolHarness {
    dap_server: DapServer,
    next_seq: i64,
}

impl ProtocolHarness {
    fn new() -> Self {
        Self {
            dap_server: DapServer::new(false),
            next_seq: 1,
        }
    }

    fn send(&mut self, command_name: &str, arguments: Option<Value>) -> (bool, Vec<Value>) {
        let seq = self.next_seq;
        self.next_seq += 1;

        let mut request_payload = json!({
            "seq": seq,
            "type": "request",
            "command": command_name,
        });
        if let Some(args_value) = arguments {
            request_payload["arguments"] = args_value;
        }

        self.send_raw_value(request_payload)
    }

    fn send_raw_value(&mut self, raw_request: Value) -> (bool, Vec<Value>) {
        let request: Request =
            deserialize_dap_request(raw_request).expect("deserialize raw DAP request");
        let shared_output = SharedOutputBuffer::default();
        let mut server = Server::new(
            BufReader::new(Cursor::new(Vec::new())),
            BufWriter::new(shared_output.clone()),
        );
        let should_continue = self
            .dap_server
            .handle_request(request, &mut server)
            .expect("handle_request");
        drop(server);
        let raw_bytes = shared_output
            .bytes
            .lock()
            .expect("lock output buffer")
            .clone();
        (should_continue, parse_dap_wire_messages(&raw_bytes))
    }
}

fn parse_dap_wire_messages(raw_bytes: &[u8]) -> Vec<Value> {
    let raw_text = String::from_utf8(raw_bytes.to_vec()).expect("UTF-8 DAP wire output");
    let mut parsed_messages = Vec::new();
    let mut offset = 0;

    while offset < raw_text.len() {
        let remaining = &raw_text[offset..];
        let Some(header_end) = remaining.find("\r\n\r\n") else {
            break;
        };
        let header_block = &remaining[..header_end];
        let content_length = header_block
            .lines()
            .find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })
            .expect("Content-Length header");

        let body_start = offset + header_end + 4;
        let body_end = body_start + content_length;
        let body_slice = &raw_text[body_start..body_end];
        let parsed_json: Value = serde_json::from_str(body_slice).expect("parse DAP JSON body");
        parsed_messages.push(parsed_json);
        offset = body_end;
    }

    parsed_messages
}

fn find_response(messages: &[Value]) -> &Value {
    messages
        .iter()
        .find(|msg| msg["type"] == "response")
        .expect("expected DAP response")
}

fn find_event<'msg>(messages: &'msg [Value], event_name: &str) -> Option<&'msg Value> {
    messages
        .iter()
        .find(|msg| msg["type"] == "event" && msg["event"] == event_name)
}

#[test]
fn test_dap_protocol_initialize_prelaunch_and_unsupported_commands() {
    let mut harness = ProtocolHarness::new();

    let (keep_alive, init_messages) = harness.send(
        "initialize",
        Some(json!({
            "adapterID": "solix",
            "linesStartAt1": true,
            "columnsStartAt1": true
        })),
    );
    assert!(keep_alive);
    let init_resp = find_response(&init_messages);
    assert_eq!(init_resp["success"], true);
    let capabilities = &init_resp["body"];
    assert_eq!(capabilities["supportsConfigurationDoneRequest"], true);
    assert_eq!(capabilities["supportsFunctionBreakpoints"], true);
    assert_eq!(capabilities["supportsConditionalBreakpoints"], true);
    assert_eq!(capabilities["supportsHitConditionalBreakpoints"], true);
    assert_eq!(capabilities["supportsLogPoints"], true);
    assert_eq!(capabilities["supportsEvaluateForHovers"], true);
    assert_eq!(capabilities["supportsSetVariable"], true);
    assert_eq!(capabilities["supportsModulesRequest"], true);
    assert_eq!(capabilities["supportsDisassembleRequest"], true);
    assert_eq!(capabilities["supportsTerminateRequest"], true);
    assert!(find_event(&init_messages, "initialized").is_some());

    // Pre-launch queries should return empty/error gracefully without panicking
    let (_, stack_msgs) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    assert_eq!(
        find_response(&stack_msgs)["body"]["stackFrames"]
            .as_array()
            .expect("stackFrames array")
            .len(),
        0
    );

    let (_, modules_msgs) = harness.send("modules", Some(json!({})));
    assert_eq!(
        find_response(&modules_msgs)["body"]["modules"]
            .as_array()
            .expect("modules array")
            .len(),
        0
    );

    let (_, disasm_msgs) = harness.send(
        "disassemble",
        Some(json!({ "memoryReference": "0x0", "instructionCount": 10 })),
    );
    assert_eq!(
        find_response(&disasm_msgs)["body"]["instructions"]
            .as_array()
            .expect("instructions array")
            .len(),
        0
    );

    let (_, eval_msgs) = harness.send("evaluate", Some(json!({ "expression": "1 + 2" })));
    assert_eq!(find_response(&eval_msgs)["success"], false);

    // Unsupported command
    let (keep_alive_after_unknown, unknown_msgs) = harness.send_raw_value(json!({
        "seq": 99,
        "type": "request",
        "command": "restart",
        "arguments": {}
    }));
    assert!(keep_alive_after_unknown);
    assert_eq!(find_response(&unknown_msgs)["success"], false);
}

#[test]
fn test_dap_protocol_launch_errors_stop_on_entry_test_mode_and_slxp() {
    let temp_dir = tempfile::tempdir().expect("temp dir");

    // 1. Missing file and unsupported extension
    let mut error_harness = ProtocolHarness::new();
    let (_, missing_msgs) = error_harness.send(
        "launch",
        Some(json!({ "program": temp_dir.path().join("missing.slx").to_string_lossy() })),
    );
    assert_eq!(find_response(&missing_msgs)["success"], false);

    let txt_path = temp_dir.path().join("notes.txt");
    std::fs::write(&txt_path, "hello").expect("write txt");
    let (_, bad_ext_msgs) = error_harness.send(
        "launch",
        Some(json!({ "program": txt_path.to_string_lossy() })),
    );
    assert_eq!(find_response(&bad_ext_msgs)["success"], false);

    let no_entry_path = temp_dir.path().join("no_entry.slx");
    std::fs::write(&no_entry_path, "int32 helper() { return 1; }\n").expect("write no_entry");
    let (_, no_entry_msgs) = error_harness.send(
        "launch",
        Some(json!({ "program": no_entry_path.to_string_lossy() })),
    );
    let no_entry_resp = find_response(&no_entry_msgs);
    assert_eq!(no_entry_resp["success"], false);
    assert!(
        no_entry_resp["message"]
            .as_str()
            .unwrap_or("")
            .contains("R0008")
    );

    // 2. stopOnEntry + testMode + threads + modules + disassemble + disconnect
    let main_path = temp_dir.path().join("entry_test.slx");
    let main_source = concat!(
        "void main() {\n",
        "    int32 alpha = 10;\n",
        "    int32 beta = alpha + 20;\n",
        "}\n"
    );
    std::fs::write(&main_path, main_source).expect("write main");

    let mut entry_harness = ProtocolHarness::new();
    entry_harness.send("initialize", Some(json!({ "adapterID": "solix" })));
    let (_, launch_msgs) = entry_harness.send(
        "launch",
        Some(json!({
            "program": main_path.to_string_lossy(),
            "cwd": temp_dir.path().to_string_lossy(),
            "stopOnEntry": true,
            "testMode": true
        })),
    );
    assert_eq!(find_response(&launch_msgs)["success"], true);

    let (_, config_msgs) = entry_harness.send("configurationDone", None);
    let stopped_entry = find_event(&config_msgs, "stopped").expect("stopped on entry");
    assert_eq!(stopped_entry["body"]["reason"], "entry");

    let (_, threads_msgs) = entry_harness.send("threads", None);
    let threads = find_response(&threads_msgs)["body"]["threads"]
        .as_array()
        .expect("threads array");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0]["id"], 1);
    assert_eq!(threads[0]["name"], "Solix Main Thread");

    let (_, modules_msgs) = entry_harness.send("modules", Some(json!({})));
    let modules = find_response(&modules_msgs)["body"]["modules"]
        .as_array()
        .expect("modules array");
    assert!(!modules.is_empty());
    assert_eq!(modules[0]["symbolStatus"], "Debug Symbols Loaded");

    let (_, disasm_msgs) = entry_harness.send(
        "disassemble",
        Some(json!({ "memoryReference": "0x0", "instructionCount": 50 })),
    );
    let instructions = find_response(&disasm_msgs)["body"]["instructions"]
        .as_array()
        .expect("instructions array");
    assert!(!instructions.is_empty());
    assert!(
        instructions[0]["address"]
            .as_str()
            .unwrap_or("")
            .starts_with("0x")
    );

    let (keep_alive, disconnect_msgs) = entry_harness.send("disconnect", Some(json!({})));
    assert!(!keep_alive);
    assert_eq!(find_response(&disconnect_msgs)["success"], true);

    // 3. .slxp package launch + pre-launch breakpoint re-resolution + terminate
    let staging_dir = temp_dir.path().join("stage");
    std::fs::create_dir_all(&staging_dir).expect("create staging dir");
    let pkg_source = concat!(
        "class Main {\n",
        "    public static int32 main() {\n",
        "        int32 total = 10;\n",
        "        total = total + 32;\n",
        "        return total;\n",
        "    }\n",
        "}\n"
    );
    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Debug)
        .with_package_metadata("dap_pkg_test", "0.1.0", "Main::main")
        .with_source("main.slx".to_string(), pkg_source.to_string());
    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("compile package");
    let program = compilation_context
        .emission_artifacts
        .take()
        .expect("emission artifacts")
        .program;
    std::fs::write(staging_dir.join("binaries.slxb"), program.to_bytes()).expect("write slxb");
    std::fs::write(
        staging_dir.join("manifest.yaml"),
        "configuration:\n  name: dap_pkg_test\n  version: 0.1.0\nprofiles:\n  debug:\n    entrypoint: Main::main\n  release:\n    entrypoint: Main::main\n",
    )
    .expect("write manifest");
    let slxp_path = temp_dir.path().join("dap_pkg_test.slxp");
    SlxpPackage::pack_directory(&staging_dir, &slxp_path).expect("pack slxp");

    let mut slxp_harness = ProtocolHarness::new();
    slxp_harness.send("initialize", Some(json!({ "adapterID": "solix" })));

    // Register breakpoint before launch -> unverified initially
    let (_, pre_bp_msgs) = slxp_harness.send(
        "setBreakpoints",
        Some(json!({
            "source": { "path": "main.slx", "name": "main.slx" },
            "breakpoints": [{ "line": 4 }]
        })),
    );
    assert_eq!(
        find_response(&pre_bp_msgs)["body"]["breakpoints"][0]["verified"],
        false
    );

    // Launch .slxp -> re-resolves breakpoint and emits breakpoint changed event
    let (_, slxp_launch_msgs) = slxp_harness.send(
        "launch",
        Some(json!({ "program": slxp_path.to_string_lossy(), "stopOnEntry": false })),
    );
    assert_eq!(find_response(&slxp_launch_msgs)["success"], true);
    let bp_changed = find_event(&slxp_launch_msgs, "breakpoint").expect("breakpoint changed event");
    assert_eq!(bp_changed["body"]["reason"], "changed");
    assert_eq!(bp_changed["body"]["breakpoint"]["verified"], true);

    let (_, slxp_cfg_msgs) = slxp_harness.send("configurationDone", None);
    assert_eq!(
        find_event(&slxp_cfg_msgs, "stopped").expect("stopped at slxp bp")["body"]["reason"],
        "breakpoint"
    );

    let (keep_alive_term, term_msgs) = slxp_harness.send("terminate", Some(json!({})));
    assert!(!keep_alive_term);
    assert_eq!(find_response(&term_msgs)["success"], true);
    assert!(find_event(&term_msgs, "terminated").is_some());
    assert_eq!(
        find_event(&term_msgs, "exited").expect("exited")["body"]["exitCode"],
        0
    );
}

#[test]
fn test_dap_protocol_function_breakpoints_and_stepping() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let source_path = temp_dir.path().join("stepping.slx");
    let source_code = concat!(
        "int32 compute_sum(int32 left_val, int32 right_val) {\n",
        "    int32 sum = left_val + right_val;\n",
        "    int32 doubled = sum * 2;\n",
        "    return doubled;\n",
        "}\n",
        "void main() {\n",
        "    int32 first = compute_sum(3, 4);\n",
        "    int32 second = compute_sum(5, 6);\n",
        "    int32 done = first + second;\n",
        "}\n"
    );
    std::fs::write(&source_path, source_code).expect("write source");

    let mut harness = ProtocolHarness::new();
    harness.send("initialize", Some(json!({ "adapterID": "solix" })));
    let (_, launch_msgs) = harness.send(
        "launch",
        Some(json!({
            "program": source_path.to_string_lossy(),
            "cwd": temp_dir.path().to_string_lossy(),
            "stopOnEntry": false
        })),
    );
    assert_eq!(
        find_response(&launch_msgs)["success"],
        true,
        "launch failed: {launch_msgs:?}"
    );

    let (_, func_bp_msgs) = harness.send(
        "setFunctionBreakpoints",
        Some(json!({
            "breakpoints": [{ "name": "compute_sum" }]
        })),
    );
    assert_eq!(
        find_response(&func_bp_msgs)["body"]["breakpoints"][0]["verified"],
        true
    );

    let (_, cfg_msgs) = harness.send("configurationDone", None);
    let stopped_fn = find_event(&cfg_msgs, "stopped").expect("stopped on function bp");
    assert_eq!(stopped_fn["body"]["reason"], "function");

    let (_, stack_msgs) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    let frames = find_response(&stack_msgs)["body"]["stackFrames"]
        .as_array()
        .expect("frames");
    assert_eq!(frames.len(), 2);
    assert!(
        frames[0]["name"]
            .as_str()
            .unwrap_or("")
            .ends_with("compute_sum")
    );

    // StepOut back to main
    let (_, step_out_msgs) = harness.send("stepOut", Some(json!({ "threadId": 1 })));
    assert_eq!(
        find_event(&step_out_msgs, "stopped").expect("stopped on stepOut")["body"]["reason"],
        "step"
    );
    let (_, after_out_stack) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    let after_out_frames = find_response(&after_out_stack)["body"]["stackFrames"]
        .as_array()
        .expect("frames");
    assert_eq!(after_out_frames.len(), 1);
    assert!(
        after_out_frames[0]["name"]
            .as_str()
            .unwrap_or("")
            .ends_with("main")
    );

    // Clear function breakpoints, set line breakpoint on line 8, continue, then stepIn
    harness.send("setFunctionBreakpoints", Some(json!({ "breakpoints": [] })));
    harness.send(
        "setBreakpoints",
        Some(json!({
            "source": { "path": source_path.to_string_lossy(), "name": "stepping.slx" },
            "breakpoints": [{ "line": 8 }]
        })),
    );
    let (_, cont_msgs) = harness.send("continue", Some(json!({ "threadId": 1 })));
    assert_eq!(
        find_event(&cont_msgs, "stopped").expect("stopped at line 8")["body"]["reason"],
        "breakpoint"
    );

    let (_, step_in_msgs) = harness.send("stepIn", Some(json!({ "threadId": 1 })));
    assert_eq!(
        find_event(&step_in_msgs, "stopped").expect("stopped on stepIn")["body"]["reason"],
        "step"
    );
    let (_, step_in_stack) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    let step_in_frames = find_response(&step_in_stack)["body"]["stackFrames"]
        .as_array()
        .expect("frames");
    assert_eq!(step_in_frames.len(), 2);
    assert!(
        step_in_frames[0]["name"]
            .as_str()
            .unwrap_or("")
            .ends_with("compute_sum")
    );

    // Next inside compute_sum
    let line_before_next = step_in_frames[0]["line"].as_i64().expect("line");
    let (_, next_msgs) = harness.send("next", Some(json!({ "threadId": 1 })));
    assert_eq!(
        find_event(&next_msgs, "stopped").expect("stopped on next")["body"]["reason"],
        "step"
    );
    let (_, next_stack) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    let line_after_next = find_response(&next_stack)["body"]["stackFrames"][0]["line"]
        .as_i64()
        .expect("line");
    assert!(line_after_next > line_before_next);

    // Continue to exit
    let (_, finish_msgs) = harness.send("continue", Some(json!({ "threadId": 1 })));
    assert!(find_event(&finish_msgs, "terminated").is_some());
    assert_eq!(
        find_event(&finish_msgs, "exited").expect("exited")["body"]["exitCode"],
        0
    );
}

#[test]
fn test_dap_protocol_conditional_hit_logpoints_and_pause() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let source_path = temp_dir.path().join("loop_bp.slx");
    let source_code = concat!(
        "void main() {\n",
        "    int32 acc = 0;\n",
        "    for (int32 index = 0; index < 5; index = index + 1) {\n",
        "        acc = acc + index;\n",
        "        int32 snap = acc;\n",
        "    }\n",
        "}\n"
    );
    std::fs::write(&source_path, source_code).expect("write source");

    // 1. Conditional breakpoint + logpoint + pause
    let mut harness = ProtocolHarness::new();
    harness.send("initialize", Some(json!({ "adapterID": "solix" })));
    let (_, launch_msgs) = harness.send(
        "launch",
        Some(json!({
            "program": source_path.to_string_lossy(),
            "cwd": temp_dir.path().to_string_lossy(),
            "stopOnEntry": false
        })),
    );
    assert_eq!(
        find_response(&launch_msgs)["success"],
        true,
        "launch failed: {launch_msgs:?}"
    );

    harness.send(
        "setBreakpoints",
        Some(json!({
            "source": { "path": source_path.to_string_lossy(), "name": "loop_bp.slx" },
            "breakpoints": [
                { "line": 4, "logMessage": "log_iter={index}" },
                { "line": 5, "condition": "index == 3" }
            ]
        })),
    );

    let (_, cfg_msgs) = harness.send("configurationDone", None);
    let stopped_cond = find_event(&cfg_msgs, "stopped").expect("stopped on condition");
    assert_eq!(stopped_cond["body"]["reason"], "breakpoint");

    let outputs: Vec<String> = cfg_msgs
        .iter()
        .filter(|msg| msg["type"] == "event" && msg["event"] == "output")
        .filter_map(|msg| msg["body"]["output"].as_str().map(str::to_string))
        .collect();
    assert!(
        outputs.iter().any(|text| text.contains("log_iter=I32(0)")),
        "expected logpoint output for index=0, got: {outputs:?}"
    );
    assert!(
        outputs.iter().any(|text| text.contains("log_iter=I32(2)")),
        "expected logpoint output for index=2, got: {outputs:?}"
    );

    let (_, eval_msgs) = harness.send(
        "evaluate",
        Some(json!({ "expression": "index", "frameId": 0 })),
    );
    assert_eq!(find_response(&eval_msgs)["body"]["result"], "3");

    // Pause request + Continue -> stops immediately with reason "pause"
    let (_, pause_msgs) = harness.send("pause", Some(json!({ "threadId": 1 })));
    assert_eq!(find_response(&pause_msgs)["success"], true);

    let (_, after_pause_cont) = harness.send("continue", Some(json!({ "threadId": 1 })));
    let stopped_pause = find_event(&after_pause_cont, "stopped").expect("stopped on pause");
    assert_eq!(stopped_pause["body"]["reason"], "pause");

    // 2. Hit condition breakpoint (hitCondition: "== 2")
    let mut hit_harness = ProtocolHarness::new();
    hit_harness.send("initialize", Some(json!({ "adapterID": "solix" })));
    hit_harness.send(
        "launch",
        Some(json!({
            "program": source_path.to_string_lossy(),
            "cwd": temp_dir.path().to_string_lossy(),
            "stopOnEntry": false
        })),
    );
    hit_harness.send(
        "setBreakpoints",
        Some(json!({
            "source": { "path": source_path.to_string_lossy(), "name": "loop_bp.slx" },
            "breakpoints": [{ "line": 4, "hitCondition": "== 2" }]
        })),
    );
    let (_, hit_cfg_msgs) = hit_harness.send("configurationDone", None);
    assert_eq!(
        find_event(&hit_cfg_msgs, "stopped").expect("stopped on hitCondition")["body"]["reason"],
        "breakpoint"
    );
    let (_, hit_eval) = hit_harness.send(
        "evaluate",
        Some(json!({ "expression": "index", "frameId": 0 })),
    );
    assert_eq!(find_response(&hit_eval)["body"]["result"], "1");
}

#[test]
fn test_dap_protocol_variables_set_variable_evaluate_and_exceptions() {
    let temp_dir = tempfile::tempdir().expect("temp dir");
    let source_path = temp_dir.path().join("vars_exc.slx");
    let source_code = concat!(
        "class BoxItem {\n",
        "    public int32 value;\n",
        "    public BoxItem(int32 initial) {\n",
        "        this.value = initial;\n",
        "    }\n",
        "}\n",
        "void main() {\n",
        "    int32 total = 10;\n",
        "    BoxItem box = new BoxItem(42);\n",
        "    int32[] items = new int32[2];\n",
        "    items[0] = 7;\n",
        "    items[1] = 9;\n",
        "    int32 snapshot = total + box.value;\n",
        "    try {\n",
        "        throw new Exception(\"boom\");\n",
        "    } catch (Exception err) {\n",
        "        int32 recovered = 1;\n",
        "    }\n",
        "}\n"
    );
    std::fs::write(&source_path, source_code).expect("write source");

    let mut harness = ProtocolHarness::new();
    harness.send("initialize", Some(json!({ "adapterID": "solix" })));
    let (_, launch_msgs) = harness.send(
        "launch",
        Some(json!({
            "program": source_path.to_string_lossy(),
            "cwd": temp_dir.path().to_string_lossy(),
            "stopOnEntry": false
        })),
    );
    assert_eq!(
        find_response(&launch_msgs)["success"],
        true,
        "launch failed: {launch_msgs:?}"
    );
    harness.send(
        "setBreakpoints",
        Some(json!({
            "source": { "path": source_path.to_string_lossy(), "name": "vars_exc.slx" },
            "breakpoints": [{ "line": 13 }]
        })),
    );
    let (_, exc_bp_msgs) = harness.send(
        "setExceptionBreakpoints",
        Some(json!({ "filters": ["thrown", "uncaught"] })),
    );
    assert_eq!(find_response(&exc_bp_msgs)["success"], true);

    let (_, cfg_msgs) = harness.send("configurationDone", None);
    assert_eq!(
        find_event(&cfg_msgs, "stopped").expect("stopped at line 19")["body"]["reason"],
        "breakpoint"
    );

    let (_, stack_msgs) = harness.send("stackTrace", Some(json!({ "threadId": 1 })));
    let frame_id = find_response(&stack_msgs)["body"]["stackFrames"][0]["id"]
        .as_i64()
        .expect("frame id");

    let (_, scopes_msgs) = harness.send("scopes", Some(json!({ "frameId": frame_id })));
    let scopes = find_response(&scopes_msgs)["body"]["scopes"]
        .as_array()
        .expect("scopes");
    assert_eq!(scopes.len(), 3);
    let locals_ref = scopes[0]["variablesReference"]
        .as_i64()
        .expect("locals ref");
    let statics_ref = scopes[1]["variablesReference"]
        .as_i64()
        .expect("statics ref");
    let regs_ref = scopes[2]["variablesReference"].as_i64().expect("regs ref");

    // Inspect locals, object fields, array elements, statics, registers
    let (_, locals_msgs) = harness.send(
        "variables",
        Some(json!({ "variablesReference": locals_ref })),
    );
    let locals = find_response(&locals_msgs)["body"]["variables"]
        .as_array()
        .expect("locals");
    let box_var = locals
        .iter()
        .find(|var| var["name"] == "box")
        .expect("box local");
    let box_ref = box_var["variablesReference"].as_i64().expect("box ref");
    assert!(box_ref > 0);

    let items_var = locals
        .iter()
        .find(|var| var["name"] == "items")
        .expect("items local");
    let items_ref = items_var["variablesReference"].as_i64().expect("items ref");
    assert!(items_ref > 0);

    let (_, box_fields_msgs) =
        harness.send("variables", Some(json!({ "variablesReference": box_ref })));
    let box_fields = find_response(&box_fields_msgs)["body"]["variables"]
        .as_array()
        .expect("box fields");
    assert_eq!(
        box_fields
            .iter()
            .find(|field| field["name"] == "value")
            .expect("value field")["value"],
        "42"
    );

    let (_, items_elems_msgs) = harness.send(
        "variables",
        Some(json!({ "variablesReference": items_ref })),
    );
    let items_elems = find_response(&items_elems_msgs)["body"]["variables"]
        .as_array()
        .expect("array elements");
    assert_eq!(items_elems.len(), 2);
    assert_eq!(items_elems[0]["name"], "[0]");
    assert_eq!(items_elems[1]["name"], "[1]");

    let (_, statics_msgs) = harness.send(
        "variables",
        Some(json!({ "variablesReference": statics_ref })),
    );
    assert_eq!(find_response(&statics_msgs)["success"], true);

    let (_, regs_msgs) = harness.send("variables", Some(json!({ "variablesReference": regs_ref })));
    assert!(
        !find_response(&regs_msgs)["body"]["variables"]
            .as_array()
            .expect("regs")
            .is_empty()
    );

    // Unknown variablesReference returns empty list
    let (_, invalid_var_msgs) =
        harness.send("variables", Some(json!({ "variablesReference": 999_999 })));
    assert_eq!(
        find_response(&invalid_var_msgs)["body"]["variables"]
            .as_array()
            .expect("empty vars")
            .len(),
        0
    );

    // Mutate local, object field, and VM register via setVariable
    let (_, set_local_msgs) = harness.send(
        "setVariable",
        Some(json!({
            "variablesReference": locals_ref,
            "name": "total",
            "value": "99"
        })),
    );
    assert_eq!(find_response(&set_local_msgs)["body"]["value"], "99");

    let (_, set_field_msgs) = harness.send(
        "setVariable",
        Some(json!({
            "variablesReference": box_ref,
            "name": "value",
            "value": "77"
        })),
    );
    assert_eq!(find_response(&set_field_msgs)["body"]["value"], "77");

    let (_, set_reg_msgs) = harness.send(
        "setVariable",
        Some(json!({
            "variablesReference": regs_ref,
            "name": "r15",
            "value": "123"
        })),
    );
    assert_eq!(find_response(&set_reg_msgs)["body"]["value"], "123");

    let (_, eval_mutated) = harness.send(
        "evaluate",
        Some(json!({ "expression": "total + box.value", "frameId": frame_id })),
    );
    assert_eq!(find_response(&eval_mutated)["body"]["result"], "176");

    let (_, eval_invalid) = harness.send(
        "evaluate",
        Some(json!({ "expression": "nonexistent_var", "frameId": frame_id })),
    );
    assert_eq!(find_response(&eval_invalid)["success"], false);

    // Verify setExceptionBreakpoints updates controller flags and hook behavior
    assert!(harness.dap_server.controller.break_on_thrown_exceptions);
    assert!(harness.dap_server.controller.break_on_uncaught_exceptions);
    {
        let vm_ref = harness
            .dap_server
            .virtual_machine
            .as_ref()
            .expect("vm active");
        let thrown_sig = harness
            .dap_server
            .controller
            .on_exception_thrown(vm_ref, 0, 0, &solix_runtime::value::Value::Null)
            .expect("on_exception_thrown");
        assert_eq!(thrown_sig, DebugSignal::Pause);
        let uncaught_err = solix_runtime::RuntimeError::DivideByZero;
        let uncaught_sig = harness
            .dap_server
            .controller
            .on_uncaught_exception(vm_ref, 0, 0, &uncaught_err)
            .expect("on_uncaught_exception");
        assert_eq!(uncaught_sig, DebugSignal::Pause);
    }

    let (_, clear_exc_msgs) =
        harness.send("setExceptionBreakpoints", Some(json!({ "filters": [] })));
    assert_eq!(find_response(&clear_exc_msgs)["success"], true);
    assert!(!harness.dap_server.controller.break_on_thrown_exceptions);
    assert!(!harness.dap_server.controller.break_on_uncaught_exceptions);

    // Continue -> caught exception and exits cleanly
    let (_, final_cont_msgs) = harness.send("continue", Some(json!({ "threadId": 1 })));
    assert!(find_event(&final_cont_msgs, "terminated").is_some());
    assert_eq!(
        find_event(&final_cont_msgs, "exited").expect("exited")["body"]["exitCode"],
        0
    );
}
