//! Cross-platform OS thread attribute helpers (priority, name, CPU affinity, CPU time).
//!
//! Isolated leaf module encapsulating platform `unsafe` syscalls so the rest of the thread
//! subsystem remains safe Rust (`GL-0011`).

#![deny(unsafe_op_in_unsafe_fn)]

use crate::vm::thread::ThreadPriority;

/// Captured OS-level thread handle valid while the underlying OS thread is alive.
#[derive(Debug, Clone, Copy)]
pub struct PlatformThreadHandle {
    #[cfg(target_os = "linux")]
    pthread_handle: libc::pthread_t,
    #[cfg(target_os = "linux")]
    kernel_tid: libc::pid_t,
    #[cfg(target_os = "macos")]
    pthread_handle: libc::pthread_t,
    #[cfg(target_os = "windows")]
    win_thread_id: u32,
}

// SAFETY: `PlatformThreadHandle` stores opaque OS thread identifiers (`pthread_t`, `pid_t`, Win32 TID)
// which are safe to send/share across threads (including musl where `pthread_t` is `*mut c_void`).
unsafe impl Send for PlatformThreadHandle {}
// SAFETY: `PlatformThreadHandle` is `Copy` and contains only opaque OS thread identifiers.
unsafe impl Sync for PlatformThreadHandle {}

/// Captures the calling OS thread's platform handle.
#[must_use]
pub fn current_platform_thread_handle() -> PlatformThreadHandle {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `pthread_self()` and `syscall(SYS_gettid)` are thread-safe read-only queries.
        let pthread_handle = unsafe { libc::pthread_self() };
        // SAFETY: `SYS_gettid` takes no arguments and returns the caller's Linux TID.
        let kernel_tid = unsafe { libc::syscall(libc::SYS_gettid) as libc::pid_t };
        PlatformThreadHandle {
            pthread_handle,
            kernel_tid,
        }
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `pthread_self()` is always safe on the calling thread.
        let pthread_handle = unsafe { libc::pthread_self() };
        PlatformThreadHandle { pthread_handle }
    }
    #[cfg(target_os = "windows")]
    {
        // SAFETY: `GetCurrentThreadId` has no preconditions and returns the Win32 TID.
        let win_thread_id = unsafe { windows_ffi::GetCurrentThreadId() };
        PlatformThreadHandle { win_thread_id }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        PlatformThreadHandle {}
    }
}

/// Applies a thread name to the target OS thread dynamically at runtime (best-effort).
pub fn apply_os_thread_name(handle: Option<PlatformThreadHandle>, thread_name: &str) -> bool {
    let Some(platform_handle) = handle else {
        return false;
    };
    #[cfg(target_os = "linux")]
    {
        // Linux limits `pthread_setname_np` to 15 bytes + NUL terminator.
        let mut byte_len = 0usize;
        let truncated: String = thread_name
            .chars()
            .filter(|ch| *ch != '\0')
            .take_while(|ch| {
                let next_len = byte_len + ch.len_utf8();
                if next_len <= 15 {
                    byte_len = next_len;
                    true
                } else {
                    false
                }
            })
            .collect();
        let Ok(c_name) = std::ffi::CString::new(truncated) else {
            return false;
        };
        // SAFETY: `platform_handle.pthread_handle` is live while the thread is registered, and `c_name` is NUL-terminated.
        let status =
            unsafe { libc::pthread_setname_np(platform_handle.pthread_handle, c_name.as_ptr()) };
        status == 0
    }
    #[cfg(target_os = "macos")]
    {
        let current = current_platform_thread_handle();
        if current.pthread_handle != platform_handle.pthread_handle {
            // macOS `pthread_setname_np` only accepts the calling thread.
            return false;
        }
        let Ok(c_name) = std::ffi::CString::new(thread_name.replace('\0', "")) else {
            return false;
        };
        // SAFETY: `c_name` is NUL-terminated and targets the current thread on macOS.
        let status = unsafe { libc::pthread_setname_np(c_name.as_ptr()) };
        status == 0
    }
    #[cfg(target_os = "windows")]
    {
        let _ = (platform_handle, thread_name);
        false
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (platform_handle, thread_name);
        false
    }
}

