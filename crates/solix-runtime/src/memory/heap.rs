//! Virtual heap implementation with partitioned static and dynamic address spaces.

#![forbid(unsafe_code)]

use crate::exceptions::RuntimeError;
use crate::memory::deallocator::FreeListManager;
use crate::memory::layout::{ALIGNMENT, BlockHeader, BlockTag, HEADER_SIZE, align_up};
use crate::memory::shared_buffer::SharedHeapBuffer;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Allocation metadata record maintained for heap integrity and leak auditing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveAllocationInfo {
    /// Byte offset within the dynamic heap space.
    pub block_offset: usize,
    /// Total block capacity including the 8-byte header and padding.
    pub total_block_size: usize,
    /// Usable payload size requested by the allocator.
    pub payload_size: usize,
    /// Memory block classification tag.
    pub tag: BlockTag,
}

/// Telemetry metrics recorded across virtual heap memory operations.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HeapTelemetry {
    /// Currently allocated dynamic block bytes.
    pub current_allocated_bytes: usize,
    /// Peak allocated dynamic block bytes recorded.
    pub peak_allocated_bytes: usize,
    /// Total number of dynamic allocation operations processed.
    pub total_allocations_count: u64,
    /// Total number of dynamic deallocation operations processed.
    pub total_deallocations_count: u64,
    /// Number of active live objects.
    pub active_live_objects: usize,
}

/// Thread-local allocation buffer slab size (32 KB) carved from the shared heap.
const TLAB_SLAB_BYTES: usize = 32 * 1024;

/// Shared allocator metadata protected by a short mutex on TLAB refills, large allocations,
/// and cross-thread deallocations.
#[derive(Debug)]
struct SharedAllocatorState {
    free_list: FreeListManager,
    global_bump_cursor: usize,
    current_allocated_bytes: isize,
    peak_allocated_bytes: usize,
    total_allocations_count: u64,
    total_deallocations_count: u64,
    active_live_objects: isize,
    weak_tracker: Option<Box<WeakTracker>>,
    #[allow(clippy::box_collection)]
    in_flight_mt_destructors: Option<Box<std::collections::HashSet<u32>>>,
    unsplit_block_sizes: HashMap<u32, usize>,
    has_unsplit_or_weak: bool,
    active_tlabs: HashMap<u64, (usize, usize)>,
    next_tlab_id: u64,
}

impl SharedAllocatorState {
    fn new(dynamic_capacity: usize) -> Self {
        Self {
            free_list: FreeListManager::new_empty(dynamic_capacity),
            global_bump_cursor: 0,
            current_allocated_bytes: 0,
            peak_allocated_bytes: 0,
            total_allocations_count: 0,
            total_deallocations_count: 0,
            active_live_objects: 0,
            weak_tracker: None,
            in_flight_mt_destructors: None,
            unsplit_block_sizes: HashMap::new(),
            has_unsplit_or_weak: false,
            active_tlabs: HashMap::new(),
            next_tlab_id: 1,
        }
    }

    fn register_tlab(&mut self, slab_start: usize, slab_limit: usize) -> u64 {
        let id = self.next_tlab_id;
        self.next_tlab_id = self.next_tlab_id.wrapping_add(1).max(1);
        self.active_tlabs.insert(id, (slab_start, slab_limit));
        id
    }

    fn apply_local_deltas(
        &mut self,
        alloc_count: u64,
        dealloc_count: u64,
        live_delta: isize,
        bytes_delta: isize,
    ) {
        self.total_allocations_count += alloc_count;
        self.total_deallocations_count += dealloc_count;
        self.active_live_objects = self.active_live_objects.saturating_add(live_delta);
        self.current_allocated_bytes = self.current_allocated_bytes.saturating_add(bytes_delta);
        let non_negative_bytes = self.current_allocated_bytes.max(0) as usize;
        if non_negative_bytes > self.peak_allocated_bytes {
            self.peak_allocated_bytes = non_negative_bytes;
        }
    }
}

/// Outcome of attempting to claim MT last-reference destructor teardown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MtDtorClaim {
    Claimed(u32, BlockTag),
    Retry,
    AlreadyInFlight,
}

