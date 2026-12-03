# 11. Native Extensions in Rust (`solix-ffi`)

> [!TIP]
> Build native shared libraries in Rust using `solix-ffi` and package them seamlessly with `solix build`. For full C-ABI tags, VM context accessors, and safe marshalers, see [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) and [Native Builders Spec](../spec/compilation/bundling/native_builders.md).

## Step 1: Scaffold a Project with a Rust Native Companion

```bash
solix new rust_plugin_demo --native rust
cd rust_plugin_demo
```

This creates `manifest.yaml`, `src/main.slx`, and `natives/rust_plugin_demo/` with a Cargo `cdylib` configured for `solix-ffi`.

## Step 2: Declare Native Methods in `src/main.slx`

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

## Step 3: Export the Symbol via `solix_export!` in Rust

Inside `natives/rust_plugin_demo/src/lib.rs`:

```rust
use solix_ffi::{SolixCValue, solix_export};
use std::ffi::c_void;

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn native_add_numbers(
    _vm_ctx: *mut c_void,
    arguments: *const SolixCValue,
    arg_count: u32,
    _out_err: *mut SolixCValue,
) -> SolixCValue {
    if arg_count < 2 || arguments.is_null() {
        return SolixCValue::from_i32(0);
    }
    let left_val = unsafe { (*arguments.add(0)).as_i32() };
    let right_val = unsafe { (*arguments.add(1)).as_i32() };
    SolixCValue::from_i32(left_val + right_val)
}

solix_export! {
    "MathBridge::add_numbers" => native_add_numbers,
}
```

## Step 4: Build & Execute

```bash
solix build
solix run package build/release/rust_plugin_demo.slxp
```

---

## Next & Further Reading
- Next Tutorial: [Native Extensions in C](12_native_c.md)
- Deep Reference: [Rust FFI SDK Spec](../spec/runtime/ffi/rust_sdk.md) · [ABI Contract](../spec/runtime/ffi/abi_contract.md) · [Native Builders Spec](../spec/compilation/bundling/native_builders.md)
