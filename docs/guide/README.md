# Solix User Guides Index

> [!TIP]
> These guides are hands-on tutorials designed to get you productive quickly. For full grammars, flags, internal algorithms, or API contracts, follow the links into [Architectures](../architecture/README.md) and [Specifications](../spec/README.md).

The `docs/guide/` track provides a progressive, task-oriented onboarding path for new Solix developers. Each tutorial focuses on practical workflows and minimal, runnable examples—starting with toolchain installation and everyday CLI commands, moving through core language syntax and object-oriented patterns, and finishing with native FFI extensions in Rust and C.

To keep each lesson concise and approachable, these guides intentionally avoid duplicating formal EBNF grammars, exhaustive CLI flag matrices, bytecode layouts, or ABI internals. Whenever you are ready to inspect the exact rules behind a feature, follow the contextual links inside each guide into the [Architecture Monographs](../architecture/README.md) for system-wide explanations or the [Specifications Index](../spec/README.md) for normative contracts.

## Learning Path

| # | Guide | Focus | Deep Reference |
| :--- | :--- | :--- | :--- |
| 01 | [Installation](01_installation.md) | Install via installers or Cargo & verify with `solix --version` | [CLI Dispatcher](../spec/toolchain/cli/dispatcher.md) |
| 02 | [CLI Overview](02_cli_overview.md) | Everyday `solix` commands & starter flags | [Toolchain Architecture](../architecture/toolchain.md) |
| 03 | [Hello World Project](03_hello_world.md) | Step-by-step first Solix app | [New Command](../spec/toolchain/commands/new.md) |
| 04 | [Variables & Types](04_variables_and_types.md) | `const`, primitives, strings, tuples & arrays | [Language Types](../spec/language/types.md) |
| 05 | [Control Flow](05_control_flow.md) | `if`/`else`, `switch`, `for`, `while`, `do..while` | [Control Flow Spec](../spec/language/statements/control_flow/README.md) |
| 06 | [Classes & OOP](06_classes_and_oop.md) | Classes, inheritance, interfaces, enums & `::` vs `.` | [Declarations Spec](../spec/language/statements/declarations/README.md) |
| 07 | [Memory & ARC](07_memory_and_arc.md) | Deterministic RAII destructors & `weak` references | [Runtime Architecture](../architecture/runtime.md) |
| 08 | [Error Handling](08_error_handling.md) | `try`/`catch`/`finally`, `throw` & `assert` | [Runtime Unwinding](../spec/runtime/memory/unwinding.md) |
| 09 | [Functions & Lambdas](09_functions_and_lambdas.md) | Methods, function pointers & capture closures | [Lambdas Spec](../spec/language/expressions/lambda.md) |
| 10 | [Generics](10_generics.md) | Generic classes, methods & collections | [Generic Spec](../spec/language/statements/declarations/generic.md) |
| 11 | [Native Extensions in Rust](11_native_rust.md) | Authoring a native library with `solix-ffi` | [Rust FFI SDK](../spec/runtime/ffi/rust_sdk.md) |
| 12 | [Native Extensions in C](12_native_c.md) | Authoring a native library with `solix_ffi.h` | [C FFI SDK](../spec/runtime/ffi/c_sdk.md) |
| 13 | [Multithreading & Cancellation](13_multithreading.md) | `solix.core.Thread`, `start()` vs `run()`, RAII cleanup, and two-stage cancellation | [Runtime Traps](../spec/runtime/errors/runtime_traps.md) |
| 14 | [Attributes](attributes.md) | Built-in annotations, custom & generic attributes, `@Conditional`, and `@EntryPoint` reflection | [Attributes Spec](../spec/language/attributes/README.md) |

## Next & Further Reading
- [Master Documentation Hub](../README.md)
- [Architectures Index](../architecture/README.md)
- [Specifications Index](../spec/README.md)
