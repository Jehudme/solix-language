//! Exhaustive integration tests for `solix.core.Thread`, two-stage cancellation,
//! RAII `~Thread()`, deadlock detection, interpreter/JIT parity, and ARC leak safety (#479).

use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_compilation::{BuildProfile, CompilationDiagnostic};
use solix_runtime::native::builtins::{builtin_print, builtin_println};
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, VirtualMachine};

fn compile_solix(
    source_code: &str,
    profile: BuildProfile,
) -> Result<solix_common::bytecode::BinaryProgram, Vec<CompilationDiagnostic>> {
    let options = CompilationOptions::new()
        .with_source("main.slx", source_code)
        .with_profile(profile);
    let mut context = CompilationContext::new(options);
    CompilationPipeline::for_profile(profile).execute(&mut context)?;
    let artifacts = context
        .emission_artifacts
        .take()
        .expect("emission artifacts");
    Ok(artifacts.program)
}

fn run_solix_with_mode(
    source_code: &str,
    profile: BuildProfile,
    jit_mode: JitMode,
    safe_mode: bool,
) -> (i32, Vec<String>, VirtualMachine) {
    let binary = compile_solix(source_code, profile).expect("program should compile");
    let runtime_options = RuntimeOptions::new()
        .with_binary(binary)
        .with_jit_override(Some(jit_mode))
        .with_safe_mode(safe_mode)
        .with_native_function("println", builtin_println)
        .with_native_function("print", builtin_print)
        .with_thread_stop_timeout_ms(200)
        .with_thread_stop_budget(500);
    let context = RuntimeContext::new(runtime_options).expect("runtime context");
    let mut vm = VirtualMachine::new(context);
    let exit_code = vm.execute();
    let stdout = vm.stdout.clone();
    (exit_code, stdout, vm)
}

fn assert_parity_modes(source_code: &str, expected_exit: i32, expected_lines: &[&str]) {
    let configs = [
        (BuildProfile::Debug, JitMode::Off, false),
        (BuildProfile::Release, JitMode::Off, true),
        (BuildProfile::Release, JitMode::Eager, false),
        (BuildProfile::Debug, JitMode::Tiered, false),
    ];
    for (profile, jit_mode, safe_mode) in configs {
        let (exit_code, stdout, mut vm) =
            run_solix_with_mode(source_code, profile, jit_mode, safe_mode);
        assert_eq!(
            exit_code, expected_exit,
            "exit code mismatch for ({profile:?}, {jit_mode:?}, safe={safe_mode}); stdout={stdout:?}"
        );
        for expected_line in expected_lines {
            assert!(
                stdout.iter().any(|line| line.contains(expected_line)),
                "missing '{expected_line}' in stdout {stdout:?} for ({profile:?}, {jit_mode:?}, safe={safe_mode})"
            );
        }
        vm.verify_clean_memory()
            .expect("zero ARC memory leaks expected");
    }
}

#[test]
fn test_positive_thread_start_and_run_parity() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static void say_hello(string[] args) {
        Main::println("hello-args:" + args[0]);
    }

    public static int32 main() {
        int64 main_id = Thread::current_id();
        Main::println("main-id:" + main_id);

        Thread sync_thread = new Thread("sync-runner", () => {
            Main::println("sync-id:" + Thread::current_id());
        });
        sync_thread.run();
        Main::println("after-run-id:" + Thread::current_id());

        int32 captured = 21;
        Thread async_thread = new Thread("async-worker", () => {
            int32 doubled = captured * 2;
            Main::println("async-val:" + doubled);
        });
        async_thread.start();
        async_thread.join();

        string[] worker_args = new string[1];
        worker_args[0] = "ok";
        Thread args_thread = new Thread("args-worker", Main::say_hello, worker_args);
        args_thread.start();
        args_thread.join();

        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &[
            "main-id:1",
            "sync-id:2",
            "after-run-id:1",
            "async-val:42",
            "hello-args:ok",
        ],
    );
}

