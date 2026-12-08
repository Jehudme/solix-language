# Changelog - raylib

All notable changes to this Solix package are documented in this file.

## [6.3.0] - 2026-12-08

### Features

- *(raylib)* Add UploadMeshQuads binding and generator support

## [6.2.1] - 2026-12-07

### Bug Fixes

- Resolve try/catch ARC, char[] sizing, enum overload, and raylib bindgen issues
- Align post-merge dependency wildcard resolution, lambda generic substitution, and C-unwind ABI
- *(syntax,ffi)* Implement : this(...) delegation, unary/index/bitwise/inherited operators, and raylib TextJoin/Unload fixes (#472)
- *(raylib)* Harden C-ABI marshalling, lifetime keepalives, and math/RAII bindings
- *(compiler)* Fix cross-package constructors, generic checks, and raylib defaults

### Testing

- *(libraries,ci)* Execute library tests in CI, achieve 100% solixlib API coverage, add raylib headless & external .slxp suites (closes #456)

## [6.2.0] - 2026-12-03

### Bug Fixes

- *(raylib)* Mutate nested struct fields in-place in writeback helpers to eliminate memory leak (#373)

### Features

- *(toolchain)* Wire --kind, --embed-ast, --strip-dead-code, info/list kind display, and lib manifests

## [6.1.0] - 2026-11-28

### Features

- *(raylib)* Emit typedef aliases and add rlgl/raymath API bindings (#324, #325) (#331)

## [6.0.1] - 2026-11-27

### Bug Fixes

- *(solixlib, raylib, compiler)* Harden stdlib net/json/collections, overload resolution, and Raylib OOP ergonomics (#314)
- *(ffi,stdlib)* Harden C-unwind FFI ABI, Raylib bindgen, and solixlib_native safety (#313)

## [6.0.0] - 2026-11-26

### Bug Fixes

- *(release)* Split macOS Xcode and Docker Linux/Windows bundled builds

### Features

- *(toolchain)* Containerize apple darwin cross-compilation everywhere (#276) (#277)
- *(toolchain)* Mandate docker cross-compilation for native library builds (#253, #251) (#271)

### Refactoring

- *(raylib)* Emit root pascalcase functions and use solix-ffi (#272) (#273)

## [5.6.1] - 2026-11-25

### Bug Fixes

- *(compiler)* Resolve eleventh-sweep binder, LSP, DAP, VM, fmt, and stdlib edge cases (#251-#260) (#261)

## [5.6.0] - 2026-11-24

### Bug Fixes

- *(compiler)* Resolve fourth-sweep memory safety, arithmetic, and parser edge cases (#183-#192) (#193)

### Features

- *(toolchain)* Unify native platforms, eliminate lib/ directory, and add pre-compiled library verification (#151)

