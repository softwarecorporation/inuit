//! The layer through which the Kotlin view reaches a screen.
//!
//! The functions are the `external` methods of the Kotlin class
//! `software.corporation.inuit.InuitView`, and JNI finds each by the name of
//! that class and of its method. They call the same code as the C interface of
//! `include/inuit_android.h` and add what a Kotlin program needs: the surface
//! of its view is turned into the window that Vulkan presents to, each event is
//! passed back as a string of Java, a screen is kept while its view has no
//! surface, and the screen reader is told what the last frame drew.

use core::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use jni::{
    objects::{JByteArray, JFloatArray, JIntArray, JObject, JString},
    sys::{jboolean, jfloat, jint, jlong},
    jni_sig, jni_str, Env, EnvUnowned,
};

use crate::{capi, interface::{BAD_DATA, DRAWN, Font, Fonts, UNCHANGED}, screen::{Kept, Screen}};

mod failure;

// SAFETY: These are functions of `libandroid`, and each takes a surface or a
// window that is alive.
#[link(name = "android")]
unsafe extern "C" {
    /// The window behind a `Surface`, with a reference that
    /// `ANativeWindow_release` gives back.
    fn ANativeWindow_fromSurface(env: *mut core::ffi::c_void, surface: *mut core::ffi::c_void) -> *mut inuit_gpu::ANativeWindow;
    /// Lets go of the reference that `ANativeWindow_fromSurface` made.
    fn ANativeWindow_release(window: *mut inuit_gpu::ANativeWindow);
}

