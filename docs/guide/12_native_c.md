# 12. Native Extensions in C (`solix::ffi`)

> [!TIP]
> Author portable C11 shared-library plugins using the single-header `solix_ffi.h` SDK (`solix::ffi` in CMake). For the complete `SolixVmContext` helper table and checksum verification rules, see the [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md) and [Native Builders Spec](../spec/compilation/bundling/native_builders.md).

## 1. Scaffold a C Native Extension

Passing `--native c` to `solix new` creates a Solix project paired with a CMake-based C11 shared-library subproject under `natives/`:

```bash
solix new c_plugin_demo --native c
cd c_plugin_demo
```

This generates `manifest.yaml`, `src/main.slx`, and `natives/c_plugin_demo_bridge/CMakeLists.txt` linking `solix::ffi` alongside `src/solix_bridge.c`. During `solix build`, the toolchain drives CMake automatically and bundles the resulting shared library into your `.slxp` package.

## 2. Declare Native Methods in `src/main.slx`

Declare each C-backed function inside a Solix class using the `native` modifier. The VM matches the qualified `"FastMath::multiply_i32"` symbol against the functions registered by your C library at load time:

```solix
package c_plugin_demo;

import solix.io.Console;

public class FastMath {
    native public static int32 multiply_i32(int32 left_val, int32 right_val);
}

public class Main {
    public static int32 main() {
        int32 product = FastMath::multiply_i32(6, 7);
        Console::println("C native product: " + product);
        return 0;
    }
}
```

## 3. Implement & Register in C

Inside `natives/c_plugin_demo_bridge/src/solix_bridge.c`, include `"solix_ffi.h"`, unpack arguments with `solix_cvalue_as_i32`, and return a tagged `SolixCValue` via `solix_cvalue_i32`. Registering your functions with `SOLIX_REGISTER_MODULE` (or `SOLIX_EXPORT_NATIVES_BEGIN()` / `SOLIX_EXPORT_NATIVE(...)` / `SOLIX_EXPORT_NATIVES_END()`) emits the `solix_register_natives` entry point with platform-appropriate symbol visibility:

```c
#include "solix_ffi.h"

static SolixCValue native_multiply_i32(
    void* raw_vm_context,
    const SolixCValue* arguments,
    uint32_t argument_count,
    SolixCValue* out_error
) {
    (void)raw_vm_context;
    (void)out_error;
    if (argument_count < 2U || arguments == NULL) {
        return solix_cvalue_i32(0);
    }
    int32_t left_val = solix_cvalue_as_i32(arguments[0]);
    int32_t right_val = solix_cvalue_as_i32(arguments[1]);
    return solix_cvalue_i32(left_val * right_val);
}

static const SolixNativeEntry C_PLUGIN_DEMO_NATIVE_ENTRIES[] = {
    {"FastMath::multiply_i32", native_multiply_i32},
};

SOLIX_REGISTER_MODULE(C_PLUGIN_DEMO_NATIVE_ENTRIES)
```

> [!NOTE]
> When targeting multiple architectures or operating systems, `solix build` can invoke CMake cross-compilation toolchains; see the [Cross Compilation Spec](../spec/compilation/bundling/cross_compilation.md) for target triples and sysroot configuration. Pure C-ABI native calls (`in_native_call && !in_vm_callback`) park safely during stop-the-world (STW) cycle collection, and `invoke_c_native` marshals up to 16 `SolixCValue` arguments on the stack without heap allocation.

## 4. Build & Execute

Build the C shared library and Solix package together, then execute the packaged binary:

```bash
solix build
solix run package build/release/c_plugin_demo.slxp
```

## Further Reading
- Complete C SDK Reference: [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md)
- Dual-Backend Native Build Rules: [Native Builders Spec](../spec/compilation/bundling/native_builders.md) · [Cross Compilation Spec](../spec/compilation/bundling/cross_compilation.md)
- Working Reference Project: `examples/ffi_dual_backend` in the repository root (see also [ABI Contract](../spec/runtime/ffi/abi_contract.md))
