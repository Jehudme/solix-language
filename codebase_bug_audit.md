# Solix Full Codebase Bug & Edge-Case Audit

Date: `2026-12-27`
Scope: `solix-runtime`, `solix-compilation`, `solix-common`, `solix-toolchain`, `solix-lsp`, `solix-dap`
Total verified findings: **60** (47 new, 13 remaining/partial from `solix_crates_audit_report.md`)

---

## 1. `solix-runtime` (13 findings)

### Critical
1. **[New — Regression]** Reused TLAB slabs set `tlab_is_fresh = true` without calling `clear_freed_range`, so 2nd+ allocations skip clearing `freed_bits` and permanently leak reference cycles. (`crates/solix-runtime/src/memory/heap.rs:702-715`, `:623-628`, `crates/solix-runtime/src/vm/jit/compiler.rs:11562-11575`)
2. **[New]** Non-atomic `VirtualHeap::write_header` overwrites the full 8-byte `BlockHeader` (including the `AtomicU32` `tag_and_ref` word), racing with atomic refcount ops. (`crates/solix-runtime/src/memory/heap.rs:1174-1180`)

### High
3. **[Remaining — Partial]** Aliasing `&[u8]` slices over `SharedHeapBuffer` via `Deref` in the array branch of `solix_vm_read_bytes` and in `VirtualHeap::read_bytes`. (`crates/solix-runtime/src/native/ffi.rs:1257-1346`, `crates/solix-runtime/src/memory/heap.rs:1253`)
4. **[New]** `OpCode::ModI32Imm` and negative shifts (`Shl`/`Shr`/`Lshr`) bypass `trap_try!` in `run_fast_internal`, escaping `try`/`catch`. (`crates/solix-runtime/src/vm/fast.rs:7549`, `:5837-5883`)
5. **[Remaining]** 1-arg free functions without a `(params)` signature are registered under `"{clean_symbol}/0"`. (`crates/solix-runtime/src/context.rs:716-720`, `:774`, `:801`)
6. **[Remaining — Partial]** `count_blocks_by_tag` only skips the calling thread's own TLAB, not other worker threads' active TLABs. (`crates/solix-runtime/src/memory/heap.rs:1277-1326`)

### Medium / Low
7. **[New]** Unchecked bounds-check addition (`pos + len > len`, `byte_offset + 8 > length`) can wrap on overflow. (`crates/solix-runtime/src/memory/heap.rs:1249-1258`, `crates/solix-runtime/src/memory/shared_buffer.rs:394`)
8. **[New]** `SetArray` tuple path clears source register before fallible `execute_set_tuple`, leaking the moved `Value::Ref` on error. (`crates/solix-runtime/src/vm/fast.rs:7251-7262`)
9. **[Remaining — Partial]** Non-ASCII/empty `solix_vm_alloc_chars` and all `solix_vm_alloc_array` calls still tag primitive arrays as `BlockTag::ArrayRef`; `solix_vm_alloc_byte_array` uses `elem_size = 8` for `int8[]`. (`crates/solix-runtime/src/native/ffi.rs:1463-1589`)
10. **[Remaining]** Legacy `solix_vm_read_field_u64` / `write_field_u64` index-vs-offset collision on classes with > 8 fields. (`crates/solix-runtime/src/native/ffi.rs:1975`, `:2022`)
11. **[New]** `apply_os_thread_name` mangles non-ASCII UTF-8 bytes via `byte_val as char` on Linux. (`crates/solix-runtime/src/vm/platform_thread.rs:68-73`)
12. **[New]** `format_vm_value` matches any class ending in `"String"` and peeks field 0 at `*addr + 8`. (`crates/solix-runtime/src/native/builtins.rs:84-96`)
13. **[New]** `unboxed_str_concat` silently swallows OOM/`RuntimeError` and returns `0`. (`crates/solix-runtime/src/native/builtins.rs:48-63`)

---

## 2. `solix-compilation` (14 findings)

### Critical
1. **[New]** `OpCode::AllocTuple` missing from escape analysis (`evaluate_instruction_escape_with` and register-read helper). (`crates/solix-compilation/src/phases/optimizer/escape_analysis.rs:94-184`, `:427`)
2. **[Remaining]** `@Deprecated` / `@Experimental` / `@MustUse` match unqualified short names & raw `span_text` instead of `resolved_symbols`. (`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs:89`, `:255-261`, `:349-357`)

