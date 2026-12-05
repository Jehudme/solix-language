# Architecture & Specification Schemas & Per-Architecture Rulesets

## Document Metadata
* **Guideline ID:** GL-0005
* **Scope:** Formal Architecture Overviews (`docs/architecture/`) & Unified Specifications (`docs/spec/`)
* **Status:** Final Implementation Standard
* **Audience:** Compiler Architects, VM Maintainers, Toolchain Authors, Documentation Stewards
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

All documentation under `docs/architecture/` and `docs/spec/` inherits the Universal Header, Substantive `## Summary`, "Prose for Why, Tables for Lookup, Visuals for Flow", Gradual Narrative Redirection, Current-State-Only, Cohesive Single-Subject, and `## References` rules from [GL-0010](authoring-docs.md). On top of those common standards, each of the **six domain architectures** requires source-grounded technical contracts so readers discover unambiguous semantics, system boundaries, invariants, and exact edge-case behavior without sifting through padded narrative walls.

Architecture monographs serve as focused, project-scale systems references emphasizing boundaries, invariants, trade-offs, and diagrams, while leaf specifications deliver authoritative subsystem contracts combining crisp prose, structured lookup tables, Mermaid visuals, and concrete examples.

---

## 2. Normative Invariants & Shared Structural Rules

1. **Focused Domain Architecture Monographs (`docs/architecture/<arch>.md`):**
   * Each domain architecture file (`language.md`, `compilation.md`, `runtime.md`, `toolchain.md`, `solixlib.md`, `cicd.md`) **MUST** be a focused architectural monograph (~1,800–2,500 words, verified floor `>= 90` lines in `verify_docs.py`) explaining the subsystem end-to-end across clear architectural sections.
   * An architecture monograph **MUST** focus on system boundaries, architectural invariants, crate isolation, safety walls (`#![forbid(unsafe_code)]`), data flow across stages, design trade-offs, and peer architecture interactions — **NOT** per-function recaps, exhaustive flag prose, or hardcoded ephemeral CI tool patch versions.
   * Architecture documents **SHOULD** pair Mermaid architecture/pipeline diagrams and structured summary tables with crisp explanatory paragraphs, weaving gradual inline and `> [!NOTE]` redirects to leaf specifications in `docs/spec/<arch>/` whenever a reader needs exact grammars, opcode tables, flag contracts, or per-class API signatures.
2. **Category Index `README.md` Pages (`docs/spec/<arch>/README.md` & Subfolder `README.md`s):**
   * Every folder under `docs/spec/<arch>/` **MUST** open with 2+ crisp summary paragraphs explaining what the subsystem category governs as a cohesive whole and how its parts fit together.
   * After that narrative overview, category `README.md` pages **SHOULD** provide structured directory trees and Markdown tables indexing every child document and subfolder cleanly.
3. **Clear, Scannable Leaf Specifications (Prose + Tables + Visuals + Examples):**
   * Every leaf spec under `docs/spec/<arch>/` **MUST** contain a substantive `## Summary` (1–2 crisp prose paragraphs) covering scope, design rationale (*why*), and neighbor interactions, without duplicating `## Summary` text verbatim in body sections.
   * Leaf spec body sections **SHOULD** use concise prose paragraphs (<150 words) for invariants, algorithms, and trade-offs, paired with Markdown lookup tables (flags, precedence, modifier matrices, wire offsets, API Method/Throws summaries, error indices), Mermaid diagrams (pipelines, state machines, DAGs), and verified code/YAML/CLI examples.
4. **Zero Raw Rust Implementation Dumps:** Specifications **MUST** capture contracts, algorithms, invariants, bit layouts, grammars, and failure modes accurately without pasting verbatim multi-line Rust function implementations.

---

## 3. Exhaustive Architecture-Specific Rulesets

