//! Converting formulas with a reused workspace allocates nothing once
//! the workspace has grown to fit them.
//!
//! The test converts the whole benchmark set once to warm the
//! workspace up, converts it again, and counts the heap allocations of
//! the second pass with a counting global allocator.

#![allow(unsafe_code, reason = "a global allocator is an unsafe trait")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::path::Path;

use mathconv::Workspace;

thread_local! {
    static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
}

/// The system allocator, counting the calls that obtain memory.
struct Counting;

impl Counting {
    fn count() {
        // The thread-local is unavailable while a thread shuts down.
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    }
}

// SAFETY: every method forwards to `System` with the arguments it
// received; the count has no effect on the memory.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::count();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        Self::count();
        unsafe { System.realloc(pointer, layout, size) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn allocations() -> u64 {
    ALLOCATIONS.with(Cell::get)
}

/// The allocations of the second pass over the benchmark set, per pair.
/// The engine's design rule is zero. Lower an entry when the engine
/// allocates less, and never raise one.
const RECORDED: [(&str, u64); 9] = [
    ("mathml-latex", 0),
    ("mathml-text", 0),
    ("mathml-mathml", 0),
    ("latex-latex", 0),
    ("latex-text", 0),
    ("latex-mathml", 0),
    ("text-latex", 0),
    ("text-text", 0),
    ("text-mathml", 0),
];

#[test]
fn reused_workspace_does_not_allocate() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("formulas");
    let files = mathconv_bench::load(&directory).unwrap();
    let pairs = mathconv_bench::pairs().unwrap();
    assert_eq!(
        pairs
            .iter()
            .map(|pair| pair.name.as_str())
            .collect::<Vec<_>>(),
        RECORDED.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        "every measured pair has a recorded count"
    );
    for (pair, (_, recorded)) in pairs.iter().zip(RECORDED) {
        let mut workspace = Workspace::new();
        let mut counts = Vec::new();
        let mut warm_up = 0;
        for pass in 0..2 {
            for file in files.iter().filter(|file| file.is_for(pair)) {
                let before = allocations();
                for formula in &file.formulas {
                    pair.converter.convert(formula, &mut workspace);
                }
                let count = allocations() - before;
                if pass == 0 {
                    warm_up += count;
                } else {
                    counts.push((file.name.as_str(), count));
                }
            }
        }
        assert!(
            warm_up > 0,
            "the counting allocator sees the warm-up allocations"
        );
        let total: u64 = counts.iter().map(|(_, count)| count).sum();
        assert_eq!(
            total, recorded,
            "{}: allocations of the second pass, by file: {counts:?}",
            pair.name
        );
    }
}
