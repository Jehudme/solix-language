//! Exhaustive integration tests for `Atomic<T>`, `Mutex<T>` (`ReadLock<T>` / `WriteLock<T>`),
//! `ConditionVariable`, poisoning (`R0033`), lock state errors (`R0034`), deadlock detection (`R0032`),
//! STW cycle collection, interpreter/JIT parity, and ARC leak safety (#482).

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
) -> (i32, Vec<String>, VirtualMachine, Option<String>) {
    let binary = compile_solix(source_code, profile).expect("program should compile");
    let runtime_options = RuntimeOptions::new()
        .with_binary(binary)
        .with_jit_override(Some(jit_mode))
        .with_safe_mode(safe_mode)
        .with_native_function("println", builtin_println)
        .with_native_function("print", builtin_print)
        .with_thread_stop_timeout_ms(100)
        .with_thread_stop_budget(500);
    let context = RuntimeContext::new(runtime_options).expect("runtime context");
    let mut vm = VirtualMachine::new(context);
    let (exit_code, run_err) = match vm.run() {
        Ok(solix_runtime::Value::I32(code)) => (code, None),
        Ok(solix_runtime::Value::I64(code)) => (code as i32, None),
        Ok(_) => (vm.exit_code.unwrap_or(0), None),
        Err(err) => {
            let code = err.error_code().as_i32();
            vm.exit_code = Some(code);
            (code, Some(vm.format_runtime_error(&err)))
        }
    };
    let stdout = vm.stdout.clone();
    (exit_code, stdout, vm, run_err)
}

fn assert_parity_modes(source_code: &str, expected_exit: i32, expected_lines: &[&str]) {
    let configs = [
        (BuildProfile::Debug, JitMode::Off, false),
        (BuildProfile::Release, JitMode::Off, true),
        (BuildProfile::Release, JitMode::Eager, false),
        (BuildProfile::Debug, JitMode::Tiered, false),
    ];
    for (profile, jit_mode, safe_mode) in configs {
        let (exit_code, stdout, mut vm, run_err) =
            run_solix_with_mode(source_code, profile, jit_mode, safe_mode);
        assert_eq!(
            exit_code, expected_exit,
            "exit code mismatch for ({profile:?}, {jit_mode:?}, safe={safe_mode}); stdout={stdout:?}; err={run_err:?}"
        );
        for expected_line in expected_lines {
            assert!(
                stdout.iter().any(|line| line.contains(expected_line)),
                "missing '{expected_line}' in stdout {stdout:?} for ({profile:?}, {jit_mode:?}, safe={safe_mode})"
            );
        }
        vm.verify_clean_memory().unwrap_or_else(|leak_err| {
            panic!("zero ARC memory leaks expected for ({profile:?}, {jit_mode:?}, safe={safe_mode}): {leak_err:?}")
        });
    }
}

#[test]
fn test_positive_atomic_primitives_stress_and_parity() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Atomic<int64> shared_sum = new Atomic<int64>(0L);
    public static Atomic<int32> shared_bits = new Atomic<int32>(0);
    public static Atomic<bool> shared_flag = new Atomic<bool>(false);
    public static Atomic<float64> shared_float = new Atomic<float64>(1.5);

    public static void worker() {
        int32 idx = 0;
        while (idx < 2500) {
            Main::shared_sum.fetch_add(1L);
            int32 prev_bits = Main::shared_bits.load();
            Main::shared_bits.compare_exchange(prev_bits, prev_bits + 1);
            idx = idx + 1;
        }
        Main::shared_flag.store(true);
    }

    public static int32 main() {
        Thread[] workers = new Thread[4];
        int32 idx = 0;
        while (idx < 4) {
            workers[idx] = new Thread(Main::worker);
            workers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 4) {
            workers[idx].join();
            idx = idx + 1;
        }

        int32 prev_sub = Main::shared_bits.fetch_and(0);
        Main::shared_bits.fetch_or(10);
        Main::shared_bits.fetch_xor(3);
        int32 final_bits = Main::shared_bits.load();

        float64 old_flt = Main::shared_float.exchange(3.25);
        bool cas_ok = Main::shared_float.compare_exchange(3.25, 6.5);
        float64 final_flt = Main::shared_float.load();

        Main::println("sum:" + Main::shared_sum.load());
        Main::println("flag:" + Main::shared_flag.load());
        Main::println("bits:" + final_bits);
        Main::println("float_ok:" + (old_flt == 1.5 && cas_ok && final_flt == 6.5));
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &["sum:10000", "flag:true", "bits:9", "float_ok:true"],
    );
}