#[test]
fn test_positive_stage1_cooperative_interrupt_interpreter_and_jit() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static void spin_until_stopped() {
        try {
            int64 counter = 0L;
            while (true) {
                counter = counter + 1L;
            }
        } catch (ThreadInterruptedException interrupted) {
            Main::println("caught-stage1");
        }
    }

    public static int32 main() {
        Thread worker = new Thread("spinner", Main::spin_until_stopped);
        worker.set_stop_timeout(2000L);
        worker.set_stop_budget(50000L);
        worker.start();
        Thread::sleep(20L);
        worker.stop();
        Main::println("clean-exit");
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["caught-stage1", "clean-exit"]);
}

#[test]
fn test_positive_stage2_safepoint_budget_escalates_runaway_catch_and_finally() {
    let source = r#"
public class LoopDtor {
    public int32 id;
    public LoopDtor(int32 id) {
        this.id = id;
    }
    ~LoopDtor() {
        while (true) {}
    }
}

public class Main {
    public static native void println(string text);

    public static int32 main() {
        Atomic<bool> entered = new Atomic<bool>(false);
        Thread worker = new Thread("runaway", () => {
            LoopDtor guard = new LoopDtor(7);
            try {
                entered.store(true);
                while (true) {}
            } catch (ThreadInterruptedException interrupted) {
                Main::println("swallowed-stage1");
                while (true) {}
            } finally {
                Main::println("finally-must-not-run-on-stage2");
                while (true) {}
            }
        });
        worker.set_stop_budget(300L);
        worker.set_stop_timeout(10000L);
        worker.start();
        while (!entered.load()) {
            Thread::sleep(1L);
        }
        worker.stop();
        Main::println("aborted-cleanly");
        return 0;
    }
}
"#;
    for jit_mode in [JitMode::Off, JitMode::Eager] {
        let (exit_code, stdout, mut vm) =
            run_solix_with_mode(source, BuildProfile::Release, jit_mode, false);
        assert_eq!(exit_code, 0);
        assert!(
            stdout.iter().any(|line| line.contains("swallowed-stage1")),
            "expected Stage 1 catch before budget escalation ({jit_mode:?}): {stdout:?}"
        );
        assert!(
            !stdout
                .iter()
                .any(|line| line.contains("finally-must-not-run-on-stage2")),
            "Stage 2 abort must bypass finally ({jit_mode:?}): {stdout:?}"
        );
        assert!(stdout.iter().any(|line| line.contains("aborted-cleanly")));
        vm.verify_clean_memory()
            .expect("zero leaks after Stage 2 budget abort");
    }
}

#[test]
fn test_positive_stage2_wall_clock_fallback_wakes_blocked_sleep_cleanup() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Thread worker = new Thread("sleeper-catch", () => {
            try {
                Thread::sleep(60000L);
            } catch (ThreadInterruptedException interrupted) {
                Main::println("cleanup-sleeping");
                Thread::sleep(60000L);
            }
        });
        worker.start();
        Thread::sleep(20L);
        worker.stop(80L);
        Main::println("woke-and-aborted");
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["cleanup-sleeping", "woke-and-aborted"]);
}

#[test]
fn test_positive_raii_destructor_stops_and_joins_child_and_ignores_borrowed_view() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        {
            Thread view = Thread::current();
            // Borrowed view dropping out of scope must NOT stop main thread.
        }
        {
            Thread scoped = new Thread("raii-child", () => {
                try {
                    while (true) {
                        Thread::sleep(20L);
                    }
                } catch (ThreadInterruptedException interrupted) {
                    Main::println("raii-stopped");
                }
            });
            scoped.set_stop_timeout(1000L);
            scoped.start();
            Thread::sleep(15L);
        }
        Main::println("after-raii-scope");
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["raii-stopped", "after-raii-scope"]);
}

