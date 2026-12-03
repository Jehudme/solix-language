# Compilation Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/`](../../crates/solix-compilation/), [`crates/solix-common/src/`](../../crates/solix-common/src/) |
| **Last Verified** | `2026-12-03` |

## Summary
The Compilation Architecture transforms Solix project manifests (`manifest.yaml`), dependency requirements, and `.slx` source trees into verified, content-addressed bytecode containers (`.slxb`) and cross-platform distributable packages (`.slxp`).

> [!IMPORTANT]
> Compilation is strictly separated from CLI command dispatch: [`CompilationPipeline`](../../crates/solix-compilation/src/pipeline.rs) operates deterministically over [`CompilationOptions`](../../crates/solix-compilation/src/CompilationContext.rs) with `#![forbid(unsafe_code)]`, leaving process exit codes and terminal rendering to the Toolchain Architecture.

---

## End-to-End Compilation & Packaging Topology

```mermaid
flowchart LR
    Manifest["manifest.yaml & Options"] --> Deps["1. Dependency Resolution"]
    Deps --> Lex["2. Lexing"]
    Lex --> Parse["3. Parsing & AST"]
    Parse --> Bind["4. Multi-Pass Binder"]
    Bind --> Opt["5. AST / Bytecode Optimizers"]
    Opt --> Emit["6. Register Bytecode Emitter"]
    Emit --> Slxb[".slxb Container"]
    Slxb --> Bundle["Project Builder & Native Bridges"]
    Bundle --> Slxp[".slxp Package Archive"]
```

* **Project Config & Dependencies:** `manifest.yaml` schema, self-contained profiles (`release`/`debug`/`test`/custom), target kinds (`executable` vs `library`), transitive `private`/`public` dependency visibility, version solver, and SHA-256 package verification.
* **Core Compiler Pipeline:** Pluggable `CompilationPhase` sequence covering dependency symbol import, resilient lexing/parsing, AST visitor traversal, 6-stage semantic binder + generic call normalization, AST/bytecode optimization & escape analysis, and 64-bit register bytecode emission with content-addressed extern mangling (`<pkg>#<sha256_16>`).
* **Bundling, Outputs & Diagnostics:** Project building with hooks and Cargo/CMake native bridge detection into slim `.slxp` ZIP bundles, `.slxb` binary layout, `.slxasm` disassembly, `.slxast` exported API metadata, and structured diagnostics (`E0000`–`E0405`, `E9001`).

---

## References

### Uses / Redirects To
- [Compilation Specifications Index](../spec/compilation/README.md) — Entrypoint into project config, solver, inputs, phases, bundling, outputs & diagnostics.
- [Language Architecture](language.md) — Grammar and semantic rules enforced during lexing, parsing & binding.
- [Runtime VM Architecture](runtime.md) — Target bytecode ISA, ARC invariants, and exception table consumers.
- [Toolchain Architecture](toolchain.md) — CLI subcommands (`check`, `compile`, `build`, `add`) invoking the compiler and builder.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub.
- [Compilation Specifications Index](../spec/compilation/README.md) — Child specification tree.
- [Toolchain Architecture](toolchain.md) — Compiler/builder consumer.
- [Runtime VM Architecture](runtime.md) — Bytecode and container consumer.
- [Solixlib Architecture](solixlib.md) — Compiled via `manifest.yaml` library builds.
- [Benchmarks Harness Specification](../spec/cicd/benchmarks/harness.md) — Measures compiler latency phases.
