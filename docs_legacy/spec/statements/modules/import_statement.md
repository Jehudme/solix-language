# ImportStatement

## 1. Overview & Purpose

An `ImportStatement` brings external types or entire package namespaces into the current file's scope so you can refer to them without typing verbose qualified names:
- **Selective Import**: `import std.collections.List;` (imports only `List`).
- **Wildcard Import**: `import std.io.*;` (imports all symbols in `std.io`).

Imports are processed purely at compile time during symbol resolution and produce **zero runtime bytecode**.

---

## 2. Compilation & Runtime Mechanics (With Real Bytecode)

### How It Compiles
1. Prior to binding, dependency resolution populates the pre-compile `visible_packages` dictionary from the project's direct dependencies plus any transitive dependencies reachable through an unbroken `visibility: public` chain. Source `.slx` imports never specify versions, profiles, or hashes inline — they look up package roots directly in `visible_packages` (while `private` transitive dependencies stay isolated).
2. In Pass 1a, the compiler parses import directives and populates the translation unit's import table.
3. When the binder encounters an unqualified identifier (e.g. `List`), it checks:
   - Current lexical block & class members.
   - Declarations within the current package.
   - Selective imports.
   - Wildcard imports.
4. If an identifier matches symbols in multiple wildcard-imported packages, the compiler flags an ambiguity error.
