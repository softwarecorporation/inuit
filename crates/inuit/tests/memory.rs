//! A host gives back the memory it took when it is dropped: the arena its
//! frames lay out in, and the bytes of the fonts it owns.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many bytes the program has asked for and not given back.
struct Counting;

static ALIVE: AtomicUsize = AtomicUsize::new(0);
static LARGEST: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        ALIVE.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        ALIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Makes hosts over one screen, draws a frame with each, and drops them. The
/// tests of this file run in one function because they count every byte the
/// program holds.
#[test]
fn a_dropped_host_gives_back_its_fonts_and_its_arena() {
    let ir = inuit_crepus::lower_for_inuit("div\n  input #search bind=query placeholder=\"Search\"\n").unwrap().into_bytes();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    // The first host starts whatever the system keeps for later ones, which is
    // not the host's memory.
    drop(inuit::Host::new(font.to_vec(), 0).unwrap());
    for owned in [true, false] {
        let before = ALIVE.load(Ordering::Relaxed);
        {
            let mut host = if owned {
                let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
                host.set_bold_font(font.to_vec(), 0).unwrap();
                host.set_mono_font(font.to_vec(), 0).unwrap();
                host.add_fallback(font.to_vec(), 0).unwrap();
                host
            } else {
                let mut host = inuit::BorrowedHost::from_font(font, 0).unwrap();
                host.borrow_bold_font(font, 0).unwrap();
                host.borrow_fallback(font, 0).unwrap();
                host
            };
            let frame = host.frame(&ir, br#"{"query":"files"}"#, 200.0, 60.0, 2.0).unwrap();
            assert!(!inuit::software(&frame).is_empty());
        }
        let after = ALIVE.load(Ordering::Relaxed);
        assert!(after <= before, "{}: {} bytes stayed after the host was dropped", if owned { "an owning host" } else { "a borrowing host" }, after - before);
    }
    warm_edit_does_not_allocate_a_second_tree(font);
}

fn warm_edit_does_not_allocate_a_second_tree(font: &[u8]) {
    use inuit_window::Frames;
    let source = format!("div\n  span\n    \"{{label}}\"\n{}", "  spacer h-1\n".repeat(128));
    let a = br#"{"label":"Trail"}"#;
    let b = br#"{"label":"Trail!"}"#;
    let host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut app = inuit::ScreenFrames::new(host, &source, a).unwrap();
    let handle = app.handle();
    for data in [a.as_slice(), b, a, b] {
        handle.set_data(data).unwrap();
        LARGEST.store(0, Ordering::Relaxed);
        app.frame(320., 600., 1., &[], &mut |_| {}).unwrap();
    }
    let largest = LARGEST.load(Ordering::Relaxed);
    assert!(largest < 128 * size_of::<inuit_layout::LayoutNode>(), "allocated {largest} bytes");
}
