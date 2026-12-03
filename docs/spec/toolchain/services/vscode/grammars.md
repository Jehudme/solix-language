# TextMate Syntax Grammars & Snippets

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`editors/vscode/syntaxes/`](../../../../../editors/vscode/syntaxes/), [`editors/vscode/language-configuration.json`](../../../../../editors/vscode/language-configuration.json), [`editors/vscode/snippets/solix.code-snippets`](../../../../../editors/vscode/snippets/solix.code-snippets) |
| **Last Verified** | `2026-12-03` |

## Summary

The declarative language assets in [`editors/vscode/syntaxes/`](../../../../../editors/vscode/syntaxes/), [`language-configuration.json`](../../../../../editors/vscode/language-configuration.json), and [`snippets/solix.code-snippets`](../../../../../editors/vscode/snippets/solix.code-snippets) provide immediate, zero-latency syntax highlighting, structural editing ergonomics, and idiomatic code templates for Solix source files (`.slx`) and register VM disassembly buffers (`.slxdasm`). Because these assets are evaluated directly by VS Code's TextMate engine and editor host, they remain responsive even before `solix lsp` finishes initializing or when inspecting standalone files outside a workspace.

Mechanically, [`editors/vscode/package.json`](../../../../../editors/vscode/package.json) binds two TextMate grammars—`source.solix` for the `solix` language (`.slx`) and `source.solix-disasm` for `solix-disasm` (`.slxdasm`)—alongside editor bracket/indentation/comment rules in `language-configuration.json` and nineteen prefix-triggered templates in `snippets/solix.code-snippets`. Grammar tokenization accuracy is verified in CI by `npm run test:grammar` using `vscode-tmgrammar-test` against `test/grammar/*.slx`.

> [!NOTE]
> TextMate grammars provide fast lexical tokenization, while semantic token highlighting, hover types, and diagnostics are delivered asynchronously by `solix lsp` as specified in the [LSP Index](../lsp/README.md). For authoritative lexical and syntactic rules of the Solix language, see the [Language Architecture](../../../../architecture/language.md).

## Solix Source Grammar (`solix.tmLanguage.json`)

The primary grammar in [`editors/vscode/syntaxes/solix.tmLanguage.json`](../../../../../editors/vscode/syntaxes/solix.tmLanguage.json) defines `scopeName: "source.solix"` and delegates top-level matching across fifteen ordered repository groups so comments and strings take precedence over keywords and operators:
- **Comments & Strings:** `comments` distinguishes triple-slash line documentation (`comment.line.triple-slash.documentation.solix` for `///`), double-slash line comments (`comment.line.double-slash.solix`), block doc comments (`comment.block.documentation.solix` for `/** ... */`), and standard block comments (`comment.block.solix`). `strings` matches double-quoted (`string.quoted.double.solix`) and single-quoted (`string.quoted.single.solix`) literals while highlighting `\n`, `\r`, `\t`, `\\`, `\"`, `\'`, `\0`, `\xHH`, and `\uHHHH` escapes as `constant.character.escape.solix`.
- **Numbers, Destructors & Scope Resolution:** `numbers` tokenizes hexadecimal (`0x`/`0X`), binary (`0b`/`0B`), floating-point (with optional exponent and `f`/`F`/`d`/`D` suffix), and integer literals (with optional `L`/`l` suffix). `destructors` captures `~Identifier` as `entity.name.function.destructor.solix`. `scope-resolution` highlights `TypeName::member` sequences by assigning `entity.name.type.class.solix` to the type prefix, `punctuation.accessor.colon.solix` to `::`, and `variable.other.member.solix` to the static member or enum variant, with a fallback rule for standalone `::`.
- **Keywords, Modifiers & Types:** `keywords-declaration` covers `package`, `import`, `alias`, `class`, `interface`, `enum`, and `operator` (`keyword.declaration.solix`). `modifiers` covers `public`, `private`, `protected`, `internal`, `static`, `inline`, `native`, `const`, `virtual`, `override`, `weak`, `abstract`, and `extern` (`storage.modifier.solix`). `keywords-control` covers `if`, `else`, `while`, `do`, `for`, `switch`, `case`, `default`, `break`, `continue`, `return`, `try`, `catch`, `finally`, `throw`, `assert`, and `exit`. `keywords-operator` covers `new`, `super`, `this`, `instanceof`, `sizeof`, `cast`, `extends`, and `implements`. `constants-language` matches `true`, `false`, and `null`. `types-primitive` highlights `int8`–`int64`, `uint8`–`uint64`, `float32`, `float64`, `bool`, `char`, `string`, `tuple`, and `void` (plus compatibility type names `sbyte`, `short`, `int`, `long`, `byte`, `ushort`, `uint`, `ulong`, `float`, `double`, and `boolean`), while `types-custom` matches `PascalCase` identifiers (`[A-Z][A-Za-z0-9_]*`).
- **Calls, Operators & Punctuation:** `function-call` uses a positive lookahead `(?=\\()` to scope callee names as `entity.name.function.solix`, followed by `operators` (arithmetic, compound/simple assignment, comparison, logical, and bitwise) and `punctuation` (`.`, `;`, `,`, `{`, `}`, `[`, `]`, `(`, `)`).

