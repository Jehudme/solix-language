#include "solix_embed.h"

#include <iostream>

int main() {
    if (solix_embed_abi_version() != SOLIX_EMBED_ABI_VERSION) {
        std::cerr << "ABI version mismatch\n";
        return 1;
    }

    SolixCompiler* compiler = solix_compiler_new();
    if (!compiler) {
        return 1;
    }

    const char* src =
        "public class Main {\n"
        "    public static int main() {\n"
        "        return 123;\n"
        "    }\n"
        "}\n";

    uint8_t* bytes = nullptr;
    size_t len = 0;
    if (solix_compiler_compile_source(compiler, "cpp_test.slx", src, &bytes, &len) != SOLIX_EMBED_OK) {
        std::cerr << "Compile error: " << (solix_compiler_last_error(compiler) ? solix_compiler_last_error(compiler) : "") << "\n";
        solix_compiler_free(compiler);
        return 1;
    }

    SolixVmOptions opts = solix_vm_options_default();
    opts.jit_mode = 1; /* tiered */
    char err_buf[256] = {0};
    SolixVm* vm = solix_vm_new(&opts, err_buf, sizeof(err_buf));
    if (!vm) {
        solix_free_buffer(bytes, len);
        solix_compiler_free(compiler);
        return 1;
    }

    if (solix_vm_load_slxb(vm, bytes, len) != SOLIX_EMBED_OK) {
        solix_vm_free(vm);
        solix_free_buffer(bytes, len);
        solix_compiler_free(compiler);
        return 1;
    }

    SolixCValue result = solix_cvalue_null();
    if (solix_vm_run(vm, &result) != SOLIX_EMBED_OK || solix_cvalue_as_i32(result) != 123) {
        solix_vm_free(vm);
        solix_free_buffer(bytes, len);
        solix_compiler_free(compiler);
        return 1;
    }

    solix_vm_free(vm);
    solix_free_buffer(bytes, len);
    solix_compiler_free(compiler);
    std::cout << "solix_embed_cpp17_tests passed\n";
    return 0;
}
