# `solix.collections` — Bit Set

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/BitSet.slx`](../../../../libraries/solixlib/src/collections/BitSet.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`BitSet` in `solix.collections` implements a dynamically growable, compact bit-vector backed by an `int64[]` word array (`storage_words`). Each 64-bit signed word stores 64 boolean flags indexed by non-negative `int32` bit positions, enabling dense flag sets, membership masks, sieve tables, and bitwise set algebra with a fraction of the memory footprint required by `List<bool>` or `HashSet<int32>`.

`BitSet` is authored in pure Solix bytecode and implements [`IStringable`](../core/README.md) without maintaining any `native` methods of its own. For word-level bit scanning and population counts—specifically `count_leading_zeros64`, `count_trailing_zeros64`, and `bit_count64`—it delegates to [`Primitives`](../core/primitives.md), which dispatches those scalar intrinsics to hardware-backed routines in `__native_solixlib`.

Under Solix's Automatic Reference Counting (ARC) model, a `BitSet` instance owns a single managed `int64[]` array reference (`storage_words`) containing unboxed 64-bit integers. Because it stores no object references, `BitSet` cannot form reference cycles and requires no custom `~BitSet()` destructor; when capacity grows, `ensure_word_capacity` allocates a new zero-padded `int64[]`, copies existing words, and drops the prior array reference deterministically.

> [!NOTE]
> Unlike `List<T>` or `HashSet<T>`, `BitSet` does not implement `ICollection<T>` or `IIterable<T>` because its elements are unboxed bit positions rather than generic `T` values. For generic unique integer sets backed by hash tables or balanced trees, see [`HashSet`](hash_set.md) and [`TreeSet`](tree_set.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `BitSet()` / `BitSet(int32 initial_bit_count)` | `BitSet` | `IllegalArgumentException` (negative count) | Constructs a bit vector with default (64-bit) or custom initial capacity. |
| `size()` / `length()` / `is_empty()` / `cardinality()` | `int32` / `bool` | — | Queries allocated bit capacity, logical highest-set-bit + 1, emptiness, or popcount. |
| `get(int32 bit_index)` | `bool` | `IndexOutOfBoundsException` (negative index) | Returns whether bit `bit_index` is set (`false` beyond allocated words). |
| `set(int32)` / `set_value(int32, bool)` / `clear(int32)` / `flip(int32)` | `void` | `IndexOutOfBoundsException`, `IllegalArgumentException` (capacity overflow) | Mutates a single bit, growing backing `int64[]` words as needed. |
| `clear_all()` | `void` | — | Zeroes all allocated `int64` words. |
| `and_with` / `and` / `or_with` / `or` / `xor_with` / `xor` / `and_not` | `void` | `IllegalArgumentException` (`null` operand or overflow) | Applies in-place bitwise set operations against `other_bitset`. |
| `next_set_bit(int32 from_index)` / `next_clear_bit(int32 from_index)` | `int32` | `IndexOutOfBoundsException` (negative index) | Scans forward from `from_index` for the next set (`-1` if none) or clear bit. |
| `to_string()` | `String` | — | Formats set bit indices as `"{i0, i1, ...}"`. |

## Constructors and Backing Word Growth

`BitSet` provides a default constructor and an explicit capacity constructor, both guaranteeing that at least one 64-bit word is allocated on construction:

```solix
public BitSet()
public BitSet(int32 initial_bit_count)
```

The no-argument constructor `BitSet()` allocates `new int64[1]` initialized to `0L`, giving an initial `size()` of `64` bits. The parameterized constructor `BitSet(int32 initial_bit_count)` validates that `initial_bit_count >= 0`, throwing `IllegalArgumentException` (`"BitSet size cannot be negative"`) otherwise. It computes `required_word_count` as `(initial_bit_count / 64) + ((initial_bit_count % 64 != 0) ? 1 : 0)`, clamps counts below `1` up to `1` (so `new BitSet(0)` still allocates one 64-bit word), and zeroes every slot.

Mutating operations that target a bit beyond the current `storage_words.length * 64` capacity (`set`, `flip`, `or_with`, `xor_with`) invoke the private `ensure_word_capacity(int32 required_words)` helper. This helper doubles the current word array length, clamps growth at `1073741824` (`2^30`) words if doubling overflows or exceeds that ceiling, ensures the result is at least `required_words` (throwing `IllegalArgumentException` on negative `required_words` or `new_word_count < 0`), copies existing words, and zeroes the newly allocated tail words. Read-only queries (`get`, `next_set_bit`, `next_clear_bit`) and bit-clearing calls (`clear`) never reallocate `storage_words` when given an out-of-range index.

## Capacity, Length, and Cardinality Queries

Four inspection methods report allocated capacity, logical highest-bit extent, emptiness, and population count:

```solix
public int32 size()
public int32 length()
public bool is_empty()
public int32 cardinality()
```

`size()` returns `this.storage_words.length * 64`, reflecting the total number of bits currently addressable without reallocating `storage_words`. By contrast, `length()` returns the logical bit-length—one plus the index of the highest set bit, or `0` when all bits are clear—by scanning `storage_words` from the highest word downward and computing `(word_index * 64) + (64 - Primitives::count_leading_zeros64(word_value))` on the first non-zero word.

`cardinality()` sums `Primitives::bit_count64(this.storage_words[word_index])` across all allocated words to return the exact count of `true` bits. `is_empty()` returns `this.cardinality() == 0`, evaluating to `true` even if `size()` is greater than `64` from prior allocations.

## Single-Bit Access and Mutation

Individual bits are read, set, cleared, and toggled by non-negative `int32` bit indices:

```solix
public bool get(int32 bit_index)
public void set(int32 bit_index)
public void set_value(int32 bit_index, bool bit_value)
public void clear(int32 bit_index)
public void clear_all()
public void flip(int32 bit_index)
```

Every indexed method (`get`, `set`, `clear`, `flip`, and `set_value` by delegation) checks `if (bit_index < 0)` and throws `IndexOutOfBoundsException` (`"Bit index cannot be negative"`). Inside a word at `bit_index / 64`, the target bit mask is `1L << (bit_index % 64)`.

`get(bit_index)` returns `false` without resizing when `bit_index / 64 >= this.storage_words.length`. Similarly, `clear(bit_index)` is a no-op without resizing when the target word lies past `storage_words.length`. `set(bit_index)` and `flip(bit_index)` call `ensure_word_capacity(word_index + 1)` before applying `|` or `^`, respectively. `set_value(bit_index, bit_value)` delegates to `set(bit_index)` when `bit_value` is `true` and `clear(bit_index)` when `false`. `clear_all()` resets every existing word in `storage_words` to `0L` while preserving the allocated word capacity.

## In-Place Bitwise Set Algebra

`BitSet` supports in-place intersection, union, symmetric difference, and set-difference against another `BitSet`:

```solix
public void and_with(BitSet other_bitset)
public void and(BitSet other_bitset)
public void or_with(BitSet other_bitset)
public void or(BitSet other_bitset)
public void xor_with(BitSet other_bitset)
public void xor(BitSet other_bitset)
public void and_not(BitSet other_bitset)
```

Every bitwise algebra method validates `if (other_bitset == null)` and throws `IllegalArgumentException` (`"BitSet cannot be null"`). The short-named `and`, `or`, and `xor` methods delegate directly to `and_with`, `or_with`, and `xor_with`, providing both fluent-style and explicit verb names with identical behavior.

`and_with` computes the bitwise AND across `min(this.storage_words.length, other_bitset.storage_words.length)` words and zeroes all higher words in `this.storage_words`, because bits beyond `other_bitset`'s allocated words are implicitly `0`. `or_with` and `xor_with` first call `ensure_word_capacity(other_bitset.storage_words.length)` so `this` expands if `other_bitset` holds more words, then apply `|` or `^` word by word. `and_not` clears bits in `this` that are set in `other_bitset` (`this & (~other)`) over the common word prefix, leaving any higher words in `this` untouched.

## Bit Scanning and String Formatting

Forward scanning and string rendering allow callers to iterate over set or clear bit positions in $O(\text{words})$ time without testing every bit index individually:

```solix
public int32 next_set_bit(int32 from_index)
public int32 next_clear_bit(int32 from_index)
public String to_string()
```

Both `next_set_bit` and `next_clear_bit` throw `IndexOutOfBoundsException` (`"from_index cannot be negative"`) if `from_index < 0`. In `next_set_bit(from_index)`, if `from_index / 64 >= this.storage_words.length`, the method returns `-1`. Otherwise, it masks out bits below `from_index % 64` in the starting word using `(~0L) << (from_index % 64)` and scans forward across remaining words, returning `(word_index * 64) + Primitives::count_trailing_zeros64(word_value)` on the first non-zero word or `-1` if no set bit exists at or above `from_index`.

In `next_clear_bit(from_index)`, if `from_index / 64 >= this.storage_words.length`, the method returns `from_index` immediately because all bits beyond the allocated word array are implicitly `0`. Otherwise, it inverts each word (`~word`), masks the starting word with `(~0L) << (from_index % 64)`, and returns the first set bit of the inverted word via `Primitives::count_trailing_zeros64`; if every allocated bit from `from_index` onward is `1`, it returns `this.storage_words.length * 64`.

`to_string()` implements `IStringable` by iterating with `next_set_bit(0)` and `next_set_bit(set_bit_index + 1)`, formatting the active indices into a `StringBuilder` as a braced, comma-separated ascending list (for example `"{1, 5, 64}"`, or `"{}"` when empty).

> [!TIP]
> Iterate over all active flags in a `BitSet` using a `for` loop driven by `next_set_bit`: start at `next_set_bit(0)` and advance with `next_set_bit(bit_index + 1)` while `bit_index >= 0`. This visits only set bits and avoids scanning zeroed gaps.

## Usage Example

```solix
package bitset_demo;

