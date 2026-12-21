// These tests use harness = false so AppKit runs on the main thread.
fn main() {
    let name = module_path!();
    #[cfg(not(target_os = "macos"))]
    eprintln!("Skipping {name}: AppKit requires macOS");

    #[cfg(target_os = "macos")]
    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping {name}: no Metal device");
    } else {
        appkit::run();
    }
}
