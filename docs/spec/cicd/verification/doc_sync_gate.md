# Code-to-Doc Sync & `GL-0011` Gate (`doc_sync_check.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/doc_sync_check.py`](../../../../scripts/ci/doc_sync_check.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Code-to-Doc Sync & `GL-0011` Gate ([`scripts/ci/doc_sync_check.py`](../../../../scripts/ci/doc_sync_check.py)) enforces two complementary governance invariants on every pull request and push: code-to-documentation synchronization under the `GL-0013` Trigger Matrix ([Doc Update Protocol](../../../guidelines/documentation-update-protocol.md)), and `GL-0011` identifier hygiene prohibiting single-letter variable declarations in documentation code blocks. By comparing modified repository files against a base git reference, the gate prevents compiler, runtime, CLI, standard library, or CI workflow changes from landing without corresponding updates to their normative specifications.

Because automated dependency updates—such as weekly Cargo, npm, and GitHub Actions bumps opened under the [Dependabot Update & Grouping Policy](dependabot_config.md)—modify `Cargo.toml`, `Cargo.lock`, `package.json`, or `.github/workflows/*.yml` without altering language or toolchain semantics, `doc_sync_check.py` pre-filters the diff through `is_pure_dependency_bump_diff`. Files whose diffs consist strictly of lockfile updates, dependency-table edits, or 40-character GitHub Action SHA rotations are exempted from the Trigger Matrix before any violation is evaluated, while any substantive non-dependency edit remains strictly gated.

> [!NOTE]
> While `doc_sync_check.py` checks *whether* documentation was updated alongside code changes and validates `GL-0011` variable naming, symbol-level parity (CLI subcommands, `--long` flags, diagnostic codes, and `solix_vm_*` exports) is enforced separately by the [Comprehensive Documentation Verifier](doc_verification.md).

## CLI Flags, Diff Resolution, and Exit Semantics

The script changes its working directory to the repository root and supports two optional flags. Both the `GL-0013` Trigger Matrix (`check_trigger_matrix`) and `GL-0011` single-letter variable audit (`check_single_letter_variables`) run to completion before exit.

```bash
# Check PR diff against origin/dev for GL-0013 sync + GL-0011 hygiene
python3 scripts/ci/doc_sync_check.py --base origin/dev

# Audit every Markdown file under docs/ for GL-0011 single-letter variables
python3 scripts/ci/doc_sync_check.py --all-docs
```

| Flag / Exit Code | Value / Default | Behavior |
| :--- | :--- | :--- |
| `--base <ref>` | `None` | Compares `<base>...HEAD` (all-zero SHA resolves to `HEAD~1`), falling back to `git diff --name-only <base>` or `git status --porcelain`. |
| `--all-docs` | `false` | Scans every Markdown file under `docs/` for `GL-0011` compliance instead of only modified `docs/*.md` files. |
| Exit `0` | Pass | Zero `trigger_violations` and zero `gl0011_violations`. |
| Exit `1` | Fail | One or more `GL-0013` Trigger Matrix or `GL-0011` code-block violations printed to stdout. |

```text
=== Solix Documentation Synchronization & Quality Gate ===
Discovered 4 modified file(s).
[PASS] Trigger Matrix Check: All modified code subsystems have synchronized documentation.
Auditing 407 markdown file(s) for GL-0011 compliance...
[PASS] GL-0011 Check: Zero single-letter variables found.

Audit PASSED successfully.
```

## Pure Dependency Bump Exemptions (`is_pure_dependency_bump_diff`)

Before evaluating the Trigger Matrix, `filter_non_dependency_files` resolves the merge-base revision via `_resolve_base_revision` and inspects each modified file's prior blob, current working-tree contents, and unified diff using `is_pure_dependency_bump_diff`. A file is exempted only when it satisfies one of four strict structural rules:

