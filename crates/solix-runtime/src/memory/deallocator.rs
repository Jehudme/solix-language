//! Segregated free-list allocator with O(1) bitmask size-class lookup and bidirectional coalescing.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Minimum remaining fragment size justifying a block split (header + 1 word).
pub const MIN_SPLIT_FRAGMENT: usize = 16;

/// Number of power-of-two size-class bins (`16B` .. `>= 32 GiB`).
const NUM_SIZE_BINS: usize = 32;

/// Maps a block byte size (`>= 16`) to its power-of-two size-class bin (`0..32`).
#[inline]
const fn bin_index_for_size(size: usize) -> usize {
    let clamped = if size < MIN_SPLIT_FRAGMENT {
        MIN_SPLIT_FRAGMENT
    } else {
        size
    };
    let floor_log2 = (usize::BITS - 1 - clamped.leading_zeros()) as usize;
    let bin = floor_log2.saturating_sub(4);
    if bin >= NUM_SIZE_BINS {
        NUM_SIZE_BINS - 1
    } else {
        bin
    }
}

/// Segregated free-list memory manager tracking unallocated dynamic heap chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeListManager {
    /// Maps chunk offset -> chunk byte size for address-ordered adjacent coalescing.
    pub free_by_offset: BTreeMap<usize, usize>,
    /// Segregated `(size, offset)` buckets indexed by power-of-two size class for O(log N) best-fit & removal.
    size_bins: [BTreeSet<(usize, usize)>; NUM_SIZE_BINS],
    /// Bitmask indicating which `size_bins` entries are non-empty for O(1) lookup.
    non_empty_bins: u32,
    /// Total capacity of the dynamic heap area managed.
    pub total_capacity: usize,
}

