# `IndexOutOfBoundsException` (`solix.core.IndexOutOfBoundsException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown when an array, string, or collection index falls outside valid bounds. Default message: `"Index was outside the bounds of the array or collection."`.

## Extra Fields

- `public int32 requested_index` (default `0`)
- `public int32 lower_bound` (default `0`)
- `public int32 upper_bound` (default `0`)

## Constructors

- `public IndexOutOfBoundsException()`
- `public IndexOutOfBoundsException(string message)`
- `public IndexOutOfBoundsException(string message, int32 requested_index, int32 lower_bound, int32 upper_bound)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `IndexOutOfBoundsException` in the hierarchy.
