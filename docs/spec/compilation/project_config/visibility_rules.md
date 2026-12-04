# Dependency Transitive Visibility (`private` vs `public`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-common/src/solver.rs`](../../../../crates/solix-common/src/solver.rs), [`crates/solix-compilation/src/phases/dependency.rs`](../../../../crates/solix-compilation/src/phases/dependency.rs), [`crates/solix-compilation/src/phases/binder/binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Dependency transitive visibility in Solix controls whether a package declared under `profiles.<name>.dependencies` remains encapsulated as an internal implementation detail (`private`) or is re-exported along an unbroken chain of `public` dependencies to downstream consumers. Represented by `DependencyVisibility` in `solix-common`, this boundary prevents accidental API coupling and diamond-dependency version conflicts across multi-package graphs.

By defaulting every dependency to `private`, Solix ensures that upgrading or replacing an internal helper library inside a package does not break downstream callers or pollute their import namespace. Conversely, when a library intentionally exposes types from an upstream package in its own public classes, interfaces, fields, or method signatures, marking that dependency `visibility: public` makes the upstream package importable and type-checkable by consumers.

> [!WARNING]
> Violating visibility boundaries triggers two compile-time diagnostics: `E0327` (`VisiblePackageConflict`) when two differing builds or major versions of the same package are simultaneously visible in the visible-package dictionary, and `E0328` (`PrivateDependencyTypeLeak`) when a `library` target exposes a type from a `private` dependency in its public API.

Enforcement spans two compiler stages: [Dependency Phase](../pipeline/dependency_resolution.md) constructs `CompilationContext::visible_packages` during transitive graph expansion, and the [Binder](../pipeline/binder/README.md) inspects every public declaration in `TargetKind::Library` builds to guarantee no `private` dependency type leaks across package boundaries.

## DependencyVisibility Model and Default Isolation

In `crates/solix-common/src/solver.rs`, `DependencyVisibility` defines two lowercase variants: `Private` (`#[default]`) and `Public`. On `DependencySpec` in `crates/solix-common/src/project.rs`, `visibility` defaults to `DependencyVisibility::Private` and uses `skip_serializing_if = "DependencyVisibility::is_private"` so `private` remains the clean, implicit baseline in `manifest.yaml`.

When a dependency is `private`, it is compiled, linked, and mounted into the declaring package's compilation context, allowing modules inside that package to import and use it. However, `private` breaks the `chain_visible` flag during transitive dependency traversal, ensuring that downstream packages depending on the declaring library do not inherit visibility of its internal dependencies.

### Concrete `manifest.yaml` Visibility Example

```yaml
profiles:
  release:
    kind: library
    optimization_level: 3
    dependencies:
      # Re-exported: types from solix-math may appear in public method signatures
      solix-math:
        version: ">=1.2.0"
        visibility: public

      # Internal implementation detail (visibility defaults to private)
      internal-codec: ">=0.4.0"

      # Explicit private with profile pin (exposing its types publicly triggers E0328)
      crypto-helper:
        version: ">=2.1.0"
        profile: release
        visibility: private
```

## Transitive Graph Expansion and Visible-Package Dictionary

During compilation, `DependencyPhase` (`crates/solix-compilation/src/phases/dependency.rs`) traverses the dependency graph and tracks `chain_visible` and `public_reexport` state for each mounted package. A transitive dependency enters `CompilationContext::visible_packages` only when `item.chain_visible` is `true`—meaning it is either a direct dependency of the root package or reachable through an unbroken chain of `visibility: public` edges.

If `context.visible_packages` already contains an entry for the same package name, `DependencyPhase` checks for both cryptographic hash divergence (`existing_entry.sha256 != actual_sha256` when both hashes are non-empty) and major-version divergence (`existing_entry.version.major != version.major`). If either conflict occurs, `DependencyPhase` emits `E0327` (`BindingError::VisiblePackageConflict`), reporting both the existing and conflicting package identities. Marking differing transitive dependencies as `visibility: private` isolates them so they never collide in `visible_packages`.

## Public API Leak Prevention

When compiling a `TargetKind::Library` package, the semantic binder (`crates/solix-compilation/src/phases/binder/binder.rs`) collects the set of `private` dependency packages and invokes `inspect_type_annotation_for_private_leak` across all public API surfaces, including public fields, base classes (`extends`), implemented interfaces (`implements`), method parameter and return types, and generic type arguments.

Whenever a resolved `TypeAnnotation::Named` belongs to an external source owned by a `private` dependency package (matched by exact package name or `<priv_norm>::` prefix), the binder emits `E0328` (`BindingError::PrivateDependencyTypeLeak`). To resolve `E0328`, the library author must either promote the dependency to `visibility: public` in `manifest.yaml` (or via `solix add <pkg> --visibility public`) or restrict the leaking class member to `private`, `protected`, or non-exported visibility.

---

## References

### Uses / Redirects To
- [Project Config Index](README.md) — Parent configuration category indexing visibility rules alongside schema, profiles, target kinds, presets, and errors.
- [Manifest Validation Errors (`E0401`–`E0405`)](manifest_errors.md) — Documents schema errors when `visibility:` in `manifest.yaml` receives an unrecognized value.
- [Compilation Options](../inputs/compilation_options.md) — Passes resolved dependency requirements and visibility flags into the compiler.
- [Project Builder](../bundling/project_builder.md) — Packages visible and private dependencies into `.slxp` containers according to profile declarations.
- [Dependency Phase](../pipeline/dependency_resolution.md) — Implements `visible_packages` tracking and emits `E0327` on conflicting visible package identities.
- [Binder](../pipeline/binder/README.md) — Inspects public library signatures and emits `E0328` on private dependency type leaks.

### Used By / Referenced From
- [Project Config Index](README.md) — Parent configuration group.
- [Import Statement](../../language/statements/declarations/import.md) — Relies on `visible_packages` to determine which external packages may be imported.
- [Toolchain Add Command](../../toolchain/commands/add.md) — Supports `--visibility public` when adding dependencies to `manifest.yaml`.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Runs dependency and binder passes that enforce `E0327` and `E0328`.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Resolves `DependencySpec` visibility from `manifest.yaml` or `--deps` flags.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Builds packaged libraries and executables under transitive visibility rules.
