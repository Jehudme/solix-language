# Formal Specification: Package Solver, SemVer & Dual-Mode Linking

## Document Metadata

* **Specification ID:** SPEC-0010
* **Scope:** Package Manager, Dependency Resolution & SemVer Laws (`crates/solix-common/src/solver.rs`)
* **Status:** Final Normative Standard
* **Governing Guideline:** `docs/guidelines/authoring-specs.md` (GL-0005)
* **Rust Implementation:** [`crates/solix-common/src/solver.rs`](../../crates/solix-common/src/solver.rs)

---

## 1. Semantic Versioning Specification (`PackageVersion`)

Package versions follow the canonical three-component format `Major.Medium.Minor` (`1.2.3`):

* **Major:** Incremented on backward-incompatible ABI or API changes. Different major versions are mutually incompatible.
* **Medium:** Incremented on backward-compatible feature additions.
* **Minor:** Incremented on backward-compatible bug fixes and security patches.

### SemVer Compatibility Law
A candidate version $V_{c}$ is compatible with a required minimum version $V_{r}$ if and only if:
1. $V_{c}.\text{major} == V_{r}.\text{major}$
2. $V_{c}.\text{medium} > V_{r}.\text{medium}$ OR ($V_{c}.\text{medium} == V_{r}.\text{medium}$ AND $V_{c}.\text{minor} \ge V_{r}.\text{minor}$)

---

## 2. Pluggable `ModuleSolver` Architecture

The [`ModuleSolver`](../../crates/solix-common/src/solver.rs) trait abstracts package discovery, version solving, and available package cataloging:

```rust
pub trait ModuleSolver: Send + Sync + std::fmt::Debug {
    fn resolve_compatible(
        &self,
        package_name: &str,
        min_version: PackageVersion,
    ) -> Result<SolvedPackage, SolverError>;

    fn resolve_exact(
        &self,
        package_name: &str,
        version: PackageVersion,
        expected_sha256: Option<&str>,
    ) -> Result<SolvedPackage, SolverError>;

    fn resolve_latest(
        &self,
        package_name: &str,
    ) -> Result<SolvedPackage, SolverError>;

    fn list_packages(&self) -> Vec<String>;
}
```

### 2.1 Concrete Solvers
* **`ClientModuleSolver` (`solix-toolchain`):** Scans the local filesystem package store (`~/.solix/packages/`), reads version directories, extracts archives, loads `.slxb` containers, and enumerates available package names via `list_packages()`.
* **`InMemoryModuleSolver` (`solix-common`):** In-memory dictionary solver used for fast, hermetic compiler and language server unit tests without filesystem I/O.

---

## 3. Package Store Topology

The local package store organizes artifacts using strict versioned directory paths:

```text
~/.solix/packages/
├── solix-release@2.2.1/
│   └── solix.slxp
├── solix-debug@2.2.1/
│   └── solix.slxp
└── raylib-release@6.0.1/
    └── raylib.slxp
```

Resolution Priority:
1. Explicit CLI override (`--pkg-dir <path>`)
2. `SOLIX_PKG_DIR` environment variable
3. `SOLIX_HOME/packages` environment variable
4. Platform standard: `%USERPROFILE%\.solix\packages` (Windows) or `$HOME/.solix/packages` (Unix/macOS).

---

## 4. Solver-Backed Autocompletion Intelligence

Language tooling (`solix-lsp`) leverages `ModuleSolver::list_packages()` and cached package indexes to provide hierarchical `import` and `extern import` completion:

1. **Segment 0 (Root Package):**
   When the user types `import ` or `extern import `, the completion engine queries:
   * Available installed packages via `solver.list_packages()` (e.g., `solix`, `raylib`).
   * Workspace-local project package names.

2. **Segment 1..N (Subpackages & Exported Symbols):**
   When typing subsequent dot-separated segments (e.g., `import solix.` or `import solix.io.`):
   * The LSP server fetches the solved package's `ExportedAst` or `ExportManifest` via `solver.resolve_latest(package_name)`.
   * Immediate child namespaces are suggested as `CompletionItemKind::MODULE` (e.g., `io`, `math`, `core`).
   * Exported public symbols (classes, interfaces, enums, free functions) are suggested with terminal semicolon deduplication (e.g., `Console;`, `File;`).
   * Wildcard import `*;` is provided for batch symbol import.

---

## 5. Dual-Mode Linking (`SOLIX_LINK_MODE`) & Content-Addressed Symbol Authentication

Solix computes each dependency container's SHA-256 digest once on decode (`BinaryProgram::from_bytes` caches `content_sha256`), combining integrity verification and namespace isolation into a single mechanism: external references (`CallExtern`, `AllocObjectExtern`, `GetStaticGlobal`, `SetStaticGlobal`) are content-addressed as `<pkg>#<sha256_16>::...` (the first 16 hex characters of the dependency's SHA-256). Unqualified local/internal symbols use `<pkg>::...` without embedding hashes inside every binary's own bytecode. Passing `--no-verify` disables strict SHA-256 matching and allows requested hash prefixes to bind against substituted compatible binaries.

