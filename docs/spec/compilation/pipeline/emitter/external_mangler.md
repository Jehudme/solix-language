# Content-Addressed External Mangling (`external_mangler.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/external_mangler.rs`](../../../../../crates/solix-compilation/src/phases/emitter/external_mangler.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

When a Solix module calls functions, instantiates classes, catches exceptions, or accesses static globals defined in external `.slxb` dependencies, symbolic names alone are insufficient in diamond dependency graphs where two incompatible versions of a package share the same namespace. [`external_mangler.rs`](../../../../../crates/solix-compilation/src/phases/emitter/external_mangler.rs) eliminates cross-version symbol collisions by qualifying every external operand with `<pkg>#<sha256_16>::<Symbol>`, embedding the exact 16-hex-character SHA-256 prefix of the target dependency binary directly into the emitted constant-pool string.

`ExternalSymbolMangler` builds its resolution tables once from the loaded dependency `BinaryProgram` slices and the current module's `local_symbols` set. During bytecode emission, `OpCode::CallExtern`, `OpCode::AllocObjectExtern`, `OpCode::GetStaticGlobal`, `OpCode::SetStaticGlobal`, `ExceptionHandlerEntry::catch_type_symbol`, and parameter signatures inside external calls are routed through the mangler so downstream dynamic loaders and the [`StaticLinker`](static_linker.md) can resolve every external reference to an unambiguous content-addressed package identity.

> [!NOTE]
> For how the runtime dynamic loader verifies `<pkg>#<sha256_16>` prefixes against loaded dependency containers and how `StaticLinker` rewrites mangled operands in static builds, consult [Dependency Verification](../../../runtime/loader/dependency_verification.md) and the [Static Linker Specification](static_linker.md).

## Index Construction (`from_dependencies`)

`ExternalSymbolMangler::from_dependencies` accepts `dependency_binaries: &[BinaryProgram]` and `local_symbols: HashSet<String>`. For each dependency binary, it determines the normalized package name (preferring `dep.package_name`, falling back to `dep.export_manifest.package_name`, and normalizing `.` to `::`) and extracts its 16-character content hash via `dep.sha256_prefix_16()`. Dependencies with an empty package name or empty hash are skipped.

For every valid dependency, the mangler records `(pkg, sha256_16)` in `dep_hashes` and populates four `HashMap<String, DepTarget>` tables (`class_targets`, `enum_targets`, `function_targets`, and `static_targets`) via `insert_target_aliases`. Each `DepTarget` stores `package_name`, `sha256_16`, and `canonical_symbol`. To support both qualified and imported shorthand references, `insert_target_aliases` registers the canonical `<pkg>::<symbol>` form, the normalized `::` form, the package-stripped relative suffix, and—for non-synthetic leaf names that are neither `@ctor` nor `@`-prefixed—the bare leaf identifier. For `export_manifest.exported_classes`, only the qualified `cls.symbol` is registered so bare `cls.name` never overwrites subpackage prefixes such as `solix::core::`. Function and method symbols are stripped of trailing parameter lists and `/arity` suffixes by `clean_function_base` before indexing, and generic class names are stripped of `<...>` type argument suffixes.

## Resolution Precedence and Local Shielding

Before applying a `<pkg>#<sha256_16>::` prefix, every mangling method enforces three guards to preserve built-in types, already-mangled symbols, and local declarations:

1. **Idempotence & Built-in Bypass:** `mangle_type_name` immediately returns names that are empty, recognized by `is_builtin_or_primitive_name` (`void`, `bool`, `char`, `int8`–`uint64`, `float32`, `float64`, `f32`, `f64`, `i32`, `i64`, `string`, `String`, `std::string`, `std.string`, `any`, `null`), or already prefixed with `<pkg>#<sha256_16>::` according to `parse_hashed_symbol_prefix`.
2. **Longest-Prefix Package Ownership:** `find_package_owner` scans `dep_hashes` for a package `pkg` where the normalized symbol equals `pkg` or starts with `<pkg>::`, selecting the longest matching `pkg` prefix so nested subpackages take precedence over parent packages.
3. **Local Symbol Shielding:** If no explicit package prefix matched, `is_local_name` checks `local_symbols` (in both raw and `::`-normalized forms). Local symbols are never mangled, ensuring a locally defined class or function with the same simple name as an imported symbol is not accidentally redirected to an external dependency.

If none of these guards short-circuit, the mangler falls back to looking up the normalized symbol or its trailing simple name in the corresponding target table (`class_targets`, `enum_targets`, `function_targets`, or `static_targets`) and formats `<pkg>#<sha256_16>::<canonical_symbol>` via `mangle_external_symbol`.

## Mangling Rules for Types, Classes, Statics, and Calls

`ExternalSymbolMangler::mangle_type` recursively formats `Type` values for external call signatures: `std.string`, `std::string`, and `string` normalize to `"string"`; `Class` and `Interface` types mangle their base symbol and recursively mangle each generic type argument inside `<...>`; `Enum` types delegate to `mangle_type_name`; `Array` types preserve `[]` depth suffixes; and `Tuple` types format parenthesized comma-separated mangled element types.

`mangle_extern_class` preserves any existing `<pkg>#<sha256_16>::` prefix, splits off generic `<...>` arguments, mangles the base class name, and reattaches the generic suffix—supporting `OpCode::AllocObjectExtern` and `ExceptionHandlerEntry::catch_type_symbol`. `mangle_extern_static` resolves external static fields for `OpCode::GetStaticGlobal` and `OpCode::SetStaticGlobal`.

For callable operands, `mangle_extern_constructor` mangles the owning class and emits `<mangled_cls>::@ctor/0` when `arg_types` is empty or `<mangled_cls>::@ctor(<mangled_param_types>)` when arguments are present. `mangle_extern_call` leaves `__builtin_*` intrinsics unhashed (emitting `<base>/<arity>` or `<base>(<sig>)`), and for all other calls mangles the base symbol via `mangle_function_base` (falling back to mangling the owning class prefix when a qualified `Class::method` is not directly in `function_targets`) and appends `/0` for zero-arity calls or `(<mangled_param_types>)` for non-empty parameter lists.

> [!IMPORTANT]
> Synthetic compiler symbols follow `@`-prefixed conventions defined in `solix_common`: `@init` for module static initializers, `@ctor` for constructors, `@dtor` for destructors, `@lambda` for synthesized closure bodies, and `@op` for overloaded operators. Because `insert_target_aliases` skips bare leaf aliasing for `@`-prefixed names, synthetic symbols from dependencies never collide under unqualified lookups.

## References

### Uses / Redirects To
- [Static Layout](static_layout.md) — Passes `ExternalSymbolMangler` into `@init` synthesis so static initializers mangle external references consistently.
- [Static Linker](static_linker.md) — Consumes `<pkg>#<sha256_16>::` prefixes during `LinkMode::Static` reachability analysis to match hashed dependency targets precisely.
- [Dependency Verification](../../../runtime/loader/dependency_verification.md) — Documents runtime validation of `<pkg>#<sha256_16>` content-addressed dependency hashes.
- [SLXB Symbols](../../outputs/slxb_symbols.md) — Specifies the canonical symbol naming grammar for functions, constructors, destructors, and operators.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md) — Indexes content-addressed external symbol mangling within the emitter pipeline.
- [Exception Tables](exception_tables.md) — Uses `mangle_extern_class_symbol` to qualify external exception classes in `ExceptionHandlerEntry`.
- [Compilation Architecture](../../../../architecture/compilation.md) — Explains how content-addressed mangling prevents diamond dependency collisions.
