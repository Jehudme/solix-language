# `solix.core` — Interfaces

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Interfaces.slx`](../../../../libraries/solixlib/src/core/Interfaces.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `Interfaces.slx` module in `package solix.core;` declares the five foundational behavioral contracts of the Solix Standard Library (`solixlib`): `IStringable`, `IHashable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>`. These interfaces establish uniform protocols for diagnostic string formatting, 32-bit hash computation, structural equality, total ordering, and object cloning so generic containers and algorithms can operate over user-defined classes without hard-coding concrete types.

All five interfaces are pure Solix declarations with zero `__native_solixlib` FFI backing. Because interfaces declare method signatures without instance storage fields, implementing them introduces no extra heap fields or Automatic Reference Counting (ARC) overhead beyond the virtual dispatch table entry on the implementing class. Callers and containers inspect interface conformance dynamically via `instanceof` checks or statically through generic type constraints.

> [!NOTE]
> Collection-specific structural interfaces (`IIterator<T>`, `IIterable<T>`, `IReadOnlyCollection<T>`, `ICollection<T>`, `IList<T>`, `IDeque<T>`, `ISet<T>`, `IMap<K, V>`) are defined separately in [`solix.collections` Interfaces](../collections/interfaces.md), which extends `IStringable` for container formatting.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `IStringable.to_string()` | `String` | — | Returns a human-readable `String` representation of the implementing object. |
| `IHashable.hash_code()` | `int32` | — | Computes a deterministic 32-bit hash code consistent with `equals`. |
| `IEquatable<T>.equals(T other)` | `bool` | — | Tests structural value equality against `other` (`false` for `null`). |
| `IComparable<T>.compare_to(T other)` | `int32` | — | Computes total ordering (`< 0`, `0`, or `> 0`) against `other`. |
| `ICloneable<T>.clone()` | `T` | — | Returns a shallow or deep copy of the implementing instance. |

## Stringification and Hashing Contracts

`IStringable` and `IHashable` define zero-argument instance protocols for text rendering and hash-table indexing:

```solix
public interface IStringable {
    String to_string();
}

public interface IHashable {
    int32 hash_code();
}
```

Classes implementing `IStringable` return a [`String`](string.md) representation from `to_string()`. Standard wrappers such as [`Optional<T>`](optional.md), [`Result<T, E>`](result.md), [`StringBuilder`](string_builder.md), and every `IReadOnlyCollection<T>` and `IMap<K, V>` implementation conform to `IStringable`, allowing `String::from_any` and collection formatters to render nested objects consistently.

Classes implementing `IHashable` compute a 32-bit signed integer hash via `hash_code()`. In [`HashMap<K, V>`](../collections/hash_map.md) (and [`HashSet<T>`](../collections/hash_set.md) by delegation), key hashing checks `instanceof String` first, then `instanceof IHashable`, masking the result with `& 0x7FFFFFFF` to clear the sign bit before computing the bucket modulo; types that do not implement `IHashable` fall back to [`Primitives::hash_any`](primitives.md).

> [!IMPORTANT]
> Any type that implements both `IHashable` and `IEquatable<T>` **MUST** uphold the hash-equality invariant: if `first.equals(second)` returns `true`, then `first.hash_code()` and `second.hash_code()` **MUST** return identical `int32` values. Violating this invariant causes [`HashMap`](../collections/hash_map.md) and [`HashSet`](../collections/hash_set.md) lookups to probe the wrong bucket.

## Equality, Ordering, and Cloning Contracts

The remaining three interfaces are generic over a target type parameter `T` (written `TargetType` in user implementations per `GL-0011` hygiene):

```solix
public interface IEquatable<T> {
    bool equals(T other);
}

public interface IComparable<T> {
    int32 compare_to(T other);
}

