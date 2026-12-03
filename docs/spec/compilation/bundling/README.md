# Project Bundling & Packaging Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies end-to-end project building, `.slxp` ZIP containers, `res://` asset staging, Cargo/CMake native companion bridges, and Docker cross-compilation.

## Bundling Specifications

| Component | Focus |
| :--- | :--- |
| [Project Builder](project_builder.md) | Phases 0–6 orchestration & `build/.cache/` isolation |
| [SLXP Container](slxp_container.md) | ZIP layout: `binaries.slxb`, `bin/<triple>/`, `resources/` & slim `manifest.yaml` |
| [Resource Staging](resource_staging.md) | Zip-Slip checks & `res://` resolution |
| [Native Builders](native_builders.md) | Cargo & CMake auto-detection & checksums |
| [Cross Compilation](cross_compilation.md) | Platform expansion & Docker images |

---

## References

### Uses / Redirects To
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Executes isolated profile builds across Phases 0–6: pre-flight environment/Docker checks, 
- [`.slxp` Package Container Format](slxp_container.md) — Standard ZIP archive bundling root `binaries.slxb`, pruned active-profile `manifest.yaml`,
- [Packaged Resources & `res://` URI Model](resource_staging.md) — Copies project `resources/` into `.slxp`, enforcing Zip-Slip traversal protection and serv
- [Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection](native_builders.md) — Detects `Cargo.toml` or `CMakeLists.txt` native subprojects under `natives/`, enforces `__
- [Cross-Compilation & Container Matrix](cross_compilation.md) — Expands `--platform` specifiers (`linux`, `macos`, `windows`, `all`, `host`, explicit targ

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Toolchain Build Command](../../toolchain/commands/build.md) — CLI wrapper.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Cargo native plugin walkthrough.
- [Native C Guide](../../../guide/12_native_c.md) — CMake native plugin walkthrough.
