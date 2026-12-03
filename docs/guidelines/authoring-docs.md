# Common Documentation Standard & Zero-Drift Invariants

## Document Metadata
* **Guideline ID:** GL-0010
* **Scope:** Universal Documentation (`README.md`, `docs/guide/`, `docs/architecture/`, `docs/spec/`, `docs/guidelines/`)
* **Status:** Final Implementation Standard
* **Audience:** Core Systems Engineers, Compiler Architects, Documentation Authors, Autonomous Agents
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Executive Summary & Purpose

Documentation for a programming language, compiler, virtual machine, and CLI toolchain fails when pages collapse into shallow two-sentence stubs, bare bulleted summaries, or unmotivated lists of cross-reference links that force readers to click ten files before understanding how a single component works. Equally damaging is structural ambiguity (blending beginner showcases, conceptual system monographs, and low-level contracts without clear boundaries) or temporal drift (quoting removed flags, invalid `.slx` syntax, or historical design comparisons).

This specification establishes the **Common Documentation Standard** shared across every documentation file in the Solix repository so per-architecture rulesets ([GL-0005](authoring-specs.md)) and tutorial rules ([GL-0012](authoring-features-and-wiki.md)) do not duplicate universal quality invariants. Every page written under this standard must enable an engineer or user to understand **what** a component is, **why** it exists, **how** it works mechanically, and **where** to go next — all conveyed through rich, cohesive prose paragraphs rather than skeleton lists.

---

## 2. Normative Invariants & Core Principles

1. **Strict Single-Subject Rule:** Every Markdown file **MUST** document **one subject only**. Bundled page titles or filenames joined by `&`, `and`, or `/` (for example `collections_and_maps.md` or `vm & jit`) are **PROHIBITED** outside multi-page index `README.md` overviews. When subjects interact, each lives in its own file and links organically to the other with explicit explanation.
2. **Category Grouping Rule:** When an architectural area contains multiple distinct sub-concepts, that area **MUST** be modeled as a directory containing a category `README.md` overview plus one leaf file per sub-concept rather than combining sibling topics into a monolith.
3. **Current-State-Only Rule:** Technical documentation (`docs/architecture/`, `docs/spec/`, `docs/guide/`, `README.md`) **MUST** describe solely the current verified behavior of the codebase. Migration notes, release diaries, and comparisons to past versions ("previously in Solix v1/v2...") are **STRICTLY PROHIBITED**.
4. **Standard Header Block (Mandatory on `architecture/` & `spec/`):** Every file under `docs/architecture/` and `docs/spec/` **MUST** open with a clean title (`# <Subject>`), a metadata table (`Tier`, `Architecture`, `Status`, `Source Scope`, `Last Verified`), and a substantive multi-paragraph `## Summary`.
5. **Multi-Paragraph Explanatory `## Summary` (No Micro-Stubs):**
   * **Architecture documents** (`docs/architecture/<arch>.md`) **MUST** serve as comprehensive, project-scale systems manuals explaining the full domain end-to-end across multiple architectural sections, with `## Summary` alone comprising **at least 3 detailed paragraphs** introducing the domain's scope, architectural rationale, crate boundaries, and operational lifecycle.
   * **Category `README.md` overviews** and **Leaf Specifications** (`docs/spec/.../*.md`) **MUST** write `## Summary` as **multiple cohesive paragraphs** (never 1 to 3 sentences) explaining what the module does, why it is designed that way, and how it executes or interacts with neighboring stages.
   * **No Duplicated Stubs:** Downstream body sections **MUST NOT** repeat `## Summary` text verbatim; each subsequent section adds concrete formal contracts, invariants, binary layouts, workflows, examples, or edge cases.
6. **Prose-First Explanation Rule (Tables & Lists Reserved for Indexes):**
   * Authors **MUST NOT** summarize or explain a module, component, architecture, or concept using simple bullet lists or compact summary tables in place of prose. Explanations, workflows, mechanics, rationale, and flag/API behaviors **MUST** be written in full explanatory paragraphs.
   * Tables and bulleted indexes are **PERMITTED** for `README.md` directory navigation tables (paired with multi-paragraph summary prose introducing the category) and strict structured reference schemas (such as byte-offset bitfield layouts or ASCII trees) when introduced and explained in prose paragraphs.
7. **Gradual Narrative Redirection (No Unexplained Links):**
   * Authors **MUST NOT** leave bare cross-reference links at the end of a thin stub without first explaining how components connect in context.
   * Links to deeper or sibling specs **MUST** appear gradually inline inside prose paragraphs and contextual GitHub alert banners (`> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`) at the exact point in the explanation where a reader would naturally want full formal details, explaining *what* the linked page specifies and *why* it applies.
8. **Mandatory GitHub Callouts:** Authors **MUST** apply standard GitHub Flavored Markdown alert banners strategically alongside narrative redirects:
   * `> [!NOTE]` — Design rationale, contextual background, gradual deep-dive redirections, or default behaviors.
   * `> [!TIP]` — Ergonomic workflows, debugging advice, or performance optimization paths.
   * `> [!IMPORTANT]` — Normative invariants, pass ordering constraints, or safety boundaries.
   * `> [!WARNING]` — Common failure modes, compile-time diagnostic triggers, or runtime traps.
   * `> [!CAUTION]` — Security boundaries (`--no-verify`, FFI `unsafe`, container tampering, host command execution).
