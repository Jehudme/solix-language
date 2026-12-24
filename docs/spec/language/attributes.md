# Attribute Annotations

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../crates/solix-compilation/src/phases/binder/attributes.rs), [`crates/solix-common/src/bytecode/attributes.rs`](../../../crates/solix-common/src/bytecode/attributes.rs), [`crates/solix-runtime/src/native/reflect_builtins.rs`](../../../crates/solix-runtime/src/native/reflect_builtins.rs) |
| **Last Verified** | `2026-12-23` |

## Summary

Solix supports declarative **attribute annotations** (`@AttributeName(...)`) modeled as abstract subclasses of the empty marker base class `solix.core.Attribute`. Attributes attach structured compile-time constant metadata to classes, interfaces, enums, enum variants, fields, methods, free functions, constructors, destructors, operators, and formal parameters.

Attribute classes cannot be instantiated with `new` because every subclass of `Attribute` must be declared `abstract`. Their instance fields carry compile-time constant values (`bool`, integer/unsigned primitives, `float32`/`float64`, `char`, `string`, enums, or 1D arrays of those types) and optional constant defaults.

## Syntax

An annotation precedes declaration modifiers:

```solix
@Repeatable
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
- **Stacking:** Multiple annotations may precede the same target. Applying the same attribute twice requires `@Repeatable` on the attribute class.

## Core Prelude Types (`solix.core`)

| Symbol | Kind | Purpose |
| :--- | :--- | :--- |
| `Attribute` | `public abstract class` | Empty marker base class for all attributes. |
| `RetentionPolicy` | `public enum` | `SOURCE = 0`, `CLASS = 1`, `RUNTIME = 2`. |
| `AttributeTarget` | `public enum` | `ANY = 0`, `CLASS = 1`, `INTERFACE = 2`, `ENUM = 3`, `ENUM_VARIANT = 4`, `FIELD = 5`, `METHOD = 6`, `CONSTRUCTOR = 7`, `DESTRUCTOR = 8`, `OPERATOR = 9`, `PARAMETER = 10`. |
| `Retention` | meta-attribute | Sets retention policy (`policy`, default `RetentionPolicy::RUNTIME`). |
| `Target` | meta-attribute | Restricts valid declaration kinds (`target`, default `AttributeTarget::ANY`). Stackable for union targets. |
| `Repeatable` | meta-attribute | Permits applying the attribute multiple times to the same declaration. |
| `Inherited` | meta-attribute | Propagates class-level attributes to subclasses during runtime reflection queries. |

## Meta-Attribute Composition

Attributes may be annotated with other non-meta attributes. When a composed attribute is applied to a declaration, its flattened meta-attributes are copied onto that declaration (guarded against cycles by `E0348`).

## Retention Semantics

| Policy | Stored in `.slxb` | Visible via Runtime `Reflect` |
| :--- | :--- | :--- |
| `RetentionPolicy::SOURCE` | No (discarded after compilation) | No |
| `RetentionPolicy::CLASS` | Yes (Section 8 + `ExportManifest`) | No |
| `RetentionPolicy::RUNTIME` | Yes (Section 8 + `ExportManifest`) | Yes |

## Runtime Reflection Builtins

The VM registers low-level native functions in `crates/solix-runtime/src/native/reflect_builtins.rs` exposing `RUNTIME`-retained metadata:

- `__solix_reflect_has_class_attr(cls_name_or_id, attr_name) -> bool` (walks `base_vtable_id` for `@Inherited`)
- `__solix_reflect_has_method_attr(fn_name_or_id, attr_name) -> bool`
- `__solix_reflect_find_classes_with_attr(attr_name) -> int64[]`
- `__solix_reflect_find_methods_with_attr(attr_name) -> int64[]`
- `__solix_reflect_get_attr_count(target_kind, target_id, attr_name) -> int64`
- `__solix_reflect_get_attr_field_string(target_kind, target_id, attr_name, field_name) -> string`
- `__solix_reflect_get_attr_field_int(target_kind, target_id, attr_name, field_name) -> int64`
- `__solix_reflect_get_attr_field_bool(target_kind, target_id, attr_name, field_name) -> bool`
- `__solix_reflect_invoke_static(func_id) -> void`

## Diagnostics

| Code | `BindingError` Variant | Trigger |
| :--- | :--- | :--- |
| `E0340` | `NotAnAttribute` | Annotation target class does not extend `solix.core.Attribute`. |
| `E0341` | `AttributeMustBeAbstract` | Subclass of `Attribute` is missing the `abstract` modifier. |
| `E0342` | `InvalidAttributeTarget` | Annotation violates `@Target` constraints. |
| `E0343` | `DuplicateAttribute` | Non-`@Repeatable` attribute applied more than once on the same declaration. |
| `E0344` | `UnknownAttributeArgument` | Named/excess/duplicate argument does not match any attribute field. |
| `E0345` | `MissingAttributeArgument` | Required attribute field (no default) was omitted. |
| `E0346` | `NonConstantAttributeArg` | Argument or field default is not a compile-time constant expression. |
| `E0347` | `InvalidAttributeFieldType` | Attribute field type is not constant-compatible. |
| `E0348` | `CyclicMetaAttribute` | Cycle detected among meta-attributes on attribute classes. |

Attempting `new MyAttr()` is rejected by the existing abstract-instantiation check (`E0217`).

---

## References

### Uses / Redirects To
- [`.slxb` Bytecode Container Format](../compilation/outputs/slxb_format.md) — Defines Section 8 (`AttributeMetadataTable`) and `attr_flags` in `.slxb` v1.3.
- [Backward Compatibility & Versioning Policy](../compatibility.md) — Tracks `.slxb` v1.3 backward acceptance and forward rejection.

### Used By / Referenced From
- [Language Specifications Index](README.md) — Links this specification from the language category overview.
