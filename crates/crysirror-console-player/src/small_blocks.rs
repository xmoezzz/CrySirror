// SPDX-License-Identifier: MPL-2.0
//! Small-block allocator for consoles.
//!
//! newlib's `malloc` has one heap with one recursive lock. A frame of an
//! adopted engine makes many thousand small allocations, and on the Switch the
//! heap and its lock took nearly half of the CPU time. Here blocks of up to
//! 32 KiB come from free lists by size class. Larger and over-aligned blocks
//! go to the system allocator.
//!
//! - A block has no header, because `GlobalAlloc` receives the layout again.
//! - Each thread prefers one of `SHARDS` sets of lists. If this set is in use, it
//!   tries the next one. On contention, release the shard and sleep before
//!   retrying: on Switch, spinning can keep the lock owner off the core.
//! - A list that grows too long gives a batch to the other shards, so memory that
//!   one thread allocates and another one frees is used again.
//! - Chunks are not returned to the system.
use std::alloc::{GlobalAlloc, Layout};
use std::cell::{Cell, UnsafeCell};
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SHARDS: usize = 16;
const CLASSES: usize = 56;
const MAX: usize = 32 * 1024;
const ALIGN: usize = 16;
const RETRY_DELAY: std::time::Duration = std::time::Duration::from_micros(10);

/// Steps of 16 bytes up to 512, then four classes for each power of two.
const fn class(size: usize) -> usize {
    if size <= 512 {
        return size.saturating_sub(1) / 16;
    }
    let power = (size - 1).ilog2() as usize;
    32 + (power - 9) * 4 + (((size - 1) >> (power - 2)) & 3)
}
const fn class_size(class: usize) -> usize {
    if class < 32 { (class + 1) * 16 } else { ((class - 32) % 4 + 5) << ((class - 32) / 4 + 7) }
}
/// Blocks that move between the shards together.
const fn batch(class: usize) -> u32 {
    let blocks = 16 * 1024 / class_size(class);
    if blocks < 4 { 4 } else if blocks > 128 { 128 } else { blocks as u32 }
}
fn is_small(layout: &Layout) -> bool {
    layout.size() <= MAX && layout.align() <= ALIGN
}

/// The first 16 bytes of a free block.
struct Free {
    next: *mut Free,
    next_batch: *mut Free,
}
#[derive(Clone, Copy)]
struct List {
    head: *mut Free,
    blocks: u32,
    /// The part of the newest chunk that was never used.
    unused: u32,
    fresh: *mut u8,
}
struct Lock(AtomicBool);
impl Lock {
    fn hold(&self) -> Option<Held<'_>> {
        (!self.0.load(Ordering::Relaxed) && !self.0.swap(true, Ordering::Acquire)).then(|| Held(self))
    }
}
struct Held<'a>(&'a Lock);
impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.0.store(false, Ordering::Release);
    }
}
#[repr(align(64))]
struct Shard {
    lock: Lock,
    lists: UnsafeCell<[List; CLASSES]>,
}
struct Shared {
    lock: Lock,
    batches: UnsafeCell<*mut Free>,
}

pub struct SmallBlocks<S> {
    system: S,
    shards: [Shard; SHARDS],
    shared: [Shared; CLASSES],
}
// SAFETY: every access to the cells happens while the lock next to them is held.
unsafe impl<S: Sync> Sync for SmallBlocks<S> {}

thread_local! {
    // No destructor: registering one would allocate.
    static HOME: Cell<usize> = const { Cell::new(usize::MAX) };
}
fn home() -> usize {
    static THREADS: AtomicUsize = AtomicUsize::new(0);
    HOME.with(|home| {
        if home.get() == usize::MAX {
            home.set(THREADS.fetch_add(1, Ordering::Relaxed) % SHARDS);
        }
        home.get()
    })
}

impl<S: GlobalAlloc> SmallBlocks<S> {
    pub const fn new(system: S) -> Self {
        const LIST: List = List { head: null_mut(), blocks: 0, unused: 0, fresh: null_mut() };
        Self {
            system,
            shards: [const { Shard { lock: Lock(AtomicBool::new(false)), lists: UnsafeCell::new([LIST; CLASSES]) } }; SHARDS],
            shared: [const { Shared { lock: Lock(AtomicBool::new(false)), batches: UnsafeCell::new(null_mut()) } }; CLASSES],
        }
    }

