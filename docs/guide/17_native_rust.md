# 17. Native Extensions in Rust (`solix-ffi`)

> [!TIP]
> Build native shared libraries in Rust using `solix-ffi` and package them automatically with `solix build`. For full `SolixCValue` tags, VM context helpers, and error propagation, see the [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) and [ABI Contract](../spec/runtime/ffi/abi_contract.md).

## 1. Scaffold a Rust Native Extension

```bash
solix new rust_plugin_demo --native rust
cd rust_plugin_demo
```

This creates `manifest.yaml`, `src/main.slx`, and a dual-mode Cargo `cdylib` crate under `natives/rust_plugin_demo_bridge/` with `solix-ffi` gated behind `#[cfg(feature = "solix-native")]`, so pure Rust unit tests still run via `cargo test`.

## 2. Declare Native Methods in `src/main.slx`

```solix
package rust_plugin_demo;

import solix.io.Console;

public class MathBridge {
    native public static int32 add_numbers(int32 left_val, int32 right_val);
}

public class Main {
    public static int32 main() {
        int32 total = MathBridge::add_numbers(19, 23);
        Console::println("Rust native sum: " + total);
        return 0;
    }
}
```

## 3. Export via `solix_export!` in Rust

Check `arg_count` and null pointers before dereferencing arguments, and populate `out_error` when returning a failure to the VM:

```rust
pub fn add_numbers(left_val: i32, right_val: i32) -> i32 {
    left_val + right_val
}

#[cfg(feature = "solix-native")]
mod solix_bridge {
    use solix_ffi::{SolixCValue, solix_export};
    use std::ffi::c_void;

    #[unsafe(no_mangle)]
    pub unsafe extern "C-unwind" fn native_add_numbers(
        _vm_ctx: *mut c_void,
        arguments: *const SolixCValue,
        arg_count: u32,
        _out_error: *mut SolixCValue,
    ) -> SolixCValue {
        if arg_count < 2 || arguments.is_null() {
            return SolixCValue::from_i32(0);
        }
        let left_val = unsafe { (*arguments.add(0)).as_i32() };
        let right_val = unsafe { (*arguments.add(1)).as_i32() };
        SolixCValue::from_i32(super::add_numbers(left_val, right_val))
    }

    solix_export! {
        "MathBridge::add_numbers" => native_add_numbers,
    }
}
```

> [!NOTE]
> Native registrations are isolated **per loaded binary**, so two library versions can export the same native symbol name without colliding. Use `SolixVmContext` helpers (documented in [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md)) to allocate strings/arrays/objects, inspect fields, raise exceptions via `out_error`, or poll `is_stop_requested` during long-running native calls. For JIT-eligible unboxed native functions and intrinsics, see `solix_export_intrinsics!` and `AbiType`. You can also add a native bridge to an existing project via `solix new native <name> --lang rust`.

## 4. Configuring `natives:` & Cross-Compilation

In `manifest.yaml`, each profile's `natives:` map supports `path`, `profile` (`debug` / `release`), `platforms`, `flags`, `strategy` (`host`, `zigbuild`, `docker`, or `container`), `docker`, and `docker_image`. Pin built shared-library digests with root-level `native_library_checksums:`.

## 5. Build & Execute

```bash
solix build --profile release
solix run --profile release
```

---

## Next & Further Reading
- Next Tutorial: [18. Native Extensions in C & C++](18_native_c.md)
- Deep Reference: [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) · [ABI Contract](../spec/runtime/ffi/abi_contract.md) · [Native Builders Spec](../spec/compilation/bundling/native_builders.md) · [Cross Compilation](../spec/compilation/bundling/cross_compilation.md)
