# Solix Engineering Guidelines Suite

## Document Metadata
* **Guideline ID:** GL-0000
* **Scope:** Universal Architectural, Documentation & Engineering Governance
* **Status:** Final Implementation Standard
* **Audience:** All Solix Engineering Contributors, Reviewers & Autonomous Agents
* **Normative Conformance:** RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, `RECOMMENDED`, `MAY`, `OPTIONAL`)

---

## 1. Overview & Master Index

The Solix engineering guidelines suite defines the architectural, stylistic, safety, testing, release, and documentation invariants governing the Solix workspace (`crates/`, `ffi/`, `libraries/`, `editors/vscode/`, `scripts/`, `.github/`) and documentation tree (`docs/`).

All contributors **MUST** comply with these standards before submitting commits or merging pull requests into `dev`.

---

## 2. Guideline Register

| Guideline ID | Title & Specification | Primary Scope | Status |
| :--- | :--- | :--- | :--- |
| **GL-0001** | [Conventional Commits & Release Specification](authoring-commits.md) | Commit Grammar & SemVer | `FINAL` |
| **GL-0002** | [Trunk-Based & Milestone Branching Topology Specification](branching-conventions.md) | Git Topology & Branching | `FINAL` |
| **GL-0004** | [Meta-Guideline: Authoring Engineering Guidelines](authoring-guidelines.md) | Guideline Schema Standard | `FINAL` |
| **GL-0005** | [Architecture & Specification Schemas & Per-Architecture Rulesets](authoring-specs.md) | Common + 6-Architecture Spec Contracts | `FINAL` |
| **GL-0008** | [Milestone Planning & Delivery Specification](authoring-milestones.md) | Milestones & Definition of Done | `FINAL` |
| **GL-0009** | [Test Engineering & Verification Matrices Specification](authoring-test.md) | Test Placement & Verification | `FINAL` |
| **GL-0010** | [Common Documentation Standard & Zero-Drift Invariants](authoring-docs.md) | Single-Subject, Current-State, Headers, Links | `FINAL` |
| **GL-0011** | [Rust Language & Security Conventions Specification](language-conventions.md) | Zero Single-Letter Names, Safety, Errors | `FINAL` |
| **GL-0012** | [Tutorial Guide Architecture & Unified Spec Taxonomy](authoring-features-and-wiki.md) | `docs/guide/` vs `docs/architecture/` + `docs/spec/` | `FINAL` |
| **GL-0013** | [Mandatory Pre-Merge Documentation Audit Protocol](documentation-update-protocol.md) | Trigger Matrix & Pre-Merge Gate | `FINAL` |
| **GL-0014** | [CI, Sensitive-Path Governance & On-Demand Release Protocol](pr-and-release-governance.md) | CI Gates, Security, Dev/Prod Releases | `FINAL` |

---

## 3. Core Pillars

1. **Unified Knowledge Hierarchy (`architecture/` -> `spec/` + `guide/`):** Six domain architectures (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) serve as architectural entrypoints that route into single-subject specifications under `docs/spec/<arch>/`, while `docs/guide/` delivers concise, showcase-based tutorials linking to those specifications.
2. **Strict Single-Subject & Bidirectional Link Integrity:** Every document covers exactly one subject, describes only the current verified codebase state, and links downstream (`Uses / Redirects To`) and upstream (`Used By / Referenced From`) without broken references.
3. **Military-Grade Safety & Naming (`GL-0011`):** `#![forbid(unsafe_code)]` by default, zero panics or `.unwrap()` in non-test code, and zero single-letter variable names or generics across both Rust code and documentation snippets.
4. **Zero-Drift Pre-Merge Verification (`GL-0013`):** Automated CI checks validate CLI parity, error-code parity, FFI symbol parity, header/reference integrity, `GL-0011` compliance, and `solix wiki` offline HTML generation on every pull request.