/// Byte-addressed virtual memory buffer partitioned into static and dynamic regions.
#[derive(Debug)]
pub struct VirtualHeap {
    /// Fixed-address shared byte buffer holding static variables and dynamic heap blocks.
    pub buffer: SharedHeapBuffer,
    /// Byte capacity reserved for static variables at the base of virtual memory.
    static_size: usize,
    /// Dynamic heap byte capacity following the static partition.
    dynamic_capacity: usize,
    /// Legacy safe mode flag (kept for compatibility).
    pub safe_mode: bool,
    /// Current thread-local bump allocation cursor (dynamic offset space).
    pub bump_cursor: usize,
    /// Upper bound (exclusive, dynamic offset space) of the current thread-local TLAB slab.
    tlab_limit: usize,
    /// Unique identifier for the current active TLAB slab in `shared_meta.active_tlabs` (`0` = none).
    tlab_id: u64,
    /// Monotonic epoch incremented whenever this thread's TLAB slab changes.
    tlab_epoch: u64,
    /// `true` when the active TLAB slab came directly from never-used `global_bump_cursor` memory
    /// (so no address in it can have a stale `freed_bits` bit set).
    tlab_is_fresh: bool,
    /// Thread-local O(1) intrusive quick-lists for size classes 8B..256B in 8-byte increments.
    pub quick_lists: [u32; 32],
    /// Number of blocks currently cached in each `quick_lists` bin (capped at `MAX_QUICK_LIST_PER_BIN`).
    pub quick_list_counts: [u16; 32],
    /// Local delta counters flushed to `shared_meta` on TLAB refill, telemetry, or drop.
    local_alloc_count: u64,
    local_dealloc_count: u64,
    local_live_delta: isize,
    local_bytes_delta: isize,
    local_peak_delta: isize,
    /// Shared allocator metadata across all threads sharing this heap.
    shared_meta: Arc<Mutex<SharedAllocatorState>>,
    /// Lock-free count of active unsplit blocks + weak-tracker enablement (`0` => no `shared_meta` lock on free).
    weak_or_unsplit_count: Arc<AtomicUsize>,
    /// Monotonic latch set to `true` before spawning the first worker OS thread.
    is_multithreaded: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
struct WeakTracker {
    next_generation: u64,
    live_targets: HashMap<u32, u64>,
    slot_generations: HashMap<u32, (u32, u64)>,
    slots_by_owner: HashMap<u32, Vec<u32>>,
}

impl VirtualHeap {
    /// Creates a new virtual heap with the specified static slot count and dynamic capacity.
    #[must_use]
    pub fn new(static_slots: u32, dynamic_capacity: usize) -> Self {
        let static_size = align_up(static_slots as usize * 8);
        let max_dynamic = (u32::MAX as usize).saturating_sub(static_size) & !7;
        let dynamic_capacity = align_up(dynamic_capacity).min(max_dynamic);
        let total_size = static_size + dynamic_capacity;
        let initial_tlab = dynamic_capacity.min(TLAB_SLAB_BYTES);
        let mut shared_state = SharedAllocatorState::new(dynamic_capacity);
        shared_state.global_bump_cursor = initial_tlab;
        let initial_tlab_id = if initial_tlab > 0 {
            shared_state.register_tlab(0, initial_tlab)
        } else {
            0
        };

        Self {
            buffer: SharedHeapBuffer::new_zeroed(total_size),
            static_size,
            dynamic_capacity,
            safe_mode: false,
            bump_cursor: 0,
            tlab_limit: initial_tlab,
            tlab_id: initial_tlab_id,
            tlab_epoch: 0,
            tlab_is_fresh: true,
            quick_lists: [0u32; 32],
            quick_list_counts: [0u16; 32],
            local_alloc_count: 0,
            local_dealloc_count: 0,
            local_live_delta: 0,
            local_bytes_delta: 0,
            local_peak_delta: 0,
            shared_meta: Arc::new(Mutex::new(shared_state)),
            weak_or_unsplit_count: Arc::new(AtomicUsize::new(0)),
            is_multithreaded: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Creates a per-thread heap handle sharing the exact same underlying buffer and allocator,
    /// initialized with an empty thread-local TLAB and empty quick-lists.
    #[must_use]
    pub fn clone_for_thread(&self) -> Self {
        Self {
            buffer: self.buffer.clone(),
            static_size: self.static_size,
            dynamic_capacity: self.dynamic_capacity,
            safe_mode: self.safe_mode,
            bump_cursor: 0,
            tlab_limit: 0,
            tlab_id: 0,
            tlab_epoch: 0,
            tlab_is_fresh: false,
            quick_lists: [0u32; 32],
            quick_list_counts: [0u16; 32],
            local_alloc_count: 0,
            local_dealloc_count: 0,
            local_live_delta: 0,
            local_bytes_delta: 0,
            local_peak_delta: 0,
            shared_meta: Arc::clone(&self.shared_meta),
            weak_or_unsplit_count: Arc::clone(&self.weak_or_unsplit_count),
            is_multithreaded: Arc::clone(&self.is_multithreaded),
        }
    }

    /// Enables multithreaded mode (atomic ARC refcounts and shared allocator synchronization).
    pub fn enable_multithreading(&self) {
        self.is_multithreaded.store(true, Ordering::Release);
    }

    /// Returns `true` if multithreaded mode has been activated.
    #[must_use]
    #[inline(always)]
    pub fn is_multithreaded(&self) -> bool {
        self.is_multithreaded.load(Ordering::Relaxed)
    }

    /// Returns a raw pointer to the `AtomicBool` byte for JIT inline checks.
    #[must_use]
    #[inline(always)]
    pub(crate) fn multithreaded_flag_ptr(&self) -> *const u8 {
        self.is_multithreaded.as_ptr().cast::<u8>()
    }

    /// Claims ownership of the last (`ref_count == 1`) destructor transition for `payload_addr`
    /// in MT mode, keeping `ref_count == 1` as a resurrection shield while the destructor executes.
    #[cold]
    #[inline(never)]
    pub fn try_claim_mt_destructor(
        &mut self,
        payload_addr: u32,
    ) -> Result<MtDtorClaim, RuntimeError> {
        let buffer = self.buffer.clone();
        let static_size = self.static_size;
        let mut meta = self.lock_meta();
        let Some(header) = Self::read_header_from_buffer(&buffer, static_size, payload_addr) else {
            return Err(Self::null_reference_error());
        };
        if header.ref_count == 0 {
            return Ok(MtDtorClaim::AlreadyInFlight);
        }
        if header.ref_count > 1 {
            return Ok(MtDtorClaim::Retry);
        }
        let set = meta
            .in_flight_mt_destructors
            .get_or_insert_with(|| Box::new(std::collections::HashSet::new()));
        if !set.insert(payload_addr) {
            return Ok(MtDtorClaim::AlreadyInFlight);
        }
        Ok(MtDtorClaim::Claimed(header.size, header.tag))
    }

    /// Releases the MT destructor claim and decrements the temporary `1` resurrection shield.
    /// Returns `true` if the object was resurrected (`new_rc > 0`) and must stay alive.
    #[cold]
    #[inline(never)]
    pub fn finish_mt_destructor_and_dec_ref(&mut self, payload_addr: u32) -> bool {
        let buffer = self.buffer.clone();
        let mut meta = self.lock_meta();
        if let Some(set) = meta.in_flight_mt_destructors.as_deref_mut() {
            set.remove(&payload_addr);
        }
        matches!(buffer.atomic_dec_ref(payload_addr, false), Ok((new_rc, _, _, _)) if new_rc > 0)
    }

    fn lock_meta(&self) -> std::sync::MutexGuard<'_, SharedAllocatorState> {
        self.shared_meta
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn flush_local_deltas_into(&mut self, meta: &mut SharedAllocatorState) {
        if self.local_peak_delta > 0 {
            let local_peak_abs = meta
                .current_allocated_bytes
                .saturating_add(self.local_peak_delta)
                .max(0) as usize;
            meta.peak_allocated_bytes = meta.peak_allocated_bytes.max(local_peak_abs);
            self.local_peak_delta = 0;
        }
        if self.local_alloc_count != 0
            || self.local_dealloc_count != 0
            || self.local_live_delta != 0
            || self.local_bytes_delta != 0
        {
            meta.apply_local_deltas(
                self.local_alloc_count,
                self.local_dealloc_count,
                self.local_live_delta,
                self.local_bytes_delta,
            );
            self.local_alloc_count = 0;
            self.local_dealloc_count = 0;
            self.local_live_delta = 0;
            self.local_bytes_delta = 0;
        }
    }

    /// Returns any unused tail of the local TLAB back to `meta.free_list` and writes a dead
    /// `BlockTag::Raw` header so linear heap walkers skip the gap cleanly.
    fn retire_tlab_into(&mut self, meta: &mut SharedAllocatorState) {
        if self.bump_cursor < self.tlab_limit {
            let remaining = self.tlab_limit - self.bump_cursor;
            if remaining >= HEADER_SIZE {
                let block_abs_addr = self.static_size + self.bump_cursor;
                let dead_header =
                    BlockHeader::new((remaining - HEADER_SIZE) as u32, BlockTag::Raw, 0);
                if self
                    .buffer
                    .write_at(block_abs_addr, &dead_header.to_bytes())
                    .is_ok()
                {
                    meta.free_list.deallocate(self.bump_cursor, remaining);
                }
            }
        }
        if self.tlab_id != 0 {
            meta.active_tlabs.remove(&self.tlab_id);
            self.tlab_id = 0;
        }
        self.bump_cursor = 0;
        self.tlab_limit = 0;
        self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
    }

    /// Flushes thread-local TLAB remainder, quick-lists, and stats back into shared heap state
    /// (must be called when a worker thread exits so no memory is stranded).
    pub fn flush_thread_local_state(&mut self) {
        self.flush_quick_lists_to_free_list();
        let shared = Arc::clone(&self.shared_meta);
        let mut meta = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.retire_tlab_into(&mut meta);
        self.flush_local_deltas_into(&mut meta);
    }

    /// Ensures the current thread has a TLAB with at least `min_bytes` remaining (or refills it).
    #[cfg(test)]
    pub(crate) fn ensure_tlab_for_jit(&mut self) -> (usize, usize) {
        self.ensure_tlab_for_jit_min(256)
    }

    #[cfg(test)]
    pub(crate) fn mark_tlab_reused_for_test(&mut self) {
        self.tlab_is_fresh = false;
    }

    /// Ensures the current thread has at least `min_bytes` remaining in its TLAB for JIT bump alloc.
    ///
    /// Prevents the 8-byte slab tail trap where `bump_cursor < tlab_limit` prevents refilling
    /// and forces every subsequent `quick_lists` pop onto the slow `rt_alloc_object` path.
    pub(crate) fn ensure_tlab_for_jit_min(&mut self, min_bytes: usize) -> (usize, usize) {
        let needed = min_bytes.max(1);
        if self.tlab_limit.saturating_sub(self.bump_cursor) < needed {
            let multithreaded = self.is_multithreaded();
            let shared = Arc::clone(&self.shared_meta);
            let mut meta = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.retire_tlab_into(&mut meta);
            if multithreaded {
                self.flush_quick_lists_into(&mut meta);
            }
            self.flush_local_deltas_into(&mut meta);
            if let Some((start, slab)) = meta.free_list.allocate_bounded(TLAB_SLAB_BYTES, 1) {
                self.bump_cursor = start;
                self.tlab_limit = start + slab;
                self.tlab_id = meta.register_tlab(start, start + slab);
                self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
                self.tlab_is_fresh = false;
            } else {
                // Reclaim thread-local quick-list blocks before advancing `global_bump_cursor`
                // into cold OS pages so allocation-heavy loops stay hot in L1/L2 cache.
                if !multithreaded {
                    self.flush_quick_lists_into(&mut meta);
                }
                if let Some((start, slab)) = meta.free_list.allocate_bounded(TLAB_SLAB_BYTES, 1) {
                    self.bump_cursor = start;
                    self.tlab_limit = start + slab;
                    self.tlab_id = meta.register_tlab(start, start + slab);
                    self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
                    self.tlab_is_fresh = false;
                } else {
                    let remaining_global = self
                        .dynamic_capacity
                        .saturating_sub(meta.global_bump_cursor);
                    let slab = remaining_global.min(TLAB_SLAB_BYTES);
                    if slab > 0 {
                        let start = meta.global_bump_cursor;
                        meta.global_bump_cursor += slab;
                        self.bump_cursor = start;
                        self.tlab_limit = start + slab;
                        self.tlab_id = meta.register_tlab(start, start + slab);
                        self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
                        self.tlab_is_fresh = true;
                    }
                }
            }
            // Do NOT bulk-zero reused slabs here or clear `freed_bits` across the whole slab:
            // - JIT `AllocObject`/`AllocArray`/`AllocTuple` zero their own payloads exactly once.
            // - Interpreter `VirtualHeap::allocate` zeroes reused bump allocations when
            //   `!self.tlab_is_fresh`.
            // - Each allocation clears its own exact `payload_addr` bit in `freed_bits`.
        }
        (self.bump_cursor, self.tlab_limit)
    }

    #[inline(always)]
    pub(crate) fn tlab_is_fresh(&self) -> bool {
        self.tlab_is_fresh
    }

    #[inline(always)]
    fn mark_freed_addr(&self, payload_addr: u32) {
        if self.is_multithreaded() {
            self.buffer.mark_freed(payload_addr);
        } else {
            self.buffer.mark_freed_relaxed(payload_addr);
        }
    }

    #[inline(always)]
    fn clear_freed_addr(&self, payload_addr: u32) {
        if self.is_multithreaded() {
            self.buffer.clear_freed(payload_addr);
        } else {
            self.buffer.clear_freed_relaxed(payload_addr);
        }
    }

    /// Registers or clears generation-validated weak tracking for a weak field slot.
    ///
    /// Lock ordering: acquires `shared_meta` BEFORE inspecting the target header/`freed_bits` so
    /// concurrent `deallocate` (`invalidate_weak_on_free_into`) cannot race between the liveness
    /// check and `WeakTracker` registration.
    #[cold]
    #[inline(never)]
    pub fn record_weak_slot(&mut self, owner_addr: u32, slot_addr: u32, target_addr: u32) {
        let buffer = self.buffer.clone();
        let static_size = self.static_size;
        let mut meta = self.lock_meta();
        if target_addr == 0 {
            if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                tracker.slot_generations.remove(&slot_addr);
            }
            return;
        }
        let target_is_live = !buffer.is_freed(target_addr)
            && Self::read_header_from_buffer(&buffer, static_size, target_addr)
                .is_some_and(|header| header.tag != BlockTag::Raw && header.ref_count > 0);
        if !meta.has_unsplit_or_weak {
            meta.has_unsplit_or_weak = true;
            self.weak_or_unsplit_count.fetch_add(1, Ordering::Release);
        }
        let tracker = meta.weak_tracker.get_or_insert_with(|| {
            Box::new(WeakTracker {
                next_generation: 1,
                live_targets: HashMap::new(),
                slot_generations: HashMap::new(),
                slots_by_owner: HashMap::new(),
            })
        });
        let owner_slots = tracker.slots_by_owner.entry(owner_addr).or_default();
        if !owner_slots.contains(&slot_addr) {
            owner_slots.push(slot_addr);
        }
        if target_is_live {
            let target_generation = *tracker.live_targets.entry(target_addr).or_insert_with(|| {
                let assigned = tracker.next_generation;
                tracker.next_generation = tracker.next_generation.wrapping_add(1).max(1);
                assigned
            });
            tracker
                .slot_generations
                .insert(slot_addr, (target_addr, target_generation));
        } else {
            // Target is already dead; bind an invalid generation token so reads yield null.
            tracker.slot_generations.insert(slot_addr, (target_addr, 0));
        }
    }

    /// Atomically swaps a weak field slot in MT mode and updates `WeakTracker` under `shared_meta`
    /// so concurrent `validate_weak_slot` readers cannot observe a new pointer before its generation
    /// is recorded.
    #[cold]
    #[inline(never)]
    pub fn write_weak_slot_mt(
        &mut self,
        owner_addr: u32,
        slot_addr: u32,
        target_addr: u32,
        raw_val: u64,
    ) -> Result<u64, RuntimeError> {
        let buffer = self.buffer.clone();
        let static_size = self.static_size;
        let mut meta = self.lock_meta();
        let old_raw = buffer.atomic_swap_u64(slot_addr as usize, raw_val)?;
        if target_addr == 0 {
            if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                tracker.slot_generations.remove(&slot_addr);
            }
            return Ok(old_raw);
        }
        let target_is_live = !buffer.is_freed(target_addr)
            && Self::read_header_from_buffer(&buffer, static_size, target_addr)
                .is_some_and(|header| header.tag != BlockTag::Raw && header.ref_count > 0);
        if !meta.has_unsplit_or_weak {
            meta.has_unsplit_or_weak = true;
            self.weak_or_unsplit_count.fetch_add(1, Ordering::Release);
        }
        let tracker = meta.weak_tracker.get_or_insert_with(|| {
            Box::new(WeakTracker {
                next_generation: 1,
                live_targets: HashMap::new(),
                slot_generations: HashMap::new(),
                slots_by_owner: HashMap::new(),
            })
        });
        let owner_slots = tracker.slots_by_owner.entry(owner_addr).or_default();
        if !owner_slots.contains(&slot_addr) {
            owner_slots.push(slot_addr);
        }
        if target_is_live {
            let target_generation = *tracker.live_targets.entry(target_addr).or_insert_with(|| {
                let assigned = tracker.next_generation;
                tracker.next_generation = tracker.next_generation.wrapping_add(1).max(1);
                assigned
            });
            tracker
                .slot_generations
                .insert(slot_addr, (target_addr, target_generation));
        } else {
            tracker.slot_generations.insert(slot_addr, (target_addr, 0));
        }
        Ok(old_raw)
    }

