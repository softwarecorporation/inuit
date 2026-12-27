//! One full batch in a fresh process. Never linked into the timing build.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static LANGUAGE: OnceLock<usize> = OnceLock::new();
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static REQUESTS: AtomicUsize = AtomicUsize::new(0);

struct Meter;
#[global_allocator]
static ALLOCATOR: Meter = Meter;

fn record(ptr: *mut u8, old: usize, new: usize) -> *mut u8 {
    if !ptr.is_null() {
        REQUESTS.fetch_add(1, Relaxed);
        let before = LIVE.fetch_add(new.wrapping_sub(old), Relaxed);
        PEAK.fetch_max(before - old + new, Relaxed);
    }
    ptr
}

// Forward the original layouts to System. A successful realloc replaces the
// old request; the allocator's internal copying or rounding is not observable.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc(layout) }, 0, layout.size())
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc_zeroed(layout) }, 0, layout.size())
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(
            unsafe { System.realloc(ptr, layout, size) },
            layout.size(),
            size,
        )
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

pub fn language() -> usize {
    *LANGUAGE.get().unwrap()
}

pub fn start(args: &[String]) {
    assert_eq!(&args[1..3], ["1", "100"]);
    let lang = super::LANGS.iter().position(|&s| s == args[4]).unwrap();
    LANGUAGE.set(lang).unwrap();
    println!("memory row={} language={}", args[3], args[4]);
    // The batch still uses the ordinary timer. Fault in its pages before sampling.
    let _ = std::time::Instant::now().elapsed();
    checkpoint("baseline");
}

pub fn prepared(output: usize) {
    println!("output_bytes={output}");
    checkpoint("prepared");
}

fn kib(path: &str, key: &str) -> usize {
    let text = std::fs::read_to_string(path).expect("memory mode needs Linux procfs");
    let value = text
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap();
    value.split_whitespace().next().unwrap().parse().unwrap()
}

pub fn checkpoint(phase: &str) {
    // Single-threaded driver: exclude procfs reads and reporting from both intervals.
    let live = LIVE.load(Relaxed);
    let peak = PEAK.load(Relaxed);
    let requests = REQUESTS.load(Relaxed);
    let rss = kib("/proc/self/smaps_rollup", "Rss:");
    let hwm = kib("/proc/self/status", "VmHWM:");
    println!(
        "phase={phase} live_bytes={live} peak_bytes={peak} requests={requests} rss_kib={rss} process_hwm_kib={hwm}"
    );
    assert_eq!(LIVE.load(Relaxed), live);
    PEAK.store(live, Relaxed);
    REQUESTS.store(0, Relaxed);
}
