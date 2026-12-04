# Solixlib Packaging Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/manifest.yaml`](../../../../libraries/solixlib/manifest.yaml), [`libraries/solixlib/natives/solixlib_native/Cargo.toml`](../../../../libraries/solixlib/natives/solixlib_native/Cargo.toml), [`crates/solix-toolchain/src/assets.rs`](../../../../crates/solix-toolchain/src/assets.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solixlib packaging subsystem defines how the Solix standard library is declared as a buildable library package, compiled alongside its Rust native companion crate, and materialized offline into user workspaces. Rather than embedding standard-library classes as special-case compiler builtins, Solix builds `libraries/solixlib/` through the same declarative `manifest.yaml` and `.slxarc`/`.slxp` archive pipeline used by third-party packages, preserving full `SLXAST01` type metadata so downstream projects compile against prebuilt bytecode without redistributing `.slx` sources.

To bridge managed Solix bytecode with operating-system interfaces, codecs, and cryptography, the packaging layer pairs `solixlib` with a standalone Cargo workspace at [`libraries/solixlib/natives/solixlib_native/`](../../../../libraries/solixlib/natives/solixlib_native/). When the `solix` CLI toolchain initializes a local package registry, its embedded-asset bootstrapper unpacks the prebuilt `solix-release@2.3.0` archive into `~/.solix/packages/` automatically, ensuring zero-network first-run builds while allowing air-gapped or freestanding `--no-std` workflows to opt out cleanly.

> [!NOTE]
> Archive container mechanics, native builder invocation, and the toolchain-side store layout are governed by sibling specifications in [Bundling Index](../../compilation/bundling/README.md) and [Package Store Index](../../toolchain/store/README.md).

## Packaging Specifications

| Component | Focus | Specification |
| :--- | :--- | :--- |
| **Package & Manifest Layout** | `libraries/solixlib/manifest.yaml` profiles (`release`, `debug`, `test`), `kind: library` invariants, `src/lib.slx`, and staged `.slxp`/`.slxarc` contents. | [Solixlib Package & Root Manifest Layout](layout.md) |
| **Native Companion Crate** | Standalone `solixlib_native` Cargo `cdylib`/`rlib` crate, `Cross.toml` multi-target builds, `SolixCValue` ABI, and `solix_register_natives`. | [Native Companion Library (`__native_solixlib`)](native_companion.md) |
| **Toolchain Store Bootstrap** | Build-time archive embedding, target stripping, six-step package resolution, and `.bundled_bootstrapped_v<ver>` offline extraction. | [Toolchain Store Auto-Bootstrap](bootstrap.md) |

---

## References

### Uses / Redirects To
- [Solixlib Package & Root Manifest Layout](layout.md) — Specifies `manifest.yaml` profiles, `TargetKind::Library` overrides, `src/lib.slx`, and staged archive contents.
- [Native Companion Library (`__native_solixlib`)](native_companion.md) — Specifies the `solixlib_native` Rust crate, cross-compilation targets, `SolixCValue` / `SolixVmContext` ABI, and native registration.
- [Toolchain Store Auto-Bootstrap](bootstrap.md) — Specifies offline `solix.slxarc` embedding, resolution priority, and `~/.solix/packages/` materialization.
- [Target Kinds](../../compilation/project_config/target_kinds.md) — Defines `kind: library` compiler defaults (`embed_ast: true`, `strip_dead_code: false`).
- [Bundling Index](../../compilation/bundling/README.md) — Documents `.slxp` and `.slxarc` container assembly and resource staging.
- [FFI Index](../../runtime/ffi/README.md) — Documents runtime `SharedLibraryLoader` verification and C-ABI dispatch.
- [Bundled Bootstrap](../../toolchain/store/bundled_bootstrap.md) — Documents `crates/solix-toolchain/src/assets.rs` store extraction mechanics.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library index routing packaging and native-bridge readers here.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Architectural monograph delegating formal packaging contracts to this category.
- [Library Builder CI](../../cicd/publishing/library_builder.md) — CI workflow that compiles universal multi-platform `solix` archives from these packaging rules.
