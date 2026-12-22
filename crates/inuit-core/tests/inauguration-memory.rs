//! An access past either input or the room lent for the result faults in the next page.

#![cfg(any(
    target_os = "macos",
    all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))
))]

use inuit_core::Selection;
use inuit_core::edit::{self, Field, Move};
use inuit_core::scratch::Scratch;
use std::ffi::{c_int, c_void};
use std::{ptr, slice};

const PROT_NONE: c_int = 0;
const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const MAP_PRIVATE: c_int = 2;
#[cfg(target_os = "macos")]
const MAP_ANON: c_int = 0x1000;
#[cfg(target_os = "linux")]
const MAP_ANON: c_int = 0x20;

unsafe extern "C" {
    fn getpagesize() -> c_int;
    fn mmap(addr: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, offset: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
}

struct Page {
    base: *mut u8,
    size: usize,
}

impl Page {
    fn new() -> Self {
        // Start with both pages forbidden and open only the first.
        unsafe {
            let size = usize::try_from(getpagesize()).unwrap();
            let addr = mmap(ptr::null_mut(), 2 * size, PROT_NONE, MAP_PRIVATE | MAP_ANON, -1, 0);
            assert_ne!(addr as isize, -1, "mmap: {}", std::io::Error::last_os_error());
            let page = Self { base: addr.cast(), size };
            assert_eq!(
                mprotect(addr, size, PROT_READ | PROT_WRITE),
                0,
                "mprotect: {}",
                std::io::Error::last_os_error()
            );
            page
        }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // The first page is initialized by mmap and borrowed exclusively here.
        unsafe { slice::from_raw_parts_mut(self.base, self.size) }
    }

    fn put(&mut self, text: &str) -> *const u8 {
        let start = self.size - text.len();
        self.bytes()[start..].copy_from_slice(text.as_bytes());
        self.base.wrapping_add(start)
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        // Both pages belong to this mapping, including the inaccessible one.
        unsafe { munmap(self.base.cast(), 2 * self.size) };
    }
}

fn check_write(page: &mut [u8], expected: Field<'_>, call: impl Fn(*mut u8, usize, &mut usize, &mut usize) -> usize) {
    const UNWRITTEN: u8 = 0xa5;
    let needed = expected.text.len();
    for room in [Some(needed), needed.checked_sub(1)].into_iter().flatten() {
        page.fill(UNWRITTEN);
        let start = page.len() - room;
        let mut result = Selection::at(usize::MAX);
        let returned = call(page.as_mut_ptr().wrapping_add(start), room, &mut result.caret, &mut result.anchor);
        if room < needed {
            assert_eq!(returned, needed);
            assert_eq!(result, Selection::at(usize::MAX));
            assert!(page.iter().all(|&b| b == UNWRITTEN));
        } else {
            assert_eq!(returned, 0);
            assert_eq!(result, expected.selection);
            assert!(page[..start].iter().all(|&b| b == UNWRITTEN));
            let (text, after) = page[start..].split_at(expected.text.len());
            assert_eq!(text, expected.text.as_bytes());
            assert!(after.iter().all(|&b| b == UNWRITTEN), "something was written after the new text");
        }
    }
}

#[test]
fn editing_stops_at_the_page_boundary() {
    let Some(inaug) = inuit_inaug::edit() else {
        println!(
            "inauguration: the library of inaug/input/edit.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off."
        );
        return;
    };
    let mut source = Page::new();
    let mut addition = Page::new();
    let mut output = Page::new();
    let inserted = "文é😀";
    let extra = addition.put(inserted);
    for text in ["", "x", "abcdefgh", "aé文😀", "abcdefghé文😀x"] {
        let input = source.put(text);
        let len = text.len();
        for at in 0..=len {
            let field = Field {
                text,
                selection: Selection::at(at),
            };
            // The two UTF-8 inputs stay mapped for every call. Neither overlaps
            // the output page or the two positions on the stack.
            assert_eq!(unsafe { (inaug.boundary)(input, len, at) }, edit::boundary(text, at));
            for (direction, way) in [Move::Backward, Move::Forward, Move::Start, Move::End].into_iter().enumerate() {
                for extend in [false, true] {
                    let mut result = Selection::at(usize::MAX);
                    let status =
                        unsafe { (inaug.move_caret)(input, len, at, at, direction, extend.into(), &mut result.caret, &mut result.anchor) };
                    assert_eq!(status, 0);
                    assert_eq!(result, edit::move_caret(&field, way, extend).selection);
                }
            }

            let mut buffer = [0; 32];
            let expected = edit::insert(&field, inserted, &mut Scratch::new(&mut buffer)).unwrap();
            check_write(output.bytes(), expected, |out, room, caret, anchor| unsafe {
                (inaug.insert)(input, len, at, at, extra, inserted.len(), out, room, caret, anchor)
            });
            let expected = edit::delete_backward(&field, &mut Scratch::new(&mut buffer)).unwrap();
            check_write(output.bytes(), expected, |out, room, caret, anchor| unsafe {
                (inaug.delete_backward)(input, len, at, at, out, room, caret, anchor)
            });
            let expected = edit::delete_forward(&field, &mut Scratch::new(&mut buffer)).unwrap();
            check_write(output.bytes(), expected, |out, room, caret, anchor| unsafe {
                (inaug.delete_forward)(input, len, at, at, out, room, caret, anchor)
            });
        }
    }
    println!("Inauguration matched Rust at page boundaries and left short rooms and positions untouched.");
}