1. **Lockfiles:** Any file whose basename is `Cargo.lock`, `package-lock.json`, `yarn.lock`, or `pnpm-lock.yaml` is unconditionally exempted.
2. **npm Manifests (`package.json`):** Both old and new JSON payloads must parse cleanly as objects and remain identical once `_NPM_DEP_KEYS` (`dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies`, `overrides`, `resolutions`) are stripped.
3. **Cargo Manifests (`Cargo.toml`):** Both old and new TOML payloads must parse via `tomllib` and remain identical after `_strip_cargo_dependencies` removes top-level `dependencies`, `dev-dependencies`, `build-dependencies`, `workspace.dependencies`, and per-target `target.<cfg>.{dependencies,dev-dependencies,build-dependencies}` tables.
4. **GitHub Workflows and Actions (`.github/workflows/*.yml`, `.github/actions/*.yml`):** Every non-blank added (`+`) and removed (`-`) line in the unified diff must match `_ACTION_USES_LINE_RE` (`uses: <owner>/<repo>[/<path>]@<40-hex-sha>`) and the sorted list of removed action slugs must equal the sorted list of added action slugs, guaranteeing that only pinned SHA versions changed.

> [!IMPORTANT]
> Any edit to a workflow's `permissions:`, `on:`, `env:`, or `run:` blocks—or any unpinned tag reference—fails `_ACTION_USES_LINE_RE` matching and immediately subjects the PR to the `CI Workflows & Release Governance` Trigger Matrix rule.

## `GL-0013` Trigger Matrix and `GL-0011` Code-Block Audit

Every non-exempted file in `substantive_files` is matched against the sixteen rules in `TRIGGER_MATRIX`. If any file matches a subsystem's regex `pattern`, at least one modified file in the diff must share a prefix or exact path in that rule's `required_docs` list:

| Subsystem Rule | Code Path Pattern | Required Documentation Paths (At Least One) |
| :--- | :--- | :--- |
| `CLI Subsystem` | `^crates/solix-toolchain/src/(cli\|commands)/` | `docs/spec/toolchain/cli/`, `docs/spec/toolchain/commands/`, `docs/guide/02_cli_overview.md` |
| `Lexer & Tokens` | `^crates/solix-compilation/src/phases/lexing/` | `docs/spec/compilation/pipeline/lexer.md`, `docs/spec/language/primitives/`, `docs/spec/compilation/diagnostics/` |
| `Parser & AST` | `^crates/solix-compilation/src/phases/parser/` | `docs/spec/compilation/pipeline/parser.md`, `docs/spec/language/statements/`, `docs/spec/language/expressions/`, `docs/spec/compilation/diagnostics/` |
| `Type Binder` | `^crates/solix-compilation/src/phases/binder/` | `docs/spec/compilation/pipeline/binder/`, `docs/spec/language/modifiers/`, `docs/spec/compilation/diagnostics/` |
| `Bytecode Optimizer & Escape Analysis` | `^crates/solix-compilation/src/phases/optimizer/` | `docs/spec/compilation/pipeline/optimizer/`, `docs/spec/runtime/memory/arc.md`, `docs/spec/runtime/execution/isa.md` |
| `Bytecode Emitter` | `^crates/solix-compilation/src/phases/emitter/` | `docs/spec/compilation/pipeline/emitter/`, `docs/spec/runtime/execution/isa.md` |
| `Register VM & Bytecode Opcodes` | `^(crates/solix-runtime/src/vm/\|crates/solix-common/src/bytecode/)` | `docs/spec/runtime/execution/`, `docs/spec/runtime/memory/`, `docs/spec/runtime/errors/` |
| `Native Interop & FFI` | `^(crates/solix-runtime/src/native/\|ffi/)` | `docs/spec/runtime/ffi/`, `docs/guide/11_native_rust.md`, `docs/guide/12_native_c.md` |
| `Standard Library` | `^libraries/solixlib/src/` | `docs/spec/solixlib/` |
| `Project Manifest & Scaffolding` | `^(crates/solix-toolchain/assets/scripts/(solix_scaffold\|solix_build)\.py\|crates/solix-toolchain/src/commands/new\.rs\|crates/solix-common/src/project\.rs)$` | `docs/spec/toolchain/commands/new.md`, `docs/spec/compilation/project_config/`, `docs/guide/03_hello_world.md` |
| `Diagnostics & Error Codes` | `^crates/(solix-common\|solix-compilation\|solix-runtime)/src/(diagnostics/\|exceptions/errors\.rs)` | `docs/spec/compilation/diagnostics/`, `docs/spec/runtime/errors/`, `docs/spec/solixlib/errors/` |
| `VS Code Extension & Grammars` | `^editors/vscode/(src/\|syntaxes/\|package\.json\|README\.md)` | `docs/spec/toolchain/services/vscode/`, `editors/vscode/README.md` |
| `LSP & Formatting Subsystem` | `^(crates/solix-lsp/src/\|crates/solix-toolchain/src/commands/(lsp\|fmt)\.rs)` | `docs/spec/toolchain/commands/lsp.md`, `docs/spec/toolchain/commands/fmt.md`, `docs/spec/toolchain/services/lsp/protocol.md` |
| `CI Workflows & Release Governance` | `^\.github/(workflows\|actions)/` | `docs/guidelines/pr-and-release-governance.md`, `docs/guidelines/branching-conventions.md`, `CONTRIBUTING.md`, `docs/spec/cicd/workflows/` |
| `Benchmarks & Telemetry` | `^scripts/bench/.*\.py$` | `docs/spec/cicd/benchmarks/` |
| `Governance & Offline Docs Scripts` | `^scripts/(ci\|docs\|release)/.*\.py$` | `docs/guidelines/pr-and-release-governance.md`, `docs/guidelines/documentation-update-protocol.md`, `docs/guidelines/authoring-docs.md`, `CONTRIBUTING.md`, `docs/spec/toolchain/commands/wiki.md`, `docs/spec/cicd/verification/`, `docs/spec/cicd/publishing/` |

