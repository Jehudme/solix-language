# ExpressionStatement

## 1. Overview & Purpose

An `ExpressionStatement` evaluates an expression purely for its side effects—such as variable assignments (`=`, `+=`, etc.), function/method invocations, constructor allocations (`new`), or increment/decrement (`++`/`--`) operations.

Pure or uninvoked expressions without side effects (for example bare function identifiers missing `()`, bare variable reads, literals, enum variants, or arithmetic expressions like `x + 1;`) are rejected at compile time with diagnostic [`E0324`](../../../wiki/errors/binder-errors.md#e0324-invalid-expression-statement).

In the 64-bit register VM, valid expression statements manage registers and references deterministically:
- If the expression produces a **primitive value** or `void`, no reference cleanup is required; the destination register is simply overwritten or reclaimed by the register allocator.
- If the expression produces an **unassigned reference object** (e.g. `new String("temp");` or calling a function that returns a new object without storing it), the VM emits `DecRef` on the destination register to immediately free the temporary object so memory is not leaked.

---

## 2. Compilation & Runtime Mechanics (With Real Bytecode)

### Bytecode Disassembly Example
```solix
// Solix Code
x = 5;                      // Assignment side-effect
Console::println("log");     // Void method invocation
new String("discard_me");   // Temporary reference discard
```

```bytecode
// Compiled VM Bytecode
// 1. x = 5;
LoadI32 r0, 5
Mov r1, r0                 // Stored into x; operand stack is balanced

// 2. Console::println("log");
LoadConst r1, 0
CALL_NATIVE Console::println // Returns void; no pop needed

// 3. new String("discard_me");
LoadConst r2, 1
CallDirect r0, string_new_id, r2, 1 // Allocates string into r0
DecRef r0                           // Immediately decremented and freed!
```
