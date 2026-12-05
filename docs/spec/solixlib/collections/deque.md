# `solix.collections` — Deque

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Deque.slx`](../../../../libraries/solixlib/src/collections/Deque.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Deque<T>` is a generic, dynamically resizing double-ended queue in `package solix.collections;` that supports $O(1)$ amortized insertion, removal, and inspection at both the front and back ends alongside $O(1)$ random-access indexing. Implementing [`IDeque<T>`](interfaces.md), [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md), `Deque<T>` serves both as a standalone double-ended sequence and as the underlying storage engine for [`Queue<T>`](queue.md).

Internally, `Deque<T>` maintains a contiguous backing array (`T[] buffer`) managed as a circular ring with `head_index`, `tail_index`, and `count` cursors. When `count` reaches `buffer.length`, `ensure_capacity()` doubles the backing array up to a hard cap of `1073741824` elements, linearizing the wrapped ring segment into indices `0..count` of the new array. Under Solix's deterministic Automatic Reference Counting (ARC) memory model, every removal (`remove_first`, `remove_last`, `remove`) and `clear()` explicitly overwrites vacated array slots with `default(T)` so object references are released immediately rather than lingering until the slot is overwritten.

> [!NOTE]
> `Deque<T>` and its companion `DequeIterator<T>` are implemented **100% in pure Solix** without native `__native_solixlib` FFI calls (see [Native Companion](../packaging/native_companion.md)). All bounds and empty-state checks throw pure-Solix exceptions from [`solix.core`](../core/exceptions.md) rather than emitting `E0330`–`E0334` native stdlib error codes.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `buffer` / `head_index` / `tail_index` / `count` | `T[]` / `int32` | — | Public circular ring-buffer backing array, cursor indices, and active count. |
| `Deque()` / `Deque(int32 initial_capacity)` | `Deque<T>` | — | Constructs a resizable ring-buffer deque (default capacity `16`). |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries count/emptiness or zeroes all slots and resets cursors. |
| `add_first` / `push_front` / `add_last` / `push_back` / `add` | `void` | `OutOfMemoryException` (beyond `2^30`) | Inserts an element at the front or back in amortized $O(1)$ time. |
| `remove_first` / `pop_front` / `remove_last` / `pop_back` | `T` | `NoSuchElementException` | Removes and returns the front or back element, clearing the vacated slot. |
| `peek_first()` / `peek_last()` | `T` | `NoSuchElementException` | Inspects the front or back element without removal. |
| `get(int32 index)` | `T` | `IndexOutOfBoundsException` | Random-access read at logical offset `index` in $O(1)$ time. |
| `contains(T item)` / `remove(T item)` | `bool` | — | Linear search or first-match removal preserving element order. |
| `to_array()` / `iterator()` / `to_string()` | `T[]` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Copies to array, opens `DequeIterator<T>`, or formats as string. |

## Ring-Buffer Representation & Generic Constraints

`Deque<T>` imposes no compile-time interface bounds on its element type parameter `T` at the class declaration level. However, equality-based operations (`contains(T item)` and `remove(T item)`) compare elements using `==`, which performs value equality for primitives and reference identity for class instances unless overridden or handled via [`Collections::are_equal`](collections_util.md) in higher-level wrappers. Because `clear()`, `remove_first()`, `remove_last()`, and `remove()` assign `default(T)` to vacated slots, `T` must be default-initializable—a property satisfied by all Solix primitive types (`0`, `false`) and reference types (`null`).

The ring buffer stores elements logically from `0` to `count - 1`, mapped to physical array indices via modular arithmetic `(head_index + logical_index) % buffer.length`. Prepends (`add_first`) decrement `head_index` modulo `buffer.length` before writing, whereas appends (`add_last`) write at `tail_index` and advance `tail_index` modulo `buffer.length`. Notice that `buffer`, `head_index`, `tail_index`, and `count` are declared `public` on `Deque<T>`, though callers should prefer the public method API to preserve ring invariants.

> [!IMPORTANT]
> **Capacity Growth Limit:** When `count == buffer.length` and `buffer.length >= 1073741824`, `ensure_capacity()` throws `OutOfMemoryException("Deque maximum capacity exceeded")` rather than overflowing `int32` array lengths during doubling.

## Constructors & Public API

### Constructors

`Deque<T>` provides a default constructor and a capacity-hinted constructor:

```solix
public Deque()
public Deque(int32 initial_capacity)
```

The zero-argument constructor `Deque()` allocates a backing array of `16` slots and initializes `head_index`, `tail_index`, and `count` to `0`. The parameterized constructor `Deque(int32 initial_capacity)` clamps any `initial_capacity` less than `4` up to `4` before allocating `new T[initial_capacity]`, guaranteeing room for modular wrap-around without immediate reallocation.

### Front & Back Mutation Methods

`Deque<T>` exposes canonical `IDeque<T>` operations alongside stack/queue-style aliases:

```solix
public void add_first(T item)
public void add_last(T item)
public void push_front(T item)
public void push_back(T item)
public void add(T item)
public T remove_first()
public T remove_last()
public T pop_front()
public T pop_back()
public T peek_first()
public T peek_last()
```

