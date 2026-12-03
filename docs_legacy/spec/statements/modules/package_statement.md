# PackageStatement

## 1. Overview & Purpose

A `PackageStatement` (`package name.subname;`) defines the namespace boundary for all declarations in a source file. It prevents global name collisions between libraries and structures the codebase into hierarchical modules.

In Solix:
- A file may declare at most one package statement, and it **must be the very first non-comment statement**.
- **Root-Package Ownership (`E0326`):** The compiler establishes a root package from `manifest.yaml` `configuration.name`, `--name`, or standalone source inference / file stem. Every source file declaring `package ...;` must match that root package (`my_app`) or a subpackage beneath it (`my_app.physics`); declaring an unrelated root prefix (e.g. `package other;`) fails binding with `E0326`. Files that omit a `package` statement automatically inherit the root package.
- All top-level classes, interfaces, enums, functions, and global statics declared in the file are canonicalized with `::` separation in bytecode (e.g. `my_app::physics::Body`).
- A package statement is a compile-time directive: it emits **zero bytecode instructions** and incurs zero runtime memory overhead.

---

## 2. Compilation & Runtime Mechanics (With Real Bytecode)

### How It Compiles
During Pass 1 (`pass1_symbol_discovery`) and Pass 2 (`pass2_type_hierarchy`):
1. The compiler validates root-package ownership (`E0326`) and registers the effective package in `known_packages`.
2. The canonical `"::"`-qualified package prefix is stamped onto every declared symbol (`package::Symbol`).
3. Compiler-synthesized or special members reserve `@`-prefixed names (`<pkg>::@init`, `<pkg>::Class::@ctor`, `<pkg>::Class::@dtor`, `<pkg>::Class::@op_<token>`, `<pkg>::@lambda_<id>`).
4. **Bytecode Output**: None. Packages exist strictly as compile-time and symbol-table metadata.