## Disassembly Grammar (`solix-disasm.tmLanguage.json`)

The disassembly grammar in [`editors/vscode/syntaxes/solix-disasm.tmLanguage.json`](../../../../../editors/vscode/syntaxes/solix-disasm.tmLanguage.json) defines `scopeName: "source.solix-disasm"` for `.slxdasm` files and virtual `solix-disasm://` buffers opened by `solix.showDisassembly`. It tokenizes `;` line comments (`comment.line.semicolon.disasm`), `===` and `Function:` section headers (`entity.name.section.disasm`), bracketed hexadecimal bytecode offsets `[0000]`–`[00000000]` (`constant.numeric.offset.disasm`), VM register names `r0`+ as well as `sp`, `fp`, `pc`, and `lr` (`variable.language.register.disasm`), register VM opcodes (`Nop`, `LoadI8`–`LoadF64`, `LoadConst`, `Move`, `AddI32`–`ModI32`, `And`–`Shr`, `CmpEq`–`CmpGe`, `Jump`, `JumpIfTrue`, `JumpIfFalse`, `CallDirect`, `CallVTable`, `CallNative`, `Return`, `AllocObject`, `AllocArray`, `GetField`, `SetField`, `GetElem`, `SetElem`, `Cast`, `Instanceof`, `Throw`, `EnterCatch` as `keyword.mnemonic.disasm`), hexadecimal and integer constants, and double-quoted strings.

## Editor Language Configuration & Code Snippets

[`editors/vscode/language-configuration.json`](../../../../../editors/vscode/language-configuration.json) configures `//` line comments and `/* ... */` block comments, `{}`/`[]`/`()` bracket matching, auto-closing pairs (suppressing `"` inside strings, `'` inside strings/comments, and expanding `/**` to `/**  */` outside strings), surrounding pairs including `<>`, `// #region` / `// #endregion` folding markers, brace-aware `indentationRules`, and `onEnterRules` that automatically continue `/// ` doc-line prefixes and ` * ` doc-block lines while aligning closing `*/` lines.

[`editors/vscode/snippets/solix.code-snippets`](../../../../../editors/vscode/snippets/solix.code-snippets) provides nineteen prefix-triggered templates for the `solix` language: `main`, `test`, `class`, `dtor`, `interface`, `enum`, `operator`, `method`, `static`, `for`, `while`, `switch`, `if`, `try`, `package`, `import`, `alias`, `weak`, and `println`. Each snippet adheres to Solix v3 syntax (`package ...;`, `public static int32 main()`, `~ClassName()` destructors without visibility conflicts in syntax, `::` static calls such as `Console::println(...)`) and uses descriptive multi-character placeholder names.

---

## References

### Uses / Redirects To
- [VS Code Index](README.md) — Parent index for all VS Code extension specifications.
- [Extension Commands (`commands.ts`)](commands.md) — Documents `solix.showDisassembly`, which opens virtual `.slxdasm` buffers highlighted by `source.solix-disasm`.
- [Language Architecture](../../../../architecture/language.md) — Authoritative specification of Solix v3 lexical tokens, keywords, and syntax.
- [LSP Index](../lsp/README.md) — Documents semantic token and diagnostic features layered atop TextMate grammars.

### Used By / Referenced From
- [VS Code Index](README.md) — Indexes this specification for grammars, language configuration, and snippets.
- [VS Code Extension Entrypoint (`extension.ts`)](extension.md) — References `package.json` language, grammar, and snippet contributions.
