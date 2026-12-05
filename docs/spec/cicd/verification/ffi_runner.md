# Native FFI End-to-End Test Runner (`run_ffi_suite.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/tests/run_ffi_suite.py`](../../../../scripts/tests/run_ffi_suite.py), [`scripts/tests/test_raylib_bindgen.py`](../../../../scripts/tests/test_raylib_bindgen.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The native FFI end-to-end test runner validates Solix's cross-language foreign function interface across C11 (`solix_ffi.h`), C++17, Rust (`solix-ffi`), dual-backend Solix packages, and freshly scaffolded polyglot projects on Linux, macOS, and Windows. Because native plugins cross the boundary between managed ARC VM execution and unmanaged C/C++/Rust ABIs, [`run_ffi_suite.py`](../../../../scripts/tests/run_ffi_suite.py) verifies both standalone host library builds (via CMake/CTest and `cargo test`) and full Solix plugin compilation and runtime execution.

Alongside the end-to-end runner, [`test_raylib_bindgen.py`](../../../../scripts/tests/test_raylib_bindgen.py) unit-tests `libraries/raylib/scripts/generate_bindings.py` to guarantee that automated FFI binding generators emit canonical PascalCase Solix declarations, valid `solix-ffi` Rust bridges using `solix_export!`, and hardened `extern "C-unwind"` marshalling without legacy helper regressions.

> [!NOTE]
> For the normative binary ABI, C SDK headers, and Rust `solix-ffi` macro contracts verified by this suite, see [ABI Contract](../../runtime/ffi/abi_contract.md), [C SDK Specification](../../runtime/ffi/c_sdk.md), and [Rust SDK Specification](../../runtime/ffi/rust_sdk.md).

By combining standalone CTest/Cargo verification with end-to-end multi-backend `solix build` and `solix run` checks inside an isolated temporary workspace, the FFI runner catches header drift, CMake configuration regressions, symbol registration mismatches, and cross-ABI marshalling bugs before merge.

## Binary Resolution and Standalone Execution Mode

Before running any stages, `resolve_solix_binary` determines the `solix` command from `--solix-binary`, `SOLIX_BIN`, `target/debug/solix` or `target/release/solix` (`.exe` on Windows), or falls back to `cargo run --bin solix --`. Every step executes through `run_step`, terminating immediately via `SystemExit` on non-zero status.

```bash
# Run full 5-stage FFI matrix (Linux with Docker plugin builds)
python3 scripts/tests/run_ffi_suite.py --solix-binary ./target/debug/solix

# Run host-only C/C++/Rust SDK & scaffold tests (macOS / Windows / no-Docker)
python3 scripts/tests/run_ffi_suite.py \
  --solix-binary ./target/debug/solix --standalone-only

# Run Raylib binding generator unit tests
python3 -m unittest scripts/tests/test_raylib_bindgen.py -v
```

| Flag / Exit Code | Default | Behavior |
| :--- | :--- | :--- |
| `--solix-binary <path>` | Auto-resolved | Explicit path to the `solix` CLI binary to invoke. |
| `--standalone-only` | `false` | Runs CTest, `cargo test`, and standalone native scaffold tests without Docker-backed plugin builds or `examples/ffi_dual_backend` execution. |
| Exit `0` / non-zero | — | Exits `0` when all enabled stages pass; exits immediately with the failing subprocess return code (`FAIL [<label>] exited with code <N>`). |

## Five-Stage Cross-Language FFI Pipeline

In Stage 1, `run_cmake_ctest` configures `ffi/c` in standalone mode (`-DBUILD_TESTING=ON -DSOLIX_NATIVE_BUILD=OFF`), builds the `Release` configuration in parallel, and runs `ctest --output-on-failure` to verify the C11 and C++17 SDK tests. In Stage 2, `cargo test` runs against `ffi/rust/Cargo.toml` to validate `solix-ffi` crate types and marshalling helpers.