#[test]
fn test_positive_runtime_attributes_and_static_queries() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Atomic<bool> release = new Atomic<bool>(false);
        Thread worker = new Thread("initial-name", () => {
            int64 sum = 0L;
            int32 idx = 0;
            while (idx < 10000) {
                sum = sum + 1L;
                idx = idx + 1;
            }
            while (!release.load()) {
                Thread::sleep(5L);
            }
        });
        worker.set_priority(ThreadPriority::BelowNormal);
        worker.start();
        worker.set_name("renamed-runtime");
        worker.set_priority(ThreadPriority::Normal);
        string live_name = worker.get_name();
        int32 cores = Thread::hardware_concurrency();
        int32 active = Thread::active_count();
        Thread[] list = Thread::all_threads();
        Thread found = Thread::find_by_id(worker.get_id());
        release.store(true);
        worker.join();
        Main::println("name:" + live_name);
        Main::println("cores-ok:" + (cores >= 1));
        Main::println("active-ok:" + (active >= 2));
        Main::println("found-ok:" + (found != null && list.length >= 2));
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &[
            "name:renamed-runtime",
            "cores-ok:true",
            "active-ok:true",
            "found-ok:true",
        ],
    );
}

#[test]
fn test_positive_daemon_thread_and_uncaught_handler_and_exit_from_worker() {
    let source_daemon = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Thread daemon = new Thread("bg-daemon", () => {
            try {
                while (true) {
                    Thread::sleep(20L);
                }
            } catch (ThreadInterruptedException interrupted) {
                Main::println("daemon-stopped");
            }
        });
        daemon.set_daemon(true);
        daemon.set_stop_timeout(1000L);
        daemon.start();
        Thread::sleep(15L);
        return 0;
    }
}
"#;
    assert_parity_modes(source_daemon, 0, &["daemon-stopped"]);

    let source_uncaught = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Thread worker = new Thread("faulting", () => {
            throw new RuntimeException("boom-in-worker");
        });
        worker.set_uncaught_handler((Exception err) => {
            Main::println("handler:" + err.get_message());
        });
        worker.start();
        worker.join();
        Exception recorded = worker.get_exception();
        Main::println("recorded:" + (recorded != null));
        return 0;
    }
}
"#;
    assert_parity_modes(source_uncaught, 0, &["RuntimeException", "recorded:true"]);
}

#[test]
fn test_negative_self_join_double_start_and_detached_join_throw_thread_state_exception() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        try {
            Thread::current().join();
            Main::println("FAIL-self-join");
        } catch (ThreadStateException err) {
            Main::println("caught-self-join");
        }

        Thread worker = new Thread("double-start", () => {
            Thread::sleep(10L);
        });
        worker.start();
        try {
            worker.start();
            Main::println("FAIL-double-start");
        } catch (ThreadStateException err) {
            Main::println("caught-double-start");
        }
        worker.join();

        Thread detached = new Thread("detached", () => {
            Thread::sleep(10L);
        });
        detached.start();
        detached.detach();
        try {
            detached.join();
            Main::println("FAIL-detached-join");
        } catch (ThreadStateException err) {
            Main::println("caught-detached-join");
        }
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &[
            "caught-self-join",
            "caught-double-start",
            "caught-detached-join",
        ],
    );
}

#[test]
fn test_negative_catching_thread_abort_error_rejected_with_e0329() {
    let source = r#"
public class Main {
    public static int32 main() {
        try {
            return 0;
        } catch (ThreadAbortError abort_err) {
            return 1;
        }
    }
}
"#;
    let diagnostics = compile_solix(source, BuildProfile::Debug)
        .expect_err("catching ThreadAbortError must be rejected");
    assert!(
        diagnostics.iter().any(|diag| diag.error_code() == "E0329"),
        "expected E0329 diagnostic, got: {diagnostics:?}"
    );
}

