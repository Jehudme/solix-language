//! Bacon & Rajan (2001) Synchronous Cycle Collector for ARC memory management.

#![forbid(unsafe_code)]

use crate::context::RuntimeContext;
use crate::exceptions::RuntimeError;
use crate::memory::heap::VirtualHeap;
use crate::memory::layout::{BlockTag, GcColor, MAX_REF_COUNT, can_contain_references};
use crate::value::model::Value;
use std::collections::HashSet;
use std::time::Instant;

/// Reusable scratch buffers for `collect_cycles_deferred_with_scratch`, avoiding per-node heap allocations.
#[derive(Debug, Default)]
pub(crate) struct CycleCollectorScratch {
    pub outgoing: Vec<u32>,
    pub worklist: Vec<u32>,
    pub sub_worklist: Vec<u32>,
    pub valid_roots: Vec<u32>,
    pub roots_to_process: Vec<u32>,
    pub freed_addresses: HashSet<u32>,
}

/// Extracts all valid, outgoing child reference heap pointers from the given block into `children`.
pub fn get_outgoing_references_into(
    heap: &VirtualHeap,
    context: &RuntimeContext,
    address: u32,
    children: &mut Vec<u32>,
) {
    children.clear();
    if address == 0 {
        return;
    }
    let Ok(header) = heap.read_header(address) else {
        return;
    };
    if header.ref_count == MAX_REF_COUNT || !can_contain_references(header.tag) {
        return;
    }
    match header.tag {
        BlockTag::Object => {
            let vtable_identifier = heap.read_u32(address).unwrap_or(0);
            if let Some(class_item) = context.get_class_by_vtable_id(vtable_identifier) {
                for field_offset in &class_item.reference_field_offsets {
                    let field_address = address + *field_offset as u32;
                    let raw_field_value = heap.read_u64(field_address).unwrap_or(0);
                    if let Value::Ref(child_address) = Value::from_raw_u64(raw_field_value)
                        && child_address > 0
                    {
                        children.push(child_address);
                    }
                }
            }
        }
        BlockTag::ArrayRef => {
            let element_count = heap.read_u32(address).unwrap_or(0);
            let element_type_tag = heap.read_u8(address + 7).unwrap_or(0);
            let element_byte_size = heap.read_u8(address + 4).unwrap_or(8) as usize;
            if element_byte_size == 8 {
                if element_type_tag >= 13 {
                    for element_index in 0..element_count {
                        let element_slot_address =
                            address + 8 + (element_index as usize * element_byte_size) as u32;
                        let raw_word = heap.read_u64(element_slot_address).unwrap_or(0);
                        if raw_word != Value::TAG_NULL && (raw_word >> 48) != 0x7FFB {
                            let child_address = raw_word as u32;
                            if child_address > 0 {
                                children.push(child_address);
                            }
                        }
                    }
                } else if element_type_tag == 0 {
                    for element_index in 0..element_count {
                        let element_slot_address =
                            address + 8 + (element_index as usize * element_byte_size) as u32;
                        let raw_word = heap.read_u64(element_slot_address).unwrap_or(0);
                        if let Value::Ref(child_address) = Value::from_raw_u64(raw_word)
                            && child_address > 0
                        {
                            children.push(child_address);
                        }
                    }
                }
            }
        }
        BlockTag::Tuple => {
            let max_items = header.size.saturating_sub(8) / 16;
            let tuple_item_count = heap.read_u32(address).unwrap_or(0).min(max_items);
            for tuple_index in 0..tuple_item_count {
                let Some(tuple_slot_address) =
                    address.checked_add(8 + (tuple_index as usize * 16) as u32)
                else {
                    break;
                };
                let Some(payload_address) = tuple_slot_address.checked_add(8) else {
                    break;
                };
                let raw_type_tag = heap.read_u64(tuple_slot_address).unwrap_or(0);
                let raw_payload = heap.read_u64(payload_address).unwrap_or(0);
                let element_value = Value::from_tagged_parts(raw_type_tag, raw_payload);
                if let Value::Ref(child_address) = element_value
                    && child_address > 0
                {
                    children.push(child_address);
                }
            }
        }
        BlockTag::Closure => {
            let max_caps = header.size.saturating_sub(8) / 16;
            let captured_variable_count = heap.read_u32(address + 4).unwrap_or(0).min(max_caps);
            for capture_index in 0..captured_variable_count {
                let capture_slot_address = address + 8 + (capture_index as usize * 16) as u32;
                let raw_type_tag = heap.read_u64(capture_slot_address).unwrap_or(0);
                let raw_payload = heap.read_u64(capture_slot_address + 8).unwrap_or(0);
                let captured_value = Value::from_tagged_parts(raw_type_tag, raw_payload);
                if let Value::Ref(child_address) = captured_value
                    && child_address > 0
                {
                    children.push(child_address);
                }
            }
        }
        _ => {}
    }
}