### 5.1 Pre-Compile Dependency Visibility & SHA-256 Cohabitation

Before binder name resolution begins, [`DependencyResolutionPhase`](../../crates/solix-compilation/src/phases/dependency.rs) builds a flat pre-compile dictionary of **visible packages** (`direct dependencies` unioned with transitive dependencies reachable through an unbroken chain of `visibility: public` declarations):

* **Private Chain Break (`private`, default):** Any `private` dependency edge stops transitive re-export propagation (`private -> public` remains private to the consumer). Hidden transitive binaries are still mounted for static linking and runtime loading, and never enter the consumer's `visible_packages` dictionary or `export_manifest.dependencies`.
* **Visible Conflict Rejection (`E0327`):** If two differing versions or differing `content_sha256` digests claim the same visible package name in `visible_packages`, compilation rejects before Pass 1 with `E0327` (`VisiblePackageConflict`).
* **Library API Leak Guardrail (`E0328`):** When compiling `TargetKind::Library`, exposing a type from a `private` dependency in a public declaration signature (alias target, public function/method/constructor parameter or return type, public field, superclass, implemented interface, or public generic bound) fails binding with `E0328` (`PrivateDependencyTypeLeak`).
* **Multi-Version & Multi-Build Cohabitation:** Because all transitive edges are resolved and routed by `(package_name, sha256)` in `ModuleSolver::resolve_by_sha256` and `RuntimeContext`, two incompatible versions (or two distinct local builds sharing the same version string) imported privately down disjoint branches cohabit cleanly in both dynamic (`RuntimeContext`) and static (`StaticLinker`) modes without colliding.

Solix supports two complementary binary linking strategies:

1. **Dynamic Linking (`--link dynamic`, default):**
   * Dependencies are resolved at runtime via the local package store (`~/.solix/packages`) and registered in `RuntimeContext` under both `<pkg>#<sha256_16>::...` and canonical scopes.
   * Compiled `.slxb` and `.slxp` packages only bundle project-local bytecode and native extensions.

2. **Static Linking (`--link static`):**
   * Transitive bytecode dependencies are authenticated against their `<pkg>#<sha256_16>` prefixes and merged into a single consolidated binary payload via demand-driven reachability (`StaticLinker`): only dependency functions, static globals, and classes actually referenced by reachable instructions, reachable field/base/interface graphs, or reachable Solix/FFI function signatures (`parameter_types` / `return_type`) are imported, omitting unused library classes while preserving native FFI `solix_vm_get_class_vtable_id` compatibility.
   * When `strip_dead_code` is enabled (default for `kind: executable` with `optimization_level >= 2`), an AST dead-code pruning pass (`ast_dce`) removes unreachable local functions/classes prior to bytecode emission (and fails with `E0310` if no valid entrypoint exists).
   * Attempting to `import` a binary compiled without embedded export AST metadata (`FLAG_HAS_EXPORT_AST` clear and empty `exported_ast_bytes`) fails at dependency resolution with `E0325`.
   * Controlled via the `SOLIX_LINK_MODE=static` environment variable, `static: true` / `link: static` in `manifest.yaml`, or the `--link static` / `--static` CLI compilation flag.

---

## 6. Containerized Native Cross-Compilation (`strategy: docker`)

When cross-compiling native modules across disparate operating systems and architectures, dependencies that require host-provided system C libraries (such as X11, Wayland, or ALSA) can declare `strategy: docker` (or `docker: true`) in `manifest.yaml`:

* **Rust Dependencies (`Cargo.toml`):** Solix dispatches through `cross` if installed, or runs the container image `ghcr.io/cross-rs/<triple>:edge` directly via Docker.
* **CMake Dependencies (`CMakeLists.txt`):** Solix dispatches through official `dockcross/<target>` images (e.g. `dockcross/linux-arm64`, `dockcross/windows-static-x64`).
* **Custom Containers:** Projects can override default images by declaring `docker_image: <custom_image>` in the native target configuration.
* **Target Cache Isolation:** Solix segregates container compilation target directories (`build/.cache/cargo-docker` and `build/.cache/cmake-docker`) from host build caches, preventing host-compiled build scripts from being executed under container dynamic linkers.
* **Native Target Platform Inheritance:** Native subprojects inherit target platforms from `profiles.<name>.platforms`.

> [!NOTE]
> Containerized compilation is not the most optimal or lightweight mechanism for cross-compilation compared to hermetic native Zigbuild and targeted sysroots, but it is practical and sufficient for complex native dependencies with extensive system library requirements.
