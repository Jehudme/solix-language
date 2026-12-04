# Comprehensive Documentation Verifier (`verify_docs.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/verify_docs.py`](../../../../scripts/ci/verify_docs.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Comprehensive Documentation Verifier ([`scripts/ci/verify_docs.py`](../../../../scripts/ci/verify_docs.py)) is Solix's nine-stage source-to-documentation parity auditor. Unlike diff-based gates that inspect only changed files, `verify_docs.py` parses live Rust, Solix, and C source files directly and cross-checks them against the entire documentation tree (`docs/` plus root `README.md`) to ensure zero drift in CLI subcommands, visible `--long` flags, `manifest.yaml` sections, diagnostic error codes, FFI runtime exports, and `GL-0010` structural headers.

Running without mandatory CLI flags, `verify_docs.py` executes all nine checks sequentially, collects every defect into a unified failure list, and exits `0` only when zero defects are found (otherwise printing every itemized failure and exiting `1`). This exhaustive check complements the diff-scoped [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) and the standalone [Relative Link Integrity Auditor](doc_link_audit.md) by catching subtle regressions—such as a newly added `clap` flag, a renamed `solix_vm_*` FFI helper, or a leaked Rust `{:?}` debug string in user-facing diagnostics.

> [!NOTE]
> The rules enforced by Stage 9 (`check_architecture_spec_structure`) implement the universal header, summary, and bidirectional reference invariants defined in [Authoring Docs](../../../guidelines/authoring-docs.md) (`GL-0010`).

## CLI Parity, Terminology, and Manifest Checks (Stages 1–5)

The first five stages validate user-facing toolchain documentation and link integrity across `docs/` and `README.md`:

1. **Active CLI Subcommands (`extract_active_subcommands` / `check_subcommands_documented`):** Parses `pub enum Commands` in [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) and verifies that every subcommand has a dedicated file under `docs/spec/toolchain/commands/<name>.md` or is documented in `docs/spec/toolchain/commands/README.md` or root `README.md`.
2. **Deprecated Terminology (`check_deprecated_terms`):** Scans all non-`milestones` Markdown files for entries in `DEPRECATED_TERMS` (legacy setup/toolbox scripts and removed CLI subcommands or flags) and `DEPRECATED_PATTERNS` (stale pre-v3 version strings and removed C FFI field-getter symbol names).
3. **Markdown Link Integrity (`verify_all_links`):** Validates every Markdown link outside fenced code blocks—including links whose label is formatted in inline code—resolving relative paths from each file's parent directory and supporting `file:///` URIs while skipping `http://`, `https://`, `mailto:`, and `#anchor` links.
4. **Manifest Sections (`check_manifest_sections_documented`):** Confirms that `docs/spec/compilation/project_config/manifest_schema.md` documents all six required top-level `manifest.yaml` sections (`configuration:`, `profiles:`, `native_library_checksums:`, `pre_compile:`, `post_compile:`, and `natives:`).
5. **CLI `--long` Flag Parity (`extract_cli_long_flags` / `check_cli_flag_parity`):** Parses `#[arg(...)]` attributes in `cli.rs`—excluding flags marked `hide = true`—and verifies that every visible `--long` flag appears in the corpus of `docs/spec/toolchain/commands/*.md`.

## Error-Code Parity, Diagnostic Hygiene, FFI, and `GL-0010` Structure (Stages 6–9)

The remaining four stages enforce compiler, runtime, FFI, and specification-structure invariants against source truth:

6. **Bidirectional Error-Code Parity (`check_error_code_parity`):** Extracts all `E####` and `R####` codes from `crates/solix-common/src/diagnostics/`, `crates/solix-compilation/src/diagnostics/`, `crates/solix-runtime/src/exceptions/errors.rs`, `[E####]` tags in `crates/solix-toolchain/src/` and `libraries/solixlib/`, and `E9001` in `test_pipeline_customization.rs`. It rejects duplicate formal enum code allocations and enforces 1:1 bidirectional parity against `docs/spec/compilation/diagnostics/`, `docs/spec/compilation/project_config/manifest_errors.md`, `docs/spec/runtime/errors/`, and `docs/spec/solixlib/errors/`.
7. **Diagnostic Message Hygiene (`check_diagnostic_message_hygiene`):** Scans diagnostic enums and error builders (`project.rs`, `pass3_type_checking.rs`, `vm/fast.rs`, `native/builtins.rs`, `context.rs`, `options.rs`) outside `#[cfg(test)]` blocks to forbid Rust `{:?}` debug formatting leaks and stale `manifest.toml` wording in user-facing error templates.
8. **C FFI `solix_vm_*` Parity (`check_ffi_symbol_parity`):** Extracts `pub unsafe extern "C" fn solix_vm_*` exports from `crates/solix-runtime/src/native/ffi.rs` and `static inline ... solix_vm_*` helpers from `ffi/c/include/solix_ffi.h`, verifying that every symbol is documented in `docs/spec/runtime/ffi/c_sdk.md`.
9. **Unified Architecture/Spec Structure (`check_architecture_spec_structure`):** Ensures the legacy `docs/wiki/` directory does not exist, verifies that every Markdown file under `docs/architecture/` and `docs/spec/` contains all eight mandatory markers (`**Tier**`, `**Architecture**`, `**Status**`, `**Last Verified**`, `## Summary`, `## References`, `### Uses / Redirects To`, and `### Used By / Referenced From`), enforces multi-paragraph `## Summary` depth (`>= 2` prose paragraphs) without verbatim duplication in downstream body sections, and enforces comprehensive length (`>= 180` lines) on domain architecture monographs under `docs/architecture/` (`GL-0010` / `GL-0005`).

> [!WARNING]
> Adding a new `Commands` variant, visible `--long` flag, `E####`/`R####` diagnostic code, or `solix_vm_*` C helper without updating its corresponding specification causes `verify_docs.py` to exit `1` and fail CI.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates.
- [Authoring Docs](../../../guidelines/authoring-docs.md) — Defines the `GL-0010` header, summary, and bidirectional reference markers enforced by Stage 9.
- [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md) — Companion diff-based gate checking `GL-0013` Trigger Matrix synchronization and single-letter variable hygiene.
- [Relative Link Integrity Auditor](doc_link_audit.md) — Standalone link-checking script sharing the same relative-link validation semantics as Stage 3.
- [Governance & Docs Unit Tests](governance_tests.md) — Python `unittest` suite validating `verify_docs.py` extraction and parity helpers.

### Used By / Referenced From
- [Verification Index](README.md) — Lists `verify_docs.py` as the primary codebase-to-documentation parity gate.
- [CI Workflow](../workflows/ci.md) — Runs `verify_docs.py` on pull requests and pushes to `dev`.
