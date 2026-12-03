# Lexical Grammar

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../../crates/solix-common/src/tokens.rs), [`crates/solix-compilation/src/phases/lexing/`](../../../../crates/solix-compilation/src/phases/lexing/) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines the UTF-8 character stream, whitespace, comments, identifiers, reserved keywords, numeric/string/char literals, operators, and delimiters produced by the Solix lexer.

> [!NOTE]
> `true`, `false`, `null`, `this`, `cast`, `default`, and `as` (inside `import`) are recognized contextually in the parser rather than unconditionally reserved in `KEYWORDS`.

## 1. Grammar (EBNF)

```ebnf
input_unit      ::= { whitespace | comment | token } ;
line_comment    ::= "//" { any_char_except_newline } ;
block_comment   ::= "/*" { any_char } "*/" ;
identifier      ::= ( ASCII_ALPHA | "_" ) { ASCII_ALPHANUMERIC | "_" } ;
integer_lit     ::= [ "0x" HEX+ | "0b" BIN+ | "0o" OCT+ | DEC { DEC | "_" } ] [ int_suffix ] ;
float_lit       ::= DEC+ "." DEC+ [ ("e" | "E") ["+" | "-"] DEC+ ] [ "f" | "F" | "f32" | "f64" ] ;
char_lit        ::= "'" ( escape_seq | single_char ) "'" ;
string_lit      ::= '"' { escape_seq | string_char } '"' ;
```

## 2. Reserved Keywords & Contextual Identifiers

| Group | Keywords |
| :--- | :--- |
| **Primitives** | `void`, `bool`, `char`, `int8`, `int16`, `int32`, `int64`, `uint8`, `uint16`, `uint32`, `uint64`, `float32`, `float64`, `tuple` |
| **Declarations** | `package`, `import`, `extern`, `alias`, `class`, `interface`, `enum`, `const`, `operator`, `extends`, `implements` |
| **Modifiers** | `public`, `private`, `protected`, `internal`, `static`, `inline`, `native`, `virtual`, `override`, `abstract`, `final`, `weak` |
| **Control Flow** | `if`, `else`, `for`, `while`, `do`, `switch`, `case`, `default`, `break`, `continue`, `return`, `try`, `catch`, `finally`, `throw`, `assert`, `exit` |
| **Expressions** | `new`, `super`, `instanceof`, `sizeof` |

## 3. Escape Sequences & Diagnostics

* **Supported escapes:** `\n`, `\r`, `\t`, `\0`, `\\`, `\'`, `\"`, `\xHH`, `\u{HHHH}`.
* **Lexical failures (`E0000`–`E0018`):** Unterminated string (`E0011`), invalid escape sequence (`E0012`), empty/overlong char literal (`E0013`–`E0014`), malformed hex/binary/octal literal (`E0015`–`E0017`), unexpected character (`E0018`).

## 4. Examples

```solix
package app.lex_demo;

public class Main {
    public static int32 main() {
        int32 hex_mask = 0xFF00_00FF;
        float32 ratio_val = 0.75;
        char grade = 'A';
        string greeting = "Line 1\nLine 2";
        return 0;
    }
}
```

```solix
// Anti-Pattern -> triggers E0011 (unterminated string literal)
// string broken = "hello world;
```

---

## References

### Uses / Redirects To
- [Primitives Index](primitives/README.md) — Numeric/char/string primitive types.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Token stream scanning implementation.
- [Lexer Errors](../compilation/diagnostics/lexer_errors.md) — `E0000`–`E0018` diagnostics.
- [Formatter Tool](../toolchain/tools/formatter.md) — Canonical whitespace and comment formatting.

### Used By / Referenced From
- [Language Specs Index](README.md) — Parent index.
- [Declarations Index](statements/declarations/README.md) — Identifier rules for declarations.
- [Literal Expression](expressions/literal.md) — Numeric, char, bool & string literals.
- [Lexer Pipeline Stage](../compilation/pipeline/lexer.md) — Compiler scanner contract.
