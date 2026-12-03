# Architecture & Specification Schemas & Per-Architecture Rulesets

## Document Metadata
* **Guideline ID:** GL-0005
* **Scope:** Formal Architecture Overviews (`docs/architecture/`) & Unified Specifications (`docs/spec/`)
* **Status:** Final Implementation Standard
* **Audience:** Compiler Architects, VM Maintainers, Toolchain Authors, Documentation Stewards
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

All documentation under `docs/architecture/` and `docs/spec/` inherits the Universal Header, Callouts, Current-State-Only, Single-Subject, and Bidirectional Cross-Reference rules from [GL-0010](authoring-docs.md). On top of those common rules, each of the **six domain architectures** requires concrete, domain-specific facts so every reader finds unambiguous normative contracts without guessing implementation behavior.

---

## 2. Normative Invariants & Shared Structural Rules

1. **Top-Down Architecture Decomposition:**
   * `docs/architecture/<arch>.md` **MUST** explain what the domain architecture is, why it exists, its high-level component diagram (`mermaid` or ASCII), and routing links to `docs/spec/<arch>/README.md`, peer architectures, and relevant tutorials in `docs/guide/`. It **MUST NOT** duplicate leaf option flags, byte offsets, or exhaustive API tables.
   * Every folder under `docs/spec/<arch>/` **MUST** expose a `README.md` summarizing the category contract and indexing every child spec or subfolder.
2. **Zero Raw Rust Implementation Dumps:** Specifications **MUST** capture contracts, grammars, byte layouts, algorithms, diagnostics, and invariants concisely without pasting multi-line Rust function bodies.
3. **Normative Precedence:** When prose conflicts with compiler/runtime invariants, source crates are inspected alongside [GL-0013](documentation-update-protocol.md) to eliminate drift immediately.

---

## 3. Exhaustive Architecture-Specific Rulesets

### 3.1 Language Architecture (`architecture/language.md` -> `spec/language/`)
Every Language specification **MUST** contain:
1. **Syntax / EBNF Grammar:** Exact formal grammar block matching `crates/solix-compilation/src/phases/lexing/` and `parser/`.
2. **Permitted Contexts & Modifiers:** Explicit table of valid declarations/expressions, modifier compatibility (`public`, `private`, `protected`, `internal`, `static`, `const`, `virtual`, `override`, `abstract`, `inline`, `extern`, `weak`, `native`), and forbidden modifier combinations.
3. **Typing & Evaluation Semantics:** Compile-time type rules, implicit/explicit coercion rules, operand evaluation order, scope/ARC lifetime semantics, and determinism guarantees.
4. **Canonical Valid & Invalid Examples:** Minimal verified `GL-0011`-compliant Solix snippet demonstrating valid use plus an `Anti-Pattern` snippet citing exact diagnostic codes (`E00xx`, `E01xx`, `E02xx`, `E03xx`).
5. **Cross-Architecture Delegation (`## References`):** Links into `spec/compilation/` (parsing, binding, lowering) and `spec/runtime/` (execution, heap layout, unwinding).

### 3.2 Compilation Architecture (`architecture/compilation.md` -> `spec/compilation/`)
Every Compilation specification (`project_config/`, `dependency_system/`, `inputs/`, `pipeline/`, `bundling/`, `outputs/`, `diagnostics/`) **MUST** specify:
1. **Inputs Consumed & Outputs Produced:** Exact Rust types (`CompilationOptions`, `ProgramAst`, `BinaryProgram`, `.slxb` sections, `.slxp` ZIP layout, `manifest.yaml` keys) and pre/post-conditions.
2. **Enforced Invariants & Pass Ordering:** Exact phase or pass order, visibility checks (`private` vs `public`), checksum verification rules, optimization profile matrix (`0..=3`), and AST-vs-bytecode contracts.
3. **Emitted Diagnostic Codes:** Every `E00xx`–`E0405` / `E9001` error variant triggered by the component with condition and remediation.
4. **Source Entrypoints:** Exact crate and module paths under `crates/solix-common/` and `crates/solix-compilation/`.

### 3.3 Runtime Architecture (`architecture/runtime.md` -> `spec/runtime/`)
Every Runtime specification (`loader/`, `execution/`, `memory/`, `ffi/`, `embedding/`, `errors/`) **MUST** specify:
1. **Safety & Memory Model Boundary:** Explicit distinction between safe Rust (`#![forbid(unsafe_code)]`) crates/modules and `#![deny(unsafe_op_in_unsafe_fn)]` fast paths or C-ABI FFI leaves (`vm::fast`, `vm::jit`, `native::ffi`).
2. **Exact Bit/Byte Layouts & Formats:** Exact header widths, tag encodings, 8-byte instruction formats (`Format A/B/C/Call`), `BlockHeader` layout, 32-byte `CallFrame` fields, and `Value` representation.
3. **Fast-Path vs Slow-Path & JIT Eligibility:** Explicit eligibility limits (e.g., parameter limits, loop heuristics, `MonomorphicCallSite`, `JitMode`), quickening preconditions, and ARC/cycle-collector interactions.
4. **Trap Conditions (`R0000`–`R0027`) & C-ABI Contracts:** Every `RuntimeErrorCode` (`R00xx`) exit/trap trigger plus all exported `solix_vm_*` / `SolixFfiValue` ABI symbols.

