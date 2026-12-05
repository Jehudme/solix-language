# `solix.collections` — Linked List

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/LinkedList.slx`](../../../../libraries/solixlib/src/collections/LinkedList.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`LinkedList<T>`, `LinkedListNode<T>`, and `LinkedListIterator<T>` in `package solix.collections;` implement a doubly linked sequence conforming to [`IList<T>`](interfaces.md), [`IDeque<T>`](interfaces.md), [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). Unlike [`List<T>`](list.md), which stores elements in a contiguous resizable array, `LinkedList<T>` allocates one `LinkedListNode<T>` per element, providing $O(1)$ insertion and removal at both ends without array reallocation or element shifting.

All three classes are implemented in pure Solix bytecode with no `__native_solixlib` FFI backing. Because doubly linked lists inherently form bidirectional pointer pairs (`next_node` and `previous_node`), naive strong references in both directions would create reference cycles under Solix Automatic Reference Counting (ARC). `LinkedListNode<T>` avoids this cycle by holding a strong `next_node` reference forward and a `weak` `previous_node` reference backward, while `~LinkedList()` invokes `clear()` to sever every link deterministically on destruction.

> [!IMPORTANT]
> `LinkedListNode<T>::previous_node` is declared `weak`, and `~LinkedList()` calls `clear()` to walk the chain and null out `next_node` and `previous_node` on every node. This prevents ARC reference cycles and stack-overflow chains during deep list deallocation.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `head_node` / `tail_node` / `element_count` | `LinkedListNode<T>` / `int32` | — | Public doubly-linked head/tail node references and element count. |
| `LinkedList()` / `LinkedList(T[] initial_items)` / `~LinkedList()` | `LinkedList<T>` / — | — | Constructs empty or array-seeded list; destructor calls `clear()` iteratively. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries length/emptiness or iteratively unlinks every node. |
| `add_first` / `push_front` / `add_last` / `push_back` / `add` | `void` | — | Prepends or appends a node in $O(1)$ time. |
| `remove_first` / `pop_front` / `remove_last` / `pop_back` | `T` | `NoSuchElementException` | Unlinks and returns the head or tail element in $O(1)$ time. |
| `peek_first()` / `peek_last()` | `T` | `NoSuchElementException` | Inspects the head or tail value without removal. |
| `get(int32)` / `set(int32, T)` / `insert(int32, T)` / `remove_at(int32)` | `T` / `void` | `IndexOutOfBoundsException` | Indexed node traversal from nearest end (`head_node` or `tail_node`). |
| `remove(T)` / `index_of(T)` / `contains(T)` | `bool` / `int32` / `bool` | — | Linear search or first-match unlink via `Collections::are_equal`. |
| `to_array()` / `reverse()` / `iterator()` / `to_string()` | `T[]` / `void` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Copies elements, reverses links in place, iterates, or formats as string. |
| `filter` / `map<U>` / `for_each` | `LinkedList<T>` / `LinkedList<U>` / `void` | `ArgumentNullException` (`filter`, `map`) | Functional transformation and traversal helpers. |

## Internal Representation & ARC Ownership

Each element resides in a `LinkedListNode<T>` exposing three public fields: `public T value;`, `public weak LinkedListNode<T> previous_node;`, and `public LinkedListNode<T> next_node;`. `LinkedList<T>` itself exposes `public LinkedListNode<T> head_node;`, `public LinkedListNode<T> tail_node;`, and `public int32 element_count;`.

```solix
public class LinkedListNode<T> {
    public T value;
    public weak LinkedListNode<T> previous_node;
    public LinkedListNode<T> next_node;

    public LinkedListNode(T initial_value);
}
```

When nodes are detached in `remove_first()`, `remove_last()`, or `remove_at()`, `LinkedList<T>` explicitly nulls both `next_node` and `previous_node` on the detached node and updates neighboring links before decrementing `element_count`. In `clear()` (and therefore `~LinkedList()`), `LinkedList<T>` walks iteratively from `head_node`, clearing `next_node` and `previous_node` on every node and setting `head_node = null`, `tail_node = null`, and `element_count = 0`. Iterative unlinking ensures that even very long lists are torn down in $O(n)$ heap-safe steps without recursive destructor chains.

## Constructors & Deque Operations

`LinkedList<T>` provides two constructors: `public LinkedList()` creates an empty list (`head_node = null`, `tail_node = null`, `element_count = 0`), and `public LinkedList(T[] initial_items)` appends each element from `initial_items` via `add_last` when `initial_items != null`.

Double-ended queue operations run in $O(1)$ time. `add_first(T item)` and its alias `push_front(T item)` link a new node at `head_node`; `add_last(T item)`, `push_back(T item)`, and `ICollection::add(T item)` link a new node at `tail_node`. `remove_first()` / `pop_front()` and `remove_last()` / `pop_back()` detach and return the front or back element, throwing [`NoSuchElementException`](../core/exceptions.md) when the list is empty. `peek_first()` and `peek_last()` return the front or back value without modifying the list, also throwing `NoSuchElementException` on an empty list.

```solix
public LinkedList();
public LinkedList(T[] initial_items);
~LinkedList();

