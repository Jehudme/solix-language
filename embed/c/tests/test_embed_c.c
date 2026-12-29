#include "solix_embed.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(cond)                                                                                \
    do {                                                                                           \
        if (!(cond)) {                                                                             \
            fprintf(stderr, "CHECK FAILED at %s:%d: %s\n", __FILE__, __LINE__, #cond);             \
            return 1;                                                                              \
        }                                                                                          \
    } while (0)

static SolixCValue host_mul_add(
    void* vm_context,
    const SolixCValue* args,
    uint32_t arg_count,
    SolixCValue* out_error
) {
    (void)vm_context;
    if (arg_count != 2 || out_error == NULL) {
        return solix_cvalue_null();
    }
    int32_t lhs = solix_cvalue_as_i32(args[0]);
    int32_t rhs = solix_cvalue_as_i32(args[1]);
    return solix_cvalue_i32(lhs * 10 + rhs);
}

static SolixCValue host_step_add(
    void* vm_context,
    const SolixCValue* args,
    uint32_t arg_count,
    SolixCValue* out_error
) {
    (void)vm_context;
    if (arg_count != 2 || out_error == NULL) {
        return solix_cvalue_null();
    }
    return solix_cvalue_i32(solix_cvalue_as_i32(args[0]) + solix_cvalue_as_i32(args[1]));
}

static int test_managed_snapshot_restore(SolixCompiler* compiler) {
    const char* loop_src =
        "public class Host {\n"
        "    public static extern int step_add(int acc, int i);\n"
        "}\n"
        "public class Main {\n"
        "    public static int main() {\n"
        "        int acc = 0;\n"
        "        int i = 1;\n"
        "        while (i <= 20000) {\n"
        "            acc = Host::step_add(acc, 1);\n"
        "            i = i + 1;\n"
        "        }\n"
        "        return acc;\n"
        "    }\n"
        "}\n";

    uint8_t* slxb_bytes = NULL;
    size_t slxb_len = 0;
    CHECK(solix_compiler_compile_source(compiler, "snap_loop.slx", loop_src, &slxb_bytes, &slxb_len) == SOLIX_EMBED_OK);
    CHECK(slxb_bytes != NULL && slxb_len > 0);

    SolixVmOptions opts = solix_vm_options_default();
    opts.controllable = 1;
    opts.rate_limit = 50000; /* slow enough to reliably pause mid-loop */
    opts.entry_thread_mode = 1; /* os thread mode or direct host loop */
    opts.thread_mode = 1;       /* single-threaded OS mode */
    opts.entry_thread_mode = 2; /* fiber entry runs directly on managed thread when thread_mode=1 */

    char err_buf[256];
    memset(err_buf, 0, sizeof(err_buf));
    SolixManagedRuntime* rt1 = solix_managed_new(&opts, slxb_bytes, slxb_len, err_buf, sizeof(err_buf));
    CHECK(rt1 != NULL);
    CHECK(solix_managed_register_native(rt1, "Host::step_add", host_step_add) == SOLIX_EMBED_OK);

    /* Negative: cannot snapshot Idle (non-paused) runtime */
    uint8_t* snap_bytes = NULL;
    size_t snap_len = 0;
    CHECK(solix_managed_snapshot(rt1, &snap_bytes, &snap_len) == SOLIX_EMBED_ERR_RUNTIME);
    CHECK(solix_managed_last_error(rt1) != NULL);

    SolixController* ctrl1 = solix_managed_controller(rt1);
    CHECK(ctrl1 != NULL);
    CHECK(solix_controller_is_enabled(ctrl1));

    CHECK(solix_managed_start(rt1) == SOLIX_EMBED_OK);

    /* Wait briefly for execution to advance mid-loop, then pause */
    uint64_t exec_before = 0;
    for (int tries = 0; tries < 200; ++tries) {
        exec_before = solix_controller_executed_instructions(ctrl1);
        if (exec_before > 0) {
            break;
        }
        /* spin briefly */
        for (volatile int s = 0; s < 50000; ++s) {}
    }
    bool paused = false;
    CHECK(solix_controller_pause_timeout_ms(ctrl1, 5000, &paused) == SOLIX_EMBED_OK);
    CHECK(paused);
    CHECK(solix_controller_state(ctrl1) == SOLIX_LIFECYCLE_PAUSED);

    /* Capture snapshot while paused */
    CHECK(solix_managed_snapshot(rt1, &snap_bytes, &snap_len) == SOLIX_EMBED_OK);
    CHECK(snap_bytes != NULL && snap_len > 56);
    CHECK(memcmp(snap_bytes, "SLXSNAP\0", 8) == 0);

    uint64_t snap_exec = solix_controller_executed_instructions(ctrl1);

    /* Stop & destroy original runtime completely */
    bool stopped = false;
    CHECK(solix_managed_stop_ms(rt1, 5000, &stopped) == SOLIX_EMBED_OK);
    CHECK(stopped);
    solix_controller_free(ctrl1);
    solix_managed_free(rt1);

    /* Negative: corrupt checksum */
    uint8_t* corrupt = (uint8_t*)malloc(snap_len);
    CHECK(corrupt != NULL);
    memcpy(corrupt, snap_bytes, snap_len);
    corrupt[snap_len - 1] ^= 0xFF;
    memset(err_buf, 0, sizeof(err_buf));
    CHECK(solix_managed_restore(corrupt, snap_len, err_buf, sizeof(err_buf)) == NULL);
    CHECK(strstr(err_buf, "checksum") != NULL);

    /* Negative: wrong version */
    memcpy(corrupt, snap_bytes, snap_len);
    corrupt[8] = 99;
    memset(err_buf, 0, sizeof(err_buf));
    CHECK(solix_managed_restore(corrupt, snap_len, err_buf, sizeof(err_buf)) == NULL);
    CHECK(strstr(err_buf, "version") != NULL);

    /* Negative: truncated */
    memset(err_buf, 0, sizeof(err_buf));
    CHECK(solix_managed_restore(snap_bytes, 16, err_buf, sizeof(err_buf)) == NULL);
    free(corrupt);

    /* Restore into a brand-new runtime */
    memset(err_buf, 0, sizeof(err_buf));
    SolixManagedRuntime* rt2 = solix_managed_restore(snap_bytes, snap_len, err_buf, sizeof(err_buf));
    if (rt2 == NULL) {
        fprintf(stderr, "solix_managed_restore failed: %s\n", err_buf);
        solix_managed_snapshot_free(snap_bytes, snap_len);
        solix_free_buffer(slxb_bytes, slxb_len);
        return 1;
    }

    SolixController* ctrl2 = solix_managed_controller(rt2);
    CHECK(ctrl2 != NULL);
    CHECK(solix_controller_state(ctrl2) == SOLIX_LIFECYCLE_PAUSED);
    CHECK(solix_controller_executed_instructions(ctrl2) == snap_exec);

    /* Re-register native callback before resuming, and lift rate limit so it finishes fast */
    CHECK(solix_managed_register_native(rt2, "Host::step_add", host_step_add) == SOLIX_EMBED_OK);
    solix_controller_set_rate_limit(ctrl2, 0);

    /* Start restored worker thread, resume, and wait for completion */
    CHECK(solix_managed_start(rt2) == SOLIX_EMBED_OK);
    solix_controller_resume(ctrl2);

    SolixCValue final_val = solix_cvalue_null();
    CHECK(solix_managed_wait(rt2, &final_val) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(final_val) == 20000);

    solix_controller_free(ctrl2);
    solix_managed_free(rt2);
    solix_managed_snapshot_free(snap_bytes, snap_len);
    solix_free_buffer(slxb_bytes, slxb_len);
    return 0;
}

static size_t test_pause_cb(
    void* user_data,
    uint64_t thread_id,
    uint32_t call_depth,
    uint8_t* out_payload,
    size_t out_cap
) {
    (void)user_data;
    (void)thread_id;
    (void)call_depth;
    const char* msg = "c11_pause";
    size_t len = strlen(msg);
    if (out_cap >= len) {
        memcpy(out_payload, msg, len);
    }
    return len;
}

static SolixCValue test_resume_cb(
    void* user_data,
    uint64_t thread_id,
    uint32_t call_depth,
    const uint8_t* payload,
    size_t payload_len,
    SolixCValue* out_error
) {
    (void)user_data;
    (void)thread_id;
    (void)call_depth;
    (void)payload;
    (void)payload_len;
    (void)out_error;
    return solix_cvalue_i32(42);
}

static int test_managed_suspendable_and_payloads(SolixCompiler* compiler) {
    const char* src =
        "public class Host {\n"
        "    public static extern int mul_add(int a, int b);\n"
        "}\n"
        "public class Main {\n"
        "    public static int main() {\n"
        "        return Host::mul_add(4, 2);\n"
        "    }\n"
        "}\n";
    uint8_t* slxb_bytes = NULL;
    size_t slxb_len = 0;
    CHECK(solix_compiler_compile_source(compiler, "suspend_test.slx", src, &slxb_bytes, &slxb_len) == SOLIX_EMBED_OK);

    SolixVmOptions opts = solix_vm_options_default();
    opts.controllable = 1;
    opts.rate_limit = 50000;
    char err_buf[256];
    memset(err_buf, 0, sizeof(err_buf));

    SolixManagedRuntime* rt = solix_managed_new(&opts, slxb_bytes, slxb_len, err_buf, sizeof(err_buf));
    CHECK(rt != NULL);
    CHECK(solix_managed_register_native_suspendable(
        rt,
        "Host::mul_add",
        host_mul_add,
        test_pause_cb,
        test_resume_cb,
        NULL
    ) == SOLIX_EMBED_OK);

    CHECK(solix_managed_start(rt) == SOLIX_EMBED_OK);
    SolixCValue result = solix_cvalue_null();
    CHECK(solix_managed_wait(rt, &result) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(result) == 42);
    solix_managed_free(rt);

    /* Test snapshot + restore + set/take native payload round-trip */
    const char* loop_src =
        "public class Main {\n"
        "    public static int main() {\n"
        "        int acc = 0;\n"
        "        for (int i = 1; i <= 200; i = i + 1) { acc = acc + i; }\n"
        "        return acc;\n"
        "    }\n"
        "}\n";
    uint8_t* loop_bytes = NULL;
    size_t loop_len = 0;
    CHECK(solix_compiler_compile_source(compiler, "loop_payload.slx", loop_src, &loop_bytes, &loop_len) == SOLIX_EMBED_OK);
    SolixManagedRuntime* rt_loop = solix_managed_new(&opts, loop_bytes, loop_len, err_buf, sizeof(err_buf));
    CHECK(rt_loop != NULL);
    SolixController* ctrl = solix_managed_controller(rt_loop);
    CHECK(ctrl != NULL);
    CHECK(solix_managed_start(rt_loop) == SOLIX_EMBED_OK);
    bool paused = false;
    CHECK(solix_controller_pause_timeout_ms(ctrl, 5000, &paused) == SOLIX_EMBED_OK);
    CHECK(paused);
    uint8_t* snap = NULL;
    size_t snap_len = 0;
    CHECK(solix_managed_snapshot(rt_loop, &snap, &snap_len) == SOLIX_EMBED_OK);
    solix_controller_stop(ctrl);
    solix_controller_free(ctrl);
    solix_managed_free(rt_loop);

    SolixManagedRuntime* restored = solix_managed_restore(snap, snap_len, err_buf, sizeof(err_buf));
    CHECK(restored != NULL);
    const uint8_t payload[] = { 'o', 'k', '!' };
    CHECK(solix_managed_set_native_payload(restored, 7, 2, payload, sizeof(payload)) == SOLIX_EMBED_OK);
    uint8_t* taken = NULL;
    size_t taken_len = 0;
    CHECK(solix_managed_take_native_payload(restored, 7, 2, &taken, &taken_len) == SOLIX_EMBED_OK);
    CHECK(taken != NULL && taken_len == sizeof(payload));
    CHECK(memcmp(taken, payload, sizeof(payload)) == 0);
    solix_free_buffer(taken, taken_len);

    SolixController* rctrl = solix_managed_controller(restored);
    solix_controller_set_rate_limit(rctrl, 0);
    CHECK(solix_managed_start(restored) == SOLIX_EMBED_OK);
    solix_controller_resume(rctrl);
    SolixCValue loop_res = solix_cvalue_null();
    CHECK(solix_managed_wait(restored, &loop_res) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(loop_res) == 20100);
    solix_controller_free(rctrl);
    solix_managed_free(restored);
    solix_managed_snapshot_free(snap, snap_len);
    solix_free_buffer(loop_bytes, loop_len);
    solix_free_buffer(slxb_bytes, slxb_len);
    return 0;
}

int main(void) {
    CHECK(solix_embed_abi_version() == SOLIX_EMBED_ABI_VERSION);

    SolixCompiler* compiler = solix_compiler_new();
    CHECK(compiler != NULL);

    const char* valid_src =
        "public class Host {\n"
        "    public static extern int mul_add(int a, int b);\n"
        "}\n"
        "public class Main {\n"
        "    public static int compute(int x, int y) {\n"
        "        return Host::mul_add(x, y);\n"
        "    }\n"
        "    public static int main() {\n"
        "        return Host::mul_add(4, 2);\n"
        "    }\n"
        "}\n";

    uint8_t* slxb_bytes = NULL;
    size_t slxb_len = 0;
    int32_t rc = solix_compiler_compile_source(compiler, "embed_test.slx", valid_src, &slxb_bytes, &slxb_len);
    CHECK(rc == SOLIX_EMBED_OK);
    CHECK(slxb_bytes != NULL && slxb_len > 0);

    SolixVmOptions opts = solix_vm_options_default();
    CHECK(opts.disable_verify_checksums == 0);
    char err_buf[256];
    memset(err_buf, 0, sizeof(err_buf));
    SolixVm* vm = solix_vm_new(&opts, err_buf, sizeof(err_buf));
    CHECK(vm != NULL);

    /* Opt-out flag accepted without changing ABI version or struct layout */
    SolixVmOptions no_verify_opts = solix_vm_options_default();
    no_verify_opts.disable_verify_checksums = 1;
    SolixVm* no_verify_vm = solix_vm_new(&no_verify_opts, err_buf, sizeof(err_buf));
    CHECK(no_verify_vm != NULL);
    CHECK(solix_vm_register_native(no_verify_vm, "Host::mul_add", host_mul_add) == SOLIX_EMBED_OK);
    CHECK(solix_vm_load_slxb(no_verify_vm, slxb_bytes, slxb_len) == SOLIX_EMBED_OK);
    SolixCValue no_verify_res = solix_cvalue_null();
    CHECK(solix_vm_run(no_verify_vm, &no_verify_res) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(no_verify_res) == 42);
    solix_vm_free(no_verify_vm);

    CHECK(solix_vm_register_native(vm, "Host::mul_add", host_mul_add) == SOLIX_EMBED_OK);
    CHECK(solix_vm_load_slxb(vm, slxb_bytes, slxb_len) == SOLIX_EMBED_OK);

    SolixCValue run_res = solix_cvalue_null();
    CHECK(solix_vm_run(vm, &run_res) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(run_res) == 42);

    SolixCValue invoke_args[2] = { solix_cvalue_i32(7), solix_cvalue_i32(5) };
    SolixCValue invoke_res = solix_cvalue_null();
    CHECK(solix_vm_invoke(vm, "Main::compute", invoke_args, 2, &invoke_res) == SOLIX_EMBED_OK);
    CHECK(solix_cvalue_as_i32(invoke_res) == 75);

    /* Negative: invoke missing symbol returns runtime error */
    CHECK(solix_vm_invoke(vm, "Main::does_not_exist", NULL, 0, &invoke_res) == SOLIX_EMBED_ERR_RUNTIME);
    CHECK(solix_vm_last_error(vm) != NULL);

    /* Negative: compile syntax error returns compile error + diagnostic */
    uint8_t* bad_bytes = NULL;
    size_t bad_len = 0;
    int32_t bad_rc = solix_compiler_compile_source(
        compiler,
        "broken.slx",
        "public class Broken { public static int main( { return 1; } }",
        &bad_bytes,
        &bad_len
    );
    CHECK(bad_rc == SOLIX_EMBED_ERR_COMPILE);
    CHECK(solix_compiler_last_error(compiler) != NULL);

    solix_vm_free(vm);
    solix_free_buffer(slxb_bytes, slxb_len);

    if (test_managed_snapshot_restore(compiler) != 0) {
        solix_compiler_free(compiler);
        return 1;
    }
    if (test_managed_suspendable_and_payloads(compiler) != 0) {
        solix_compiler_free(compiler);
        return 1;
    }

    solix_compiler_free(compiler);
    printf("solix_embed_c11_tests passed\n");
    return 0;
}
