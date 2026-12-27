//! Large blocks come straight from the system and go back to it when they are freed.
//! macOS's allocator keeps freed large blocks for reuse, still counted as the app's memory
//! and not given back on request: after the history had shown a few screenshots, 20 to 28 MB
//! of decoded pictures stayed that way for as long as FeatherClip ran.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    ffi::c_void,
    ptr,
};

/// Blocks from this size on are mapped (previews, decoded images, window pictures).
const LARGE: usize = 256 * 1024;
/// Mappings start at a page; nothing asks for a larger alignment.
const PAGE: usize = 16 * 1024;

const PROT_READ_WRITE: i32 = 0x1 | 0x2;
const MAP_PRIVATE_ANON: i32 = 0x0002 | 0x1000;

unsafe extern "C" {
    fn mmap(address: *mut c_void, length: usize, protection: i32, flags: i32, file: i32, offset: i64) -> *mut c_void;
    fn munmap(address: *mut c_void, length: usize) -> i32;
}

pub struct Allocator;

fn mapped(layout: &Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

fn map(size: usize) -> *mut u8 {
    // SAFETY: a new private mapping, not at a chosen address. Failure is MAP_FAILED (-1).
    let block = unsafe { mmap(ptr::null_mut(), size, PROT_READ_WRITE, MAP_PRIVATE_ANON, -1, 0) };
    if block.addr() == usize::MAX { ptr::null_mut() } else { block.cast() }
}

// SAFETY: a block's layout alone decides whether it is mapped or the system allocator's, so
// each one is freed the way it was allocated; new mappings are zeroed and page-aligned.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if mapped(&layout) { map(layout.size()) } else { unsafe { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if mapped(&layout) { map(layout.size()) } else { unsafe { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if mapped(&layout) {
            // munmap rounds the length up to whole pages, as mmap did.
            unsafe { munmap(block.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(block, layout) }
        }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller guarantees that `size` is valid for this alignment.
        let new = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        match (mapped(&layout), mapped(&new)) {
            (false, false) => unsafe { System.realloc(block, layout, size) },
            // Still the same pages.
            (true, true) if layout.size().div_ceil(PAGE) == size.div_ceil(PAGE) => block,
            _ => unsafe {
                let moved = self.alloc(new);
                if !moved.is_null() {
                    ptr::copy_nonoverlapping(block, moved, layout.size().min(size));
                    self.dealloc(block, layout);
                }
                moved
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_keep_their_contents_across_the_limit() {
        // The test program uses the allocator too (`main.rs`).
        let mut bytes: Vec<u8> = (0..1000).map(|value| value as u8).collect();
        for size in [LARGE - 1, LARGE, LARGE + 1, LARGE + PAGE + 1, 5 * LARGE, LARGE, 1000] {
            let filled = bytes.len();
            bytes.resize(size, 7);
            bytes.shrink_to_fit();
            assert!(bytes.iter().take(1000).enumerate().all(|(index, value)| *value == index as u8));
            assert!(size <= filled || bytes[filled..].iter().all(|value| *value == 7));
        }
        assert!(vec![0u8; 3 * LARGE].iter().all(|value| *value == 0));
        assert!(mapped(&Layout::from_size_align(LARGE, 8).unwrap()));
        assert!(!mapped(&Layout::from_size_align(LARGE, 2 * PAGE).unwrap()));
    }
}
