# Backward Compatibility & Versioning Policy (`v4.0.0+`)

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture Specification |
| **Architecture** | `common` / `compilation` / `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/binary.rs`](../../crates/solix-common/src/bytecode/binary.rs), [`crates/solix-common/src/project.rs`](../../crates/solix-common/src/project.rs), [`crates/solix-compilation/src/phases/dependency.rs`](../../crates/solix-compilation/src/phases/dependency.rs), [`crates/solix-runtime/src/context.rs`](../../crates/solix-runtime/src/context.rs) |
| **Last Verified** | `2026-12-23` |

## Summary

Starting with **Solix `v4.0.0`**, the toolchain permanently guarantees **backward compatibility** for all `4.x` artifacts while enforcing strict **forward rejection** whenever an older toolchain encounters a `.slxb` binary, `.slxp` package, `manifest.yaml`, or C ABI consumer built for a newer version.

## Compatibility & Forward-Rejection Rules

| Surface | Version Identifier | Backward Acceptance | Forward Rejection |
| :--- | :--- | :--- | :--- |
| **`.slxb` Container** | `version_major.version_minor` (`1.5`) | Accepts `1.0`, `1.1`, `1.2`, `1.3`, `1.4`, and `1.5` containers (`1.0`/`1.1` default `compiler_version` to `(0, 0, 0)`; `< 1.3` default `attr_flags` to `0` and omit Section 8; `< 1.4` default `AttributeRecord::type_args` to `[]`; `< 1.5` contain no `AttributeTargetKind::Block` entries). | Rejects `version_major != 1` or `version_minor > 5` with `EmissionError::UnsupportedVersion` (`E0306`). |
| **Compiler Provenance** | `compiler_version` `(major, minor, patch)` in `.slxb` `1.2+` | Compiler and VM execute and link dependencies from any `compiler_version <= current`. | Compiler (`dependency.rs`) emits `E0289`; Runtime (`RuntimeContext::new`, `RuntimeOptions::with_binary_bytes`) emits `RuntimeError::BinaryLoadError` (`E0335` message). |
| **Project Manifest** | `manifest_version` (default `1`, `SUPPORTED_MANIFEST_VERSION = 1`) | Accepts omitted `manifest_version` or `manifest_version == 1` (`manifest.yaml`, `manifest.yml`, legacy `manifest.toml`). | Rejects `manifest_version == 0` or `manifest_version > 1` with `ManifestError::UnsupportedManifestVersion` (`E0406`). |
| **Native & Embed C ABI** | `SOLIX_FFI_ABI_VERSION` (`1`), `SOLIX_EMBED_ABI_VERSION` (`1`) | Frozen layout verified by `abi_parity_tests.rs` and `compat_tests.rs`. | Rejects mismatched `abi_version` or undersized `struct_size` at context initialization. |

## Verification Gates

1. **Golden `.slxb` & Negative Suite (`crates/solix-tests/tests/compat_tests.rs`):** Exercises committed `v1.0`, `v1.1`, and `v1.2` `.slxb` fixtures under both interpreter (`JitMode::Off`) and JIT (`JitMode::Eager`), plus negative assertions for future `bytecode_version`, `compiler_version`, `manifest_version`, and frozen C ABI versions.
2. **Attribute Container Round-Trip (`crates/solix-tests/tests/attribute_tests.rs`):** Verifies `.slxb` `v1.5` `attr_flags`, Section 8 `type_args` and `AttributeTargetKind::Block` (`start_pc..end_pc`) serialization, `from_bytes_manifest_only` skipping, and runtime `Reflect` queries.
2. **Multi-Version `solixlib:test` CI Gate (`.github/workflows/ci.yml` `solixlib-compat`):** Downloads published `solix-*-test.slxp` releases from `Jehudme/solix-standart` and executes them on the PR's newly built VM under both `--jit off` and `--jit tiered`.

---

## References

### Uses / Redirects To
- [`.slxb` Format Specification](compilation/outputs/slxb_format.md) — Defines the `1.2` header `compiler_version` layout (`E0306`, `E0335`).
- [Binary Container Loader](runtime/loader/binary_loader.md) — Enforces runtime container and compiler compatibility checks.
- [Manifest Validation Errors](compilation/project_config/manifest_errors.md) — Documents `manifest_version` rejection (`E0406`).

### Used By / Referenced From
- [CI Verification Index](cicd/verification/README.md) — Documents `compat_tests.rs` and the `solixlib-compat` CI gate.