thread_local! {
    // A posted frame and its pending check may outlive a call to show.
    // Never let a recycled pointer identify the replacement screen.
    static NEXT: Cell<jlong> = const { Cell::new(1) };
    static SCREENS: RefCell<BTreeMap<jlong, Screen>> = const { RefCell::new(BTreeMap::new()) };
    // Deliver events after frame releases its borrow. onEvent can call
    // show, which must destroy the old surface before making the next one.
    static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Runs `work` with the environment of the call. An error is thrown to the
/// program as a `RuntimeException`, and the default value is returned in its
/// place. What is returned may refer to Java for as long as the call lasts.
fn run<'call, R: Default>(unowned: EnvUnowned<'call>, work: impl FnOnce(&mut Env<'call>) -> jni::errors::Result<R>) -> R {
    let mut unowned = unowned;
    unowned.with_env(work).resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// The screen a handle names, or none.
fn screen<R>(handle: jlong, apply: impl FnOnce(&mut Screen) -> R) -> Option<R> {
    SCREENS.with_borrow_mut(|screens| screens.get_mut(&handle).map(apply))
}

/// The screen without a surface that a handle names, or none.
fn kept(handle: jlong) -> Option<Box<Kept>> {
    if handle == 0 {
        return None;
    }
    // SAFETY: a handle is a screen that was parked and not yet given a surface,
    // and it is taken here once.
    unsafe { Some(Box::from_raw(handle as usize as *mut Kept)) }
}

fn attached(env: &mut Env, view: &JObject, made: Result<Screen, String>) -> jni::errors::Result<jlong> {
    match made {
        Ok(mut screen) => {
            // Replacing a screen on a live surface gets no surfaceChanged.
            let width = env.call_method(view, jni_str!("getWidth"), jni_sig!("()I"), &[])?.i()?;
            let height = env.call_method(view, jni_str!("getHeight"), jni_sig!("()I"), &[])?.i()?;
            if width > 0 && height > 0 {
                screen.set_frame(width as u32, height as u32);
            }
            let handle = NEXT.get();
            NEXT.set(handle + 1);
            SCREENS.with_borrow_mut(|screens| screens.insert(handle, screen));
            Ok(handle)
        }
        Err(reason) => {
            crate::log(&format!("inuit: the screen could not be shown: {reason}"));
            failure::show(env, view)?;
            Ok(0)
        }
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeAttach(
    unowned: EnvUnowned,
    view: JObject,
    surface: JObject,
    scale: jfloat,
    source: JByteArray,
    sans: JByteArray,
    bold: JByteArray,
    mono: JByteArray,
) -> jlong {
    run(unowned, |env| {
        let source = env.convert_byte_array(&source)?;
        // The bytes of the fonts are copied out of Java, and the copies live
        // until the screen has taken its own.
        let (sans, bold, mono) = (env.convert_byte_array(&sans)?, env.convert_byte_array(&bold)?, env.convert_byte_array(&mono)?);
        let font = |bytes: &[u8]| Font { file: bytes.as_ptr(), length: bytes.len(), face: 0 };
        let fonts = Fonts { sans: font(&sans), bold: font(&bold), mono: font(&mono) };
        let event = |line: &str| EVENTS.with_borrow_mut(|events| events.push(line.to_owned()));
        // SAFETY: the surface is a `Surface` that is alive for the call, and the
        // reference the call makes is released below.
        let made = unsafe {
            let window = ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast());
            let made = capi::attach(window, scale, &source, Some(&fonts), event);
            if !window.is_null() {
                ANativeWindow_release(window);
            }
            made
        };
        attached(env, &view, made)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativePark(unowned: EnvUnowned, _view: JObject, handle: jlong) -> jlong {
    run(unowned, |_| {
        let Some(parked) = SCREENS.with_borrow_mut(|screens| screens.remove(&handle)) else { return Ok(0) };
        Ok(Box::into_raw(Box::new(parked.park())) as jlong)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeReattach(unowned: EnvUnowned, view: JObject, surface: JObject, handle: jlong) -> jlong {
    run(unowned, |env| {
        let Some(kept) = kept(handle) else { return Ok(0) };
        let kept = *kept;
        // SAFETY: the surface is a `Surface` that is alive for the call, and the
        // reference the call makes is released before the function returns.
        let made = unsafe {
            let window = ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast());
            let made = kept.attach(window);
            if !window.is_null() {
                ANativeWindow_release(window);
            }
            made
        };
        attached(env, &view, made)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeRelease(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        drop(kept(handle));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSetFrame(unowned: EnvUnowned, _view: JObject, handle: jlong, width: jint, height: jint) {
    run(unowned, |_| {
        screen(handle, |s| s.set_frame(width.max(0) as u32, height.max(0) as u32));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSetData(unowned: EnvUnowned, _view: JObject, handle: jlong, data: JByteArray) -> jint {
    run(unowned, |env| {
        let data = env.convert_byte_array(&data)?;
        // Before attachment Kotlin keeps the bytes. Use the same JSON reader as ScreenHandle.
        if handle == 0 {
            return Ok(if serde_json::from_slice::<serde_json::Value>(&data).is_ok_and(|v| v.is_object()) { DRAWN } else { BAD_DATA });
        }
        Ok(match screen(handle, |s| s.set_data(&data)) {
            Some(Ok(false)) => UNCHANGED,
            Some(Ok(true)) => DRAWN,
            _ => BAD_DATA,
        })
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeFrame(unowned: EnvUnowned, view: JObject, handle: jlong) -> jint {
    run(unowned, |env| {
        let Some((drawn, failed, pending)) = screen(handle, |s| (s.frame(), s.failed(), s.pending())) else { return Ok(0) };
        let events = EVENTS.take();
        if failed {
            failure::show(env, &view)?;
        } else if !pending {
            failure::clear(env, &view)?;
        }
        for line in events {
            let text = env.new_string(line)?;
            env.call_method(&view, jni_str!("onEvent"), jni_sig!("(Ljava/lang/String;)V"), &[(&text).into()])?;
            if !SCREENS.with_borrow(|screens| screens.contains_key(&handle)) {
                return Ok(0);
            }
        }
        Ok(drawn as jint)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativePending(unowned: EnvUnowned, _view: JObject, handle: jlong) -> jboolean {
    run(unowned, |_| Ok(screen(handle, |s| s.pending()).unwrap_or(false)))
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeTap(unowned: EnvUnowned, _view: JObject, handle: jlong, x: jfloat, y: jfloat) {
    run(unowned, |_| {
        screen(handle, |s| s.tap(x, y));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeScroll(unowned: EnvUnowned, _view: JObject, handle: jlong, x: jfloat, y: jfloat, dx: jfloat, dy: jfloat) {
    run(unowned, |_| {
        screen(handle, |s| s.scroll(x, y, dx, dy));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeReplace(unowned: EnvUnowned, _view: JObject, handle: jlong, start: jint, end: jint, cursor: jint, text: JByteArray) {
    run(unowned, |env| {
        let text = env.convert_byte_array(&text)?;
        screen(handle, |s| s.replace(start, end, cursor, &text));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeConfirmRegion(unowned: EnvUnowned, _view: JObject, handle: jlong, start: jint, end: jint, cursor: jint, text: JByteArray) {
    run(unowned, |env| {
        let text = env.convert_byte_array(&text)?;
        screen(handle, |s| s.confirm_region(start, end, cursor, &text));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeComposingRegion(unowned: EnvUnowned, _view: JObject, handle: jlong, start: jint, end: jint) {
    run(unowned, |_| {
        screen(handle, |s| s.composing_region(start, end));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeIme(unowned: EnvUnowned, _view: JObject, handle: jlong, text: JByteArray, composing: jboolean, cursor: jint) {
    run(unowned, |env| {
        let text = env.convert_byte_array(&text)?;
        screen(handle, |s| s.ime(&text, composing, cursor));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeRemove(unowned: EnvUnowned, _view: JObject, handle: jlong, before: jint, after: jint, points: jboolean) {
    run(unowned, |_| {
        screen(handle, |s| s.remove(before, after, points));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeUnmark(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        screen(handle, Screen::unmark);
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeKey(unowned: EnvUnowned, _view: JObject, handle: jlong, key: jint) {
    run(unowned, |_| {
        screen(handle, |s| s.key(key));
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSelection(unowned: EnvUnowned, _view: JObject, handle: jlong, selection: JIntArray, composing: JIntArray) -> jboolean {
    run(unowned, |env| {
        let Some((caret, marked)) = screen(handle, |s| s.selection()).flatten() else { return Ok(false) };
        let caret = [caret[0] as jint, caret[1] as jint];
        let range = marked.map_or([-1, -1], |(start, end)| [start as jint, end as jint]);
        selection.set_region(env, 0, &caret)?;
        composing.set_region(env, 0, &range)?;
        Ok(true)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeCaret(unowned: EnvUnowned, _view: JObject, handle: jlong, rect: JFloatArray) -> jboolean {
    run(unowned, |env| {
        let Some(rect_of) = screen(handle, |s| s.caret()).flatten() else { return Ok(false) };
        rect.set_region(env, 0, &rect_of)?;
        Ok(true)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeControls<'call>(unowned: EnvUnowned<'call>, _view: JObject, handle: jlong) -> JString<'call> {
    run(unowned, |env| {
        // With no screen there is nothing to tell the screen reader about.
        let controls = screen(handle, |s| s.controls()).unwrap_or_else(|| "[]".to_owned());
        env.new_string(controls)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeActivate(unowned: EnvUnowned, _view: JObject, handle: jlong, path: JString) -> jboolean {
    run(unowned, |env| {
        let path = path.try_to_string(env)?;
        Ok(screen(handle, |s| s.activate(&path)).unwrap_or(false) as jboolean)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeDetach(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        SCREENS.with_borrow_mut(|screens| screens.remove(&handle));
        Ok(())
    });
}
