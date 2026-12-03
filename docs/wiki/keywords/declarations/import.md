# `import`

## 1. Summary & Classification

| Property | Value |
|----------|-------|
| Keyword | `import` |
| Category | Declaration |
| Context | After the `package` declaration, before type declarations |
| Related | [`package`](package.md), [`alias`](alias.md) |

`import` brings an external package member or an entire package into the current compilation unit so that it can be referenced by its simple name rather than its fully qualified name. Solix supports single-type imports (`import solix.io.Console;`) and wildcard imports (`import solix.collections.*;`) that bring all public types from a package into scope. `import` has no runtime cost; it is purely a compile-time name resolution directive.

## 2. Permitted Contexts (Syntax & Grammar)

```
ImportDeclaration
    : 'import' QualifiedName ';'               // single-type import
    | 'import' QualifiedName '.' '*' ';'       // wildcard import
    ;
```

- `import` declarations must appear after the `package` declaration and before any type declarations.
- Multiple `import` statements are permitted in a single file.
- Wildcard imports bring all public types in the named package into scope, but not sub-packages.

## 3. Semantics & Compiler Rules

- After `import solix.io.Console;`, the name `Console` resolves to `solix.io.Console` within the file.
- If an import targets an undeclared or unresolved external package/symbol, the compiler raises **E0232** (`UndeclaredImportPackage`) or **E0201** (`UndefinedSymbol`).
- Wildcard imports bring all public types in the named package into scope; if two imported packages conflict across public visibility chains, the compiler raises **E0327** (`VisiblePackageConflict`).
- Types in the current package are directly visible inside the same package; types from external packages require explicit `import` declarations.

## 4. Code Examples

### Basic Usage

```solix
package solix.example;

import solix.io.Console;

public class HelloWorld {
    public static void main(string[] args) {
        Console::println("Hello, world!");
    }
}
```

### Idiomatic Usage

```solix
package solix.example.data;

import solix.collections.List;
import solix.collections.Map;
import solix.io.Console;
import solix.io.*;

public class DataStore {
    private Map store;

    public DataStore() {
        this.store = new Map();
    }

    public void put(string key, string value) {
        store.set(key, value);
    }

    public string get(string key) {
        return (string) store.get(key);
    }

    public void dumpAll() {
        List keys = store.keys();
        for (int32 index = 0; index < keys.size(); index = index + 1) {
            string key_item = (string) keys.get(index);
            Console::println(key_item + " => " + get(key_item));
        }
    }
}
```

## 5. Common Pitfalls & Compiler Diagnostics

| Mistake | Compiler Diagnostic |
|---------|---------------------|
| Importing an undeclared or missing external package | **E0232** `cannot resolve imported package` |
| Importing an undefined symbol from a package | **E0201** `undefined symbol` |
| Re-exporting conflicting versions along `visibility: public` chains | **E0327** `visible package conflict` |
| `import` placed after a type declaration | **E0101–E0199** Parser ordering diagnostic |

## 6. Related Keywords & Guides

- [`package`](package.md) — declares the current file's namespace
- [`alias`](alias.md) — creates a local shorthand for a type name