    /// Atomically validates a weak slot target and retains it while holding `shared_meta`,
    /// eliminating the TOCTOU window between validation and caller retention.
    #[cold]
    #[inline(never)]
    pub fn validate_and_retain_weak_slot(&mut self, slot_addr: u32, raw_target_addr: u32) -> bool {
        let mut buffer = self.buffer.clone();
        let static_size = self.static_size;
        let mut meta = self.lock_meta();
        let Some((recorded_target, recorded_gen)) = meta
            .weak_tracker
            .as_deref()
            .and_then(|tracker| tracker.slot_generations.get(&slot_addr).copied())
        else {
            return false;
        };
        if recorded_target != raw_target_addr || recorded_gen == 0 {
            if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                tracker.slot_generations.remove(&slot_addr);
            }
            return false;
        }
        let matching_gen = meta
            .weak_tracker
            .as_deref()
            .and_then(|tracker| tracker.live_targets.get(&raw_target_addr).copied())
            == Some(recorded_gen);
        let is_live = matching_gen
            && !buffer.is_freed(raw_target_addr)
            && Self::read_header_from_buffer(&buffer, static_size, raw_target_addr)
                .is_some_and(|header| header.tag != BlockTag::Raw && header.ref_count > 0);
        if is_live {
            if self.is_multithreaded() {
                if buffer.atomic_inc_ref(raw_target_addr).is_err() {
                    if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                        tracker.slot_generations.remove(&slot_addr);
                    }
                    return false;
                }
            } else if let Some(mut header) =
                Self::read_header_from_buffer(&buffer, static_size, raw_target_addr)
            {
                if header.ref_count == crate::memory::layout::MAX_REF_COUNT {
                    return true;
                }
                if header.ref_count >= crate::memory::layout::MAX_REF_COUNT.saturating_sub(1) {
                    if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                        tracker.slot_generations.remove(&slot_addr);
                    }
                    return false;
                }
                header.ref_count += 1;
                let header_start = raw_target_addr as usize - HEADER_SIZE;
                let bytes = header.to_bytes();
                let _ = buffer.write_at(header_start, &bytes);
            }
            return true;
        }
        if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
            tracker.slot_generations.remove(&slot_addr);
        }
        false
    }

    /// Returns `true` if `slot_addr` points to a still-live weak target with matching generation.
    /// Returns `false` and clears stale slot tracking if the target was freed or its address reused.
    ///
    /// Lock ordering: holds `shared_meta` across both `WeakTracker` lookup and header/`freed_bits`
    /// verification to prevent TOCTOU races with concurrent deallocation/reallocation.
    #[cold]
    #[inline(never)]
    pub fn validate_weak_slot(&mut self, slot_addr: u32, raw_target_addr: u32) -> bool {
        let buffer = self.buffer.clone();
        let static_size = self.static_size;
        let mut meta = self.lock_meta();
        let Some((recorded_target, recorded_gen)) = meta
            .weak_tracker
            .as_deref()
            .and_then(|tracker| tracker.slot_generations.get(&slot_addr).copied())
        else {
            return false;
        };
        if recorded_target != raw_target_addr || recorded_gen == 0 {
            if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
                tracker.slot_generations.remove(&slot_addr);
            }
            return false;
        }
        let matching_gen = meta
            .weak_tracker
            .as_deref()
            .and_then(|tracker| tracker.live_targets.get(&raw_target_addr).copied())
            == Some(recorded_gen);
        let is_live = matching_gen
            && !buffer.is_freed(raw_target_addr)
            && Self::read_header_from_buffer(&buffer, static_size, raw_target_addr)
                .is_some_and(|header| header.tag != BlockTag::Raw && header.ref_count > 0);
        if !is_live && let Some(tracker) = meta.weak_tracker.as_deref_mut() {
            tracker.slot_generations.remove(&slot_addr);
        }
        is_live
    }

    fn read_header_from_buffer(
        buffer: &SharedHeapBuffer,
        static_size: usize,
        payload_addr: u32,
    ) -> Option<BlockHeader> {
        let addr = payload_addr as usize;
        if addr < static_size + HEADER_SIZE || addr > buffer.len() {
            return None;
        }
        let size = buffer
            .atomic_u32_ref(addr - HEADER_SIZE)
            .ok()?
            .load(Ordering::Acquire);
        let tag_and_ref = buffer
            .atomic_u32_ref(addr - 4)
            .ok()?
            .load(Ordering::Acquire);
        let mut header_bytes = [0u8; HEADER_SIZE];
        header_bytes[0..4].copy_from_slice(&size.to_le_bytes());
        header_bytes[4..8].copy_from_slice(&tag_and_ref.to_le_bytes());
        Some(BlockHeader::from_bytes(header_bytes))
    }

    #[cold]
    #[inline(never)]
    fn invalidate_weak_on_free_into(meta: &mut SharedAllocatorState, freed_addr: u32) {
        if let Some(tracker) = meta.weak_tracker.as_deref_mut() {
            tracker.live_targets.remove(&freed_addr);
            if let Some(owned_slots) = tracker.slots_by_owner.remove(&freed_addr) {
                for slot_addr in owned_slots {
                    tracker.slot_generations.remove(&slot_addr);
                }
            }
        }
    }

    /// Sets whether safe mode tracking is enabled.
    pub fn set_safe_mode(&mut self, safe_mode: bool) {
        self.safe_mode = safe_mode;
    }

    /// Builder method to set safe mode.
    #[must_use]
    pub fn with_safe_mode(mut self, safe_mode: bool) -> Self {
        self.safe_mode = safe_mode;
        self
    }

    /// Resizes or reserves the static partition at the base of virtual memory.
    pub fn reserve_static_partition(&mut self, static_slots: u32) {
        let new_static_size = align_up(static_slots as usize * 8);
        if new_static_size != self.static_size {
            let total_size = new_static_size + self.dynamic_capacity;
            let initial_tlab = self.dynamic_capacity.min(TLAB_SLAB_BYTES);
            self.buffer = SharedHeapBuffer::new_zeroed(total_size);
            self.static_size = new_static_size;
            self.bump_cursor = 0;
            self.tlab_limit = initial_tlab;
            self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
            self.tlab_is_fresh = true;
            self.quick_lists = [0u32; 32];
            self.quick_list_counts = [0u16; 32];
            self.local_alloc_count = 0;
            self.local_dealloc_count = 0;
            self.local_live_delta = 0;
            self.local_bytes_delta = 0;
            self.local_peak_delta = 0;
            self.weak_or_unsplit_count.store(0, Ordering::Release);
            let new_tlab_id = {
                let mut meta = self.lock_meta();
                *meta = SharedAllocatorState::new(self.dynamic_capacity);
                meta.global_bump_cursor = initial_tlab;
                if initial_tlab > 0 {
                    meta.register_tlab(0, initial_tlab)
                } else {
                    0
                }
            };
            self.tlab_id = new_tlab_id;
        }
    }

    /// Returns the static region size in bytes.
    #[must_use]
    pub const fn static_size(&self) -> usize {
        self.static_size
    }

    /// Returns the dynamic heap capacity in bytes.
    #[must_use]
    pub const fn dynamic_capacity(&self) -> usize {
        self.dynamic_capacity
    }

    /// Number of currently active, unfreed heap allocations.
    #[must_use]
    pub fn live_objects_count(&self) -> usize {
        let meta = self.lock_meta();
        meta.active_live_objects
            .saturating_add(self.local_live_delta)
            .max(0) as usize
    }

    // =========================================================================
    // Dynamic Allocation & Deallocation
    // =========================================================================

    /// Allocates a new dynamic block of `payload_size` bytes with the given `tag`.
    ///
    /// # Errors
    /// Returns `RuntimeError::OutOfMemory` if insufficient free heap space exists.
    pub fn allocate(&mut self, payload_size: usize, tag: BlockTag) -> Result<u32, RuntimeError> {
        if payload_size > u32::MAX as usize {
            return Err(RuntimeError::OutOfMemory {
                requested: payload_size,
                available: self.dynamic_capacity,
            });
        }
        let aligned_payload = align_up(payload_size).max(ALIGNMENT);
        let required_block_size =
            HEADER_SIZE
                .checked_add(aligned_payload)
                .ok_or(RuntimeError::OutOfMemory {
                    requested: usize::MAX,
                    available: self.dynamic_capacity,
                })?;

        if required_block_size > self.dynamic_capacity {
            return Err(RuntimeError::OutOfMemory {
                requested: required_block_size,
                available: self.dynamic_capacity,
            });
        }

        let (payload_abs_addr, allocated_bytes): (u32, usize) =
            if required_block_size <= 256 && self.quick_lists[(required_block_size / 8) - 1] != 0 {
                let class_index = (required_block_size / 8) - 1;
                let cached_payload = self.quick_lists[class_index];
                // O(1) Quick-list pop
                let next_cached = self.read_u32(cached_payload)?;
                self.quick_lists[class_index] = next_cached;
                self.quick_list_counts[class_index] =
                    self.quick_list_counts[class_index].saturating_sub(1);
                self.clear_freed_addr(cached_payload);

                let block_abs_addr = cached_payload as usize - HEADER_SIZE;
                let header = BlockHeader::new(payload_size as u32, tag, 1);
                let header_bytes = header.to_bytes();
                self.buffer.write_at(block_abs_addr, &header_bytes)?;

                let payload_end = block_abs_addr + required_block_size;
                self.buffer.fill_at(
                    cached_payload as usize,
                    payload_end - cached_payload as usize,
                    0,
                )?;

                (cached_payload, required_block_size)
            } else if self.bump_cursor + required_block_size <= self.tlab_limit {
                // O(1) Lock-free Thread-Local Allocation Buffer (TLAB) bump
                let block_offset = self.bump_cursor;
                let block_abs_addr = self.static_size + block_offset;
                let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
                self.bump_cursor += required_block_size;

                let header = BlockHeader::new(payload_size as u32, tag, 1);
                let header_bytes = header.to_bytes();
                self.buffer.write_at(block_abs_addr, &header_bytes)?;
                if !self.tlab_is_fresh {
                    self.buffer
                        .fill_at(payload_addr as usize, aligned_payload, 0)?;
                    self.clear_freed_addr(payload_addr);
                }

                (payload_addr, required_block_size)
            } else {
                self.allocate_slow(required_block_size, payload_size, tag)?
            };

        self.local_alloc_count += 1;
        self.local_live_delta += 1;
        self.local_bytes_delta += allocated_bytes as isize;
        self.local_peak_delta = self.local_peak_delta.max(self.local_bytes_delta);

        Ok(payload_abs_addr)
    }

    #[cold]
    #[inline(never)]
    fn allocate_slow(
        &mut self,
        required_block_size: usize,
        payload_size: usize,
        tag: BlockTag,
    ) -> Result<(u32, usize), RuntimeError> {
        let shared = Arc::clone(&self.shared_meta);
        let mut meta = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.retire_tlab_into(&mut meta);
        self.flush_local_deltas_into(&mut meta);

        let remaining_global = self
            .dynamic_capacity
            .saturating_sub(meta.global_bump_cursor);
        if required_block_size <= TLAB_SLAB_BYTES && remaining_global >= required_block_size {
            let slab_size = remaining_global.min(TLAB_SLAB_BYTES);
            let slab_start = meta.global_bump_cursor;
            meta.global_bump_cursor += slab_size;
            let new_tlab_id = meta.register_tlab(slab_start, slab_start + slab_size);
            drop(meta);

            self.bump_cursor = slab_start + required_block_size;
            self.tlab_limit = slab_start + slab_size;
            self.tlab_id = new_tlab_id;
            self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
            self.tlab_is_fresh = true;

            let block_abs_addr = self.static_size + slab_start;
            let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
            let header = BlockHeader::new(payload_size as u32, tag, 1);
            self.buffer.write_at(block_abs_addr, &header.to_bytes())?;
            return Ok((payload_addr, required_block_size));
        }

        if remaining_global >= required_block_size {
            let block_offset = meta.global_bump_cursor;
            meta.global_bump_cursor += required_block_size;
            drop(meta);

            let block_abs_addr = self.static_size + block_offset;
            let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
            let header = BlockHeader::new(payload_size as u32, tag, 1);
            self.buffer.write_at(block_abs_addr, &header.to_bytes())?;
            return Ok((payload_addr, required_block_size));
        }

        // Global bump cursor is exhausted: try carving a reusable TLAB slab from `meta.free_list`
        // so thread-local bump allocation stays active without flushing quick_lists.
        if required_block_size <= TLAB_SLAB_BYTES {
            let carved_slab = meta
                .free_list
                .allocate_bounded(TLAB_SLAB_BYTES, 2)
                .or_else(|| {
                    meta.free_list
                        .allocate_bounded(required_block_size.max(8 * 1024), 2)
                })
                .or_else(|| meta.free_list.allocate_bounded(required_block_size, 2));
            if let Some((slab_start, slab_size)) = carved_slab {
                let new_tlab_id = meta.register_tlab(slab_start, slab_start + slab_size);
                drop(meta);
                self.bump_cursor = slab_start + required_block_size;
                self.tlab_limit = slab_start + slab_size;
                self.tlab_id = new_tlab_id;
                self.tlab_epoch = self.tlab_epoch.wrapping_add(1);
                self.tlab_is_fresh = false;

                let block_abs_addr = self.static_size + slab_start;
                let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
                let header = BlockHeader::new(payload_size as u32, tag, 1);
                self.buffer.write_at(block_abs_addr, &header.to_bytes())?;
                self.buffer
                    .fill_at(payload_addr as usize, required_block_size - HEADER_SIZE, 0)?;
                self.clear_freed_addr(payload_addr);
                return Ok((payload_addr, required_block_size));
            }
        }

        drop(meta);
        self.flush_quick_lists_to_free_list();
        self.allocate_from_free_list(required_block_size, payload_size, tag)
    }

    /// Returns the monotonic epoch of the active TLAB slab.
    #[inline(always)]
    #[must_use]
    pub(crate) fn tlab_epoch(&self) -> u64 {
        self.tlab_epoch
    }

    /// Reconciles inline JIT bump allocations back into `VirtualHeap` accounting.
    ///
    /// Ignores `new_bump_cursor` if the active TLAB epoch changed (for example, when a nested
    /// callee retired the outer TLAB and acquired a lower-offset slab before unwinding).
    #[inline(always)]
    pub(crate) fn commit_jit_bump(
        &mut self,
        ctx_tlab_epoch: u64,
        new_bump_cursor: usize,
        alloc_count: u64,
        alloc_bytes: usize,
    ) {
        if ctx_tlab_epoch == self.tlab_epoch
            && new_bump_cursor > self.bump_cursor
            && new_bump_cursor <= self.tlab_limit
        {
            self.bump_cursor = new_bump_cursor;
        }
        if alloc_count > 0 {
            self.local_alloc_count += alloc_count;
            self.local_live_delta += alloc_count as isize;
            self.local_bytes_delta += alloc_bytes as isize;
            self.local_peak_delta = self.local_peak_delta.max(self.local_bytes_delta);
        }
    }

    /// Allocates from `FreeListManager` when quick lists and bump allocation are exhausted.
    fn allocate_from_free_list(
        &mut self,
        required_block_size: usize,
        payload_size: usize,
        tag: BlockTag,
    ) -> Result<(u32, usize), RuntimeError> {
        let shared = Arc::clone(&self.shared_meta);
        let mut meta = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (block_offset, allocated_block_size) = meta
            .free_list
            .allocate(required_block_size)
            .ok_or(RuntimeError::OutOfMemory {
                requested: required_block_size,
                available: self
                    .dynamic_capacity
                    .saturating_sub(meta.current_allocated_bytes.max(0) as usize),
            })?;

        let block_abs_addr = self.static_size + block_offset;
        let payload_abs_addr = (block_abs_addr + HEADER_SIZE) as u32;

        if allocated_block_size != required_block_size
            && meta
                .unsplit_block_sizes
                .insert(payload_abs_addr, allocated_block_size)
                .is_none()
        {
            self.weak_or_unsplit_count.fetch_add(1, Ordering::Release);
        }
        drop(meta);

        let header = BlockHeader::new(payload_size as u32, tag, 1);
        let header_bytes = header.to_bytes();
        self.buffer.write_at(block_abs_addr, &header_bytes)?;
        self.clear_freed_addr(payload_abs_addr);

        let payload_end = block_abs_addr + allocated_block_size;
        self.buffer.fill_at(
            payload_abs_addr as usize,
            payload_end - payload_abs_addr as usize,
            0,
        )?;

        Ok((payload_abs_addr, allocated_block_size))
    }

    /// Deallocates a heap block given its payload address.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address is 0 or unrecognized.
    pub fn deallocate(&mut self, payload_addr: u32) -> Result<(), RuntimeError> {
        if payload_addr == 0 {
            return Err(Self::null_reference_error());
        }
        let addr = payload_addr as usize;
        if addr < self.static_size + HEADER_SIZE || addr > self.buffer.len() {
            return Err(Self::null_reference_error());
        }

        let header = self.read_header(payload_addr)?;
        if header.ref_count == 0 {
            return Err(Self::null_reference_error());
        }
        let default_block_size = HEADER_SIZE + align_up(header.size as usize).max(ALIGNMENT);
        let block_abs_addr = addr - HEADER_SIZE;
        let block_offset = block_abs_addr - self.static_size;

        let total_block_size = if self.weak_or_unsplit_count.load(Ordering::Acquire) == 0 {
            default_block_size
        } else {
            let mut meta = self.lock_meta();
            if meta.weak_tracker.is_some() {
                Self::invalidate_weak_on_free_into(&mut meta, payload_addr);
            }
            if let Some(unsplit_sz) = meta.unsplit_block_sizes.remove(&payload_addr) {
                self.weak_or_unsplit_count.fetch_sub(1, Ordering::Release);
                unsplit_sz
            } else {
                default_block_size
            }
        };

        // Clear payload and mark header dead
        let dead_header = BlockHeader::new(header.size, BlockTag::Raw, 0);
        let dead_bytes = dead_header.to_bytes();
        self.buffer.write_at(block_abs_addr, &dead_bytes)?;
        self.mark_freed_addr(payload_addr);

        self.local_dealloc_count += 1;
        self.local_live_delta -= 1;
        self.local_bytes_delta -= total_block_size as isize;

        if total_block_size <= 256 {
            let class_index = (total_block_size / 8) - 1;
            self.push_quick_list(class_index, payload_addr)?;
        } else {
            let shared = Arc::clone(&self.shared_meta);
            let mut meta = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            meta.free_list.deallocate(block_offset, total_block_size);
            self.flush_local_deltas_into(&mut meta);
        }

        Ok(())
    }

    /// Deallocates a dynamic heap block directly without requiring `ref_count > 0`.
    ///
    /// Used by the cycle collector to sweep confirmed cyclic garbage.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address is 0 or out of bounds.
    pub fn force_deallocate(&mut self, payload_addr: u32) -> Result<(), RuntimeError> {
        if payload_addr == 0 {
            return Err(RuntimeError::NullReferenceAccess);
        }
        let addr = payload_addr as usize;
        if addr < self.static_size + HEADER_SIZE || addr > self.buffer.len() {
            return Err(RuntimeError::NullReferenceAccess);
        }

        let header = self.read_header(payload_addr)?;
        if header.tag == BlockTag::Raw && header.ref_count == 0 {
            return Ok(());
        }
        let default_block_size = HEADER_SIZE + align_up(header.size as usize).max(ALIGNMENT);
        let block_abs_addr = addr - HEADER_SIZE;
        let block_offset = block_abs_addr - self.static_size;

        let total_block_size = if self.weak_or_unsplit_count.load(Ordering::Acquire) == 0 {
            default_block_size
        } else {
            let mut meta = self.lock_meta();
            if meta.weak_tracker.is_some() {
                Self::invalidate_weak_on_free_into(&mut meta, payload_addr);
            }
            if let Some(unsplit_sz) = meta.unsplit_block_sizes.remove(&payload_addr) {
                self.weak_or_unsplit_count.fetch_sub(1, Ordering::Release);
                unsplit_sz
            } else {
                default_block_size
            }
        };

        let dead_header = BlockHeader::new(header.size, BlockTag::Raw, 0);
        let dead_bytes = dead_header.to_bytes();
        self.buffer.write_at(block_abs_addr, &dead_bytes)?;
        self.mark_freed_addr(payload_addr);

        if total_block_size <= 256 {
            let class_index = (total_block_size / 8) - 1;
            self.push_quick_list(class_index, payload_addr)?;
        } else {
            let mut meta = self.lock_meta();
            meta.free_list.deallocate(block_offset, total_block_size);
        }

        self.local_dealloc_count += 1;
        self.local_live_delta -= 1;
        self.local_bytes_delta -= total_block_size as isize;

        Ok(())
    }

    /// Fast inline deallocation for POD blocks where ref count has reached 0.
    ///
    /// Skips cascading destructor checks and pushes directly to quick lists or free list.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address is invalid.
    #[inline(always)]
    pub fn deallocate_pod_fast(
        &mut self,
        payload_addr: u32,
        size: u32,
    ) -> Result<(), RuntimeError> {
        if payload_addr == 0 {
            return Err(RuntimeError::NullReferenceAccess);
        }
        let addr_usize = payload_addr as usize;
        if addr_usize < self.static_size + HEADER_SIZE || addr_usize > self.buffer.len() {
            return Err(RuntimeError::NullReferenceAccess);
        }

        let default_block_size = HEADER_SIZE + align_up(size as usize).max(ALIGNMENT);
        let block_abs_addr = addr_usize - HEADER_SIZE;
        let block_offset = block_abs_addr - self.static_size;

        let total_block_size = if self.weak_or_unsplit_count.load(Ordering::Acquire) == 0 {
            default_block_size
        } else {
            let mut meta = self.lock_meta();
            if meta.weak_tracker.is_some() {
                Self::invalidate_weak_on_free_into(&mut meta, payload_addr);
            }
            if let Some(unsplit_sz) = meta.unsplit_block_sizes.remove(&payload_addr) {
                self.weak_or_unsplit_count.fetch_sub(1, Ordering::Release);
                unsplit_sz
            } else {
                default_block_size
            }
        };

        // Clear payload and mark header dead
        let dead_header = BlockHeader::new(size, BlockTag::Raw, 0);
        let dead_bytes = dead_header.to_bytes();
        self.buffer.write_at(block_abs_addr, &dead_bytes)?;
        self.mark_freed_addr(payload_addr);

        self.local_dealloc_count += 1;
        self.local_live_delta -= 1;
        self.local_bytes_delta -= total_block_size as isize;

        if total_block_size <= 256 {
            let class_index = (total_block_size / 8) - 1;
            self.push_quick_list(class_index, payload_addr)?;
        } else {
            let shared = Arc::clone(&self.shared_meta);
            let mut meta = shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            meta.free_list.deallocate(block_offset, total_block_size);
            self.flush_local_deltas_into(&mut meta);
        }

        Ok(())
    }

    /// Pushes `payload_addr` onto thread-local quick-list bin `class_index`, flushing half of
    /// the bin back to `meta.free_list` if it exceeds `MAX_QUICK_LIST_PER_BIN` so consumer-only
    /// threads cannot hoard freed blocks and starve producers into `OutOfMemory`.
    fn push_quick_list(
        &mut self,
        class_index: usize,
        payload_addr: u32,
    ) -> Result<(), RuntimeError> {
        const MAX_QUICK_LIST_PER_BIN: u16 = 64;
        const FLUSH_BATCH: u16 = MAX_QUICK_LIST_PER_BIN / 2;

        let current_head = self.quick_lists[class_index];
        self.write_u32(payload_addr, current_head)?;
        self.quick_lists[class_index] = payload_addr;
        self.quick_list_counts[class_index] = self.quick_list_counts[class_index].saturating_add(1);

        if self.is_multithreaded() && self.quick_list_counts[class_index] > MAX_QUICK_LIST_PER_BIN {
            let block_size = (class_index + 1) * 8;
            let mut drained = [0u32; FLUSH_BATCH as usize];
            let mut drained_len = 0usize;
            for slot in &mut drained {
                let head = self.quick_lists[class_index];
                if head == 0 {
                    break;
                }
                let next = self.read_u32(head).unwrap_or(0);
                self.quick_lists[class_index] = next;
                self.quick_list_counts[class_index] =
                    self.quick_list_counts[class_index].saturating_sub(1);
                *slot = head;
                drained_len += 1;
            }
            if drained_len > 0 {
                let shared = Arc::clone(&self.shared_meta);
                let mut meta = shared
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                for &freed_payload in &drained[..drained_len] {
                    let block_abs_addr = freed_payload as usize - HEADER_SIZE;
                    if block_abs_addr >= self.static_size {
                        let block_offset = block_abs_addr - self.static_size;
                        meta.free_list.deallocate(block_offset, block_size);
                    }
                }
                self.flush_local_deltas_into(&mut meta);
            }
        }
        Ok(())
    }

    /// Flushes all entries cached in `quick_lists` into `FreeListManager`.
    pub fn flush_quick_lists_to_free_list(&mut self) {
        let shared = Arc::clone(&self.shared_meta);
        let mut meta = shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.flush_quick_lists_into(&mut meta);
    }

    fn flush_quick_lists_into(&mut self, meta: &mut SharedAllocatorState) {
        for class_index in 0..32 {
            let mut current_payload = self.quick_lists[class_index];
            self.quick_lists[class_index] = 0;
            self.quick_list_counts[class_index] = 0;
            let block_size = (class_index + 1) * 8;

            while current_payload != 0 {
                let next_payload = self.read_u32(current_payload).unwrap_or(0);
                let block_abs_addr = current_payload as usize - HEADER_SIZE;
                if block_abs_addr >= self.static_size {
                    let block_offset = block_abs_addr - self.static_size;
                    meta.free_list.deallocate(block_offset, block_size);
                }
                current_payload = next_payload;
            }
        }
    }

    /// Returns the live telemetry metrics of the virtual heap.
    #[must_use]
    pub fn telemetry(&self) -> HeapTelemetry {
        let meta = self.lock_meta();
        let current_allocated_bytes = meta
            .current_allocated_bytes
            .saturating_add(self.local_bytes_delta)
            .max(0) as usize;
        let active_live_objects = meta
            .active_live_objects
            .saturating_add(self.local_live_delta)
            .max(0) as usize;
        let peak_from_local = if self.local_peak_delta > 0 {
            (meta.current_allocated_bytes.max(0) as usize)
                .saturating_add(self.local_peak_delta as usize)
        } else {
            0
        };
        HeapTelemetry {
            current_allocated_bytes,
            peak_allocated_bytes: meta
                .peak_allocated_bytes
                .max(current_allocated_bytes)
                .max(peak_from_local),
            total_allocations_count: meta.total_allocations_count + self.local_alloc_count,
            total_deallocations_count: meta.total_deallocations_count + self.local_dealloc_count,
            active_live_objects,
        }
    }

    // =========================================================================
    // Header Inspection & Mutation
    // =========================================================================

    #[cold]
    #[inline(never)]
    fn null_reference_error() -> RuntimeError {
        RuntimeError::NullReferenceAccess
    }

    /// Reads the `BlockHeader` preceding the payload at `payload_addr`.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address is invalid.
    #[inline(always)]
    pub fn read_header(&self, payload_addr: u32) -> Result<BlockHeader, RuntimeError> {
        let addr = payload_addr as usize;
        if addr < self.static_size + HEADER_SIZE || addr > self.buffer.len() {
            return Err(Self::null_reference_error());
        }
        let header_start = addr - HEADER_SIZE;
        let bytes = self.buffer.read_header_atomic(header_start)?;
        Ok(BlockHeader::from_bytes(bytes))
    }

    /// Writes updated `BlockHeader` metadata preceding the payload at `payload_addr`.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address is invalid.
    #[inline(always)]
    pub fn write_header(
        &mut self,
        payload_addr: u32,
        header: BlockHeader,
    ) -> Result<(), RuntimeError> {
        let addr = payload_addr as usize;
        if addr < self.static_size + HEADER_SIZE || addr > self.buffer.len() {
            return Err(Self::null_reference_error());
        }
        let header_start = addr - HEADER_SIZE;
        let bytes = header.to_bytes();
        self.buffer.write_at(header_start, &bytes[0..4])?;
        let tag_and_ref = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let tag_word = self.buffer.atomic_u32_ref(header_start + 4)?;
        tag_word.store(tag_and_ref, Ordering::Release);
        Ok(())
    }

    /// Atomically updates only the `GcColor` bits in a block header without clobbering `ref_count`.
    #[inline(always)]
    pub fn update_header_color(
        &mut self,
        payload_addr: u32,
        new_color: crate::memory::layout::GcColor,
    ) -> Result<(), RuntimeError> {
        let addr = payload_addr as usize;
        if addr < self.static_size + HEADER_SIZE || addr > self.buffer.len() {
            return Err(Self::null_reference_error());
        }
        let header_start = addr - HEADER_SIZE;
        let tag_word = self.buffer.atomic_u32_ref(header_start + 4)?;
        let color_bits = (new_color.to_u8() as u32) << 26;
        let mut current = tag_word.load(Ordering::Acquire);
        loop {
            let next = (current & !(0x03 << 26)) | color_bits;
            match tag_word.compare_exchange_weak(current, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return Ok(()),
                Err(actual) => current = actual,
            }
        }
    }

    // =========================================================================
    // Static Memory Accessors
    // =========================================================================

    /// Reads a 64-bit integer from a static slot.
    ///
    /// # Errors
    /// Returns `RuntimeError::InvalidStaticOffset` if the slot exceeds reserved static memory.
    pub fn read_static_u64(&self, slot: u32) -> Result<u64, RuntimeError> {
        let Some(offset) = (slot as usize).checked_mul(8) else {
            return Err(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: (self.static_size / 8) as u32,
            });
        };
        if offset
            .checked_add(8)
            .is_none_or(|end| end > self.static_size)
        {
            return Err(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: (self.static_size / 8) as u32,
            });
        }
        self.buffer.read_u64_le_at(offset)
    }

    /// Writes a 64-bit integer to a static slot.
    ///
    /// # Errors
    /// Returns `RuntimeError::InvalidStaticOffset` if the slot exceeds reserved static memory.
    pub fn write_static_u64(&mut self, slot: u32, val: u64) -> Result<(), RuntimeError> {
        let Some(offset) = (slot as usize).checked_mul(8) else {
            return Err(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: (self.static_size / 8) as u32,
            });
        };
        if offset
            .checked_add(8)
            .is_none_or(|end| end > self.static_size)
        {
            return Err(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: (self.static_size / 8) as u32,
            });
        }
        let bytes = val.to_le_bytes();
        self.buffer.write_at(offset, &bytes)?;
        Ok(())
    }

    // =========================================================================
    // Dynamic Memory Accessors
    // =========================================================================

    /// Reads a single byte at virtual byte address `addr`.
    #[inline(always)]
    pub fn read_u8(&self, addr: u32) -> Result<u8, RuntimeError> {
        self.buffer.read_u8_at(addr as usize)
    }

    /// Writes a single byte at virtual byte address `addr`.
    #[inline(always)]
    pub fn write_u8(&mut self, addr: u32, val: u8) -> Result<(), RuntimeError> {
        let pos = addr as usize;
        self.buffer.write_at(pos, &[val])
    }

    /// Reads a little-endian 16-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn read_u16(&self, addr: u32) -> Result<u16, RuntimeError> {
        self.buffer.read_u16_le_at(addr as usize)
    }

    /// Writes a little-endian 16-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn write_u16(&mut self, addr: u32, word_val: u16) -> Result<(), RuntimeError> {
        let pos = addr as usize;
        if pos.checked_add(2).is_none_or(|end| end > self.buffer.len()) {
            return Err(Self::null_reference_error());
        }
        self.buffer.write_at(pos, &word_val.to_le_bytes())
    }

    /// Reads a little-endian 32-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn read_u32(&self, addr: u32) -> Result<u32, RuntimeError> {
        self.buffer.read_u32_le_at(addr as usize)
    }

    /// Writes a little-endian 32-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn write_u32(&mut self, addr: u32, val: u32) -> Result<(), RuntimeError> {
        let pos = addr as usize;
        if pos.checked_add(4).is_none_or(|end| end > self.buffer.len()) {
            return Err(Self::null_reference_error());
        }
        self.buffer.write_at(pos, &val.to_le_bytes())
    }

    /// Reads a little-endian 64-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn read_u64(&self, addr: u32) -> Result<u64, RuntimeError> {
        self.buffer.read_u64_le_at(addr as usize)
    }

    /// Writes a little-endian 64-bit unsigned integer at virtual byte address `addr`.
    #[inline(always)]
    pub fn write_u64(&mut self, addr: u32, val: u64) -> Result<(), RuntimeError> {
        let pos = addr as usize;
        if pos.checked_add(8).is_none_or(|end| end > self.buffer.len()) {
            return Err(Self::null_reference_error());
        }
        self.buffer.write_at(pos, &val.to_le_bytes())
    }

    /// Copies `dst.len()` bytes from virtual byte address `addr` without creating an aliasing `&[u8]`.
    pub fn read_bytes_into(&self, addr: u32, dst: &mut [u8]) -> Result<(), RuntimeError> {
        self.buffer.copy_bytes_to(addr as usize, dst)
    }

    /// Reads `len` bytes from virtual byte address `addr` into an owned `Vec<u8>` without creating an aliasing `&[u8]`.
    pub fn read_bytes_vec(&self, addr: u32, len: usize) -> Result<Vec<u8>, RuntimeError> {
        let pos = addr as usize;
        let Some(end) = pos.checked_add(len) else {
            return Err(RuntimeError::NullReferenceAccess);
        };
        if end > self.buffer.len() {
            return Err(RuntimeError::NullReferenceAccess);
        }
        let mut out = vec![0u8; len];
        self.buffer.copy_bytes_to(pos, &mut out)?;
        Ok(out)
    }

    /// Compares two `len`-byte regions in the virtual heap without creating aliasing `&[u8]` slices.
    pub fn bytes_equal(
        &self,
        addr_left: u32,
        addr_right: u32,
        len: usize,
    ) -> Result<bool, RuntimeError> {
        self.buffer
            .bytes_equal(addr_left as usize, addr_right as usize, len)
    }

    /// Writes a contiguous byte slice to virtual byte address `addr`.
    pub fn write_bytes(&mut self, addr: u32, bytes: &[u8]) -> Result<(), RuntimeError> {
        let pos = addr as usize;
        if pos
            .checked_add(bytes.len())
            .is_none_or(|end| end > self.buffer.len())
        {
            return Err(RuntimeError::NullReferenceAccess);
        }
        self.buffer.write_at(pos, bytes)
    }

    /// Reads a UTF-8 string from virtual byte address `addr` using the block header size.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the address or length is invalid.
    pub fn read_string(&self, addr: u32) -> Result<String, RuntimeError> {
        let header = self.read_header(addr)?;
        let bytes = self.read_bytes_vec(addr, header.size as usize)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    // =========================================================================
    // Memory Integrity & Clean Verification
    // =========================================================================

    /// Returns the live block counts partitioned by tag: (strings, arrays, objects, closures).
    #[must_use]
    pub fn count_blocks_by_tag(&self) -> (usize, usize, usize, usize) {
        let meta = self.lock_meta();
        let mut string_count = 0;
        let mut array_count = 0;
        let mut object_count = 0;
        let mut closure_count = 0;
        let mut current_offset = 0;
        while current_offset < meta.global_bump_cursor {
            if self.tlab_limit > self.bump_cursor
                && current_offset >= self.bump_cursor
                && current_offset < self.tlab_limit
            {
                current_offset = self.tlab_limit;
                continue;
            }
            if let Some(&(_slab_start, slab_limit)) = meta
                .active_tlabs
                .iter()
                .filter(|&(other_id, _)| *other_id != self.tlab_id)
                .map(|(_, range)| range)
                .find(|&&(slab_start, slab_limit)| {
                    current_offset >= slab_start && current_offset < slab_limit
                })
            {
                current_offset = slab_limit;
                continue;
            }
            if let Some(&free_size) = meta.free_list.free_by_offset.get(&current_offset) {
                if free_size == 0 {
                    break;
                }
                current_offset += free_size;
                continue;
            }
            let block_abs_addr = self.static_size + current_offset;
            let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
            if let Ok(header) = self.read_header(payload_addr) {
                if header.size == 0 && header.ref_count == 0 {
                    current_offset += ALIGNMENT;
                    continue;
                }
                let total_block_size = meta
                    .unsplit_block_sizes
                    .get(&payload_addr)
                    .copied()
                    .unwrap_or_else(|| HEADER_SIZE + align_up(header.size as usize).max(ALIGNMENT));
                if total_block_size == 0 {
                    break;
                }
                if header.ref_count > 0 {
                    match header.tag {
                        BlockTag::String => string_count += 1,
                        BlockTag::ArrayRef | BlockTag::ArrayPrimitive => array_count += 1,
                        BlockTag::Object | BlockTag::ObjectPod => object_count += 1,
                        BlockTag::Closure => closure_count += 1,
                        _ => {}
                    }
                }
                current_offset += total_block_size;
            } else {
                break;
            }
        }
        (string_count, array_count, object_count, closure_count)
    }

    /// Verifies that all allocated heap blocks have been cleanly freed and coalesced.
    ///
    /// # Errors
    /// Returns `RuntimeError::MemoryLeak` detailing leaked addresses and block tags
    /// if any allocations remain active or if the heap is fragmented.
    pub fn verify_clean_memory(&mut self) -> Result<(), RuntimeError> {
        self.verify_clean_memory_detailed(|_, _, _, _| None)
    }

    /// Verifies that all allocated heap blocks have been cleanly freed and coalesced,
    /// using `describe` to resolve human-readable type/symbol labels for any leaked blocks.
    ///
    /// # Errors
    /// Returns `RuntimeError::MemoryLeak` with a grouped summary and per-block details
    /// if any allocations remain active or if the heap is fragmented.
    pub fn verify_clean_memory_detailed<F>(&mut self, mut describe: F) -> Result<(), RuntimeError>
    where
        F: FnMut(&Self, u32, BlockTag, u32) -> Option<String>,
    {
        self.flush_thread_local_state();
        let mut meta = self.lock_meta();
        let unallocated_count = meta.active_live_objects.max(0) as usize;

        if unallocated_count > 0 {
            let mut report = String::new();
            let _ = writeln!(
                report,
                "Found {unallocated_count} live uncollected heap allocations:"
            );

            let mut leaked_entries: Vec<(u32, BlockTag, u32, usize, String)> = Vec::new();
            let mut summary_by_type: std::collections::BTreeMap<String, (usize, usize)> =
                std::collections::BTreeMap::new();

            let mut current_offset = 0;
            while current_offset < meta.global_bump_cursor {
                if let Some(&free_size) = meta.free_list.free_by_offset.get(&current_offset) {
                    if free_size == 0 {
                        break;
                    }
                    current_offset += free_size;
                    continue;
                }
                let block_abs_addr = self.static_size + current_offset;
                let payload_addr = (block_abs_addr + HEADER_SIZE) as u32;
                if let Ok(header) = self.read_header(payload_addr) {
                    let total_block_size = meta
                        .unsplit_block_sizes
                        .get(&payload_addr)
                        .copied()
                        .unwrap_or_else(|| {
                            HEADER_SIZE + align_up(header.size as usize).max(ALIGNMENT)
                        });
                    if total_block_size == 0 {
                        break;
                    }
                    if header.ref_count > 0 {
                        let label = describe(self, payload_addr, header.tag, header.size)
                            .unwrap_or_else(|| format!("{:?}", header.tag));
                        let entry = summary_by_type.entry(label.clone()).or_insert((0, 0));
                        entry.0 += 1;
                        entry.1 += total_block_size;
                        leaked_entries.push((
                            payload_addr,
                            header.tag,
                            header.size,
                            total_block_size,
                            label,
                        ));
                    }
                    current_offset += total_block_size;
                } else {
                    break;
                }
            }

            if !summary_by_type.is_empty() {
                let mut grouped: Vec<(String, usize, usize)> = summary_by_type
                    .into_iter()
                    .map(|(label, (count, bytes))| (label, count, bytes))
                    .collect();
                grouped.sort_by(|lhs, rhs| rhs.1.cmp(&lhs.1).then_with(|| rhs.2.cmp(&lhs.2)));
                let _ = writeln!(report, "Summary by type:");
                for (label, count, bytes) in grouped.iter().take(15) {
                    let _ = writeln!(report, "  - {label}: {count} block(s), {bytes}B total");
                }
                if grouped.len() > 15 {
                    let _ = writeln!(report, "  ... and {} more type(s)", grouped.len() - 15);
                }
            }

            const MAX_INDIVIDUAL_LEAKS: usize = 50;
            for (payload_addr, tag, payload_size, total_block_size, label) in
                leaked_entries.iter().take(MAX_INDIVIDUAL_LEAKS)
            {
                let _ = writeln!(
                    report,
                    "  - Address 0x{payload_addr:08X}: {label} (Tag={tag:?}, PayloadSize={payload_size}B, TotalBlockSize={total_block_size}B)"
                );
            }
            if leaked_entries.len() > MAX_INDIVIDUAL_LEAKS {
                let _ = writeln!(
                    report,
                    "  ... and {} more live block(s)",
                    leaked_entries.len() - MAX_INDIVIDUAL_LEAKS
                );
            }

            return Err(RuntimeError::MemoryLeak {
                unallocated_count,
                report,
            });
        }

        // Flush remaining un-bumped space into FreeListManager
        if meta.global_bump_cursor < self.dynamic_capacity {
            let global_cursor = meta.global_bump_cursor;
            let remaining_size = self.dynamic_capacity - global_cursor;
            meta.free_list.deallocate(global_cursor, remaining_size);
            meta.global_bump_cursor = self.dynamic_capacity;
        }

        if !meta.free_list.is_fully_coalesced() {
            let mut report = String::new();
            let _ = writeln!(
                report,
                "Free-list is fragmented: {} free blocks remaining instead of 1 coalesced block.",
                meta.free_list.free_block_count()
            );
            return Err(RuntimeError::MemoryLeak {
                unallocated_count: 0,
                report,
            });
        }

        Ok(())
    }

    /// Captures a lossless snapshot of the virtual heap while all guest threads are paused.
    pub(crate) fn capture_snapshot(&self) -> Result<HeapSnapshot, RuntimeError> {
        let meta = self.lock_meta();
        let weak_tracker = meta.weak_tracker.as_ref().map(|wt| WeakTrackerSnapshot {
            next_generation: wt.next_generation,
            live_targets: wt
                .live_targets
                .iter()
                .map(|(&addr, &generation)| (addr, generation))
                .collect(),
            slot_generations: wt
                .slot_generations
                .iter()
                .map(|(&slot, &(addr, generation))| (slot, addr, generation))
                .collect(),
            slots_by_owner: wt
                .slots_by_owner
                .iter()
                .map(|(&owner, slots)| (owner, slots.clone()))
                .collect(),
        });
        let free_by_offset: Vec<(usize, usize)> = meta
            .free_list
            .free_by_offset
            .iter()
            .map(|(&offset, &size)| (offset, size))
            .collect();
        let unsplit_block_sizes: Vec<(u32, usize)> = meta
            .unsplit_block_sizes
            .iter()
            .map(|(&addr, &size)| (addr, size))
            .collect();
        let active_tlabs: Vec<(u64, usize, usize)> = meta
            .active_tlabs
            .iter()
            .map(|(&id, &(start, limit))| (id, start, limit))
            .collect();
        let snap = HeapSnapshot {
            static_size: self.static_size,
            dynamic_capacity: self.dynamic_capacity,
            safe_mode: self.safe_mode,
            bump_cursor: self.bump_cursor,
            tlab_limit: self.tlab_limit,
            tlab_id: self.tlab_id,
            tlab_epoch: self.tlab_epoch,
            tlab_is_fresh: self.tlab_is_fresh,
            quick_lists: self.quick_lists,
            quick_list_counts: self.quick_list_counts,
            local_alloc_count: self.local_alloc_count,
            local_dealloc_count: self.local_dealloc_count,
            local_live_delta: self.local_live_delta,
            local_bytes_delta: self.local_bytes_delta,
            local_peak_delta: self.local_peak_delta,
            global_bump_cursor: meta.global_bump_cursor,
            current_allocated_bytes: meta.current_allocated_bytes,
            peak_allocated_bytes: meta.peak_allocated_bytes,
            total_allocations_count: meta.total_allocations_count,
            total_deallocations_count: meta.total_deallocations_count,
            active_live_objects: meta.active_live_objects,
            free_by_offset,
            unsplit_block_sizes,
            has_unsplit_or_weak: meta.has_unsplit_or_weak,
            active_tlabs,
            next_tlab_id: meta.next_tlab_id,
            weak_tracker,
            weak_or_unsplit_count: self.weak_or_unsplit_count.load(Ordering::Acquire),
            sparse_pages: self.buffer.snapshot_sparse_pages(),
            sparse_freed_bits: self.buffer.snapshot_sparse_freed_bits(),
        };
        drop(meta);
        Ok(snap)
    }

    /// Restores a `VirtualHeap` from a previously captured `HeapSnapshot`.
    pub(crate) fn restore_from_snapshot(snap: &HeapSnapshot) -> Result<Self, RuntimeError> {
        let total_size = snap
            .static_size
            .checked_add(snap.dynamic_capacity)
            .ok_or_else(|| RuntimeError::BinaryLoadError {
                reason: "Snapshot heap size overflows usize".to_string(),
            })?;
        if total_size > u32::MAX as usize {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot heap size {total_size} exceeds maximum addressable 32-bit heap ({})",
                    u32::MAX
                ),
            });
        }
        if snap.bump_cursor > snap.tlab_limit || snap.tlab_limit > snap.dynamic_capacity {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot TLAB bounds invalid: bump_cursor={}, tlab_limit={}, dynamic_capacity={}",
                    snap.bump_cursor, snap.tlab_limit, snap.dynamic_capacity
                ),
            });
        }
        if snap.global_bump_cursor > snap.dynamic_capacity {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot global_bump_cursor {} exceeds dynamic_capacity {}",
                    snap.global_bump_cursor, snap.dynamic_capacity
                ),
            });
        }
        for &(tlab_id, start, limit) in &snap.active_tlabs {
            if start > limit || limit > snap.dynamic_capacity {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot active TLAB {tlab_id} range {start}..{limit} exceeds dynamic_capacity {}",
                        snap.dynamic_capacity
                    ),
                });
            }
        }
        let mut buffer = SharedHeapBuffer::new_zeroed(total_size);
        buffer.restore_sparse_pages(&snap.sparse_pages)?;
        buffer.restore_sparse_freed_bits(&snap.sparse_freed_bits)?;

        let mut free_map: std::collections::BTreeMap<usize, usize> =
            std::collections::BTreeMap::new();
        for &(offset, size) in &snap.free_by_offset {
            if free_map.insert(offset, size).is_some() {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!("Snapshot free list contains duplicate offset {offset}"),
                });
            }
        }
        let mut unsplit_map: HashMap<u32, usize> = HashMap::new();
        for &(addr, size) in &snap.unsplit_block_sizes {
            let addr_usize = addr as usize;
            let min_payload = snap.static_size.saturating_add(HEADER_SIZE);
            if addr_usize < min_payload || size < HEADER_SIZE + ALIGNMENT {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot unsplit block ({addr}, {size}) has invalid address or size"
                    ),
                });
            }
            let block_offset = addr_usize - HEADER_SIZE - snap.static_size;
            let block_end =
                block_offset
                    .checked_add(size)
                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                        reason: format!("Snapshot unsplit block overflows usize at address {addr}"),
                    })?;
            if block_end > snap.dynamic_capacity {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot unsplit block {block_offset}..{block_end} exceeds dynamic_capacity {}",
                        snap.dynamic_capacity
                    ),
                });
            }
            if unsplit_map.insert(addr, size).is_some() {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot unsplit_block_sizes contains duplicate address {addr}"
                    ),
                });
            }
        }
        if snap.weak_tracker.is_some() && !snap.has_unsplit_or_weak {
            return Err(RuntimeError::BinaryLoadError {
                reason: "Snapshot has weak_tracker with has_unsplit_or_weak=false".to_string(),
            });
        }
        let expected_weak_or_unsplit = unsplit_map.len() + usize::from(snap.has_unsplit_or_weak);
        if snap.weak_or_unsplit_count != expected_weak_or_unsplit {
            return Err(RuntimeError::BinaryLoadError {
                reason: format!(
                    "Snapshot weak_or_unsplit_count {} does not match expected {expected_weak_or_unsplit}",
                    snap.weak_or_unsplit_count
                ),
            });
        }
        // Validate quick_lists chains against heap bounds, alignment, cycles, and counts.
        let max_quick_steps = snap.dynamic_capacity / ALIGNMENT;
        let min_payload = snap.static_size.saturating_add(HEADER_SIZE);
        for (class_index, &head) in snap.quick_lists.iter().enumerate() {
            let mut visited = std::collections::HashSet::new();
            let mut current = head;
            let mut observed_count = 0u32;
            while current != 0 {
                let current_usize = current as usize;
                if current_usize < min_payload
                    || !current_usize.is_multiple_of(ALIGNMENT)
                    || current_usize > total_size
                    || !visited.insert(current)
                    || (observed_count as usize) > max_quick_steps
                {
                    return Err(RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Snapshot quick_lists[{class_index}] contains invalid or cyclic node {current}"
                        ),
                    });
                }
                let header_addr = current_usize - HEADER_SIZE;
                let payload_size = buffer.read_u32_le_at(header_addr)? as usize;
                let block_size = HEADER_SIZE
                    .checked_add(align_up(payload_size).max(ALIGNMENT))
                    .ok_or_else(|| RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Snapshot quick_lists[{class_index}] block size overflows at {header_addr}"
                        ),
                    })?;
                let expected_bin_size = (class_index + 1).saturating_mul(ALIGNMENT);
                let block_end = header_addr.checked_add(block_size).ok_or_else(|| {
                    RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Snapshot quick_lists[{class_index}] block overflows at {header_addr}"
                        ),
                    }
                })?;
                let bin_end = header_addr.checked_add(expected_bin_size).ok_or_else(|| {
                    RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Snapshot quick_lists[{class_index}] bin range overflows at {header_addr}"
                        ),
                    }
                })?;
                if block_size < HEADER_SIZE + ALIGNMENT
                    || block_end > total_size
                    || bin_end > total_size
                {
                    return Err(RuntimeError::BinaryLoadError {
                        reason: format!(
                            "Snapshot quick_lists[{class_index}] block {header_addr}..{block_end} out of bounds"
                        ),
                    });
                }
                current = buffer.read_u32_le_at(current_usize)?;
                observed_count = observed_count.saturating_add(1);
            }
            if observed_count != u32::from(snap.quick_list_counts[class_index]) {
                return Err(RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot quick_lists[{class_index}] length {observed_count} != count {}",
                        snap.quick_list_counts[class_index]
                    ),
                });
            }
        }
        let tlab_map: HashMap<u64, (usize, usize)> = snap
            .active_tlabs
            .iter()
            .map(|&(id, start, limit)| (id, (start, limit)))
            .collect();
        let weak_tracker = snap.weak_tracker.as_ref().map(|wt| {
            Box::new(WeakTracker {
                next_generation: wt.next_generation,
                live_targets: wt.live_targets.iter().copied().collect(),
                slot_generations: wt
                    .slot_generations
                    .iter()
                    .map(|&(slot, addr, generation)| (slot, (addr, generation)))
                    .collect(),
                slots_by_owner: wt
                    .slots_by_owner
                    .iter()
                    .map(|(owner, slots)| (*owner, slots.clone()))
                    .collect(),
            })
        });
        let shared_state = SharedAllocatorState {
            free_list: FreeListManager::from_free_map(snap.dynamic_capacity, free_map)?,
            global_bump_cursor: snap.global_bump_cursor,
            current_allocated_bytes: snap.current_allocated_bytes,
            peak_allocated_bytes: snap.peak_allocated_bytes,
            total_allocations_count: snap.total_allocations_count,
            total_deallocations_count: snap.total_deallocations_count,
            active_live_objects: snap.active_live_objects,
            weak_tracker,
            in_flight_mt_destructors: None,
            unsplit_block_sizes: unsplit_map,
            has_unsplit_or_weak: snap.has_unsplit_or_weak,
            active_tlabs: tlab_map,
            next_tlab_id: snap.next_tlab_id,
        };

        Ok(Self {
            buffer,
            static_size: snap.static_size,
            dynamic_capacity: snap.dynamic_capacity,
            safe_mode: snap.safe_mode,
            bump_cursor: snap.bump_cursor,
            tlab_limit: snap.tlab_limit,
            tlab_id: snap.tlab_id,
            tlab_epoch: snap.tlab_epoch,
            tlab_is_fresh: snap.tlab_is_fresh,
            quick_lists: snap.quick_lists,
            quick_list_counts: snap.quick_list_counts,
            local_alloc_count: snap.local_alloc_count,
            local_dealloc_count: snap.local_dealloc_count,
            local_live_delta: snap.local_live_delta,
            local_bytes_delta: snap.local_bytes_delta,
            local_peak_delta: snap.local_peak_delta,
            shared_meta: Arc::new(Mutex::new(shared_state)),
            weak_or_unsplit_count: Arc::new(AtomicUsize::new(snap.weak_or_unsplit_count)),
            is_multithreaded: Arc::new(AtomicBool::new(false)),
        })
    }
}