import solix.collections.BitSet;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        BitSet primary_flags = new BitSet(128);
        primary_flags.set(1);
        primary_flags.set(5);
        primary_flags.set(70);

        BitSet secondary_flags = new BitSet();
        secondary_flags.set(5);
        secondary_flags.set(12);
        secondary_flags.flip(12);

        primary_flags.or_with(secondary_flags);
        Console::println("Flags: " + primary_flags.to_string());
        Console::println("Cardinality: " + String::from_int(primary_flags.cardinality()));
        Console::println("Logical length: " + String::from_int(primary_flags.length()));

        int32 current_bit = primary_flags.next_set_bit(0);
        while (current_bit >= 0) {
            Console::println("Active bit: " + String::from_int(current_bit));
            current_bit = primary_flags.next_set_bit(current_bit + 1);
        }

        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview organizing all `solix.collections` containers and utilities.
- [`Primitives`](../core/primitives.md) — Provides `count_leading_zeros64`, `count_trailing_zeros64`, and `bit_count64` intrinsics used for `length`, `cardinality`, `next_set_bit`, and `next_clear_bit`.
- [`StringBuilder`](../core/string_builder.md) — Used internally by `BitSet::to_string` to assemble braced index lists without quadratic string concatenation.
- [`solix.core`](../core/README.md) — Supplies `IStringable`, `String`, `IllegalArgumentException`, and `IndexOutOfBoundsException`.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `BitSet` as the compact bit-vector container in `solix.collections`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `BitSet` within the pure Solix standard library collections overview.
