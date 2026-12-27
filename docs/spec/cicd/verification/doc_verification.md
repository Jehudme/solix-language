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

Running without mandatory CLI flags, `verify_docs.py` executes all nine checks sequentially, collects every defect into a unified failure list, and exits `0` only when zero defects are found (otherwise printing every itemized failure and exiting `1`). This exhaustive check complements the diff-scoped [Code-to-Doc Sync & `GL-0011` Gate](doc_sync_gate.md), the [Relative Link Integrity Auditor](doc_link_audit.md), `scripts/ci/verify_error_code_tests.py` (which verifies every active `E0xxx` and `R0xxx` code is both emitted in production sources and asserted in real tests), and `scripts/ci/verify_stdlib_test_coverage.py` (which verifies 100% of public `solixlib` classes, constructors, methods, and operators are covered by `libraries/solixlib/tests/`) by catching subtle regressions—such as a newly added `clap` flag, a renamed `solix_vm_*` FFI helper, or a leaked Rust `{:?}` debug string in user-facing diagnostics.

> [!NOTE]
> The rules enforced by Stage 9 (`check_architecture_spec_structure`) implement the universal header, summary, and bidirectional reference invariants defined in [Authoring Docs](../../../guidelines/authoring-docs.md) (`GL-0010`).

## Local Invocation, Exit Codes & Example Output

`verify_docs.py` accepts no CLI flags and discovers the repository root automatically relative to its own path.

```bash
python3 scripts/ci/verify_docs.py
python3 scripts/ci/verify_doc_examples.py
```

`verify_doc_examples.py` scans fenced ```` ```solix ```` blocks across `docs/guide/` and `docs/spec/`, skips fragments and blocks tagged `solix,compile_fail` / `solix,no_check`, and compile-checks full programs with `solix compile source --check` (linking the locally installed `solix-standart` package when `import solix.` is present).

| Exit Code | Condition |
| :--- | :--- |
| `0` | All 9 verification stages passed with zero defects. |
| `1` | `docs/` is missing or one or more stages reported defects (every itemized failure is printed before exit). |

```text
=== Solix Automated Documentation Drift & Integrity Verifier ===
Auditing 408 documentation markdown file(s)...
1. Checking 20 active CLI subcommand(s)...
   [PASS] All active CLI subcommands are documented.
...
9. Checking standard headers, references & unified structure...
   [PASS] Unified architecture/spec headers & references verified.

[PASS] Documentation Verification PASSED with 0 defects.
```

## Nine-Stage Verification Matrix

The verifier runs nine sequential checks against live Rust, Solix, and C source trees and collects every defect before exiting:

| Stage | Function(s) | Source Truth & Invariant Checked |
| :--- | :--- | :--- |
| **1. CLI Subcommands** | `extract_active_subcommands`, `check_subcommands_documented` | Parses `pub enum Commands` in [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs); requires `docs/spec/toolchain/commands/<name>.md` or an entry in `commands/README.md` / root `README.md`. |
| **2. Deprecated Terms** | `check_deprecated_terms` | Scans all non-`milestones` Markdown files for entries in `DEPRECATED_TERMS` (legacy scripts, removed CLI subcommands/flags) and `DEPRECATED_PATTERNS` (stale pre-v3 versions and removed C FFI field-getter names). |
| **3. Link Integrity** | `verify_all_links` | Validates every Markdown link outside fenced code blocks (including inline-code labels), resolving relative paths and `file:///` URIs while skipping `http://`, `https://`, `mailto:`, and `#anchor` links. |
| **4. Manifest Sections** | `check_manifest_sections_documented` | Confirms `docs/spec/compilation/project_config/manifest_schema.md` documents all six required top-level `manifest.yaml` sections (`configuration:`, `profiles:`, `native_library_checksums:`, `pre_compile:`, `post_compile:`, `natives:`). |
| **5. CLI `--long` Flags** | `extract_cli_long_flags`, `check_cli_flag_parity` | Parses `#[arg(...)]` attributes in `cli.rs` (excluding `hide = true`) and asserts every visible `--long` flag appears in `docs/spec/toolchain/commands/*.md`. |
| **6. Error-Code Parity** | `check_error_code_parity` | Extracts `E####`/`R####` codes from `solix-common`, `solix-compilation`, `solix-runtime`, `solix-toolchain`, `libraries/solixlib`, and `E9001`; rejects duplicate formal enum codes and enforces 1:1 parity against `docs/spec/{compilation,runtime,solixlib}` error catalogs. |
| **7. Diagnostic Hygiene** | `check_diagnostic_message_hygiene` | Scans diagnostic enums and error builders (`project.rs`, `pass3_type_checking.rs`, `vm/fast.rs`, `native/builtins.rs`, `context.rs`, `options.rs`) outside `#[cfg(test)]` to forbid Rust `{:?}` debug leaks and stale `manifest.toml` wording. |
| **8. C FFI Symbols** | `check_ffi_symbol_parity` | Extracts `pub unsafe extern "C" fn solix_vm_*` exports from `crates/solix-runtime/src/native/ffi.rs` and `static inline ... solix_vm_*` helpers from `ffi/c/include/solix_ffi.h`; verifies all appear in `docs/spec/runtime/ffi/c_sdk.md`. |
| **9. `GL-0010` Structure** | `check_architecture_spec_structure` | Forbids legacy `docs/wiki/`; requires the 7 mandatory markers on all `docs/{architecture,spec}/` files plus `### Used By / Referenced From` on non-leaf files; enforces `>= 1` summary paragraph for leaf specs (`>= 2` for non-leaf) without verbatim body duplication, and `>= 90` lines for architecture monographs. |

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
