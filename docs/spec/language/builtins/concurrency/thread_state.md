# `ThreadState` (`solix.core.ThreadState`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Enumerates the observable lifecycle states returned by `Thread::get_state()`.

## Variants

```solix
public enum ThreadState {
    New,        // 0: Created, not yet started
    Running,    // 1: Actively executing
    Sleeping,   // 2: Blocked in sleep/sleep_ns/sleep_until
    Waiting,    // 3: Parked in join, lock acquisition, or ConditionVariable::wait
    Stopping,   // 4: Stage 1 cooperative cancellation requested
    Aborting,   // 5: Stage 2 forced abort in progress
    Terminated  // 6: Execution finished (terminal state)
}
```

---

## References

### Uses / Redirects To
- [Thread](thread.md): Returns `ThreadState` from `get_state()`.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `ThreadState` in the concurrency catalog.