### 3.4 Toolchain Architecture (`architecture/toolchain.md` -> `spec/toolchain/`)
Every Toolchain specification (`cli/`, `store/`, `commands/`, `tools/`, `services/{lsp,dap,vscode}`) **MUST** specify:
1. **Exact Command Synopsis & `clap` Contract:** Verbatim command syntax, every positional argument, every `--long` / short flag, default values, accepted enum values, and process exit behavior matching `crates/solix-toolchain/src/cli.rs`.
2. **Store / Cache / Asset Side Effects:** Exact filesystem interactions (`~/.solix/packages/<name>-<profile>@<version>/`, `registry.json`, `.cache/`, embedded stdlib bootstrap).
3. **Protocol & IDE Contracts (Services):** Exact JSON-RPC capabilities, LSP methods, DAP requests/events, and VS Code settings/commands.
4. **Clean Delegation:** CLI commands **MUST** delegate compilation/bundling internals to `spec/compilation/` and execution/VM internals to `spec/runtime/` rather than duplicating compiler/VM prose.

### 3.5 Solixlib Architecture (`architecture/solixlib.md` -> `spec/solixlib/`)
Every Solixlib module specification (`packaging/`, `core/`, `collections/`, `io/`, `json/`, `compress/`, `crypto/`, `math/`, `net/`, `system/`, `time/`, `errors/`) **MUST** specify:
1. **Exact Package & Import Path:** Exact `package solix.<mod>;` and exported public class/interface/enum names matching `libraries/solixlib/src/`.
2. **Public API Surface:** Constructors, properties, static (`::`) methods, and instance (`.`) methods with Solix parameter and return types.
3. **Thrown Exceptions & Error Codes:** Exact exception types and structured diagnostic codes (`E0330`–`E0334`) raised on invalid input or OS failure.
4. **Native Backing Boundary:** Whether behavior is pure Solix or backed by `__native_solixlib` intrinsics (`libraries/solixlib/natives/solixlib_native/`).

### 3.6 CICD Architecture (`architecture/cicd.md` -> `spec/cicd/`)
Every CICD specification (`workflows/`, `verification/`, `benchmarks/`, `publishing/`) **MUST** specify:
1. **GitHub Event Triggers & Branch Scope:** Exact triggers (`pull_request`, `push`, `workflow_run`, `workflow_dispatch`, `schedule`), branch filters, and path-gating behavior (`detect_changed_subsystems.py`).
2. **Security, Permissions & Secrets:** Explicit `permissions:` block, SHA-pinned third-party actions policy, `CODEOWNERS` / `pr_risk_audit.py` rules, and required secrets (`RELEASE_TOKEN`, `CARGO_REGISTRY_TOKEN`).
3. **Script CLI Flags, Inputs & Artifacts:** Exact Python script entrypoints under `scripts/{ci,bench,docs,release,tests}/`, their CLI arguments, produced artifacts/sticky comments, and failure gates.

---

## 4. Authoring Workflow

Authors create `docs/architecture/<arch>.md`, create category `README.md` files under `docs/spec/<arch>/`, populate single-subject leaves satisfying the matching Section 3 ruleset, and cross-link upstream and downstream references cleanly.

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

1. **Undocumented Flag Default in `commands/build.md`:** Listing `--profile` without noting the exact default `clap` behavior leaves users guessing why debug vs release builds behave differently. **Fix:** Include a complete Flags table listing flag, type, default, and interaction.
2. **Placing `manifest.yaml` Schema Under `toolchain/`:** Project configuration controls dependency resolution, profiles, targets, and emitter options in `solix-compilation`. **Fix:** Document `manifest.yaml` under `spec/compilation/project_config/` and link to it from `spec/toolchain/commands/`.
3. **Combining Multiple Exceptions or Classes in One Solixlib Leaf:** Bundling `File`, `Directory`, and `Path` in one file obscures per-class static methods. **Fix:** Use `spec/solixlib/io/README.md` with dedicated single-subject leaves `file.md`, `directory.md`, and `path.md`.

---

## 7. Compliance & Enforcement

Non-compliant specifications fail automated verification in `verify_docs.py`, `verify_doc_links.py`, or `doc_sync_check.py`, or are blocked during pull request review under [GL-0013](documentation-update-protocol.md).
