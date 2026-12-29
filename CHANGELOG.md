# Changelog

All notable changes to the Solix programming language, compiler toolchain, runtime virtual machine, and ecosystem are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [4.2.0] - 2026-12-29

### Bug Fixes

- Satisfy strict clippy::min_ident_chars lints
- *(embed)* Satisfy clippy::explicit-counter-loop in lsp_embed
- *(embed)* Run real CompilationPipeline with dependencies in solix_lsp_diagnostics
- *(embed)* Filter false LSP diagnostics for header-only dependencies

### Documentation

- *(runtime)* Document VM pause checkpoints and snapshot/restore lifecycle

### Features

- *(runtime,embed)* Add versioned SHA-256 VM snapshot and restore API
- *(embed)* Expose solix_lsp_diagnostics, solix_lsp_complete, and solix_lsp_hover
- *(embed)* Expose solix_controller_heap_used_bytes telemetry
- *(embed)* Add solix_compiler_add_dependency_header_slxp for header-only compile linking
- *(embed)* Add solix_managed_new_with_binaries with @EntryPoint priority selection
- *(embed)* Add native registration and string ctx helpers for ManagedRuntime
- *(embed)* Add solix_managed_new_with_addons for runtime dependency loading
- *(embed)* Add dependency registration APIs (slxb/slxp) on SolixCompiler

### Miscellaneous Tasks

- Flush live heap_used_bytes on entry and native calls

### Style

- Run cargo fmt on runtime snapshot and embed files

### Testing

- *(runtime)* Eliminate macOS timing flake in snapshot restore error test

## [4.1.0] - 2026-12-28

### Features

- *(runtime,embed,cli)* Add RuntimeController, ManagedRuntime, --controllable, and C embed APIs

### Miscellaneous Tasks

