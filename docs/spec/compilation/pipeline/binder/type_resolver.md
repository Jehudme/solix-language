# Type Annotation Resolver (`type_resolver.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Type Annotation Resolver provides a single pure lowering function, `resolve_type_annotation`, that converts syntactic `TypeAnnotation` AST nodes into canonical `solix_common::Type` descriptors. By centralizing this conversion in one stateless module, every binder pass—[Symbol Discovery](symbol_discovery.md), [Type Hierarchy](type_hierarchy.md), [Type Checking](type_checking.md), and entry-point signature validation in `binder.rs`—interprets primitive keywords, qualified `::` paths, type aliases, generics, arrays, tuples, and function pointers identically.

Rather than emitting diagnostics directly, `resolve_type_annotation` preserves unresolved type names inside `Type::Unresolved(name)` (or wraps them in `Type::Class` when generic arguments are present). Callers inspect the returned `Type` using helpers such as `first_unresolved_name()` to decide whether an unresolved name refers to an in-scope generic type parameter or constitutes an `E0255` (`UnknownTypeInDeclaration`) or `E0201` (`UndefinedSymbol`) error in that declaration context.

> [!NOTE]
> Language-level primitive sizes, reference semantics, and alias unwrapping rules are defined in [Static Type System](../../../language/types.md). The binder's `type_resolver.rs` implements the compile-time syntactic-to-semantic bridge for those types.

## Resolution Mechanics Across `TypeAnnotation` Variants

When given a `source_id`, `source_text`, `annotation`, and `&SymbolTable`, `resolve_type_annotation` dispatches over the six variants of `TypeAnnotation`. For `TypeAnnotation::Primitive`, it maps lexer `TokenKind` primitive tokens (`PrimitiveVoid`, `PrimitiveBool`, `PrimitiveChar`, signed/unsigned integers `Int8`..`Int64` and `Uint8`..`Uint64`, `PrimitiveFloat32`, `PrimitiveFloat64`, and `PrimitiveTuple`) directly to `Type::Primitive(PrimitiveKind::...)`.

For `TypeAnnotation::Named`, it extracts each span segment from `source_text` and joins them with `.` into `qualified_name`. Before consulting `SymbolTable`, it matches built-in string spellings (`"string"`, `"std.string"`, `"std::string"`) to `Type::Class { symbol_name: "std.string", type_arguments: [] }` and primitive keyword aliases (`"void"`, `"bool"`, `"char"`, `"int8"`/`"byte"`, `"int16"`/`"short"`, `"int32"`/`"int"`, `"int64"`/`"long"`, `"uint8"`/`"ubyte"`, `"uint16"`/`"ushort"`, `"uint32"`/`"uint"`, `"uint64"`/`"ulong"`, `"float32"`/`"float"`, `"float64"`/`"double"`) to their corresponding `Type::Primitive`. Otherwise, it calls `symbol_table.resolve_symbol(source_id, &qualified_name)` and projects the matched `SymbolEntry::symbol_type` (`Type::Class`, `Type::Interface`, `Type::Enum`, or `Type::Alias`), returning `Type::Unresolved(qualified_name)` if no symbol is found.

> [!IMPORTANT]
> Array annotations flatten nested `Type::Array` layers during lowering: `resolve_type_annotation` recursively resolves `element_type` and unwraps any inner `Type::Array` wrappers so the resulting `Type::Array { element_type, depth }` stores the innermost scalar or composite element type paired with the outer `depth`.

For `TypeAnnotation::Generic`, it recursively resolves both `base` and every element of `arguments`, attaching `resolved_args` to `Type::Class`, `Type::Interface`, or—when `base` resolves to `Type::Alias` or `Type::Unresolved`—constructing a `Type::Class` carrying `type_arguments` so downstream generic instantiation can match generic blueprints. Finally, `TypeAnnotation::Tuple` lowers element types into `Type::Tuple(resolved_elements)`, and `TypeAnnotation::FunctionPointer` lowers `return_type` and `parameters` into `Type::FunctionPointer { return_type, parameter_types }`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview of the semantic binder subsystem.
- [Static Type System](../../../language/types.md) — Specifies the canonical `Type` and `PrimitiveKind` semantics produced by lowering.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents diagnostics (`E0255`, `E0201`) raised by callers when `Type::Unresolved` is encountered outside generic parameter scope.

### Used By / Referenced From
- [Symbol Discovery](symbol_discovery.md) — Uses `resolve_type_annotation` to lower alias targets, free-function signatures, and global fields.
- [Type Hierarchy](type_hierarchy.md) — Uses `resolve_type_annotation` to resolve superclasses, implemented interfaces, fields, methods, and operator signatures.
- [Type Checking](type_checking.md) — Uses `resolve_type_annotation` for local variable declarations, casts, `instanceof`, `new` expressions, and lambda parameters.
