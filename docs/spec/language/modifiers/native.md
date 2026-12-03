# Modifier: `native`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `native` modifier binds a bodyless Solix free function or class method declaration directly to a host implementation provided either by the VM's built-in Rust intrinsics or by a dynamically loaded native Rust/C library registered in [`NativeRegistry`](../../runtime/execution/native_registry.md). Whenever Solix code invokes a `native` declaration, execution crosses the managed bytecode boundary into compiled host native code using the runtime's C-ABI/Rust FFI bridge.

Solix enforces strict separation between managed Solix logic and host FFI bindings through `native`. Requiring `native` declarations to terminate with `;` and carry explicit static parameter and return types lets the compiler type-check every FFI call site, validate ARC ownership boundaries, and generate a lightweight symbol-call stub without exposing raw pointers or unsafe memory inside Solix source code. Standard library wrappers in `solixlib` rely heavily on `private static native` methods paired with safe public Solix wrappers to expose filesystem, networking, cryptography, and OS primitives securely.

From source to execution, `native` follows a dedicated lowering path: the parser checks `is_abstract_or_native` to prohibit bodies (`E0138`), [Binder Type Hierarchy](../../compilation/pipeline/binder/type_hierarchy.md) forbids combining `native` with generics or virtual dispatch (`E0274`) and forbids `native` on non-callable declarations (`E0278`), [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) emits a stub executing `OpCode::CallSymbol` with the mangled symbol name, and the [Register VM Interpreter](../../runtime/execution/interpreter.md) resolves the symbol in `NativeRegistry` and quickens repeat calls in-place to `OpCode::CallNativeDirect`.

> [!NOTE]
> For C and Rust native library authoring, symbol export conventions, and `manifest.yaml` `natives:` configuration, inspect [FFI Index](../../runtime/ffi/README.md) and [Solixlib Native Companion](../../solixlib/packaging/native_companion.md).

---

## Syntax and Lexical Grammar

```ebnf
native_free_fn   ::= { "public" | "internal" } "native"
                     return_type qualified_name "(" [ parameter_list ] ")" ";" ;

native_method    ::= { method_visibility | "static" | "final" } "native"
                     { method_visibility | "static" | "final" }
                     return_type identifier "(" [ parameter_list ] ")" ";" ;

method_visibility ::= "public" | "protected" | "private" | "internal" ;
```

The lexer scans `native` as `TokenKind::KeywordNative`, and `parse_modifiers` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) pushes `Modifier::Native`. Parser `validate_modifiers` accepts `Modifier::Native` exclusively on `"free_function"` and `"method"` declarations. Placing `native` on a `class` emits `E0196` (`InvalidClassModifier`), on an `interface` emits `E0197` (`InvalidInterfaceModifier`), on an `enum` emits `E0198` (`InvalidEnumModifier`), on an operator overload emits `E0200` (`InvalidOperatorModifier`), and on a destructor (`~ClassName()`) emits `E0130` (`InvalidDestructorModifier`). Placing `native` on `package`, `import`, or `alias` emits `E0185` (`ModifierOnModuleStatement`), placing it before a local variable inside a function emits `E0117` (`ModifierOnLocalVariable`), repeating `native` emits `E0172` (`DuplicateModifierOnDeclaration`), and pairing multiple access modifiers emits `E0173` (`ConflictingVisibilityModifiers`).

Immediately after parsing the parameter list in `parse_method_declaration`, the parser checks `is_abstract_or_native`. A `native` function or method **must** end with `;` because its implementation lives in host Rust or C code; providing a `{ ... }` body triggers `E0138` (`AbstractOrNativeMethodWithBody`). Furthermore, combining `native` with `extern` or declaring a `native` method inside an `extern class` triggers `E0156` (`InvalidExternModifier`).

---

## Contextual Rules, Modifiers, and Type Semantics

In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), `native` is guarded by both placement and combination diagnostics. If `native` reaches semantic validation on an `interface`, `enum`, `class`, field, constructor, or operator declaration, the binder emits `E0278` (`NativeOnNonMethodOrFunction`). Placing `native` on a method inside an `interface` emits `E0275` (`ModifierNotApplicableToDeclaration`).

On class methods, `native` rejects type parameterization and incompatible dispatch modifiers:
Declaring generic type parameters (`<ItemType>`) on a `native` method emits `E0274` (`ConflictingModifierCombination` between `"native"` and `"generic <T>"`), because host C/Rust FFI functions share a fixed monomorphic ABI signature and cannot be monomorphized per Solix type argument. Combining `native` with `abstract`, `virtual`, `override`, `inline`, or `extern` likewise emits `E0274` (`ConflictingModifierCombination`). In contrast, `native` composes naturally with `static` (the standard `private static native` FFI wrapper pattern), `final`, and any single visibility modifier (`public`, `protected`, `private`, `internal`).

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), bodyless `native` functions and methods skip the `MissingReturn` (`E0212`) check while still requiring callers to match exact parameter types and counts (`E0238`, `E0239`). During optimization, [`ast_inliner.rs`](../../../../crates/solix-compilation/src/phases/optimizer/ast_inliner.rs) excludes `native` declarations from AST inlining, and [Escape Analysis](../../compilation/pipeline/optimizer/escape_analysis.md) classifies `OpCode::CallSymbol` and `OpCode::CallNativeDirect` as `GlobalEscape` points because host native callbacks may inspect or store references across the FFI boundary.

> [!CAUTION]
> Native C and Rust libraries execute outside the Solix `#![forbid(unsafe_code)]` VM sandbox. Ensure native functions uphold the [ABI Contract](../../runtime/ffi/abi_contract.md) and never corrupt `Value` tags or ARC headers.

---

## Ownership, Lowering, and Runtime Behavior

