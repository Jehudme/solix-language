# `solix info` — Container, Disassembly & API Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/info.rs`](../../../../crates/solix-toolchain/src/commands/info.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix info` subcommand is the toolchain's read-only introspection utility for inspecting compiled `.slxb` bytecode containers, `.slxp` (and legacy `.slxarc`) package archives, project root directories containing `manifest.yaml`, and installed local-store packages. It renders human-readable summaries, structured JSON, reconstructed public `.slx` API headers, or register-level bytecode disassembly.

> [!NOTE]
> For the binary wire layout decoded by `solix info`, see [`.slxb` Bytecode Container Format](../../compilation/outputs/slxb_format.md). For cached extraction verification under `~/.solix/cache/`, see [Package Cache](../store/package_cache.md).

## Synopsis

```bash
solix info <TARGET> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `<TARGET>`: Required path to a `.slxb` binary, `.slxp`/`.slxarc` archive, project root directory, or installed package specifier (`<name>` or `<name>@<version>`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `-o`, `--output` | `<PATH>` | `stdout` | Redirect rendered inspection output to a file (creating parent directories automatically). |
| `--json` | flag | `false` | Emit untruncated inspection metadata as pretty-printed JSON. |
| `--api` | flag | `false` | Reconstruct and print the public Solix API interface source (`.slx`) from embedded export metadata. |
| `--disasm` | flag | `false` | Disassemble bytecode instructions for the `.slxb` binary or all binaries inside a `.slxp` archive. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory queried for installed package lookups. |

## Behavioral Workflow

1. **Target Resolution:** Checks the local filesystem first; when `<TARGET>` is a file, cross-references `registry.json` by canonical path to include registered build profiles and source directories. If `<TARGET>` does not exist on disk, loads or synchronizes [Package Registry](../store/registry.md) under `--pkg-dir` (or `~/.solix/packages/`) and resolves the matching `artifact_path`.
2. **Directory Guard & Mode Dispatch:** When `<TARGET>` is a directory, `build` and `stage` subdirectories are explicitly rejected to avoid inspecting transient intermediates; valid project roots parse `manifest.yaml`, resolve every profile, and list compiled artifacts under `build/<profile>/`. For `.slxb` containers, reports file size, full SHA-256 digest, `Symbol Identity` (`<package>::#<16-char-sha256-prefix>`), target kind, profile, static space size, native checksums, declared classes, compiled functions, and export manifest. For `.slxp`/`.slxarc` archives, additionally lists bundled platforms, entrypoints, archive entries with compressed/uncompressed sizes, and cache SHA-256 sync status.
3. **Output Formatting & Exit Codes:** Applies `--json`, `--api` (rendering `export_manifest.resolve_public_api_ast().render_api_signature_summary()`), or `--disasm` (`disassemble_program`). Writes to `-o <PATH>` (printing `Info written to <PATH>`) or `stdout`. Exits `0` on success and non-zero if the target cannot be resolved, is a disallowed transient directory, or fails container decoding.

> [!TIP]
> Combine `--api` and `-o` (`solix info build/release/mylib.slxp --api -o api_preview.slx`) before publishing a library to audit the exact public declarations exposed to downstream importers.

## Usage Examples

Inspect a compiled `.slxb` executable container:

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

Inspect an installed package from a custom store as JSON:

```bash
solix info mylib@1.2.0 --pkg-dir /opt/solix-store --json
```

```json
{
  "package": "mylib",
  "version": "1.2.0",
  "kind": "package",
  "sha256": "4a91e8c0..."
}
```

Disassemble a debug binary and write `.slxasm` to disk:

```bash
solix info build/debug/app.slxb --disasm -o app.slxasm
```

```text
Info written to app.slxasm
```

---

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
