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
    char err_buf[256];
    memset(err_buf, 0, sizeof(err_buf));
    SolixVm* vm = solix_vm_new(&opts, err_buf, sizeof(err_buf));
    CHECK(vm != NULL);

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
    solix_compiler_free(compiler);
    printf("solix_embed_c11_tests passed\n");
    return 0;
}