During bytecode generation in [`pipeline.rs`](../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), `to_decl_modifier` omits `Modifier::Native` (`None`) from exported `DeclarationModifier` flags so callers treat the declaration as an ordinary callable signature. For each `native` declaration, the compiler generates a compact `CompiledFunction` stub: it strips parameter signature suffixes from the symbol name (`clean_symbol = symbol.split('(').next()`), interns `clean_symbol` in the constant pool, emits `OpCode::CallSymbol` targeting `clean_symbol` with the incoming register arguments (`r0..`), and terminates with `OpCode::Return` (for `void`) or `OpCode::ReturnValue` (returning the temporary destination register).

At runtime in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), `execute_call_symbol` resolves `sym_str` via `self.native_registry.resolve_symbol(&sym_str, true)` against registered built-ins and dynamically loaded shared libraries (`.so`, `.dylib`, `.dll`) declared under `natives:` in `manifest.yaml`. When resolved, `invoke_native_callback_fast` marshals the slice of `Value` arguments directly from `self.register_stack[caller_arg_start..]` into the host callback without allocating a Solix `CallFrame`. If the symbol has an entry in `context.symbol_to_function_id` with `meta.native_fn.is_some()`, `execute_call_symbol` quickens the `CallSymbol` instruction in-place to `OpCode::CallNativeDirect` via [Bytecode Quickening](../../runtime/execution/quickening.md). Subsequent invocations dispatch directly through `invoke_native_call_id` in `fast.rs` without string lookup.

If `sym_str` cannot be resolved in `NativeRegistry` or `symbol_to_function_id` (or resolves recursively back to the stub's own `caller_func_id`), the VM traps with `R0007` (`RuntimeError::FunctionNotFound`) documented in [Runtime Traps](../../runtime/errors/runtime_traps.md). Arguments passed to native callbacks remain alive in the caller's registers for the duration of the native call under [Deterministic ARC](../../runtime/memory/arc.md), and any heap object returned by the host callback must follow the runtime's ownership conventions (`inc_ref` / `solix_vm_*` helpers).

---

## Verified Examples and Anti-Patterns

The valid example below declares a `private static native` binding inside a Solix wrapper class `NativeBridge` alongside a `public static` safe wrapper invoked from `Main::main`, plus a `public native` free-function signature.

```solix
package spec.modifiers.native_demo;

import solix.io.Console;

public native int64 solix_host_monotonic_ticks();

public class NativeBridge {
    private static native int32 native_compute_checksum(string payload_text);

    public static int32 compute_verified_checksum(string input_text) {
        if (input_text.length() == 0) {
            return 0;
        }
        return NativeBridge::native_compute_checksum(input_text);
    }
}

public class Main {
    public static int32 main() {
        int64 start_ticks = solix_host_monotonic_ticks();
        int32 checksum = NativeBridge::compute_verified_checksum("solix-ffi");
        Console::println(start_ticks.to_string() + ":" + checksum.to_string());
        return 0;
    }
}
```

Both `solix_host_monotonic_ticks` and `NativeBridge::native_compute_checksum` terminate with `;` and compile into `OpCode::CallSymbol` stubs resolved against `NativeRegistry` at runtime.

The anti-pattern below illustrates four compile-time errors enforced on `native`: supplying a `{ ... }` body (`E0138`), placing `native` on a class or field (`E0196` / `E0278`), combining `native` with generic type parameters (`E0274`), and combining `native` with `virtual` or `extern` (`E0274` / `E0156`).

```solix
// Anti-Pattern: bodies, invalid targets, and conflicting combinations on native
package spec.modifiers.native_anti_pattern;

public native class BadNativeClass {            // E0196: InvalidClassModifier (and E0278 in binder)
    public native int32 bad_field;              // E0278: NativeOnNonMethodOrFunction
}

public class InvalidBindings {
    public static native void has_body() { }                            // E0138: AbstractOrNativeMethodWithBody
    public static native <ValueType> void generic_native(ValueType item); // E0274: ConflictingModifierCombination ('native' with 'generic <T>')
    public virtual native void virtual_native();                        // E0274: ConflictingModifierCombination ('native' with 'virtual')
    public extern native void extern_native();                          // E0156: InvalidExternModifier
}
```

Every invalid `native` declaration is caught during parsing or binder type hierarchy validation before bytecode emission.

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent overview of all 14 declaration and member modifiers in Solix.
- [Extern Modifier](extern.md) — External Solix bytecode linkage modifier (contrasted with host FFI `native`).
- [FFI Index](../../runtime/ffi/README.md) — Host ABI contract, dynamic library loading, and C/Rust SDK specifications.
- [Native Registry](../../runtime/execution/native_registry.md) — Runtime symbol lookup table backing `OpCode::CallSymbol` and `OpCode::CallNativeDirect`.
- [Parser Errors](../../compilation/diagnostics/parser_errors.md) — Diagnostic reference for `E0117`, `E0130`, `E0138`, `E0156`, `E0172`, `E0173`, `E0185`, and `E0196`–`E0200`.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Diagnostic reference for `E0274`, `E0275`, and `E0278`.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents runtime trap `R0007` (`FunctionNotFound`) when a native symbol is unresolved.

### Used By / Referenced From
- [Modifiers Index](README.md) — Indexes `native` under FFI Bridge for free functions and bodyless class methods.
- [Method Declaration](../statements/declarations/method.md) — Documents `native` method declarations for host FFI calls.
- [Solixlib Native Companion](../../solixlib/packaging/native_companion.md) — Describes how standard library packages pair Solix classes with `private static native` host bindings.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Tutorial demonstrating `native` bindings backed by Rust `cdylib` crates.
- [Native C Guide](../../../guide/12_native_c.md) — Tutorial demonstrating `native` bindings backed by C shared libraries.
