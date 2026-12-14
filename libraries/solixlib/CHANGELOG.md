# Changelog - solix

All notable changes to this Solix package are documented in this file.

## [2.6.0] - 2026-12-14

### Bug Fixes

- *(runtime)* Harden ThreadPool worker exit, error reporting, and bounded wait

### Features

- *(runtime,solixlib)* Add heap_capacity_bytes and JIT live metrics 56..=59

## [2.5.0] - 2026-12-08

### Features

- *(solixlib)* Add Channel<T>, ThreadPool, Semaphore, Barrier, Once, OnceLock<T> and tests

### Testing

- *(solixlib)* Cover Channel()/size() and ThreadPool()/await_termination(timeout) & fix musl Send/Sync

## [2.4.0] - 2026-12-07

### Bug Fixes

- Resolve try/catch ARC, char[] sizing, enum overload, and raylib bindgen issues
- Align post-merge dependency wildcard resolution, lambda generic substitution, and C-unwind ABI
- *(generics)* Support cross-package HashMap/Optional/List::map, generic inheritance, and class bounds (fixes #471)
- *(solixlib)* Fix native ABI unwinds, UTF-8/math/stream/process/json/collection bugs, and generic monomorphization
- *(compiler)* Implement operator[] indexing and fix operator overloads

### Features

- *(compiler,solixlib)* Embed built-in exception prelude and deduplicate Exceptions.slx (#468)

### Testing

- *(libraries,ci)* Execute library tests in CI, achieve 100% solixlib API coverage, add raylib headless & external .slxp suites (closes #456)
- *(diagnostics,runtime)* Achieve 100% E0xxx/R0xxx error-code coverage, remove mocks, and add CI gate (closes #454)

## [2.3.0] - 2026-12-03

### Bug Fixes

- *(runtime,toolchain)* Resolve qualified native symbols and standalone root packages

### Features

- *(toolchain)* Wire --kind, --embed-ast, --strip-dead-code, info/list kind display, and lib manifests

## [2.2.1] - 2026-11-27

### Bug Fixes

- *(solixlib, raylib, compiler)* Harden stdlib net/json/collections, overload resolution, and Raylib OOP ergonomics (#314)
- *(ffi,stdlib)* Harden C-unwind FFI ABI, Raylib bindgen, and solixlib_native safety (#313)

## [2.2.0] - 2026-11-26

### Bug Fixes

- *(release)* Split macOS Xcode and Docker Linux/Windows bundled builds

### Features

- *(toolchain)* Containerize apple darwin cross-compilation everywhere (#276) (#277)
- *(toolchain)* Mandate docker cross-compilation for native library builds (#253, #251) (#271)

## [2.1.1] - 2026-11-25

### Bug Fixes

- *(compiler)* Resolve eleventh-sweep binder, LSP, DAP, VM, fmt, and stdlib edge cases (#251-#260) (#261)

## [2.1.0] - 2026-11-24

### Bug Fixes

- *(compiler)* Resolve tenth-sweep binder, LSP, DAP, VM, and stdlib edge cases (#229-#234) (#235)
- *(compiler)* Resolve ninth-sweep binder, LSP, VM, and stdlib edge cases (#223-#227) (#228)
- *(compiler)* Resolve eighth-sweep verifier, binder, DAP, and stdlib edge cases (#217-#221) (#222)
- *(compiler)* Resolve seventh-sweep verifier, binder, toolchain, DAP, and stdlib edge cases (#210-#215) (#216)
- *(compiler)* Resolve sixth-sweep verifier, binder, FFI, and stdlib edge cases (#203-#207) (#209)
- *(compiler)* Resolve fifth-sweep OOP, verifier, cycle collector, and stdlib edge cases (#194-#201) (#202)
- *(compiler)* Resolve fourth-sweep memory safety, arithmetic, and parser edge cases (#183-#192) (#193)
- *(compiler)* Resolve third-sweep compiler, runtime, and stdlib edge cases (#171-#180) (#181)
- *(compiler)* Resolve second-sweep architectural and safety edge cases (#170)

### Features

- *(toolchain)* Unify native platforms, eliminate lib/ directory, and add pre-compiled library verification (#151)