`add_first(T item)` and its alias `push_front(T item)` ensure capacity, step `head_index` backward by one slot modulo `buffer.length`, store `item`, and increment `count` in $O(1)$ amortized time. `add_last(T item)` and its aliases `push_back(T item)` and `add(T item)` (fulfilling `ICollection<T>.add`) write `item` at `tail_index`, advance `tail_index` modulo `buffer.length`, and increment `count` in $O(1)$ amortized time.

`remove_first()` (aliased by `pop_front()`) and `remove_last()` (aliased by `pop_back()`) remove and return the front or back element in $O(1)$ worst-case time, writing `default(T)` into the vacated slot to drop the ARC reference immediately. Calling either removal method or `peek_first()` / `peek_last()` on an empty deque throws `NoSuchElementException("Deque is empty")`.

### Random Access, Search & Collection Operations

```solix
public int32 size()
public bool is_empty()
public void clear()
public T get(int32 index)
public bool contains(T item)
public bool remove(T item)
public T[] to_array()
public IIterator<T> iterator()
public String to_string()
```

`size()` returns `count` and `is_empty()` returns `count == 0` in $O(1)$ time. `clear()` iterates over all `buffer.length` slots, assigns `default(T)` to release every held reference, and resets `head_index`, `tail_index`, and `count` to `0` while retaining the existing `buffer` allocation ($O(\text{capacity})$ time).

`get(int32 index)` validates `0 <= index < count`—throwing `IndexOutOfBoundsException("Deque index out of bounds", index, 0, count)` on violation—and reads `buffer[(head_index + index) % buffer.length]` in $O(1)$ time. `contains(T item)` scans logically from `0` to `count - 1` using `==` in $O(N)$ time. `remove(T item)` locates the first matching element in $O(N)$ time, shifts all subsequent logical elements one position toward the front along the ring, decrements `tail_index` modulo `buffer.length`, writes `default(T)` to the vacated tail slot, and returns `true` (or `false` if absent). `to_array()` allocates a fresh `T[count]` array populated in logical front-to-back order in $O(N)$ time. `to_string()` delegates to [`Collections::to_string<T>(this)`](collections_util.md).

### Iteration (`DequeIterator<T>`)

```solix
public class DequeIterator<T> implements IIterator<T>
public DequeIterator(Deque<T> deque_ref)
public bool has_next()
public T next()
```

Calling `iterator()` returns a `DequeIterator<T>` initialized at `current_offset = 0`. `has_next()` checks `current_offset < deque_reference.size()`, and `next()` retrieves `deque_reference.get(current_offset)` before advancing `current_offset`. If `has_next()` is `false`, `next()` throws `NoSuchElementException("Iterator exhausted")`. Because the iterator holds a live reference to the `Deque<T>`, mutating the deque during iteration shifts logical offsets directly.

## Complexity & Error Summary

Push, pop, and peek at both ends, as well as `get`, `size`, and `is_empty`, run in $O(1)$ time ($O(1)$ amortized for insertions due to $O(N)$ doubling). Linear scans (`contains`, `remove`, `to_array`, `to_string`) run in $O(N)$ time, while `clear()` runs in $O(\text{capacity})$ time. Space complexity is $O(\text{capacity})$.

> [!WARNING]
> Removing or peeking on an empty `Deque<T>` throws `NoSuchElementException`, out-of-range `get(index)` throws `IndexOutOfBoundsException`, and growing past `1073741824` elements throws `OutOfMemoryException`. None of these paths return sentinel `null` or `default(T)` values.

## Usage Example

```solix
package example.collections;

import solix.collections.Deque;
import solix.collections.IIterator;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        Deque<int32> task_deque = new Deque<int32>(8);
        task_deque.add_last(200);
        task_deque.add_first(100);
        task_deque.push_back(300);

        int32 front_value = task_deque.peek_first();
        int32 back_value = task_deque.pop_back();
        Console::println("Front: " + String::from_int(front_value) + ", Popped back: " + String::from_int(back_value));

        IIterator<int32> deque_cursor = task_deque.iterator();
        while (deque_cursor.has_next()) {
            int32 current_item = deque_cursor.next();
            Console::println(String::from_int(current_item));
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview indexing all `solix.collections` types.
- [Collection Interfaces](interfaces.md) — Defines `IDeque<T>`, `ICollection<T>`, `IIterable<T>`, and `IIterator<T>` implemented by `Deque<T>` and `DequeIterator<T>`.
- [Collections Utility](collections_util.md) — Provides `Collections::to_string<T>` used by `Deque<T>.to_string()`.
- [Core Exceptions](../core/exceptions.md) — Defines `NoSuchElementException`, `IndexOutOfBoundsException`, and `OutOfMemoryException` thrown by `Deque<T>`.
- [Native Companion](../packaging/native_companion.md) — Documents the `__native_solixlib` boundary that pure-Solix collections like `Deque<T>` do not require.

### Used By / Referenced From
- [Collections Index](README.md) — Lists `Deque<T>` in the `solix.collections` module table.
- [Queue](queue.md) — Wraps `Deque<T>` directly as its private backing storage for FIFO operations.
