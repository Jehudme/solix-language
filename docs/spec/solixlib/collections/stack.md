# `solix.collections` — Stack

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Stack.slx`](../../../../libraries/solixlib/src/collections/Stack.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Stack<T>` is a generic Last-In, First-Out (LIFO) collection in `package solix.collections;` that implements [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). It models a top-of-stack discipline where `push` and `add` append to the top, `pop` removes from the top, and `peek` inspects the top element without mutation.

Internally, `Stack<T>` delegates storage to a private [`List<T>`](list.md) (`inner_list`), treating index `0` as the bottom of the stack and index `size() - 1` as the top. While `to_array()` and `get(int32 index)` expose bottom-to-top `List<T>` ordering, the companion `StackIterator<T>` traverses elements in LIFO order from top (`size() - 1`) down to bottom (`0`). Under Solix's ARC runtime, `pop()` and `clear()` delegate to `List<T>` slot clearing so popped references are released deterministically.

> [!NOTE]
> `Stack<T>` and `StackIterator<T>` are implemented **100% in pure Solix** on top of `List<T>`, with no `__native_solixlib` FFI dependency (see [Native Companion](../packaging/native_companion.md)).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Stack()` / `Stack(int32 initial_capacity)` | `Stack<T>` | `IllegalArgumentException` (negative capacity) | Constructs a LIFO stack backed by `List<T>`. |
| `push(T item)` / `add(T item)` | `void` | `OutOfMemoryException` (via `List`) | Pushes `item` onto the top of the stack in amortized $O(1)$. |
| `pop()` / `peek()` | `T` | `NoSuchElementException` | Removes and returns (`pop`) or inspects (`peek`) the top element. |
| `get(int32 index)` | `T` | `IndexOutOfBoundsException` | Reads the element at backing index `index` (bottom `0` to top `size() - 1`). |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries height/emptiness or clears all slots. |
| `contains(T item)` / `remove(T item)` | `bool` | — | Linear search or first-match removal via `List<T>`. |
| `to_array()` / `iterator()` / `to_string()` | `T[]` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Copies elements, opens LIFO `StackIterator<T>`, or formats as string. |

## Backing List & Generic Constraints

`Stack<T>` places no interface constraints on `T`. As with [`List<T>`](list.md), `T` must be compatible with `default(T)` for array clearing, and `contains(T item)` / `remove(T item)` delegate to `inner_list` equality checks. Because `inner_list` grows dynamically on demand, `Stack<T>` has no fixed upper bound beyond `List<T>` array allocation limits.

## Constructors & Public API

### Constructors

```solix
public Stack()
public Stack(int32 initial_capacity)
```

`Stack()` constructs an empty `List<T>()` with default capacity, while `Stack(int32 initial_capacity)` constructs `new List<T>(initial_capacity)` to pre-size the underlying array when the expected stack depth is known.

### LIFO & Collection Methods

```solix
public int32 size()
public bool is_empty()
public void clear()
public void push(T item)
public void add(T item)
public T pop()
public T peek()
public T get(int32 index)
public bool contains(T item)
public bool remove(T item)
public T[] to_array()
public IIterator<T> iterator()
public String to_string()
```

`push(T item)` and `add(T item)` append `item` to the end of `inner_list` in $O(1)$ amortized time. `pop()` checks `inner_list.is_empty()`—throwing `NoSuchElementException("Stack is empty")` if empty—and otherwise removes and returns the last element via `inner_list.remove_at(inner_list.size() - 1)` in $O(1)$ time. `peek()` performs the same emptiness guard and returns `inner_list.get(inner_list.size() - 1)` in $O(1)$ time.

`size()` and `is_empty()` run in $O(1)$ time. `get(int32 index)` forwards to `inner_list.get(index)` in $O(1)$ time, indexing from the bottom (`0`) to the top (`size() - 1`) and throwing `IndexOutOfBoundsException` if out of range. `clear()`, `contains(T item)`, `remove(T item)`, and `to_array()` delegate directly to `inner_list` in $O(N)$ time. `to_string()` delegates to [`Collections::to_string<T>(this)`](collections_util.md), which iterates using `StackIterator<T>` (therefore formatting elements from top to bottom).

### Iteration (`StackIterator<T>`)

```solix
public class StackIterator<T> implements IIterator<T>
public StackIterator(Stack<T> stack_ref)
public bool has_next()
public T next()
```

`iterator()` returns a `StackIterator<T>` that starts at `current_offset = 0` and reads `stack_reference.get(stack_reference.size() - 1 - current_offset)` on each `next()` call, yielding elements in LIFO order from top to bottom. Calling `next()` when `has_next()` is `false` throws `NoSuchElementException("Iterator exhausted")`.

## Complexity & Error Behavior

`push`, `add`, `pop`, `peek`, `get`, `size`, and `is_empty` run in $O(1)$ time ($O(1)$ amortized for `push`/`add`). `contains`, `remove`, `clear`, `to_array`, and `to_string` run in $O(N)$ time, and space complexity is $O(\text{capacity})$.

> [!WARNING]
> Calling `pop()` or `peek()` on an empty `Stack<T>` throws `NoSuchElementException("Stack is empty")`, and out-of-bounds `get(index)` propagates `IndexOutOfBoundsException` from `List<T>`.

## Usage Example

```solix
package example.collections;

import solix.collections.IIterator;
import solix.collections.Stack;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        Stack<String> call_stack = new Stack<String>(4);
        call_stack.push(new String("main"));
        call_stack.push(new String("parse"));
        call_stack.push(new String("emit"));

        Console::println("Top frame: " + call_stack.peek());
        String popped_frame = call_stack.pop();
        Console::println("Popped: " + popped_frame);

        IIterator<String> frame_cursor = call_stack.iterator();
        while (frame_cursor.has_next()) {
            Console::println("Remaining frame: " + frame_cursor.next());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview indexing all `solix.collections` types.
- [List](list.md) — Backing dynamic array (`inner_list`) used by `Stack<T>`.
- [Collection Interfaces](interfaces.md) — Defines `ICollection<T>`, `IIterable<T>`, and `IIterator<T>` implemented by `Stack<T>` and `StackIterator<T>`.
- [Collections Utility](collections_util.md) — Provides `Collections::to_string<T>` used by `Stack<T>.to_string()`.
- [Core Exceptions](../core/exceptions.md) — Defines `NoSuchElementException` and `IndexOutOfBoundsException` thrown on invalid stack operations.

### Used By / Referenced From
- [Collections Index](README.md) — Lists `Stack<T>` in the `solix.collections` module table.
