# Common Documentation Standard & Zero-Drift Invariants

## Document Metadata
* **Guideline ID:** GL-0010
* **Scope:** Universal Documentation (`README.md`, `docs/guide/`, `docs/architecture/`, `docs/spec/`, `docs/guidelines/`)
* **Status:** Final Implementation Standard
* **Audience:** Core Systems Engineers, Compiler Architects, Documentation Authors, Autonomous Agents
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Documentation for a programming language, compiler, virtual machine, and CLI toolchain fails whenever two defects appear: structural ambiguity (mixing high-level architecture overviews, granular specifications, and beginner tutorials in the same page) and temporal drift (stale flags, unverified code snippets, or historical comparisons against superseded designs).

This specification establishes the **Common Documentation Standard** shared by every document in the Solix repository so per-architecture rulesets ([GL-0005](authoring-specs.md)) do not duplicate universal structural rules.

---

## 2. Normative Invariants & Core Principles

1. **Strict Single-Subject Rule:** Every Markdown file **MUST** document **one subject only**. Bundled page titles or filenames joined by `&`, `and`, or `/` (for example `collections_and_maps.md` or `vm & jit`) are **PROHIBITED** outside multi-page index `README.md` overviews. When subjects interact, each lives in its own file and links explicitly to the other.
2. **Category Grouping Rule:** When an architectural area contains multiple distinct sub-concepts, that area **MUST** be modeled as a directory containing a category `README.md` overview plus one leaf file per sub-concept rather than combining sibling topics into a monolith.
3. **Current-State-Only Rule:** Technical documentation (`docs/architecture/`, `docs/spec/`, `docs/guide/`, `README.md`) **MUST** describe solely the current verified behavior of the codebase. Migration notes, release diaries, and comparisons to past versions ("previously in Solix v1/v2...") are **STRICTLY PROHIBITED**.
4. **Standard Header Block (Mandatory on `architecture/` & `spec/`):** Every file under `docs/architecture/` and `docs/spec/` **MUST** open with a clean title (`# <Subject>`), a metadata table (`Tier`, `Architecture`, `Status`, `Source Scope`, `Last Verified`), and a concise **Summary** stating what the component is and why it exists.
5. **Mandatory GitHub Callouts:** Authors **MUST** apply standard GitHub Flavored Markdown alert banners consistently where semantics match:
   * `> [!NOTE]` — Design rationale, contextual background, or default values.
   * `> [!TIP]` — Ergonomic workflows or performance recommendations.
   * `> [!IMPORTANT]` — Normative invariants, hard constraints, or required execution ordering.
   * `> [!WARNING]` — Common failure modes, compile-time errors, or runtime traps.
   * `> [!CAUTION]` — Security boundaries (`--no-verify`, FFI `unsafe`, host execution).
6. **Mandatory Bidirectional Cross-References:** Every `docs/architecture/` and `docs/spec/` page **MUST** terminate with a `## References` section split into two explicit subsections:
   * `### Uses / Redirects To` — Lower-level modules, specs, or dependencies invoked by this subject.
   * `### Used By / Referenced From` — Parent index/architecture and upstream callers that rely on this subject.
7. **Zero Invalid Code & `GL-0011` Hygiene:** All `.slx` examples **MUST** conform to current Solix syntax (`package ...;`, `import ...;`, `public class Main { public static int32 main() ... }`, `::` for static/enum scope resolution, `.` for instance access, no modifiers on `~ClassName()`, no bare top-level statements). Single-letter variables and type parameters (`x`, `y`, `i`, `n`, `T`) are **STRICTLY FORBIDDEN** outside documented counter-examples flagged `// Anti-Pattern`.
8. **Verification against Source of Truth:** Authors **MUST** verify every flag, opcode, struct field, diagnostic code, FFI signature, and script path directly against Rust/Solix/Python/YAML source files rather than copying legacy prose.

---

## 3. Structural Specification & Schema

### 3.1 Repository Documentation Layout

