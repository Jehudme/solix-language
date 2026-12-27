# Deep Audit Bug-Fix Plan (All 40 Verified Findings)

Date: `2026-12-27`
Branch: `feat/phase6-docs-wiki-examples` (commit locally; **do not push**)

## Guiding Constraints
- **Fix every single verified finding (40/40).**
- **Zero performance regression:** No extra locks, allocations, or redundant passes on hot VM, ARC, JIT, optimizer, or caching paths. Use checked arithmetic, exact flag bitmasks (`FLAG_WEAK = 0x01`, `FLAG_MOVE = 0x80`), `.get()` slicing, and cold-path guards only.
- **Per-group workflow:** Implement -> test -> `cargo fmt` -> commit locally (Conventional Commits).

---

## Group 1 — `solix-compilation` (11 items)
1. **Critical:** `phases/optimizer/bytecode_sroa.rs:303-304, 550, 618` — Use `FLAG_WEAK = 0x01` and `FLAG_MOVE = 0x80` constants; disallow scalarizing objects with reference-typed fields (or track `IncRef`/`DecRef` + `reference_registers` properly; excluding ref-field candidates from scalarization is zero-overhead and prevents UAF/leak).
2. **Critical:** `phases/optimizer/bytecode_inliner.rs:208, 212, 503, 542-555` — Skip callers containing `OpCode::Switch` (or relocate switch jump tables); emit `DecRef` / track `null_check_reg` in `new_ref_regs` when `probe_op` loads a ref field; fix `FLAG_MOVE` (`0x80`) vs `FLAG_WEAK` (`0x01`).
3. **High:** `phases/emitter/emitter.rs:3926-3937, 4377-4391, 4642-4665` — Mark `Expression::Assignment` as borrowed in `is_borrowed_reference` so chained/expression assignments do not double-free or UAF.
4. **High:** `phases/emitter/exceptions.rs:22-30, 118-144, 222` — Wrap `catch.block` emission in `allocator.begin_try_scope()` / `end_try_scope()` and release `__pending_exc` properly so recycled inner ref slots are never `DecRef`'d on unwind.
5. **Medium:** `phases/optimizer/bytecode_optimizer.rs:3968` — Check `FLAG_MOVE` (`0x80`) instead of `FLAG_WEAK` (`0x01`) on `SetField`.
6. **Medium:** `phases/binder/attributes.rs:632-699` — Support mixed `(UInt, Int)` / `(Int, UInt)` binary ops and preserve `UInt64` semantics for unary `~` on `UInt`.
7. **Medium:** `phases/binder/passes/pass3_type_checking.rs:111-116, 179` — Require `entry.is_const` or enum *variant* (not mutable enum-typed variable/field) in `is_constant_expression_with_context`.
8. **Medium:** `phases/binder/attr_diagnostics.rs:32-39` — Use `.get(start..end).unwrap_or("")` in `span_text`.
9. **Low:** `phases/binder/binder.rs:575-579, 615-619, 945-959` & `passes/pass1_symbol_discovery.rs:260` — Use `.get(start..end)` instead of `end <= len` direct slicing.
10. **Low:** `phases/emitter/register_allocator.rs:97-98` — Check `self.scopes[0].allocated.len() >= MAX_REGISTERS_PER_FRAME` *before* casting `as u16`.
11. **Low:** `phases/parser/parser.rs` & `phases/binder/attributes.rs:3059` — Add lightweight recursion depth guards for nested blocks/statements/types and `resolve_nested_class_members`.

---

## Group 2 — `solix-runtime` Memory, ARC, Cycle Collector & Threading (9 items)
12. **High:** `memory/heap.rs:545-568` — Reset `self.tlab_id = 0` and re-register the new initial TLAB in `VirtualHeap::reserve_static_partition`.
13. **High:** `memory/heap.rs:107` — Remove accidental `#[derive(Clone)]` on `VirtualHeap` (or make `Clone` delegate to `clone_for_thread()` / restrict it) and implement `Drop` to flush thread-local state safely without panicking.
14. **High:** `native/sync_builtins.rs:1203-1244` — Serialize `FieldRepr::Ref` inside `mutex_read_value` / `mutex_write_value` with a host spinlock (matching `atomic_load`/`atomic_store`) to prevent UAF/refcount races.
15. **High:** `memory/cycle_collector.rs:254, 288` — Tolerate invalid child headers in `scan_black` / `scan_black_tracked` with `let Ok(...) = heap.read_header(...) else { continue; };` instead of aborting mid-restoration with `?`.
16. **Medium:** `vm/engine.rs:1052-1080` — Release `uncaught_exception` / `uncaught_handler` *before* flushing `purple_buffer` and calling `self.heap.flush_thread_local_state()` (or flush again afterwards).
17. **Medium:** `native/thread_builtins.rs:470-497` & `vm/engine.rs:1053-1080` — Make `handle_dropped` + `finished` handoff atomic under `ThreadManager`'s mutex so neither side can miss cleanup.
18. **Medium:** `memory/cycle_collector.rs:429-435` — Return non-`Raw` `Black`/`rc == 0` blocks in `reclaimed_addresses` (so destructors run) instead of calling `force_deallocate` directly.
19. **Medium:** `native/thread_builtins.rs:621-635` — Call `handle_worker_failure` *before* restoring parent `vm.thread_handle` / `abort_budget_remaining` / `pending_abort`.
20. **Low:** `native/sync_builtins.rs:795-805` — Avoid setting `WAITER_BIT` for blocked readers without tracking, or only clear `WAITER_BIT` when `queue.waiting_writers == 0`.

