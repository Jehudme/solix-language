# Built-in Attributes

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-compilation/src/phases/binder/attributes.rs`](../../../../crates/solix-compilation/src/phases/binder/attributes.rs), [`crates/solix-compilation/src/phases/binder/conditional.rs`](../../../../crates/solix-compilation/src/phases/binder/conditional.rs), [`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs`](../../../../crates/solix-compilation/src/phases/binder/attr_diagnostics.rs), [`crates/solix-compilation/src/phases/emitter/ast_dce.rs`](../../../../crates/solix-compilation/src/phases/emitter/ast_dce.rs), [`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs), [`crates/solix-compilation/src/phases/optimizer/bytecode_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/bytecode_inliner.rs), [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

All built-in attributes live in `solix.core` (automatically imported from `prelude.slx`). They fall into three categories: **meta-attributes** that govern how attributes attach and compose, **compilation and runtime hints** that control stripping, dead-code elimination, inlining, JIT recommendations, and entry points, and **diagnostic attributes** that emit or suppress compiler warnings.

## Quick Reference Matrix

| Attribute | Retention | Targets | Repeatable | Fields & Defaults |
| :--- | :--- | :--- | :--- | :--- |
| `@Retention` | `RUNTIME` *(default)* | `ANY` | `0..=1` | `policy: RetentionPolicy = RetentionPolicy::RUNTIME` |
| `@Target` | `RUNTIME` *(default)* | `ANY` | `0..=-1` | `target: AttributeTarget = AttributeTarget::ANY` |
| `@Repeatable` | `RUNTIME` *(default)* | `ANY` | `0..=1` | `min: int32 = 0`, `max: int32 = 1` |
| `@Requires<T : Attribute>` | `RUNTIME` | `ANY` | `0..=-1` | *(type parameter `T` only)* |
| `@ConflictsWith<T : Attribute>` | `RUNTIME` | `ANY` | `0..=-1` | *(type parameter `T` only)* |
| `@Conditional` | `SOURCE` | `CLASS`, `INTERFACE`, `ENUM`, `FIELD`, `METHOD`, `CONSTRUCTOR`, `BLOCK` | `0..=-1` | `flag: string`, `enabled: bool = true` |
| `@Keep` | `CLASS` | `CLASS`, `INTERFACE`, `ENUM`, `FIELD`, `METHOD`, `CONSTRUCTOR` | `0..=1` | `reason: string = ""` |
| `@Inline` | `CLASS` | `CLASS`, `METHOD` | `0..=1` | `mode: InlineMode = InlineMode::ON` |
| `@Jit` | `CLASS` | `CLASS`, `METHOD` | `0..=1` | `mode: JitMode = JitMode::TIERED` |
| `@EntryPoint` | `RUNTIME` | `METHOD` | `0..=1` | `priority: int32 = 0` |
| `@Deprecated` | `CLASS` | `CLASS`, `INTERFACE`, `ENUM`, `ENUM_VARIANT`, `FIELD`, `METHOD`, `CONSTRUCTOR` | `0..=1` | `message: string = ""`, `since: string = ""` |
| `@Suppress` | `SOURCE` | `ANY` | `0..=-1` | `codes: string[]` |
| `@MustUse` | `CLASS` | `METHOD` | `0..=1` | `reason: string = ""` |
| `@Experimental` | `CLASS` | `CLASS`, `INTERFACE`, `ENUM`, `ENUM_VARIANT`, `FIELD`, `METHOD`, `CONSTRUCTOR` | `0..=1` | `message: string = ""`, `since: string = ""` |
| `@Generated` | `CLASS` | `ANY` | `0..=1` | `generator: string = ""` |

---

## Meta-Attributes

### `@Retention`
Sets how long an attribute is preserved after compilation:
- `RetentionPolicy::SOURCE` (`0`) — discarded after compilation; not written to `.slxb`.
- `RetentionPolicy::CLASS` (`1`) — written to `.slxb` Section 8 and `ExportManifest`; not exposed to runtime reflection.
- `RetentionPolicy::RUNTIME` (`2`, default) — written to `.slxb` and queryable via `solix.core.Reflect` / `__solix_reflect_*` builtins.

### `@Target`
Restricts which declaration kinds may carry the attribute (`AttributeTarget`). Marked `@Repeatable(max = -1)` so multiple `@Target(...)` annotations form a union of allowed targets. Violations fail with `E0342`.

### `@Repeatable`
Specifies the allowed multiplicity range `[min, max]` on a single declaration (`min = 0`, `max = 1` by default; `max = -1` means unlimited). Duplicate occurrences when `max == 1` emit `E0343`; counts violating `min > 0` or `max > 1` emit `E0351`.

### `@Requires<T : Attribute>`
Declares that any non-attribute declaration carrying this attribute must also carry `T`. Missing requirements emit `E0350`. Checked only at concrete use sites so composed attribute classes may declare `@Requires<T>` without failing themselves.

### `@ConflictsWith<T : Attribute>`
Declares a symmetric mutual exclusion between this attribute and `T`. Applying both on the same declaration emits `E0349`.

---

## Compilation & Runtime Hints

### `@Conditional`
Conditionally strips a declaration **or `{ ... }` block statement** before semantic binding based on active compilation flags:

```solix
@Conditional("DEBUG")
public static void log_verbose(string msg) {
    print(msg);
}

@Conditional("DEBUG", enabled = false)
public static void log_verbose(string msg) {
}

public static void run() {
    @Conditional("DEBUG") {
        string report = "diagnostics";
        print(report);
    }
}
```

- **Flag sources:** `profiles.<name>.flags` in `manifest.yaml`, repeatable `-D` / `--flag <NAME>` CLI flags, and the automatically injected profile flag `__<PROFILE>_PROFILE` (for example `__DEBUG_PROFILE`, `__RELEASE_PROFILE`).
- **Stacking semantics:** Multiple `@Conditional` annotations on one declaration combine with logical **AND**—every condition must hold for the declaration to remain.
- **No silent rewriting:** Disabled declarations are completely removed prior to binding, emitting zero errors, warnings, or bytecode. Active code that still references a stripped declaration fails normally with `E0201` (`UndefinedSymbol`). Solix intentionally does **not** rewrite stripped call sites to `0` or `null`; use a paired `@Conditional("FLAG", enabled = false)` fallback stub when callers should remain unconditional.

### `@Keep`
Protects a declaration from dead-code elimination across both `ast_dce.rs` and `bytecode_optimizer.rs` (`prune_dead_functions_post_opt`), even when unreferenced by any entry point, and suppresses unused warnings `W0100`, `W0101`, `W0103`, `W0104`, and `W0105` inside its declaration span. Useful for reflection targets, plugin hooks, and test discovery libraries compiled with `strip_dead_code: true`.

### `@Inline`
Controls function inlining across all three compiler inliners (`ast_inliner.rs`, `bytecode_optimizer.rs::build_leaf_inline_candidates`, and `bytecode_inliner.rs::analyze_callee`):
- `InlineMode::ON` (`1`, default) — forces inlining consideration where structurally legal.
- `InlineMode::OFF` (`2`) — forbids inlining the annotated method or class methods.

When unspecified, the compiler uses its default heuristic threshold (`auto`). Method-level `@Inline` overrides class-level `@Inline`.

### `@Jit`
Records a **compile-time JIT compilation recommendation** (`attr_flags` and `jit_mode` in `.slxb`) for a method or class:
- `JitMode::OFF` (`0`) — recommend interpreter execution only.
- `JitMode::TIERED` (`1`, default) — recommend tiered compilation on hotness.
- `JitMode::EAGER` (`2`) — recommend eager JIT compilation before first call.

Method-level `@Jit` overrides class-level `@Jit`, which overrides `CompilationOptions::jit_mode`. At runtime, an explicit CLI/VM override (`--jit` / `RuntimeOptions::jit_override`) **always wins** over the embedded attribute recommendation.

### `@EntryPoint`
Marks a method as a program entry point root for dead-code elimination and executable entry selection:
- **Signature validation (`E0353`):** Must be `public`, must be `static` when inside a class, must return `int32` or `void`, and must take either `()` or a single `string[]`, `char[]`, or `char[][]` parameter.
- **Reachability:** Every `@EntryPoint` method (plus any manifest/CLI `entrypoint`, which receives virtual priority `0`) seeds reachability roots during dead-code elimination.
- **Priority resolution:** Entry point candidates are collected from both local methods and linked dependency binaries (`AttributeMetadataTable` entries for `solix::core::EntryPoint`), plus any manifest/CLI `entrypoint` at virtual priority `0`. If exactly one entry point has the strictly highest `priority`, that method is stamped as `.slxb`'s `entry_point` (with `entry_point_id` set when local and `entry_point_symbol` set for either local or dependency targets). Packaged manifests only record `entrypoint` when explicitly declared, so profile defaults (such as `TestRunner::test`) do not shadow a dependency-provided `@EntryPoint` at runtime. If two or more entry points tie for the highest priority, `entry_point` is left blank in the container so the host/CLI chooses explicitly at runtime.
- **Library mode:** When zero entry points exist, the module is treated as a library and public symbols are preserved.

---

## Diagnostic Attributes

### `@Deprecated`
Emits warning **`W0500`** (`deprecated_usage`) whenever active code references the annotated declaration, displaying `message` and `since` if provided.

### `@Suppress`
Suppresses matching compiler warning codes or aliases (case-insensitive exact match, for example `@Suppress(["W0500", "W0503"])` or `@Suppress(["deprecated_usage"])`) on the annotated declaration and all enclosed members/statements. Marked `@Repeatable(max = -1)` with `SOURCE` retention.

### `@MustUse`
Emits warning **`W0501`** (`unused_must_use_result`) when the return value of a call to the annotated method is discarded, including `reason` if provided.

### `@Experimental`
Emits warning **`W0502`** (`experimental_usage`) when active code references the annotated declaration, displaying `message` and `since` if provided.

### `@Generated`
Marks code produced by a generator tool (`generator` label). Suppresses style/unused/diagnostic warnings (`W01xx`–`W05xx`) inside the annotated declaration or `{ ... }` block scope while retaining `CLASS`-level attribution metadata (for blocks, stored as `AttributeTargetKind::Block` with exact post-optimization `start_pc..end_pc` bounds).

---

## References

### Uses / Redirects To
- [Attribute Annotations Overview](README.md) — Defines attribute syntax, generics, marker bounds, retention, reflection builtins, and `E0340`–`E0353`.
- [Compiler Warning Diagnostics](../../compilation/diagnostics/warning_codes.md) — Full `W01xx`–`W05xx` warning code catalog.
- [Project Manifest Schema](../../compilation/project_config/manifest_schema.md) — Defines `profiles.<name>.flags` and `strip_dead_code`.
- [Build Command](../../toolchain/commands/build.md) — Documents `-D` / `--flag <NAME>` and `--strip-dead-code` CLI flags.

### Used By / Referenced From
- [Attribute Annotations Overview](README.md) — Links here as the normative built-in attribute reference.
- [Attributes User Guide](../../../guide/12_attributes.md) — Walks through practical usage of these built-ins.
