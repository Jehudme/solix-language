# Reusable Package Release Workflow (`reusable-package-release.yml`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`.github/workflows/reusable-package-release.yml`](../../../../.github/workflows/reusable-package-release.yml) |
| **Last Verified** | `2026-12-27` |

## Summary

`reusable-package-release.yml` is a shared `workflow_call` GitHub Actions workflow invoked by external Solix package repositories (such as `solix-standart` and `solix-test`, and scaffolded by `solix new --ci`). It downloads an architecture-matched Solix toolchain release, installs optional native build dependencies, optionally executes tests, builds the `.slxp` package, and attaches the versioned archive to a GitHub Release.

## Inputs

| Input | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `profile` | `string` | `release` | Build profile passed to `solix build`. |
| `solix_version` | `string` | `latest` | Solix toolchain release tag (`latest` or explicit tag like `v3.13.2`). |
| `target_version` | `string` | `""` | Overrides the asset version suffix (defaults to tag without leading `v`). |
| `apt_packages` | `string` | `""` | Optional space-separated `apt` packages installed before building. |
| `platform` | `string` | `""` | Optional `--platform` override passed to `solix build` (e.g. `host`). |
| `run_tests` | `boolean` | `false` | Runs `solix test` before building the release package. |
| `extra_build_args` | `string` | `""` | Optional extra CLI arguments appended to `solix build`. |

## Execution Steps

1. Checks out the calling package repository (`persist-credentials: false`).
2. Detects runner architecture (`x86_64` / `aarch64`) and downloads the matching `solix-*-unknown-linux-gnu.tar.(xz|gz)` binary from `Jehudme/solix-language` releases.
3. Installs any requested `apt_packages` and `cross` if unavailable.
4. Optionally runs `solix test`, builds the `.slxp` package via `solix build`, stages `<pkg>-<version>-<profile>.slxp`, and publishes/uploads it via `gh release create` / `gh release upload`.

---

## References

### Uses / Redirects To
- [Continuous Integration Workflow](ci.md) — Sibling workflow validating the toolchain itself.
- [Production Release Workflow](production_release.md) — Publishes the toolchain tarballs consumed by this workflow.

### Used By / Referenced From
- [Workflows Index](README.md) — Indexes all repository workflows including `reusable-package-release.yml`.
- [CICD Architecture](../../../architecture/cicd.md) — Overview of the 6-workflow topology.