### High
3. **[New]** `is_constant_expression` unconditionally allows any identifier/member access without checking `const` / enum. (`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs:100-142`)
4. **[New]** Duplicate `switch` case detection compares raw trimmed source text instead of evaluated constants. (`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs:4714-4729`)
5. **[New]** `evaluate_integer_constant` casts `LiteralValue::UInt` via `as i64`, wrapping values `> i64::MAX` to negative. (`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs:30-32`)
6. **[Remaining]** Nested `Class`/`Interface`/`Enum` attributes are a no-op in `resolve_and_validate_attributes`. (`crates/solix-compilation/src/phases/binder/attributes.rs:2565-2567`)
7. **[Remaining]** `eval_const_expr` rejects `uint64 > i64::MAX` via `i64::try_from(*num).ok()`. (`crates/solix-compilation/src/phases/binder/attributes.rs:614`)
8. **[Remaining]** `MultipleMainMethodsFound` ignores `@EntryPoint` attributes. (`crates/solix-compilation/src/phases/binder/binder.rs:655-668`)
9. **[New]** Unchecked string slicing in `ast_inliner.rs` (`collect_all_idents_in_expr`, `transform_expression`). (`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs:1619-1622`, `:2120`)

### Medium / Low
10. **[New]** `visit_do_while_statement` ignores `break` paths before an assignment. (`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs:4656-4672`)
11. **[Remaining — Partial]** `attr_diagnostics.rs` skips top-level `Field`, `Destructor`, `Operator`, nested `Class`, and expressions `Ternary`, `ArrayAccess`, `ArrayCreation`, `TupleCreation`, `Lambda`, `Block`, `Instanceof`. (`crates/solix-compilation/src/phases/binder/attr_diagnostics.rs:256-260`, `:988`)
12. **[New]** `ast_inliner.rs` identifier collection skips `Switch`, `Try`/`Catch`/`Finally`, `Throw`, `Assert`, `Exit`, and `Lambda`. (`crates/solix-compilation/src/phases/optimizer/ast_inliner.rs:1611`, `:1688`)
13. **[New]** Missing `start <= end` / UTF-8 char-boundary checks on source slices across `pass3_type_checking.rs` and `monomorphizer.rs` (`:622`, `:704`, `:790`).
14. **[New]** Lexer advances 1 byte at a time on unrecognized non-ASCII characters instead of `ch.len_utf8()`. (`crates/solix-compilation/src/phases/lexing/lexer.rs:664-667`)

---

## 3. `solix-common` (16 findings)

### High
1. **[Remaining]** `BinaryProgram::to_bytes()` swallows errors via `.unwrap_or_default()`. (`crates/solix-common/src/bytecode/binary.rs:340`)
2. **[Remaining]** Cache fast path skips SHA-256 verification when `(size, mtime_ns)` match. (`crates/solix-common/src/project.rs:2003-2069`, `crates/solix-common/src/cache.rs:304-334`)
3. **[New]** `NativeTargetConfig::is_docker_strategy()` uses `self.docker.unwrap_or(true) || ...`, forcing Docker even when `strategy: "host"` or `"zigbuild"` is set. (`crates/solix-common/src/project.rs:326-332`)
4. **[New]** Truncated Section 8 silently succeeds when `FLAG_HAS_ATTRIBUTES` is set and 0 bytes remain. (`crates/solix-common/src/bytecode/binary.rs:1044`, `:1283`)
5. **[New]** `ModuleSolver` ignores `VersionConstraintKind` (`~`, `=`, `>=`, `*`) and always uses caret semantics. (`crates/solix-common/src/solver.rs:621`, `:1255`)

