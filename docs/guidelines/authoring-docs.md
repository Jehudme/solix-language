# Common Documentation Standard & Zero-Drift Invariants

## Document Metadata
* **Guideline ID:** GL-0010
* **Scope:** Universal Documentation (`README.md`, `docs/guide/`, `docs/architecture/`, `docs/spec/`, `docs/guidelines/`)
* **Status:** Final Implementation Standard
* **Audience:** Core Systems Engineers, Compiler Architects, Documentation Authors, Autonomous Agents
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Documentation for a programming language, compiler, virtual machine, and CLI toolchain fails when pages collapse into shallow two-sentence stubs, unmotivated link dumps, or unbroken 300-word walls of prose that bury flags, precedence tables, or binary layouts inside dense paragraphs. Equally damaging is structural ambiguity (blending beginner showcases, conceptual system monographs, and low-level contracts without clear boundaries) or temporal drift (quoting removed flags, invalid `.slx` syntax, or historical design comparisons).

This specification establishes the **Common Documentation Standard** shared across every documentation file in the Solix repository so per-architecture rulesets ([GL-0005](authoring-specs.md)) and tutorial rules ([GL-0012](authoring-features-and-wiki.md)) do not duplicate universal quality invariants. Every page written under this standard must enable an engineer or user to understand **what** a component is, **why** it exists, **how** it works mechanically, and **where** to go next — pairing crisp prose for rationale and invariants with structured Markdown tables for lookup data and Mermaid diagrams for flows.

---

## 2. Normative Invariants & Core Principles

1. **Cohesive Single-Subject Rule:** Every Markdown file **MUST** document one coherent subject. Bundling unrelated domains under a single file (for example combining bytecode verification with package store resolution) is **PROHIBITED** outside multi-page index `README.md` overviews. However, tightly coupled micro-capabilities that share a single lifecycle or protocol surface (such as LSP/DAP/VS Code protocol facets or compact single-leaf topics) **MAY** be grouped into one cohesive behavioral specification rather than fragmented into 42-line boilerplate stubs.
2. **Category Grouping Rule:** When an architectural area contains multiple substantial sub-concepts with independent contracts, that area **SHOULD** be modeled as a directory containing a category `README.md` overview plus one leaf file per sub-concept. Avoid creating single-file subdirectories or micro-stub leaves when a cohesive behavioral spec communicates the contract more clearly.
3. **Current-State-Only Rule:** Technical documentation (`docs/architecture/`, `docs/spec/`, `docs/guide/`, `README.md`) **MUST** describe solely the current verified behavior of the codebase. Migration notes, release diaries, and comparisons to past versions ("previously in Solix v1/v2...") are **STRICTLY PROHIBITED**.
4. **Standard Header Block (Mandatory on `architecture/` & `spec/`):** Every file under `docs/architecture/` and `docs/spec/` **MUST** open with a clean title (`# <Subject>`), a metadata table (`Tier`, `Architecture`, `Status`, `Source Scope`, `Last Verified`), and a substantive `## Summary`.
5. **Substantive `## Summary` (No Micro-Stubs, No Padding):**
   * **Architecture documents** (`docs/architecture/<arch>.md`) and **Category `README.md` overviews** **MUST** write `## Summary` as **at least 2 crisp prose paragraphs** introducing the domain's scope, architectural rationale, crate boundaries, and operational lifecycle.
   * **Leaf Specifications** (`docs/spec/.../*.md`) **MUST** write `## Summary` as **1 to 2 concise, substantive prose paragraphs** explaining what the module does, why it is designed that way, and how it interacts with neighboring stages. Concise 1-paragraph summaries are explicitly permitted on leaf specs; authors **MUST NOT** artificially pad summaries into multi-paragraph walls merely to satisfy a paragraph count.
   * **No Duplicated Stubs:** Downstream body sections **MUST NOT** repeat `## Summary` text verbatim; each subsequent section adds concrete formal contracts, invariants, tables, diagrams, examples, or edge cases.
