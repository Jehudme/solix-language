# `solix compile` — Source File Compilation

The `compile` subcommand compiles one or more Solix source files (`*.slx`) into an executable binary container (`*.slxb`), performing lexing, parsing, multi-pass type binding, semantic analysis, optimization, 64-bit Register VM bytecode emission, and checked container serialization (`BinaryProgram::try_to_bytes()`).

---

## Synopsis

```bash
solix compile source <sources...> [options]
solix compile package [path] [options]
```

---

## Positional Arguments

| Argument | Type | Required | Description |
|---|---|---|---|
| `<sources...>` | Paths | **Yes** (for `source`) | One or more `.slx` source file paths or directories containing Solix source code. |
| `[path]` | Path | Optional (for `package`) | Package directory containing `manifest.yaml` (defaults to current directory). |

---

## Options & Flags

| Option | Shorthand | Type | Default | Description |
|---|---|---|---|---|
| `--output <file>` | `-o` | Path | `<name>.slxb` | Destination file path for the compiled `.slxb` binary container. |
| `--deps <spec>` | `-d` | String (Repeated) | `[]` | Package dependency requirements formatted as `<name>[:<profile>][@<version>]` (e.g. `-d raylib:release@5.5.0`). |
| `--deps-source <path>` | | Path (Repeated) | `[]` | Additional Solix source file or directory dependencies to compile against. |
| `--deps-package <path>` | | Path (Repeated) | `[]` | Package archive or package directory dependencies to link against. |
| `--deps-binaries <path>` | | Path (Repeated) | `[]` | Precompiled `.slxb` binary containers to link against. |
| `--deps-file <path>` | `-l` | Path (Repeated) | `[]` | Paths to external `.slxb` binaries or `.slxp` packages whose API interfaces should be extracted and linked (visible alias `--lib`). |
| `--name <name>` | `-n` | String | (Derived from sources) | Package or module identifier name. |
| `--version <semver>` | `-V` | String | `"0.1.0"` | Semantic version string embedded into binary container metadata. |
| `--description <desc>` | | String | `""` | Human-readable package description. |
| `--profile <mode>` | | String | `"release"` | Target compilation profile: `debug`, `release`, or `test`. |
| `--entry <symbol>` | `-e` | String | None | Explicit entry point function symbol (e.g. `-e Main::main`). |
| `--emit-api <file.slx>` | | Path | None | Synthesizes and writes the public interface API declarations to a `.slx` file. |
| `--check` | | Flag | `false` | Executes lexical, grammatical, and semantic binder checks without emitting bytecode. |
| `--time` | | Flag | `false` | Prints wall-clock elapsed duration for each compiler pipeline phase. |
| `--metrics [<format>]` | | Optional String | None (`text` if flag only) | Prints compiler throughput metrics and phase duration breakdown formatted as `text` or `json`. |
| `--inline-threshold <N>` | | Integer | `8` | Maximum statement threshold for `AstInlinerPhase` function inlining. |
| `--link <mode>` | | String | `"dynamic"` | Linking mode for dependencies and emission: `dynamic` (default) or `static`. |
| `--static` | | Flag | `false` | Shorthand for static linking mode (`--link static`), merging dependencies into a single self-contained binary. |
| `--no-verify` | | Flag | `false` | Bypasses dependency cryptographic SHA-256 checksum verification (visible alias `--ignore-checksum`). |
| `--jit <mode>` | | String | Profile default | Stamps per-function Cranelift JIT mode (`off`, `tiered`, or `eager`) into compiled functions. |
| `--kind <executable\|library>` | | String | `"executable"` | Explicit compilation target kind (`executable` requires an entrypoint and omits `embed_ast` by default; `library` embeds export AST by default). |
| `--embed-ast` | | Flag | Derived from `kind` | Embeds `SLXAST01` export AST metadata so downstream projects can import this binary. |
| `--no-embed-ast` | | Flag | Derived from `kind` | Omits `SLXAST01` export AST metadata (`E0325` if imported downstream). |
| `--strip-dead-code` | | Flag | `true` (`executable` + `release`), else `false` | Prunes unreachable local declarations at AST level before emission (fails with `E0310` if no entrypoint exists). |
| `--no-strip-dead-code` | | Flag | Derived from `kind` | Disables pre-emission AST dead-code pruning. |
| `--disasm` | | Flag | Profile default | Writes human-readable `.slxasm` register VM disassembly alongside the emitted `.slxb`. |
| `--pkg-dir <dir>` | | Path | `~/.solix/packages` | Root directory override for resolving package dependencies. |
| `--install` | | Flag | `false` | Automatically installs the compiled binary container into the local package store upon success (alias `--sync`). |
| `--force-install` | `-f` | Flag | `false` | Overwrites existing package artifacts when `--install` is active (alias `--force`). |