impl FreeListManager {
    /// Creates a new free list manager covering the initial contiguous capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let mut manager = Self::new_empty(capacity);
        if capacity > 0 {
            manager.insert_free_block(0, capacity);
        }
        manager
    }

    /// Creates a new free list manager with no free blocks initially (used when paired with a bump allocator).
    #[must_use]
    pub fn new_empty(capacity: usize) -> Self {
        Self {
            free_by_offset: BTreeMap::new(),
            size_bins: std::array::from_fn(|_| BTreeSet::new()),
            non_empty_bins: 0,
            total_capacity: capacity,
        }
    }

    /// Returns the number of tracked free blocks.
    #[must_use]
    pub fn free_block_count(&self) -> usize {
        self.free_by_offset.len()
    }

    /// Allocates a contiguous chunk of at least `required_size` bytes.
    ///
    /// Uses O(1) bitmask size-class lookup. Splits the chunk if leftover capacity exceeds `MIN_SPLIT_FRAGMENT`.
    /// Returns `Some((offset, allocated_size))` on success, or `None` if out of memory.
    pub fn allocate(&mut self, required_size: usize) -> Option<(usize, usize)> {
        self.allocate_with_max_bin(required_size, NUM_SIZE_BINS - 1)
    }

    /// Allocates a contiguous chunk of at least `required_size` bytes without splitting blocks
    /// larger than `max_extra_bins` size classes above `required_size`.
    pub fn allocate_bounded(
        &mut self,
        required_size: usize,
        max_extra_bins: usize,
    ) -> Option<(usize, usize)> {
        let max_bin = bin_index_for_size(required_size)
            .saturating_add(max_extra_bins)
            .min(NUM_SIZE_BINS - 1);
        self.allocate_with_max_bin(required_size, max_bin)
    }

    fn allocate_with_max_bin(
        &mut self,
        required_size: usize,
        max_bin: usize,
    ) -> Option<(usize, usize)> {
        let start_bin = bin_index_for_size(required_size);
        if start_bin > max_bin {
            return None;
        }

        // 1. Check the exact size-class bin first for an O(log N) best-fit block.
        let mut chosen: Option<(usize, usize)> = None;
        if (self.non_empty_bins & (1u32 << start_bin)) != 0
            && let Some(&(cand_size, cand_offset)) =
                self.size_bins[start_bin].range((required_size, 0)..).next()
        {
            chosen = Some((cand_offset, cand_size));
        }

        // 2. Otherwise jump directly to the smallest non-empty larger size class up to `max_bin`.
        if chosen.is_none() && start_bin < max_bin {
            let max_mask = if max_bin >= NUM_SIZE_BINS - 1 {
                !0u32
            } else {
                (1u32 << (max_bin + 1)) - 1
            };
            let higher_mask = self.non_empty_bins & (!0u32 << (start_bin + 1)) & max_mask;
            if higher_mask != 0 {
                let target_bin = higher_mask.trailing_zeros() as usize;
                if let Some(&(cand_size, cand_offset)) = self.size_bins[target_bin].iter().next() {
                    chosen = Some((cand_offset, cand_size));
                }
            }
        }

        let (offset, best_size) = chosen?;
        self.remove_free_block(offset, best_size);

        // Determine if we should split the block
        if best_size >= required_size + MIN_SPLIT_FRAGMENT {
            let allocated_size = required_size;
            let remaining_offset = offset + allocated_size;
            let remaining_size = best_size - allocated_size;

            self.insert_free_block(remaining_offset, remaining_size);
            Some((offset, allocated_size))
        } else {
            // Allocate the whole block to avoid tiny unallocatable fragments
            Some((offset, best_size))
        }
    }

    /// Returns an allocated chunk back to the free list and coalesces with adjacent free neighbors.
    pub fn deallocate(&mut self, mut offset: usize, mut size: usize) {
        // 1. Check if the block immediately preceding this one is free
        if let Some((&prev_offset, &prev_size)) = self.free_by_offset.range(..offset).next_back()
            && prev_offset + prev_size == offset
        {
            // Coalesce with left neighbor
            self.remove_free_block(prev_offset, prev_size);
            offset = prev_offset;
            size += prev_size;
        }

        // 2. Check if the block immediately following this one is free
        let next_offset = offset + size;
        if let Some(&next_size) = self.free_by_offset.get(&next_offset) {
            // Coalesce with right neighbor
            self.remove_free_block(next_offset, next_size);
            size += next_size;
        }

        // 3. Re-insert the fully coalesced block
        self.insert_free_block(offset, size);
    }

    /// Checks if the managed heap is fully coalesced into a single initial free block.
    #[must_use]
    pub fn is_fully_coalesced(&self) -> bool {
        if self.free_by_offset.len() != 1 {
            return false;
        }
        self.free_by_offset.get(&0) == Some(&self.total_capacity)
    }

    /// Reconstructs and validates a `FreeListManager` from a serialized `free_by_offset` map.
    pub(crate) fn from_free_map(
        total_capacity: usize,
        free_by_offset: BTreeMap<usize, usize>,
    ) -> Result<Self, crate::exceptions::RuntimeError> {
        let mut manager = Self::new_empty(total_capacity);
        let mut prev_end: Option<usize> = None;
        for (offset, size) in free_by_offset {
            if size == 0 {
                return Err(crate::exceptions::RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot free list contains zero-sized block at offset {offset}"
                    ),
                });
            }
            let block_end = offset.checked_add(size).ok_or_else(|| {
                crate::exceptions::RuntimeError::BinaryLoadError {
                    reason: format!("Snapshot free list block overflows usize at offset {offset}"),
                }
            })?;
            if block_end > total_capacity {
                return Err(crate::exceptions::RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot free list block {offset}..{block_end} exceeds heap capacity {total_capacity}"
                    ),
                });
            }
            if let Some(last_end) = prev_end
                && offset <= last_end
            {
                return Err(crate::exceptions::RuntimeError::BinaryLoadError {
                    reason: format!(
                        "Snapshot free list blocks overlap or are uncoalesced at offset {offset} (previous ends at {last_end})"
                    ),
                });
            }
            prev_end = Some(block_end);
            manager.insert_free_block(offset, size);
        }
        Ok(manager)
    }

    /// Inserts a block into the offset index, and into the segregated size-class bin if allocatable.
    fn insert_free_block(&mut self, offset: usize, size: usize) {
        self.free_by_offset.insert(offset, size);
        // Sub-minimum fragments (< MIN_SPLIT_FRAGMENT, e.g. 8B TLAB tails) cannot satisfy any
        // allocation, so keep them out of size_bins[0] while retaining free_by_offset for coalescing.
        if size < MIN_SPLIT_FRAGMENT {
            return;
        }
        let bin_idx = bin_index_for_size(size);
        self.size_bins[bin_idx].insert((size, offset));
        self.non_empty_bins |= 1u32 << bin_idx;
    }

    /// Removes a block from the offset index and (if >= MIN_SPLIT_FRAGMENT) its size-class bin.
    fn remove_free_block(&mut self, offset: usize, size: usize) {
        self.free_by_offset.remove(&offset);
        if size < MIN_SPLIT_FRAGMENT {
            return;
        }
        let bin_idx = bin_index_for_size(size);
        let bin = &mut self.size_bins[bin_idx];
        bin.remove(&(size, offset));
        if bin.is_empty() {
            self.non_empty_bins &= !(1u32 << bin_idx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sub_minimum_fragment_omitted_from_size_bins_until_coalesced() {
        let mut mgr = FreeListManager::new(64);
        assert_eq!(mgr.allocate(64), Some((0, 64)));

        // Retiring an 8B tail places it in free_by_offset for coalescing, NOT in size_bins[0].
        mgr.deallocate(56, 8);
        assert_eq!(mgr.free_by_offset.get(&56), Some(&8));
        assert!(mgr.size_bins[0].is_empty());
        assert_eq!(mgr.non_empty_bins, 0);

        // Coalescing with an adjacent 16B chunk produces a 24B allocatable block in size_bins[0].
        mgr.deallocate(40, 16);
        assert_eq!(mgr.free_by_offset.get(&40), Some(&24));
        assert_eq!(mgr.size_bins[0], BTreeSet::from([(24, 40)]));
    }

    #[test]
    fn test_freelist_coalescing_and_large_bin_performance() {
        let mut mgr = FreeListManager::new(1024 * 1024);
        let mut blocks = Vec::with_capacity(4096);
        for _ in 0..4096 {
            blocks.push(mgr.allocate(64).expect("alloc 64B"));
        }
        // Free alternating blocks to fragment into 2048 distinct bins, then coalesce all.
        for &(off, sz) in blocks.iter().step_by(2) {
            mgr.deallocate(off, sz);
        }
        assert_eq!(mgr.free_block_count(), 2049);
        for &(off, sz) in blocks.iter().skip(1).step_by(2) {
            mgr.deallocate(off, sz);
        }
        assert!(mgr.is_fully_coalesced());
    }
}