### 3.1 Language Architecture (`architecture/language.md` -> `spec/language/`)
`docs/spec/language/` is strictly **user- and spec-lawyer-facing** — specifying Solix's observable language contract rather than compiler/VM internals. Every Language specification **MUST** provide:
1. **Strict Audience Boundary (Zero Internal Rust / VM Leakage):** `docs/spec/language/` **MUST NOT** expose internal Rust function names (`parse_*`, `visit_*`, `emit_*`), register names, PC backpatching mechanics, or NaN-box/heap-tag hex constants. All compiler-lowering and runtime-representation internals **MUST** reside in `docs/spec/compilation/` and `docs/spec/runtime/`, linked from `spec/language/` via a brief 2–3 sentence *"Compiler & Runtime Lowering"* note.
2. **Formal Grammar & Lexical Contract:** Exact EBNF production rules matching `crates/solix-compilation/src/phases/lexing/` and `parser/`, paired with concise prose and structured lookup tables (such as operator precedence/associativity tables, lexical token matrices, and numeric widening tables).
3. **Static Semantics, Modifier Matrices & Observable Guarantees:** Clear prose and compatibility tables detailing valid declaration/statement/expression contexts, modifier interactions (`public`, `private`, `protected`, `internal`, `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native`), left-to-right operand evaluation order, type checking/widening rules, and observable ARC lifetime & deterministic destruction (`~ClassName()`) guarantees.
4. **Verified Valid & Anti-Pattern `.slx` Examples:** Runnable `.slx` examples conforming to [GL-0010](authoring-docs.md) (allowing conventional `<T>`, `<K, V>` generic type parameters while keeping multi-letter variable/parameter identifiers per [GL-0011](language-conventions.md)), paired with concrete `// Anti-Pattern` failure examples naming the exact emitted diagnostic code (`E00xx`, `E01xx`, `E02xx`, `E03xx`).
5. **Concise Lowering Delegation:** A brief *"Compiler & Runtime Lowering"* note linking smoothly into `spec/compilation/` (parsing, semantic binder passes, optimizer, bytecode emission) and `spec/runtime/` (ISA instructions, vtable dispatch, ARC heap, cycle collection, stack unwinding).

### 3.2 Compilation Architecture (`architecture/compilation.md` -> `spec/compilation/`)
Every Compilation specification (`project_config/`, `dependency_system/`, `inputs/`, `pipeline/`, `bundling/`, `outputs/`, `diagnostics/`) **MUST** specify with crisp prose, Mermaid phase diagrams, lookup tables, and concrete YAML/CLI examples:
1. **Inputs, Data Structures & Outputs:** Exact pipeline types (`CompilationOptions`, `ProgramAst`, `BinaryProgram`, `.slxb` section wire-offset tables, `.slxp` ZIP container layout, `manifest.yaml` schema tables and valid YAML examples) with concise explanations of ownership boundaries and invariants.
2. **Pass Ordering & Semantic Invariants:** Mermaid pipeline diagram plus phase-ordering contracts (`DependencyPhase` -> `LexingPhase` -> `ParsingPhase` -> `Binder` Passes 1–6 -> `Optimizer` -> `Emitter` + `StaticLinker` + `ExportApi`), `private` vs `public` transitive visibility checks, SHA-256 verification gates, and a profile baseline table (`debug`, `release`, `test`).
3. **Emitted Diagnostic Codes:** Structured error index tables and focused explanations covering each diagnostic condition (`E0000`–`E0405`, `E9001`), why the compiler rejects that construct, and how developers resolve it.
4. **Source Entrypoints:** Verified crate and module paths under `crates/solix-common/` and `crates/solix-compilation/`.

### 3.3 Runtime Architecture (`architecture/runtime.md` -> `spec/runtime/`)
Every Runtime specification (`loader/`, `execution/`, `memory/`, `ffi/`, `embedding/`, `errors/`) **MUST** combine crisp architectural prose with exact wire/bit-layout tables, Mermaid execution diagrams, and concrete Rust/C/Solix examples:
1. **Memory-Safety Boundary:** Clear explanation separating `#![forbid(unsafe_code)]` verification/container crates from `#![deny(unsafe_op_in_unsafe_fn)]` VM hot loops, Cranelift JIT execution, and C-ABI FFI boundaries, including the `// SAFETY:` invariants upholding soundness.
2. **Exact Bit/Byte Layouts & Execution Mechanics:** Bit-offset/byte-offset lookup tables and structural diagrams detailing 8-byte instruction word encodings (`Format A/B/C/Call`), `BlockHeader` layout (`64`-bit header with refcount/cycle/weak metadata), `32`-byte `CallFrame` register windows, NaN-boxed `Value` representation, and vtable dispatch.
3. **Fast-Path, Quickening & Cranelift JIT Contracts:** State diagrams and concise prose explaining bytecode quickening (`CallVirtualDirect`, monomorphic inline caches, field/jump superinstructions), JIT compilation eligibility thresholds and `JitMode::{Off, Tiered, Eager}`, slow-path VM fallbacks, and register state synchronization.
4. **Trap Semantics (`R0000`–`R0027`) & C-ABI Native Bridge:** Structured error index tables for every `RuntimeErrorCode` trap, unwinding table resolution, cycle-collector configuration (`E0341`), and lookup tables + examples for all `solix_vm_*` / `solix-ffi` marshaling helpers.

