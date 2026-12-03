# Architecture & Specification Schemas & Per-Architecture Rulesets

## Document Metadata
* **Guideline ID:** GL-0005
* **Scope:** Formal Architecture Overviews (`docs/architecture/`) & Unified Specifications (`docs/spec/`)
* **Status:** Final Implementation Standard
* **Audience:** Compiler Architects, VM Maintainers, Toolchain Authors, Documentation Stewards
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

All documentation under `docs/architecture/` and `docs/spec/` inherits the Universal Header, Multi-Paragraph Prose Summary, Prose-First Explanation Rule, Gradual Narrative Redirection, Current-State-Only, Single-Subject, and Bidirectional Cross-Reference rules from [GL-0010](authoring-docs.md). On top of those common standards, each of the **six domain architectures** requires exhaustive, source-grounded technical explanations so every reader discovers unambiguous contracts, end-to-end mechanics, design rationale, and exact edge-case behavior without guessing.

Rather than delegating prematurely with a brief abstract, architecture documents serve as comprehensive project-wide systems references, while leaf specifications deliver authoritative subsystem-level contracts written in cohesive technical prose.

---

## 2. Normative Invariants & Shared Structural Rules

1. **Exhaustive Domain Architecture Monographs (`docs/architecture/<arch>.md`):**
   * Each domain architecture file (`language.md`, `compilation.md`, `runtime.md`, `toolchain.md`, `solixlib.md`, `cicd.md`) **MUST** be a comprehensive architectural treatise explaining the entire subsystem end-to-end across substantive multi-paragraph sections (at minimum 180+ lines of architectural depth).
   * An architecture monograph **MUST** explain what every major layer does, why the boundaries and invariants exist (such as crate isolation, `#![forbid(unsafe_code)]` safety walls, deterministic ARC, or content-addressed identity), how data structures evolve across stages, how failures propagate, and how peer architectures interact.
   * Architecture documents use clean Mermaid architecture diagrams paired with thorough explanatory paragraphs, weaving gradual inline and `> [!NOTE]` redirects to leaf specifications in `docs/spec/<arch>/` whenever a reader needs exact grammars, opcode tables, flag contracts, or per-class API signatures.
2. **Category Index `README.md` Pages (`docs/spec/<arch>/README.md` & Subfolder `README.md`s):**
   * Every folder under `docs/spec/<arch>/` **MUST** open with multi-paragraph summary prose explaining what the subsystem category governs as a cohesive whole and how its parts fit together.
   * After that narrative overview, category `README.md` pages **MAY** provide structured directory trees and Markdown tables indexing every child document and subfolder cleanly.
3. **Deep Prose Leaf Specifications (Never Repeated Stubs or Bare Bullet Summaries):**
   * Every leaf spec under `docs/spec/<arch>/` **MUST** contain a multi-paragraph `## Summary` covering scope, design rationale (`why`), operational mechanics (`how`), and gradual redirects to prerequisite or downstream specs.
   * Leaf spec body sections **MUST NOT** summarize the module using bare bullet lists or restate `## Summary`; they **MUST** explain algorithms, state transitions, invariants, diagnostics, and edge cases in full paragraphs, supported by verified code/grammar/ABI blocks.
4. **Zero Raw Rust Implementation Dumps:** Specifications **MUST** capture contracts, algorithms, invariants, bit layouts, grammars, and failure modes accurately in architectural prose and structural diagrams without pasting verbatim multi-line Rust function implementations.

---

## 3. Exhaustive Architecture-Specific Rulesets

### 3.1 Language Architecture (`architecture/language.md` -> `spec/language/`)
Every Language specification **MUST** explain in cohesive technical prose alongside formal syntax blocks:
1. **Formal Grammar & Lexical Contract:** Exact EBNF production rules matching `crates/solix-compilation/src/phases/lexing/` and `parser/`, written alongside prose explaining associativity, precedence, delimiters, and token constraints.
2. **Contextual Rules & Modifier Interactions:** Narrative explanation detailing every valid declaration/statement/expression context, how visibility and dispatch/storage modifiers (`public`, `private`, `protected`, `internal`, `static`, `const`, `virtual`, `override`, `abstract`, `final`, `inline`, `extern`, `weak`, `native`) compose or conflict, and why forbidden modifier combinations are rejected.
3. **Static Typing, Evaluation Order & Ownership Semantics:** Multi-paragraph explanation covering type inference/checking rules, widening/narrowing coercions, left-to-right operand evaluation, heap vs stack representation, ARC reference counting triggers, and deterministic destruction guarantees.
4. **Verified Valid & Invalid Examples:** Runnable `GL-0011`-compliant `.slx` examples paired with narrative explanations of both idiomatic usage and concrete `Anti-Pattern` failure cases naming the exact emitted diagnostic code (`E00xx`, `E01xx`, `E02xx`, `E03xx`).
5. **Gradual Cross-Architecture Delegation:** Narrative transitions linking smoothly into `spec/compilation/` (parsing, semantic binder passes, optimizer, bytecode emission) and `spec/runtime/` (ISA instructions, vtable dispatch, ARC heap, cycle collection, stack unwinding).

