# Solix Complete Bug-Fix Plan

Date: `2026-12-27`
Branch: `feat/phase6-docs-wiki-examples` (PR #569)
Source Audit: `codebase_bug_audit.md` (18 Fixed · 7 Partial · 35 Open + 1 regression in `escape_analysis.rs` + 4 minor review notes)

## Principles
- **Zero / minimal performance impact:** Hot VM, ARC, JIT, optimizer, and caching paths must not gain allocations, extra locks, or redundant passes. Use checked arithmetic, atomic stores only where needed, `.get()` slicing (same bounds check, no panic), and preserve warm-cache fast paths where contracts require them.
- **Per-group workflow:** Implement -> write/update targeted tests -> verify `cargo fmt` / `clippy` / relevant tests -> update docs per `GL-0013` / `GL-0010` / `GL-0011` -> Conventional Commit (`GL-0001`).

---

## Group 1 — Runtime Memory Safety, Traps, FFI & Context (`solix-runtime`)
1. `memory/heap.rs:1132-1143`: Make `VirtualHeap::write_header` update the `tag_and_ref` `AtomicU32` word atomically (`Ordering::Release`) so it cannot race with `atomic_inc_ref` / `atomic_dec_ref` / `read_header_atomic`.
2. `memory/heap.rs:1244-1253`: Audit `VirtualHeap::read_bytes` callers and avoid aliasing `&[u8]` over mutable `SharedHeapBuffer` under concurrent writes (use raw pointer copy / `read_bytes_into` helper where mutability matters, keeping zero-copy only for single-owner or immutable reads if safe, or returning `Vec<u8>` via raw copy where appropriate).
3. `memory/heap.rs:1152, 1167`: Switch `read_static_u64` / `write_static_u64` bounds checks to `checked_add(8)`.
4. `memory/heap.rs:701-708`: Remove redundant bulk `fill_at(slab_start, slab_size, 0)` on carved free-list TLAB slabs since `tlab_is_fresh = false` already zeroes each allocated payload on demand (faster + keeps `freed_bits` guarded until exact allocation).
5. `memory/heap.rs:1286-1305`: Handle other threads' active TLABs cleanly in `count_blocks_by_tag` (e.g., accept optional skipped ranges or skip zeroed unallocated blocks / track active TLABs via VM helper without overhead on `allocate`).
6. `vm/fast.rs:5852, 5877, 5905`: Route `shl_slow`, `shr_slow`, and non-`I32` negative-shift `Lshr` through `trap_try!` / `trap_err!` with `VmTrap::from_error`.
7. `native/builtins.rs:39, 58-65`: Make `unboxed_str_concat` reliably propagate errors (register/handle `pending_native_error` in the unboxed call bridge or uniform C-ABI path without slowing the normal path).
8. `context.rs:716-720, 774-778, 801-807`: Inspect and fix bogus `/0` registration for 1-arg free functions without `(params)` signature (preserving constructors and methods that legitimately require it).
9. `native/ffi.rs:1522, 1538-1556`: Fix stale doc comment on `solix_vm_alloc_byte_array`; inspect `elem_size = 8` vs `1` compatibility across bytecode/FFI and update if safe.
10. `native/ffi.rs:1975-2046`: Check legacy `solix_vm_read_field_u64` / `write_field_u64` contract and tests (keep ABI compatibility or fix cleanly if safe).

**Tests & Docs:** Run `cargo test -p solix-runtime` + `ffi/c` CTest if FFI changed; update `docs/spec/runtime/ffi/c_sdk.md` / `docs/spec/runtime/memory/` as needed.

---

## Group 2 — Compilation Regression, Constants, Attributes & Optimizer (`solix-compilation`)
1. `phases/optimizer/escape_analysis.rs:157-165, 433-437`: Revert Format Call `AllocTuple` handling (it is Format A; elements are stored via `SetArray`, already tracked) and update `docs/spec/compilation/pipeline/optimizer/escape_analysis.md`.
2. `phases/binder/passes/pass3_type_checking.rs:30-33`: Fix `evaluate_integer_constant` so `LiteralValue::UInt` values `> i64::MAX` do not wrap negative (use `i128` for constant comparison/folding).
3. `phases/binder/passes/pass3_type_checking.rs:4714-4733`: Fix `DuplicateSwitchCaseConstant.case_value` leaking `"__int:1"`, and evaluate non-integer constants (strings, bools, chars, floats, const idents, enum variants) for duplicate checks.
4. `phases/binder/passes/pass3_type_checking.rs:101-147`: Tighten `is_constant_expression` so `Identifier` / `MemberAccess` must refer to a `const` symbol or enum variant rather than mutable locals/fields.
5. `phases/binder/attributes.rs:614` (and `solix-common` `AttributeValue` if needed): Support `uint64 > i64::MAX` in `eval_const_expr` without silently failing with `E0346`.
6. `phases/binder/attributes.rs:2565-2567`: Resolve and validate attributes on nested `Class`, `Interface`, and `Enum` declarations inside classes.
7. `phases/binder/binder.rs:658-660`: Tighten `MultipleMainMethodsFound` suppression so `@EntryPoint` only suppresses conflicts when valid/applicable.
8. `phases/binder/attr_diagnostics.rs`: Resolve `@Deprecated` / `@Experimental` / `@MustUse` using `resolved_symbols` (FQN) instead of unqualified short names/raw `span_text`; complete traversal for `Declaration::Field`, `ClassMember::Destructor`, `ClassMember::Operator`, nested `ClassMember::Class`, and expressions `Ternary`, `ArrayAccess`, `ArrayCreation`, `TupleCreation`, `Lambda`, `Block`, `Instanceof`.
9. `phases/optimizer/ast_inliner.rs:1611, 1688`: Complete `collect_all_idents_in_statement` (`Switch`, `Try`/`Catch`/`Finally`, `Throw`, `Assert`, `Exit`) and `collect_all_idents_in_expr` (`Lambda`).
10. `phases/binder/monomorphizer.rs:622, 704, 790` & `phases/binder/passes/pass3_type_checking.rs`: Replace direct unchecked slices with `.get(start..end)`.

**Tests & Docs:** Run `cargo test -p solix-compilation`; add targeted regression tests; update `docs/spec/compilation/pipeline/optimizer/escape_analysis.md` and any affected `docs/spec/compilation/` docs.

---

## Group 3 — Common Bytecode, Cache, Project & Solver (`solix-common`)
1. `bytecode/binary.rs:344-346`: Keep public `to_bytes()` safe while ensuring `compute_sha256()` / `compute_fresh_sha256()` never silently mask serialization errors in debug/internal paths (and audit callers of `to_bytes()`).
2. `bytecode/binary.rs:357-362`: Keep `FLAG_HAS_ATTRIBUTES` consistent on `from_bytes(orig.try_to_bytes()?)` round-trip.
3. `cache.rs:204, 306-339` & `project.rs:2022-2069`: Avoid swallowing SHA-256 errors in `InMemoryPackageCache::put_cached_binary`; preserve warm-cache mtime/size fast path where tested by `test_manifest_only_decoding_and_cache_mtime_fast_path` (or tighten invalidation without regressing cache hits).
4. `solver.rs:176-198, 609-640`: Wire `PackageVersion::satisfies_constraint` into `ModuleSolver` (add `resolve_constraint` with default fallback or update implementations and callers).
5. `solver.rs:943-951, 1299-1314`: Fix unconditional `-debug`/`-release`/`-test` stripping and `installed_profile_rank` substring matching so package names ending in `-test` etc. resolve accurately.
6. `project.rs:1931-1944`: Avoid silently discarding corrupt manifest/binary errors in `SlxpPackage::inspect` (check callers & return/surface diagnostics cleanly).
7. `project.rs:1189-1198`: Reject `inherits` in `ProjectManifest::from_toml_str` with `ManifestError::DeprecatedInherits` matching YAML.
8. `project.rs:1543-1595`: Make `find_key_location` / `find_keyword_in_profile` skip YAML comments and block-scalar bodies.
9. `types.rs:510-570`: Normalize `.` vs `::` for `Class` and `Interface` in `is_assignable_to`.

**Tests & Docs:** Run `cargo test -p solix-common` + add unit tests for each fixed edge case.

---

## Group 4 — Toolchain, LSP & DAP (`solix-toolchain`, `solix-lsp`, `solix-dap`)
1. `solix-dap/src/server.rs:1409-1412`: Cap `Content-Length` allocation (64 MiB) before allocating buffer.
2. `solix-dap/src/server.rs:1429-1434` & `controller.rs`: Make `pause`/`disconnect`/`terminate` responsive while the VM runs (background stdin reader feeding a channel so `async_pause_requested` can be set without blocking).
3. `solix-dap/src/server.rs:1006-1028`: Fix `SetVariable` (`ObjectFields`) silent `_ => Ok(())` no-op and honor field declared width/type.
4. `solix-dap/src/server.rs:273, 360, 568, 1620, 1676-1680, 1843-1865, 1886`: Propagate `push_frame` error on launch; use `source_paths_match` in `SetBreakpoints` dedup; canonicalize paths in launch dedup; reject negative `frame_id` / `line`; verify & fix breakpoint snapping loop.
5. `solix-toolchain/src/commands/pkg.rs:897-1094`: Check and report `remove_dir_all` / `remove_file` errors in `execute_uninstall*` instead of ignoring them with `let _ = ...`.
6. `solix-toolchain/src/commands/run.rs:1199`: Expand glob patterns in `is_package_artifact_stale`.
7. `solix-toolchain/src/github.rs:113-116, 134-137`: Percent-decode `file://` URLs and strip leading `/` for Windows drive letters (`file:///C:/...`).
8. `solix-toolchain/src/registry.rs:276-298`: Clean up `temporary_path` if write, flush, or rename fails.
9. `solix-lsp/src/workspace.rs:596`, `solix-lsp/src/code_lens.rs:40`, `solix-toolchain/src/commands/doc.rs:636, 649`: Guard slices with `start <= end` and UTF-8 char-boundary checks (`.get(start..end)`).
10. `solix-lsp/src/rename.rs:80-87`: Expand rename collision check to same-package/cross-file and local scopes.

**Tests & Docs:** Run `cargo test -p solix-toolchain -p solix-lsp -p solix-dap` (with isolated `SOLIX_HOME` if needed), `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, doc checks (`verify_docs.py`, `verify_doc_links.py`, `doc_sync_check.py --base origin/dev`), and push PR #569.