6. **Prose for Why, Tables for Lookup, Visuals for Flow:**
   * Authors **MUST** use concise, clear prose paragraphs to explain architectural rationale (*why*), behavioral invariants, safety boundaries, and design trade-offs. Prose paragraphs **SHOULD** remain crisp and scannable (avoid unbroken walls exceeding ~150 words).
   * Authors are explicitly **PERMITTED** and **RECOMMENDED** to use Markdown tables for structured lookup data — including CLI flags and defaults, operator precedence, modifier compatibility matrices, numeric widening rules, profile baselines, binary wire offsets, API Method/Throws summaries, error code indices, and CI workflow job matrices — introduced by a brief framing sentence rather than buried inside narrative paragraphs.
   * Authors are explicitly **RECOMMENDED** to use Mermaid diagrams (`flowchart`, `sequenceDiagram`, `stateDiagram-v2`) to illustrate compilation pipelines, state machines, memory layouts, and workflow DAGs.
7. **Gradual Narrative Redirection (No Unexplained Links):**
   * Authors **MUST NOT** leave bare cross-reference links at the end of a thin stub without first explaining how components connect in context.
   * Links to deeper or sibling specs **MUST** appear naturally inline inside prose paragraphs and contextual GitHub alert banners (`> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`) at the exact point in the explanation where a reader would naturally want full formal details, explaining *what* the linked page specifies and *why* it applies.
8. **Mandatory GitHub Callouts:** Authors **SHOULD** apply standard GitHub Flavored Markdown alert banners strategically alongside narrative redirects:
   * `> [!NOTE]` — Design rationale, contextual background, gradual deep-dive redirections, or default behaviors.
   * `> [!TIP]` — Ergonomic workflows, debugging advice, or performance optimization paths.
   * `> [!IMPORTANT]` — Normative invariants, pass ordering constraints, or safety boundaries.
   * `> [!WARNING]` — Common failure modes, compile-time diagnostic triggers, or runtime traps.
   * `> [!CAUTION]` — Security boundaries (`--no-verify`, FFI `unsafe`, container tampering, host command execution).
9. **Structured `## References` Catalog:** In addition to in-prose gradual redirects, every `docs/architecture/` and `docs/spec/` page **MUST** terminate with a `## References` section containing `### Uses / Redirects To`, where every entry carries a concise explanatory sentence describing the dependency relationship.
   * On **Architecture monographs** and **Category `README.md` overviews**, `### Used By / Referenced From` remains **REQUIRED** to anchor top-down and bottom-up navigation.
   * On **Leaf Specifications**, `### Used By / Referenced From` is **OPTIONAL** when reverse backlinks are auto-generated by `scripts/docs/build_docs_site.py`, though authors **MAY** include it when explicit upstream narrative context adds clarity.
10. **Zero Invalid Code & `GL-0011` Hygiene:** All `.slx` examples **MUST** conform to current Solix syntax (`package ...;`, `import ...;`, `public class Main { public static int32 main() ... }`, `::` for static/enum scope resolution, `.` for instance access, no modifiers on `~ClassName()`, no bare top-level statements). Single-letter variable, parameter, and field identifiers (`x`, `y`, `i`, `n`) remain **STRICTLY FORBIDDEN** outside documented counter-examples flagged `// Anti-Pattern` (matching [GL-0011](language-conventions.md)). Conventional single-letter generic type parameters (`<T>`, `<K, V>`, `<U>`, `<E>`) are explicitly **PERMITTED** in Solix `.slx` language and stdlib documentation to match `libraries/solixlib/src/`, while Rust code examples under `crates/` retain `GL-0011`'s multi-letter generic naming rule (`ItemType`, `ValueType`).
11. **Verification against Source of Truth:** Authors **MUST** verify every flag, opcode, struct field, diagnostic code, FFI signature, and script path directly against Rust/Solix/C/Python/YAML source files rather than copying legacy prose or writing generic filler.

---

## 3. Structural Specification & Schema

### 3.1 Repository Documentation Layout

