# 18. Native Extensions in C & C++ (`solix::ffi`)

> [!TIP]
> Author portable C11 or C++17 shared-library plugins using the single-header `solix_ffi.h` SDK (`solix::ffi` in CMake). For the full `SolixVmContext` function table, `*_by_index` field accessors, and checksum verification rules, see the [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md).

## 1. Scaffold a C or C++ Native Extension

Pass `--native c` (for C11) or `--native cpp` (for C++17) to `solix new`:

```bash
solix new c_plugin_demo --native c
cd c_plugin_demo
```

This creates `manifest.yaml`, `src/main.slx`, and a CMake subproject under `natives/c_plugin_demo_bridge/` linked against `solix::ffi`. During `solix build`, Solix invokes CMake automatically and bundles the compiled shared library into your `.slxp` package.

## 2. Declare Native Methods in `src/main.slx`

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

Include `"solix_ffi.h"`, validate `argument_count` and `arguments`, unpack with `solix_cvalue_as_*`, return via `solix_cvalue_*`, and register your entries with `SOLIX_REGISTER_MODULE`:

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
    {"FastMath::multiply_i32", native_multiply_i32, NULL, NULL, 0U, 0U, 0U},
};

SOLIX_REGISTER_MODULE(C_PLUGIN_DEMO_NATIVE_ENTRIES)
```

> [!NOTE]
> When working with strings, byte arrays, or object fields across C/C++, use `solix_vm_context_from_ptr` and the explicit `SolixVmContext` helpers (`*_by_index` field accessors, `solix_vm_read_string_alloc`, `solix_vm_set_error`, and `is_stop_requested`) documented in [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md). For unboxed JIT ABI entries and intrinsics, use `SOLIX_EXPORT_NATIVES_BEGIN` / `SOLIX_EXPORT_NATIVE_ABI` / `SOLIX_EXPORT_JIT_INTRINSICS_*`. You can also add a C/C++ bridge to an existing project with `solix new native <name> --lang c|cpp`. Pure C-ABI calls park safely during stop-the-world cycle collection.

## 4. Configuring `natives:` & Running

Use `manifest.yaml` `profiles.<name>.natives:` to configure `path`, `profile`, `platforms`, `flags`, `strategy` (`host`, `zigbuild`, `docker`, or `container`), and `docker: false` when building directly against host libraries (for example Raylib/X11).

```bash
solix build --profile release
solix run --profile release
```

---

## Next & Further Reading
- Guide Index: [Solix User Guides](README.md)
- Deep Reference: [C/C++ FFI SDK Spec](../spec/runtime/ffi/c_sdk.md) · [Native Builders Spec](../spec/compilation/bundling/native_builders.md) · [Cross Compilation](../spec/compilation/bundling/cross_compilation.md) · [ABI Contract](../spec/runtime/ffi/abi_contract.md)