### 3.2 Compilation Architecture (`architecture/compilation.md` -> `spec/compilation/`)
Every Compilation specification (`project_config/`, `dependency_system/`, `inputs/`, `pipeline/`, `bundling/`, `outputs/`, `diagnostics/`) **MUST** specify in detailed paragraphs:
1. **Inputs, Data Structures & Outputs:** Exact Rust pipeline types (`CompilationOptions`, `ProgramAst`, `BinaryProgram`, `.slxb` section encoding, `.slxp` ZIP container layout, `manifest.yaml` keys) with narrative explanations of their ownership boundaries and invariants.
2. **Pass Ordering & Semantic Invariants:** Step-by-step explanation of phase ordering (`DependencyPhase` -> `LexingPhase` -> `ParsingPhase` -> `Binder` Passes 1–6 -> `Optimizer` -> `Emitter` + `StaticLinker` + `ExportApi`), `private` vs `public` transitive visibility checks, SHA-256 verification gates, and `optimization_level` (`0..=3`) preset derivations.
3. **Emitted Diagnostic Codes:** Thorough explanation of each diagnostic condition (`E0000`–`E0405`, `E9001`), why the compiler rejects that construct, and how developers resolve it.
4. **Source Entrypoints:** Verified crate and module paths under `crates/solix-common/` and `crates/solix-compilation/`.

### 3.3 Runtime Architecture (`architecture/runtime.md` -> `spec/runtime/`)
Every Runtime specification (`loader/`, `execution/`, `memory/`, `ffi/`, `embedding/`, `errors/`) **MUST** provide full prose explanations alongside exact binary schemas:
1. **Memory-Safety Boundary:** Clear explanation separating `#![forbid(unsafe_code)]` verification/container crates from `#![deny(unsafe_op_in_unsafe_fn)]` VM hot loops, Cranelift JIT execution, and C-ABI FFI boundaries, including the `// SAFETY:` invariants upholding soundness.
2. **Exact Bit/Byte Layouts & Execution Mechanics:** Detailed prose and structural diagrams explaining 8-byte instruction word encodings (`Format A/B/C/Call`), `BlockHeader` layout (`64`-bit header with refcount/cycle/weak metadata), `32`-byte `CallFrame` register windows, tagged/unboxed `Value` representation, and vtable dispatch.
3. **Fast-Path, Quickening & Cranelift JIT Contracts:** Narrative explanation of bytecode quickening (`CallVirtualDirect`, monomorphic inline caches, field/jump superinstructions), JIT compilation eligibility thresholds and `JitMode::{Off, Tiered, Eager}`, slow-path VM fallbacks, and register state synchronization.
4. **Trap Semantics (`R0000`–`R0027`) & C-ABI Native Bridge:** Explanations of every `RuntimeErrorCode` trap, unwinding table resolution, cycle-collector configuration (`E0341`), and all `solix_vm_*` / `solix-ffi` marshaling helpers.

### 3.4 Toolchain Architecture (`architecture/toolchain.md` -> `spec/toolchain/`)
Every Toolchain specification (`cli/`, `store/`, `commands/`, `tools/`, `services/{lsp,dap,vscode}`) **MUST** specify cleanly without dumping unformatted flag lists:
1. **Command Purpose, Invocation & Flag Mechanics:** Verbatim `Synopsis` plus full narrative paragraphs explaining what the subcommand accomplishes, how its pipeline stages execute, and how **every** positional argument and `--long`/short `clap` flag works (including default values, interactions with `manifest.yaml`, and exit codes) matching `crates/solix-toolchain/src/cli.rs`.
2. **Filesystem Store, Cache & Embedded Asset Mechanics:** Step-by-step prose detailing `~/.solix/packages/<name>-<profile>@<version>/` layout, `registry.json` metadata, sidecar extraction caches, ZIP-Slip validation, and offline stdlib/VS Code extension materialization.
3. **IDE & Protocol Subsystem Behavior:** Comprehensive explanations of LSP 3.17 incremental document state, resilient AST fallbacks, diagnostics URL mapping, DAP launch/breakpoint controller state, and VS Code extension activation/grammar contracts.
4. **Strict Domain Delegation:** CLI commands explain CLI ergonomics and process orchestration while gradually redirecting readers to `spec/compilation/` for build/compile internals and `spec/runtime/` for VM execution semantics.