---

## Group 3 — `solix-runtime` VM, JIT, FFI & Context (9 items)
21. **High:** `vm/jit/compiler.rs:7945-7965` & `vm/jit/mod.rs:3264-3269` — Guard/disqualify JIT `PackClosure` for `cap_count > 16` (or pass full slice) and guard `1u64 << (48 + index)` / `>> (index * 3)` shifts in `rt_pack_closure`.
22. **High:** `vm/jit/compiler.rs:8408-8414` & `vm/jit/mod.rs:2751` — Guard `cap_types_mask` shifts for `cap_count > 21` (disqualify JIT or pass full slice / guard shifts).
23. **Medium:** `vm/jit/compiler.rs:10755-10772` & `vm/jit/mod.rs:2614-2624` — Emit `rt_drain_pending_native_error` for all `takes_vm_ctx` unboxed C-ABI calls (not only `Ref` returning `0`), keeping `Ref` on the cold `res == 0` path.
24. **Medium:** `native/ffi.rs:445-465` — Always inspect and release `out_error` string ref even when returning `vm.pending_native_error`.
25. **Medium:** `context.rs:1765-1782` — In `resolve_inherited_method_symbol`, verify the base class's own package/hash prefix and ensure `/0`->`/1` fallback only matches instance methods (never 1-arg static methods).
26. **Medium:** `vm/jit/mod.rs:1926-1938` — Guard `arg_types_mask >> (arg_idx * 3)` when `arg_idx >= MAX_JIT_CALL_ARGS`.
27. **Low:** `native/reflect_builtins.rs:106-170` — Release partially allocated string/array refs on error in `alloc_string`, `alloc_string_array`, `alloc_i64_array`; verify `header.tag == BlockTag::String` in `read_string_arg`.
28. **Low:** `vm/fast.rs:2313-2339` & `native/ffi.rs:1520-1526, 1615` — Use `self.heap.bytes_equal` directly (zero `from_raw_parts` aliasing, checked offsets); add `is_array_header_layout()` check in `solix_vm_array_get_u64`.
29. **Low:** `vm/jit/mod.rs:1992-2004, 2037-2052` — Release owned `Value::Ref` in `ret_val` if `write_jit_return_value` errors or `vm.halted` is true.

---

## Group 4 — `solix-common`, `solix-toolchain`, `solix-lsp` & `solix-dap` (11 items)
30. **High:** `solix-dap/src/server.rs:1374-1377, 1562-1575` — Fix double-pause bug: do not re-set `async_pause_requested = true` in `handle_request(Command::Pause)` when the background reader thread already signaled it.
31. **High:** `solix-dap/src/server.rs:978-988, 1033-1039, 1068-1143` — Check `compiled_class.reference_field_offsets.contains(&field_offset)` for `Ref`/`Null` writes, write `"char"` as 4 bytes (`write_u32`), handle `"f32"`/`"f64"` aliases, and check `inc_ref` error before overwriting/releasing.
32. **High:** `solix-toolchain/src/commands/run.rs:1241-1315` — Replace recursive `O(P*C)` memo table in `simple_glob_matches` with an iterative, bounded matcher (zero recursion, zero overflow/OOM).
33. **High:** `solix-dap/src/server.rs:1516-1536` — Bound DAP header line length (e.g., 64 KiB) and max header count (e.g., 64) in `read_next_dap_request`.
34. **Medium:** `solix-common/src/solver.rs:1022-1044, 1573-1711` — Fix `scan_all_installed_candidates` dual-push polluting `list_packages()` and allow literal `-debug`/`-release`/`-test` package names to resolve cleanly without phantom entries.
35. **Medium:** `solix-lsp/src/server.rs:336-346` — Drop `self.debounce_tasks.lock().await` before awaiting `publish_diagnostics`.
36. **Medium:** `solix-lsp/src/rename.rs:108-121` — Make local scope collision check symmetric (check both `other.scope` containing `target.decl` AND `target.scope` containing `other.decl`).
37. **Medium:** `solix-dap/src/server.rs:55-61, 1558-1595` — Shutdown the cloned TCP stream on early session exit so the detached reader thread exits cleanly without leaking sockets/threads.
38. **Medium:** `solix-toolchain/src/commands/doc.rs:1130` & `solix-lsp/src/semantic_tokens.rs:199-207` — Replace unchecked slices with `.chars().next()` / `.get(start..end)`.
39. **Low:** `solix-toolchain/src/commands/pkg.rs:864-905, 1055-1093` — Perform filesystem removal before persisting `registry.unregister*` (or skip missing files cleanly) so failed uninstalls leave `registry.json` consistent.
40. **Low:** `solix-lsp/src/server.rs:263-286` — Guard dependent diagnostics publishing with a per-URI generation/version counter so stale `spawn_blocking` results cannot overwrite newer diagnostics.