/// Extracts all valid, outgoing child reference heap pointers from the given block.
pub fn get_outgoing_references(
    heap: &VirtualHeap,
    context: &RuntimeContext,
    address: u32,
) -> Vec<u32> {
    let mut children = Vec::new();
    get_outgoing_references_into(heap, context, address, &mut children);
    children
}

/// Batch output from Bacon & Rajan (2001) cycle detection before physical heap reclamation.
#[derive(Debug, Default)]
pub(crate) struct CollectedCycleBatch {
    /// Confirmed garbage cycle addresses ready for destructor invocation & heap reclamation.
    pub reclaimed_addresses: Vec<u32>,
    /// Candidate roots deferred due to microsecond budget exhaustion.
    pub deferred_roots: Vec<u32>,
    /// Trial reference-count decrements performed per `(parent_address, child_address)` edge.
    pub trial_decrements: std::collections::HashMap<(u32, u32), u32>,
}

/// Phase 1: MarkGray (Trial Deletion)
///
/// Iteratively simulates removing candidate roots by decrementing reference counts
/// on internal outgoing pointers, painting traversed nodes Gray.
pub fn mark_gray(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
) -> Result<(), RuntimeError> {
    let mut unused_log = std::collections::HashMap::new();
    let mut worklist = Vec::new();
    let mut outgoing = Vec::new();
    mark_gray_tracked(
        heap,
        context,
        start_address,
        &mut unused_log,
        None,
        &mut worklist,
        &mut outgoing,
    )
}

fn mark_gray_tracked(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
    trial_decrements: &mut std::collections::HashMap<(u32, u32), u32>,
    active_destructors: Option<&HashSet<u32>>,
    worklist: &mut Vec<u32>,
    outgoing: &mut Vec<u32>,
) -> Result<(), RuntimeError> {
    worklist.clear();
    worklist.push(start_address);
    while let Some(current_address) = worklist.pop() {
        if heap.buffer.is_freed(current_address)
            || active_destructors.is_some_and(|active_set| active_set.contains(&current_address))
        {
            continue;
        }
        let Ok(mut header) = heap.read_header(current_address) else {
            continue;
        };
        if header.color != GcColor::Gray {
            header.color = GcColor::Gray;
            heap.write_header(current_address, header)?;

            get_outgoing_references_into(heap, context, current_address, outgoing);
            for &child_address in outgoing.iter() {
                if heap.buffer.is_freed(child_address)
                    || active_destructors
                        .is_some_and(|active_set| active_set.contains(&child_address))
                {
                    continue;
                }
                let Ok(mut child_header) = heap.read_header(child_address) else {
                    continue;
                };
                if child_header.ref_count != MAX_REF_COUNT && child_header.ref_count > 0 {
                    child_header.ref_count -= 1;
                    heap.write_header(child_address, child_header)?;
                    *trial_decrements
                        .entry((current_address, child_address))
                        .or_insert(0) += 1;
                }
                if child_header.color != GcColor::Gray {
                    worklist.push(child_address);
                }
            }
        }
    }
    Ok(())
}

