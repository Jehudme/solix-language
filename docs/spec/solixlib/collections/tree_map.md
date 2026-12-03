# `solix.collections` — Tree Map

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/TreeMap.slx`](../../../../../libraries/solixlib/src/collections/TreeMap.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Balanced ordered tree map with `weak` parent references (`TreeMap`).

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `TreeMap<K, V>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `int32 size()`
- `bool is_empty()`
- `void clear()`
- `bool contains_key(K lookup_key)`
- `bool contains_value(V target_value)`
- `V get(K lookup_key)`
- `V get_or_default(K lookup_key, V default_val)`
- `void put(K insert_key, V insert_value)`
- `V remove(K target_key)`
- `K first_key()`
- `K last_key()`
- `K floor_key(K target_key)`
- `K ceiling_key(K target_key)`
- `K lower_key(K target_key)`
- `K higher_key(K target_key)`
- `List<K> keys()`
- `List<V> values()`
- `List<KeyValuePair<K, V>> entries()`
- `void for_each(void(*)`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Collections Index](README.md) — Parent module category.
