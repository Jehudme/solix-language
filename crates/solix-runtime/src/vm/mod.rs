//! Register-based virtual machine execution engine and instruction dispatch.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod control;
pub mod debug;
pub mod engine;
pub mod fast;
pub mod fiber;
#[cfg(all(
    feature = "jit",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
))]
pub mod jit;
pub mod platform_thread;
pub mod snapshot;
pub mod thread;

pub use control::{ManagedRuntime, RuntimeController, RuntimeLifecycleState};
pub use snapshot::{SNAPSHOT_HEADER_SIZE, SNAPSHOT_MAGIC, SNAPSHOT_VERSION};

/// Restores `SOLIX_RESOURCE_ROOT` and `SOLIX_CONTAINER_KIND` when VM execution finishes.
pub struct ScopedContainerEnvGuard {
    prev_resource_root: Option<std::ffi::OsString>,
    set_resource_root: bool,
    prev_container_kind: Option<std::ffi::OsString>,
    set_container_kind: bool,
}

impl ScopedContainerEnvGuard {
    /// Installs `SOLIX_RESOURCE_ROOT` and `SOLIX_CONTAINER_KIND` if not already present.
    pub fn install(resource_root: Option<&std::path::Path>, container_kind: Option<&str>) -> Self {
        let prev_resource_root = std::env::var_os("SOLIX_RESOURCE_ROOT");
        let mut set_resource_root = false;
        if prev_resource_root.is_none()
            && let Some(root) = resource_root
        {
            unsafe {
                std::env::set_var("SOLIX_RESOURCE_ROOT", root);
            }
            set_resource_root = true;
        }

        let prev_container_kind = std::env::var_os("SOLIX_CONTAINER_KIND");
        let mut set_container_kind = false;
        if prev_container_kind.is_none()
            && let Some(kind) = container_kind
        {
            unsafe {
                std::env::set_var("SOLIX_CONTAINER_KIND", kind);
            }
            set_container_kind = true;
        }

        Self {
            prev_resource_root,
            set_resource_root,
            prev_container_kind,
            set_container_kind,
        }
    }
}

impl Drop for ScopedContainerEnvGuard {
    fn drop(&mut self) {
        if self.set_resource_root {
            unsafe {
                match &self.prev_resource_root {
                    Some(prev) => std::env::set_var("SOLIX_RESOURCE_ROOT", prev),
                    None => std::env::remove_var("SOLIX_RESOURCE_ROOT"),
                }
            }
        }
        if self.set_container_kind {
            unsafe {
                match &self.prev_container_kind {
                    Some(prev) => std::env::set_var("SOLIX_CONTAINER_KIND", prev),
                    None => std::env::remove_var("SOLIX_CONTAINER_KIND"),
                }
            }
        }
    }
}

pub use debug::{DebugSignal, VmDebugHook};
pub use engine::{VirtualMachine, VmTelemetry};
pub use thread::{ThreadManager, ThreadPriority, ThreadState, VmThreadHandle};