Stage 3 executes standalone native unit tests inside `examples/ffi_dual_backend/natives/`, running `run_cmake_ctest` on `cmake_backend` and `cargo test` on `rust_backend`. Stage 4 (when `--standalone-only` is not set) builds and executes `examples/ffi_dual_backend` via `solix build ... --target host` and `solix run` across all three profiles: `cmake_backend`, `rust_backend`, and `release`.

Stage 5 invokes `verify_new_native_smoke` to scaffold a fresh `smoke_polyglot_app` project with `solix new --no-native` and attach three host native modules (`mod_c`, `mod_cpp`, `mod_rust`) via `solix new native`. It validates each generated module standalone with CTest or `cargo test`, then writes a `Main` class in `src/main.slx` that calls `ModCNative::add`, `ModCppNative::add`, and `ModRustNative::add` simultaneously, asserting that `solix build --release` and `solix run` exit with status `0` when the combined result equals `42`.

> [!WARNING]
> Failure in any of the five stages aborts the suite immediately with `FAIL [<label>] exited with code <returncode>`, preserving deterministic diagnostics for whichever language backend or profile regressed.

## Raylib Binding Generator Unit Tests

`TestRaylibBindgen` in [`scripts/tests/test_raylib_bindgen.py`](../../../../scripts/tests/test_raylib_bindgen.py) validates `generate_bindings.py` across five unit tests using synthetic API schemas. `test_solix_output_emits_root_pascal_case_without_wrapper_or_snake_case` asserts that constants, doc comments, and `public native` functions are emitted at package root in PascalCase without generating a `Raylib` wrapper class or `snake_case` duplicates.

`test_rust_bridge_uses_solix_ffi_and_canonical_exports` verifies that the generated Rust bridge imports `SolixCValue`, `SolixVmContext`, and `solix_export!` from `solix_ffi` and registers canonical `"raylib::<Symbol>"` and `"<Symbol>"` keys rather than hand-rolled FFI structs or `Raylib::` class prefixes. `test_rust_bridge_hardened_marshalling_large_struct_utf8_and_c_unwind` exercises structs with eight or more fields, unsigned integers, and `char[N]` buffers, asserting `pub unsafe extern "C-unwind"` signatures, null and arity guards, explicit `*_by_index` field accessors (`set_field_i32_by_index`, `write_field_u64_by_index`, `read_field_u64_by_index`), and UTF-8 lossy string conversion.

Finally, `test_solix_ergonomic_operators_helpers_and_raii_wrappers` checks operator overloads (`operator+`), vector/color/rectangle helpers, `ManagedTexture` with a `~ManagedTexture()` destructor, scoped drawing callbacks (`with_drawing`, `with_mode_3d`), and `alias Texture2D = Texture;` declarations, while `test_merge_api_schemas_deduplicates_shared_types_and_filters_rlgl_artifacts` confirms that merging `raylib`, `rlgl`, and `raymath` schemas deduplicates shared structs, strips preprocessor/static `rlgl` artifacts, and preserves valid `rlVertexBuffer` fields.

## References

### Uses / Redirects To
- [Verification Index](README.md) — Indexes all CI verification gates and test suites.
- [ABI Contract](../../runtime/ffi/abi_contract.md) — Defines the binary C-ABI and `C-unwind` expectations verified by `run_ffi_suite.py` and `test_raylib_bindgen.py`.
- [C SDK Specification](../../runtime/ffi/c_sdk.md) — Documents `solix_ffi.h` and the C/C++ CTest targets built in Stage 1.
- [Rust SDK Specification](../../runtime/ffi/rust_sdk.md) — Documents `solix-ffi`, `SolixCValue`, `SolixVmContext`, and `solix_export!` verified in Stage 2 and by `test_raylib_bindgen.py`.
- [CI Workflow](../workflows/ci.md) — Runs `run_ffi_suite.py` and `test_raylib_bindgen.py` across CI host platforms.

### Used By / Referenced From
- [Verification Index](README.md) — Lists this specification as the normative reference for `run_ffi_suite.py`.
- [CICD Architecture](../../../architecture/cicd.md) — Explains how cross-language FFI verification integrates into continuous integration.
