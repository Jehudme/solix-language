# Solix Documentation Hub

| Field | Value |
| :--- | :--- |
| **Tier** | Documentation Hub |
| **Architecture** | All (`language`, `compilation`, `runtime`, `toolchain`, `solixlib`, `cicd`) |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/`](../crates/), [`ffi/`](../ffi/), [`libraries/solixlib/`](../libraries/solixlib/), [`scripts/`](../scripts/) |
| **Last Verified** | `2026-12-03` |

## Summary
Central navigation portal organizing Solix learning tutorials (`guide/`), top-level system architectures (`architecture/`), single-subject specifications (`spec/`), and contributor engineering standards (`guidelines/`).

> [!TIP]
> New to Solix? Follow the step-by-step tutorials in [User Guides](guide/README.md), starting with [Installation](guide/01_installation.md), and use the [Architectures Hub](architecture/README.md) whenever you need exact specifications or internal mechanics.

---

## Documentation Structure

```text
docs/
├── README.md             # Master Documentation Hub
├── guide/                # Concise hands-on tutorials & language showcases
├── architecture/         # 6 Domain Architectures (high-level design & subsystem routing)
├── spec/                 # Single-subject specifications grouped by architecture
└── guidelines/           # Engineering, naming, testing & zero-drift doc governance
```

| Section | Purpose | Entrypoint |
| :--- | :--- | :--- |
| **User Guides** | Hands-on installation, everyday CLI usage, and concise feature showcases | [docs/guide/](guide/README.md) |
| **Architectures** | System-level conceptual boundaries and cross-subsystem navigation | [docs/architecture/](architecture/README.md) |
| **Specifications** | Single-subject normative contracts for grammar, compiler, VM, CLI, stdlib & CI/CD | [docs/spec/](spec/README.md) |
| **Guidelines** | Commit, branching, Rust safety (`GL-0011`), release & documentation standards | [docs/guidelines/](guidelines/README.md) |

---

## References

### Uses / Redirects To
- [User Guides Index](guide/README.md) — Step-by-step onboarding and language showcase tutorials.
- [Architectures Index](architecture/README.md) — Conceptual entrypoints for all six Solix domain architectures.
- [Specifications Index](spec/README.md) — Complete normative specification directory tree.
- [Engineering Guidelines Suite](guidelines/README.md) — Contributor governance and pre-merge audit rules.

### Used By / Referenced From
- [Repository Root README](../README.md) — Primary repository landing documentation.