    fn shard(&self) -> Option<(Held<'_>, &Shard)> {
        let home = home();
        (0..SHARDS).find_map(|n| {
            let shard = &self.shards[(home + n) % SHARDS];
            shard.lock.hold().map(|held| (held, shard))
        })
    }

    fn take(&self, class: usize) -> *mut u8 {
        loop {
            if let Some(block) = self.try_take(class) {
                return block;
            }
            std::thread::sleep(RETRY_DELAY);
        }
    }

    /// None means contention. A null pointer means the system allocation failed.
    fn try_take(&self, class: usize) -> Option<*mut u8> {
        let (_held, shard) = self.shard()?;
        // SAFETY: the shard is locked; free blocks and the unused part belong to the lists.
        unsafe {
            let list = &mut (*shard.lists.get())[class];
            if list.head.is_null() && list.unused == 0 {
                // A busy pool can have whole batches ready. Only grow the heap
                // after observing an empty pool, since chunks are retained.
                let shared = &self.shared[class];
                let guard = shared.lock.hold()?;
                let first = *shared.batches.get();
                if !first.is_null() {
                    *shared.batches.get() = (*first).next_batch;
                    (list.head, list.blocks) = (first, batch(class));
                }
                drop(guard);
                if first.is_null() && !self.grow(class, list) {
                    return Some(null_mut());
                }
            }
            if let Some(block) = NonNull::new(list.head) {
                list.head = block.as_ref().next;
                list.blocks -= 1;
                return Some(block.as_ptr().cast());
            }
            let block = list.fresh;
            list.unused -= 1;
            list.fresh = block.wrapping_add(class_size(class));
            Some(block)
        }
    }

    fn grow(&self, class: usize, list: &mut List) -> bool {
        let size = class_size(class);
        let blocks = (64 * 1024 / size).max(8);
        // SAFETY: the size is nonzero and each block is a multiple of ALIGN.
        let chunk = unsafe { self.system.alloc(Layout::from_size_align_unchecked(blocks * size, ALIGN)) };
        if !chunk.is_null() {
            (list.fresh, list.unused) = (chunk, blocks as u32);
        }
        !chunk.is_null()
    }

    /// # Safety
    /// `block` is a block of `class` that nobody uses any more.
    unsafe fn give(&self, class: usize, block: *mut u8) {
        let (_held, shard) = loop {
            match self.shard() {
                Some(found) => break found,
                None => std::thread::sleep(RETRY_DELAY),
            }
        };
        let block = block.cast::<Free>();
        // SAFETY: the shard is locked, and a block holds at least a `Free` record.
        unsafe {
            let list = &mut (*shard.lists.get())[class];
            block.write(Free { next: list.head, next_batch: null_mut() });
            list.head = block;
            list.blocks += 1;
            let batch = batch(class);
            if list.blocks >= 2 * batch {
                // Find the tail under the shard lock alone. Other shards can
                // still take batches while we walk the local list.
                let first = list.head;
                let mut last = first;
                for _ in 1..batch {
                    last = (*last).next;
                }
                let Some(_shared) = self.shared[class].lock.hold() else {
                    return; // Still on this shard, available for the next allocation.
                };
                list.head = (*last).next;
                list.blocks -= batch;
                (*last).next = null_mut();
                let batches = self.shared[class].batches.get();
                (*first).next_batch = *batches;
                *batches = first;
            }
        }
    }
}