/// Serializable snapshot of `WeakTracker` metadata.
#[derive(Debug, Clone)]
pub(crate) struct WeakTrackerSnapshot {
    pub next_generation: u64,
    pub live_targets: Vec<(u32, u64)>,
    pub slot_generations: Vec<(u32, u32, u64)>,
    pub slots_by_owner: Vec<(u32, Vec<u32>)>,
}

/// Serializable snapshot of `VirtualHeap` memory and allocator metadata.
#[derive(Debug, Clone)]
pub(crate) struct HeapSnapshot {
    pub static_size: usize,
    pub dynamic_capacity: usize,
    pub safe_mode: bool,
    pub bump_cursor: usize,
    pub tlab_limit: usize,
    pub tlab_id: u64,
    pub tlab_epoch: u64,
    pub tlab_is_fresh: bool,
    pub quick_lists: [u32; 32],
    pub quick_list_counts: [u16; 32],
    pub local_alloc_count: u64,
    pub local_dealloc_count: u64,
    pub local_live_delta: isize,
    pub local_bytes_delta: isize,
    pub local_peak_delta: isize,
    pub global_bump_cursor: usize,
    pub current_allocated_bytes: isize,
    pub peak_allocated_bytes: usize,
    pub total_allocations_count: u64,
    pub total_deallocations_count: u64,
    pub active_live_objects: isize,
    pub free_by_offset: Vec<(usize, usize)>,
    pub unsplit_block_sizes: Vec<(u32, usize)>,
    pub has_unsplit_or_weak: bool,
    pub active_tlabs: Vec<(u64, usize, usize)>,
    pub next_tlab_id: u64,
    pub weak_tracker: Option<WeakTrackerSnapshot>,
    pub weak_or_unsplit_count: usize,
    pub sparse_pages: Vec<(u32, Vec<u8>)>,
    pub sparse_freed_bits: Vec<(u32, u64)>,
}

