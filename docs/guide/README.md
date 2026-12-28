# Solix User Guides Index

> [!TIP]
> These 18 guides are ordered step-by-step hands-on tutorials. For formal grammars, exhaustive CLI flags, bytecode encodings, and internal contracts, follow the links into [Architectures](../architecture/README.md) and [Specifications](../spec/README.md).

**Recommended Tracks:**
- **Getting Started:** `01`–`06` (install, first app, CLI, `manifest.yaml`, types, control flow)
- **Core Language & Workflows:** `07`–`15` (functions/lambdas, OOP & operators, generics, errors, ARC, attributes, stdlib, testing, dependencies)
- **Concurrency & Native FFI:** `16`–`18` (multithreading, Rust FFI, C/C++ FFI)

## Complete Learning Path

| # | Guide | Focus | Deep Reference |
| :--- | :--- | :--- | :--- |
| 01 | [01. Installation](01_installation.md) | Install via installers or Cargo, verify `solix --version` | [CLI Dispatcher](../spec/toolchain/cli/dispatcher.md) |
| 02 | [02. Hello World Project](02_hello_world.md) | Scaffold, check, build, run & test your first project | [New Command](../spec/toolchain/commands/new.md) |
| 03 | [03. CLI Overview](03_cli_overview.md) | Everyday `solix` commands, key flags & IDE setup | [Toolchain Architecture](../architecture/toolchain.md) |
| 04 | [04. Projects, Packages & Manifest](04_projects_and_manifest.md) | Layout, `package`/`import`, visibility & strict `manifest.yaml` | [Manifest Schema](../spec/compilation/project_config/manifest_schema.md) |
| 05 | [05. Variables & Types](05_variables_and_types.md) | Primitives, arrays, tuples, `alias`, `default`/`sizeof` & `W0503` | [Language Types](../spec/language/types.md) |
| 06 | [06. Control Flow](06_control_flow.md) | `if`/`else`, ternary, `switch`, loops & `instanceof` | [Control Flow Spec](../spec/language/statements/control_flow/README.md) |
| 07 | [07. Functions, Function Pointers & Lambdas](07_functions_and_lambdas.md) | Methods, function pointers, stateless lambdas & closures | [Lambdas Spec](../spec/language/expressions/lambda.md) |
| 08 | [08. Classes & Object-Oriented Programming](08_classes_and_oop.md) | Classes, inheritance, interfaces, enums & operator overloading | [Declarations Spec](../spec/language/statements/declarations/README.md) |
| 09 | [09. Generics](09_generics.md) | Monomorphization, `: Bound` constraints & prelude markers | [Generic Spec](../spec/language/statements/declarations/generic.md) |
| 10 | [10. Error Handling](10_error_handling.md) | `try`/`catch`/`finally`, `throw`, `assert` & `E0329` | [Runtime Unwinding](../spec/runtime/memory/unwinding.md) |
| 11 | [11. Memory Management & ARC](11_memory_and_arc.md) | Deterministic destructors, `weak` refs & cycle collector | [Runtime Architecture](../architecture/runtime.md) |
| 12 | [12. Attributes](12_attributes.md) | Built-ins, custom/generic attributes, `@Conditional` & blocks | [Attributes Spec](../spec/language/attributes/README.md) |
| 13 | [13. Standard Library Essentials](13_stdlib_essentials.md) | `solix-standart` collections, `Optional`/`Result`, I/O & JSON | [`solix-standart`](https://github.com/Jehudme/solix-standart) |
| 14 | [14. Testing](14_testing.md) | `solix test`, `solix-test` suites, `@Test` & entrypoints | [Test Command](../spec/toolchain/commands/test.md) |
| 15 | [15. Packaging & Dependencies](15_packaging_and_deps.md) | Local store, `path:`/`github:`, `solix.lock` & visibility | [Install Command](../spec/toolchain/commands/install.md) |
| 16 | [16. Multithreading & Concurrency](16_multithreading.md) | `Thread`, cancellation, `Atomic`, `Mutex` & `solix.sync` | [Runtime Traps](../spec/runtime/errors/runtime_traps.md) |
| 17 | [17. Native Extensions in Rust](17_native_rust.md) | Authoring `solix-ffi` Rust `cdylib` plugins | [Rust FFI SDK](../spec/runtime/ffi/rust_sdk.md) |
| 18 | [18. Native Extensions in C & C++](18_native_c.md) | Authoring `solix_ffi.h` C11/C++17 plugins | [C FFI SDK](../spec/runtime/ffi/c_sdk.md) |
| 19 | [19. Package Documentation](19_package_docs.md) | Bundling `docs/` per profile & merged `solix wiki --pkg` portals | [Package Docs Spec](../spec/toolchain/tools/package_docs.md) |

## Next & Further Reading
- [Master Documentation Hub](../README.md)
- [Architectures Index](../architecture/README.md)
- [Specifications Index](../spec/README.md)