- *(deps)* Bump rustc-hash from 2.1.4 to 2.1.5 (#573)
- *(deps)* Bump smallvec from 1.16.6 to 1.16.7 (#574)
- *(deps)* Bump tracing from 0.1.44 to 0.1.45 (#575)
- *(deps)* Bump libc from 0.2.191 to 0.2.192 (#576)
- *(deps)* Bump zip from 9.9.0 to 9.10.0 (#572)
- *(deps)* Bump tokio from 1.54.2 to 1.55.0 (#571)

### Testing

- *(runtime)* Avoid race on fast CPUs in fiber pause/resume test

## [4.0.0] - 2026-12-28

### Bug Fixes

- *(runtime,compiler,lsp)* Resolve exception string leaks, generic alias substitution, LSP did_save buffer sync, and break ARC test
- *(ci)* Resolve clippy lints and update test fixtures for heap_size
- *(sweep6)* Reject unused direct/mono JIT Ref/Boxed returns and void-to-Boxed mismatch
- *(sweep5)* Release unused direct/mono JIT Ref returns and DAP SetVariable refs
- *(sweep4)* Fix unused Ref/Boxed JIT indirect returns, try Mov ordering, indexer compound op, DAP/LSP leaks
- *(sweep3)* Fix fiber join abort deadline, AtomicRef unused load leak, LSP did_open race, and emitter ARC
- *(sweep2)* Fix delivered-interrupt spin, join abort timeout, Atomic bool boxing, Block outer local, and static compound ops
- *(sweep1)* Fix BlockingPool burst hang, MT cycle restore, JIT bool boxing, static ARC, and security checks
- *(common,toolchain,lsp,dap)* Bound archive/native staging, validate names/symlinks, fix DAP/LSP state
- *(compilation)* Guard try DecRef/LoadNull, propagate mono errors, fix overloads, hooks, and escapes
- *(jit,runtime)* Fix Boxed bool/truthiness, OSR reset, Closure validation, void/ref slow returns, and reflect_invoke_static
- *(runtime)* Harden cycle collector, MT dtor resurrection, tuple locking, weak slots, and heap guards
- *(runtime,ffi)* Fix update_header_color shift, WAITER_BIT, fiber wakeup/join/cleanup, and FFI checks
- *(common,toolchain,lsp,dap)* Cap archive decompression, thread --no-verify, and guard symlinks
- *(runtime,compiler,toolchain)* Resolve critical and high audit findings across all 5 subsystems
- *(toolchain)* Reject rooted and prefixed docs paths on Windows
- *(toolchain)* Initialize docs and no_docs fields in BuildArgs test fixtures
- *(toolchain)* Avoid UTF-8 boundary panic when truncating wiki_pkg excerpt
- *(compilation)* Rename single-char closure param for clippy min_ident_chars
- *(runtime)* Release boxed Ref returned by unboxed Any native call on pending error
- *(common,toolchain,lsp,dap)* UTF-8 symbol strip, globstar boundary, registry prune, LSP close guard, DAP header
- *(runtime)* Fix worker finalize ordering, SeqCst Dekker, JIT capture caps, cycle collector, and WAITER_BIT
- *(compiler)* Revert borrowed probe DecRef, fix optimizer FLAG_MOVE, harden SROA/emitter/UInt/slices
- *(parser,binder,runtime)* Add recursion depth guards and vtable check on inherited /0 fallback
- *(toolchain,lsp,dap,common)* Fix DAP double-pause/header cap/TCP shutdown/SetVariable, iterative glob, solver list, and LSP mutex
- *(runtime)* Guard JIT closure/arg shifts, drain all unboxed native errors, release out_error and partial allocs
- *(runtime)* Fix VirtualHeap Clone/Drop/tlab_id, cycle scan_black, mutex ref locking, and worker teardown race
- *(compiler)* Fix SROA/inliner FLAG_MOVE masks, switch/null-probe bugs, borrowed assignment, catch scope, and UInt folding
- *(solver,ffi,lsp,tests)* Filter resolve_constraint, guard slices, drop i32 heuristic, stabilize rwlock test
- *(toolchain,lsp,dap)* Async pause, strict field writes, glob staleness, uninstall errors, rename collisions, solver suffix
- *(compiler)* Add AttributeValue::UInt, FQN attr warnings, nested decl attrs, const/switch checks, and safe slicing
- *(runtime)* Remove /0 alias, compact byte array, drop field heuristic, avoid read_bytes aliasing, track TLABs, drain JIT native errors
- *(common)* Harden cache SHA-256, TOML inherits, inspect, and solver
- *(toolchain,lsp,dbg)* Harden DAP limits, uninstall errors, and URLs
- *(compiler)* Revert AllocTuple Format A misuse and complete traversals
- *(common)* Normalize Interface, skip YAML block scalars, and rank
- *(runtime)* Atomic header store, slab zeroing, and shift traps
- *(toolchain,lsp,dbg)* Fix store path traversal, UTF-8 char, and async LSP
- *(compiler)* Fix escape AllocTuple, switch consts, do-while, and UTF-8
- *(common)* Fix truncated attributes, strategy, display, and aliases
- *(runtime)* Fix reused TLAB freed_bits, fast traps, FFI, and bounds
- *(compiler)* Fix prelude detection, attr diagnostics, and bounds checks
- *(runtime)* Fix heap TLAB, FFI tagging, aliasing, and cycle logging
- *(common)* Preserve release opt_level and fix instruction arg display

### Continuous Integration

- *(ci)* Add verify_doc_examples.py and trim architecture monographs

### Documentation

- *(emitter)* Document SLXB header stamping for thread_mode, heap_size, and rate_limit
- *(toolchain)* Simplify command spec H1 titles for wiki sidebar
- *(wiki)* Strip repeated Modifier/Primitive words from sidebar titles
- *(spec)* Split each built-in attribute into its own leaf spec file
- *(wiki)* Shorten sidebar titles and keep them single-line with hover tooltips
- *(spec)* Add leaf specs for github.rs, solix.lock, logging.rs, reusable-package-release, and doc verifiers
- *(spec)* Move compatibility to cicd/backward_compatibility and fix audited drift
- *(wiki)* Add barycenter crossing reduction to Mermaid layered layout
- *(wiki)* Wrap long path tokens, auto-flip wide LR diagrams to TD, and remove horizontal scroll
- *(wiki)* Keep Mermaid SVG text at consistent 1:1 size with horizontal scroll
- *(wiki)* Scale compact Mermaid diagrams up to 1.4x (capped at 980px)
- *(arch,wiki)* Convert .slxb layout to table, clean toolchain diagram, and clamp Mermaid pill nudges
- *(arch)* Document embed/c, github.rs, logging.rs, reusable-package-release, and attributes/Pass 3b
- *(wiki)* De-overlap Mermaid edge pills and wrap sequence diagram labels/notes
- *(wiki,arch)* Upgrade offline Mermaid SVG renderer and fix architecture inaccuracies
- *(guide)* Fix all source-verified inaccuracies and add missing language/CLI/FFI details
- *(guide)* Standardize 01..18 numbering, fix outdated schemas/flags, and cover missing features
- *(specs)* Document AllocTuple escape sink in escape_analysis.md
- *(specs)* Sync c_sdk.md for ArrayPrimitive and raw heap copy
- *(specs)* Consolidate LSP and DAP service micro-leaves
- *(specs)* Enforce audience boundary in language specs
- *(docs)* Overhaul onboarding guides and reader-first docs hub

### Features

- *(embed)* Expose thread_mode, budget, rate_limit, and SolixCompileOptions in C API
- *(runtime,slxb,cli)* Add bytecode opcode budget and rate limiter (SLXB 1.7)
- *(manifest,slxb,runtime)* Add recommended heap_size hint and full manifest docs
- *(runtime,ffi)* Add lazy blocking pool, run_blocking FFI helper, and fix fiber TLS interleaving
- *(runtime,toolchain)* Add corosensei stackful fiber scheduler with 2x2 thread modes
- *(toolchain,docs)* Add per-profile docs toggle, zip/raw wiki export, builtin class specs, and remove em-dashes
- *(toolchain)* Merge solix_language section and render dependencies in wiki --pkg sidebar
- *(toolchain)* Include direct deps and transitive public deps under dependencies/<name>/
- *(toolchain)* Reuse solix wiki theme, tree sidebar, TOC, callouts, and highlighting in wiki --pkg
- *(toolchain,common)* Bundle safe docs/ into .slxp and add pure-Rust solix wiki --pkg portal
- *(toolchain)* Restore and update examples with hello_solix
- *(ci)* Add offline syntax highlighting, Mermaid SVG, and backlinks

### Performance

- *(runtime)* Avoid per-yield allocations and atomic RMWs in FiberScheduler

### Style

- Satisfy clippy min_ident_chars across workspace
- Apply rustfmt formatting
- *(docs)* Apply rustfmt and sync ast_inliner.md
- *(common)* Satisfy clippy match_like_matches_macro
- *(docs)* Apply rustfmt across audit fix commits

### Testing

- *(runtime)* Assert R0035 error code string for InstructionBudgetExceeded
- *(linker)* Fix swapped source_id and param_count args in dual_mode_linking_tests
- *(slxb)* Expect VERSION_MINOR 6 after adding recommended_heap_size
- *(runtime)* Widen reader overlap window in mutex concurrency test

## [3.13.2] - 2026-12-27

### Bug Fixes

- *(runtime,solver)* Dedup bundled dep symbols and honor exact version pins (#567)

## [3.13.1] - 2026-12-27

### Bug Fixes

- *(runtime)* Scope native registry, checksums, and symbol/vtable lookups per binary (#565)
- *(ci)* Match runner architecture when downloading solix release tarball

## [3.13.0] - 2026-12-26

### Bug Fixes

- *(runtime)* Match core exception hierarchy across dynamically linked binaries
- *(runtime)* Propagate guest exceptions thrown inside __solix_reflect_invoke_static
- *(emitter)* Preserve all local exports for library targets with @EntryPoint
- *(emitter)* Resolve @EntryPoint from linked dependencies without default shadowing
- *(export)* Preserve default field initializers on abstract attribute classes
- *(compiler)* Fall back to source_slice when bincode PublicBodyAst decoding fails

### Features

- *(runtime)* Add reflection builtins for test runner discovery and exception matching

## [3.12.0] - 2026-12-24

### Bug Fixes

- *(parser)* Box LambdaBody::Block to prevent stack overflow on deeply nested expressions

### Features

- *(attributes)* Add block-level attributes with exact post-opt PC ranges and .slxb v1.5

## [3.11.0] - 2026-12-24

### Bug Fixes

- *(runtime,compiler)* Recognize attribute prelude symbols during deduplication and mangling
- *(toolchain)* Omit fake package-line snippets on dependency errors and wire miette warnings in run

### Continuous Integration

- *(deps)* Bump the codeql-action group with 2 updates (#556)

### Documentation

- *(attributes)* Reorganize attribute specs and add user guide

### Features

- *(compiler)* Allow implicit narrowing with W0503 and automatic string/char[] conversion
- *(attributes)* Implement @Deprecated, @Suppress, @MustUse, @Experimental, and @Generated diagnostics
- *(attributes)* Implement @EntryPoint(priority) with compile-time signature validation and tie-leaves-blank
- *(attributes)* Implement @Keep, @Inline(InlineMode), and @Jit(JitMode) across inliners, DCE, and emitter
- *(attributes)* Add compilation flags and pre-binding @Conditional stripping
- *(attributes)* Add @Requires<T>, @ConflictsWith<T>, bounded @Repeatable, and remove @Inherited
- *(attributes)* Support generic template attributes with type deduction, prelude bounds, and .slxb v1.4
- *(toolchain)* Unify build/run output, enforce universal deps, and add text/json log export
- Add structured tracing logging, manifest/CLI log config, and W01xx-W04xx warnings
- Implement core Attribute annotation system and .slxb v1.3 metadata

### Miscellaneous Tasks

- *(deps)* Bump cranelift-frontend (#555)

### Style

- *(compiler)* Satisfy clippy lints in attribute and inliner modules
- *(toolchain)* Move Report below diagnostics with compact timings and cleaner CLI output
- *(toolchain)* Place Debug before merged Info+summary with ruled headers
- *(toolchain)* Group Info/Debug/Summary sections without repeated level prefixes
- *(toolchain)* Render pretty miette warnings and human-readable console logs

### Testing

- *(compiler,toolchain)* Align legacy tests with @ token, W0503 narrowing, and universal deps

## [3.10.1] - 2026-12-20

### Bug Fixes

- *(clippy)* Rename single-char closure args and restore .gitkeep files
- Cache raw slxb, fix cross-pkg symbols/JIT typing, support tar.xz, add solix-cli submodule

### Continuous Integration

- *(release)* Restore 1-liner install commands and add macOS dev artifacts
- *(deps)* Bump the codeql-action group with 2 updates (#548)

### Documentation

- *(cicd)* Document 1-liner install notes and macOS dev artifacts

### Miscellaneous Tasks

- *(deps)* Bump tokio from 1.54.1 to 1.54.2 (#550)
- *(deps)* Bump the cranelift group across 1 directory with 3 updates (#549)

### Style

- Run cargo fmt

## [3.10.0] - 2026-12-20

### Bug Fixes

- *(runtime)* Clear transient STW backoff and drain cycle roots at exit
- *(optimizer,ci)* Probe verified this-field on inline and satisfy actionlint
- *(compiler,runtime,lsp)* Fix optimizer/inliner/clippy gates for v3.10.0 release
- *(runtime)* Skip uncompiled virtual return type fallback in generic JIT callers
- *(runtime)* Infer Boxed instead of Ref on untyped IncRef/DecRef operands
- *(runtime)* Stop IncRef/DecRef from forcing generic JIT registers to Ref
- *(runtime)* Fix JIT ConvFToI width, mixed bitwise widening, and boxed EqI32/NeqI32
- *(runtime)* Remap CallInterface IDs to dense dispatch indices
- *(optimizer)* Enforce strict allocation dominance in SROA and escape analysis
- *(runtime)* Trap unreachable JIT blocks instead of lowering untyped dead loops
- *(compiler)* Preserve prelude classes, backfill core stubs, and emit generic instance vtable methods
- *(compiler)* Allow mutable static alias fields and prelude FQN visibility
- *(compiler)* Annotate flags, predicates, and array vtables in disassembler
- *(compiler)* Prune unowned ref regs, close ARC leaks, and elide dead mov-ARC triples
- *(compiler)* Isolate monomorphized ops, recurse generic subs, and fix extern names
- *(compiler)* Preserve generic destructors, dedupe core classes/itables, and fix static layout
- *(compiler)* Align 8-byte fields and fix binder checks and allocs
- *(runtime)* Optimize array fill, poll backedges, and guard jit depth
- *(runtime)* Make jit pic lock-free 4-entry and trim call overhead
- *(runtime)* Fix freed_bits rss, jit array races, and tuple bit clear
- *(jit)* Box Any native args using recorded register type and bool flag
- *(jit)* Add UnboxedAbiType::Any for __builtin_str_concat
- *(jit)* Use I8 return type for UnboxedAbiType::Bool C-ABI calls
- *(runtime,toolchain)* Forward SOLIX_RESOURCE_ROOT and normalize container_kind to package/binaries/source (#539)
- *(runtime,ci)* Deduplicate purple_buffer, fix rt_set_field_slow, and pass -R to gh release (#535)

### Features

- *(toolchain,ci)* Default solix new/init to Jehudme/solix-standart, test GitHub install, and expand reusable-package-release options (#538)
- *(compat,jit,ci)* Permanent backward-compatibility freeze (#515) and JIT fixes (#536)
- *(libraries)* Standalone solix-standart & solix-raylib submodules + Light-AST/CMake fixes (#523) (#534)
- *(phase3)* Canonical versioned C FFI, crates/solix-ffi & C embedding library (#532)
- *(phase2)* Compiler public API, PackageResolver, platform UX, GitHub ecosystem & incremental builds (#529)

### Miscellaneous Tasks

- *(deps)* Bump rustc-hash from 2.1.3 to 2.1.4 (#531)
- *(deps)* Bump serde-saphyr from 2.2.0 to 3.0.0 in the serde group (#530)

### Performance

- *(compiler)* Add RLE register promotion, dead-def DCE, throw inlining, broader arg coalescing, and CFG block stripping
- *(compiler)* Add post-inlining bytecode SROA for objects and tuples
- *(compiler)* Add post-link bytecode inliner (cross-library LTO)
- *(compiler)* Track readonly statics for LICM and RLE across calls
- *(compiler)* Add basic-block RLE and call-argument copy coalescing
- *(compiler)* Fold primitive null/instanceof, enum casts, and constant branches
- *(runtime)* Skip entry safepoint poll on internal recursive self-calls
- *(runtime)* Mark safepoint_ptr readonly, drop tail-poll spill, skip stub precompile
- *(runtime)* Inline JIT quick-lists, drop bulk slab zeroing, and use SP stack guard
- *(runtime)* Fix TLAB tail trap, relax ST freed_bits, and fix Tiered budget cliff
- *(compiler,runtime)* Fuse string concat chains and prune dead functions post-opt
- *(compiler)* Fold literal casts, widen *F64Imm CSE, and borrow stable params
- *(runtime)* Hoist loop-invariant array headers in JIT preheaders
- *(compiler)* Reuse deadness scratch and share RegisterBitSet in escape analysis
- *(compiler)* Gate rayon startup, add read visitor, and deduplicate
- *(jit)* Keep separate unboxed slots for non-conflicting multi-type registers
- *(jit)* Compile small hot functions synchronously in tiered mode
- *(jit)* Use inline 1-byte store fast path for bool[] SetArray
- *(jit,ffi)* Add uniform (vm_ctx, this_ref, args) unboxed C-ABI and loader hook (#537)
- *(jit)* Add Math intrinsics, UnboxedAbiType::Ref+VmCtx, and TailCallDirect unboxed dispatch (#537)
- *(jit)* Add asynchronous background JIT and mid-loop OSR entry (#537 phase 6)
- *(jit)* Enable Cranelift speed+alias analysis, call_memset, and array bounds cache (#537 phase 5)
- *(jit)* Fix loop SRA and add acyclic single-thread DecRef fast path (#537 phase 4)
- *(jit)* Add direct C-ABI and unboxed primitive native fast paths (#537 phase 3)
- *(jit)* Add self-populating virtual/interface PIC and auto-upgrading tiered calls (#537 phase 2)
- *(jit)* Add data-driven JitIntrinsic table and inline IR opcodes (#537 phase 1)

### Refactoring

- *(jit,ffi)* Unify native calls and jit intrinsics under single C-ABI
- *(phase-1)* Repo cleanup, test reorganization, and 3-stage CI/CD (#505) (#528)

### Testing

- *(phase4)* ISA/runtime audit, exception traces, Cartesian matrix & 4-way differential fuzz suite (#533)

## [3.9.0] - 2026-12-14

### Bug Fixes

- *(runtime)* Relocate CallVirtualDirect function targets in secondary binaries
- *(runtime)* Unify vm.run() shutdown and release multithreaded static slots before leak checks
- *(compiler)* Populate monomorphized itable_methods in interface slot order
- *(runtime)* Drain shared_deferred_purple before final cycle collection in vm.run()
- *(runtime)* Fix unaligned atomic swap, static CallVirtualDirect JIT, and thread sync/exception leaks
- *(compiler)* Remap CallVirtualDirect in StaticLinker and keep ReturnValue after TailCallDirect
- *(compiler)* Propagate inner try_temp_refs to enclosing try scopes
- *(compiler)* Check AST terminator instead of last emitted opcode in emit_block_statement
- *(dap)* Handle BlockTag::ArrayPrimitive in variable inspection
- *(compiler)* Harden try_ref_regs reuse, closure leaks, generics, and linker
- *(runtime)* Harden JIT 21-arg ABI, NaN canonicalization, bounds guards, and unwinds
- *(runtime)* Harden MT slot-swap ARC, boxed ArrayRef/FnPtr, and shutdown strings
- *(jit,compilation)* Preserve monomorphized types and fix unboxed type inference (Phase 3)
- *(runtime)* Infer TailCallDirect return type from declared return_type for native wrappers
- *(runtime)* Preserve freed_bits across reused TLAB slabs and clear per-object on alloc
- *(runtime)* Clear dead ref var after JIT DecRef to prevent unwind_blk double-free
- *(runtime)* Preserve interpreter caller frame.pc across jit_set_field_ref
- *(runtime)* Use float32 array type tag 9 in JIT GetArray/SetArray
- *(compiler,runtime)* Fix try-temp ARC cleanup, local var PC relocation, and runaway dtor abort
- *(runtime)* Log uncaught worker thread exceptions without handler
- *(runtime)* Route JIT AllocObject through rt_alloc_object
- *(runtime)* Route JIT AllocArray through rt_alloc_array
- *(runtime)* Zero JIT TLAB fast-path payloads and sync bump cursor on trap
- *(compiler)* Guard leaf constructor param writes and binary recursion arg1 == 0
- *(compiler)* Harden elide_borrowed_local_arc_ops against Mov escapes and unrelated IncRef
- *(compiler)* Shadow catch variable in AST inliner and skip generic-class static methods
- *(compiler)* Fix ARC leaks in string +=, implicit this.field assignment, and discarded ternary
- *(runtime)* Keep sub-16B free fragments out of FreeListManager size_bins
- *(compiler)* Enforce internal/private constructor visibility on ReadLock and WriteLock
- *(runtime)* Make mark_thread_finished state transition atomic and idempotent
- *(runtime)* Use SpinLockGuard RAII wrapper to prevent spinlock leak on error
- *(runtime)* Clear single_wakeups credit in notify_all_wait_queue
- *(runtime)* Re-verify writer owner_tid before recording deadlock wait-edge
- *(runtime)* Set BIT_INTERRUPT_DELIVERED and abort budget on join_timeout interrupt
- *(runtime)* Check active_destructors before atomic_dec_ref and skip stale catch_reg release
- *(runtime)* Normalize 1-byte bool[] loads and stores in JIT fast paths
- *(runtime)* Retain new reference before writing slot in jit_set_array_slow
- *(runtime)* Map uninitialized Value::Null static slots to zero in JIT
- *(runtime)* Guard JIT Mutex::native_read_lock fast path against READER_MASK overflow
- *(runtime)* Include closure and tuple ops in JIT function_can_reallocate_heap
- *(runtime)* Avoid stale Mov dst adoption and premature I32 locking in JIT type inference
- *(runtime)* Propagate vm.halted from JIT slow symbol and closure calls
- *(runtime)* Use atomic load and store for Mutex owner_ptr in JIT
- *(runtime)* Normalize Atomic<bool> values to canonical 0 or 1 in JIT
- *(runtime)* Preserve FnPtr elements in JIT GetArray fast path and ArrayRef release
- *(runtime)* Clear non_null_mask when SetField or SetArray moves a reference
- *(runtime)* Reset stale bool register tracking and box bool closure captures in JIT
- *(runtime)* Infer Atomic/Mutex CallSymbol types and avoid truncating 64-bit bitwise ops in JIT
- *(compiler)* Run superclass destructor on early return in subclass destructor
- *(compiler)* Propagate loop_stack into inlined finally blocks
- *(compiler)* Scan for-loop expression initializers in closure capture analysis
- *(compiler)* Emit full numeric conversions in assignment, ternary, and block exprs
- *(compiler)* Emit OpCode::ModF64 directly for floating-point modulo
- *(compiler)* Scope switch case/default bodies and release owned switch temps
- *(compiler)* Retain reassigned reference captures in expression-body lambdas
- *(compiler)* Exclude static fields from generic layout and reuse override slots
- *(compiler)* Prefer declared parameter type on AST-inlined bindings
- *(compiler)* Allocate Expression::Block destination register before enter_scope
- *(compiler)* Harden ARC elision against CallVirtualDirect, external jumps, and try throws
- *(runtime)* Avoid SharedHeapBuffer slice aliasing and guard atomic_inc/dec_ref edges
- *(runtime)* Hold shared_meta across WeakTracker header checks to prevent TOCTOU
- *(runtime)* Cap thread-local quick_lists bins to prevent producer-consumer OOM
- *(runtime)* Clear freed_bits across reused JIT TLAB slabs
- *(runtime)* Clear Mutex WAITER_BIT when last waiting writer exits
- *(runtime)* Prevent 250ms STW stalls on concurrent GC, start, and inline run
- *(runtime)* Harden ThreadPool worker exit, error reporting, and bounded wait
- *(runtime)* Restore external child refcounts before ending STW pause
- *(runtime)* Eliminate STW Dekker races and premature detached thread removal
- *(runtime)* Keep WriteLock state consistent across condvar wait and unwind
- *(runtime)* Propagate traps and guard boundaries in jit atomic<ref>
- *(runtime)* Validate monomorphic call site signatures in jit
- *(runtime)* Validate sync symbol method before emitting jit ir
- *(runtime)* Unwind owned jit reference registers on traps
- *(runtime)* Guard jit bump_cursor commit with tlab_epoch
- *(runtime)* Poll safepoints on array-jump and tail-call backedges
- *(runtime)* Finalize recursive jit batch on outer compile failure
- *(compiler)* Scope active reference registers and zero recycled slots
- *(runtime)* Clear stale jit ref slot on non-ref register writes
- *(jit,runtime)* Finish audit items 13-16 and fix thread/generic regressions
- *(jit)* Reserve reference tag address range
- *(runtime)* Propagate thread reference retain errors
- *(runtime)* Avoid stale condition wake credits
- *(runtime)* Release detached thread resources
- *(runtime)* Keep terminated thread state final
- *(runtime)* Synchronize thread settings with start
- *(runtime)* Reserve thread limit atomically
- *(runtime)* Finalize panicked worker threads
- *(runtime)* Bound thread stop and shutdown waits
- *(runtime)* Defer cycle collection when workers do not park
- *(runtime)* Publish worker join handles before execution
- *(runtime)* Release thread args when spawn fails
- *(runtime)* Preserve oversized object allocation sizes
- *(compiler)* Reject overflowing direct-call function IDs
- *(runtime)* Reject overflowing atomic buffer offsets
- *(runtime)* Avoid mutable slices over shared heap storage
- *(jit)* Count tiered calls consistently
- *(jit,heap)* Preserve FnPtr/Bool across JIT boundaries, fix WriteLock abort poisoning, and reuse TLAB slabs

### Documentation

- *(runtime,compiler)* Document P0-P2 JIT, ARC, STW, optimizer, and FFI updates

### Features

- *(runtime,toolchain)* Add type-aware leak reports, extended telemetry, and --jit-report
- *(runtime,solixlib)* Add heap_capacity_bytes and JIT live metrics 56..=59
- *(jit)* Support Switch, GetTuple, Instanceof, UnpackCaptures, weak fields, Exit, and try/catch (Phase 5)
- *(jit)* Add per-register Boxed NaN-boxed fallback and >4 parameter ABI (Phase 4)
- *(runtime)* Lower CallExtern, AllocObjectExtern, and Get/SetStatic directly to JIT fast paths
- *(runtime,toolchain)* Add --jit-strict / SOLIX_JIT_STRICT mode with disqualification diagnostics
- *(jit)* Implement Tier A + Tier B JIT coverage fixes
- *(telemetry)* Add jit_unsupported_functions to runtime and CLI metrics

### Miscellaneous Tasks

- *(ci)* Satisfy strict production safety clippy lints
- *(ci)* Fix clippy lints and rustfmt formatting
- *(ci)* Format workspace and update dtolnay/rust-toolchain v1 pin
- Fix JIT Boxed/Ref typing defaults, 21-arg calls, DecRef reachability, and frame window copy
- Phase 6: verify full workspace JIT coverage and fix generic/type inference regressions
- Revert "fix(runtime): infer TailCallDirect return type from declared return_type for native wrappers"
- Reapply "Fix tiered JIT dispatch overhead"
- Revert "Fix tiered JIT dispatch overhead"
- Fix tiered JIT dispatch overhead

### Performance

- *(jit)* Add rt_call_native_fast trampoline and keep small native wrappers interpreted in Tiered mode
- *(runtime)* Cache CallExtern resolution, stack-allocate FFI args, and reduce sync wakeups
- *(compiler)* Emit CallVirtualDirect, UCE, 1-arg call propagation, and LICM
- *(compiler)* Partition RegisterAllocator by RegClass and roll back call windows
- *(runtime)* Inline MT JIT IncRef/DecRef atomic CAS and 8-byte TLAB zeroing
- *(runtime)* Add lock-free JIT dispatch table and Tiered compile budget
- *(runtime)* Make small dealloc lock-free, refill TLABs from free list, and use O(log N) bins
- *(runtime)* Add ArrayPrimitive tag, MT acyclic filter, and pure-extern STW parking
- *(runtime)* Re-enable inline JIT TLAB fast path for AllocObject and AllocArray

### Testing

- *(compiler)* Assert E0311 error code for FunctionIdOverflow

## [3.8.0] - 2026-12-09

### Bug Fixes

- *(runtime)* Guard JIT IncRef/DecRef when multithreaded and track STW parked threads (#494)
- *(runtime)* Serialize STW cycle collection and sync safepoint wakeup (#493)
- *(compiler,runtime)* Preserve prelude symbols, CallExtern leaf extern methods, and JIT bool marshaling
- *(ci)* Collect nested dev-artifacts files with find before gh release upload

### Documentation

- *(emitter,ffi)* Document prelude exclusion, leaf CallExtern dispatch, and JIT bool marshaling

## [3.7.0] - 2026-12-08

### Bug Fixes

- *(jit,ci)* Yield in contended JIT spinlock, add Windows dev-release installer, and fix dev ref fetch
- *(sync)* Hold wait-edge continuously across write-lock wait slices and clear before CAS
- *(sync)* Harden join_thread deadlock retry and condvar test sync for Windows
- *(runtime,tests)* Deduplicate prelude sync classes in RuntimeContext and adjust relocation test padding

### Documentation

- *(jit,cicd)* Document slow-path spinlock helper and Windows dev-release installer
- *(release)* Satisfy GL-0013 trigger matrix for 3.6.0 sync
- *(sync)* Document R0033-R0034, sync_builtins, JIT sync lowering, and solix.sync

### Features

- *(solixlib)* Add Channel<T>, ThreadPool, Semaphore, Barrier, Once, OnceLock<T> and tests
- *(jit)* Inline Cranelift atomic IR, ref spin-lock, and Mutex fast paths
- *(runtime)* Implement Atomic<T>, RW Mutex<T>, ConditionVariable, and VmSyncWaitQueue
- *(sync)* Add R0033-R0034 error codes, generic native resolution, and prelude sync API

### Miscellaneous Tasks

- *(runtime)* Collapse nested if in join_thread

### Testing

- *(compilation)* Narrow extern DCE assertion from add to math::add
- *(solixlib)* Cover Channel()/size() and ThreadPool()/await_termination(timeout) & fix musl Send/Sync
- *(sync)* Add exhaustive parity/ARC/deadlock/poison/STW tests and fix multithreaded ARC

## [3.6.0] - 2026-12-08

### Bug Fixes

- *(ffi)* Update test_c_ffi.c for 28-field SolixVmContext with is_stop_requested
- *(ci)* Always install cross in release workflows and build host target in consumer tests
- *(runtime)* Pass full tag_and_ref word as decremented arg in jit_set_array_slow
- *(compiler)* Preserve generic args for extern AllocArray and expression span in inlined guard ternaries
- *(emitter)* Resolve external class vtable IDs for AllocArray in static linking
- *(runtime)* Preserve tag_and_ref word in jit_set_array_slow cycle candidate tracking
- *(runtime)* Track local_peak_delta in TLAB VirtualHeap telemetry (#479)
- *(binder)* Deduplicate prelude AST declarations only against external AST sources (#479)
- *(dap)* Preserve 'Solix Main Thread' display name for thread 1 (#479)
- *(runtime,compiler)* Resolve abort unwinding, STW cycle cleanup, and block ARC ownership (#479)

### Documentation

- *(ffi)* Note 28-field SolixVmContext layout check in c_sdk spec
- *(cicd)* Document unconditional cross install in dev_release spec
- *(runtime)* Note tag_and_ref cycle candidate invariant in slow_path_bridge
- *(compiler)* Document guard-return ternary span and generic extern AllocArray resolution
- *(emitter)* Document external AllocArray vtable resolution in static_linker.md
- Sync diagnostics, runtime specs, CLI docs, and multithreading guide (#479)

### Features

- *(raylib)* Add UploadMeshQuads binding and generator support
- *(toolchain,ffi,dap)* Add OS signal two-stage shutdown, CLI flags, FFI stop poll, and DAP threads (#479)
- *(runtime)* Add interpreter/JIT safepoints, two-stage abort, and Thread native builtins (#479)
- *(runtime)* Add ThreadManager, ThreadHandle, worker VM cloning, and thread-safe JIT (#479)
- *(runtime)* Add fixed-base SharedHeapBuffer, TLABs, and atomic ARC refcounts (#479)
- *(compiler,runtime)* Add Thread prelude, E0329 uncatchable check, and R0028-R0032 traps (#479)

### Miscellaneous Tasks

- *(deps)* Bump vscode-languageclient (#478)

### Style

- Apply cargo fmt and fix clippy::get_first (#479)

### Testing

- *(runtime)* Add R0028-R0032 coverage to test_runtime_trap_coverage (#479)
- *(compilation)* Increase constant pool padding in dual_mode_linking_tests for prelude Thread (#479)
- *(toolchain)* Add OS signal shutdown E2E tests and CLI multithreading flags (#479)

## [3.5.0] - 2026-12-07

### Bug Fixes

- *(binder)* Reject narrowing numeric arguments in NewInstance constructor resolution
- *(binder)* Update symbol_table symbol_type for top-level Declaration::Field in Pass 2
- *(vscode)* Declare taskDefinitions args property in package.json
- *(dap,vscode)* Canonicalize breakpoint paths for Windows 8.3 short paths and pass CodeActionKind.value
- *(dap,vscode)* Fix macOS canonical path matching, Windows documentLink workspace, and logpoint assertion
- *(ci)* Handle Windows virtual file URI in documentLink and increase macOS DAP event timeout
- *(ci)* Fix virtual workspace documentLink and non-Linux slxp consumer test guard
- *(jit)* Add CastCheck and int64/uint32/uint64 JIT translations, fix ARC unwind scopes and non-Linux LSP test guard
- Preserve ARC rethrow ownership in VM and add fallback solix stub for cross-OS oracle tests
- Resolve try/catch ARC, char[] sizing, enum overload, and raylib bindgen issues
- *(toolchain)* Check non-zero/false return value in solix test runner
- Align post-merge dependency wildcard resolution, lambda generic substitution, and C-unwind ABI
- *(toolchain)* Support legacy <name>-<profile>@<version> spec and .slxb folder cleanup on uninstall
- *(syntax,ffi)* Implement : this(...) delegation, unary/index/bitwise/inherited operators, and raylib TextJoin/Unload fixes (#472)
- *(generics)* Support cross-package HashMap/Optional/List::map, generic inheritance, and class bounds (fixes #471)
- *(jit)* Reload reg_base after try_invoke_jit (fixes #470)
- *(tests)* Align baseline tests and tuple/prelude edge cases with #453-#468
- *(toolchain,lsp)* Fix CLI bugs across run, test, new, build, compile, pkg, fmt, doc, and clean (closes #453)
- *(compiler,runtime)* Enforce compile-time cast invariants and LoadF64 AOT verifier bounds (#466)
- *(compiler,runtime)* Support full 10x10 numeric casts and automatic lossless widening (#464)
- *(compiler,runtime)* Support float32 unsuffixed literals, ModF64, and unary plus (#463)
- *(binder)* Deduce unbound generic return types from expected type in monomorphized calls (#461)
- *(compiler)* Implicitly chain zero-arg super() in explicit subclass constructors (#460)
- *(compiler)* Emit inline instance field initializers in explicit constructors (#462)
- *(compiler,runtime)* Resolve bare instance fields and unqualified statics without GetStaticGlobal (#459)
- *(ffi)* Avoid MSVC C4130 warning in SOLIX_EXPORT_NATIVE macro
- *(compiler)* Allow unexported package-private types on extern internal methods
- *(compiler,tests)* Fix generic ArrayCreation type tag and update cycle-collector/solixlib test assertions
- *(runtime,compiler)* Allow ForLoopI32 0x20 fill flag and extern private field types
- *(dap)* Fix evaluator precedence/indexing/strings, exception hooks, SetVariable, and Launch routing
- *(lsp,vscode)* Fix Ctrl+Click go-to-definition, cross-file rename/codelens/hierarchy, and VS Code extension bugs
- *(lsp)* Fix Quick Fixes (E0206/E0265/E0226/E0227/E0322/E0101/E0207) and cross-file diagnostics parity
- *(lsp)* Filter synthetic @-symbols, fix local/subclass/generic completions, and repair hover/sig/inlay/symbols/folding
- *(raylib)* Harden C-ABI marshalling, lifetime keepalives, and math/RAII bindings
- *(solixlib)* Fix native ABI unwinds, UTF-8/math/stream/process/json/collection bugs, and generic monomorphization
- *(ffi)* Fix ARC/WeakTracker/BlockTag/ArrayStoreMismatch, UB in resolve_vm, error string leak, and FFI bounds
- *(jit)* Fix Cranelift JIT crashes (SIGFPE, UAF, try/catch bypass) and interpreter divergences
- *(runtime)* Fix VM execution, ARC/cycle-collector UAFs, verifier bypasses, NaN-boxing, and sandbox mode
- *(compiler)* Fix inheritance checks, parser lookahead, binder soundness, and optimizer/common bugs
- *(compiler)* Enforce generic arity, deduce initializers, and fix external generics
- *(compiler)* Fix cross-package constructors, generic checks, and raylib defaults
- *(compiler)* Implement operator[] indexing and fix operator overloads

### Documentation

- *(binder)* Document Pass 2 SymbolEntry::symbol_type update for global fields

### Features

- *(runtime,compiler)* Make catchable VM traps unwind as Solix exceptions through try/catch (#467)
- *(compiler,solixlib)* Embed built-in exception prelude and deduplicate Exceptions.slx (#468)
- *(runtime,cli)* Format real type names and debug source locations on runtime errors (#465)

### Miscellaneous Tasks

- *(deps)* Update serde_json to 1.0.157 for RUSTSEC-2026-0650

### Style

- Rename single-letter closure params for min_ident_chars
- *(dap,lsp)* Satisfy clippy::min_ident_chars across DAP and LSP

### Testing

- *(solix-tests)* Extend Exception in FaultError for builtin prelude compliance
- *(compilation)* Account for injected builtin prelude AST in pipeline_tests
- *(compilation)* Update optimizer tests for builtin prelude Exception and constant-pool baseline
- *(compilation)* Measure ARC telemetry relative to constant-pool baseline in golden snapshots
- *(lsp,dap,vscode,ci)* Add IntelliSense/Quick-Fix oracle, 38/38 LSP & 21/21 DAP wire tests, Electron E2E & example canaries (closes #457)
- *(libraries,ci)* Execute library tests in CI, achieve 100% solixlib API coverage, add raylib headless & external .slxp suites (closes #456)
- *(solix-tests)* Add 4-way JIT/profile matrix, operator/feature E2E, and cross-package E2E suites (closes #455)
- *(diagnostics,runtime)* Achieve 100% E0xxx/R0xxx error-code coverage, remove mocks, and add CI gate (closes #454)
- *(runtime)* Import generic_pkg.Container in cross-binary generic test

## [3.4.1] - 2026-12-05

### Bug Fixes

- *(specs)* Replace single-letter identifiers in compilation error examples
- *(specs)* Resolve factual contradictions across architecture and specs
- *(docs)* Fix broken solixlib and guide code examples

### Continuous Integration

- *(ci)* Tune verify_docs.py structure gates and add regression tests

### Documentation

- *(docs)* Sync guidelines table and verification commands in CONTRIBUTING.md
- *(specs)* Standardize all 19 CLI command specs with flag tables and examples
- *(specs)* Add solixlib signatures, method tables, and collapse stubs
- *(specs)* Add lookup matrices and deduplicate integer primitives
- *(specs)* Add Mermaid DAGs, flag tables, and CLI examples across cicd specs
- *(specs)* Add diagrams, wire tables, examples, and overhaul compilation error catalogs
- *(specs)* Add C11 FFI/Rust embedding examples and matrices to runtime specs
- *(docs)* Calibrate GL-0005, GL-0010, GL-0012 and fix guideline drift
- *(guide)* Remove accidental duplicate 05_classes_and_oop.md
- *(guide)* Polish tutorials and enforce summary depth in verify_docs
- *(spec)* Rewrite all 32 cicd specs with multi-paragraph prose
- *(spec)* Rewrite all 76 solixlib specs with multi-paragraph prose
- *(spec)* Rewrite all 68 toolchain specs with multi-paragraph prose
- *(spec)* Rewrite all 40 runtime specs with multi-paragraph prose
- *(spec)* Rewrite all 68 compilation specs with multi-paragraph prose
- *(spec)* Rewrite all 91 language specs with multi-paragraph prose
- *(architecture)* Fix source links in toolchain monograph
- *(architecture)* Link follow-up spec rewrite
- *(architecture)* Write comprehensive domain architecture monographs
- *(guidelines)* Require multi-paragraph prose summaries and deep architecture monographs

### Miscellaneous Tasks

- *(deps)* Bump @types/node (#416)
- *(deps)* Bump clap from 4.6.9 to 4.6.10 in the clap group (#415)

## [3.4.0] - 2026-12-03

### Bug Fixes

- *(ci)* Fix dependabot auto-merge, grouping, doc_sync_check, and BEHIND rebases
- *(ci)* Post sticky benchmark comment directly on same-repo PRs

### Continuous Integration

- *(deps)* Bump zizmor-action, codeql-action, and vscode-languageclient

### Documentation

- *(guide)* Rewrite streamlined guides, root README, and fix relative link depths
- *(spec)* Author unified CICD workflows, gates, benchmarks, and publishing specs
- *(spec)* Author unified solixlib standard library specifications
- *(spec)* Author unified toolchain CLI, store, tools, and services specs
- *(spec)* Author unified runtime VM architecture specifications
- *(spec)* Author unified compilation architecture specifications
- *(spec)* Author unified language architecture specifications
- *(architecture)* Add root hub, architecture overviews, and spec index
- *(guidelines)* Establish common standard, 6 architecture rulesets, and audit protocol

### Features

- *(deps)* Upgrade cranelift workspace crates to 0.138.0
- *(ci)* Add UTC timestamp and merge title to dev release notes

### Miscellaneous Tasks

- *(docs)* Update doc gates, wiki HTML builder, LSP URLs, and remove docs_legacy
- *(docs)* Temporarily move legacy docs to docs_legacy for overhaul

## [3.3.0] - 2026-12-03

### Bug Fixes

- *(runtime,lsp,dap)* Topological @init order, 16-bit array/JIT fixes, visibility/dep LSP parity, and DAP launch/breakpoints
- *(compilation)* Remap Span.id in SLXAST01, harden StaticLinker/ast_dce/E0328, and mangle catch symbols
- *(common,toolchain)* Preserve :public visibility, harden cache/solver/spec parsing, and forward CLI flags
- *(compiler)* Qualify public re-exports in api_header and isolate StaticLinker classes by SHA-256
- *(dap,common)* Infer package metadata in DAP launches and align DAP RPC test
- *(runtime,toolchain)* Resolve qualified native symbols and standalone root packages
- *(dbg)* Load .slxp packages, force JitMode::Off, and relax debug_symbols gate
- *(compiler)* Reject non-side-effecting expression statements
- *(raylib)* Mutate nested struct fields in-place in writeback helpers to eliminate memory leak (#373)

### Continuous Integration

- *(deps)* Align setup-node version comment with v7.1.0 commit

### Documentation

- Synchronize guides, specs, wiki, guidelines, and README with audit findings
- Document dependency visibility, visible package dictionary, and error codes
- Specify content-addressed symbols, root ownership, and E0326
- Document target kind, AST DCE, StaticLinker tree-shaking, info/list columns, and E0325
- *(specs)* Document slim .slxp archive layout and minimal packaged manifest
- *(specs)* Document optimization-level profile defaults, SLXB v1.1, and per-function JitMode
- *(docs)* Clarify R0008 EntryPointNotFound without script fallback
- *(specs)* Document top-level declaration grammar and R0008 enforcement
- *(docs)* Document DAP .slxp loading and interpreter mode
- *(docs)* Clarify exact semver tag comments for pinned actions
- *(specs)* Document E0324 invalid expression statement and emitter guard

### Features

- Implement dependency visibility, visible dictionary, and multi-version cohabitation
- *(runtime)* Content-addressed SHA-256 module namespacing, --no-verify aliases, and binary-scoped vtable lookup
- *(compilation)* Root-package ownership E0326, @-prefixed synthetic symbols, and content-addressed extern mangling
- *(common)* Cache single-pass content_sha256 and add canonical @/hash symbol helpers
- *(toolchain)* Wire --kind, --embed-ast, --strip-dead-code, info/list kind display, and lib manifests
- *(compilation)* Add AST DCE, entrypoint guardrails, E0325 check, and demand-driven StaticLinker
- *(common)* Add TargetKind enum, SLXB flags, and derived profile defaults
- *(toolchain)* Emit minimal packaged manifest and single binaries.slxb in .slxp archives
- *(toolchain)* Wire --jit, --disasm, and slim manifest templates
- *(runtime)* Dispatch per-function JitMode with optional global VM override
- *(compiler)* Wire JitMode stamping and debug symbol stripping into compilation
- *(common)* Add JitMode, SLXB v1.1 per-function encoding, and opt-level profile defaults
- *(runtime)* Enforce EntryPointNotFound when no entrypoint exists
- *(compiler)* Remove root_statements and reject loose top-level statements

### Miscellaneous Tasks

- *(test)* Satisfy clippy::cloned-ref-to-slice-refs in stress test
- *(test)* Satisfy clippy::manual_contains in dependency_phase_tests
- *(deps)* Update yanked pin-project-lite to v0.2.19
- *(deps)* Bump toml from 1.2.1+spec-1.1.0 to 1.2.2+spec-1.1.0 (#382)
- *(deps)* Bump zip from 9.7.0 to 9.8.2 (#387)
- *(deps)* Bump anyhow from 1.0.104 to 1.0.105 (#376)
- *(deps)* Bump smallvec from 1.16.4 to 1.16.6 (#385)
- *(deps)* Bump clap from 4.6.7 to 4.6.9 (#377)

### Style

- Apply rustfmt across #391 changes

### Testing

- Add positive and negative tests for dependency visibility and cohabitation
- Add exhaustive positive and negative tests for content-addressed symbols
- Add exhaustive positive and negative tests for target kind, AST DCE, E0310, E0325, and StaticLinker
- *(toolchain)* Verify slim .slxp archive entries and single-profile non-release packaging
- *(toolchain)* Add opt-level profile, SLXB 1.1 JitMode, and mixed-profile JIT tests
- *(compiler)* Add top-level statement rejection and R0008 entrypoint tests
- *(dbg)* Test .slxp launch, non-debug-profile breakpoints, and invalid targets
- *(compiler)* Add positive and negative E0324 expression statement tests

## [3.2.0] - 2026-11-28

### Bug Fixes

- *(jit)* Add --jit to command wiki and guard untyped JIT regs (#362)
- *(vscode)* Use shell-aware terminal command chaining for PowerShell, cmd, and POSIX (#323) (#330)
- *(toolchain,common)* Align solix add version constraints and stale cwd diagnostics (#326) (#329)
- *(compiler)* Relocate constant pool indices for f64 immediate opcodes in StaticLinker (#327) (#328)

### Documentation

- *(guide)* Add in-memory compilation and runtime embedding guide for Rust (#368)
- *(docs)* Comprehensive documentation audit and drift fixes (#339)

### Features

- *(ci)* Implement staged selective pipeline, auto-recompilation recovery, and benchmark modernization (#370)
- *(jit)* Cranelift JIT MVP (#353) (#360)
- *(raylib)* Emit typedef aliases and add rlgl/raymath API bindings (#324, #325) (#331)

### Performance

- *(jit)* Hoist heap_ptr and cache per-block non-null/heap_base checks (#367)
- *(jit)* Inline monomorphic vtable guard and native indirect dispatch (#357) (#366)
- *(jit)* Inline IncRef/DecRef ARC fast-path in Cranelift IR (#355) (#365)
- *(jit)* CFG-aware multi-type VarTable, const-pool inlining, fast ModI32Imm/EqString, and self-tail-call loops (#364)
- *(jit)* Stabilize JIT opcode coverage, inline GetArray/SetArray, and fix cycle collector/trap offset (#363)
- *(jit)* Inline AllocObject and AllocArray bump allocation (#354) (#361)
- *(bench)* Scale up all 16 benchmark workloads for steady-state JIT benchmarking (#352) (#359)
- *(compiler)* Lazy SLXAST01 AST deserialization, parallel Lexer/Parser, and FxHashMap (#341) (#351)
- *(runtime)* Elide redundant bump zero-fills and replace BTreeSet in FreeListManager (Part of #343) (#350)
- *(runtime,compiler,toolchain)* Fix dev benchmark regressions (remove mimalloc, revert const_pool_ptr, gate rayon) (#349)
- *(compiler,common)* Fast-path dependency cache, manifest-only decoding, and static-mode hash skipping (#332) (#335)
- *(compiler)* Parallelize bytecode optimizer and prune wildcard dependency ASTs (#336)
- *(toolchain)* Fast Stored .slxp for debug/test, mimalloc allocator, and fast manifest lookup (#337)
- *(compiler)* Use SmallVec, buffer reuse, and register bitsets in bytecode optimizer (#345)
- *(common)* Add sidecar metadata cache for .slxp extract_and_load (#346)
- *(runtime)* Cache const_pool_ptr and use flat inline-cache slots in VM dispatch (#347)

## [3.1.1] - 2026-11-27

### Bug Fixes

- *(runtime,compiler)* Enforce parameter-signature & arity matching for CALL_EXTERN overload resolution (#320) (#321)

## [3.1.0] - 2026-11-27

### Bug Fixes

- *(vscode,lsp,dap)* Dynamic manifest profiles, v3 compatibility, formatter/hints/evaluator fixes, and v3 snippets (#316)
- *(lsp)* Enforce cached-dep import parity, filter enum completions, and expand quick fixes (#315)
- *(solixlib, raylib, compiler)* Harden stdlib net/json/collections, overload resolution, and Raylib OOP ergonomics (#314)
- *(ffi,stdlib)* Harden C-unwind FFI ABI, Raylib bindgen, and solixlib_native safety (#313)
- *(runtime,compiler)* VM/ARC hardening, weak generation checks, and compiler edge-case safety (#292, #300) (#312)
- *(optimizer,runtime,common)* CFG escape analysis, checked relocations, strict SLXB codecs & AOT verifier bounds (#290, #291) (#311)
- Harden lexer/escape validation, AST inliner & call normalization, parser sync & call recovery perf (#289, #303, #306) (#310)
- Resolve diagnostics & docs parity (#295, #298) with CI pipeline optimization (#283, #284, #286) (#308)

### Features

- *(bench)* Precompile Lua with luac, streamline cross-language & self-comparison tables, scale workloads, and render host telemetry (#318)
- *(cli,lsp,dap)* Fix fmt/dap/rename gaps, pure-Solix scaffolding, cwd run, and check/test/init/add (#288, #301, #305) (#317)

## [3.0.1] - 2026-11-26

### Bug Fixes

- *(release)* Limit pre-publish cargo package dry-run to leaf crates (#279) (#281)
- *(release)* Sync solix-ffi version and verify pre-promotion crate parity (#279) (#280)

## [3.0.0] - 2026-11-26

### Bug Fixes

- *(tests)* Handle windows-msvc host triple in multi-platform resolution test
- *(release)* Split macOS Xcode and Docker Linux/Windows bundled builds
- *(toolchain)* Resolve default solix dependency from bundled manifest
- *(manifest)* Provide line, column, and contextual diagnostics for manifest parse errors (#247) (#268)
- *(templates)* Migrate project templates and examples to clean manifest.yaml (#246) (#267)
- *(vscode)* Synchronize extension versioning and honor force flag (#264) (#265)

### Features

- *(toolchain)* Containerize apple darwin cross-compilation everywhere (#276) (#277)
- *(toolchain)* Mandate docker cross-compilation for native library builds (#253, #251) (#271)
- *(bench)* Add java runtime and compiler to cross-language benchmark suite (#245) (#270)
- *(compiler)* Improve parser recovery, vscode discovery, and conditional checksums (#248, #249, #250) (#269)
- *(toolchain)* Scaffold clean manifest with default solix dependency (#244) (#266)

### Refactoring

- *(raylib)* Emit root pascalcase functions and use solix-ffi (#272) (#273)

## [2.0.1] - 2026-11-25

### Bug Fixes

- *(tests)* Synchronize C-FFI header version assertions dynamically with package version (#262)
- *(compiler)* Resolve eleventh-sweep binder, LSP, DAP, VM, fmt, and stdlib edge cases (#251-#260) (#261)

## [2.0.0] - 2026-11-24

### Bug Fixes

- *(release)* Synchronize post-bump bundled library build and dynamic test assertion (#242)
- *(ci)* Fix dev release workflow binary targets and actionlint shellcheck warnings (#241)
- *(compiler)* Resolve tenth-sweep binder, LSP, DAP, VM, and stdlib edge cases (#229-#234) (#235)
- *(compiler)* Resolve ninth-sweep binder, LSP, VM, and stdlib edge cases (#223-#227) (#228)
- *(compiler)* Resolve eighth-sweep verifier, binder, DAP, and stdlib edge cases (#217-#221) (#222)
- *(compiler)* Resolve seventh-sweep verifier, binder, toolchain, DAP, and stdlib edge cases (#210-#215) (#216)
- *(compiler)* Resolve sixth-sweep verifier, binder, FFI, and stdlib edge cases (#203-#207) (#209)
- *(compiler)* Resolve fifth-sweep OOP, verifier, cycle collector, and stdlib edge cases (#194-#201) (#202)
- *(compiler)* Resolve fourth-sweep memory safety, arithmetic, and parser edge cases (#183-#192) (#193)
- *(compiler)* Resolve third-sweep compiler, runtime, and stdlib edge cases (#171-#180) (#181)
- *(compiler)* Resolve second-sweep architectural and safety edge cases (#170)
- *(compiler)* Resolve control flow, finally scoping, and lambda inference bugs (#160)

### Features

- *(ci)* Implement independent versioning, VS Code compatibility, PR telemetry, and dev releases (#236-#239) (#240)
- *(ci)* Synchronize PR discussion comments and labels for external forks (#182)
- *(toolchain)* Unify native platforms, eliminate lib/ directory, and add pre-compiled library verification (#151)

### Miscellaneous Tasks

- *(deps)* Bump @vscode/vsce from 4.1.0 to 4.1.1 in /editors/vscode (#208)

## [1.9.0] - 2026-11-22

### Features

- *(toolchain)* Platform compatibility visibility and universal release target alignment (#144) (#145)

## [1.8.0] - 2026-11-22

### Bug Fixes

- *(doom)* Add working directory fallback for asset loading (#141)
- *(doom)* Resolve player elevation, authentic sector floors/ceilings, and hitscan damage (#140)
- *(build)* Isolate container cache directories and constrain raylib native platforms (#133)

### Features

- *(doom)* Authentic Doom 1 asset pipeline, textured 3D rendering & natural controls (#139)
- *(examples)* Implement modern 3d retro doom fps showcase game (#137)
- *(examples)* Implement modern modular arcade space invaders showcase game with audio (#135)

### Miscellaneous Tasks

- *(examples)* Remove doom showcase game and retain compiler reachability fix (#142)

## [1.7.0] - 2026-11-20

### Bug Fixes

- *(build)* Isolate cross-compilation toolchain and prevent host header leaks in raylib zigbuild (#118)
- *(toolchain)* Resolve Windows executable resolution and .cmd spawning error 193 (#116)
- *(toolchain)* Fix pure-solix package cache check, uninstall prefix collision, and doc HTML escaping
- *(parser)* Reject trailing characters in escaped char literals (closes #101)
- *(lexer)* Enforce strict newlines, trailing decimal floats, and reject leading zeros (closes #100)
- *(runtime)* Allow clippy::expect_used on backward-compatible VirtualMachine::new constructor
- *(runtime)* Propagate string allocation and memory-write errors during vm init (closes #99)
- *(optimizer)* Disambiguate ast inliner methods across namespaces (closes #98)
- *(binder)* Isolate monomorphizer cache and fix namespaced constructor resolution
- *(binder)* Ensure root package hierarchy access in symbol resolution
- *(binder)* Prevent generic class cache collisions across namespaces in monomorphizer

### Documentation

- Migrate to .slxp package format and synchronize specifications (#94, #96)
- *(pipeline)* Document namespaced class extraction and collapse clippy conditions

### Features

- *(bench)* Modernize benchmark suite with pre-compilation, hardware telemetry & iteration controls (#120)
- *(build)* Support containerized cross-compilation for native modules via cross and dockcross (#122)
- *(toolchain)* Default new project template release profile to platforms: all (#117)
- *(optimizer)* Wire 0xE0-0xED superinstruction peephole fusion passes (#93) (#113)
- *(vm)* Implement Category 2 & 3 superinstructions 0xE6..=0xED (fixes #92)
- *(vm)* Implement Category 1 superinstructions 0xE0..=0xE5 (fixes #91)
- *(cli)* Restructure CLI subcommands, add export, and retire reinstall (fixes #89, #90)
- *(package)* Modernize container format to .slxp and enforce strict native loader filtering (#87, #88) (#109)

### Performance

- *(vm)* Eliminate frame lookup overhead in fast dispatch and optimize polymorphic virtual calls (#121)

### Testing

- *(ci)* Implement end-to-end multi-platform command lifecycle pipeline & maintenance mandate (#119) (#129)
- *(bench)* Make test_solix_bench_telemetry_and_scaling_flags hermetic with mock binary
- *(toolchain)* Specify host platform for CalcCpp native module in test (#117)
- Strengthen test coverage across register bounds, escape analysis, and ARC paths (#102)

## [1.6.3] - 2026-11-19

### Build System

- *(manifests)* Target all desktop platforms in release profiles (#85)

## [1.6.2] - 2026-11-19

### Bug Fixes

- *(build,install)* Fix YAML merge corruption, embed universal libs, validate dep platforms & auto-override defaults (#83)

## [1.6.1] - 2026-11-19

### Bug Fixes

- *(release)* Skip incompatible host install during cross-target library staging

### Documentation

- *(ffi)* Note SDK 1.6.0+ scope in native_interop spec

## [1.6.0] - 2026-11-19

### Bug Fixes

- *(optimizer)* Preserve node_types across AST inliner hygienic renaming (#67)

### Build System

- *(packages)* Ship release-only bundled default libraries

### Continuous Integration

- Fix pre-tag FFI git tag in release verification and LSP RPC shutdown race (#78)
- *(coverage)* Fix SC2155 shellcheck warning on SOLIX_BIN export
- *(governance)* Enforce PR-only dev merges, skip CI on sync-dev, auto-merge passing dependabot PRs

### Documentation

- Add FFI SDK wiki, manifest.yaml wiki, new native docs, and build guide (#77)
- *(specs)* Deduplicate docs hierarchy, add .slxasm guide, upgrade wiki tree sidebar
- *(release,lsp)* Remove invalid external URLs, broken Homebrew instructions, and duplicate changelog header (#41)

### Features

- *(cli)* Add pure-Rust solix new and solix new native for C/C++/Rust (#75)
- *(build)* Migrate to declarative manifest.yaml and pure-Rust native builder (#69) (#74)
- *(ffi)* Create top-level ffi/ (ffi/rust + ffi/c CMake SDK) with release train integration (#73)
- *(toolchain)* Enforce release platform constraints, supported_platforms check, and pre-flight verification

### Miscellaneous Tasks

- *(vscode)* Isolate build artifacts and add 3-layer headless test suite
- *(deps)* Bump @types/vscode in /editors/vscode

### Performance

- *(vm,toolchain)* Pre-decode scalar loops, zip-compress wiki pack, fix strict clippy and doc sync
- *(toolchain)* Deduplicate unqualified native libs when target-qualified lib exists in .slxarc (#42)
- *(runtime,optimizer)* Add load-time scalar loop flag, unboxed i32 loop executor, and post-LICM mask fusion (#43)
- *(vm)* Add scalar ForLoopI32 executor, self-tail-call fast path, inline Null EqRef/NeqRef, and inline string compare (#43)
- *(optimizer)* Hybrid accumulator loop for binary self-recursion, extend AddBandI32 fusion, and refine ARC alias elision (#43)
- *(toolchain,compiler)* Pack embedded assets into target-filtered blobs and fast-path solix run compilation (#42, #43)

### Refactoring

- *(ci)* Organize scripts and add unified benchmark cli and pr automation

### Testing

- *(ffi)* Add dual-backend example showcase, FFI matrix suite runner, and CI gate (#76)
- *(qa)* Add differential proptest fuzzing, golden .slxasm snapshots, corruption fuzzers, ARC torture & coverage gate

## [1.5.1] - 2026-11-18

### Bug Fixes

- *(ci,docs)* Filter .sha256 files when downloading previous release archive
- *(ci,docs)* Stage cached bundled libs before release post-bump tests
- *(ci)* Suppress informational trusted-publishing zizmor notice until crates.io OIDC setup
- *(ci)* Satisfy CodeQL cache-poisoning and shellcheck checks in release.yml
- *(benchmarks,release)* Eliminate CI host variance in release comparisons and remove all emojis

### Miscellaneous Tasks

- Ci,chore(workflows): add caching, same-host benchmarks, single release workflow & clean Actions UI
- Docs,chore: relocate guidelines, remove archived docs/benchmarks, document solix wiki
- *(deps)* Bump dashmap from 5.5.3 to 6.2.1

### Refactoring

- *(scripts,governance)* Simplify sensitive notice, strip emojis, fix Cargo.toml trigger

## [1.3.1] - 2026-11-17

### VM Optimization, Bytecode Superinstructions & CI/CD Release Automation
* **Cross-Crate Opcode Inlining & Peephole Optimization (MS-059):**
  * Enabled cross-crate inlining for instruction extractors and dispatch helpers, outlined cold opcodes to shrink the fast interpreter frame, and introduced frame-window slicing optimizations.
  * Preserved reference registers cleanly across throwing operations in the emitter.
* **Compact Trap ABI, NaN-Boxed Value Access & Production Hardening (MS-060):**
  * Compacted `CallFrame` to 32 bytes, eliminated `RuntimeError` trap stack slots, and added single-entry bottom-tested loop rotation, copy propagation, call-loop hoisting, and `MulI32Imm` / `ModI32Imm` superinstructions.
  * Eliminated production `unwrap`, `expect`, `panic`, and `unreachable` calls across non-test workspace crates and standardized identifier hygiene (`GL-0011`).
* **Superinstructions, Zero-Spill Dispatch, Typed Arrays & Local CSE (MS-061):**
  * Packed typed `Bool`/`I32` arrays, added `ForLoopI32`, `AddBandI32`, `JumpIfI32Imm`, `FLAG_MOVE` ARC store fusion, tail-call / mul-add / array-fill superinstructions, EBB CSE, leaf-call inlining, and cached frame instruction pointers.
  * Published historical Milestone 061 benchmark baselines.
* **Cross-Platform CI/CD Overhaul, Hermetic Tests & Release Automation (MS-062):**
  * Consolidated CI/CD into two workflows (`ci.yml` + tag-triggered `release.yml`), removed standalone `release-plz.yml`, fixed `release-plz` authentication with `RELEASE_TOKEN`, enabled ordered crates.io publishing without `continue-on-error` masking, and removed duplicate `|| true` publishing steps.
  * Made `solix-lsp` breakout tests hermetic across Linux, macOS, and Windows, normalized Windows verbatim (`\\?\`) paths and UTF-8 benchmark streams, linked required macOS Apple frameworks for `raylib`, added ABI-aware host checksum matching (`msvc` vs `gnu`), and built host-native bundled `.slxarc` archives per release target.
  * Fixed `doc_sync_check.py` `TRIGGER_MATRIX` + `--base` CI diff gating and eliminated all workspace Cargo manifest warnings.

---

## [1.3.0] - 2026-11-16

### Dynamic Release Benchmarking, Cycle Collection, Expanded Switch & Standard Library
* **Universal Target Syntax & Documentation Generator (MS-053):**
  * Modernized package and target reference format to `<name>[:<profile>][@<version>]` across all CLI commands (`run`, `install`, `uninstall`, `info`).
  * Removed runtime `--test` and execution flags in favor of compile-time profile target artifacts (e.g. `build/test/project.slxarc`).
  * Added compile-time and runtime entrypoint validation rejecting non-existent entrypoints with actionable diagnostics (`[E0310]`).
  * Implemented built-in `solix doc` documentation generator producing responsive HTML/CSS API documentation trees with full markdown parsing.
  * Enhanced Language Server Protocol (`solix lsp`) and VS Code extension to present full markdown documentation across hover hints and IntelliSense proposals.
* **Expanded Pattern Matching & Equality Operators (MS-054):**
  * Expanded `switch` statements to support all primitive types (`int32`, `int64`, `float64`, `string`, `bool`).
  * Added direct support for enum discriminants and qualified variant cases (`case Enum::Variant:` and `case Variant:`).
  * Added class instance dispatch via `==` and `!=` operator overloading (`[E0320]`).
  * Introduced tuple pattern matching and type-testing expressions via `instanceof`.
* **Flow-Sensitive Escape Analysis, SRA & ARC Elision (MS-055):**
  * Implemented static inter-procedural flow-sensitive escape analysis discovering variable lifecycle boundaries.
  * Added Call Frame Stack Inlining (Scalar Replacement of Aggregates) with threshold sizing for non-escaping structures.
  * Implemented automatic reference count (ARC) increment and decrement elision for variables guaranteed not to escape local function scopes.
* **Standard Library Expansion, C++ `std::format` & VM Telemetry (MS-056):**
  * Introduced C++ `std::format`-style formatting engine in `solixlib` supporting positional indices, hex, octal, binary, floating-point precision, fill, and text alignment (`[E0331]`).
  * Added standard library modules: `solix.json` (`JsonValue`, `[E0332]`), `solix.net` (`TcpListener`, `TcpStream`, `UdpSocket`, `HttpClient`, `[E0333]`), and `solix.compress` (`Gzip`, `Zlib`, `Deflate`, `[E0334]`).
  * Implemented 56 VM telemetry metric queries in `solix.system.Vm` and `VmMetrics`.
  * Added `mount://` virtual filesystem redirection routing read-only IO directly into packaged `.slxpac` container zip resources (`[E0330]`).
* **Bacon-Rajan (2001) ARC Cycle Collector & Zero-Cost Opt-Out (MS-057):**
  * Implemented the Bacon & Rajan (2001) four-color cycle collection state machine (`Black`, `Gray`, `White`, `Purple`) in VM heap memory.
  * Added 3-phase trial deletion (`mark_gray`, `scan`, `collect_white`) collecting circular self-referential and multi-node reference graphs.
  * Added zero-cost runtime opt-out flag `--cycle-collector <on|off>`.
  * Configured configurable collection thresholds (`--cycle-threshold <N>`, `[E0341]`) and bounded microsecond budgets (`--cycle-budget-us <N>`, `[W0340]`).
* **Dynamic Release Benchmarking & CI/CD Performance Gates (MS-058):**
  * Replaced static baseline files with a dynamic release-to-release benchmarking pipeline.
  * Added `benchmarks/compare_releases.py` calculating geometric mean speedups, execution deltas, and RSS memory differences against preceding release assets.
  * Automated generation and injection of GitHub Flavored Markdown comparison tables into release notes.
  * Added mandatory `python3 benchmarks/runner.py --verify` correctness gate in `.github/workflows/ci.yml`.

---

## [1.2.0] - 2026-11-16

### Unified Configuration Manifest Schema, Profile-Scoped Sources & Automated CI/CD
* **Unified Project Manifest Architecture:**
  * Replaced legacy fragmented sections (`[info]`, `[entrypoints]`, `[build]`, `[profile.<name>]`, and root `[dependencies]`) with a modern, clean `[configuration]` and `[profiles]` schema.
  * Made `[profiles.release]` the only mandatory profile; any profile omitting `inherits` defaults to `release` as its parent automatically.
  * Introduced profile-scoped `sources` discovery, allowing profiles (e.g. `test`) to accumulate inherited source paths and append test directories preserving discovery order.
  * Introduced profile-scoped `dependencies` with table notation (`solix = { version = "2.0.0", profile = "release" }`), supporting hierarchical dependency inheritance and override.
* **Scaffolding & Native Extension Modernization:**
  * Modernized `solix new` and `solix_scaffold.py` to generate `release`, `debug`, and `test` profiles pre-configured.
  * Updated `--native` scaffolding to automatically provision a Rust bridge library in `natives/` configured with a dependency on `solix-ffi` (v1.2.0).
* **Toolchain & Compiler Hardening:**
  * Enhanced module solver profile-qualified resolution and authenticated extraction cache validation.
  * Hardened profile inheritance resolution with cycle detection, profile validation, and descriptive diagnostics.
  * Upgraded first-party standard library (`solixlib`), graphics library (`raylib`), and game examples (`breakout`) to modern schema.
* **Automated Crates.io CI/CD Pipeline:**
  * Configured GitHub Actions release workflows to automatically publish public library crates (`solix-ffi`, `solix-common`, `solix-runtime`, `solix-compilation`) using `CARGO_REGISTRY_TOKEN`.

---

## [1.1.3] - 2026-11-15

### Visual Studio Code Tooling, Compiler Diagnostic Parity & Language Intelligence
* **LSP Autocompletion with Signature Label Details:**
  * Enabled LSP 3.17 `CompletionItemLabelDetails` in code completion (`textDocument/completion`), presenting complete parameter signatures (e.g. `(Rectangle rec, float32 roundness, int32 segments, Color color)`) and return types (`void`, `int32`) on method proposals.
* **Resilient Live Signature Help During Active Typing:**
  * Implemented backward lexical invocation analysis (`find_enclosing_call_lexical`) to resolve active callee signatures, parameter names, and argument indices even when unclosed parentheses (`(`) prevent AST statement creation.
  * Preserved semantic snapshot symbol tables across intermediate typing states containing syntax errors, preventing inlay hint and signature help drops.
* **Semantic Token Highlight Resilience & Coordinate Precision:**
  * Resolved mid-word character fragment coloring during syntax errors by prioritizing call invocation syntax (`ident(` and `::ident(`) in lexical classification over PascalCase class heuristics.
  * Sanitized carriage return (`\r`) handling in UTF-16 column positioning, guaranteeing consistent visual column alignment across Linux, macOS, and Windows CRLF documents.
* **Compiler Diagnostic & Package Import Parity:**
  * Enforced strict package boundary validation in compiler Pass 1 and LSP background analysis: wildcard imports targeting undeclared external packages (such as `solix.*` or `raylib.*`) consistently emit `CannotResolveImport` (`E0232`), reserving automatic package resolution strictly to standard library modules (`std::*`) and built-in intrinsics (`blt::*`).
* **Visual Studio Code Disassembly & Build Tooling:**
  * Added one-click **Inspect 64-bit VM Disassembly** action bar button providing interactive disassembly viewing directly in the editor with custom syntax highlighting.
  * Added top action bar **Solix Build** button to execute project builds in an integrated terminal.
  * Added upward `manifest.toml` directory discovery to `solix compile`, allowing compilation of nested source files with dependency resolution without requiring manual `--deps` flags.
* **Compiler & Optimizer Remediation:**
  * Eliminated unsound loop-invariant code motion hoisting expressions across conditional blocks, preventing corrupt bytecode branch offsets.
  * Preserved formal parameter names across all compilation passes on `SymbolEntry`, exposing true declared parameter names in inlay hints and hover tooltips.

---

## [1.1.0] - 2026-11-15

### Multi-Platform Release Distribution & Universal Compatibility
* **Universal Multi-Platform Support Across All Systems & Linux Distributions:**
  * **Windows 64-bit (`x86_64-pc-windows-msvc`):** Native Windows executable (`solix.exe`), distribution archive (`.zip`), and automated PowerShell installer (`solix-toolchain-installer.ps1`).
  * **macOS Apple Silicon (`aarch64-apple-darwin`):** Native release archive for M1/M2/M3/M4 Macs.
  * **macOS Intel (`x86_64-apple-darwin`):** Native release archive for Intel Macs.
  * **Universal Linux Statically Linked (`x86_64-unknown-linux-musl`):** 100% statically linked binary with zero glibc dependency, running on all Linux distributions including Alpine Linux, Void Linux, Ubuntu 16.04–24.04, Debian 10–12, CentOS/RHEL/Rocky/AlmaLinux, Arch Linux, Fedora, openSUSE, and NixOS.
  * **Linux x86_64 GNU (`x86_64-unknown-linux-gnu`):** Standard GNU glibc distribution archive.
  * **Linux ARM64 GNU (`aarch64-unknown-linux-gnu`):** Native Linux ARM64 binary for Raspberry Pi 4/5, AWS Graviton, and ARM-based servers.
* **Release Artifacts & Installers:**
  * Universal Unix shell script installer (`solix-toolchain-installer.sh`) supporting macOS and Linux auto-detection.
  * Windows PowerShell installer (`solix-toolchain-installer.ps1`).
  * Homebrew formula (`solix-toolchain.rb`).
  * Direct standalone bundled first-party packages (`raylib.slxarc`, `solix.slxarc`).
  * SHA-256 checksum manifests (`sha256.sum`).

---

## [1.0.0] - 2026-12-01

### Summary
Initial production release of the **Solix Programming Language (v1.0.0)**. Solix is a high-performance, statically-typed, modern systems and application programming language combining expressive object-oriented and functional ergonomics with a 64-bit register-based virtual machine, deterministic automatic reference counting (ARC), a hermetic multi-profile package manager, generic two-pass C-API FFI bindings, and production-grade IDE tooling.

---

### Compiler & Language (`solix-compilation`)
* **Multi-Pass Compilation Pipeline:**
  * **Lexer (`phases/lexing`):** High-throughput UTF-8 token stream generation with rich span tracking and precise error diagnostics.
  * **Parser (`phases/parsing`):** Full 108-token LL(k) recursive-descent grammar parser supporting classes, interfaces, generic templates, operator overloads, destructors, closures, pattern matching, and exceptions.
  * **4-Pass Semantic Binder (`phases/binder`):**
    * *Pass 1 (Symbol Declaration):* Registers packages, classes, interfaces, functions, methods, fields, and type aliases.
    * *Pass 2 (Type Hierarchy):* Resolves inheritance, implements interface dispatch tables, assigns deterministic layout offsets, and generates virtual method tables (VMT).
    * *Pass 3 (Type Checking):* Enforces static typing, generic instantiation, visibility rules, and operator contracts.
    * *Pass 4 (Semantic Validation):* Validates definite assignment, control-flow reachability, ARC borrow semantics, and exception dispatch.
* **Context-Typed Numeric Literal Coercion & Safe Widening:**
  * Numeric literals (`42`, `-1`, `3.14`) seamlessly adapt to target context types (`uint8`, `int16`, `int32`, `int64`, `float32`, `float64`) without requiring verbose manual casts when safe within value bounds.
  * Implemented safe widening conversions (`int8` $\to$ `int16` $\to$ `int32` $\to$ `int64`, `float32` $\to$ `float64`), while preserving strict type safety against lossy truncations.
* **Optimization & Verification:**
  * **AST Inliner (`AstInlinerPhase`):** Inline small static and instance methods with configurable heuristic thresholds (`--inline-threshold <THRESHOLD>`).
  * **Bytecode Verifier & Emitter (`phases/emitter`):** Generates optimized register bytecode instructions with automated register windowing, frame layout allocation, and pre-execution safety validation.

---

### Runtime & Virtual Machine (`solix-runtime`)
* **64-bit Register VM:**
  * Efficient NaN-boxed and direct 64-bit register representation (`Value::I64`, `Value::F64`, `Value::Ref`, `Value::Bool`).
  * Direct opcode dispatch loop with instruction quickening, branch prediction hints, and call frame windowing.
* **Deterministic ARC & Memory Architecture:**
  * Dual-partition virtual heap featuring a static partition for global symbols and an aligned dynamic partition for object payloads.
  * Plain-Old-Data (POD) fast-path deallocation bypassing destructor dispatch for leaf structures.
  * Intrusive O(1) quick-lists for allocations up to 256 bytes, backed by a coalescing free-list manager with zero heap fragmentation.
* **FFI & Native Extension Bridge:**
  * Zero-marshaling C-ABI FFI bridge (`natives/`) allowing Solix bytecode to invoke host native functions (`libloading`) across Linux (`.so`), macOS (`.dylib`), and Windows (`.dll`).
  * Bi-directional handle resolution with generational protection and automatic struct field read/write bindings.

---

### Package Manager & Build System (`solix-toolchain`)
* **Profile-Aware Package Store:**
  * Store directory structure isolates packages by profile and version: `~/.solix/packages/<name>-<profile>@<version>/`.
  * Support for `debug`, `release`, and `test` profiles with automatic profile fallback (`release` $\to$ `debug`).
* **Package Archive Container (`.slxarc`):**
  * Hermetic distribution archives combining executable bytecode container (`.slxb`), exported API manifest (`api.json`), and platform-specific native shared libraries (`natives/<platform>/`).
  * Cryptographic SHA-256 validation on archive unpacking and local cache caching.
* **Automated Hermetic Build Engine (`solix_build.py`):**
  * Automated orchestrator coordinating host CMake, C compiler (`zig cc` / `gcc` / `clang`), host code generators, Cargo native bridges, and Solix bytecode compiler.
  * Complete cache isolation: all intermediate artifacts reside strictly in `build/.cache/` leaving source trees 100% pristine.
* **Comprehensive CLI Tooling (`solix`):**
  * 13 primary subcommands: `new`, `compile`, `build`, `run`, `info`, `install`, `reinstall` (alias `sync`), `uninstall`, `list`, `lsp`, `dap`, `fmt`, `clean`.
  * Multi-format execution telemetry (`--metrics text` / `--metrics json`) and memory leak verification (`--gc-stats` / `-v`).

---

### First-Party Ecosystem
* **Standard Library (`solixlib` v2.0.0):**
  * Standard data structures: `List<T>`, `LinkedList<T>`, `HashMap<K, V>`, `HashSet<T>`, `TreeMap<K, V>`, `TreeSet<T>`, `PriorityQueue<T>`, `BitSet`.
  * High-performance string manipulation: `String`, `StringBuilder`, formatting, searching, splitting, and conversions.
  * Core subsystems: File I/O (`File`, `Directory`, `Path`), System & Environment (`Process`, `Environment`), DateTime & Duration (`DateTime`, `Duration`, `Stopwatch`), and Cryptography (`SHA256`, `MD5`, `Base64`).
* **Raylib 2D/3D Multimedia Bindings (`raylib` v5.5.0):**
  * 100% generic Two-Pass IR code generator producing complete 1-to-1 Solix bindings for Raylib 6.2 C API (`raylib.slx` and `natives/raylib`).
  * Full desktop cross-platform support across Linux, Windows, and macOS.
* **Showcase Application (`examples/breakout`):**
  * Complete, modern neon Breakout game built with Solix and Raylib featuring particle collisions, multi-tiered brick matrices, paddle deflection mechanics, and dynamic HUD scoring.

---

### IDE, Tooling & Diagnostics
* **Language Server Protocol (`solix-lsp`):**
  * Production-ready LSP server supporting autocomplete for keywords, identifiers, member dot-access (`.`), static scope resolution (`::`), and package imports (`import ...;`).
  * External package index caching with millisecond response latency.
  * Code actions, document formatting, semantic tokens, and live hover signatures.
* **Debug Adapter Protocol (`solix-dap`):**
  * Standard DAP implementation supporting line breakpoints, variable inspection, stack traces, step-in, step-over, step-out, and pause.
* **VS Code Extension (`editors/vscode`):**
  * Official VS Code extension published at version `1.0.0` with syntax highlighting, language configuration, LSP client, DAP launcher, and task integration.
* **Automated Drift & Quality Assurance:**
  * `scripts/verify_docs.py`: Continuous verification gate asserting 100% CLI command coverage, zero broken markdown links, and zero deprecated terminology.
  * Cross-platform release packaging pipelines with `cargo-dist` and `release-plz`.