9. **Mandatory Bidirectional `## References` Catalog:** In addition to in-prose gradual redirects, every `docs/architecture/` and `docs/spec/` page **MUST** terminate with a `## References` section split into `### Uses / Redirects To` and `### Used By / Referenced From`, where every entry carries a full explanatory sentence describing the dependency relationship.
10. **Zero Invalid Code & `GL-0011` Hygiene:** All `.slx` examples **MUST** conform to current Solix syntax (`package ...;`, `import ...;`, `public class Main { public static int32 main() ... }`, `::` for static/enum scope resolution, `.` for instance access, no modifiers on `~ClassName()`, no bare top-level statements). Single-letter variables and type parameters (`x`, `y`, `i`, `n`, `T`) are **STRICTLY FORBIDDEN** outside documented counter-examples flagged `// Anti-Pattern`.
11. **Verification against Source of Truth:** Authors **MUST** verify every flag, opcode, struct field, diagnostic code, FFI signature, and script path directly against Rust/Solix/C/Python/YAML source files rather than copying legacy prose or writing generic filler.

---

## 3. Structural Specification & Schema

### 3.1 Repository Documentation Layout

```text
README.md                 # Concise project front door -> docs/README.md & docs/guide/01_installation.md
docs/
├── README.md             # Master Documentation Hub
├── guide/                # Streamlined showcase tutorials -> architecture/ & spec/
├── architecture/         # 6 Deep Domain Architecture Monographs (end-to-end prose & routing)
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
First paragraph: what this component is, where it sits in the system, and what problem it solves.

Second paragraph: how it works mechanically end-to-end, weaving natural inline links such as [Related Spec](...) to guide readers smoothly toward companion details when needed.

> [!NOTE]
> Contextual deep-dive pointer explaining *what* downstream contract is specified in [Sibling / Lower Spec](...) and *when* an implementer needs to inspect it.

Third paragraph (and additional sections below): why Solix enforces specific design constraints or invariants, edge cases, and interactions with upstream/downstream layers.

... (Full prose-driven Architecture-Specific sections per GL-0005) ...

## References

### Uses / Redirects To
- [Target Leaf Spec](...) — Full sentence explaining how this module delegates to or depends on the target specification.

### Used By / Referenced From
- [Parent Architecture / Folder](README.md) — Full sentence explaining this page's role within the parent subsystem.
````

### 3.3 Offline `solix wiki` Portal Inclusion

All user documentation under `docs/README.md`, `docs/guide/`, `docs/architecture/`, and `docs/spec/` is compiled into the offline HTML documentation portal by `scripts/docs/build_docs_site.py` and embedded into the toolchain binary for `solix wiki`. `docs/guidelines/` remains repository-internal engineering governance and **MUST** remain excluded from `solix wiki` bundles.

---

## 4. Authoring Workflow

1. Identify the single target Architecture (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) and locate the leaf path under `docs/spec/<arch>/` or overview under `docs/architecture/`.
2. Inspect the backing implementation thoroughly in `crates/`, `ffi/`, `libraries/solixlib/`, `.github/`, or `scripts/` so every algorithm, invariant, field, flag, and diagnostic reflects verified code.
3. Draft the page using Section 3.2 + the matching Architecture-Specific Ruleset ([GL-0005](authoring-specs.md)), ensuring multi-paragraph `how`/`why` prose explanations, gradual contextual redirects inside `## Summary` and body sections, and zero bulleted module-summary shortcuts.
4. Update both ends of every new relationship (`Uses / Redirects To` and `Used By / Referenced From`), including parent `README.md` navigation tables and prose context.
5. Run the pre-merge gate ([GL-0013](documentation-update-protocol.md)) cleanly before committing.

---

## 5. Verification & CI Gates

Automated scripts enforce compliance across all pull requests:
* `scripts/ci/verify_docs.py` — Validates CLI subcommands, visible `--long` flags, error codes, `solix_vm_*` exports, deprecated terms, standard headers, multi-paragraph summary depth, zero copied-summary stubs, bidirectional links, and relative link integrity.
* `scripts/ci/verify_doc_links.py` — Audits every Markdown link in `README.md` and `docs/`.
* `scripts/ci/doc_sync_check.py` — Enforces code-to-doc synchronization and `GL-0011` identifier hygiene.
* `scripts/docs/build_docs_site.py` — Builds offline HTML output from `docs/guide/`, `docs/architecture/`, and `docs/spec/`.

---

## 6. Anti-Patterns & Counter-Examples

1. **Micro-Stub Summary + Reference Dump:** Writing two sentences in `## Summary`, repeating one of them as a bullet under `## Contract`, and listing five unmotivated links under `## References` forces readers to bounce between pages without understanding mechanics. **Fix:** Write multi-paragraph narrative prose detailing how and why the subsystem operates, introducing each related document gradually in context as part of the explanation.
2. **Bundled `&` Specification:** Combining `Package Store & Cache` in one file forces readers searching for cache invalidation to sift through disk layout contracts and violates single-subject modularity. **Fix:** Split into `store/package_store.md` and `store/package_cache.md` linked from `store/README.md`.
3. **Bullet-List Module Explanation:** Replacing architectural prose with a three-bullet list ("Compiler Pipeline: parses AST, binds types, emits bytecode") omits pass ordering, invariants, and data contracts. **Fix:** Reserve tables/lists for `README.md` navigation catalogs and explain module behavior in cohesive full paragraphs.
4. **Historical Comparison Prose:** Writing *"Previously `manifest.toml` was used before YAML migration..."* adds cognitive noise and causes users to copy legacy configuration names. **Fix:** Document only `manifest.yaml` as the current format.

---

## 7. Compliance & Exceptions

Deviations from the Common Documentation Standard require explicit maintainer sign-off recorded in the pull request description alongside justification why a temporary structural exception does not break CI parity gates ([GL-0013](documentation-update-protocol.md)).
