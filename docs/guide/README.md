# Solix User Guides Index

> [!TIP]
> These guides are hands-on tutorials designed to get you productive quickly. For full grammars, flags, internal algorithms, or API contracts, follow the links into [Architectures](../architecture/README.md) and [Specifications](../spec/README.md).

## Learning Path

| # | Guide | Focus | Deep Reference |
| :--- | :--- | :--- | :--- |
| 01 | [Installation](01_installation.md) | Install via installers or Cargo & verify with `solix --version` | [CLI Dispatcher](../spec/toolchain/cli/dispatcher.md) |
| 02 | [CLI Overview](02_cli_overview.md) | Everyday `solix` commands & starter flags | [Toolchain Architecture](../architecture/toolchain.md) |
| 03 | [Hello World Project](03_hello_world.md) | Step-by-step first Solix app | [Solixlib Console](../spec/solixlib/io/console.md) |
| 04 | [Variables & Types](04_variables_and_types.md) | `const`, primitives, strings, tuples & arrays | [Language Types](../spec/language/types.md) |
| 05 | [Control Flow](05_control_flow.md) | `if`/`else`, `switch`, `for`, `while`, `do..while` | [Control Flow Spec](../spec/language/statements/control_flow/README.md) |
| 06 | [Classes & OOP](06_classes_and_oop.md) | Classes, inheritance, interfaces, enums & `::` vs `.` | [Declarations Spec](../spec/language/statements/declarations/README.md) |
| 07 | [Memory & ARC](07_memory_and_arc.md) | Deterministic RAII destructors & `weak` references | [Runtime Architecture](../architecture/runtime.md) |
| 08 | [Error Handling](08_error_handling.md) | `try`/`catch`/`finally`, `throw` & `assert` | [Runtime Unwinding](../spec/runtime/memory/unwinding.md) |
| 09 | [Functions & Lambdas](09_functions_and_lambdas.md) | Methods, function pointers & capture closures | [Lambdas Spec](../spec/language/expressions/lambda.md) |
| 10 | [Generics](10_generics.md) | Generic classes, methods & collections | [Generic Spec](../spec/language/statements/declarations/generic.md) |
| 11 | [Native Extensions in Rust](11_native_rust.md) | Authoring a native library with `solix-ffi` | [Rust FFI SDK](../spec/runtime/ffi/rust_sdk.md) |
| 12 | [Native Extensions in C](12_native_c.md) | Authoring a native library with `solix_ffi.h` | [C FFI SDK](../spec/runtime/ffi/c_sdk.md) |

## Further Navigation
- [Master Documentation Hub](../README.md)
- [Architectures Index](../architecture/README.md)