public void add_first(T item);
public void add_last(T item);
public void push_front(T item);
public void push_back(T item);
public T remove_first();
public T remove_last();
public T pop_front();
public T pop_back();
public T peek_first();
public T peek_last();
```

## Positional Access, Search & Functional Methods

For `IList<T>` operations, `LinkedList<T>` uses a private `node_at(int32 index)` helper that validates `0 <= index < this.element_count` (throwing `IndexOutOfBoundsException` otherwise) and traverses from `head_node` when `index < this.element_count / 2` or backward from `tail_node` otherwise, bounding traversal to at most $\lfloor n/2 \rfloor$ hops. `get(int32 index)` returns `node_at(index).value`, and `set(int32 index, T item)` replaces and returns the previous value. `insert(int32 index, T item)` accepts `0 <= index <= this.element_count` (throwing `IndexOutOfBoundsException` outside that range), delegating endpoints to `add_first`/`add_last` and splicing a new node before `node_at(index)` for interior positions. `remove_at(int32 index)` similarly delegates endpoints to `remove_first`/`remove_last` and unlinks interior nodes.

Value search and conversion operate linearly from `head_node`: `index_of(T item)` compares values with [`Collections::are_equal<T>`](collections_util.md) and returns `-1` if absent; `contains(T item)` checks `index_of(item) != -1`; `remove(T item)` removes the first matching index via `remove_at`; and `to_array()` copies all elements into a `T[this.element_count]` array. `reverse()` flips `previous_node` and `next_node` pointers across every node in place and swaps `head_node` and `tail_node`.

```solix
public int32 size();
public bool is_empty();
public void clear();
public void add(T item);
public T get(int32 index);
public T set(int32 index, T item);
public void insert(int32 index, T item);
public T remove_at(int32 index);
public bool remove(T item);
public int32 index_of(T item);
public bool contains(T item);
public T[] to_array();
public void reverse();
public LinkedList<T> filter(bool(*)(T) predicate);
public LinkedList<U> map<U>(U(*)(T) transform);
public void for_each(void(*)(T) action);
public IIterator<T> iterator();
public String to_string();
```

`filter(bool(*)(T) predicate)` and `map<U>(U(*)(T) transform)` throw [`ArgumentNullException`](../core/exceptions.md) if their callback is `null`, returning a newly allocated `LinkedList<T>` or `LinkedList<U>` respectively. `for_each(void(*)(T) action)` returns immediately as a no-op if `action == null`. `to_string()` delegates to `Collections::to_string<T>(this)`.

## Iteration Semantics

`IIterator<T> iterator()` returns `new LinkedListIterator<T>(this.head_node)`. `LinkedListIterator<T>` holds a strong reference to `current_node`, returning `current_node != null` from `has_next()` and advancing `current_node = current_node.next_node` in `next()`, or throwing `NoSuchElementException("Iterator exhausted")` when `current_node == null`.

```solix
public class LinkedListIterator<T> implements IIterator<T> {
    public LinkedListIterator(LinkedListNode<T> head_node);
    public bool has_next();
    public T next();
}
```

> [!WARNING]
> Because `LinkedListIterator<T>` advances along live `next_node` links, calling `clear()` or detaching the iterator's `current_node` during traversal nulls `current_node.next_node` and terminates iteration prematurely.

## Example

The following `GL-0011`-compliant example exercises deque operations (`add_first`, `add_last`, `remove_first`), reversal, and forward iteration on `LinkedList<String>`.

```solix
package example.collections.linked_list;

import solix.collections.IIterator;
import solix.collections.LinkedList;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        LinkedList<String> queue_items = new LinkedList<String>();
        queue_items.add_last(new String("second"));
        queue_items.add_first(new String("first"));
        queue_items.add_last(new String("third"));

        String removed_head = queue_items.remove_first();
        Console::println(new String("Removed: ") + removed_head);

        queue_items.reverse();
        IIterator<String> cursor = queue_items.iterator();
        while (cursor.has_next()) {
            Console::println(cursor.next());
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Collections Index`](README.md) — Parent `solix.collections` category overview.
- [`Interfaces`](interfaces.md) — Defines `IList<T>`, `IDeque<T>`, `ICollection<T>`, `IIterable<T>`, and `IIterator<T>`.
- [`Collections Utilities`](collections_util.md) — Provides `Collections::are_equal` and `Collections::to_string`.
- [`Core Exceptions`](../core/exceptions.md) — Defines `ArgumentNullException`, `IndexOutOfBoundsException`, and `NoSuchElementException`.

### Used By / Referenced From
- [`Collections Index`](README.md) — Indexes `linked_list.md` under `solix.collections`.
- [`List`](list.md) — Contrasts contiguous array-backed storage against node-linked storage.
