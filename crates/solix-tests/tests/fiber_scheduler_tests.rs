//! Integration tests for `ThreadMode::{Os, Fiber}` across all 4 matrix cells,
//! `.slxb` header persistence, manifest parsing, `RuntimeOptions` overrides,
//! Cranelift JIT yielding, `Mutex`/`ConditionVariable`, and deadlock detection.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, FLAG_THREAD_MODE_FIBER, JitMode, ThreadMode};
use solix_common::project::ProjectManifest;
use solix_compilation::CompilationContext::{BuildProfile, CompilationContext, CompilationOptions};
use solix_runtime::exceptions::RuntimeError;
use solix_runtime::vm::thread::BIT_COOPERATIVE_YIELD;
use solix_runtime::{RuntimeContext, RuntimeOptions, Value, VirtualMachine};

fn compile_source(source: &str, thread_mode: ThreadMode) -> BinaryProgram {
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_thread_mode(thread_mode)
        .with_source("fiber_test.slx", source.to_string());
    let mut ctx = CompilationContext::new(options);
    ctx.execute().expect("compile fiber test source");
    ctx.emission_artifacts.expect("emission artifacts").program
}

fn run_matrix_cell(
    binary: BinaryProgram,
    entry_mode: ThreadMode,
    guest_mode: Option<ThreadMode>,
    jit_mode: JitMode,
) -> Result<(Value, bool), RuntimeError> {
    let mut options = RuntimeOptions::new()
        .with_binary(binary)
        .with_entry_thread_mode(entry_mode)
        .with_jit_override(Some(jit_mode));
    if let Some(guest) = guest_mode {
        options = options.with_guest_thread_mode(guest);
    }
    let ctx = RuntimeContext::new(options)?;
    let mut vm = VirtualMachine::try_new(ctx)?;
    let result = vm.run()?;
    let is_mt = vm.heap.is_multithreaded();
    Ok((result, is_mt))
}

#[test]
fn slxb_header_and_manifest_roundtrip_thread_mode() {
    let binary = compile_source("int32 main() { return 7; }", ThreadMode::Fiber);
    assert_eq!(binary.thread_mode(), ThreadMode::Fiber);
    assert_ne!(binary.flags & FLAG_THREAD_MODE_FIBER, 0);

    let bytes = binary.to_bytes();
    let decoded = BinaryProgram::from_bytes(&bytes).expect("deserialize slxb");
    assert_eq!(decoded.thread_mode(), ThreadMode::Fiber);

    let ctx_default = RuntimeContext::new(RuntimeOptions::new().with_binary(decoded.clone()))
        .expect("context inherit");
    assert_eq!(ctx_default.resolve_guest_thread_mode(), ThreadMode::Fiber);

    let ctx_override = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(decoded)
            .with_guest_thread_mode(ThreadMode::Os),
    )
    .expect("context override");
    assert_eq!(ctx_override.resolve_guest_thread_mode(), ThreadMode::Os);

    let yaml_fiber = r#"
configuration:
  name: fiber_demo
  version: "0.1.0"
profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
    thread_mode: fiber
"#;
    let parsed = ProjectManifest::from_yaml_str(yaml_fiber).expect("parse manifest");
    let resolved = parsed.resolve_profile("release").expect("resolve release");
    assert_eq!(resolved.thread_mode, ThreadMode::Fiber);

    let yaml_default = r#"
configuration:
  name: os_demo
  version: "0.1.0"
profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
"#;
    let parsed_def = ProjectManifest::from_yaml_str(yaml_default).expect("parse default manifest");
    let resolved_def = parsed_def
        .resolve_profile("release")
        .expect("resolve default release");
    assert_eq!(resolved_def.thread_mode, ThreadMode::Os);
}