### 3.4 Toolchain Architecture (`architecture/toolchain.md` -> `spec/toolchain/`)
Every Toolchain specification (`cli/`, `store/`, `commands/`, `tools/`, `services/{lsp,dap,vscode}`) **MUST** specify cleanly using synopsis blocks, structured option tables, and concrete CLI examples:
1. **Command Purpose, Invocation & Flag Table:** Verbatim `Synopsis`, concise prose explaining what the subcommand accomplishes and its pipeline stages, a structured Markdown flag/argument lookup table covering **every** positional argument and `--long`/short `clap` flag (type, default value, `manifest.yaml` interaction, and effect) matching `crates/solix-toolchain/src/cli.rs`, concrete CLI invocation examples with expected output/exit codes, and concise notes on edge cases.
2. **Filesystem Store, Cache & Embedded Asset Mechanics:** Directory layout trees and focused prose detailing `~/.solix/packages/<name>-<profile>@<version>/`, `registry.json` metadata, sidecar extraction caches, ZIP-Slip validation, and offline stdlib/VS Code extension materialization.
3. **IDE & Protocol Subsystem Behavior:** Cohesive behavioral specifications (grouping tightly coupled protocol facets where appropriate per [GL-0010](authoring-docs.md)) plus sequence/state diagrams for LSP 3.17 incremental document state, resilient AST fallbacks, diagnostics URL mapping, DAP launch/breakpoint controller state, and VS Code extension activation/grammar contracts.
4. **Strict Domain Delegation:** CLI commands explain CLI ergonomics and process orchestration while linking to `spec/compilation/` for build/compile internals and `spec/runtime/` for VM execution semantics.

### 3.5 Solixlib Architecture (`architecture/solixlib.md` -> `spec/solixlib/`)
Every Solixlib specification (`packaging/`, `core/`, `collections/`, `io/`, `json/`, `compress/`, `crypto/`, `math/`, `net/`, `system/`, `time/`, `errors/`) **MUST** combine concise ownership prose with structured API summary tables and runnable `.slx` examples:
1. **Package Scope, Types & Ownership Model:** Exact `package solix.<mod>;` declaration and public classes/interfaces/enums matching `libraries/solixlib/src/` (preserving conventional `<T>`, `<K, V>` generic parameters from source), accompanied by focused prose explaining construction, ARC retention, and finalization (`~ClassName()`).
2. **Structured Exported API Reference:** A clean **Method / Signature / Behavior / Throws** summary table for constructors, properties, static (`::`) methods, and instance (`.`) methods, supported by concise behavioral notes for subtle edge cases and runnable `.slx` usage snippets.
3. **Error Conditions & Diagnostic Codes (`E0330`–`E0334`):** Structured error index table and focused explanation of raised exceptions and `E033x` diagnostics across read-only `mount://` writes, runtime limits, and invalid inputs.
4. **Pure Solix vs `__native_solixlib` Boundary:** Clear summary table or note identifying which methods stay in pure Solix bytecode versus delegating via `private static native` into `libraries/solixlib/natives/solixlib_native/`.

### 3.6 CICD Architecture (`architecture/cicd.md` -> `spec/cicd/`)
Every CICD specification (`workflows/`, `verification/`, `benchmarks/`, `publishing/`) **MUST** document operational contracts cleanly without hardcoding ephemeral CI tool patch versions:
1. **Event Triggers, Job DAGs & Branch Gating:** Mermaid workflow DAGs and structured job matrices documenting `pull_request`, `push`, `workflow_run`, `workflow_dispatch`, and `schedule` workflows, `detect_changed_subsystems.py` path-gating, and `strict_required_status_checks_policy` handling (including Dependabot branch rebases).
2. **Supply-Chain Security & Permissions Model:** Structured permissions/security-gate tables and concise rationale covering least-privilege `permissions:` scopes, mandatory 40-char SHA pinning enforced by `zizmor`, `cargo-deny`/`cargo-audit`/CodeQL security jobs, `pr_risk_audit.py` advisories, and protected secrets (`RELEASE_TOKEN`, `CARGO_REGISTRY_TOKEN`). Refer to tool roles and configuration files rather than hardcoding transient patch versions that drift on every Dependabot bump.
3. **Verification, Benchmark & Publishing Mechanics:** Concrete CLI/YAML examples and flag tables for CI scripts, sticky PR benchmark comparison comments (`<!-- solix-pr-benchmark -->`), rolling `dev` Pre-Release note assembly, Docker universal library builds, and the `dev -> master` release train (`prepare_release_train.py`).

