# `solix.collections` — Algorithms

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Algorithms.slx`](../../../../libraries/solixlib/src/collections/Algorithms.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `Algorithms` class in `solix.collections` provides static, in-place sequence manipulation, sorting, binary search, extrema selection, and sequence predicate routines over [`List<T>`](list.md) and specialized primitive lists (`List<int32>`, `List<int64>`, `List<float64>`). By factoring these algorithms out of individual container classes, `solixlib` keeps `List<T>` focused on dynamic array storage while offering reusable $O(N \log N)$ average-case sorting and $O(\log N)$ binary search across both primitive and comparator-driven generic lists.

`Algorithms` is implemented entirely in pure Solix bytecode with no `native` methods or internal mutable state. Primitive overloads (`sort_int32`, `sort_int64`, `sort_float64`, `binary_search_int32`, `binary_search_int64`) operate directly on unboxed numeric elements using `<`, `<=`, and `==` comparisons, whereas generic routines (`sort<T>`, `binary_search<T>`, `min<T>`, `max<T>`, `is_sorted<T>`, `equals<T>`) accept function-pointer callbacks (`int32(*)(T, T)` comparators or `bool(*)(T, T)` equality predicates).

Because every `Algorithms` routine mutates or inspects an existing `List<T>` through its public `size()`, `get()`, and `set()` methods, Automatic Reference Counting (ARC) ownership remains strictly managed by the target `List<T>`. Swapping or overwriting slots via `list.set(...)` transfers references cleanly without leaking or bypassing container retain/release invariants, and all methods guard against `null` list arguments cleanly.

> [!NOTE]
> `List<T>::sort` delegates to `Algorithms::sort<T>` when ordering elements with a comparator; see [`List`](list.md) for container-level methods and [`Collections`](collections_util.md) for `are_equal` and `to_string`.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Algorithms::reverse<T>(List<T> list)` | `void` | — | Reverses elements of `list` in place (no-op if `null` or size `< 2`). |
| `Algorithms::swap<T>(List<T> list, int32 first_index, int32 second_index)` | `void` | `IndexOutOfBoundsException` (via `List`) | Swaps two elements by index in place. |
| `Algorithms::fill<T>(List<T> list, T value)` | `void` | — | Overwrites every index in `list` with `value`. |
| `Algorithms::copy<T>(List<T> source, List<T> destination)` | `void` | — | Copies `min(source.size(), destination.size())` elements from `source` to `destination`. |
| `Algorithms::sort_int32` / `sort_int64` / `sort_float64` | `void` | — | In-place quicksort over specialized numeric `List` types. |
| `Algorithms::sort<T>(List<T> list, int32(*)(T, T) comparator)` | `void` | — | In-place generic quicksort using `comparator`. |
| `Algorithms::binary_search_int32` / `binary_search_int64` / `binary_search<T>` | `int32` | — | Binary search over a sorted `List`; returns index or `-1` if absent. |
| `Algorithms::min<T>` / `max<T>` | `T` | — | Scans `list` for minimum or maximum element (`default(T)` if `null`/empty). |
| `Algorithms::equals<T>(List<T>, List<T>, bool(*)(T, T))` | `bool` | — | Element-wise equality comparison across two lists. |
| `Algorithms::is_sorted<T>(List<T>, int32(*)(T, T))` | `bool` | — | Returns `true` if `list` is non-decreasing under `comparator`. |
| `Algorithms::shuffle<T>(List<T> list)` | `void` | — | In-place Fisher-Yates shuffle over `list`. |

## In-Place Sequence Manipulation

Five static generic methods reorder, overwrite, or copy elements within [`List<T>`](list.md) instances:

```solix
public static void reverse<T>(List<T> list)
public static void swap<T>(List<T> list, int32 first_index, int32 second_index)
public static void fill<T>(List<T> list, T value)
public static void copy<T>(List<T> source, List<T> destination)
public static void shuffle<T>(List<T> list)
```

`reverse<T>` is a no-op when `list == null`; otherwise it exchanges elements from both ends (`0` and `list.size() - 1`) inward until the indices meet. `swap<T>` returns immediately if `list == null` and otherwise exchanges `first_index` and `second_index` via `list.get` and `list.set`, relying on `List<T>` to validate index bounds. `fill<T>` overwrites every valid index `0 ..< list.size()` with `value` when `list != null`.

`copy<T>` returns immediately if either `source == null` or `destination == null`. It computes `copy_count = min(source.size(), destination.size())` and copies elements `0 ..< copy_count` into `destination` without resizing `destination`. `shuffle<T>` returns immediately when `list == null || list.size() <= 1`; otherwise it walks backward from `list.size() - 1` down to `1`, computing `random_target = ((current_index * 1103515245 + 12345) & 0x7FFFFFFF) % (current_index + 1)` via a deterministic Linear Congruential step and swapping `current_index` with `random_target`.

> [!WARNING]
> `Algorithms::shuffle<T>` derives each swap target solely from `current_index` using fixed LCG constants (`1103515245`, `12345`) rather than a seeded PRNG state. As a result, shuffling any list of a given length produces the same deterministic permutation; use [`Random`](../math/random.md) when randomized or seeded permutations are required.