#[test]
fn test_positive_atomic_reference_types_stress_and_arc_safety() {
    let source = r#"
public class BoxItem {
    public int32 id;
    public BoxItem(int32 id) {
        this.id = id;
    }
}

public class Main {
    public static native void println(string text);

    public static Atomic<BoxItem> shared_box = new Atomic<BoxItem>(new BoxItem(0));
    public static Atomic<int32[]> shared_arr = new Atomic<int32[]>(new int32[2]);
    public static Atomic<string> shared_str = new Atomic<string>("init");

    public static void worker() {
        int32 step = 0;
        while (step < 500) {
            BoxItem next_item = new BoxItem(step);
            BoxItem old_item = Main::shared_box.exchange(next_item);
            BoxItem loaded_item = Main::shared_box.load();
            if (loaded_item == null || old_item == null) {
                return;
            }
            Main::shared_box.compare_exchange(loaded_item, new BoxItem(step + 1));

            int32[] arr = new int32[2];
            arr[0] = step;
            Main::shared_arr.store(arr);
            int32[] loaded_arr = Main::shared_arr.load();
            if (loaded_arr == null) {
                return;
            }

            string next_str = "step-" + step;
            Main::shared_str.store(next_str);
            string loaded_str = Main::shared_str.load();
            if (loaded_str == null) {
                return;
            }
            step = step + 1;
        }
    }

    public static int32 main() {
        Thread[] workers = new Thread[4];
        int32 idx = 0;
        while (idx < 4) {
            workers[idx] = new Thread(Main::worker);
            workers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 4) {
            workers[idx].join();
            idx = idx + 1;
        }
        BoxItem final_item = Main::shared_box.load();
        int32[] final_arr = Main::shared_arr.load();
        string final_str = Main::shared_str.load();
        Main::println("ref_ok:" + (final_item != null && final_arr != null && final_str != null));
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["ref_ok:true"]);
}

#[test]
fn test_positive_mutex_write_exclusion_and_read_concurrency_parity() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> shared_counter = new Mutex<int32>(0);
    public static Atomic<int32> concurrent_readers = new Atomic<int32>(0);
    public static Atomic<int32> max_concurrent_readers = new Atomic<int32>(0);

    public static void writer_worker() {
        int32 step = 0;
        while (step < 500) {
            WriteLock<int32> guard = Main::shared_counter.write_lock();
            guard.set(guard.get() + 1);
            guard.unlock();
            step = step + 1;
        }
    }

    public static void reader_worker() {
        ReadLock<int32> rguard = Main::shared_counter.read_lock();
        int32 active = Main::concurrent_readers.fetch_add(1) + 1;
        int32 prev_max = Main::max_concurrent_readers.load();
        if (active > prev_max) {
            Main::max_concurrent_readers.compare_exchange(prev_max, active);
        }
        Thread::sleep(20L);
        int32 val = rguard.get();
        Main::concurrent_readers.fetch_sub(1);
        rguard.unlock();
        if (val < 0) {
            return;
        }
    }

    public static int32 main() {
        Thread[] writers = new Thread[4];
        int32 idx = 0;
        while (idx < 4) {
            writers[idx] = new Thread(Main::writer_worker);
            writers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 4) {
            writers[idx].join();
            idx = idx + 1;
        }

        Thread[] readers = new Thread[3];
        idx = 0;
        while (idx < 3) {
            readers[idx] = new Thread(Main::reader_worker);
            readers[idx].start();
            idx = idx + 1;
        }
        idx = 0;
        while (idx < 3) {
            readers[idx].join();
            idx = idx + 1;
        }

        ReadLock<int32> check_guard = Main::shared_counter.try_read_lock();
        int32 final_val = check_guard.get();
        check_guard.unlock();
        Main::println("counter:" + final_val);
        Main::println("readers_ge2:" + (Main::max_concurrent_readers.load() >= 2));
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["counter:2000", "readers_ge2:true"]);
}

#[test]
fn test_positive_mutex_raii_unlock_on_scope_exit_and_exception() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> mtx = new Mutex<int32>(10);

    public static void lock_and_throw() {
        WriteLock<int32> guard = Main::mtx.lock();
        guard.set(42);
        throw new RuntimeException("boom");
    }

    public static void scope_read() {
        ReadLock<int32> rguard = Main::mtx.read_lock();
        int32 v = rguard.get();
        if (v != 42) {
            throw new RuntimeException("unexpected");
        }
    }

    public static int32 main() {
        bool caught = false;
        try {
            Main::lock_and_throw();
        } catch (RuntimeException ex) {
            caught = true;
        }
        Main::scope_read();
        WriteLock<int32> final_guard = Main::mtx.try_write_lock();
        bool acquired = final_guard != null;
        int32 final_val = acquired ? final_guard.get() : -1;
        if (acquired) {
            final_guard.unlock();
        }
        Main::println("caught:" + caught);
        Main::println("acquired:" + acquired);
        Main::println("val:" + final_val);
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["caught:true", "acquired:true", "val:42"]);
}

#[test]
fn test_negative_mutex_poisoning_on_thread_abort_and_clear_poison() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> mtx = new Mutex<int32>(7);
    public static Atomic<bool> worker_locked = new Atomic<bool>(false);

    public static void abortable_holder() {
        WriteLock<int32> guard = Main::mtx.write_lock();
        guard.set(99);
        Main::worker_locked.store(true);
        try {
            while (true) {
                Thread::sleep(2L);
            }
        } catch (ThreadInterruptedException ex) {
            while (true) {
                int32 spin = 1 + 1;
            }
        }
    }

    public static int32 main() {
        Thread worker = new Thread(Main::abortable_holder);
        worker.start();
        while (!Main::worker_locked.load()) {
            Thread::sleep(1L);
        }
        worker.stop(10L);
        worker.join();

        bool poisoned_flag = Main::mtx.is_poisoned();
        bool caught_poison = false;
        try {
            WriteLock<int32> g2 = Main::mtx.write_lock();
            g2.unlock();
        } catch (LockPoisonedException ex) {
            caught_poison = true;
        }

        Main::mtx.clear_poison();
        WriteLock<int32> recovered = Main::mtx.write_lock();
        int32 val = recovered.get();
        recovered.unlock();

        Main::println("poisoned:" + poisoned_flag);
        Main::println("caught_poison:" + caught_poison);
        Main::println("recovered_val:" + val);
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &["poisoned:true", "caught_poison:true", "recovered_val:99"],
    );
}

