# `solix.collections` — Circular Buffer

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/CircularBuffer.slx`](../../../../libraries/solixlib/src/collections/CircularBuffer.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`CircularBuffer<T>` is a generic, fixed-capacity FIFO ring buffer in `package solix.collections;` implementing [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). Unlike [`Deque<T>`](deque.md) and [`Queue<T>`](queue.md), which dynamically double their backing array as elements accumulate, `CircularBuffer<T>` allocates a single `T[] storage` array once at construction and never reallocates.

When the buffer reaches `capacity()` (`is_full() == true`), subsequent `write(T item)` or `add(T item)` calls do not throw or resize; instead, they **overwrite the oldest element** at `head_cursor` and advance both `head_cursor` and `tail_cursor` together modulo `storage.length`. Under Solix's deterministic ARC memory model, overwriting an old slot replaces the previous reference immediately, and `read()`, `remove()`, and `clear()` assign `default(T)` to vacated slots so released objects are finalized without waiting for wrap-around.

> [!NOTE]
> `CircularBuffer<T>` and `CircularBufferIterator<T>` are implemented **100% in pure Solix** with no `__native_solixlib` FFI dependency (see [Native Companion](../packaging/native_companion.md)).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `CircularBuffer(int32 fixed_capacity)` | `CircularBuffer<T>` | — | Allocates a fixed-size ring buffer (`<= 0` clamps to `1`). |
| `capacity()` / `size()` / `is_empty()` / `is_full()` | `int32` / `bool` | — | Queries fixed ring capacity, active element count, emptiness, or full state. |
| `write(T item)` / `add(T item)` | `void` | — | Appends `item`, silently overwriting the oldest slot when `is_full()`. |
| `read()` / `peek()` | `T` | `NoSuchElementException` | Removes and returns (`read`) or inspects (`peek`) the oldest element. |
| `get(int32 index)` | `T` | `IndexOutOfBoundsException` | Returns the logical `index`-th element from oldest (`0`) to newest (`size() - 1`). |
| `contains(T item)` / `remove(T item)` | `bool` | — | Linear membership check or first-match removal preserving FIFO order. |
| `clear()` / `to_array()` | `void` / `T[]` | — | Clears all slots (`default(T)`) or snapshots elements in oldest-to-newest order. |
| `iterator()` / `to_string()` | `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Returns a `CircularBufferIterator<T>` or formatted string representation. |

## Ring-Buffer Semantics & Generic Constraints

`CircularBuffer<T>` imposes no compile-time interface constraints on `T`, though `T` must support `default(T)` for slot zeroing and `==` for `contains(T item)` and `remove(T item)`. State is tracked through `head_cursor` (oldest element), `tail_cursor` (next free write slot when not full), and `total_count` (`0 <= total_count <= storage.length`).

When `is_full()` is `false`, `write(T item)` stores `item` at `tail_cursor`, advances `tail_cursor = (tail_cursor + 1) % storage.length`, and increments `total_count`. When `is_full()` is `true`, `write(T item)` overwrites `storage[head_cursor]`, advances `head_cursor = (head_cursor + 1) % storage.length`, sets `tail_cursor = head_cursor`, and leaves `total_count` unchanged at `storage.length`.

> [!IMPORTANT]
> **Silent Overwrite on Full:** `CircularBuffer<T>` is designed for bounded telemetry, sliding windows, and audio/event streams where retaining the most recent `capacity()` items is required. If overwriting old items is undesirable, check `is_full()` before calling `write(item)` or use [`Queue<T>`](queue.md) instead.

## Constructors & Public API

### Constructor

```solix
public CircularBuffer(int32 fixed_capacity)
```

`CircularBuffer(int32 fixed_capacity)` clamps any `fixed_capacity` less than `1` up to `1`, allocates `new T[fixed_capacity]`, and initializes `head_cursor`, `tail_cursor`, and `total_count` to `0`.

### Capacity, Write, Read & Collection Methods

```solix
public int32 capacity()
public int32 size()
public bool is_empty()
public bool is_full()
public void clear()
public void write(T item)
public void add(T item)
public T read()
public T peek()
public T get(int32 index)
public bool contains(T item)
public bool remove(T item)
public T[] to_array()
public IIterator<T> iterator()
public String to_string()
```