> [!NOTE]
> `solix compile package [path]` accepts `[path]` (default `.`), `-p/--profile`, `-o/--output`, `--pkg-dir`, `--check`, `--time`, `--metrics`, `--jit`, `--kind`, `--embed-ast`, `--no-embed-ast`, `--strip-dead-code`, `--no-strip-dead-code`, `--disasm`, and `--no-verify`.

---

## Compiler Pipeline Architecture

When `solix compile` executes, sources pass through the unified compiler pipeline:

```mermaid
flowchart LR
    A["Source Files (*.slx)"] --> B["LexerPhase<br>(Token Stream)"]
    B --> C["ParserPhase<br>(AST Construction)"]
    C --> D["Dependency & API Solver<br>(External Manifests)"]
    D --> E["Binder Passes 1-3<br>(Symbols, Types, Monomorphization)"]
    E --> F["AstInlinerPhase<br>(Threshold <= 8)"]
    F --> G["Register Emitter<br>(64-Bit Register VM)"]
    G --> H["Binary Container (*.slxb)"]
```

---

## Linking Modes

### Dynamic Linking (`--link dynamic`, Default)
External symbols from packages declared via `--deps` or `--lib` are resolved as external references. The emitted `.slxb` container records external module and symbol dependencies, resolving them dynamically at runtime via the `ClientModuleSolver`.

### Static Linking (`--link static` or `--static`)
External symbols and classes from dependencies are fully merged into the output `.slxb` container, followed by Dead-Code Elimination (DCE). The resulting container has zero runtime package store dependencies.

---

## Upward Manifest Auto-Discovery

When compiling individual source files located within a Solix project workspace without specifying explicit project flags:
* `solix compile` searches upward up to 12 directory levels from the first source file for an enclosing `manifest.yaml` (or legacy `manifest.toml`).
* If found and `--deps` is not specified on the CLI, dependencies declared under `profiles.<profile>.dependencies` (or legacy `[dependencies]`) are automatically loaded into compilation.
* If `--name` is omitted, the package name is inherited from `configuration.name`.
* If `--entry` is omitted, the entry point is inherited from `profiles.release.entrypoint` (or active profile).
* Project version and description are also inherited from `[configuration]` when CLI defaults or empty values are provided.

This enables standalone compilation, toolchain testing, and editor disassembly inspection of individual project files without requiring manual specification of all transitive package dependencies.

---

## Exit Codes

| Exit Code | Classification | Meaning |
|---|---|---|
| `0` | Success | Compilation completed and `.slxb` container emitted. |
| `1` | Error | Lexical, syntactic, binder type error, or file resolution failure. |

---

## Examples

### 1. Basic Compilation
```bash
solix compile src/main.slx -o bin/app.slxb
```

### 2. Multi-File Compilation with Dependencies
```bash
solix compile src/app.slx src/utils.slx -d raylib@1.0.0 -o bin/game.slxb
```

### 3. Syntax and Type Check Only
```bash
solix compile src/main.slx --check
```

### 4. Static Linking with Performance Telemetry
```bash
solix compile src/main.slx -d math_utils@0.2.0 --static --metrics
```
