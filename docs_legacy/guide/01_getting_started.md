# Getting Started with Solix

Solix is a statically typed, high-performance object-oriented programming language designed for predictable memory management through Automatic Reference Counting (ARC) and a register-based virtual machine.

This guide provides a practical, hands-on walkthrough for setting up the toolchain, scaffolding new projects, running code directly on-the-fly, building distributable packages (`.slxp`), inspecting binary containers (`.slxb`), and managing local dependencies with the `solix` CLI.

---

## Table of Contents

1. [Prerequisites & Building from Source](#prerequisites--building-from-source)
2. [CLI Toolchain Overview](#cli-toolchain-overview)
3. [Your First Project (`solix new`)](#your-first-project-solix-new)
   - [Application Project Layout](#application-project-layout)
   - [Scaffolding Libraries (`--lib`)](#scaffolding-libraries---lib)
   - [Pure Solix Projects (`--no-native`)](#pure-solix-projects---no-native)
4. [Instant Execution (`solix run`)](#instant-execution-solix-run)
5. [Compiling Standalone Binaries (`solix compile`)](#compiling-standalone-binaries-solix-compile)
6. [Building Projects (`solix build`)](#building-projects-solix-build)
7. [Running Tests (`solix run --test`)](#running-tests-solix-run---test)
8. [Inspecting Containers & Disassembly (`solix info`)](#inspecting-containers--disassembly-solix-info)
9. [Local Package Management (`install`, `list`, `uninstall`)](#local-package-management)
10. [Passing Arguments & Exit Code Propagation](#passing-arguments--exit-code-propagation)
11. [Next Steps & Further Reading](#next-steps--further-reading)

---

## Prerequisites & Building from Source

### Quick Installation (Prebuilt Binaries)

Install the official prebuilt Solix binary toolchain directly on Linux, macOS, or Windows:

#### Linux & macOS (Universal Shell Script)
```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.sh | sh
```

#### Windows (PowerShell)
```powershell
irm https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.ps1 | iex
```

> [!NOTE]
> All official release packages include first-party default libraries (`solix` standard library and `raylib` 2D graphics bindings) pre-bundled inside `assets/packages/`. On first run, Solix automatically bootstraps these libraries into your local package store (`~/.solix/packages`). You can also manually re-extract them at any time via `solix install --bundled --force`.

---

### Prerequisites & Building from Source

| Tool | Minimum Version | Purpose |
|---|---|---|
| Rust / Cargo | 1.80+ (Edition 2021/2024) | Compiler workspace, CLI toolchain, and Rust `solix-ffi` extensions |
| CMake + C11/C++17 Compiler | 3.20+ (Optional) | Dual-mode C/C++ native extensions using `solix::ffi` |
| Git | Recent version | Source version control |

### Clone and Build the Toolchain

```bash
git clone https://github.com/Jehudme/solix-language.git
cd solix-language
cargo build --release
```

After compilation finishes, the unified CLI executable is located at:
- **`target/release/solix`**

You can install the executable system-wide or add `target/release` to your `PATH`:

```bash
cargo install --path crates/solix-toolchain
```

Verify the installation:
```bash
solix --version
```

---

## CLI Toolchain Overview

The `solix` executable is the single entry point for all development tasks:

```bash
solix <subcommand> [options] [arguments...]
```

| Subcommand | Function | Reference |
|---|---|---|
| `new` | Scaffolds a project workspace (`manifest.yaml`, tests, optional `c`/`cpp`/`rust` native) or adds a native library via `solix new native` | [docs/spec/tools/cli/new.md](../spec/tools/cli/new.md) |
| `init` | Initializes a `manifest.yaml` in an existing directory without overwriting sources | [docs/spec/tools/cli/init.md](../spec/tools/cli/init.md) |
| `add` | Adds a package dependency to the project's `manifest.yaml` | [docs/spec/tools/cli/add.md](../spec/tools/cli/add.md) |
| `compile` | Directly compiles source files into executable bytecode (`.slxb`) | [docs/spec/tools/cli/compile.md](../spec/tools/cli/compile.md) |
| `build` | Builds multi-file projects into distribution packages (`.slxp`; uncompressed `Stored` for `debug`/`test`, `Deflated` for `release`) | [docs/spec/tools/cli/build.md](../spec/tools/cli/build.md) |
| `check` | Type-checks a Solix project without emitting bytecode | [docs/spec/tools/cli/check.md](../spec/tools/cli/check.md) |
| `test` | Compiles and runs discovered `test_*` functions or `TestRunner::test` | [docs/spec/tools/cli/test.md](../spec/tools/cli/test.md) |
| `run` | Executes bytecode containers, packages, or runs `.slx` files on-the-fly | [docs/spec/tools/cli/run.md](../spec/tools/cli/run.md) |
| `info` | Inspects container metadata, disassembles bytecode, or reconstructs APIs | [docs/spec/tools/cli/info.md](../spec/tools/cli/info.md) |
| `install` | Installs `.slxb` binaries or `.slxp` packages into the local package store | [docs/spec/tools/cli/install.md](../spec/tools/cli/install.md) |
| `uninstall` | Removes installed packages or specific versions from the local store | [docs/spec/tools/cli/uninstall.md](../spec/tools/cli/uninstall.md) |
| `list` | Lists all installed packages and versions | [docs/spec/tools/cli/list.md](../spec/tools/cli/list.md) |
| `export` | Exports a packaged `.slxp` bundle or standalone compiled `.slxb` binary | [docs/spec/tools/cli/export.md](../spec/tools/cli/export.md) |
| `clean` | Removes project build artifacts and intermediate caches | [docs/spec/tools/cli/clean.md](../spec/tools/cli/clean.md) |
| `fmt` | Formats Solix source files according to official style guidelines | [docs/spec/tools/cli/fmt.md](../spec/tools/cli/fmt.md) |
| `lsp` | Starts the Solix Language Server Protocol (LSP) service | [docs/spec/tools/cli/lsp.md](../spec/tools/cli/lsp.md) |
| `dap` | Starts the Solix Debug Adapter Protocol (DAP) service | [docs/spec/tools/cli/dap.md](../spec/tools/cli/dap.md) |
| `doc` | Generates static HTML or Markdown API documentation from source doc comments | [docs/spec/tools/cli/doc.md](../spec/tools/cli/doc.md) |
| `wiki` | Opens the bundled offline HTML documentation portal matching your `solix` version | [docs/spec/tools/cli/wiki.md](../spec/tools/cli/wiki.md) |

---

## Your First Project (`solix new`)

To scaffold a new Solix project:

```bash
solix new hello_solix
cd hello_solix
```

### Application Project Layout

By default, `solix new` generates a pure-Solix project structure with `manifest.yaml` configuration (pass `--native rust`, `--native c`, or `--native cpp` to scaffold a native bridge under `natives/`):

```text
hello_solix/
├── manifest.yaml             # Project metadata, YAML vars/profiles, natives & hooks
├── .gitignore                # Build and cache exclusion patterns
├── src/
│   └── main.slx              # Application entry point source
├── tests/
│   └── test_main.slx         # Automated test suite
├── resources/
│   └── config.txt            # Static application assets
└── natives/
    └── .gitkeep              # Optional native Rust (`solix-ffi`) or C/C++ (`solix::ffi`) subprojects
```

#### The Starter Source (`src/main.slx`)

```solix
package hello_solix;

import solix.io.Console;

public class Main {
    public static int32 main() {
        // Entry point for the 'hello_solix' Solix application.
        Console::println("Hello from hello_solix!");
        return 0;
    }
}
```

In Solix, executable programs define a `main` method (by default `Main::main`). The integer return value (`0` for success) is returned directly to the host operating system shell.

#### The Project Manifest (`manifest.yaml`)

```yaml
vars:
  sources: &sources
    - src
  dependencies: &dependencies
    solix:
      version: "2.2.1"
      profile: release

configuration:
  name: hello_solix
  version: "0.1.0"
  description: "A Solix project"
  license: "Apache-2.0"
  authors: []

profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
    sources: *sources
    platforms:
      - all
    dependencies: *dependencies

  debug:
    entrypoint: Main::main
    optimization_level: 0
    sources: *sources
    platforms:
      - host
    dependencies: *dependencies

  test:
    entrypoint: TestRunner::test
    optimization_level: 0
    sources:
      - src
      - tests
    platforms:
      - host
    dependencies: *dependencies
```

> [!NOTE]
> The default `solix` standard library dependency pinned in newly generated manifests tracks the active bundled `solix` library version in `bundled_manifest.json` (which releases independently from the `solix` toolchain crate SemVer). Pass `--no-std` to omit the default `solix` dependency, or `-d solix@<version>` to pin an explicit version.

> [!TIP]
> Pass `--native rust`, `--native c`, or `--native cpp` to `solix new` to generate a dual-mode native bridge subproject, or add one to an existing project later using `solix new native <name> --project . --lang <rust|c|cpp>`. See the [`manifest.yaml` Wiki](../wiki/manifest.md).

### Scaffolding Libraries (`--lib`)

When creating a reusable library rather than an executable application, supply the `--lib` flag:

```bash
solix new math_utils --lib
```

This generates `src/lib.slx` with package declaration instead of `src/main.slx`:

```solix
package math_utils;

public class MathUtilsApi {
    public static int32 add_numbers(int32 value_a, int32 value_b) {
        return value_a + value_b;
    }
}
```

### Pure Solix Projects (`--no-native`)

Pure Solix projects without native crates are the default; `--no-native` can also be passed explicitly to ensure no `natives/` subproject is created:

```bash
solix new simple_tool --no-native
```

---

## Instant Execution (`solix run`)

During development, you can execute Solix source files directly without a separate build step:

```bash
solix run src/main.slx
```

The runtime compiles `src/main.slx` into memory and launches the VM instantly.

You can also pass arguments to the application using `--`:

```bash
solix run src/main.slx -- --verbose --input data.txt
```

---

## Compiling Standalone Binaries (`solix compile`)

To compile source files directly into a standalone binary container (`.slxb`):

```bash
solix compile source src/main.slx -o bin/hello_solix.slxb
```

Execute the compiled container:
```bash
solix run bin/hello_solix.slxb
```

### Useful Compilation & Check Flags
- **`solix check` / `--check`**: Validates syntax, semantic types, dependency visibility (`E0327`/`E0328`), and root package ownership (`E0326`) without writing `.slxb` output:
  ```bash
  solix check
  solix compile source src/main.slx --check
  ```
- **`--link static` / `--link dynamic`**: Controls whether dependencies are embedded statically (`static`) into a single binary or linked externally (`dynamic`).
- **`--kind executable|library` & `--embed-ast` / `--strip-dead-code`**: Configures target kind (library builds embed `SLXAST01` API metadata without requiring a `main` entrypoint; executable release builds prune unreachable local declarations unless disabled).
- **`--jit off|tiered|eager` & `--disasm`**: Configures Cranelift JIT mode stamped into the `.slxb` binary and optionally emits `.slxasm` disassembly artifacts.
- **`--metrics`**: Prints compiler throughput and phase timings (`text` or `json`):
  ```bash
  solix compile source src/main.slx --metrics
  ```

### Dependency Visibility (`solix add --visibility`)
Dependencies in `manifest.yaml` default to `visibility: private` (encapsulated within your crate/library). When authoring a `kind: library` package whose public API exposes types from a dependency, declare an unbroken chain of `visibility: public` via `solix add` or `manifest.yaml`:
```bash
solix add math_utils@0.1.0 --visibility public
```
If a library exports a private dependency type in a `public` signature (`E0328`) or re-exports conflicting versions along public chains (`E0327`), `solix check` and `solix build` reject the build at compile time.

---

## Building Projects (`solix build`)

For projects with `manifest.yaml` (or legacy `manifest.toml`), use `solix build` to execute `pre_compile` hooks, auto-detect and build CMake/Cargo native extensions, stage resources, compile Solix source code, and assemble a single distributable package container (`.slxp`):

### 1. Debug Build
```bash
solix build --debug
```
Creates: `build/debug/hello_solix.slxp` (uncompressed `Stored` ZIP entries for fast iterative builds).

### 2. Optimized Release Build (Default)
```bash
solix build
# or explicitly: solix build --release
```
Creates: `build/release/hello_solix.slxp`.

### Running Built Packages
Execute the package directly with `solix run`:
```bash
solix run build/release/hello_solix.slxp
```

The VM runtime automatically extracts the manifest, stages native libraries in memory, configures resource access, and executes the active profile's `entrypoint` method (`Main::main` by default; omitting it on an `executable` binary raises `R0008`).

---

## Running Tests (`solix test`)

Every project scaffolded by `solix new` includes a test suite in `tests/test_main.slx`:

```solix
public class TestRunner {
    public static int32 test() {
        return 0;
    }
}
```

To build and run tests in one step:

```bash
solix test
# Or manually build & execute the test profile:
solix build --test
solix run --test build/test/hello_solix.slxp
```

---

## Inspecting Containers & Disassembly (`solix info`)

The `solix info` command inspects compiled `.slxb` binaries and `.slxp` package containers.

### Inspect Container Summary
```bash
solix info build/release/hello_solix.slxp
```

Displays package metadata, entry points, contained files with compressed and uncompressed byte sizes, and native shared libraries.

### Disassemble Virtual Machine Instructions (`--disasm`)
```bash
solix info build/release/hello_solix.slxp --disasm
```

Outputs the disassembled 64-bit Register VM opcodes (`Format A`, `Format B`, `Format Call`), registers, and constant pool entries.

### Extract Reconstructed API Declarations (`--api`)
```bash
solix info bin/hello_solix.slxb --api
```

Emits the public API interface source code (`.slx`) reconstructed directly from the binary's `ExportManifest`.

### Output JSON Metadata (`--json`)
```bash
solix info build/release/hello_solix.slxp --json
```

---

## Local Package Management (`install`, `list`, `uninstall`, `export`)

Solix includes local package store management commands (`install`, `list`, `uninstall`, `export`) for sharing libraries across projects on your local machine with end-to-end cryptographic SHA-256 verification.

The local package store resides at `~/.solix/packages/` (or `%USERPROFILE%\.solix\packages` on Windows), managed by an automatic self-healing registry manifest at `registry.json`.

### 1. Install a Package (`solix install`)
You can install precompiled `.slxb` binaries, `.slxp` packages, or install directly from a project folder:

```bash
# Install directly from a library project directory (builds and registers source folder)
solix install ../libraries/solixlib --profile release

# Automatically install on build or compile
solix build --release --install
solix compile source src/math.slx --name math_utils --version 1.0.0 --install

# Install precompiled containers
solix install package build/release/raylib.slxp
solix install binaries build/release/math_utils.slxb
```

> [!NOTE]
> Solix guards against accidental package overwrites. If `<name>@<version>` is already installed, `solix install` refuses to overwrite unless `--force` (`-f`) is explicitly provided.

### 2. Export Packages for Distribution (`solix export`)
To package libraries or binaries for distribution, use `solix export`:

```bash
# Export a built package container
solix export package ./solixlib --output ./dist/solixlib.slxp

# Export standalone bytecode binaries from a project directory
solix export binaries ./solixlib --output ./dist/solixlib.slxb
```

### 3. List Installed Packages (`solix list`)
`solix list` displays an enriched inventory of installed packages with build profiles, platforms, sizes, installation timestamps, SHA-256 digests, and source directories:

```bash
solix list

# Filter and sort packages
solix list --filter math
solix list --profile release
solix list --kind package --sort size --reverse
solix list --json
```

Output:
```text
Installed Solix Packages (/home/user/.solix/packages):
NAME             VERSION    KIND     TARGET      PROFILE  PLATFORMS                    SIZE       INSTALLED AT         SHA256          SOURCE
---------------- ---------- -------- ----------- -------- ---------------------------- ---------- -------------------- --------------- --------------------
raylib           6.0.1      package  library     release  linux-aarch64, linux-x86_... 6.1 MB     2026-11-27T20:22:30Z 6b7598ca762a... -
solix            2.2.1      package  library     release  linux-aarch64, linux-x86_... 3.5 MB     2026-11-27T20:22:30Z 7f68a3f21a59... -
```

### 4. Inspect Packages & Modules (`solix info`)
`solix info` inspects container artifacts or looks up installed modules directly by name:

```bash
# Look up installed package by name or name@version
solix info solix
solix info raylib@1.2.0

# Disassemble bytecode or reconstruct interface source
solix info solix --api
solix info solix --disasm
solix info solix --json
```

### 5. Uninstall a Package (`solix uninstall`)
```bash
# Uninstall an exact package version
solix uninstall package math_utils@0.1.0

# Uninstall binaries
solix uninstall binaries math_utils
```

### 6. Cryptographic Verification & Bypassing Checks (`--no-verify`)
By default, the Solix toolchain cryptographically verifies that every resolved dependency and native shared library matches the exact SHA-256 digest recorded at compile time.

To temporarily bypass checksum verification when hot-swapping or debugging experimental libraries:
```bash
solix run app.slxb --no-verify
# or: solix compile src/main.slx --no-verify
```

---

## Passing Arguments & Exit Code Propagation

The Solix runtime propagates the return value of `main()` directly to the host operating system shell.

```solix
class Main {
    public static int32 main() {
        return 42;
    }
}
```

```bash
solix run src/main.slx
echo $?
# Output: 42
```

Arguments passed after `--` are delivered directly to the guest application:

```bash
solix run src/main.slx -- --host localhost --port 8080
```

---

## Next Steps & Further Reading

### Next Steps
- [Variables & Types Guide](02_variables_and_types.md): Learn about variable declarations, primitive types, type coercion, and reference strings.

### Further Reading
- [Classes & Object-Oriented Programming](04_classes_and_oop.md): Classes, inheritance, abstract methods, and interfaces.
- [Memory Management & ARC](05_memory_management_and_arc.md): Automatic Reference Counting, weak references, and deterministic destructors.
- [CLI Reference: compile & build](../wiki/commands/compile-and-build.md): Compiler invocation, options, and archive packaging.
- [Built-in Primitives Reference](../wiki/primitives/README.md): Bit-exact data types and scalar representations.
- [Native C & Rust Interop](09_native_plugins.md): Binding C and Rust shared libraries using `SolixCValue` and FFI callbacks.
- [CLI Command Wiki Reference](../wiki/commands/README.md): Quick reference cheat sheets for all CLI commands and options.