#[test]
fn test_positive_embedded_spawn_entry_and_parallel_allocation_stress() {
    let source = r#"
public class BoxedItem {
    public int32 value;
    public int32[] data;
    public BoxedItem(int32 value, int32[] data) {
        this.value = value;
        this.data = data;
    }
}

public class Main {
    public static int32 worker_task() {
        int32 index = 0;
        while (index < 100) {
            int32[] buf = new int32[4];
            buf[0] = index;
            BoxedItem item = new BoxedItem(index, buf);
            index = index + 1;
        }
        return 7;
    }

    public static int32 main() {
        Thread[] workers = new Thread[8];
        int32 idx = 0;
        while (idx < 8) {
            workers[idx] = new Thread("alloc-stress-" + idx, () => {
                Main::worker_task();
            });
            workers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 8) {
            workers[idx].join();
            idx = idx + 1;
        }
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &[]);

    // Also test embedded Rust host `vm.spawn_entry(...)`
    let binary = compile_solix(source, BuildProfile::Release).expect("compile");
    let context = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("ctx");
    let mut vm = VirtualMachine::new(context);
    let handle_a = vm
        .spawn_entry("Main::worker_task", &[])
        .expect("spawn_entry A");
    let handle_b = vm
        .spawn_entry("Main::worker_task", &[])
        .expect("spawn_entry B");
    vm.thread_manager
        .join_thread(None, &handle_a, None)
        .expect("join A");
    vm.thread_manager
        .join_thread(None, &handle_b, None)
        .expect("join B");
    assert_eq!(vm.execute(), 0);
    vm.verify_clean_memory()
        .expect("clean memory after embedded spawn_entry");
}

#[test]
fn test_negative_circular_join_deadlock_detected() {
    let source = r#"
public class Holder {
    public Thread target;
}

public class Main {
    public static native void println(string text);

    public static int32 main() {
        Holder holder = new Holder();
        holder.target = Thread::current();
        Thread worker = new Thread("deadlock-worker", () => {
            Thread::sleep(20L);
            try {
                holder.target.join();
                Main::println("FAIL-no-deadlock");
            } catch (ThreadStateException err) {
                Main::println("worker-deadlock-caught");
            }
        });
        worker.start();
        worker.join();
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["worker-deadlock-caught"]);
}

#[test]
fn test_positive_stop_all_and_exit_from_worker() {
    let source_stop_all = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Thread first = new Thread("stop-all-1", () => {
            try {
                while (true) {
                    Thread::sleep(20L);
                }
            } catch (ThreadInterruptedException err) {
                Main::println("stopped-1");
            }
        });
        Thread second = new Thread("stop-all-2", () => {
            try {
                while (true) {
                    Thread::sleep(20L);
                }
            } catch (ThreadInterruptedException err) {
                Main::println("stopped-2");
            }
        });
        first.start();
        second.start();
        Thread::sleep(15L);
        Thread::stop_all(500L);
        first.join();
        second.join();
        return 0;
    }
}
"#;
    assert_parity_modes(source_stop_all, 0, &["stopped-1", "stopped-2"]);

    let source_exit = r#"
public class Main {
    public static native void println(string text);

    public static int32 main() {
        Thread worker = new Thread("exit-worker", () => {
            Thread::sleep(10L);
            Main::println("worker-exiting");
            exit(42);
        });
        worker.start();
        try {
            while (true) {
                Thread::sleep(20L);
            }
        } catch (ThreadInterruptedException err) {
            Main::println("main-interrupted-by-exit");
        }
        return 0;
    }
}
"#;
    assert_parity_modes(
        source_exit,
        42,
        &["worker-exiting", "main-interrupted-by-exit"],
    );
}

#[test]
fn test_positive_stw_cycle_collection_under_active_threads() {
    let source = r#"
public class CycleNode {
    public CycleNode next;
    public int32 id;
    public CycleNode(int32 id) {
        this.id = id;
    }
}

public class Main {
    public static void make_cycles(int32 worker_idx) {
        int32 iter = 0;
        while (iter < 150) {
            CycleNode first = new CycleNode(worker_idx * 1000 + iter);
            CycleNode second = new CycleNode(iter);
            first.next = second;
            second.next = first;
            iter = iter + 1;
        }
    }

    public static int32 main() {
        Thread[] workers = new Thread[4];
        int32 idx = 0;
        while (idx < 4) {
            int32 captured = idx;
            workers[idx] = new Thread("cycle-worker-" + captured, () => {
                Main::make_cycles(captured);
            });
            workers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 4) {
            workers[idx].join();
            idx = idx + 1;
        }
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &[]);
}
