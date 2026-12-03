# Mandatory Pre-Merge Documentation Audit Protocol

## Document Metadata
* **Guideline ID:** GL-0013
* **Scope:** Repository-Wide Pre-Merge Quality Gate (`.github/`, `crates/`, `ffi/`, `libraries/`, `editors/vscode/`, `scripts/`, `docs/`)
* **Status:** Final Implementation Standard
* **Audience:** Core Systems Engineers, Maintainers, PR Reviewers, Autonomous Agents
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Code changes without synchronized documentation cause silent divergence across specifications, CLI help references, diagnostic links, and user tutorials. This protocol establishes a **Mandatory Pre-Merge Documentation Audit** backed by `scripts/ci/doc_sync_check.py`, `scripts/ci/verify_docs.py`, `scripts/ci/verify_doc_links.py`, and `scripts/docs/build_docs_site.py`.

No pull request with substantive code or workflow changes **SHALL** be merged without passing this audit cleanly.

---

## 2. Normative Invariants & Core Principles

1. **Zero-Drift Parity Gate:** Any pull request modifying source code in `crates/`, `ffi/`, `libraries/solixlib/`, `editors/vscode/`, `scripts/`, or `.github/` (outside pure dependency/action SHA bumps exempted by `doc_sync_check.py`) **MUST** update the synchronized documentation paths in the same pull request.
2. **Prose-First & Structural Compliance:** Every modified doc under `docs/` **MUST** obey:
   * Strict Single-Subject (no `&` topic bundles outside `README.md` indexes).
   * Multi-paragraph explanatory `## Summary` detailing scope, design rationale (`why`), and operational mechanics (`how`) with zero 1-to-3 sentence stubs or duplicated body text.
   * Prose-first explanations for all module specs and architectures (reserving lists/tables for `README.md` indexes and explicit schemas explained in prose).
   * Gradual narrative redirections via inline links and callout banners (`> [!NOTE]`, `> [!IMPORTANT]`, etc.) explaining what each linked doc covers, paired with symmetric `## References` (`Uses / Redirects To` and `Used By / Referenced From`).
   * Huge, end-to-end architecture monographs (`docs/architecture/<arch>.md`) thoroughly documenting all subsystem stages and boundaries.
   * Current-State-Only prose (no historical version comparisons), valid `GL-0011`-compliant Solix syntax, and zero deprecated terms or `docs/wiki/` paths.
3. **Diagnostic & Symbol Parity:**
   * All `E0000`–`E9001` and `R0000`–`R0027` error codes across `crates/` and `libraries/solixlib/` **MUST** have bidirectional 1:1 coverage in `docs/spec/compilation/diagnostics/`, `docs/spec/compilation/project_config/manifest_errors.md`, `docs/spec/runtime/errors/`, and `docs/spec/solixlib/errors/`.
   * All `Commands` variants and visible `--long` flags in `crates/solix-toolchain/src/cli.rs` **MUST** match `docs/spec/toolchain/commands/*.md`.
   * All exported `solix_vm_*` FFI helpers in `ffi/c/include/solix_ffi.h` and `crates/solix-runtime/src/native/ffi.rs` **MUST** match `docs/spec/runtime/ffi/c_sdk.md`.
4. **Offline Portal Build Parity:** `scripts/docs/build_docs_site.py` **MUST** build the entire offline HTML portal (`guide/`, `architecture/`, `spec/`, excluding `guidelines/`) with zero warnings or missing search targets before merge.

---

## 3. Strict Cross-Update Trigger Matrix

