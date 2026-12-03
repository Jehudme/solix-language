# 12. Native Extensions in C (`solix::ffi`)

> [!TIP]
> Author portable C11 shared-library plugins using the single-header [`solix_ffi.h`](../../ffi/c/include/solix_ffi.h) SDK (`solix::ffi` in CMake). For all 29 `solix_vm_*` helpers and checksum verification details, see [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md) and [Native Builders Spec](../spec/compilation/bundling/native_builders.md).

## Step 1: Scaffold a C Native Extension

```bash
solix new c_plugin_demo --native c
cd c_plugin_demo
```

This creates `manifest.yaml`, `src/main.slx`, and `natives/c_plugin_demo/CMakeLists.txt` linking `solix::ffi`.

## Step 2: Declare Native Methods in `src/main.slx`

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

## Step 3: Implement & Register in C

Inside your C source file (`natives/c_plugin_demo/src/plugin.c`):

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

SOLIX_EXPORT void solix_register_natives(
    void* collector_context,
    void (*register_fn)(void*, const char*, SolixNativeFunctionPtr)
) {
    register_fn(collector_context, "FastMath::multiply_i32", native_multiply_i32);
}
```

## Step 4: Build & Execute

```bash
solix build
solix run package build/release/c_plugin_demo.slxp
```

---

## Further Reading
- Complete C SDK Reference: [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md)
- Dual-Backend Native Build Rules: [Native Builders Spec](../spec/compilation/bundling/native_builders.md) · [Cross Compilation Spec](../spec/compilation/bundling/cross_compilation.md)
- Working Reference Project: [`examples/ffi_dual_backend`](../../examples/ffi_dual_backend/README.md)
