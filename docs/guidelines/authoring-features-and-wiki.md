# Tutorial Guide Architecture & Unified Spec Taxonomy

## Document Metadata
* **Guideline ID:** GL-0012
* **Scope:** User Tutorials (`docs/guide/`), Architecture Entrypoints (`docs/architecture/`), and Unified Specifications (`docs/spec/`)
* **Status:** Final Implementation Standard
* **Audience:** Technical Writers, Toolchain Contributors, Language Designers
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Solix eliminates redundant documentation layers by unifying formal specifications and atomic module/reference docs into one structured **`docs/architecture/` -> `docs/spec/`** hierarchy, paired with a focused, tutorial-only **`docs/guide/`** track for onboarding and practical feature showcases.

---

## 2. Normative Invariants & Core Principles

1. **Unified Specification Hierarchy (`docs/architecture/` + `docs/spec/`):** All conceptual specifications, CLI command references, diagnostic error catalogs, primitive pages, FFI SDK references, and standard library API specs reside strictly under `docs/spec/` indexed by `docs/architecture/`. Parallel specification directories outside `docs/architecture/` and `docs/spec/` **SHALL NOT** be created.
2. **Practical Tutorial Rule for `docs/guide/`:** Guides in `docs/guide/` **MUST** teach practical, hands-on usage step-by-step through clear prose walkthroughs, runnable `.slx` or CLI examples (`solix new`, `solix add`, `solix test`, `solix run`), and explicit **Expected Output** blocks so readers can immediately verify every step locally. Guides **MUST NOT** duplicate deep grammar EBNF, exhaustive flag matrices, bytecode encodings, or heap/FFI ABI internals; instead, every guide **MUST** redirect readers naturally inside prose and callouts to the matching `docs/architecture/` and `docs/spec/` pages for formal contracts.
3. **Focused Guide Scope (`01`..`12`):** `docs/guide/` preserves a concise, curated 12-tutorial onboarding sequence:
   * `01_installation.md` — Install methods (`curl`/`irm` installers, nightly `dev`, Cargo source build, bundled package check) verified via `solix --version` with expected output.
   * `02_cli_overview.md` — Everyday CLI workflow guide (`new`, `init`, `add`, `check`, `compile`, `build`, `run`, `test`, `clean`, `install`, `uninstall`, `export`, `list`, `info`, `fmt`, `doc`, `wiki`; intentionally excludes editor protocol daemons `lsp` and `dap`) walking through real project creation, dependency management (`solix add`), testing (`solix test`), and execution (`solix run`) while delegating full option tables to `architecture/toolchain.md` and `spec/toolchain/commands/`.
   * `03_hello_world.md` — Step-by-step project scaffolding (`solix new`), editing `src/main.slx`, running via `solix run`, inspecting expected terminal output, and adding a first unit test via `solix test`.
   * `04_variables_and_types.md` through `10_generics.md` — Practical language tutorials pairing complete, runnable `.slx` programs with `solix run` commands, expected output blocks, and gradual links to `spec/language/`.
   * `11_native_rust.md` & `12_native_c.md` — Dedicated, separate tutorials building, testing, and running native plugins with `solix-ffi` (Rust) and `solix_ffi.h` (`solix::ffi` C/C++).

---

## 3. Structural Schema

### 3.1 Guide Document Template (`docs/guide/*.md`)

````markdown
# <Guide Number & Title>

> [!TIP]
> Concise sentence stating what you will build or accomplish in this tutorial and linking to the deeper Architecture/Spec reference.

## 1. Hands-On Walkthrough
Clear explanation + complete, runnable CLI workflow (`solix new`, `solix add`, `solix test`, `solix run`) or `GL-0010`-compliant Solix program.

```bash
solix run
```

**Expected Output:**
```text
Hello, Solix!
```

## Next & Further Reading
- Next Tutorial: [Next Guide](...)
- Deep Reference: [Architecture / Spec](...)
````

---

## 4. Lifecycle & Maintenance

* Guides **MUST** be updated whenever public installation methods, everyday CLI subcommands, Solix syntax, or FFI scaffolding templates change (`GL-0013`).
* Specialized topics (CICD workflows, benchmarking internals, VS Code extension internals, embedding internals) live under `docs/spec/` rather than inflating `docs/guide/`.

---

## 5. Verification Requirements

`scripts/ci/verify_docs.py` and `scripts/docs/build_docs_site.py` verify that all 12 guides and `guide/README.md` exist, link cleanly into `docs/architecture/` and `docs/spec/`, pass `GL-0011` single-letter variable checks, and compile cleanly into the offline `solix wiki` portal.

---

## 6. Anti-Patterns & Counter-Examples

1. **Exhaustive Flag Matrix Inside `02_cli_overview.md`:** Copying all flags of `solix build`, `solix compile`, and `solix run` into a getting-started guide creates duplicate maintenance and overwhelms beginners. **Fix:** Show only the 1-2 essential flags per command and link to `docs/spec/toolchain/commands/<cmd>.md`.
2. **Combining Rust and C FFI Tutorials in One Page:** Mixing Cargo `cdylib` setup with CMake `solix_ffi.h` targets confuses native extension authors. **Fix:** Maintain separate `11_native_rust.md` and `12_native_c.md` guides linking to `spec/runtime/ffi/rust_sdk.md` and `spec/runtime/ffi/c_sdk.md`.
3. **Documenting `solix lsp` / `solix dap` in Beginner CLI Onboarding:** Language servers and debug adapters are launched automatically by IDEs over stdio/TCP rather than manually by end users. **Fix:** Omit `lsp` and `dap` from `02_cli_overview.md` and specify them under `docs/spec/toolchain/commands/` and `docs/spec/toolchain/services/`.

---

## 7. Compliance & Exceptions

New tutorial pages in `docs/guide/` require maintainer approval confirming the topic is genuinely beginner/task-oriented rather than a formal subsystem specification belonging under `docs/spec/`.