public interface ICloneable<T> {
    T clone();
}
```

`IEquatable<T>` defines structural value equality via `bool equals(T other)`. When `other` is `null` or logically unequal, implementations should return `false` rather than throwing. Both `HashMap::check_keys_equal` and [`Collections::are_equal`](../collections/collections_util.md) check `instanceof IEquatable` after reference identity (`==`), `null` checks, and `String` specialization.

`IComparable<T>` defines a total ordering contract via `int32 compare_to(T other)`. Implementations must return a negative `int32` when `this` precedes `other`, `0` when `this` is order-equivalent to `other`, and a positive `int32` when `this` follows `other`. Ordered containers such as [`TreeMap<K, V>`](../collections/tree_map.md) and [`TreeSet<T>`](../collections/tree_set.md), as well as sorting and binary search routines in [`Algorithms`](../collections/algorithms.md), dispatch to `compare_to` whenever no custom comparator function pointer is supplied.

`ICloneable<T>` defines `T clone()` for producing a shallow or deep copy of an instance. Under ARC, returning a freshly allocated copy ensures mutations to the clone do not alias the original object's mutable state.

## Usage Example

```solix
package examples.core.interfaces;

import solix.collections.HashMap;
import solix.collections.TreeSet;
import solix.core.ICloneable;
import solix.core.IComparable;
import solix.core.IEquatable;
import solix.core.IHashable;
import solix.core.IStringable;
import solix.core.String;
import solix.io.Console;

public class VersionTag implements IStringable, IHashable, IEquatable<VersionTag>, IComparable<VersionTag>, ICloneable<VersionTag> {
    public int32 major_version;
    public int32 minor_version;

    public VersionTag(int32 major_num, int32 minor_num) {
        this.major_version = major_num;
        this.minor_version = minor_num;
    }

    public String to_string() {
        return new String("v" + this.major_version + "." + this.minor_version);
    }

    public int32 hash_code() {
        return (this.major_version * 31) + this.minor_version;
    }

    public bool equals(VersionTag other_tag) {
        if (other_tag == null) {
            return false;
        }
        return this.major_version == other_tag.major_version && this.minor_version == other_tag.minor_version;
    }

    public int32 compare_to(VersionTag other_tag) {
        if (other_tag == null) {
            return 1;
        }
        if (this.major_version != other_tag.major_version) {
            return this.major_version - other_tag.major_version;
        }
        return this.minor_version - other_tag.minor_version;
    }

    public VersionTag clone() {
        return new VersionTag(this.major_version, this.minor_version);
    }
}

public class Main {
    public static int32 main() {
        VersionTag first_tag = new VersionTag(1, 4);
        VersionTag second_tag = first_tag.clone();
        VersionTag third_tag = new VersionTag(2, 0);

        HashMap<VersionTag, String> release_notes = new HashMap<VersionTag, String>();
        release_notes.put(first_tag, new String("Initial release"));
        Console::println(release_notes.get(second_tag));

        TreeSet<VersionTag> sorted_tags = new TreeSet<VersionTag>();
        sorted_tags.add(third_tag);
        sorted_tags.add(first_tag);
        Console::println(sorted_tags.to_string());
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview indexing `Interfaces.slx`.
- [`String`](string.md) — Documents the `String` class returned by `IStringable::to_string()` and implementing all five core interfaces.
- [`Primitives`](primitives.md) — Documents `Primitives::hash_any`, the fallback used by `HashMap` when keys do not implement `IHashable`.

### Used By / Referenced From
- [Core Index](README.md) — Lists `interfaces.md` as the normative specification for the five behavioral contracts in `solix.core`.
- [`solix.collections` Interfaces](../collections/interfaces.md) — Extends `IStringable` in `IReadOnlyCollection<T>` and `IMap<K, V>`.
- [`HashMap`](../collections/hash_map.md) — Uses `IHashable` and `IEquatable<K>` for key hashing and bucket equality checks.
- [`TreeMap`](../collections/tree_map.md) — Uses `IComparable<K>` for default key ordering in AVL tree rebalancing and lookups.
