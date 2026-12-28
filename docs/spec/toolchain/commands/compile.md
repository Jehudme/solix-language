# `solix compile`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/compile.rs`](../../../../crates/solix-toolchain/src/commands/compile.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix compile` subcommand compiles Solix source files directly into a standalone `.slxb` bytecode container without invoking native Cargo/CMake builders or creating a `.slxp` ZIP archive. It supports compiling raw `.slx` files or directories (`solix compile source <FILES...>` and the top-level fallback `solix compile <SOURCES...>`) as well as compiling a manifest project's configured source tree into `binaries.slxb` (`solix compile package [PATH]`).

> [!NOTE]
> `solix compile` maps CLI flags directly onto `CompilationOptions` as specified in [Compilation Options](../../compilation/inputs/compilation_options.md) and emits binary containers conforming to [SLXB Format](../../compilation/outputs/slxb_format.md). For full project packaging with native Rust/C/C++ libraries and resources, use [`solix build`](build.md).

## Synopsis

```bash
solix compile <SOURCES...> [OPTIONS]
solix compile source <FILES...> [OPTIONS]
solix compile package [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `<SOURCES...>` / `<FILES...>` (`compile`, `compile source`): Required `.slx` source files or directories (walked recursively in sorted order).
- `[PATH]` (`compile package`): Optional package root directory containing `manifest.yaml` (default: `.`).

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `-o`, `--output` | `<PATH>` | `<name>.slxb` (`source`), `binaries.slxb` (`package`) | `all` | Destination path for the compiled `.slxb` bytecode container. |
| `-p`, `--profile` | `<PROFILE>` | `release` | `all` (`-p` on `package` only) | Target build profile (`debug`, `release`, or `test`). |
| `--deps-source` (`--deps-file` on `source`) | `<PATH>` (repeatable) | `[]` | `compile`, `source` | Raw `.slx` source dependencies to include in compilation. |
| `--deps-package` | `<SLXP>` (repeatable) | `[]` | `compile`, `source` | Package archive dependencies (`.slxp`) whose API interfaces are extracted. |
| `--deps-binaries` | `<SLXB>` (repeatable) | `[]` | `compile`, `source` | Standalone `.slxb` binary dependencies whose API interfaces are extracted. |
| `-d`, `--deps` (`--dep`) | `<SPEC>` (repeatable) | `[]` | `compile`, `source` | Local-store package requirements in `<name>@<version>` format (e.g., `raylib@1.0.0`). |
| `-l`, `--deps-file` (`--lib`) | `<PATH>` (repeatable) | `[]` | `compile` (hidden `-l`/`--lib` on `source`) | Legacy library binary containers (`.slxb`) or archives (`.slxp`, `.slxarc`) for API extraction. |
| `-n`, `--name` | `<NAME>` | Manifest or inferred root | `compile`, `source` | Package or library identifier stamped into the binary header. |
| `-V`, `--version` | `<VER>` | `0.1.0` | `compile`, `source` | Package semantic version (inherits parent manifest version if left at default). |
| `--description` | `<TEXT>` | `None` | `compile`, `source` | Human-readable package description metadata. |
| `--emit-api` | `<PATH>` | `None` | `compile`, `source` | Write synthesized `.slx` public API interface source to disk. |
| `--check` | flag | `false` | `all` | Run syntax and semantic checks without emitting `.slxb` bytecode. |
| `--time` | flag | `false` | `all` | Print total wall-clock compilation duration in milliseconds. |
| `--metrics` | `[text\|json]` | `None` (`text` if flag has no value) | `all` | Print compiler throughput metrics and per-phase microsecond breakdown. |
| `--inline-threshold` | `<usize>` | `8` | `compile`, `source` | Statement-count limit for `AstInlinerPhase` (manifest profile overrides if unmodified). |
| `-e`, `--entry` | `<SYMBOL>` | `None` | `compile`, `source` | Explicit entry point function symbol (e.g., `main` or `app::Main::main`). |
| `--link` | `<dynamic\|static>` | `dynamic` | `compile`, `source` | Dependency linking mode for executable emission. |
| `--static` | flag | `false` | `compile`, `source` | Shorthand forcing `--link static` to merge dependency bytecode into one binary. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root directory. |
| `--install` (`--sync`) | flag | `false` | `compile`, `source` | Automatically install the resulting `.slxb` container into the local package store. |
| `-f`, `--force-install` (`--force`) | flag | `false` | `compile`, `source` | Overwrite an existing store installation when paired with `--install`. |
| `--no-verify` (`--ignore-checksum`) | flag | `false` | `all` | Bypass cryptographic SHA-256 checksum verification on resolved dependencies. |
| `--jit` | `<off\|tiered\|eager>` | Profile default | `all` | Stamp Cranelift JIT compilation mode into compiled functions. |
| `--thread-mode` | `<os\|fiber>` | Profile default (`os`) | `all` | Stamp preferred guest `new Thread()` execution mode into compiled `.slxb` header flags. |
| `--heap-size` | `<SIZE>` | Profile default (`None`) | `all` | Stamp recommended dynamic heap size hint (e.g. `64MB`, `256MB`, `1GB`) into compiled SLXB 1.6+ headers. |
| `--rate-limit` | `<OPS_PER_SEC>` | Profile default (`None`) | `all` | Stamp recommended bytecode rate limit (ops per second; must be `> 0`) into compiled SLXB 1.7+ headers. |
| `--kind` | `<executable\|library>` | Profile / inferred | `all` | Explicit compilation target kind (applies default `embed_ast` and `strip_dead_code`). |
| `--embed-ast` / `--no-embed-ast` | mutually exclusive flags | Target-kind default | `all` | Force embedding or omitting `SLXAST01` export AST metadata for downstream imports. |
| `--strip-dead-code` / `--no-strip-dead-code` | mutually exclusive flags | Target-kind default | `all` | Force enabling or disabling pre-emission AST dead-code pruning (requires a valid entrypoint). |
| `--docs` / `--no-docs` | mutually exclusive flags | Profile default (`false`) | `all` | Force enabling or disabling `CompilationOptions::docs` for package documentation bundling. |
| `--disasm` | flag | `false` | `all` | Emit a companion human-readable `.slxasm` bytecode disassembly alongside `.slxb`. |

## Behavioral Workflow

1. **Subcommand & Manifest Resolution:** Top-level `solix compile <SOURCES...>` delegates directly to `compile source`. In `compile source`, the driver expands directory inputs recursively in sorted order and walks upward from the first source file (stopping at `.git` or the user's home directory) to inherit metadata, profile defaults, and dependencies from an enclosing `manifest.yaml` unless overridden on the CLI. In `compile package`, the driver locates `manifest.yaml` under `[PATH]`, resolves `--profile` (default `release`), and collects all `.slx` files listed in the profile's `sources`.
2. **Store Bootstrap & Dependency Linking:** Bundled first-party packages are verified in the active store (`--pkg-dir` or `~/.solix/packages/`), and `ClientModuleSolver` resolves declared dependencies with SHA-256 verification enabled unless `--no-verify` is passed. Passing `--static` or `--link static` merges dependency bytecode statically into the output binary.
3. **Pipeline Execution & Outputs:** `CompilationPipeline::check()` executes when `--check` is active; otherwise `CompilationPipeline::for_profile(profile)` runs through optimization and bytecode emission, writing `.slxb` (plus optional `.slxasm` via `--disasm` and `.slx` headers via `--emit-api`).
4. **Post-Emit Hooks & Exit Codes:** When `--install` is set on `compile source`, the emitted container is registered in the local package store (overwriting only if `-f` is supplied). The command exits with code `0` on success and non-zero if any manifest, dependency, lexer, parser, binder, or emission error occurs.

> [!CAUTION]
> Using `--no-verify` (`--ignore-checksum`) disables SHA-256 verification of dependency binaries and archives. Only use this flag in trusted local development environments.

## Usage Examples

Compile standalone source files into a statically linked executable with disassembly:

```bash
solix compile src/main.slx --static --disasm -o app.slxb
```

```text
Compiled 'app.slxb' (profile: release, link: static)
Wrote disassembly to 'app.slxasm'
```

Compile a manifest project's `debug` profile and emit machine-readable phase metrics:

```bash
solix compile package . --profile debug --metrics json
```

```json
{
  "profile": "debug",
  "total_duration_us": 4120,
  "phases": { "lexing_us": 210, "parsing_us": 580, "binding_us": 1640, "emission_us": 1690 }
}
```

Compile a library with embedded `SLXAST01` metadata, synthesize its public API header, and install it into the local store:

```bash
solix compile source src/ --kind library --embed-ast --name mathkit -V 1.0.0 --emit-api mathkit_api.slx --install --force
```

```text
Compiled 'mathkit.slxb' (kind: library, embed_ast: true)
Wrote API interface to 'mathkit_api.slx'
Installed package 'mathkit@1.0.0' into ~/.solix/packages/
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md): Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md): Documents top-level `clap` parsing and command routing.
- [Compilation Options](../../compilation/inputs/compilation_options.md): Maps CLI compilation flags to `CompilationOptions` fields.
- [SLXB Format](../../compilation/outputs/slxb_format.md): Specifies the emitted `.slxb` binary container layout.
- [SLXAST Metadata](../../compilation/outputs/slxast_metadata.md): Explains the `SLXAST01` export metadata controlled by `--embed-ast` and `--no-embed-ast`.
- [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md): Documents the `.slxasm` output produced by `--disasm`.
- [Telemetry](../cli/telemetry.md): Defines the compiler metrics schema emitted by `--metrics`.

### Used By / Referenced From
- [Commands Index](README.md): Lists `solix compile` as the direct `.slxb` bytecode compilation command.
- [CLI Overview Guide](../../../guide/03_cli_overview.md): Demonstrates standalone `.slx` compilation with `solix compile`.