### Medium / Low
6. **[Remaining]** `FLAG_HAS_ATTRIBUTES` round-trip `PartialEq` mismatch. (`crates/solix-common/src/bytecode/binary.rs:355-359`)
7. **[New]** `try_to_bytes()` never backfills `source_files` into `manifest_to_serialize`. (`crates/solix-common/src/bytecode/binary.rs:556-568`)
8. **[New]** `InMemoryPackageCache::put_cached_binary` swallows SHA-256 I/O error via `.unwrap_or_default()`. (`crates/solix-common/src/cache.rs:206`)
9. **[New]** `DependencyRequirement::fmt` drops `constraint_kind`. (`crates/solix-common/src/solver.rs:456-480`)
10. **[New]** Unconditional stripping of `-debug`/`-release`/`-test` suffixes misidentifies packages ending in those strings. (`crates/solix-common/src/solver.rs:905-913`, `:1255-1263`)
11. **[New]** `SlxpPackage::inspect` silently discards read/parse errors. (`crates/solix-common/src/project.rs:1933-1953`)
12. **[New]** `ProjectManifest::from_toml_str` silently strips `inherits` instead of returning `ManifestError::DeprecatedInherits`. (`crates/solix-common/src/project.rs:1165-1174`)
13. **[Remaining]** YAML diagnostic location helpers use raw line-prefix scanning without YAML awareness. (`crates/solix-common/src/project.rs:1475-1522`)
14. **[New]** Unchecked `u16` arithmetic in `Instruction::Display` (`arg_base() + count - 1`). (`crates/solix-common/src/bytecode/instruction.rs:274`, `:287`)
15. **[New]** `Type::is_primitive()` and `Type::is_void()` don't call `unwrap_alias()`. (`crates/solix-common/src/types.rs:216`, `:262`)
16. **[New]** `Type::is_assignable_to` omits `.` vs `::` normalization for `Interface`. (`crates/solix-common/src/types.rs:601-615`)

---

## 4. `solix-toolchain`, `solix-lsp`, and `solix-dap` (17 findings)

### Critical
1. Path traversal in `execute_install_binaries` — untrusted `program.package_name` joined without `validate_safe_store_segment`. (`crates/solix-toolchain/src/commands/pkg.rs:556-565`)
2. Unbounded `Content-Length` allocation in DAP `read_next_dap_request`. (`crates/solix-dap/src/server.rs:1460-1461`)

### High
3. Single-threaded DAP loop deadlocks async `pause`/`disconnect`/`terminate`. (`crates/solix-dap/src/server.rs:1475-1481`, `crates/solix-dap/src/controller.rs:107`)
4. Silent no-op and mismatched write widths in DAP `SetVariable` (`ObjectFields`). (`crates/solix-dap/src/server.rs:1012-1019`)
5. Silent deletion failures in `execute_uninstall*`. (`crates/solix-toolchain/src/commands/pkg.rs:887-1093`)

### Medium / Low
6. Stale duplicate breakpoints in DAP `SetBreakpoints` (raw string equality vs `source_paths_match`). (`crates/solix-dap/src/server.rs:343`)
7. Duplicate entry file in DAP launch when comparing non-canonicalized paths. (`crates/solix-dap/src/server.rs:1633`)
8. Negative DAP IDs/lines wrap silently via `as usize` / `as u32`. (`crates/solix-dap/src/server.rs:552`, `:1058`, `:1898`)
9. Multi-byte UTF-8 char literals rejected in DAP `parse_literal_to_value`. (`crates/solix-dap/src/server.rs:1975-1977`)
10. Breakpoint snapping assumes `source_map` is sorted by line. (`crates/solix-dap/src/server.rs:1825-1848`)
11. Silent frame-push error in DAP `Launch`. (`crates/solix-dap/src/server.rs:272`)
12. Blocking `recompile_document` inside async LSP `did_change_watched_files`. (`crates/solix-lsp/src/server.rs:341`)
13. Missing UTF-8 char-boundary checks before slicing in LSP/doc generator (`workspace.rs:596,1196`, `code_lens.rs:40`, `doc.rs:637,649`).
14. Incomplete LSP rename collision check. (`crates/solix-lsp/src/rename.rs:80`)
15. `solix run` staleness check ignores glob patterns in `sources`. (`crates/solix-toolchain/src/commands/run.rs:1174-1179`)
16. Broken `file://` URL handling on Windows / percent-encoded paths in `github.rs`. (`crates/solix-toolchain/src/github.rs:102-131`)
17. Non-unique temp file in `PackageRegistry::save` (PID only). (`crates/solix-toolchain/src/registry.rs:285`)