| Modified Subsystem / Path Pattern | Required `docs/architecture/` & `docs/spec/` Targets | Synchronized `docs/guide/` / Governance Targets |
| :--- | :--- | :--- |
| **CLI Driver & Subcommands**<br>`crates/solix-toolchain/src/(cli\|commands\|main\|diagnostics).rs` | `docs/spec/toolchain/cli/`, `docs/spec/toolchain/commands/*.md` | `docs/guide/01_installation.md`, `docs/guide/02_cli_overview.md` |
| **Package Store, Cache & Bootstrap**<br>`crates/solix-toolchain/src/(registry\|solver\|cache\|assets).rs`, `crates/solix-common/src/(cache\|solver\|hash).rs` | `docs/spec/toolchain/store/`, `docs/spec/compilation/dependency_system/` | `docs/guide/01_installation.md` |
| **Lexer & Tokens**<br>`crates/solix-compilation/src/phases/lexing/` | `docs/spec/language/lexical.md`, `docs/spec/compilation/pipeline/lexer.md`, `docs/spec/compilation/diagnostics/lexer_errors.md` | `docs/guide/04_variables_and_types.md` |
| **Parser & AST**<br>`crates/solix-compilation/src/phases/parser/` | `docs/spec/language/statements/`, `docs/spec/language/expressions/`, `docs/spec/compilation/pipeline/parser.md`, `docs/spec/compilation/diagnostics/parser_errors.md` | `docs/guide/04..10` |
| **Binder, Types & Semantics**<br>`crates/solix-compilation/src/phases/binder/` | `docs/spec/language/types.md`, `docs/spec/language/modifiers/`, `docs/spec/compilation/pipeline/binder/`, `docs/spec/compilation/diagnostics/binder_errors.md` | `docs/guide/04..10` |
| **Optimizer & Emitter**<br>`crates/solix-compilation/src/phases/(optimizer\|emitter)/` | `docs/spec/compilation/pipeline/(optimizer\|emitter)/`, `docs/spec/compilation/outputs/`, `docs/spec/compilation/diagnostics/emission_errors.md` | `docs/architecture/compilation.md`, `docs/guide/10_generics.md` |
| **Project Manifest, Config & Bundling**<br>`crates/solix-common/src/project.rs`, `crates/solix-compilation/src/manifest.rs`, `crates/solix-toolchain/src/commands/build.rs` | `docs/spec/compilation/project_config/`, `docs/spec/compilation/bundling/` | `docs/guide/11_native_rust.md`, `docs/guide/12_native_c.md` |
| **Register VM, JIT, Memory & Bytecode**<br>`crates/solix-runtime/src/(vm\|memory\|objects\|value\|verifier\|context\|options).rs`, `crates/solix-common/src/bytecode/` | `docs/spec/runtime/(loader\|execution\|memory\|embedding)/`, `docs/spec/runtime/errors/runtime_traps.md` | `docs/architecture/runtime.md`, `docs/guide/07_memory_and_arc.md`, `docs/guide/08_error_handling.md` |
| **Native Interop & FFI SDKs**<br>`crates/solix-runtime/src/native/`, `ffi/` | `docs/spec/runtime/ffi/` | `docs/guide/11_native_rust.md`, `docs/guide/12_native_c.md` |
| **Diagnostics Definitions**<br>`crates/(solix-common\|solix-compilation)/src/diagnostics/`, `crates/solix-runtime/src/exceptions/` | `docs/spec/compilation/diagnostics/`, `docs/spec/compilation/project_config/manifest_errors.md`, `docs/spec/runtime/errors/` | `crates/solix-lsp/src/diagnostics.rs` (when error page URLs change) |
| **Solixlib Standard Library**<br>`libraries/solixlib/` | `docs/spec/solixlib/`, `docs/architecture/solixlib.md` | `docs/guide/03_hello_world.md` |
| **LSP, DAP, Formatter, Doc & Wiki Tools**<br>`crates/(solix-lsp\|solix-dap)/src/`, `crates/solix-toolchain/src/commands/(fmt\|doc\|wiki\|lsp\|dap).rs` | `docs/spec/toolchain/tools/`, `docs/spec/toolchain/services/(lsp\|dap)/` | `docs/architecture/toolchain.md` |
| **VS Code Extension & Grammars**<br>`editors/vscode/(src\|syntaxes\|package.json\|README.md)` | `docs/spec/toolchain/services/vscode/`, `editors/vscode/README.md` | `docs/architecture/toolchain.md` |
| **CI/CD Workflows & Governance Scripts**<br>`.github/(workflows\|actions)/`, `.github/dependabot.yml`, `scripts/` | `docs/spec/cicd/`, `docs/architecture/cicd.md` | `CONTRIBUTING.md`, `docs/guidelines/pr-and-release-governance.md`, `docs/guidelines/documentation-update-protocol.md` |

---

## 4. Mandatory Pre-Merge Execution Protocol

Every contributor or autonomous agent **MUST** run the following sequence cleanly after the final edit:

```bash
# 1. Inspect touched subsystems relative to dev trunk
git diff origin/dev...HEAD --name-only

# 2. Enforce Trigger Matrix, pure dependency bump checks, and GL-0011 hygiene
python3 scripts/ci/doc_sync_check.py --base origin/dev --all-docs

# 3. Verify CLI parity, manifest keys, error-code parity, FFI symbols, headers, & zero deprecated prose
python3 scripts/ci/verify_docs.py

# 4. Audit all relative and local markdown links across README.md and docs/
python3 scripts/ci/verify_doc_links.py

# 5. Build the offline HTML portal (guide/, architecture/, spec/) and verify governance tests
python3 scripts/docs/build_docs_site.py --out /tmp/solix_wiki_check
python3 -m unittest discover -s scripts/tests -v
```

---

## 5. Verification Gates in CI

GitHub Actions (`Lint, Formatting & Documentation Gate`) executes `verify_docs.py`, `verify_doc_links.py`, `doc_sync_check.py --base origin/dev`, `build_docs_site.py` artifact validation, and `scripts/tests` unit tests on every pull request targeting `dev`. Any non-zero exit fails the required status check.

---

## 6. Anti-Patterns & Counter-Examples

1. **Editing `scripts/docs/build_docs_site.py` Without Updating `spec/toolchain/tools/` or `spec/cicd/publishing/`:** Leaves offline HTML generation documentation inaccurate. **Fix:** Update both `docs/spec/toolchain/tools/wiki_generator.md` and `docs/spec/cicd/publishing/docs_site_builder.md`.
2. **Adding an `E0xxx` Code Without Registering Its Spec Entry:** Breaks IDE LSP quick-help URLs and fails `verify_docs.py`. **Fix:** Add the error code entry in the corresponding `docs/spec/...` error table and confirm `crates/solix-lsp/src/diagnostics.rs` resolves its URL.
3. **Leaving Broken Inbound/Outbound Links After Renaming a Leaf Spec:** Breaks `verify_doc_links.py` and orphans architectural navigation. **Fix:** Run `verify_doc_links.py` after every file rename or deletion.

---

## 7. Compliance & Exceptions

Only pure dependency bumps validated by `is_pure_dependency_bump_diff` in `scripts/ci/doc_sync_check.py` (lockfiles, dependency-only version tables in `Cargo.toml`/`package.json`, and identical-action 40-char `@sha` upgrades in workflow YAML) are automatically exempted from substantive documentation updates.