// SAFETY: a small block comes from the lists of its class and returns there; its
// layout decides this in the same way each time. All others belong to `system`.
unsafe impl<S: GlobalAlloc> GlobalAlloc for SmallBlocks<S> {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_small(&layout) { self.take(class(layout.size())) } else { unsafe { self.system.alloc(layout) } }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !is_small(&layout) {
            return unsafe { self.system.alloc_zeroed(layout) };
        }
        let block = self.take(class(layout.size()));
        if !block.is_null() {
            unsafe { block.write_bytes(0, layout.size()) };
        }
        block
    }
    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        unsafe { if is_small(&layout) { self.give(class(layout.size()), block) } else { self.system.dealloc(block, layout) } }
    }
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        unsafe {
            let new = Layout::from_size_align_unchecked(size, layout.align());
            match (is_small(&layout), is_small(&new)) {
                (false, false) => return self.system.realloc(block, layout, size),
                (true, true) if class(layout.size()) == class(size) => return block,
                _ => {}
            }
            let moved = self.alloc(new);
            if !moved.is_null() {
                moved.copy_from_nonoverlapping(block, layout.size().min(size));
                self.dealloc(block, layout);
            }
            moved
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::alloc::System;

    #[derive(Default)]
    struct Counted(AtomicUsize);
    unsafe impl GlobalAlloc for Counted {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            self.0.fetch_add(layout.size(), Ordering::Relaxed);
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
            self.0.fetch_sub(layout.size(), Ordering::Relaxed);
            unsafe { System.dealloc(block, layout) }
        }
    }
    fn layout(size: usize) -> Layout {
        Layout::from_size_align(size, 8).unwrap()
    }

    #[test]
    fn classes_cover_every_small_size() {
        for size in 1..=MAX {
            let class = class(size);
            assert!(class < CLASSES && class_size(class) >= size, "{size}");
            assert!(class == 0 || class_size(class - 1) < size, "{size}");
            assert_eq!(class_size(class) % ALIGN, 0);
        }
    }

    #[test]
    fn live_blocks_never_overlap() {
        let blocks = SmallBlocks::new(System);
        let mut live: Vec<(*mut u8, usize, u8)> = Vec::new();
        let mut random = 1u32;
        for step in 0..60_000u32 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let size = 1 + (random >> 8) as usize % if random & 15 == 0 { 2 * MAX } else { 600 };
            let mark = step as u8;
            unsafe {
                if live.len() > 300 {
                    let (block, old, mark) = live.swap_remove((random >> 3) as usize % live.len());
                    assert!(std::slice::from_raw_parts(block, old).iter().all(|b| *b == mark));
                    if random & 1 == 0 {
                        blocks.dealloc(block, layout(old));
                        continue;
                    }
                    let block = blocks.realloc(block, layout(old), size);
                    assert!(std::slice::from_raw_parts(block, old.min(size)).iter().all(|b| *b == mark));
                    block.write_bytes(mark, size);
                    live.push((block, size, mark));
                    continue;
                }
                let block = blocks.alloc_zeroed(layout(size));
                assert_eq!(block as usize % ALIGN, 0);
                assert!(std::slice::from_raw_parts(block, size).iter().all(|b| *b == 0));
                block.write_bytes(mark, size);
                live.push((block, size, mark));
            }
        }
        for (block, size, _) in live {
            unsafe { blocks.dealloc(block, layout(size)) };
        }
    }

    #[test]
    fn busy_pool_releases_the_shard_without_growing() {
        let blocks = SmallBlocks::new(Counted::default());
        let c = class(200);
        let pool = blocks.shared[c].lock.hold().unwrap();
        assert!(blocks.try_take(c).is_none());
        assert_eq!(blocks.system.0.load(Ordering::Relaxed), 0);
        assert!(blocks.shards[home()].lock.hold().is_some());
        drop(pool);

        // A local hit still succeeds even while another thread owns the pool.
        let block = blocks.take(c);
        assert!(!block.is_null());
        unsafe { blocks.give(c, block) };
        let _pool = blocks.shared[c].lock.hold().unwrap();
        assert_eq!(blocks.try_take(c), Some(block));
        unsafe { blocks.give(c, block) };
    }

    #[test]
    fn blocks_freed_by_another_thread_are_used_again() {
        let blocks = SmallBlocks::new(Counted::default());
        let (send, receive) = std::sync::mpsc::sync_channel::<usize>(256);
        std::thread::scope(|scope| {
            scope.spawn(|| for block in receive { unsafe { blocks.dealloc(block as *mut u8, layout(200)) } });
            for _ in 0..200_000 {
                send.send(unsafe { blocks.alloc(layout(200)) } as usize).unwrap();
            }
            drop(send);
        });
        // 40 MB went through the channel.
        assert!(blocks.system.0.load(Ordering::Relaxed) < 2 * 1024 * 1024);
    }

    #[test]
    fn many_threads_share_the_shards() {
        let blocks = SmallBlocks::new(System);
        std::thread::scope(|scope| {
            for thread in 0..24usize {
                let blocks = &blocks;
                scope.spawn(move || {
                    for round in 0..20_000usize {
                        let sizes = [16 + thread * 8, 40 + round % 700, 3000];
                        let held = sizes.map(|size| unsafe {
                            let block = blocks.alloc(layout(size));
                            block.write_bytes(thread as u8, size);
                            block
                        });
                        for (block, size) in held.into_iter().zip(sizes) {
                            unsafe {
                                assert!(std::slice::from_raw_parts(block, size).iter().all(|b| *b == thread as u8));
                                blocks.dealloc(block, layout(size));
                            }
                        }
                    }
                });
            }
        });
    }
}