```text
README.md                 # Concise project front door -> docs/README.md & docs/guide/01_installation.md
docs/
├── README.md             # Master Documentation Hub
├── guide/                # Practical tutorial guides -> architecture/ & spec/
├── architecture/         # 6 Focused Domain Architecture Monographs (system boundaries, diagrams & routing)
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
Concise first paragraph: what this component is, where it sits in the system, why it exists, and how it connects to neighboring layers (weaving natural inline links such as [Related Spec](...) where helpful).

(Optional second paragraph on leaf specs; mandatory second paragraph on architecture and category `README.md` pages: operational lifecycle, key invariants, and trade-offs.)

> [!NOTE]
> Contextual deep-dive pointer explaining *what* downstream contract is specified in [Sibling / Lower Spec](...) and *when* an implementer needs to inspect it.

... (Architecture-Specific sections per GL-0005: crisp prose for rationale & invariants, Markdown tables for lookup data, Mermaid diagrams for flows, and verified examples) ...

## References

### Uses / Redirects To
- [Target Leaf Spec](...) — Concise sentence explaining how this module delegates to or depends on the target specification.

### Used By / Referenced From  <!-- Required on Architecture & Category README.md; Optional on Leaf Specs -->
- [Parent Architecture / Folder](README.md) — Concise sentence explaining this page's role within the parent subsystem.
````

### 3.3 Offline `solix wiki` Portal Inclusion

All user documentation under `docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/` is compiled into the offline HTML documentation portal by `scripts/docs/build_docs_site.py` and embedded into the toolchain binary for `solix wiki`. `docs/guidelines/` remains repository-internal engineering governance and **MUST** remain excluded from `solix wiki` bundles.

---

## 4. Authoring Workflow

1. Identify the single target Architecture (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) and locate the leaf path under `docs/spec/<arch>/` or monograph under `docs/architecture/`.
2. Inspect the backing implementation thoroughly in `crates/`, `ffi/`, `libraries/solixlib/`, `.github/`, or `scripts/` so every algorithm, invariant, field, flag, and diagnostic reflects verified code.
3. Draft the page using Section 3.2 + the matching Architecture-Specific Ruleset ([GL-0005](authoring-specs.md)): use crisp prose for rationale and invariants, Markdown tables for lookup data, Mermaid diagrams for pipelines/state machines/DAGs, and gradual contextual redirects.
4. Update `### Uses / Redirects To` and parent `README.md` navigation tables (plus `### Used By / Referenced From` on architecture and category overview pages).
5. Run the pre-merge gate ([GL-0013](documentation-update-protocol.md)) cleanly before committing.

---

## 5. Verification & CI Gates

Automated scripts enforce compliance across all pull requests:
* `scripts/ci/verify_docs.py` — Validates CLI subcommands, visible `--long` flags, error codes, `solix_vm_*` exports, deprecated terms, standard headers, non-empty summary prose (1+ paragraph on leaf specs, 2+ on architecture/overview pages), zero copied-summary stubs, architecture monograph floor (`>= 90` lines), `### Uses / Redirects To` references, and relative link integrity.
* `scripts/ci/verify_doc_links.py` — Audits every Markdown link in `README.md` and `docs/`.
* `scripts/ci/doc_sync_check.py` — Enforces code-to-doc synchronization and `GL-0011` identifier hygiene.
* `scripts/docs/build_docs_site.py` — Builds offline HTML output from `docs/guide/`, `docs/architecture/`, and `docs/spec/`.

---

## 6. Anti-Patterns & Counter-Examples

1. **Micro-Stub Summary + Reference Dump:** Writing two sentences in `## Summary`, repeating one of them verbatim under `## Contract`, and listing five unmotivated links under `## References` forces readers to bounce between pages without understanding mechanics. **Fix:** Write a substantive summary explaining what the module does and why, then dedicate body sections to concrete contracts, lookup tables, diagrams, and verified examples.
2. **Unbroken 300-Word Prose Walls Hiding Lookup Data:** Explaining 18 CLI flags, 12 operator precedence levels, or 16 binary header offsets as three consecutive 200-word paragraphs makes scanning impossible and encourages copy-paste errors. **Fix:** Introduce the design rationale in a crisp prose paragraph (<150 words), then present the flags, precedence rules, or offsets in a clean Markdown lookup table.
3. **Micro-Fragmented Boilerplate Stubs:** Splitting tightly coupled micro-capabilities (such as individual LSP protocol notifications or 1-method facets) into half a dozen 42-line files dominated by header/footer tables degrades readability. **Fix:** Group tightly coupled protocol facets into one cohesive behavioral specification while preserving separate files for genuinely independent subsystems.
4. **Historical Comparison Prose:** Writing *"Previously `manifest.toml` was used before YAML migration..."* adds cognitive noise and causes users to copy legacy configuration names. **Fix:** Document only `manifest.yaml` as the current format.

---

## 7. Compliance & Exceptions

Deviations from the Common Documentation Standard require explicit maintainer sign-off recorded in the pull request description alongside justification why a temporary structural exception does not break CI parity gates ([GL-0013](documentation-update-protocol.md)).