## QuickSort Sorting Routines

`Algorithms` exports three type-specialized sorters for numeric lists and one comparator-based generic sorter:

```solix
public static void sort_int32(List<int32> list)
public static void sort_int64(List<int64> list)
public static void sort_float64(List<float64> list)
public static void sort<T>(List<T> list, int32(*)(T, T) comparator)
```

All four methods return immediately if `list == null || list.size() <= 1`. Each delegates to an in-place recursive QuickSort using Lomuto partitioning: `partition_*` selects `list.get(high_index)` as the pivot, scans `low_index ..< high_index`, places every element `<= pivot_value` (or `comparator(element, pivot_value) <= 0` for `sort<T>`) before the partition boundary, swaps the pivot into `store_index + 1`, and recurses on the left and right subranges.

The comparator passed to `sort<T>` must follow standard three-way ordering conventions: returning a negative `int32` when the first argument precedes the second, `0` when equivalent, and a positive `int32` when the first follows the second. Because QuickSort uses Lomuto partitioning with the rightmost element as pivot, average-case runtime is $O(N \log N)$, worst-case runtime on already-sorted or reverse-sorted inputs is $O(N^2)$, and equal elements are not guaranteed to preserve their relative order (unstable sort).

## Binary Search Routines

Three static methods perform iterative binary search over ascending sorted lists:

```solix
public static int32 binary_search_int32(List<int32> list, int32 target_value)
public static int32 binary_search_int64(List<int64> list, int64 target_value)
public static int32 binary_search<T>(List<T> list, T target_value, int32(*)(T, T) comparator)
```

Each method returns `-1` if `list == null` or if `target_value` is not present. On non-null lists, the loop initializes `low_index = 0` and `high_index = list.size() - 1`, computes the overflow-safe midpoint `low_index + (high_index - low_index) / 2`, and narrows the search window in $O(\log N)$ steps until a matching element is found or `low_index > high_index`.

In `binary_search<T>`, `comparator(middle_value, target_value)` is evaluated with the list element as the first argument and `target_value` as the second: `0` returns `middle_index`, `< 0` advances `low_index = middle_index + 1`, and `> 0` lowers `high_index = middle_index - 1`. Callers must ensure the input list is already sorted in ascending order; searching an unsorted list yields undefined results.

## Extrema Selection and Sequence Predicates

Four additional generic routines compute extrema, compare two lists element-wise, and verify sort order:

```solix
public static T min<T>(List<T> list, int32(*)(T, T) comparator)
public static T max<T>(List<T> list, int32(*)(T, T) comparator)
public static bool equals<T>(List<T> first_list, List<T> second_list, bool(*)(T, T) equality_checker)
public static bool is_sorted<T>(List<T> list, int32(*)(T, T) comparator)
```

`min<T>` and `max<T>` return `default(T)` when `list == null || list.size() == 0`. Otherwise they initialize the candidate from index `0` and scan indices `1 ..< list.size()` linearly, updating the minimum when `comparator(candidate, minimum_element) < 0` and the maximum when `comparator(candidate, maximum_element) > 0`.

`equals<T>` returns `true` if both `first_list` and `second_list` are `null`, `false` if only one is `null` or their `size()` values differ, and otherwise tests each pair `0 ..< first_list.size()` with `equality_checker(first, second)`, returning `false` on the first mismatch. `is_sorted<T>` returns `true` for `null` or single-element lists, and otherwise checks every adjacent pair `(scan_index - 1, scan_index)`, returning `false` as soon as `comparator(prev, curr) > 0`.

## Usage Example

```solix
package algorithms_demo;

import solix.collections.Algorithms;
import solix.collections.Collections;
import solix.collections.List;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 compare_descending(int32 left_value, int32 right_value) {
        if (left_value > right_value) {
            return -1;
        }
        if (left_value < right_value) {
            return 1;
        }
        return 0;
    }

    public static int32 main() {
        List<int32> scores = new List<int32>();
        scores.add(42);
        scores.add(7);
        scores.add(99);
        scores.add(18);

        Algorithms::sort_int32(scores);
        Console::println("Sorted ascending: " + Collections::to_string<int32>(scores));

        int32 found_index = Algorithms::binary_search_int32(scores, 42);
        Console::println("Index of 42: " + String::from_int(found_index));

        Algorithms::sort<int32>(scores, Main::compare_descending);
        Console::println("Sorted descending: " + Collections::to_string<int32>(scores));

        int32 top_score = Algorithms::min<int32>(scores, Main::compare_descending);
        Console::println("First under descending order: " + String::from_int(top_score));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview organizing `Algorithms` alongside `solix.collections` containers.
- [`List`](list.md) — Target dynamic-array container mutated and queried by every `Algorithms` routine.
- [`Collections`](collections_util.md) — Companion static utility providing `are_equal<T>` and `to_string<T>`.
- [`Random`](../math/random.md) — SplitMix64 PRNG recommended when non-deterministic, seeded list shuffling is required.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `Algorithms` as the sorting, search, and sequence utility in `solix.collections`.
- [`List`](list.md) — Delegates `List::sort` and sequence operations to `Algorithms`.
