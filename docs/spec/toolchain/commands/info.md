# `solix info` — Container, Disassembly & API Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/info.rs`](../../../../crates/solix-toolchain/src/commands/info.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix info` subcommand is the toolchain's read-only introspection utility for inspecting compiled Solix artifacts, installed packages, and project workspaces. Rather than requiring developers to extract ZIP archives manually or decode binary headers to verify build profiles, cryptographic digests, or exported interfaces, `solix info` presents a unified diagnostic view across `.slxb` bytecode containers, `.slxp` (and legacy `.slxarc`) package archives, and project root directories containing `manifest.yaml`.

Mechanically, `execute_info` resolves the positional `<TARGET>` by checking the local filesystem first and falling back to the [Package Registry](../store/registry.md) inside the active store directory. When the target exists on disk as a file, `solix info` also cross-references the registry by canonicalized path so that registered build profiles and original source directories appear alongside container metadata. Depending on whether the target resolves to a directory, a package archive, or a standalone [`.slxb` Bytecode Container](../../compilation/outputs/slxb_format.md), the command dispatches to project inspection, `SlxpPackage::inspect`, or `BinaryProgram::from_bytes`, and formats the result as a human-readable summary, structured JSON (`--json`), reconstructed `.slx` API headers (`--api`), or human-readable bytecode disassembly (`--disasm`).

> [!NOTE]
> For the binary wire layout of `.slxb` sections decoded by `solix info`, see [`.slxb` Bytecode Container Format](../../compilation/outputs/slxb_format.md). For how `solix info` verifies cached extraction state under `~/.solix/cache/`, see [Package Cache](../store/package_cache.md).

## Synopsis & Target Resolution

```bash
solix info <TARGET> [-o, --output <PATH>] [--json] [--api] [--disasm] [--pkg-dir <DIR>]
```

The required `<TARGET>` argument accepts a filesystem path to a `.slxb` binary, a `.slxp` or `.slxarc` package archive, a project root directory, or an installed package specifier (`<name>` or `<name>@<version>`). When `<TARGET>` does not exist on the filesystem, `solix info` loads or synchronizes `registry.json` from the store root—defaulting to `~/.solix/` or overridden via `--pkg-dir <DIR>`—and looks up the package record to locate its installed `artifact_path`. If neither a matching file nor a registered package exists, the command aborts with an error naming both the missing target and the searched store directory.

When `<TARGET>` resolves to a directory, `execute_project_dir_info` explicitly rejects `build` or `stage` directories to prevent inspecting transient intermediate outputs; callers must point `<TARGET>` at the project root containing `manifest.yaml` (or `manifest.toml`) instead. For valid project directories, `solix info` parses the manifest, resolves every declared profile (`release`, `debug`, `test`, or custom profiles) with its optimization level, inlining threshold, expanded target platforms, entrypoint, static-link flag, sources, dependencies, and native libraries, and scans `build/<profile>/` for any compiled `.slxp`, `.slxarc`, or `.slxb` artifacts.

## Inspection Modes & Output Flags

By default, `solix info` writes a formatted text summary to standard output. For `.slxb` binaries, `format_info_summary` prints the file size, full SHA-256 digest, `Symbol Identity` (`<package_with_colons>#<16-char-sha256-prefix>`), package name and version, target kind, build profile, static space size, native shared library SHA-256 checksums, declared classes (instance size and vtable slot count), compiled functions (parameter count, register count, instruction count), and the export manifest. For `.slxp` and `.slxarc` archives, `format_slxarc_info_summary` additionally reports bundled platforms under `bin/` and `lib/`, supported platforms from the manifest, `main` and `test` entry points, archive file entries with uncompressed and compressed sizes, and whether the archive's extracted binary in `~/.solix/cache/` matches the archive's SHA-256 digest.

Passing `--json` switches any of the three target kinds (`.slxb`, `.slxp`/`.slxarc`, or project directory) to pretty-printed JSON output suitable for CI scripts and build automation. The JSON schema preserves exact byte sizes, SHA-256 digests, symbol identities, manifest structures, contained file entries, and per-binary function/class counts without truncation.

Passing `--api` reconstructs the public Solix interface source (`.slx`) from each binary's embedded `export_manifest.api_header`, falling back to `extract_api_manifest` and `manifest_to_source` when a binary does not carry a pre-rendered header. This mode is useful for auditing the exact public surface exposed by a dependency without inspecting its implementation sources. See [`SLXAST01` Metadata](../../compilation/outputs/slxast_metadata.md) for how embedded export ASTs and API manifests are generated during compilation.

Passing `--disasm` invokes `disassemble_program` on the decoded `.slxb` binary (or across every contained binary in a `.slxp` archive), printing register-level bytecode instructions, constant pool indices, and function headers. The exact mnemonic syntax and instruction formatting rules are specified in [`.slxasm` Disassembly](../../compilation/outputs/slxasm_disassembly.md).

Passing `-o <PATH>` or `--output <PATH>` redirects the selected output (summary text, JSON, reconstructed API, or disassembly) to a file on disk instead of standard output, creating any missing parent directories automatically and printing a confirmation line (`Info written to <PATH>`).

> [!TIP]
> When auditing a newly built library package before publishing, combine `--api` and `--output` (`solix info build/release/mylib.slxp --api -o api_preview.slx`) to review the exact public declarations that downstream dependents will import.

## Usage Examples

Inspecting a compiled `.slxb` executable prints its identity, class layouts, and function metrics directly to the terminal:

```bash
solix info build/release/app.slxb
```

```text
=== Solix Binary Container Inspection (.slxb) ===
Binary:           build/release/app.slxb
File Size:        18.42 KiB (18862 bytes)
SHA-256:          9f3c2a1b...
Symbol Identity:  my_app#9f3c2a1b4e7d0123
Package:          my_app v0.1.0
Target Kind:      executable
Build Profile:    release
Exported Symbols: 0
Static Space:     16 bytes

--- Declared Classes (1) ---
  • my_app::Main (instance_size: 8B, vtable_slots: 1)

--- Compiled Functions (2) ---
  • my_app::Main::main (params: 0, registers: 4, instructions: 12)
```

To inspect an installed package from a custom store root as JSON or disassemble its bytecode, pass `--pkg-dir`, `--json`, or `--disasm`:

```bash
solix info mylib@1.2.0 --pkg-dir /opt/solix-store --json
solix info build/debug/app.slxb --disasm -o app.slxasm
```

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix info` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing, `--version`, and clap argument parsing for `InfoArgs`.
- [Package Registry](../store/registry.md) — Governs `registry.json` lookup when `<TARGET>` is given as an installed package name.
- [Package Cache](../store/package_cache.md) — Defines the SHA-256-verified extraction cache under `~/.solix/cache/` reported in archive cache status.
- [`.slxb` Bytecode Container Format](../../compilation/outputs/slxb_format.md) — Specifies the binary header, sections, and `ExportManifest` decoded by `solix info`.
- [`.slxasm` Disassembly](../../compilation/outputs/slxasm_disassembly.md) — Specifies the human-readable bytecode disassembly syntax emitted by `--disasm`.
- [`SLXAST01` Metadata](../../compilation/outputs/slxast_metadata.md) — Specifies the embedded export AST and API manifest format rendered by `--api`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix info` as the primary artifact and package inspection command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix info` in the user-facing CLI walkthrough.
