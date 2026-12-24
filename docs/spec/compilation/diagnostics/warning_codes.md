# Compiler Warning Diagnostics (`W01xx`–`W05xx`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/diagnostics/warning.rs`](../../../../crates/solix-compilation/src/diagnostics/warning.rs), [`crates/solix-compilation/src/phases/binder/warnings.rs`](../../../../crates/solix-compilation/src/phases/binder/warnings.rs), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs), [`crates/solix-common/src/logging.rs`](../../../../crates/solix-common/src/logging.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

Solix emits structured, non-fatal `miette::Severity::Warning` diagnostics via `CompilationWarning` (`LocatedWarning`) stored on `CompilationContext::warnings`. Warnings never abort compilation unless `--deny-warnings` (or `deny_warnings: true` in `manifest.yaml`) is enabled.

Structured compiler and runtime telemetry uses the `tracing` crate filtered by `LogLevel` (`off`, `error`, `warn`, `info`, `debug`, `trace`) and routed through `LogOutput` (`console` by default, or `File(path)`). Both options are configurable via `CompilationOptions`, `manifest.yaml` profile fields (`log_level`, `log_output` / `log_file`, `deny_warnings`), and CLI flags (`--log-level`, `--log-file`, `--deny-warnings`).

## Warning Catalog

### `W01xx` — Unused Code & Dead Declarations

| Code | Alias | Trigger |
| :--- | :--- | :--- |
| `W0100` | `unused_variable` | Local variable declared but never read (ignores `_`-prefixed names). |
| `W0101` | `unused_parameter` | Function/method parameter never read (ignores `_`-prefixed names). |
| `W0102` | `unused_import` | `import` statement never referenced in the file. |
| `W0103` | `unused_private_field` | `private` class field never read. |
| `W0104` | `unused_private_method` | `private` method never called. |
| `W0105` | `dead_code` | Unreachable statement after `return`, `throw`, `break`, or `continue`. |
| `W0106` | `unused_return_value` | Non-`void` call result discarded. |
| `W0107` | `duplicate_import` | Same package or symbol imported more than once in a file. |

### `W02xx` — Correctness & Suspicious Patterns

| Code | Alias | Trigger |
| :--- | :--- | :--- |
| `W0201` | `self_assignment` | Assigning a target directly to itself. |
| `W0202` | `constant_condition` | `if (true)`, `if (false)`, or `while (false)`. |
| `W0203` | `missing_override` | Subclass method hides a base `virtual` method without `override`. |
| `W0204` | `narrowing_conversion` | Cast that narrows width or converts float to integer. |
| `W0205` | `empty_catch` | Empty `catch` block silently swallowing exceptions. |
| `W0206` | `empty_statement` | Standalone empty `;` statement. |
| `W0207` | `redundant_cast` | Casting an expression to its existing type. |
| `W0208` | `integer_division_to_float` | Integer division converted to `float32`/`float64`. |
| `W0209` | `unreachable_catch` | `catch` clause shadowed by an earlier broader exception type. |

### `W03xx` — Performance Hints

| Code | Alias | Trigger |
| :--- | :--- | :--- |
| `W0300` | `string_concat_in_loop` | Repeated `string + ...` concatenation inside a loop. |
| `W0301` | `alloc_in_loop` | `new Class(...)` or `new T[n]` inside a loop. |
| `W0302` | `virtual_call_in_loop` | Virtual method dispatch inside a loop. |
| `W0303` | `large_inline` | `inline` body exceeds size threshold. |
| `W0304` | `inline_ignored` | `inline` modifier could not be applied. |
| `W0305` | `closure_in_loop` | Lambda closure allocation inside a loop. |
| `W0306` | `high_register_pressure` | Function frame uses `>= 96` registers. |
| `W0307` | `potential_arc_cycle` | Strong cyclic reference between classes without `weak`. |
| `W0309` | `large_class_layout` | Class instance layout exceeds `256` bytes. |
| `W0310` | `exception_as_control_flow` | `try`/`catch` wrapping a loop body. |
| `W0311` | `constant_pool_pressure` | Constant pool utilization reaches `>= 80%` of `65,535`. |
| `W0312` | `deep_inheritance` | Class inheritance chain depth exceeds `6`. |
| `W0313` | `excessive_parameters` | Callable declares more than `8` parameters. |
| `W0314` | `non_tail_recursion` | Recursive call in non-tail position. |

### `W04xx` — Object, Memory & Concurrency Lifecycle Hints

| Code | Alias | Trigger |
| :--- | :--- | :--- |
| `W0400` | `non_trivial_destructor_overhead` | Empty `~ClassName()` destructor forcing teardown dispatch. |
| `W0401` | `weak_field_unused_or_redundant` | `weak` field declared on an acyclic class. |
| `W0403` | `thread_handle_not_joined` | Local `Thread` started without `join()`/`detach()` in scope. |
| `W0404` | `static_ref_lifetime` | Mutable `static` reference field retained until VM shutdown. |
| `W0405` | `throwing_in_destructor` | `throw` inside `~ClassName()`. |
| `W0406` | `heavy_module_init` | Complex static initializer executing during module `@init`. |
| `W0409` | `cyclic_static_order_risk` | Static field initializer referencing another class's static field. |

### `W05xx` — Attribute Diagnostics & Implicit Narrowing

| Code | Alias | Trigger |
| :--- | :--- | :--- |
| `W0500` | `deprecated_usage` | Reference to a declaration annotated with `@Deprecated`. |
| `W0501` | `unused_must_use_result` | Return value of a callable or type annotated with `@MustUse` is discarded. |
| `W0502` | `experimental_usage` | Reference to a declaration annotated with `@Experimental`. |
| `W0503` | `implicit_narrowing_conversion` | Implicit conversion between distinct numeric types that may lose range, sign, or precision without an explicit `cast`. |

### Suppression via `@Suppress` and `@Generated`

Declarations annotated with `@Suppress(["Wxxxx"])` (or `@Suppress(["all"])`) suppress matching warnings on themselves and their enclosed items. Declarations annotated with `@Generated` suppress `W01xx`–`W05xx` style/unused/diagnostic warnings emitted inside generated code.

## Structured `tracing` Log Configuration

| Setting | `manifest.yaml` Key | CLI Flag | Default |
| :--- | :--- | :--- | :--- |
| Log verbosity | `profiles.<name>.log_level` | `--log-level <level>` | `warn` |
| Output sink | `profiles.<name>.log_output` (alias `log_file`) | `--log-file <path>` | `console` (`stderr`) |
| Treat warnings as errors | `profiles.<name>.deny_warnings` | `--deny-warnings` | `false` |

Environment fallback: `SOLIX_LOG` overrides the manifest profile default when no CLI `--log-level` flag is passed.

---

## References

### Uses / Redirects To
- [Diagnostics Index](README.md) — Indexes all compiler error and warning categories.
- [Diagnostic Format](diagnostic_format.md) — Defines `CompilationDiagnostic` and `miette` span mapping.

### Used By / Referenced From
- [Diagnostics Index](README.md) — Links `W01xx`–`W05xx` warnings alongside `E0xxx` errors.