#[test]
fn test_negative_mutex_deadlock_and_lock_state_errors() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> mtx_a = new Mutex<int32>(1);
    public static Mutex<int32> mtx_b = new Mutex<int32>(2);
    public static Atomic<int32> ready_count = new Atomic<int32>(0);
    public static Atomic<bool> deadlock_caught = new Atomic<bool>(false);

    public static void worker_b() {
        WriteLock<int32> gb = Main::mtx_b.write_lock();
        Main::ready_count.fetch_add(1);
        while (Main::ready_count.load() < 2) {
            Thread::sleep(1L);
        }
        try {
            WriteLock<int32> ga = Main::mtx_a.write_lock();
            ga.unlock();
        } catch (ThreadStateException ex) {
            Main::deadlock_caught.store(true);
        }
        gb.unlock();
    }

    public static int32 main() {
        Thread tb = new Thread(Main::worker_b);
        tb.start();
        WriteLock<int32> ga = Main::mtx_a.write_lock();
        Main::ready_count.fetch_add(1);
        while (Main::ready_count.load() < 2) {
            Thread::sleep(1L);
        }
        try {
            WriteLock<int32> gb = Main::mtx_b.write_lock();
            gb.unlock();
        } catch (ThreadStateException ex) {
            Main::deadlock_caught.store(true);
        }
        ga.unlock();
        tb.join();

        bool upgrade_err = false;
        WriteLock<int32> g1 = Main::mtx_a.write_lock();
        try {
            ReadLock<int32> r1 = Main::mtx_a.read_lock();
            r1.unlock();
        } catch (LockStateException ex) {
            upgrade_err = true;
        }
        g1.unlock();

        bool double_unlock_err = false;
        try {
            g1.unlock();
        } catch (LockStateException ex) {
            double_unlock_err = true;
        }

        Main::println("deadlock:" + Main::deadlock_caught.load());
        Main::println("upgrade_err:" + upgrade_err);
        Main::println("double_unlock_err:" + double_unlock_err);
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &[
            "deadlock:true",
            "upgrade_err:true",
            "double_unlock_err:true",
        ],
    );
}

