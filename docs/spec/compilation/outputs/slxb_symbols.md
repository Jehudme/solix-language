# Content-Addressed Symbol & External Name Schema

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/symbols.rs`](../../../../crates/solix-common/src/bytecode/symbols.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Every function, class, static variable, operator overload, constructor, destructor, and closure emitted into an `.slxb` binary requires a canonical, unambiguous symbol string. Implemented in [`crates/solix-common/src/bytecode/symbols.rs`](../../../../crates/solix-common/src/bytecode/symbols.rs), this schema standardizes `::`-delimited package qualification, `@`-prefixed compiler-synthesized member names, and `<pkg>#<sha256_16>::<Symbol>` content-addressed external relocation descriptors.

Content-addressed symbol mangling prevents silent symbol collisions when a dependency graph links multiple packages—or multiple distinct builds of the same package name—whose internal or exported symbols would otherwise share identical `pkg::Symbol` paths. By embedding the first 16 lowercase hexadecimal characters of the target `.slxb` binary's SHA-256 digest directly into external relocation symbols, both the static linker and the runtime loader can distinguish symbols by exact binary content rather than package name alone.

> [!NOTE]
> The 16-character hash prefix is derived from `BinaryProgram::sha256_prefix_16`, whose full SHA-256 computation and caching behavior are specified in [`.slxb` Bytecode Container Format](slxb_format.md).

## Package Qualification & Root Inference

Canonical Solix bytecode symbols use `::` as the namespace and package separator, reserving `.` for source-level `package foo.bar;` headers and instance member access. `qualify_with_package` normalizes a `package_prefix` by trimming whitespace and replacing `.` with `::`. If `normalized_package` is empty, or if the symbol already carries a hashed `#<sha256_16>::` prefix, equals `normalized_package`, or starts with `<normalized_package>::`, the symbol is returned unchanged; if the symbol begins with the dotted prefix `<pkg>.`, that prefix is converted to `<normalized_package>::`; otherwise, `<normalized_package>::` is prepended.

When compiling or running standalone `.slx` source files without `--name` or a `manifest.yaml`, `infer_root_package_from_sources` derives a shared root package name by scanning each source file's leading `package ...;` header (skipping `//` line comments and `/* ... */` block comments) and computing the longest common segment prefix across all declared package paths, falling back to `fallback_stem` if no common non-empty prefix exists.

## `@`-Prefixed Synthetic Symbols

Compiler-synthesized routines and special class members use reserved `@`-prefixed leaf names so they can never collide with user-declared identifiers:

| Constant / Helper | Canonical Leaf Form | Purpose |
| :--- | :--- | :--- |
| `INIT_SYMBOL` | `@init` | Synthesized module static initializer executed during module loading. |
| `CTOR_SYMBOL` | `@ctor` | Class instance constructor routine. |
| `DTOR_SYMBOL` | `@dtor` | Class deterministic destructor (`~ClassName()`) routine. |
| `OP_PREFIX` / `op_member_name` | `@op_<token>` | Class operator overload (for example, `+` maps to `@op_+`). |
| `LAMBDA_PREFIX` / `lambda_member_name` | `@lambda_<id>` | Synthesized closure function with numeric identifier. |

Classification helpers (`is_init_symbol`, `is_ctor_symbol`, `is_dtor_symbol`, and `is_module_synthetic_symbol`) strip any trailing parameter signature `(...)` and `/<arity>` suffix via `strip_signature_and_arity`, normalize `.` to `::`, and inspect the final `::`-delimited leaf segment. `is_module_synthetic_symbol` returns `true` for `@init`, any leaf starting with `@lambda_`, or legacy `__static_init`-prefixed internal initializers.

## Content-Addressed External Mangling (`<pkg>#<sha256_16>::`)

External symbols referencing a compiled dependency `.slxb` are mangled with `mangle_external_symbol(package_name, sha256_16, symbol)`, where `sha256_16` is the 16-character hexadecimal prefix (`EXTERNAL_HASH_PREFIX_LEN = 16`) produced by `sha256_prefix_16`. If either `package_name` or `sha256_16` is empty, the input symbol is returned unmodified. Otherwise, `mangle_external_symbol` normalizes `package_name` (`pkg.sub` -> `pkg::sub`) and checks via `parse_hashed_symbol_prefix` whether the symbol already carries that exact `<pkg>#<sha256_16>::` prefix so mangling is idempotent.

When stripping an existing leading package prefix (`<pkg>::`, `<pkg>.`, or `<dot_pkg>::`) before prepending `<pkg>#<sha256_16>::`, `normalize_dot_path_before_parens` converts any remaining `.` characters before the first `(` or `<` into `::` while leaving type arguments and parameter lists untouched. Conversely, `parse_hashed_symbol_prefix` extracts `(package_name, sha256_16, remainder)` when `head` before the first `::` contains `#` followed by exactly 16 ASCII hex digits, and `strip_hashed_symbol_prefixes` removes all `#<16 hex digits>` tags inside a symbol or signature string, restoring clean `<pkg>::` paths for diagnostics and display.

> [!IMPORTANT]
> Because type signatures can contain nested generic arguments (`Map<string, List<int32>>`) and function pointer types (`int32(*)(int32, string)`), `split_signature_parameters` tracks both `<...>` angle-bracket depth and `(...)` parenthesis depth, splitting only on top-level commas where both depths are zero.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent category overview indexing all compiler output specifications.
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Defines `BinaryProgram::sha256_prefix_16` and the Sections 2, 4, and 5 tables that store qualified and mangled symbols.

### Used By / Referenced From
- [Outputs Index](README.md) — Indexes this symbol schema alongside the `.slxb` binary container format.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Parses `<pkg>#<sha256_16>::` relocation descriptors and synthetic `@init`/`@ctor`/`@dtor` symbols when linking modules.
- [External Symbol Mangler](../pipeline/emitter/external_mangler.md) — Applies `mangle_external_symbol` during bytecode emission for cross-package calls.