#[test]
fn lone_fiber_does_not_arm_cooperative_yield_flag() {
    let source = r#"
        int32 main() {
            int32 acc = 0;
            for (int32 idx = 0; idx < 1000; idx = idx + 1) {
                acc = acc + idx;
            }
            return acc;
        }
    "#;
    let binary = compile_source(source, ThreadMode::Fiber);
    let options = RuntimeOptions::new()
        .with_binary(binary)
        .with_entry_thread_mode(ThreadMode::Fiber)
        .with_guest_thread_mode(ThreadMode::Fiber)
        .with_jit_override(Some(JitMode::Eager));
    let ctx = RuntimeContext::new(options).expect("context");
    let mut vm = VirtualMachine::try_new(ctx).expect("vm");
    let val = vm.run().expect("run lone fiber");
    assert_eq!(val, Value::I32(499_500));
    assert!(!vm.heap.is_multithreaded());
    assert_eq!(
        vm.thread_handle
            .safepoint_flags
            .load(std::sync::atomic::Ordering::Acquire)
            & BIT_COOPERATIVE_YIELD,
        0
    );
}

#[test]
fn all_four_thread_mode_matrix_cells_execute_correctly() {
    let source = r#"
        static Atomic<int32> counter;
        static Mutex<int32> shared;

        void worker_fn() {
            for (int32 step = 0; step < 25; step = step + 1) {
                counter.fetch_add(1);
                Thread::yield_now();
            }
            WriteLock<int32> guard = shared.write_lock();
            guard.set(guard.get() + 10);
            guard.unlock();
        }

        int32 main() {
            counter = new Atomic<int32>(0);
            shared = new Mutex<int32>(0);
            Thread t1 = new Thread("w1", worker_fn);
            Thread t2 = new Thread("w2", worker_fn);
            t1.start();
            t2.start();
            t1.join();
            t2.join();
            ReadLock<int32> rg = shared.read_lock();
            int32 shared_val = rg.get();
            rg.unlock();
            return counter.load() + shared_val;
        }
    "#;

    let binary = compile_source(source, ThreadMode::Os);
    let cases = [
        (ThreadMode::Os, ThreadMode::Os, true),
        (ThreadMode::Fiber, ThreadMode::Fiber, false),
        (ThreadMode::Os, ThreadMode::Fiber, true),
        (ThreadMode::Fiber, ThreadMode::Os, true),
    ];

    for (entry_mode, guest_mode, expect_mt) in cases {
        let (ret, is_mt) = run_matrix_cell(
            binary.clone(),
            entry_mode,
            Some(guest_mode),
            JitMode::Tiered,
        )
        .unwrap_or_else(|err| panic!("cell ({entry_mode:?}, {guest_mode:?}) failed: {err}"));
        assert_eq!(
            ret,
            Value::I32(70),
            "unexpected result for ({entry_mode:?}, {guest_mode:?})"
        );
        assert_eq!(
            is_mt, expect_mt,
            "unexpected multithreaded flag for ({entry_mode:?}, {guest_mode:?})"
        );
    }
}

#[test]
fn fiber_mode_supports_deep_jit_recursion_sleep_and_condvar() {
    let source = r#"
        static Mutex<int32> gate;
        static ConditionVariable cv;
        static Atomic<int32> done_sum;

        int32 recurse(int32 depth) {
            if (depth <= 0) {
                Thread::sleep(5L);
                return 1;
            }
            if (depth == 8) {
                Thread::yield_now();
            }
            return 1 + recurse(depth - 1);
        }

        void producer() {
            int32 depth_total = recurse(16);
            WriteLock<int32> wg = gate.write_lock();
            wg.set(depth_total);
            cv.notify_one();
            wg.unlock();
        }

        void consumer() {
            WriteLock<int32> wg = gate.write_lock();
            while (wg.get() == 0) {
                cv.wait<int32>(wg);
            }
            done_sum.fetch_add(wg.get());
            wg.unlock();
        }

        int32 main() {
            gate = new Mutex<int32>(0);
            cv = new ConditionVariable();
            done_sum = new Atomic<int32>(0);
            Thread c = new Thread("consumer", consumer);
            Thread p = new Thread("producer", producer);
            c.start();
            p.start();
            c.join();
            p.join();
            return done_sum.load();
        }
    "#;

    let binary = compile_source(source, ThreadMode::Fiber);
    let (ret, is_mt) = run_matrix_cell(binary, ThreadMode::Fiber, None, JitMode::Eager)
        .expect("fiber jit condvar run");
    assert_eq!(ret, Value::I32(17));
    assert!(!is_mt);
}

