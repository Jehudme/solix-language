# The Solix Programming Language

[![CI](https://github.com/Jehudme/solix-language/actions/workflows/ci.yml/badge.svg)](https://github.com/Jehudme/solix-language/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/release/Jehudme/solix-language?color=green&label=version)](https://github.com/Jehudme/solix-language/releases)

Solix is a statically typed, object-oriented programming language paired with an ahead-of-time bytecode compiler, a 64-bit register virtual machine, an optional Cranelift JIT backend, deterministic Automatic Reference Counting (ARC), and a unified Rust toolchain (`solix`).

---

## Core Architecture

| Pillar | Capabilities | Reference |
| :--- | :--- | :--- |
| **Language** | Explicit namespaces (`::` static vs `.` instance), nominal classes & interfaces, generics, closures, typed unchecked `try`/`catch`/`finally` exceptions (no `throws` clauses) | [Language Architecture](docs/architecture/language.md) |
| **Compiler** | Declarative `manifest.yaml` profiles (`release`/`debug`/`test`), SemVer solver, 7-phase pipeline, Cargo/CMake native bridges, `.slxb` & `.slxp` containers | [Compilation Architecture](docs/architecture/compilation.md) |
| **Register VM & JIT** | Fixed 8-byte instruction words, pre-execution bytecode verifier, Cranelift JIT (`x86_64`/`aarch64`), deterministic ARC (`~ClassName()` + `weak`) & bounded cycle collection | [Runtime Architecture](docs/architecture/runtime.md) |
| **Unified Toolchain** | Single `solix` binary for scaffolding, dependency management, packaging, testing, formatting, offline docs (`solix wiki`), LSP 3.17, DAP & VS Code | [Toolchain Architecture](docs/architecture/toolchain.md) |

---

## Code at a Glance

```solix
package examples.showcase;

import solix.io.Console;

public class Counter {
    private int32 total_steps;

    public Counter(int32 start_steps) {
        this.total_steps = start_steps;
    }

    ~Counter() {
        // Executed deterministically by ARC when strong refcount reaches zero
    }

    public void increment(int32 delta_steps) {
        this.total_steps += delta_steps;
    }

    public int32 current_total() {
        return this.total_steps;
    }
}

public class Main {
    public static int32 main() {
        Counter tracker = new Counter(10);
        tracker.increment(32);
        Console::println("Total steps: " + tracker.current_total());
        return 0;
    }
}
```

---

## Quick Start

### Install Pre-Built Toolchain

**Linux / macOS:**
```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://github.com/Jehudme/solix-language/releases/latest/download/solix-toolchain-installer.ps1 | iex
```

**Build from Source (Cargo):**
```bash
cargo install --git https://github.com/Jehudme/solix-language.git solix-toolchain
```

Verify installation and bootstrap bundled `solixlib`:
```bash
solix --version
```

> [!TIP]
> See [Installation Guide](docs/guide/01_installation.md) for nightly `dev` builds and offline installation options, then build your first app with [Hello World](docs/guide/03_hello_world.md).

---

## Essential Commands

| Command | Purpose | Full Spec |
| :--- | :--- | :--- |
| `solix new <path>` | Create a new Solix project | [new](docs/spec/toolchain/commands/new.md) |
| `solix check` | Type-check without emitting bytecode | [check](docs/spec/toolchain/commands/check.md) |
| `solix build` | Compile sources & native bridges into `.slxp` | [build](docs/spec/toolchain/commands/build.md) |
| `solix run <target>` | Execute a package, `.slxb`, or `.slx` source | [run](docs/spec/toolchain/commands/run.md) |
| `solix test` | Run project `test_*` suites | [test](docs/spec/toolchain/commands/test.md) |
| `solix wiki` | Open the bundled offline HTML docs portal | [wiki](docs/spec/toolchain/commands/wiki.md) |

See [CLI Overview Guide](docs/guide/02_cli_overview.md) for everyday CLI workflows or inspect all 19 commands in [CLI Commands Spec](docs/spec/toolchain/commands/README.md).

---

## Official Libraries

Official packages are developed in standalone repositories (linked as reference-only submodules under `libraries/`) and added to projects via `manifest.yaml` `github:` dependencies:

* [**Solix Standard Library (`solix-standart`)**](https://github.com/Jehudme/solix-standart) — Collections, IO, networking, JSON, compression, cryptography, sync primitives, and system APIs.
* [**Solix Raylib (`solix-raylib`)**](https://github.com/Jehudme/solix-raylib) — 1-to-1 C11 FFI bindings for Raylib (`raylib`, `rlgl`, `raymath`).

```yaml
dependencies:
  solix:
    github: Jehudme/solix-standart
    tag: v4.0.0
  raylib:
    github: Jehudme/solix-raylib
    tag: v6.3.0
```

---

## Documentation Map

* [**Master Documentation Hub**](docs/README.md) — Central index of guides, architectures, specs, and guidelines.
* [**User Guides**](docs/guide/README.md) — Concise tutorials from installation to Rust/C FFI plugins.
* [**Domain Architectures**](docs/architecture/README.md) — Top-level system overviews and design boundaries.
* [**Normative Specifications**](docs/spec/README.md) — Detailed contracts for grammar, compiler, VM, CLI, `solixlib`, and CI/CD.
* [**Contributing & Engineering Standards**](CONTRIBUTING.md) — Contributor workflow and [engineering guidelines](docs/guidelines/README.md).

---

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
