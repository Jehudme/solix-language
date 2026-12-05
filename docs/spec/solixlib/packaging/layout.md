# Solixlib Package & Root Manifest Layout

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/manifest.yaml`](../../../../libraries/solixlib/manifest.yaml), [`libraries/solixlib/src/lib.slx`](../../../../libraries/solixlib/src/lib.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The Solix standard library is structured as a standard declarative Solix package rooted at `libraries/solixlib/`. Its package identity, versioning, build profiles, source roots, and native companion bindings are declared in [`libraries/solixlib/manifest.yaml`](../../../../libraries/solixlib/manifest.yaml), while its root namespace entrypoint lives in [`libraries/solixlib/src/lib.slx`](../../../../libraries/solixlib/src/lib.slx). By participating directly in the same manifest resolution and archive pipeline as user packages, `solixlib` guarantees that its compiled artifacts obey identical ABI, checksum, and dependency-resolution contracts.

Compiling `solixlib` under its `release` or `debug` profile binds the build to `kind: library`. As enforced by `ResolvedProfile::apply_target_kind_defaults` in the compiler configuration layer, library targets automatically lock `embed_ast` to `true` and `strip_dead_code` to `false`. Preserving unreferenced declarations ensures that every public generic class, interface, and exception subclass remains intact inside `binaries.slxb` even though a library has no `Main::main` entrypoint, while embedding the serialized `SLXAST01` block allows downstream applications to type-check and specialize generics from prebuilt archives alone.

When packaged for distribution, the build pipeline emits byte-identical `solix.slxp` and `solix.slxarc` ZIP containers. Each container bundles `binaries.slxb`, a normalized `manifest.yaml` carrying `dynamic_libraries: [solixlib_native]`, `supported_platforms`, and SHA-256 `native_library_checksums`, and multi-target native shared libraries staged under `bin/<triple>/`.

> [!IMPORTANT]
> Unlike `release` and `debug`, the `test` profile in `libraries/solixlib/manifest.yaml` intentionally omits `kind: library` and declares `entrypoint: TestRunner::test` over both `src` and `tests` so the standard library test suite compiles and executes as a runnable binary. For full `kind: library` compiler defaults, see [Target Kinds](../../compilation/project_config/target_kinds.md).

## Root Package Identity and Source Tree

The `configuration` block of [`libraries/solixlib/manifest.yaml`](../../../../libraries/solixlib/manifest.yaml) sets `name: solix`, `version: "2.3.0"`, `description: Solix Standard Library`, `license: Apache-2.0`, and an empty `authors: []` list. At the root of the `src/` directory, [`libraries/solixlib/src/lib.slx`](../../../../libraries/solixlib/src/lib.slx) declares `package solix;` and exports a single public class `Solix` containing one static method returning `1` as the library API generation marker:

```solix
package solix;

public class Solix {
    public static int32 version();
}
```

Beneath `libraries/solixlib/src/`, source files are partitioned into ten subdirectories corresponding to the ten standard-library namespaces: `core/`, `collections/`, `io/`, `json/`, `compress/`, `crypto/`, `math/`, `net/`, `system/`, and `time/`. Every `.slx` file within those subdirectories declares its matching `package solix.<namespace>;` header and is compiled together into the single `binaries.slxb` module image when `sources: [src]` is resolved.

## Manifest Profiles and Target-Kind Defaults

The `profiles` section defines three build configurations tailored to distribution, local debugging, and test verification:

```yaml
configuration:
  name: solix
  version: "2.3.0"
  description: Solix Standard Library
  license: Apache-2.0
  authors: []

profiles:
  release:
    kind: library
    optimization_level: 3
    inline_threshold: 16
    debug_symbols: false
    static: true
    sources:
      - src
    platforms:
      - all
    natives:
      solixlib_native:
        profile: release
        docker: true

  debug:
    kind: library
    optimization_level: 0
    inline_threshold: 8
    debug_symbols: true
    static: false
    sources:
      - src
    platforms:
      - host
    natives:
      solixlib_native:
        profile: debug

  test:
    entrypoint: TestRunner::test
    optimization_level: 0
    inline_threshold: 8
    debug_symbols: true
    static: false
    sources:
      - src
      - tests
    platforms:
      - host
    natives:
      solixlib_native:
        profile: debug
```

In the `release` profile, `optimization_level: 3` pairs with `inline_threshold: 16`, `debug_symbols: false`, and `static: true`, targeting `platforms: [all]` and enabling `docker: true` on `natives.solixlib_native` so CI builds cross-compile shared libraries for all supported host triples. In contrast, the `debug` profile sets `optimization_level: 0` with an explicit `inline_threshold: 8` override, `debug_symbols: true`, `static: false`, and `platforms: [host]`, preserving source-level stack frames while compiling `solixlib_native` in its `debug` Cargo profile. Because both `release` and `debug` declare `natives.solixlib_native`, `ProjectManifest::resolve_profile` automatically appends `solixlib_native` to the resolved `dynamic_libraries` list.

## Staged Archive Layout and Native Triples

When `solix build` packages a library profile, it stages a normalized `manifest.yaml`, the compiled `binaries.slxb` bytecode and `SLXAST01` metadata image, and all compiled native libraries under `bin/<triple>/` before writing synchronized `solix.slxp` and `solix.slxarc` archives. Universal `release` builds include native binaries for five target triples—`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-gnu`, `x86_64-apple-darwin`, and `aarch64-apple-darwin`—and record SHA-256 digests for every staged shared library in `native_library_checksums` so the runtime loader can verify integrity prior to `dlopen`/`LoadLibrary`.

## Usage Example

Downstream applications import `solix.Solix` directly from the packaged `solix` dependency to query the library API generation alongside standard I/O utilities:

```solix
package packaging_check;

import solix.Solix;
import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 api_generation = Solix::version();
        Console::println("Solixlib API generation: " + api_generation);
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Packaging Index](README.md) — Parent category overview uniting manifest layout, native companion packaging, and bootstrap.
- [Native Companion Library (`__native_solixlib`)](native_companion.md) — Specifies the `solixlib_native` Rust crate referenced by `natives.solixlib_native`.
- [Toolchain Store Auto-Bootstrap](bootstrap.md) — Explains how the compiled `solix-release@2.3.0/solix.slxarc` archive is materialized into `~/.solix/packages/`.
- [Target Kinds](../../compilation/project_config/target_kinds.md) — Normative specification of `kind: library` defaults (`embed_ast: true`, `strip_dead_code: false`).
- [Optimization Presets](../../compilation/project_config/optimization_presets.md) — Normative mapping from `optimization_level` (`0`–`3`) to `inline_threshold` and compiler flags.
- [SLXAST Metadata](../../compilation/outputs/slxast_metadata.md) — Binary format of the `SLXAST01` metadata block embedded inside `binaries.slxb`.

### Used By / Referenced From
- [Packaging Index](README.md) — Indexes this leaf specification as the root manifest and archive layout contract.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Delegates declarative `manifest.yaml` and `TargetKind::Library` packaging details here.
- [Library Builder CI](../../cicd/publishing/library_builder.md) — References these profile and multi-target staging rules when building universal `solix` archives.