#[test]
fn test_positive_condition_variable_producer_consumer_and_interrupt() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> queue_mtx = new Mutex<int32>(0);
    public static ConditionVariable queue_cv = new ConditionVariable();
    public static ConditionVariable waiter_cv = new ConditionVariable();
    public static Atomic<bool> consumer_waiting = new Atomic<bool>(false);
    public static Atomic<bool> interrupted_in_wait = new Atomic<bool>(false);
    public static Atomic<bool> waiter_parked = new Atomic<bool>(false);

    public static void consumer() {
        WriteLock<int32> guard = Main::queue_mtx.write_lock();
        Main::consumer_waiting.store(true);
        while (guard.get() == 0) {
            Main::queue_cv.wait(guard);
        }
        Main::println("consumed:" + guard.get());
        guard.unlock();
    }

    public static void interruptible_waiter() {
        WriteLock<int32> guard = Main::queue_mtx.write_lock();
        Main::waiter_parked.store(true);
        try {
            Main::waiter_cv.wait(guard);
        } catch (ThreadInterruptedException ex) {
            Main::interrupted_in_wait.store(true);
        }
        if (guard.is_locked()) {
            guard.unlock();
        }
    }

    public static int32 main() {
        WriteLock<int32> g0 = Main::queue_mtx.write_lock();
        bool timed_out = Main::queue_cv.wait_for(g0, 5L);
        g0.unlock();

        Thread cons = new Thread(Main::consumer);
        cons.start();
        while (!Main::consumer_waiting.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(20L);
        WriteLock<int32> prod = Main::queue_mtx.write_lock();
        prod.set(123);
        Main::queue_cv.notify_one();
        prod.unlock();
        cons.join();

        Thread waiter = new Thread(Main::interruptible_waiter);
        waiter.start();
        while (!Main::waiter_parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(20L);
        waiter.request_stop();
        waiter.join();

        Main::println("timed_out_false:" + (!timed_out));
        Main::println("interrupted:" + Main::interrupted_in_wait.load());
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &["consumed:123", "timed_out_false:true", "interrupted:true"],
    );
}

#[test]
fn test_positive_stw_cycle_collection_with_parked_sync_threads_and_mixed_deadlock() {
    let source = r#"
public class CycleNode {
    public CycleNode next_node;
    public CycleNode() {
        this.next_node = null;
    }
}

public class Main {
    public static native void println(string text);

    public static Mutex<int32> park_mtx = new Mutex<int32>(0);
    public static ConditionVariable park_cv = new ConditionVariable();
    public static Atomic<bool> parked = new Atomic<bool>(false);
    public static Atomic<bool> mixed_deadlock_caught = new Atomic<bool>(false);
    public static Thread main_thread_ref = null;

    public static void parked_worker() {
        WriteLock<int32> guard = Main::park_mtx.write_lock();
        Main::parked.store(true);
        while (guard.get() == 0) {
            Main::park_cv.wait(guard);
        }
        guard.unlock();
    }

    public static void mixed_deadlock_worker() {
        Main::parked.store(true);
        WriteLock<int32> guard = Main::park_mtx.write_lock();
        guard.unlock();
    }

    public static int32 main() {
        Thread waiter = new Thread(Main::parked_worker);
        waiter.start();
        while (!Main::parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(5L);

        int32 idx = 0;
        while (idx < 200) {
            CycleNode node_a = new CycleNode();
            CycleNode node_b = new CycleNode();
            node_a.next_node = node_b;
            node_b.next_node = node_a;
            idx = idx + 1;
        }

        WriteLock<int32> wake_guard = Main::park_mtx.write_lock();
        wake_guard.set(1);
        Main::park_cv.notify_all();
        wake_guard.unlock();
        waiter.join();

        Main::parked.store(false);
        WriteLock<int32> g_main = Main::park_mtx.write_lock();
        Thread mixed = new Thread(Main::mixed_deadlock_worker);
        mixed.start();
        while (!Main::parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(10L);
        try {
            mixed.join();
        } catch (ThreadStateException ex) {
            Main::mixed_deadlock_caught.store(true);
        }
        g_main.unlock();
        mixed.join();

        Main::println("stw_and_mixed:" + Main::mixed_deadlock_caught.load());
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["stw_and_mixed:true"]);
}

#[test]
fn test_condvar_wait_keeps_writelock_state_consistent_on_abort_and_poison() {
    let source = r#"
public class Main {
    public static native void println(string text);

    public static Mutex<int32> wait_mtx = new Mutex<int32>(0);
    public static ConditionVariable wait_cv = new ConditionVariable();
    public static Atomic<bool> waiter_parked = new Atomic<bool>(false);
    public static Atomic<bool> interrupt_caught = new Atomic<bool>(false);
    public static Atomic<bool> lock_still_held_after_interrupt = new Atomic<bool>(false);

    public static void waiter_abort_worker() {
        WriteLock<int32> guard = Main::wait_mtx.write_lock();
        Main::waiter_parked.store(true);
        while (guard.get() == 0) {
            Main::wait_cv.wait(guard);
        }
        guard.unlock();
    }

    public static void waiter_interrupt_worker() {
        WriteLock<int32> guard = Main::wait_mtx.write_lock();
        Main::waiter_parked.store(true);
        try {
            Main::wait_cv.wait(guard);
        } catch (ThreadInterruptedException ex) {
            Main::interrupt_caught.store(true);
            Main::lock_still_held_after_interrupt.store(guard.is_locked());
        }
        if (guard.is_locked()) {
            guard.unlock();
        }
    }

    public static int32 main() {
        // Case 1: Worker blocked in cv.wait(guard) is aborted via stop().
        // ~WriteLock() must NOT throw LockStateException during unwind.
        Thread abort_thread = new Thread(Main::waiter_abort_worker);
        abort_thread.start();
        while (!Main::waiter_parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(10L);
        abort_thread.stop(10L);
        Main::println("abort_poisoned:" + Main::wait_mtx.is_poisoned());

        // Case 2: Worker blocked in cv.wait(guard) is interrupted while mutex stays valid;
        // WriteLock must be re-acquired so guard.is_locked() == true.
        Main::waiter_parked.store(false);
        Thread int_thread = new Thread(Main::waiter_interrupt_worker);
        int_thread.start();
        while (!Main::waiter_parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(10L);
        int_thread.request_stop();
        int_thread.join();

        Main::println("interrupt_caught:" + Main::interrupt_caught.load());
        Main::println("locked_after_interrupt:" + Main::lock_still_held_after_interrupt.load());
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &[
            "abort_poisoned:false",
            "interrupt_caught:true",
            "locked_after_interrupt:true",
        ],
    );
}

#[test]
fn test_stw_cycle_collection_with_concurrent_sleep_join_and_detached_threads() {
    let source = r#"
public class CycleNode {
    public CycleNode next;
    public int32 id;
    public CycleNode(int32 id) {
        this.id = id;
    }
}

public class Main {
    public static native void println(string text);
    public static Atomic<int32> detached_done = new Atomic<int32>(0);
    public static Mutex<int32> mtx = new Mutex<int32>(0);
    public static ConditionVariable cv = new ConditionVariable();

    public static void detached_worker() {
        for (int32 i = 0; i < 15; i = i + 1) {
            CycleNode a = new CycleNode(i);
            CycleNode b = new CycleNode(i + 1);
            a.next = b;
            b.next = a;
            Thread::sleep(1L);
        }
        Main::detached_done.fetch_add(1);
    }

    public static void waiter_worker() {
        WriteLock<int32> guard = Main::mtx.write_lock();
        Main::cv.wait_for(guard, 2L);
        guard.unlock();
    }

    public static int32 main() {
        for (int32 d = 0; d < 2; d = d + 1) {
            Thread dt = new Thread(Main::detached_worker);
            dt.detach();
            dt.start();
        }
        for (int32 w = 0; w < 3; w = w + 1) {
            Thread wt = new Thread(Main::waiter_worker);
            wt.start();
            CycleNode x = new CycleNode(w);
            CycleNode y = new CycleNode(w + 10);
            x.next = y;
            y.next = x;
            wt.join();
        }
        while (Main::detached_done.load() < 2) {
            Thread::sleep(2L);
        }
        Main::println("stw_ok:true");
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["stw_ok:true"]);
}

#[test]
fn test_stw_cycle_destructor_restores_external_child_refcounts_before_resume() {
    let source = r#"
public class SharedChild {
    public int32 tag;
    public SharedChild(int32 tag) {
        this.tag = tag;
    }
}

public class CycleWithDtor {
    public CycleWithDtor peer;
    public SharedChild shared;
    public CycleWithDtor(SharedChild shared) {
        this.shared = shared;
    }
    ~CycleWithDtor() {
        if (this.shared != null) {
            Main::dtor_saw_tag.fetch_add(this.shared.tag);
        }
    }
}

public class Main {
    public static native void println(string text);
    public static Atomic<int32> dtor_saw_tag = new Atomic<int32>(0);
    public static Atomic<bool> stop_worker = new Atomic<bool>(false);
    public static SharedChild global_shared = new SharedChild(1);

    public static void churn_shared_refs() {
        while (!Main::stop_worker.load()) {
            SharedChild local = Main::global_shared;
            if (local.tag != 1) {
                Main::dtor_saw_tag.store(-999999);
            }
        }
    }

    public static int32 main() {
        Thread worker = new Thread(Main::churn_shared_refs);
        worker.start();
        for (int32 i = 0; i < 2500; i = i + 1) {
            CycleWithDtor a = new CycleWithDtor(Main::global_shared);
            CycleWithDtor b = new CycleWithDtor(Main::global_shared);
            a.peer = b;
            b.peer = a;
        }
        Main::stop_worker.store(true);
        worker.join();
        Main::println("dtor_saw:" + (Main::dtor_saw_tag.load() > 0));
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["dtor_saw:true"]);
}

#[test]
fn test_thread_pool_exception_isolation_and_bounded_timeout() {
    let thread_pool_src = r#"
package solix.sync;

import solix.collections.Queue;
import solix.core.ArgumentNullException;
import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.core.InvalidOperationException;
import solix.io.Console;
import solix.time.Instant;

class PoolTask {
    public void(*)() callback;

    public PoolTask(void(*)() callback) {
        this.callback = callback;
    }
}

class ThreadPoolState {
    public Queue<PoolTask> tasks;
    public bool shutdown_requested;
    public bool stop_immediately;
    public int32 active_workers;

    public ThreadPoolState(int32 worker_count) {
        this.tasks = new Queue<PoolTask>();
        this.shutdown_requested = false;
        this.stop_immediately = false;
        this.active_workers = worker_count;
    }
}

public class ThreadPool {
    private Mutex<ThreadPoolState> pool_lock;
    private ConditionVariable work_available;
    private ConditionVariable all_terminated;
    private Thread[] workers;
    private void(*)(string) on_task_error;

    public ThreadPool() {
        int32 cores = Thread::hardware_concurrency();
        if (cores <= 0) {
            cores = 2;
        }
        this.init_pool(cores);
    }

    public ThreadPool(int32 num_workers) {
        if (num_workers <= 0) {
            throw new IllegalArgumentException("ThreadPool worker count must be positive.", "num_workers");
        }
        this.init_pool(num_workers);
    }

    private void init_pool(int32 num_workers) {
        this.pool_lock = new Mutex<ThreadPoolState>(new ThreadPoolState(0));
        this.work_available = new ConditionVariable();
        this.all_terminated = new ConditionVariable();
        this.workers = new Thread[num_workers];
        this.on_task_error = null;
        int32 idx = 0;
        while (idx < num_workers) {
            ThreadPool pool_ref = this;
            Thread worker_thread = new Thread("solix-pool-" + idx, () => {
                pool_ref.worker_loop();
            });
            this.workers[idx] = worker_thread;
            try {
                worker_thread.start();
            } catch (Exception ex) {
                WriteLock<ThreadPoolState> fail_guard = this.pool_lock.write_lock();
                ThreadPoolState fail_st = fail_guard.get();
                fail_st.shutdown_requested = true;
                fail_st.stop_immediately = true;
                this.work_available.notify_all();
                fail_guard.unlock();
                int32 started_idx = 0;
                while (started_idx < idx) {
                    this.workers[started_idx].join();
                    started_idx = started_idx + 1;
                }
                throw ex;
            }
            WriteLock<ThreadPoolState> start_guard = this.pool_lock.write_lock();
            ThreadPoolState start_st = start_guard.get();
            start_st.active_workers = start_st.active_workers + 1;
            start_guard.unlock();
            idx = idx + 1;
        }
    }

    public void set_on_task_error(void(*)(string) handler) {
        this.on_task_error = handler;
    }

    private void report_task_error(string message) {
        void(*)(string) handler = this.on_task_error;
        if (handler != null) {
            try {
                handler(message);
            } catch (Exception ex) {
                Console::error("[ThreadPool] error handler failed: " + ex.get_message());
            }
        } else {
            Console::error("[ThreadPool] uncaught task exception: " + message);
        }
    }

    private void worker_loop() {
        bool accounted_exit = false;
        try {
            while (true) {
                PoolTask next_task = null;
                WriteLock<ThreadPoolState> guard = this.pool_lock.write_lock();
                ThreadPoolState st = guard.get();
                while (st.tasks.is_empty() && !st.shutdown_requested && !st.stop_immediately) {
                    try {
                        this.work_available.wait(guard);
                    } catch (ThreadInterruptedException ex) {
                        st.stop_immediately = true;
                        this.work_available.notify_all();
                        break;
                    }
                    st = guard.get();
                }
                if (st.stop_immediately || (st.shutdown_requested && st.tasks.is_empty())) {
                    st.active_workers = st.active_workers - 1;
                    if (st.active_workers <= 0) {
                        this.all_terminated.notify_all();
                    }
                    accounted_exit = true;
                    guard.unlock();
                    return;
                }
                next_task = st.tasks.dequeue();
                guard.unlock();

                if (next_task != null && next_task.callback != null) {
                    try {
                        void(*)() fn_ref = next_task.callback;
                        fn_ref();
                    } catch (ThreadInterruptedException ex) {
                        WriteLock<ThreadPoolState> stop_guard = this.pool_lock.write_lock();
                        ThreadPoolState stop_st = stop_guard.get();
                        stop_st.stop_immediately = true;
                        stop_st.active_workers = stop_st.active_workers - 1;
                        this.work_available.notify_all();
                        if (stop_st.active_workers <= 0) {
                            this.all_terminated.notify_all();
                        }
                        accounted_exit = true;
                        stop_guard.unlock();
                        return;
                    } catch (Exception ex) {
                        this.report_task_error(ex.get_message());
                    }
                }
            }
        } finally {
            if (!accounted_exit) {
                WriteLock<ThreadPoolState> exit_guard = this.pool_lock.write_lock();
                ThreadPoolState exit_st = exit_guard.get();
                exit_st.active_workers = exit_st.active_workers - 1;
                if (exit_st.active_workers <= 0) {
                    this.all_terminated.notify_all();
                }
                exit_guard.unlock();
            }
        }
    }

    public void submit(void(*)() task) {
        if (task == null) {
            throw new ArgumentNullException("task");
        }
        WriteLock<ThreadPoolState> guard = this.pool_lock.write_lock();
        ThreadPoolState st = guard.get();
        if (st.shutdown_requested || st.stop_immediately) {
            guard.unlock();
            throw new InvalidOperationException("Cannot submit task to a shut-down ThreadPool.");
        }
        st.tasks.enqueue(new PoolTask(task));
        this.work_available.notify_one();
        guard.unlock();
    }

    public void shutdown() {
        WriteLock<ThreadPoolState> guard = this.pool_lock.write_lock();
        ThreadPoolState st = guard.get();
        if (!st.shutdown_requested) {
            st.shutdown_requested = true;
            this.work_available.notify_all();
        }
        guard.unlock();
    }

    public void shutdown_now() {
        WriteLock<ThreadPoolState> guard = this.pool_lock.write_lock();
        ThreadPoolState st = guard.get();
        st.shutdown_requested = true;
        st.stop_immediately = true;
        st.tasks.clear();
        this.work_available.notify_all();
        guard.unlock();

        int32 idx = 0;
        while (idx < this.workers.length) {
            this.workers[idx].request_stop();
            idx = idx + 1;
        }
    }

    public void await_termination() {
        int32 idx = 0;
        while (idx < this.workers.length) {
            this.workers[idx].join();
            idx = idx + 1;
        }
    }

    public bool await_termination(int64 timeout_ms) {
        Instant start = Instant::now();
        WriteLock<ThreadPoolState> guard = this.pool_lock.write_lock();
        ThreadPoolState st = guard.get();
        while (st.active_workers > 0) {
            int64 remaining = timeout_ms - start.elapsed_millis();
            if (remaining <= 0L) {
                guard.unlock();
                return false;
            }
            bool signaled = this.all_terminated.wait_for(guard, remaining);
            st = guard.get();
            if (!signaled && st.active_workers > 0 && start.elapsed_millis() >= timeout_ms) {
                guard.unlock();
                return false;
            }
        }
        guard.unlock();
        this.await_termination();
        return true;
    }

    public bool is_shutdown() {
        ReadLock<ThreadPoolState> guard = this.pool_lock.read_lock();
        bool result = guard.get().shutdown_requested;
        guard.unlock();
        return result;
    }

    public bool is_terminated() {
        ReadLock<ThreadPoolState> guard = this.pool_lock.read_lock();
        ThreadPoolState st = guard.get();
        bool result = (st.shutdown_requested || st.stop_immediately) && st.active_workers <= 0;
        guard.unlock();
        return result;
    }
}
"#;
    let exceptions_stub_src = r#"
package solix.core;
public class ArgumentNullException extends Exception {
    public ArgumentNullException(string param) { this.message = param; }
}
public class IllegalArgumentException extends Exception {
    public IllegalArgumentException(string msg, string param) { this.message = msg; }
}
public class InvalidOperationException extends Exception {
    public InvalidOperationException(string msg) { this.message = msg; }
}
"#;
    let queue_stub_src = r#"
package solix.collections;
public class Queue<T> {
    private T[] items;
    private int32 head;
    private int32 tail;
    public Queue() {
        this.items = new T[64];
        this.head = 0;
        this.tail = 0;
    }
    public bool is_empty() { return this.head >= this.tail; }
    public void enqueue(T item) {
        this.items[this.tail] = item;
        this.tail = this.tail + 1;
    }
    public T dequeue() {
        T v = this.items[this.head];
        this.head = this.head + 1;
        return v;
    }
    public void clear() {
        this.head = 0;
        this.tail = 0;
    }
}
"#;
    let console_stub_src = r#"
package solix.io;
public class Console {
    public static void error(string message) {}
}
"#;
    let instant_stub_src = r#"
package solix.time;
public class Instant {
    private int64 ms;
    public Instant(int64 ms) { this.ms = ms; }
    public static Instant now() { return new Instant(Instant::native_millis()); }
    public int64 elapsed_millis() { return Instant::native_millis() - this.ms; }
    private static native int64 native_millis();
}
"#;
    let main_src = r#"
import solix.core.Exception;
import solix.sync.ThreadPool;

public class Main {
    public static native void println(string text);
    public static Atomic<int32> errors = new Atomic<int32>(0);
    public static Atomic<int32> sum = new Atomic<int32>(0);

    public static int32 main() {
        ThreadPool pool = new ThreadPool(2);
        pool.set_on_task_error((string msg) => {
            Main::errors.fetch_add(1);
        });
        pool.submit(() => {
            throw new Exception("boom");
        });
        pool.submit(() => {
            int32 zero = 0;
            int32 fail = 1 / zero;
        });
        pool.submit(() => {
            Main::sum.fetch_add(10);
        });
        pool.shutdown();
        bool done1 = pool.await_termination(2000L);
        Main::println("done1:" + done1);
        Main::println("term1:" + pool.is_terminated());
        Main::println("errors:" + Main::errors.load());
        Main::println("sum:" + Main::sum.load());

        ThreadPool slow = new ThreadPool(1);
        slow.submit(() => {
            Thread::sleep(120L);
        });
        slow.shutdown();
        bool timed_out_early = !slow.await_termination(20L);
        bool done2 = slow.await_termination(2000L);
        Main::println("timed_out_early:" + timed_out_early);
        Main::println("done2:" + done2);
        return 0;
    }
}
"#;
    for (profile, jit_mode, safe_mode) in [
        (BuildProfile::Debug, JitMode::Off, false),
        (BuildProfile::Release, JitMode::Eager, false),
    ] {
        let options = CompilationOptions::new()
            .with_source("core_ex.slx", exceptions_stub_src)
            .with_source("queue.slx", queue_stub_src)
            .with_source("thread_pool.slx", thread_pool_src)
            .with_source("console_stub.slx", console_stub_src)
            .with_source("instant_stub.slx", instant_stub_src)
            .with_source("main.slx", main_src)
            .with_profile(profile);
        let mut context = CompilationContext::new(options);
        CompilationPipeline::for_profile(profile)
            .execute(&mut context)
            .expect("ThreadPool program should compile");
        let binary = context
            .emission_artifacts
            .take()
            .expect("emission artifacts")
            .program;
        fn native_millis(
            _vm: &mut VirtualMachine,
            _args: &[solix_runtime::Value],
        ) -> Result<solix_runtime::Value, solix_runtime::RuntimeError> {
            static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            let start = EPOCH.get_or_init(std::time::Instant::now);
            Ok(solix_runtime::Value::I64(start.elapsed().as_millis() as i64))
        }
        let runtime_options = RuntimeOptions::new()
            .with_binary(binary)
            .with_jit_override(Some(jit_mode))
            .with_safe_mode(safe_mode)
            .with_native_function("println", builtin_println)
            .with_native_function("print", builtin_print)
            .with_native_function("Instant::native_millis", native_millis)
            .with_thread_stop_timeout_ms(100)
            .with_thread_stop_budget(500);
        let rt_ctx = RuntimeContext::new(runtime_options).expect("runtime context");
        let mut vm = VirtualMachine::new(rt_ctx);
        let exit_code = vm.execute();
        assert_eq!(exit_code, 0, "vm failed: stdout={:?}", vm.stdout);
        for expected in [
            "done1:true",
            "term1:true",
            "errors:2",
            "sum:10",
            "timed_out_early:true",
            "done2:true",
        ] {
            assert!(
                vm.stdout.iter().any(|line| line.contains(expected)),
                "missing '{expected}' in stdout {:?} for ({profile:?}, {jit_mode:?})",
                vm.stdout
            );
        }
    }
}

#[test]
fn test_stw_cycle_collection_during_inline_thread_run() {
    let source = r#"
public class CycleNode {
    public CycleNode next;
}

public class Main {
    public static native void println(string text);
    public static Atomic<bool> stop_bg = new Atomic<bool>(false);

    public static void bg_collector() {
        while (!Main::stop_bg.load()) {
            for (int32 i = 0; i < 600; i = i + 1) {
                CycleNode a = new CycleNode();
                CycleNode b = new CycleNode();
                a.next = b;
                b.next = a;
            }
            Thread::sleep(1L);
        }
    }

    public static void inline_task() {
        for (int32 i = 0; i < 200; i = i + 1) {
            CycleNode x = new CycleNode();
            CycleNode y = new CycleNode();
            x.next = y;
            y.next = x;
        }
    }

    public static int32 main() {
        Thread bg = new Thread(Main::bg_collector);
        bg.start();
        for (int32 k = 0; k < 5; k = k + 1) {
            Thread inline_t = new Thread(Main::inline_task);
            inline_t.run();
        }
        Main::stop_bg.store(true);
        bg.join();
        Main::println("inline_run_stw:ok");
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["inline_run_stw:ok"]);
}

#[test]
fn test_mutex_writer_timeout_clears_waiter_bit_for_concurrent_readers() {
    let source = r#"
public class Main {
    public static native void println(string text);
    public static Mutex<int32> mtx = new Mutex<int32>(42);
    public static Atomic<bool> writer_timed_out = new Atomic<bool>(false);
    public static Atomic<bool> second_reader_acquired = new Atomic<bool>(false);

    public static void writer_timeout_worker() {
        WriteLock<int32> wg = Main::mtx.try_write_lock_for(5L);
        if (wg == null) {
            Main::writer_timed_out.store(true);
        } else {
            wg.unlock();
        }
    }

    public static void second_reader_worker() {
        ReadLock<int32> rg2 = Main::mtx.read_lock();
        if (rg2.get() == 42) {
            Main::second_reader_acquired.store(true);
        }
        rg2.unlock();
    }

    public static int32 main() {
        ReadLock<int32> rg1 = Main::mtx.read_lock();
        Thread w = new Thread(Main::writer_timeout_worker);
        w.start();
        w.join();

        Thread r2 = new Thread(Main::second_reader_worker);
        r2.start();
        r2.join();
        rg1.unlock();

        Main::println("writer_timed_out:" + Main::writer_timed_out.load());
        Main::println("second_reader_acquired:" + Main::second_reader_acquired.load());
        return 0;
    }
}
"#;
    assert_parity_modes(
        source,
        0,
        &["writer_timed_out:true", "second_reader_acquired:true"],
    );
}

#[test]
fn test_join_timeout_interrupt_sets_delivered_and_budget_for_cleanup() {
    let source = r#"
public class Main {
    public static native void println(string text);
    public static Atomic<bool> sleeper_ready = new Atomic<bool>(false);
    public static Atomic<bool> sleeper_release = new Atomic<bool>(false);
    public static Atomic<bool> joiner_parked = new Atomic<bool>(false);
    public static Atomic<int32> cleanup_sum = new Atomic<int32>(0);

    public static void sleeper_worker() {
        Main::sleeper_ready.store(true);
        while (!Main::sleeper_release.load()) {
            Thread::sleep(2L);
        }
    }

    public static void joiner_worker() {
        Thread sleeper = new Thread(Main::sleeper_worker);
        sleeper.start();
        while (!Main::sleeper_ready.load()) {
            Thread::sleep(1L);
        }
        Main::joiner_parked.store(true);
        try {
            sleeper.join_timeout(5000L);
        } catch (ThreadInterruptedException ex) {
            // Run > 300 instructions of cleanup; must NOT throw a second ThreadInterruptedException.
            int32 acc = 0;
            for (int32 i = 0; i < 150; i = i + 1) {
                acc = acc + 1;
            }
            Main::cleanup_sum.store(acc);
        }
        Main::sleeper_release.store(true);
        sleeper.join();
    }

    public static int32 main() {
        Thread joiner = new Thread(Main::joiner_worker);
        joiner.start();
        while (!Main::joiner_parked.load()) {
            Thread::sleep(1L);
        }
        Thread::sleep(15L);
        joiner.request_stop();
        joiner.join();
        Main::println("cleanup_sum:" + Main::cleanup_sum.load());
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["cleanup_sum:150"]);
}

#[test]
fn test_mutex_fast_handoff_no_false_positive_deadlock() {
    let source = r#"
public class Main {
    public static native void println(string text);
    public static Mutex<int32> mtx = new Mutex<int32>(0);
    public static Atomic<bool> stop_flag = new Atomic<bool>(false);

    public static void handoff_worker() {
        while (!Main::stop_flag.load()) {
            WriteLock<int32> g = Main::mtx.write_lock();
            g.set(g.get() + 1);
            g.unlock();
        }
    }

    public static int32 main() {
        Thread w1 = new Thread(Main::handoff_worker);
        Thread w2 = new Thread(Main::handoff_worker);
        w1.start();
        w2.start();
        for (int32 i = 0; i < 400; i = i + 1) {
            WriteLock<int32> g = Main::mtx.write_lock();
            g.set(g.get() + 1);
            g.unlock();
        }
        Main::stop_flag.store(true);
        w1.join();
        w2.join();
        WriteLock<int32> final_g = Main::mtx.write_lock();
        bool positive = final_g.get() >= 400;
        final_g.unlock();
        Main::println("handoff_ok:" + positive);
        return 0;
    }
}
"#;
    assert_parity_modes(source, 0, &["handoff_ok:true"]);
}

#[test]
fn test_negative_cannot_forge_lock_guards_from_user_code() {
    for ctor in [
        "WriteLock<int32> g = new WriteLock<int32>(m, true);",
        "ReadLock<int32> g = new ReadLock<int32>(m, true);",
    ] {
        let source = format!(
            r#"
public class Main {{
    public static int32 main() {{
        Mutex<int32> m = new Mutex<int32>(0);
        {ctor}
        return 0;
    }}
}}
"#
        );
        let options = CompilationOptions::new()
            .with_source("main.slx", source)
            .with_profile(BuildProfile::Debug);
        let mut context = CompilationContext::new(options);
        let res = CompilationPipeline::for_profile(BuildProfile::Debug).execute(&mut context);
        assert!(
            res.is_err(),
            "forging lock guard via `{ctor}` must be rejected by compiler"
        );
    }
}