/// Applies an OS scheduling priority to a live thread dynamically at runtime (best-effort).
pub fn apply_os_thread_priority(
    handle: Option<PlatformThreadHandle>,
    priority: ThreadPriority,
) -> bool {
    let Some(platform_handle) = handle else {
        return false;
    };
    #[cfg(target_os = "linux")]
    {
        let nice_val = match priority {
            ThreadPriority::Idle => 19,
            ThreadPriority::Lowest => 10,
            ThreadPriority::BelowNormal => 5,
            ThreadPriority::Normal => 0,
            ThreadPriority::AboveNormal => -5,
            ThreadPriority::Highest => -10,
            ThreadPriority::TimeCritical => -19,
        };
        // SAFETY: `setpriority(PRIO_PROCESS, tid, nice_val)` adjusts the Linux thread's nice value.
        let result = unsafe {
            libc::setpriority(
                libc::PRIO_PROCESS,
                platform_handle.kernel_tid as libc::id_t,
                nice_val,
            )
        };
        result == 0
    }
    #[cfg(target_os = "windows")]
    {
        let win_prio = match priority {
            ThreadPriority::Idle => -15,
            ThreadPriority::Lowest => -2,
            ThreadPriority::BelowNormal => -1,
            ThreadPriority::Normal => 0,
            ThreadPriority::AboveNormal => 1,
            ThreadPriority::Highest => 2,
            ThreadPriority::TimeCritical => 15,
        };
        // SAFETY: Opens, sets priority on, and closes the Win32 thread handle.
        unsafe {
            let raw_handle = windows_ffi::OpenThread(0x0020, 0, platform_handle.win_thread_id);
            if raw_handle.is_null() {
                return false;
            }
            let ok = windows_ffi::SetThreadPriority(raw_handle, win_prio) != 0;
            windows_ffi::CloseHandle(raw_handle);
            ok
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (platform_handle, priority);
        false
    }
}

/// Pins the target OS thread to the specified logical CPU core IDs (best-effort).
pub fn apply_os_thread_affinity(handle: Option<PlatformThreadHandle>, cpu_cores: &[i32]) -> bool {
    if cpu_cores.is_empty() {
        return false;
    }
    let Some(platform_handle) = handle else {
        return false;
    };
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `cpu_set_t` is zeroed via `CPU_ZERO` and populated only with valid non-negative core IDs.
        unsafe {
            let mut cpu_set: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_ZERO(&mut cpu_set);
            let mut valid_count = 0usize;
            for &core_id in cpu_cores {
                if core_id >= 0 && (core_id as usize) < libc::CPU_SETSIZE as usize {
                    libc::CPU_SET(core_id as usize, &mut cpu_set);
                    valid_count += 1;
                }
            }
            if valid_count == 0 {
                return false;
            }
            let status = libc::sched_setaffinity(
                platform_handle.kernel_tid,
                std::mem::size_of::<libc::cpu_set_t>(),
                &cpu_set,
            );
            status == 0
        }
    }
    #[cfg(target_os = "windows")]
    {
        let mut mask: usize = 0;
        let bits = std::mem::size_of::<usize>() * 8;
        for &core_id in cpu_cores {
            if core_id >= 0 && (core_id as usize) < bits {
                mask |= 1usize << (core_id as usize);
            }
        }
        if mask == 0 {
            return false;
        }
        // SAFETY: Opens, sets affinity mask on, and closes the Win32 thread handle.
        unsafe {
            let raw_handle =
                windows_ffi::OpenThread(0x0020 | 0x0040, 0, platform_handle.win_thread_id);
            if raw_handle.is_null() {
                return false;
            }
            let prev = windows_ffi::SetThreadAffinityMask(raw_handle, mask);
            windows_ffi::CloseHandle(raw_handle);
            prev != 0
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (platform_handle, cpu_cores);
        false
    }
}

/// Returns cumulative CPU time consumed by the calling OS thread in nanoseconds (best-effort).
#[must_use]
pub fn current_os_thread_cpu_time_ns() -> i64 {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        // SAFETY: `timespec` is filled by POSIX `clock_gettime(CLOCK_THREAD_CPUTIME_ID)`.
        unsafe {
            let mut spec: libc::timespec = std::mem::zeroed();
            if libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut spec) == 0 {
                return (spec.tv_sec as i64)
                    .saturating_mul(1_000_000_000)
                    .saturating_add(spec.tv_nsec as i64);
            }
        }
        0
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        0
    }
}

#[cfg(target_os = "windows")]
mod windows_ffi {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetCurrentThreadId() -> u32;
        pub fn OpenThread(
            desired_access: u32,
            inherit_handle: i32,
            thread_id: u32,
        ) -> *mut core::ffi::c_void;
        pub fn SetThreadPriority(thread_handle: *mut core::ffi::c_void, priority: i32) -> i32;
        pub fn SetThreadAffinityMask(
            thread_handle: *mut core::ffi::c_void,
            affinity_mask: usize,
        ) -> usize;
        pub fn CloseHandle(object_handle: *mut core::ffi::c_void) -> i32;
    }
}
