# `solix new` — Project & Native Subproject Scaffolding

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/new.rs`](../../../../crates/solix-toolchain/src/commands/new.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix new` subcommand scaffolds either a declarative Solix package project (`solix new <PATH>` or `solix new package <PATH>`) or a dual-mode native Rust, C11, or C++17 subproject (`solix new native <NAME>`). Generated projects include `manifest.yaml` with `release`, `debug`, and `test` profiles, starter `.slx` source and test files, `.gitignore`, and optional native FFI bridge boilerplate.

> [!NOTE]
> For the generated `manifest.yaml` schema, see [Manifest Schema](../../compilation/project_config/manifest_schema.md). To initialize only `manifest.yaml` inside an existing source directory, use [`solix init`](init.md).

## Synopsis

```bash
solix new <PATH> [OPTIONS]
solix new package <PATH> [OPTIONS]
solix new native <NAME> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `<PATH>` (`new`, `new package`): Target directory path for the new Solix project.
- `<NAME>` (`new native`): Canonical native module identifier (converted to `PascalCase` for the Solix class prefix and `snake_case` for the default directory/package name).

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `--name` | `<NAME>` | Directory basename (`package`); `snake_case(<NAME>)` (`native`) | `all` | Explicit package name (or Cargo/CMake identifier under `new native`). |
| `--version` | `<VER>` | `0.1.0` | `all` | Initial semantic version string. |
| `--description` | `<TEXT>` | `"A Solix project"` (`new`), `"A Solix package"` (`package`), `"Dual-mode native library for Solix"` (`native`) | `all` | Human-readable project or native library description. |
| `--license` | `<SPDX>` | `Apache-2.0` | `all` | SPDX license identifier. |
| `--author` | `<AUTHOR>` (repeatable) | `[]` | `all` | Author entry recorded in `manifest.yaml`, `Cargo.toml`, or `CMakeLists.txt`. |
| `--main` | `<ENTRY>` | `Main::main` | `new`, `package` | Main application entrypoint symbol. |
| `--test` | `<ENTRY>` | `TestRunner::test` | `new`, `package` | Test suite entrypoint symbol. |
| `--lib` | flag | `false` | `new`, `package` | Generate a library package (`kind: library`, `src/lib.slx`) instead of an application (`src/main.slx`). |
| `--native` | `[rust\|c\|cpp]` | `None` (`rust` if flag has no value) | `new`, `package` | Scaffold an accompanying native bridge subproject. Conflicts with `--no-native`. |
| `--no-native` | flag | `false` | `new`, `package` | Explicitly omit native bridge scaffolding. Conflicts with `--native`. |
| `--no-std` (`--no-default-deps`) | flag | `false` | `new`, `package` | Do not automatically add the `solix` standard library dependency (`github: "Jehudme/solix-standart"`). |
| `-d`, `--deps` | `<SPEC>` (repeatable) | `[]` | `new`, `package` | Add dependencies (`pkg@ver`, `pkg:ver`, `pkg=ver`, or bare `pkg` defaulting to `"*"`). |
| `--ci` | flag | `false` | `new`, `package` | Generate a GitHub Actions release workflow (`.github/workflows/release.yml`). |
| `-p`, `--project` | `<DIR>` | `.` (when `--output` omitted) | `native` | Existing Solix project root containing `manifest.yaml`. |
| `--lang` (`--backend`) | `<rust\|c\|cpp>` | `rust` | `native` | Native backend language: `rust` (Cargo), `c` (CMake C11), or `cpp` (CMake C++17). |
| `-o`, `--output` | `<DIR>` | `<project>/natives/<pkg>` | `native` | Output directory for the generated native subproject. |
| `--platforms` | `<LIST>` (comma-separated / repeatable) | Profile default | `native` | Target OS/architecture platforms recorded in `manifest.yaml`. |
| `--profile` | `<LIST>` (comma-separated / repeatable) | `release`, `debug` | `native` | Manifest profile(s) to register the native subproject under (supports `all`). |
| `--no-register` | flag | `false` | `native` | Scaffold native files without updating `manifest.yaml`. |
| `--force` | flag | `false` | `all` | Overwrite an existing `manifest.yaml` (or `Cargo.toml`/`CMakeLists.txt` in `native`). |

## Behavioral Workflow

1. **Package Scaffolding (`new` / `new package`):** Top-level `solix new <PATH>` delegates directly to `solix new package <PATH>`. Passing `.` derives the project name from the canonicalized directory name, and project names must start with an alphabetic character and yield a valid Solix identifier. If a manifest already exists in `<PATH>`, the command aborts unless `--force` is passed. It writes `manifest.yaml` using `&sources` and `&dependencies` YAML anchors, pins the bundled `solix` standard library unless `--no-std` is set, and emits either `src/main.slx` (using `--main`, default `Main::main`) or `src/lib.slx` (`<PascalCaseName>Api` when `--lib` is set) alongside starter tests (using `--test`, default `TestRunner::test`) and `.gitignore`. When `--native [LANG]` is enabled, it additionally generates `bin/<triple>/.gitkeep` folders, scaffolds `natives/<snake_name>_bridge/`, wires `MathBridge::fast_add`, and sets `release` platforms to `host`.
2. **Dual-Mode Native Scaffolding (`new native`):** Generates a Rust (`Cargo.toml` with `solix-native = ["dep:solix-ffi"]` and `cdylib`+`rlib` target `__native_<pkg>`) or C/C++ (`CMakeLists.txt` gating `__native_<pkg>` behind `-DSOLIX_NATIVE_BUILD=ON`) subproject that compiles both standalone (`cargo test` / standard CMake) and as a Solix VM plugin exporting `solix_register_natives`. Unless `--no-register` is passed, it registers the native entry in the discovered `manifest.yaml` under `--profile` (default `release`, `debug`, and `test`).
3. **Exit Codes:** Exits with `0` once all template files are written and registered; exits non-zero if a target sentinel file already exists without `--force`, if an invalid language token is supplied, or if `--project` lacks a manifest.

## Usage Examples

Create a new Solix application project:

```bash
solix new hello_world --author "Ada Lovelace"
```

```text
Created Solix project 'hello_world' at './hello_world'
  manifest.yaml
  src/main.slx
  tests/test_main.slx
```

Create a freestanding library package with an accompanying C++17 native bridge:

```bash
solix new package audio_dsp --lib --no-std --native cpp
```

```text
Created Solix library package 'audio_dsp' with C++ native bridge at './audio_dsp'
```

Add a dual-mode Rust native subproject into an existing Solix project and register it in `manifest.yaml`:

```bash
solix new native crypto_hash --project ./hello_world --lang rust --platforms linux,macos
```

```text
Scaffolded Rust native library 'crypto_hash' at './hello_world/natives/crypto_hash'
Registered 'crypto_hash' in './hello_world/manifest.yaml' (profiles: release, debug)
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and global `--version` handling.
- [Manifest Schema](../../compilation/project_config/manifest_schema.md) — Defines the `manifest.yaml` structure generated by `solix new`.
- [Native Builders](../../compilation/bundling/native_builders.md) — Explains how `solix build` compiles the Cargo and CMake subprojects scaffolded by `solix new native`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix new` as the primary project and native scaffolding command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix new` in the getting-started developer workflow.
