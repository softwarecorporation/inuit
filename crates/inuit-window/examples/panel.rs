//! A host that owns its panel and event loop. Inuit owns only the inset view.
#[cfg(target_os = "macos")]
fn main() -> Result<(), String> {
    use objc2::MainThreadOnly;
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSPanel,
        NSWindowStyleMask,
    };
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

    let main = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 192.)),
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setTitle(&NSString::from_str("Inuit · AppKit panel"));
    panel.center();
    let parent = panel.contentView().ok_or("missing content view")?;
    let (font, index) = inuit::system_font()?;
    let screen = inuit::ScreenFrames::new(
        inuit::Host::new(font, index)?,
        include_str!("../../../examples/field/Search.inui"),
        include_bytes!("../../../examples/field/context.json"),
    )?;
    let rect = NSRect::new(NSPoint::new(12., 12.), NSSize::new(376., 168.));
    let view = inuit_window::attach(&parent, rect, Box::new(screen))?;
    app.finishLaunching();
    panel.makeKeyAndOrderFront(None);
    app.activate();
    eprintln!("panel {}", panel.windowNumber());
    app.run();
    view.detach();
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