impl Drop for VirtualHeap {
    fn drop(&mut self) {
        self.flush_thread_local_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_positive_fixed_base_heap_allocates_within_configured_capacity() {
        let configured_capacity = 2 * 1024 * 1024;
        let mut heap = VirtualHeap::new(4, configured_capacity);
        let initial_ptr = heap.buffer.as_ptr();
        assert_eq!(heap.buffer.len(), heap.static_size() + configured_capacity);
        let addr_first = heap
            .allocate(300 * 1024, BlockTag::Raw)
            .expect("300 KB allocation must succeed");
        assert_eq!(
            heap.buffer.as_ptr(),
            initial_ptr,
            "Heap base pointer must remain fixed across large allocations"
        );
        heap.deallocate(addr_first)
            .expect("deallocate should succeed");
        heap.verify_clean_memory()
            .expect("clean memory verification must succeed");
    }

    #[test]
    fn test_negative_fixed_heap_enforces_configured_max_capacity() {
        let configured_capacity = 512 * 1024;
        let mut heap = VirtualHeap::new(0, configured_capacity);
        let first_addr = heap
            .allocate(400 * 1024, BlockTag::Raw)
            .expect("first 400 KB block must fit");
        let second_res = heap.allocate(200 * 1024, BlockTag::Raw);
        assert!(
            matches!(second_res, Err(RuntimeError::OutOfMemory { .. })),
            "Allocation exceeding configured dynamic_capacity must fail with OutOfMemory"
        );
        heap.deallocate(first_addr)
            .expect("deallocate should succeed");
    }

    #[test]
    fn test_positive_parallel_tlab_alloc_and_dealloc_clean_memory() {
        let mut main_heap = VirtualHeap::new(0, 4 * 1024 * 1024);
        main_heap.enable_multithreading();
        let mut handles = Vec::new();
        for _worker in 0..4 {
            let mut thread_heap = main_heap.clone_for_thread();
            handles.push(std::thread::spawn(move || {
                let mut addrs = Vec::with_capacity(200);
                for _item in 0..200 {
                    let addr = thread_heap
                        .allocate(64, BlockTag::Object)
                        .expect("thread TLAB allocate");
                    addrs.push(addr);
                }
                for addr in addrs {
                    thread_heap.deallocate(addr).expect("thread deallocate");
                }
                thread_heap.flush_thread_local_state();
            }));
        }
        for handle in handles {
            handle.join().expect("worker join");
        }
        main_heap
            .verify_clean_memory()
            .expect("parallel TLAB allocations must coalesce cleanly");
    }

    #[test]
    fn test_reused_jit_tlab_slab_preserves_freed_bits_until_exact_allocation() {
        let mut heap = VirtualHeap::new(0, 256 * 1024);
        heap.enable_multithreading();
        // Allocate and free many 64-byte blocks so free_list holds a >= 32KB coalesced slab
        // with freed_bits set across its offsets.
        let mut addrs = Vec::new();
        for _ in 0..600 {
            addrs.push(heap.allocate(64, BlockTag::Object).expect("alloc"));
        }
        let freed_probe = addrs[10];
        for addr in addrs {
            heap.deallocate(addr).expect("free");
        }
        heap.flush_thread_local_state();

        let (start, limit) = heap.ensure_tlab_for_jit();
        assert!(limit > start, "TLAB must be refilled from free_list");

        // Unallocated offsets inside the reused TLAB must KEEP their freed bits so stale
        // `purple_buffer` entries cannot misinterpret interior object words as BlockHeaders.
        assert!(
            heap.buffer.is_freed(freed_probe),
            "unallocated offset {freed_probe} in reused TLAB must remain marked freed"
        );

        // Allocating an object at `start + 8` clears only that exact payload address's bit,
        // leaving interior offsets (+8, +16) untouched.
        let new_addr = heap.allocate(24, BlockTag::Object).expect("realloc");
        assert!(
            !heap.buffer.is_freed(new_addr),
            "newly allocated payload address {new_addr} must have freed bit cleared"
        );
    }

    #[test]
    fn test_producer_consumer_quick_list_cap_prevents_oom() {
        // Small 2MB heap: producer allocates 50,000 x 64-byte objects and sends them to a
        // consumer-only thread that frees them without allocating. Without the quick-list cap,
        // the consumer would hoard all freed blocks and starve the producer into OutOfMemory.
        let mut main_heap = VirtualHeap::new(0, 2 * 1024 * 1024);
        main_heap.enable_multithreading();
        let mut consumer_heap = main_heap.clone_for_thread();
        let (tx, rx) = std::sync::mpsc::sync_channel::<u32>(256);

        let consumer = std::thread::spawn(move || {
            while let Ok(addr) = rx.recv() {
                consumer_heap.deallocate(addr).expect("consumer deallocate");
            }
            consumer_heap.flush_thread_local_state();
        });

        for _ in 0..50_000 {
            let addr = main_heap
                .allocate(64, BlockTag::Object)
                .expect("producer must not hit OutOfMemory");
            tx.send(addr).expect("send to consumer");
        }
        drop(tx);
        consumer.join().expect("consumer join");
        main_heap.flush_thread_local_state();
        main_heap
            .verify_clean_memory()
            .expect("producer-consumer heap must coalesce cleanly");
    }

    #[test]
    fn test_weak_tracker_concurrent_record_validate_and_free() {
        let mut main_heap = VirtualHeap::new(0, 1024 * 1024);
        main_heap.enable_multithreading();
        let owner = main_heap.allocate(32, BlockTag::Object).expect("owner");
        let slot_addr = owner + 8;

        let shared_target = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let stop = Arc::new(AtomicBool::new(false));

        let mut reader_heap = main_heap.clone_for_thread();
        let reader_target = Arc::clone(&shared_target);
        let reader_stop = Arc::clone(&stop);
        let reader = std::thread::spawn(move || {
            while !reader_stop.load(Ordering::Acquire) {
                let target = reader_target.load(Ordering::Acquire);
                if target != 0 {
                    reader_heap.record_weak_slot(owner, slot_addr, target);
                    let _ = reader_heap.validate_weak_slot(slot_addr, target);
                }
            }
        });

        for _ in 0..500 {
            let target = main_heap.allocate(32, BlockTag::Object).expect("target");
            shared_target.store(target, Ordering::Release);
            std::thread::yield_now();
            shared_target.store(0, Ordering::Release);
            main_heap.deallocate(target).expect("dealloc target");
            assert!(
                !main_heap.validate_weak_slot(slot_addr, target),
                "freed target must never validate as live"
            );
        }
        stop.store(true, Ordering::Release);
        reader.join().expect("reader join");
        main_heap.deallocate(owner).expect("dealloc owner");
        main_heap.flush_thread_local_state();
        main_heap.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_tlab_refills_from_freelist_after_bump_exhaustion() {
        // 128 KB heap, allocate+free >512 KB of 1 KB blocks so global_bump_cursor exhausts and TLAB
        // must refill from free_list.
        let mut heap = VirtualHeap::new(0, 128 * 1024);
        let mut batch = Vec::new();
        for _ in 0..80 {
            batch.push(heap.allocate(1024, BlockTag::ObjectPod).expect("alloc 1KB"));
        }
        for addr in batch.drain(..) {
            heap.deallocate(addr).expect("free 1KB");
        }
        // Allocate enough 1 KB blocks to force allocate_slow to carve a TLAB from free_list.
        let mut saw_refilled_tlab = false;
        for _ in 0..400 {
            let addr = heap
                .allocate(1024, BlockTag::ObjectPod)
                .expect("realloc 1KB");
            if heap.tlab_limit > heap.bump_cursor {
                saw_refilled_tlab = true;
            }
            heap.deallocate(addr).expect("free realloc");
        }
        assert!(
            saw_refilled_tlab,
            "TLAB must refill from free_list after bump exhaustion"
        );
    }

    #[test]
    fn test_reused_memory_is_zeroed() {
        let mut heap = VirtualHeap::new(0, 128 * 1024);
        let addr = heap.allocate(32, BlockTag::ObjectPod).expect("alloc");
        heap.write_u64(addr, 0xDEAD_BEEF_CAFE_BABEu64)
            .expect("write");
        heap.deallocate(addr).expect("dealloc");
        let addr2 = heap.allocate(32, BlockTag::ObjectPod).expect("realloc");
        assert_eq!(heap.read_u64(addr2).expect("read"), 0);
        heap.deallocate(addr2).expect("dealloc2");
    }

    #[test]
    fn test_deallocate_small_objects_lock_free_under_contention() {
        let mut main_heap = VirtualHeap::new(0, 2 * 1024 * 1024);
        main_heap.enable_multithreading();
        assert_eq!(main_heap.weak_or_unsplit_count.load(Ordering::Acquire), 0);

        let mut handles = Vec::new();
        for _ in 0..4 {
            let mut h = main_heap.clone_for_thread();
            handles.push(std::thread::spawn(move || {
                for _ in 0..2000 {
                    let a = h.allocate(64, BlockTag::ObjectPod).expect("alloc");
                    h.deallocate(a).expect("dealloc");
                }
                h.flush_thread_local_state();
            }));
        }
        for j in handles {
            j.join().expect("join");
        }
        assert_eq!(main_heap.weak_or_unsplit_count.load(Ordering::Acquire), 0);
        main_heap.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_update_header_color_preserves_ref_count_and_sets_gc_color() {
        use crate::memory::layout::GcColor;
        let mut heap = VirtualHeap::new(0, 64 * 1024);
        let addr = heap.allocate(32, BlockTag::ObjectPod).expect("alloc");
        let mut hdr = heap.read_header(addr).expect("read header");
        hdr.ref_count = 0x0555;
        heap.write_header(addr, hdr).expect("write header");
        for color in [
            GcColor::Black,
            GcColor::Gray,
            GcColor::White,
            GcColor::Purple,
        ] {
            heap.update_header_color(addr, color).expect("update color");
            let updated = heap.read_header(addr).expect("read updated");
            assert_eq!(updated.ref_count, 0x0555);
            assert_eq!(updated.color, color);
        }
        let mut hdr = heap.read_header(addr).expect("read header");
        hdr.ref_count = 1;
        heap.write_header(addr, hdr).expect("reset header");
        heap.deallocate(addr).expect("dealloc");
    }

    #[test]
    fn test_force_deallocate_frees_live_raw_block_and_skips_dead_raw() {
        let mut heap = VirtualHeap::new(0, 64 * 1024);
        let addr = heap.allocate(32, BlockTag::Raw).expect("alloc raw");
        let hdr = heap.read_header(addr).expect("read header");
        assert_eq!(hdr.tag, BlockTag::Raw);
        assert_eq!(hdr.ref_count, 1);
        heap.force_deallocate(addr)
            .expect("force_deallocate live raw");
        assert_eq!(heap.lock_meta().active_live_objects, 0);
        // Second call sees Raw with ref_count == 0 and cleanly no-ops.
        heap.force_deallocate(addr)
            .expect("force_deallocate dead raw");
        assert_eq!(heap.lock_meta().active_live_objects, 0);
    }

    #[test]
    fn test_mt_destructor_claim_and_resurrection_shield() {
        let mut heap = VirtualHeap::new(0, 64 * 1024);
        heap.enable_multithreading();
        let addr = heap.allocate(32, BlockTag::Object).expect("alloc obj");
        assert_eq!(
            heap.try_claim_mt_destructor(addr).expect("claim 1"),
            MtDtorClaim::Claimed(32, BlockTag::Object)
        );
        // Duplicate claim while destructor is in flight is rejected.
        assert_eq!(
            heap.try_claim_mt_destructor(addr).expect("claim 2"),
            MtDtorClaim::AlreadyInFlight
        );
        // Simulate resurrection (1 -> 2) inside destructor.
        heap.buffer.atomic_inc_ref(addr).expect("resurrect");
        assert!(heap.finish_mt_destructor_and_dec_ref(addr));
        assert_eq!(heap.read_header(addr).expect("hdr").ref_count, 1);
        // Final release now claims cleanly and drops to 0.
        assert_eq!(
            heap.try_claim_mt_destructor(addr).expect("claim 3"),
            MtDtorClaim::Claimed(32, BlockTag::Object)
        );
        assert!(!heap.finish_mt_destructor_and_dec_ref(addr));
        heap.force_deallocate(addr).expect("dealloc");
    }
}