### 3.5 Solixlib Architecture (`architecture/solixlib.md` -> `spec/solixlib/`)
Every Solixlib specification (`packaging/`, `core/`, `collections/`, `io/`, `json/`, `compress/`, `crypto/`, `math/`, `net/`, `system/`, `time/`, `errors/`) **MUST** explain thoroughly:
1. **Package Scope, Types & Ownership Model:** Exact `package solix.<mod>;` declaration and public classes/interfaces/enums matching `libraries/solixlib/src/`, accompanied by multi-paragraph explanations of how values are constructed, copied/retained under ARC, and finalized (`~ClassName()`).
2. **Complete Exported API Walkthrough:** Full prose documentation of constructors, properties, static (`::`) methods, and instance (`.`) methods with exact parameter/return types and behavioral edge cases (without dedup bugs or arbitrary truncation).
3. **Error Conditions & Diagnostic Codes (`E0330`–`E0334`):** Narrative explanation of raised exceptions and structured `E033x` diagnostics across read-only `mount://` writes, runtime limits, and invalid inputs.
4. **Pure Solix vs `__native_solixlib` Boundary:** Explicit explanation of which methods stay in pure Solix bytecode versus delegating via `private static native` into `libraries/solixlib/natives/solixlib_native/`.

### 3.6 CICD Architecture (`architecture/cicd.md` -> `spec/cicd/`)
Every CICD specification (`workflows/`, `verification/`, `benchmarks/`, `publishing/`) **MUST** document in comprehensive operational prose:
1. **Event Triggers, Concurrency & Branch Gating:** Full explanation of `pull_request`, `push`, `workflow_run`, `workflow_dispatch`, and `schedule` workflows, `detect_changed_subsystems.py` path-gating optimization, and `strict_required_status_checks_policy` handling (including Dependabot branch rebases).
2. **Supply-Chain Security & Permissions Model:** Explicit analysis of least-privilege `permissions:` scopes, mandatory 40-char SHA pinning enforced by `zizmor`, `cargo-deny`/`cargo-audit`/CodeQL security jobs, `pr_risk_audit.py` advisories, and protected secrets (`RELEASE_TOKEN`, `CARGO_REGISTRY_TOKEN`).
3. **Verification, Benchmark & Publishing Mechanics:** Thorough walkthroughs of CI script flags, sticky PR benchmark comparison comments (`<!-- solix-pr-benchmark -->`), rolling `dev` Pre-Release note assembly, Docker universal library builds, and the `dev -> master` release train (`prepare_release_train.py`).

---

## 4. Authoring Workflow

Authors build each domain starting from an exhaustive Domain Architecture monograph in `docs/architecture/<arch>.md`, maintain multi-paragraph category `README.md` indexes in `docs/spec/<arch>/`, author rich narrative leaf specifications adhering strictly to Section 3 and [GL-0010](authoring-docs.md), and connect every related concept symmetrically through inline explanations, alert callouts, and `## References`.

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

1. **50-Line Architecture Summary Stub:** Summarizing `compilation.md` or `runtime.md` with three sentences and three bullet points leaves contributors blind to how compiler passes, memory layouts, and VM loops actually interlock. **Fix:** Write full architectural sections explaining every layer cleanly in prose, weaving gradual inline and `> [!NOTE]` links to child specs.
2. **Undocumented Flag Default in `commands/build.md`:** Listing flags as a bare comma-separated string leaves users guessing why debug and release builds diverge. **Fix:** Explain every flag's purpose, default value, interactions, and failure behavior in clear prose alongside the synopsis.
3. **Summary Repetition Inside Leaf Spec Body:** Copying `## Summary` word-for-word under `## Phase Contract` adds zero specification value. **Fix:** Use `## Summary` for multi-paragraph overview (`what`/`why`/`how`), then dedicate body sections to formal grammars, algorithms, layouts, edge cases, and examples.
4. **Bare Reference Link Dumps:** Ending a short page with a wall of unmotivated links forces users to read blindly. **Fix:** Introduce each companion document naturally inside the narrative prose or `> [!NOTE]` callouts right where the concept branches.

---

## 7. Compliance & Enforcement

Non-compliant architectures and specifications fail structural depth, prose parity, CLI flag parity, error-code parity, FFI symbol parity, or link integrity checks in `scripts/ci/verify_docs.py`, `scripts/ci/verify_doc_links.py`, and `scripts/ci/doc_sync_check.py` ([GL-0013](documentation-update-protocol.md)).