```text
README.md                 # Concise project front door -> docs/README.md & docs/guide/01_installation.md
docs/
├── README.md             # Master Documentation Hub
├── guide/                # Streamlined showcase tutorials -> architecture/ & spec/
├── architecture/         # 6 high-level Domain Architectures (what exists, why, & routing)
├── spec/                 # Unified normative specifications organized by the 6 architectures
│   ├── language/
│   ├── compilation/
│   ├── runtime/
│   ├── toolchain/
│   ├── solixlib/
│   └── cicd/
└── guidelines/           # Engineering & governance standards (excluded from user HTML portal)
```

### 3.2 Canonical Page Header & Footer Template (`architecture/` & `spec/`)

````markdown
# <Subject Name>

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture / Category Overview / Leaf Specification |
| **Architecture** | `language` / `compilation` / `runtime` / `toolchain` / `solixlib` / `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`path/to/source.rs`](../../...) |
| **Last Verified** | `YYYY-MM-DD` |

## Summary
One to three sentences stating strictly what this module is and why it exists.

> [!IMPORTANT]
> Non-negotiable contract or invariant.

... (Architecture-specific sections per GL-0005) ...

## References

### Uses / Redirects To
- [Target Leaf Spec](...) — Why this module delegates to or invokes it.

### Used By / Referenced From
- [Parent Architecture / Folder](README.md) — Role within parent subsystem.
````

### 3.3 Offline `solix wiki` Portal Inclusion

All user documentation under `docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/` is compiled into the offline HTML documentation portal by `scripts/docs/build_docs_site.py` and embedded into the toolchain binary for `solix wiki`. `docs/guidelines/` remains repository-internal engineering governance and **MUST** remain excluded from `solix wiki` bundles.

---

## 4. Authoring Workflow

1. Identify the single target Architecture (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) and locate the leaf path under `docs/spec/<arch>/`.
2. Inspect the backing implementation in `crates/`, `ffi/`, `libraries/solixlib/`, `.github/`, or `scripts/`.
3. Draft or update the page using Section 3.2 + the corresponding Architecture-Specific Ruleset ([GL-0005](authoring-specs.md)).
4. Update both ends of every new relationship (`Uses / Redirects To` and `Used By / Referenced From`), including parent `README.md` indexes.
5. Run the pre-merge gate ([GL-0013](documentation-update-protocol.md)) before committing.

---

## 5. Verification & CI Gates

Automated scripts enforce compliance across all pull requests:
* `scripts/ci/verify_docs.py` — Validates CLI subcommands, visible `--long` flags, error codes, `solix_vm_*` exports, deprecated terms, standard headers, bidirectional link presence, and relative link targets.
* `scripts/ci/verify_doc_links.py` — Audits every Markdown link in `README.md` and `docs/`.
* `scripts/ci/doc_sync_check.py` — Enforces code-to-doc synchronization and `GL-0011` identifier hygiene.
* `scripts/docs/build_docs_site.py` — Builds offline HTML output from `docs/guide/`, `docs/architecture/`, and `docs/spec/`.

---

## 6. Anti-Patterns & Counter-Examples

1. **Bundled `&` Specification:** Combining `Package Store & Cache` in one file forces readers searching for cache invalidation to sift through disk layout contracts and violates single-subject modularity. **Fix:** Split into `store/package_store.md` and `store/package_cache.md` linked from `store/README.md`.
2. **Historical Comparison Prose:** Writing *"Previously `manifest.toml` was used before YAML migration..."* adds cognitive noise and causes users to copy legacy configuration names. **Fix:** Document only `manifest.yaml` as the current format.
3. **One-Way References Only:** Linking from `compile.md` -> `bytecode_emitter.md` without recording the reverse link leaves maintainers unsure which toolchain commands break when an emitter stage changes. **Fix:** Maintain symmetric `Uses / Redirects To` and `Used By / Referenced From` lists.

---

## 7. Compliance & Exceptions

Deviations from the Common Documentation Standard require explicit maintainer sign-off recorded in the pull request description alongside justification why a temporary structural exception does not break CI parity gates ([GL-0013](documentation-update-protocol.md)).
