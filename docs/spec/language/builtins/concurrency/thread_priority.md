# `ThreadPriority` (`solix.core.ThreadPriority`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Enumerates OS scheduling priority hints accepted by `Thread::set_priority(ThreadPriority)` and returned by `Thread::get_priority()`.

## Variants

```solix
public enum ThreadPriority {
    Idle,         // 0
    Lowest,       // 1
    BelowNormal,  // 2
    Normal,       // 3
    AboveNormal,  // 4
    Highest,      // 5
    TimeCritical  // 6
}
```

> [!NOTE]
> Applying elevated priorities may require OS permissions and returns `false` if the platform rejects the request.

---

## References

### Uses / Redirects To
- [Thread](thread.md): Exposes `get_priority()` and `set_priority(...)`.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `ThreadPriority` in the concurrency catalog.