---

## 4. Authoring Workflow

Authors build each domain starting from a focused Domain Architecture monograph in `docs/architecture/<arch>.md` (~1,800–2,500 words emphasizing boundaries, invariants, trade-offs, and diagrams), maintain category `README.md` indexes in `docs/spec/<arch>/`, author clear leaf specifications adhering to Section 3 and [GL-0010](authoring-docs.md) (prose for *why*, tables for lookup, Mermaid for flow, verified examples), and connect related concepts through inline redirects, callouts, and `## References`.

---

## 5. Verification Matrix

| Architecture | Primary Automated Gate | Source of Truth Checked |
| :--- | :--- | :--- |
| `language` & `compilation` | `verify_docs.py` + `doc_sync_check.py` | `crates/solix-compilation/src/`, `crates/solix-common/src/project.rs` |
| `runtime` | `verify_docs.py` + `doc_sync_check.py` | `crates/solix-runtime/src/`, `ffi/` |
| `toolchain` | `verify_docs.py` (CLI subcommand & flag parity) | `crates/solix-toolchain/src/cli.rs`, `crates/solix-lsp/`, `crates/solix-dap/` |
| `solixlib` | `verify_docs.py` (stdlib `[E033x]` parity) | `libraries/solixlib/src/`, `libraries/solixlib/natives/` |
| `cicd` | `test_governance_and_docs.py` + `doc_sync_check.py` | `.github/workflows/`, `scripts/` |

---

## 6. Anti-Patterns & Counter-Examples

1. **Shallow Architecture Stub or Bloated Function Recap:** Summarizing `compilation.md` or `runtime.md` in 40 lines (<90-line floor) leaves contributors blind to subsystem boundaries, while writing a 6,000-word per-function recap duplicates leaf specs and goes stale immediately. **Fix:** Target ~1,800–2,500 words focusing on boundaries, invariants, trade-offs, lookup tables, and Mermaid diagrams, delegating granular details to `docs/spec/<arch>/`.
2. **Leaking Compiler/VM Internals into `spec/language/`:** Documenting `parse_primary_expr()`, register allocation indices, PC backpatching, or NaN-box hex tags (`0x7FF8_0000_0000_0000`) inside `docs/spec/language/` violates the user/spec-lawyer audience boundary. **Fix:** Keep `spec/language/` strictly about observable Solix grammar, static semantics, evaluation order, and ARC guarantees, with a brief 2–3 sentence *"Compiler & Runtime Lowering"* pointer into `spec/compilation/` and `spec/runtime/`.
3. **Burying CLI Flags or APIs in Unformatted Prose Walls:** Listing `solix build` flags as a bare comma-separated string or hiding 20 options inside three dense prose paragraphs makes defaults and flag interactions unreadable. **Fix:** Present all flags in a structured Markdown lookup table (Flag, Type, Default, Behavior) accompanied by crisp prose for workflows and concrete CLI examples.
4. **Summary Repetition & Hardcoded CI Tool Patch Versions:** Copying `## Summary` verbatim into body sections adds zero value, and hardcoding ephemeral tool versions (`cargo-deny 0.19.0`) inside architecture docs causes immediate drift. **Fix:** Keep `## Summary` distinct from body contracts and cite tool roles/manifests rather than transient patch pins.

---

## 7. Compliance & Enforcement

Non-compliant architectures and specifications fail structural depth (`>= 90` lines on architecture monographs, non-empty summary prose), CLI flag parity, error-code parity, FFI symbol parity, or link integrity checks in `scripts/ci/verify_docs.py`, `scripts/ci/verify_doc_links.py`, and `scripts/ci/doc_sync_check.py` ([GL-0013](documentation-update-protocol.md)).