/// Phase 2: Scan (Detect True Cycles)
///
/// Scans the candidate subgraph iteratively. If reference count > 0, an external reference exists,
/// so node and reachable children are repainted Black and counts are restored.
/// If reference count == 0, paints node White (confirmed garbage cycle).
pub fn scan(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
) -> Result<(), RuntimeError> {
    let mut worklist = vec![start_address];
    while let Some(current_address) = worklist.pop() {
        let mut header = heap.read_header(current_address)?;
        if header.color == GcColor::Gray {
            if header.ref_count > 0 {
                scan_black(heap, context, current_address)?;
            } else {
                header.color = GcColor::White;
                heap.write_header(current_address, header)?;

                let child_pointers = get_outgoing_references(heap, context, current_address);
                for child_address in child_pointers {
                    worklist.push(child_address);
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn scan_tracked(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
    trial_decrements: &mut std::collections::HashMap<(u32, u32), u32>,
    active_destructors: Option<&HashSet<u32>>,
    worklist: &mut Vec<u32>,
    sub_worklist: &mut Vec<u32>,
    outgoing: &mut Vec<u32>,
) -> Result<(), RuntimeError> {
    worklist.clear();
    worklist.push(start_address);
    while let Some(current_address) = worklist.pop() {
        if heap.buffer.is_freed(current_address)
            || active_destructors.is_some_and(|active_set| active_set.contains(&current_address))
        {
            continue;
        }
        let Ok(mut header) = heap.read_header(current_address) else {
            continue;
        };
        if header.color == GcColor::Gray {
            if header.ref_count > 0 {
                scan_black_tracked(
                    heap,
                    context,
                    current_address,
                    trial_decrements,
                    active_destructors,
                    sub_worklist,
                    outgoing,
                )?;
            } else {
                header.color = GcColor::White;
                heap.write_header(current_address, header)?;

                get_outgoing_references_into(heap, context, current_address, outgoing);
                worklist.extend_from_slice(outgoing);
            }
        }
    }
    Ok(())
}

/// Restores reference counts decremented during trial deletion and repaints nodes Black iteratively.
pub fn scan_black(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
) -> Result<(), RuntimeError> {
    let mut worklist = vec![start_address];
    let mut header = heap.read_header(start_address)?;
    header.color = GcColor::Black;
    heap.write_header(start_address, header)?;

    while let Some(current_address) = worklist.pop() {
        let child_pointers = get_outgoing_references(heap, context, current_address);
        for child_address in child_pointers {
            let Ok(mut child_header) = heap.read_header(child_address) else {
                continue;
            };
            let was_black_zero =
                child_header.color == GcColor::Black && child_header.ref_count == 0;
            // Never latch `MAX_REF_COUNT - 1` into immortal `MAX_REF_COUNT`, and never inflate an
            // already-Black 0-ref block that could not have had an edge trial-decremented.
            if child_header.ref_count < MAX_REF_COUNT.saturating_sub(1) && !was_black_zero {
                child_header.ref_count += 1;
                heap.write_header(child_address, child_header)?;
            }
            if child_header.color != GcColor::Black {
                child_header.color = GcColor::Black;
                heap.write_header(child_address, child_header)?;
                worklist.push(child_address);
            }
        }
    }
    Ok(())
}

fn scan_black_tracked(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
    trial_decrements: &mut std::collections::HashMap<(u32, u32), u32>,
    active_destructors: Option<&HashSet<u32>>,
    worklist: &mut Vec<u32>,
    outgoing: &mut Vec<u32>,
) -> Result<(), RuntimeError> {
    if heap.buffer.is_freed(start_address)
        || active_destructors.is_some_and(|active_set| active_set.contains(&start_address))
    {
        return Ok(());
    }
    worklist.clear();
    worklist.push(start_address);
    let Ok(mut header) = heap.read_header(start_address) else {
        return Ok(());
    };
    header.color = GcColor::Black;
    heap.write_header(start_address, header)?;

    while let Some(current_address) = worklist.pop() {
        get_outgoing_references_into(heap, context, current_address, outgoing);
        for &child_address in outgoing.iter() {
            if heap.buffer.is_freed(child_address)
                || active_destructors.is_some_and(|active_set| active_set.contains(&child_address))
            {
                continue;
            }
            let Ok(mut child_header) = heap.read_header(child_address) else {
                continue;
            };
            let should_restore = trial_decrements
                .get_mut(&(current_address, child_address))
                .is_some_and(|pending_count| {
                    if *pending_count > 0 {
                        *pending_count -= 1;
                        true
                    } else {
                        false
                    }
                });
            if should_restore && child_header.ref_count < MAX_REF_COUNT.saturating_sub(1) {
                child_header.ref_count += 1;
                heap.write_header(child_address, child_header)?;
            }
            if child_header.color != GcColor::Black {
                child_header.color = GcColor::Black;
                heap.write_header(child_address, child_header)?;
                worklist.push(child_address);
            }
        }
    }
    Ok(())
}

/// Phase 3: CollectWhite (Reclamation)
///
/// Sweeps confirmed White cyclic garbage iteratively, repainting nodes Black and returning heap memory.
pub fn collect_white(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
    freed_addresses: &mut HashSet<u32>,
) -> Result<u64, RuntimeError> {
    let mut to_deallocate = Vec::new();
    let mut worklist = Vec::new();
    let mut outgoing = Vec::new();
    collect_white_addresses(
        heap,
        context,
        start_address,
        freed_addresses,
        None,
        &mut to_deallocate,
        &mut worklist,
        &mut outgoing,
    )?;

    let mut collected_total = 0u64;
    for block_address in to_deallocate {
        heap.force_deallocate(block_address)?;
        collected_total += 1;
    }
    Ok(collected_total)
}

#[allow(clippy::too_many_arguments)]
fn collect_white_addresses(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    start_address: u32,
    freed_addresses: &mut HashSet<u32>,
    active_destructors: Option<&HashSet<u32>>,
    to_deallocate: &mut Vec<u32>,
    worklist: &mut Vec<u32>,
    outgoing: &mut Vec<u32>,
) -> Result<(), RuntimeError> {
    worklist.clear();
    worklist.push(start_address);

    while let Some(current_address) = worklist.pop() {
        if freed_addresses.contains(&current_address)
            || heap.buffer.is_freed(current_address)
            || active_destructors.is_some_and(|active_set| active_set.contains(&current_address))
        {
            continue;
        }
        let Ok(mut header) = heap.read_header(current_address) else {
            continue;
        };
        if header.color == GcColor::White {
            header.color = GcColor::Black;
            heap.write_header(current_address, header)?;
            freed_addresses.insert(current_address);
            to_deallocate.push(current_address);

            get_outgoing_references_into(heap, context, current_address, outgoing);
            for &child_address in outgoing.iter() {
                if !freed_addresses.contains(&child_address) {
                    worklist.push(child_address);
                }
            }
        }
    }
    Ok(())
}

/// Detects cyclic garbage blocks without deallocating them so the VM can execute
/// class destructors safely before calling `force_deallocate`.
pub(crate) fn collect_cycles_deferred(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    roots: &[u32],
    budget_microseconds: Option<u64>,
    active_destructors: Option<&HashSet<u32>>,
) -> Result<CollectedCycleBatch, RuntimeError> {
    let mut scratch = CycleCollectorScratch::default();
    collect_cycles_deferred_with_scratch(
        heap,
        context,
        roots,
        budget_microseconds,
        active_destructors,
        &mut scratch,
    )
}

/// Scratch-buffer-reusing variant of `collect_cycles_deferred`.
pub(crate) fn collect_cycles_deferred_with_scratch(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    roots: &[u32],
    budget_microseconds: Option<u64>,
    active_destructors: Option<&HashSet<u32>>,
    scratch: &mut CycleCollectorScratch,
) -> Result<CollectedCycleBatch, RuntimeError> {
    let collection_start_time = Instant::now();
    scratch.valid_roots.clear();
    scratch.roots_to_process.clear();
    scratch.freed_addresses.clear();

    let mut reclaimed_addresses = Vec::new();
    for candidate_address in roots {
        let address = *candidate_address;
        if address == 0 {
            continue;
        }
        if active_destructors.is_some_and(|active_set| active_set.contains(&address)) {
            continue;
        }
        if heap.buffer.is_freed(address) {
            continue;
        }
        let Ok(header) = heap.read_header(address) else {
            continue;
        };
        if header.color == GcColor::Purple
            && header.ref_count > 0
            && can_contain_references(header.tag)
        {
            scratch.valid_roots.push(address);
        } else if !heap.is_multithreaded()
            && header.color == GcColor::Black
            && header.ref_count == 0
        {
            if header.tag == BlockTag::Raw {
                let _ = heap.force_deallocate(address);
            } else if scratch.freed_addresses.insert(address) {
                reclaimed_addresses.push(address);
            }
        }
    }

    let mut deferred_roots = Vec::new();

    for (root_index, root_address) in scratch.valid_roots.iter().enumerate() {
        if let Some(budget_limit) = budget_microseconds
            && collection_start_time.elapsed().as_micros() as u64 >= budget_limit
        {
            deferred_roots.extend_from_slice(&scratch.valid_roots[root_index..]);
            tracing::warn!(
                budget_us = budget_limit,
                deferred_roots = deferred_roots.len(),
                "[W0340] Cycle collector exceeded time slice budget; deferred roots to next cycle."
            );
            break;
        }
        scratch.roots_to_process.push(*root_address);
    }

    let mut trial_decrements = std::collections::HashMap::new();

    // Phase 1: MarkGray (Trial Deletion), honoring cycle_budget_us during traversal
    let mut processed_root_count = 0usize;
    for (idx, root_address) in scratch.roots_to_process.iter().enumerate() {
        if idx > 0
            && let Some(budget_limit) = budget_microseconds
            && collection_start_time.elapsed().as_micros() as u64 >= budget_limit
        {
            deferred_roots.extend_from_slice(&scratch.roots_to_process[idx..]);
            tracing::warn!(
                budget_us = budget_limit,
                deferred_roots = deferred_roots.len(),
                "[W0340] Cycle collector exceeded time slice budget during traversal; deferred roots to next cycle."
            );
            break;
        }
        if active_destructors.is_some_and(|active_set| active_set.contains(root_address)) {
            processed_root_count = idx + 1;
            continue;
        }
        let Ok(current_header) = heap.read_header(*root_address) else {
            processed_root_count = idx + 1;
            continue;
        };
        if current_header.color == GcColor::Purple {
            mark_gray_tracked(
                heap,
                context,
                *root_address,
                &mut trial_decrements,
                active_destructors,
                &mut scratch.worklist,
                &mut scratch.outgoing,
            )?;
        }
        processed_root_count = idx + 1;
    }

    let processed_roots = &scratch.roots_to_process[..processed_root_count];

    // Phase 2: Scan
    for root_address in processed_roots {
        scan_tracked(
            heap,
            context,
            *root_address,
            &mut trial_decrements,
            active_destructors,
            &mut scratch.worklist,
            &mut scratch.sub_worklist,
            &mut scratch.outgoing,
        )?;
    }

    // Phase 3: CollectWhite (gather addresses before freeing so destructors run cleanly)
    for root_address in processed_roots {
        collect_white_addresses(
            heap,
            context,
            *root_address,
            &mut scratch.freed_addresses,
            active_destructors,
            &mut reclaimed_addresses,
            &mut scratch.worklist,
            &mut scratch.outgoing,
        )?;
    }

    Ok(CollectedCycleBatch {
        reclaimed_addresses,
        deferred_roots,
        trial_decrements,
    })
}

/// Orchestrates Bacon & Rajan (2001) Synchronous Cycle Collection across suspect purple roots.
///
/// Returns `(collected_count, deferred_roots)`.
pub fn run_cycle_collection(
    heap: &mut VirtualHeap,
    context: &RuntimeContext,
    roots: &[u32],
    budget_microseconds: Option<u64>,
) -> Result<(u64, Vec<u32>), RuntimeError> {
    let batch = collect_cycles_deferred(heap, context, roots, budget_microseconds, None)?;
    let mut reclaimed_count = 0u64;
    for block_address in batch.reclaimed_addresses {
        heap.force_deallocate(block_address)?;
        reclaimed_count += 1;
    }
    Ok((reclaimed_count, batch.deferred_roots))
}

/// Stateful cycle collector controller managing the purple root candidate buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleCollector {
    /// Preallocated candidate purple root buffer.
    pub purple_buffer: Vec<u32>,
    /// Configured candidate threshold triggering synchronous collection.
    pub threshold: usize,
    /// Bounded time slice budget in microseconds.
    pub budget_microseconds: Option<u64>,
    /// Total collections executed.
    pub total_runs: u64,
    /// Total candidate roots processed.
    pub total_candidates: u64,
    /// Total cyclic garbage blocks collected and freed.
    pub total_cycles_collected: u64,
    /// Cumulative microseconds spent in cycle collection.
    pub total_time_microseconds: u64,
}

impl CycleCollector {
    /// Creates a new cycle collector with specified candidate threshold and budget.
    #[must_use]
    pub fn new(threshold: usize, budget_microseconds: Option<u64>) -> Self {
        Self {
            purple_buffer: Vec::with_capacity(threshold.max(16)),
            threshold: threshold.max(1),
            budget_microseconds,
            total_runs: 0,
            total_candidates: 0,
            total_cycles_collected: 0,
            total_time_microseconds: 0,
        }
    }

    /// Suspects an object whose reference count decremented to a non-zero count.
    #[inline(always)]
    pub fn suspect_candidate(
        &mut self,
        heap: &mut VirtualHeap,
        address: u32,
    ) -> Result<bool, RuntimeError> {
        let mut header = heap.read_header(address)?;
        if header.color != GcColor::Purple && can_contain_references(header.tag) {
            header.color = GcColor::Purple;
            heap.write_header(address, header)?;
            self.purple_buffer.push(address);
            self.total_candidates += 1;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Collects cycles across all buffered purple roots.
    pub fn collect(
        &mut self,
        heap: &mut VirtualHeap,
        context: &RuntimeContext,
    ) -> Result<u64, RuntimeError> {
        if self.purple_buffer.is_empty() {
            return Ok(0);
        }

        let run_start_time = Instant::now();
        self.total_runs += 1;

        let candidate_roots = std::mem::take(&mut self.purple_buffer);
        let (reclaimed_count, deferred) =
            run_cycle_collection(heap, context, &candidate_roots, self.budget_microseconds)?;

        self.purple_buffer = deferred;
        self.total_cycles_collected += reclaimed_count;
        self.total_time_microseconds += run_start_time.elapsed().as_micros() as u64;

        Ok(reclaimed_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuntimeOptions;

    #[test]
    fn stale_freed_purple_root_does_not_corrupt_reused_payload() {
        let mut heap = VirtualHeap::new(0, 1024);
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");

        // Allocate two small blocks so the second sits inside a later coalesced/reused span.
        let prefix = heap.allocate(264, BlockTag::ArrayU8).expect("prefix");
        let stale_addr = heap.allocate(264, BlockTag::Tuple).expect("stale_addr");

        // Free both blocks so they coalesce in the free list.
        heap.deallocate(prefix).expect("free prefix");
        heap.deallocate(stale_addr).expect("free stale_addr");
        heap.flush_thread_local_state();

        // Reallocate a larger block starting at `prefix` whose payload overlaps `stale_addr - 8`.
        let merged = heap.allocate(512, BlockTag::ArrayU8).expect("merged");
        assert_eq!(merged, prefix);

        // Write a NaN-boxed TAG_REF payload value (0x7FFF_0000_0001_9120) at `stale_addr - 8`.
        // Its upper bits have GcColor::Purple (0x0C00_0000) and BlockTag::Tuple set.
        let sentinel_raw: u64 = 0x7FFF_0000_0001_9120;
        let overlap_offset = (stale_addr as usize) - crate::memory::layout::HEADER_SIZE;
        heap.buffer
            .write_at(overlap_offset, &sentinel_raw.to_le_bytes())
            .expect("write sentinel");

        // Simulate `stale_addr` still sitting in a thread's `purple_buffer` when cycle collection runs.
        let batch = collect_cycles_deferred(&mut heap, &context, &[stale_addr], None, None)
            .expect("collect_cycles_deferred");
        assert!(batch.reclaimed_addresses.is_empty());

        let observed = u64::from_le_bytes(
            heap.buffer[overlap_offset..overlap_offset + 8]
                .try_into()
                .expect("8 bytes"),
        );
        assert_eq!(
            observed, sentinel_raw,
            "cycle collector must not mutate payload bytes of a freed+reused address"
        );
    }
}
