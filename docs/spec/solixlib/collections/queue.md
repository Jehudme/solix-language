# `solix.collections` — Queue

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Queue.slx`](../../../../libraries/solixlib/src/collections/Queue.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Queue<T>` is a generic First-In, First-Out (FIFO) collection in `package solix.collections;` that implements [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). It models a standard single-ended queue where elements enter at the back via `enqueue` (or `add`) and exit from the front via `dequeue`.

Rather than duplicating ring-buffer index arithmetic, `Queue<T>` is implemented as a lightweight adapter around a private [`Deque<T>`](deque.md) instance (`inner_deque`). Every queue operation delegates directly to `inner_deque`, inheriting its $O(1)$ amortized back insertion, $O(1)$ worst-case front removal, automatic doubling up to `1073741824` elements, and deterministic ARC reference release via `default(T)` slot zeroing.

> [!NOTE]
> `Queue<T>` is a **pure Solix** wrapper over `Deque<T>` and makes no `__native_solixlib` FFI calls (see [Native Companion](../packaging/native_companion.md)). Exception behavior and capacity growth limits match `Deque<T>` exactly.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Queue()` / `Queue(int32 initial_capacity)` | `Queue<T>` | — | Constructs a FIFO queue backed by `Deque<T>`. |
| `enqueue(T item)` / `add(T item)` | `void` | `OutOfMemoryException` (beyond `2^30`) | Appends `item` to the back of the queue in amortized $O(1)$. |
| `dequeue()` / `peek()` | `T` | `NoSuchElementException` | Removes and returns (`dequeue`) or inspects (`peek`) the front element. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries count/emptiness or clears all elements. |
| `contains(T item)` / `remove(T item)` | `bool` | — | Linear membership check or first-match removal. |
| `to_array()` / `iterator()` / `to_string()` | `T[]` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Copies elements in FIFO order, opens iterator, or formats as string. |

## Backing Storage & Generic Constraints

Because `Queue<T>` stores its elements inside `private Deque<T> inner_deque`, it inherits all generic constraints and ARC ownership semantics from [`Deque<T>`](deque.md). Type parameter `T` has no compile-time interface bounds; `T` must support `default(T)` for slot clearing inside `Deque<T>`, and `contains(T item)` / `remove(T item)` rely on `==` comparison semantics.

By restricting the public surface to FIFO operations (`enqueue`, `dequeue`, `peek`) plus standard `ICollection<T>` / `IIterable<T>` members, `Queue<T>` prevents callers from accidentally mutating the front or indexing arbitrary offsets while preserving ring-buffer efficiency.

## Constructors & Public API

### Constructors

`Queue<T>` provides two constructors that forward directly to `Deque<T>`:

```solix
public Queue()
public Queue(int32 initial_capacity)
```

`Queue()` initializes `inner_deque` with the default `Deque<T>` capacity of `16` elements. `Queue(int32 initial_capacity)` forwards `initial_capacity` to `new Deque<T>(initial_capacity)`, which clamps any value below `4` up to `4`.

### FIFO & Collection Methods

```solix
public int32 size()
public bool is_empty()
public void clear()
public void enqueue(T item)
public void add(T item)
public T dequeue()
public T peek()
public bool contains(T item)
public bool remove(T item)
public T[] to_array()
public IIterator<T> iterator()
public String to_string()
```

`enqueue(T item)` and `add(T item)` both call `inner_deque.add_last(item)`, appending `item` to the tail of the queue in $O(1)$ amortized time. `dequeue()` calls `inner_deque.remove_first()`, removing and returning the oldest element in $O(1)$ worst-case time while zeroing the vacated slot in the underlying ring buffer. `peek()` calls `inner_deque.peek_first()` to inspect the front element without removing it in $O(1)$ time.

`size()` and `is_empty()` report the element count in $O(1)$ time. `clear()` delegates to `inner_deque.clear()`, releasing all ARC references in $O(\text{capacity})$ time. `contains(T item)` and `remove(T item)` scan from front to back in $O(N)$ time, with `remove` deleting the first matching occurrence and shifting trailing elements. `to_array()` returns a new `T[]` snapshot ordered from front to back in $O(N)$ time. `iterator()` returns `inner_deque.iterator()` (a [`DequeIterator<T>`](deque.md) yielding elements from front to back), and `to_string()` formats the queue via [`Collections::to_string<T>(this)`](collections_util.md).

## Complexity & Error Handling

`enqueue`, `add`, `dequeue`, `peek`, `size`, and `is_empty` execute in $O(1)$ time ($O(1)$ amortized on insertion when `inner_deque` doubles). `contains`, `remove`, `to_array`, and `to_string` execute in $O(N)$ time, and `clear` executes in $O(\text{capacity})$ time.

> [!WARNING]
> Calling `dequeue()` or `peek()` on an empty `Queue<T>` delegates to `Deque<T>` and throws `NoSuchElementException("Deque is empty")`. Exceeding the maximum backing capacity of `1073741824` elements throws `OutOfMemoryException`.

## Usage Example

```solix
package example.collections;

import solix.collections.IIterator;
import solix.collections.Queue;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        Queue<String> job_queue = new Queue<String>(8);
        job_queue.enqueue(new String("compile"));
        job_queue.enqueue(new String("link"));
        job_queue.enqueue(new String("package"));

        String next_job = job_queue.peek();
        String completed_job = job_queue.dequeue();
        Console::println("Next: " + next_job + ", Dequeued: " + completed_job);

        IIterator<String> queue_cursor = job_queue.iterator();
        while (queue_cursor.has_next()) {
            Console::println(queue_cursor.next());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview indexing all `solix.collections` types.
- [Deque](deque.md) — Backing ring-buffer implementation (`inner_deque`) powering all `Queue<T>` operations.
- [Collection Interfaces](interfaces.md) — Defines `ICollection<T>`, `IIterable<T>`, and `IIterator<T>` implemented by `Queue<T>`.
- [Collections Utility](collections_util.md) — Provides `Collections::to_string<T>` used by `Queue<T>.to_string()`.
- [Core Exceptions](../core/exceptions.md) — Defines `NoSuchElementException` and `OutOfMemoryException` propagated from `Deque<T>`.

### Used By / Referenced From
- [Collections Index](README.md) — Lists `Queue<T>` in the `solix.collections` module table.
