# 11. Native Extensions in Rust (`solix-ffi`)

> [!TIP]
> Build high-performance native shared libraries in Rust using `solix-ffi` and package them automatically with `solix build`. For full C-ABI value tags, VM context accessors, and marshaling helpers, see the [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) and [Native Builders Spec](../spec/compilation/bundling/native_builders.md).

## 1. Scaffold a Project with a Rust Native Companion

Running `solix new` with `--native rust` generates a standard Solix application alongside a dual-mode Rust Cargo `cdylib` crate under `natives/`:

```bash
solix new rust_plugin_demo --native rust
cd rust_plugin_demo
```

This creates `manifest.yaml`, `src/main.slx`, and `natives/rust_plugin_demo_bridge/` configured with `solix-ffi` behind a `solix-native` Cargo feature. Keeping the FFI bridge behind `#[cfg(feature = "solix-native")]` lets you test your core Rust logic with `cargo test` while `solix build` automatically enables the feature when compiling the shared library for your `.slxp` package.

## 2. Declare Native Methods in `src/main.slx`

On the Solix side, mark each foreign method with `native` and omit its body. The compiler records the qualified symbol name (`"MathBridge::add_numbers"`) in the bytecode module so the VM can resolve it against the loaded native library at startup:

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

## 3. Export the Symbol via `solix_export!` in Rust

Inside `natives/rust_plugin_demo_bridge/src/lib.rs`, keep pure Rust logic outside the feature gate and place the FFI entry point inside `#[cfg(feature = "solix-native")]` so standalone `cargo test` compiles without `solix-ffi`. Each exported entry point receives the VM context pointer, a pointer to an array of 16-byte `SolixCValue` arguments, the argument count, and an `out_error` slot. Checking `arg_count` and `arguments.is_null()` before dereferencing ensures the native boundary never reads out of bounds, and `solix_export!` generates the `solix_register_natives` symbol expected by the Solix runtime:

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
> The 16-byte `SolixCValue` layout and error-propagation contract are shared across Rust and C backends; see the [ABI Contract](../spec/runtime/ffi/abi_contract.md) when passing strings, arrays, or raising Solix exceptions from native code.

## 4. Build & Execute

Compile both the Rust `cdylib` and the Solix bytecode into a single `.slxp` package, then run it in the VM:

```bash
solix build
solix run package build/release/rust_plugin_demo.slxp
```

## Next & Further Reading
- Next Tutorial: [Native Extensions in C](12_native_c.md)
- Deep Reference: [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) · [ABI Contract](../spec/runtime/ffi/abi_contract.md) · [Native Builders Spec](../spec/compilation/bundling/native_builders.md)
