# CICD Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/`](../../../.github/), [`scripts/`](../../../scripts/) |
| **Last Verified** | `2026-12-14` |

## Summary

The CICD specification tree defines the normative contracts governing continuous integration, supply-chain security, automated dependency maintenance, performance benchmarking, and release engineering across the Solix repository. Rather than treating automation scripts and GitHub Actions YAML files as opaque operational glue, this domain specifies every trigger condition, permission boundary, artifact handoff, and verification gate so contributors and maintainers can trace how source changes are validated on `dev` and promoted to `master`.

At the top layer, the [Workflows Group](workflows/README.md) orchestrates runner topologies, concurrency policies, 40-character commit SHA pinning, and protected secret usage across four repository workflows and the shared composite setup action. Those workflows delegate substantive validation, measurement, and artifact assembly to modular Python and Rust tooling documented in the [Verification Group](verification/README.md), the [Benchmarks Group](benchmarks/README.md), and the [Publishing Group](publishing/README.md).

> [!NOTE]
> For the end-to-end architectural narrative explaining how branch protection, `zizmor` supply-chain hardening, strict status check policies, and release promotion fit together, read the [CICD Architecture](../../architecture/cicd.md) monograph alongside [PR & Release Governance (`GL-0014`)](../../guidelines/pr-and-release-governance.md).

Across every category below, each specification adheres to the single-subject, prose-first, and zero-drift invariants established in [Common Documentation Standard (`GL-0010`)](../../guidelines/authoring-docs.md) and the CICD ruleset in [Architecture & Specification Schemas (`GL-0005`)](../../guidelines/authoring-specs.md).

## CICD Domains

The repository divides CICD specifications into four functional groups mirroring the separation between GitHub Actions orchestration and the underlying Python/Rust execution scripts under `scripts/`.

| Group | Scope | Link |
| :--- | :--- | :--- |
| **Workflows** | `ci.yml`, `dev-release.yml`, `release.yml`, `dependabot-auto-merge.yml`, and `.github/actions/solix-setup` | [workflows/README.md](workflows/README.md) |
| **Verification** | Path gating, sensitive-path risk audit, doc/link/sync verifiers, `cargo-llvm-cov` gate, FFI/stdlib/CLI test runners, and Dependabot configuration | [verification/README.md](verification/README.md) |
| **Benchmarks** | Cross-language and same-host A/B benchmark harness, workload definitions, and Markdown comparison reporters | [benchmarks/README.md](benchmarks/README.md) |
| **Publishing** | Bundle merging, SemVer bumping, release train orchestration, release notes, HTML docs portal, and GitHub Wiki sync | [publishing/README.md](publishing/README.md) |
| **Backward Compatibility** | Backward acceptance & forward-rejection policy for `.slxb`, `.slxp`, `manifest.yaml`, and C ABI | [backward_compatibility.md](backward_compatibility.md) |

---

## References

### Uses / Redirects To
- [Workflows Index](workflows/README.md) — Indexes all GitHub Actions workflows, trigger contracts, permission models, and the shared composite setup action.
- [Verification Index](verification/README.md) — Indexes all CI verification gates, risk auditors, and Python end-to-end test runners invoked by workflows.
- [Benchmarks Index](benchmarks/README.md) — Indexes the performance benchmark harness, workload suite, and PR/release comparison reporters.
- [Publishing Index](publishing/README.md) — Indexes build, packaging, release train, documentation portal, and wiki synchronization scripts.
- [Engineering Guidelines](../../guidelines/README.md) — Governs contributor rules (`GL-0001`–`GL-0014`), including CI security and release promotion policies.

### Used By / Referenced From
- [CICD Architecture](../../architecture/cicd.md) — Delegates concrete workflow, verification, benchmark, and publishing contracts to this specification tree.
- [Specifications Hub](../README.md) — Routes readers from the top-level specification catalog into the CICD domain.
- [Workflows Index](workflows/README.md) — Child specification group covering `.github/workflows/` and `.github/actions/`.
- [Verification Index](verification/README.md) — Child specification group covering `scripts/ci/` and `scripts/tests/`.
- [Benchmarks Index](benchmarks/README.md) — Child specification group covering `scripts/bench/`.
- [Publishing Index](publishing/README.md) — Child specification group covering `scripts/release/` and `scripts/docs/`.