#[test]
fn fiber_mode_detects_self_join_deadlock() {
    let source = r#"
        int32 main() {
            Thread self_t = Thread::current();
            self_t.join();
            return 0;
        }
    "#;
    let binary = compile_source(source, ThreadMode::Fiber);
    let result = run_matrix_cell(binary, ThreadMode::Fiber, None, JitMode::Off);
    assert!(
        matches!(result, Err(RuntimeError::ThreadDeadlock { .. })),
        "expected ThreadDeadlock, got {result:?}"
    );
}

#[test]
fn fiber_mode_handles_many_interleaved_yields_without_tls_corruption() {
    let source = r#"
        static Atomic<int32> total_done;

        void yield_worker() {
            int32 local = 0;
            for (int32 step = 0; step < 250; step = step + 1) {
                local = local + 1;
                Thread::yield_now();
            }
            int32 _ = total_done.fetch_add(local);
        }

        int32 main() {
            total_done = new Atomic<int32>(0);
            Thread[] workers = new Thread[48];
            for (int32 idx = 0; idx < 48; idx = idx + 1) {
                workers[idx] = new Thread("w", yield_worker);
                workers[idx].start();
            }
            for (int32 idx = 0; idx < 48; idx = idx + 1) {
                workers[idx].join();
            }
            return total_done.load();
        }
    "#;
    let binary = compile_source(source, ThreadMode::Fiber);
    let (ret, is_mt) = run_matrix_cell(binary, ThreadMode::Fiber, None, JitMode::Off)
        .expect("many interleaved fiber yields succeed");
    assert_eq!(ret, Value::I32(12_000));
    assert!(!is_mt);
}

#[test]
fn fiber_mode_stop_sibling_fiber_does_not_deadlock() {
    let source = r#"
        static Atomic<int32> started;

        void spinner() {
            started.store(1);
            while (!Thread::is_current_stop_requested()) {
                Thread::yield_now();
            }
        }

        int32 main() {
            started = new Atomic<int32>(0);
            Thread w = new Thread("spinner", spinner);
            w.start();
            while (started.load() == 0) {
                Thread::yield_now();
            }
            w.stop(500L);
            return 1;
        }
    "#;
    let binary = compile_source(source, ThreadMode::Fiber);
    let (ret, is_mt) = run_matrix_cell(binary, ThreadMode::Fiber, None, JitMode::Off)
        .expect("stop sibling fiber succeeds cooperatively");
    assert_eq!(ret, Value::I32(1));
    assert!(!is_mt);
}

#[test]
fn extreme_timeouts_do_not_panic_host_runtime() {
    let source = r#"
        static Atomic<int32> flag;

        void quick_worker() {
            flag.store(1);
        }

        int32 main() {
            flag = new Atomic<int32>(0);
            Thread w = new Thread("quick", quick_worker);
            w.start();
            bool joined = w.join_timeout(9223372036854775807L);
            if (joined && flag.load() == 1) {
                return 42;
            }
            return 0;
        }
    "#;
    let binary = compile_source(source, ThreadMode::Fiber);
    let (ret, _is_mt) = run_matrix_cell(binary, ThreadMode::Fiber, None, JitMode::Off)
        .expect("extreme join_timeout does not panic");
    assert_eq!(ret, Value::I32(42));
}
