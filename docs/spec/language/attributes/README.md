# Attribute Annotations

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../crates/solix-compilation/src/phases/binder/attributes.rs), [`crates/solix-compilation/src/phases/binder/conditional.rs`](../../../../crates/solix-compilation/src/phases/binder/conditional.rs), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs), [`crates/solix-common/src/bytecode/attributes.rs`](../../../../crates/solix-common/src/bytecode/attributes.rs), [`crates/solix-runtime/src/native/reflect_builtins.rs`](../../../../crates/solix-runtime/src/native/reflect_builtins.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

Solix supports declarative **attribute annotations** (`@AttributeName(...)`) modeled as `abstract` subclasses of the empty marker base class `solix.core.Attribute`. Attributes attach structured compile-time constant metadata—and optional generic type arguments—to classes, interfaces, enums, enum variants, fields, methods, free functions, constructors, destructors, operators, formal parameters, and compound `{ ... }` block statements (`@Attr(...) { ... }`).

Attribute classes cannot be instantiated with `new` because every subclass of `Attribute` must be declared `abstract` (`E0341`, `E0217`). Their instance fields carry compile-time constant values (`bool`, integer/unsigned primitives, `float32`/`float64`, `char`, `string`, enums, or 1D arrays of those types) and optional constant defaults.

For the normative specification of every built-in enum, meta-attribute, compiler hint, and diagnostic attribute, see [Built-in Attributes](builtins.md). For hands-on examples and patterns, see the [Attributes Guide](../../../guide/12_attributes.md).

## Syntax

An annotation precedes declaration modifiers:

```solix
@Repeatable(min = 0, max = -1)
@Target(AttributeTarget::CLASS)
public abstract class Tag extends Attribute {
    public string label = "default";
}

@Tag("primary")
@Tag(label = "secondary")
public class Worker {
}
```

- **Qualified paths:** `@pkg.sub.AttrName` resolves across namespaces and imports.
- **Single-field shorthand:** When an attribute declares exactly one field and one unnamed argument is passed (`@Tag("primary")`), that argument binds directly to the field.
- **Positional and named arguments:** Arguments may be passed positionally in field declaration order or by name (`field = expr`), merging omitted fields with their declared default expressions.
- **Stacking:** Multiple annotations may precede the same target. Applying the same attribute more than once requires `@Repeatable` with a `max` that permits the count (`-1` means unlimited).

## Generic Template Attributes

Attribute classes may declare generic type parameters using Solix's existing `:` bound syntax:

```solix
public abstract class UUID<Format> extends Attribute {
    public Format uuid;
}

@UUID<string>(uuid = "kjfwnjsnfjksd")
public class Player {
}

@UUID<uint64>(uuid = 73827483)
public class Session {
}

@UUID(uuid = 998738974)
public class Ticket {
}
```

- **Explicit type arguments:** `@Attr<T1, T2>(...)` specifies concrete type arguments directly (for example `@Requires<Service>` or `@UUID<uint64>(uuid = 73827483)`).
- **Type argument deduction:** When `<...>` is omitted at a use site, the binder deduces each generic parameter from the constant argument expressions passed to fields of that parameter type. Conflicting types across fields sharing the same type parameter fail with `E0352` (`InvalidAttributeTypeArg`).
- **Field validation:** Generic fields are validated for constant compatibility (`E0347`) at each use site after substituting the concrete type arguments.
- **Built-in marker bounds:** `solix.core` provides empty `abstract` marker classes recognized by the monomorphizer and binder in `<T : Bound>` constraints:
  - `PrimitiveNumber` — any signed/unsigned integer or floating-point primitive (`int8`..`int64`, `uint8`..`uint64`, `float32`, `float64`).
  - `PrimitiveArray` — any array type (`T[]`).
  - `PrimitiveNumberArray` — any array of primitive numeric elements (`int32[]`, `float64[]`, etc.).
  - `Attribute` — any `abstract` subclass of `solix.core.Attribute` (used by `@Requires<T : Attribute>` and `@ConflictsWith<T : Attribute>`).

## Core Prelude Types (`solix.core`)

| Symbol | Kind | Purpose |
| :--- | :--- | :--- |
| `Attribute` | `public abstract class` | Empty marker base class for all attributes. |
| `RetentionPolicy` | `public enum` | `SOURCE = 0`, `CLASS = 1`, `RUNTIME = 2`. |
| `AttributeTarget` | `public enum` | `ANY = 0`, `CLASS = 1`, `INTERFACE = 2`, `ENUM = 3`, `ENUM_VARIANT = 4`, `FIELD = 5`, `METHOD = 6`, `CONSTRUCTOR = 7`, `DESTRUCTOR = 8`, `OPERATOR = 9`, `PARAMETER = 10`, `BLOCK = 11`. |
| `InlineMode` | `public enum` | `ON = 1`, `OFF = 2`. |
| `JitMode` | `public enum` | `OFF = 0`, `TIERED = 1`, `EAGER = 2`. |
| `PrimitiveNumber` | `public abstract class` | Generic bound matching any primitive numeric scalar. |
| `PrimitiveArray` | `public abstract class` | Generic bound matching any array type. |
| `PrimitiveNumberArray` | `public abstract class` | Generic bound matching any array of primitive numeric scalars. |

## Meta-Attribute Composition & Relations

Attributes may be annotated with other attributes to compose behavior and enforce structural rules:

- **Meta-attribute flattening:** Non-meta attributes attached to an attribute class are flattened onto every declaration using that composed attribute (cycles rejected with `E0348`).
- **`@Repeatable(min = 0, max = 1)`:** Controls how many times an attribute may appear on a single declaration (`-1` for unlimited). Bare `@Repeatable` defaults to `0..=1`.
- **`@Requires<T : Attribute>`:** Enforces that `T` is also present on any non-attribute declaration carrying the annotated attribute (`E0350`). Skipped on attribute-class composition declarations so composed attributes can declare requirements without failing themselves.
- **`@ConflictsWith<T : Attribute>`:** Symmetrically forbids combining the annotated attribute and `T` on the same declaration (`E0349`).

> [!NOTE]
> `@Inherited` is **not** part of the Solix attribute system. Class-level attributes are queried directly on the declared class without automatic subclass propagation.

## Retention Semantics

| Policy | Stored in `.slxb` | Visible via Runtime `Reflect` |
| :--- | :--- | :--- |
| `RetentionPolicy::SOURCE` | No (discarded after compilation) | No |
| `RetentionPolicy::CLASS` | Yes (Section 8 + `ExportManifest`) | No |
| `RetentionPolicy::RUNTIME` | Yes (Section 8 + `ExportManifest`) | Yes |

Attribute records (including `type_args` and `AttributeTargetKind::Block = 7` with exact post-optimization `start_pc..end_pc` bounds) are serialized in `.slxb` **v1.5** Section 8 (`AttributeMetadataTable`). Legacy v1.3/v1.4 bytecode containers remain readable.

## Runtime Reflection Builtins

The VM registers low-level native functions in `crates/solix-runtime/src/native/reflect_builtins.rs` exposing `RUNTIME`-retained metadata:

- `__solix_reflect_has_class_attr(cls_name_or_id, attr_name) -> bool`
- `__solix_reflect_has_method_attr(fn_name_or_id, attr_name) -> bool`
- `__solix_reflect_find_classes_with_attr(attr_name) -> int64[]`
- `__solix_reflect_find_methods_with_attr(attr_name) -> int64[]`
- `__solix_reflect_get_attr_count(target_kind, target_id, attr_name) -> int64`
- `__solix_reflect_get_attr_field_string(target_kind, target_id, attr_name, field_name) -> string`
- `__solix_reflect_get_attr_field_string_at(target_kind, target_id, attr_name, field_name, index) -> string`
- `__solix_reflect_get_attr_field_int(target_kind, target_id, attr_name, field_name) -> int64`
- `__solix_reflect_get_attr_field_bool(target_kind, target_id, attr_name, field_name) -> bool`
- `__solix_reflect_get_attr_type_args(target_kind, target_id, attr_name) -> string[]`
- `__solix_reflect_get_method_name(func_id) -> string`
- `__solix_reflect_get_class_name(class_id) -> string`
- `__solix_reflect_get_method_owner_class(func_id) -> int64`
- `__solix_reflect_get_exception_type_name(err) -> string`
- `__solix_reflect_invoke_static(func_id) -> void` — preserves any uncaught guest exception thrown by the callee in `pending_jit_exception` and rethrows it into the caller's `try`/`catch` handlers (interpreter and JIT modes).

## Diagnostics (`E0340`–`E0353`)

| Code | `BindingError` Variant | Trigger |
| :--- | :--- | :--- |
| `E0340` | `NotAnAttribute` | Annotation target class does not extend `solix.core.Attribute`. |
| `E0341` | `AttributeMustBeAbstract` | Subclass of `Attribute` is missing the `abstract` modifier. |
| `E0342` | `InvalidAttributeTarget` | Annotation violates `@Target` constraints. |
| `E0343` | `DuplicateAttribute` | Attribute with `max == 1` applied more than once on the same declaration. |
| `E0344` | `UnknownAttributeArgument` | Named/excess/duplicate argument does not match any attribute field. |
| `E0345` | `MissingAttributeArgument` | Required attribute field (no default) was omitted. |
| `E0346` | `NonConstantAttributeArg` | Argument or field default is not a compile-time constant expression. |
| `E0347` | `InvalidAttributeFieldType` | Attribute field type is not constant-compatible (after generic substitution). |
| `E0348` | `CyclicMetaAttribute` | Cycle detected among meta-attributes on attribute classes. |
| `E0349` | `ConflictingAttributes` | Two attributes linked by `@ConflictsWith<T>` are applied together. |
| `E0350` | `MissingRequiredAttribute` | Attribute requires another attribute via `@Requires<T>` that is absent. |
| `E0351` | `AttributeCountOutOfRange` | Attribute occurrence count violates `@Repeatable(min, max)` bounds (for `min > 0` or `max > 1`). |
| `E0352` | `InvalidAttributeTypeArg` | Invalid, missing, or conflicting generic type argument on an attribute. |
| `E0353` | `InvalidEntryPointSignature` | `@EntryPoint` method is non-public, non-static (in a class), or has invalid return/parameter types. |

Attempting `new MyAttr()` is rejected by the existing abstract-instantiation check (`E0217`).

---

## References

### Uses / Redirects To
- [Built-in Attributes](builtins.md) — Normative reference for every built-in meta-attribute, hint, conditional, and diagnostic attribute.
- [Attributes User Guide](../../../guide/12_attributes.md) — Practical tutorial covering built-ins, custom attributes, templates, `@Conditional`, and reflection.
- [`.slxb` Bytecode Container Format](../../compilation/outputs/slxb_format.md) — Defines Section 8 (`AttributeMetadataTable`) and `attr_flags` in `.slxb` v1.5.
- [Backward Compatibility & Versioning Policy](../../compatibility.md) — Tracks `.slxb` v1.5 backward acceptance of v1.0–v1.4 containers.
- [Compiler Warning Diagnostics](../../compilation/diagnostics/warning_codes.md) — Catalogs `W0500`–`W0503` emitted by built-in diagnostic attributes and narrowing.

### Used By / Referenced From
- [Language Specifications Index](../README.md) — Links this specification folder from the language category overview.
- [Built-in Attributes](builtins.md) — Inherits syntax, retention, and diagnostic rules from this overview.