For `GL-0011` hygiene, `check_single_letter_variables` scans fenced code blocks tagged `solix`, `rust`, or untagged (`""`) using `SINGLE_LETTER_VAR_REGEX`, which flags single-letter declarations following `int32`, `int64`, `float32`, `float64`, `bool`, `string`, `let`, `var`, or `mut`. Code blocks containing a `// FLAWED`, `// BAD`, or `// Anti-Pattern` marker skip subsequent lines in that block so documented counter-examples remain valid.

> [!TIP]
> Unit tests covering `is_pure_dependency_bump_diff`, `TRIGGER_MATRIX` exemptions, and `GL-0011` scanning live in [Governance & Docs Unit Tests](governance_tests.md).

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates.
- [Doc Update Protocol](../../../guidelines/documentation-update-protocol.md) — Normative `GL-0013` specification defining when code changes require documentation updates.
- [Comprehensive Documentation Verifier](doc_verification.md) — Companion gate checking symbol-level CLI, diagnostic, manifest, FFI, and `GL-0010` header parity.
- [Dependabot Update & Grouping Policy](dependabot_config.md) — Dependency update policy whose PRs rely on `is_pure_dependency_bump_diff` exemptions.
- [Governance & Docs Unit Tests](governance_tests.md) — Python `unittest` suite verifying `doc_sync_check.py` bump filters and trigger rules.

### Used By / Referenced From
- [Verification Index](README.md) — Lists the code-to-doc sync gate as a core documentation governance check.
- [CI Workflow](../workflows/ci.md) — Runs `doc_sync_check.py` on pull requests and pushes to enforce synchronization.
- [Dependabot Auto-Merge](../workflows/dependabot_auto_merge.md) — Relies on `doc_sync_check.py` passing cleanly on pure dependency and action SHA bumps.