`capacity()` returns `storage.length`, `size()` returns `total_count`, `is_empty()` returns `total_count == 0`, and `is_full()` returns `total_count == storage.length`—all in $O(1)$ time. `clear()` zeroes every slot in `storage` with `default(T)` and resets `head_cursor`, `tail_cursor`, and `total_count` to `0` in $O(\text{capacity})$ time.

`write(T item)` and its alias `add(T item)` insert `item` at the tail (overwriting the oldest element if full) in $O(1)$ worst-case time. `read()` removes and returns the oldest element at `head_cursor` in $O(1)$ time, writing `default(T)` into the vacated slot and throwing `NoSuchElementException("CircularBuffer is empty")` if `total_count == 0`. `peek()` returns `storage[head_cursor]` without removing it in $O(1)$ time, throwing `NoSuchElementException("CircularBuffer is empty")` when empty.

`get(int32 index)` validates `0 <= index < total_count`—throwing `IndexOutOfBoundsException("CircularBuffer index out of bounds", index, 0, total_count)` otherwise—and returns `storage[(head_cursor + index) % storage.length]` in $O(1)$ time. `contains(T item)` and `remove(T item)` scan logically from `0` to `total_count - 1` in $O(N)$ time, with `remove` shifting subsequent logical elements toward the head and zeroing the vacated tail slot. `to_array()` copies logical elements into a new `T[total_count]` array in $O(N)$ time, and `to_string()` delegates to [`Collections::to_string<T>(this)`](collections_util.md).

### Iteration (`CircularBufferIterator<T>`)

```solix
public class CircularBufferIterator<T> implements IIterator<T>
public CircularBufferIterator(CircularBuffer<T> buffer_ref)
public bool has_next()
public T next()
```

`iterator()` returns a `CircularBufferIterator<T>` that traverses logical indices `0..size()` from oldest (`head_cursor`) to newest. Calling `next()` when `has_next()` is `false` throws `NoSuchElementException("Iterator exhausted")`.

## Complexity & Error Behavior

`capacity`, `size`, `is_empty`, `is_full`, `write`, `add`, `read`, `peek`, and `get` execute in $O(1)$ worst-case time with zero heap allocations after construction. `contains`, `remove`, `to_array`, and `to_string` execute in $O(N)$ time, `clear` executes in $O(\text{capacity})$ time, and total space is fixed at $O(\text{capacity})$.

> [!WARNING]
> Calling `read()` or `peek()` on an empty buffer throws `NoSuchElementException("CircularBuffer is empty")`, and out-of-range `get(index)` throws `IndexOutOfBoundsException`.

## Usage Example

```solix
package example.collections;

import solix.collections.CircularBuffer;
import solix.collections.IIterator;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        CircularBuffer<int32> metric_ring = new CircularBuffer<int32>(3);
        metric_ring.write(10);
        metric_ring.write(20);
        metric_ring.write(30);
        metric_ring.write(40); // Overwrites 10

        Console::println("Oldest retained: " + String::from_int(metric_ring.peek()));
        int32 consumed_sample = metric_ring.read();
        Console::println("Read sample: " + String::from_int(consumed_sample));

        IIterator<int32> ring_cursor = metric_ring.iterator();
        while (ring_cursor.has_next()) {
            Console::println(String::from_int(ring_cursor.next()));
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview indexing all `solix.collections` types.
- [Collection Interfaces](interfaces.md) — Defines `ICollection<T>`, `IIterable<T>`, and `IIterator<T>` implemented by `CircularBuffer<T>` and `CircularBufferIterator<T>`.
- [Collections Utility](collections_util.md) — Provides `Collections::to_string<T>` used by `CircularBuffer<T>.to_string()`.
- [Core Exceptions](../core/exceptions.md) — Defines `NoSuchElementException` and `IndexOutOfBoundsException` thrown by `CircularBuffer<T>`.
- [Native Companion](../packaging/native_companion.md) — Documents the `__native_solixlib` boundary that pure-Solix `CircularBuffer<T>` does not require.

### Used By / Referenced From
- [Collections Index](README.md) — Lists `CircularBuffer<T>` in the `solix.collections` module table.
