//! Byte-addressed virtual memory subsystem and segregated free-list allocator.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod arc;
pub mod cycle_collector;
pub mod deallocator;
pub mod heap;
pub mod layout;
pub mod shared_buffer;

pub use arc::{dec_ref, inc_ref};
pub use cycle_collector::CycleCollector;
pub use deallocator::FreeListManager;
pub use heap::{HeapTelemetry, LiveAllocationInfo, VirtualHeap};
pub use layout::{
    ALIGNMENT, BlockHeader, BlockTag, GcColor, HEADER_SIZE, MAX_REF_COUNT, align_up,
    can_contain_references,
};
pub use shared_buffer::SharedHeapBuffer;
