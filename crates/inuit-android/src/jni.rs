//! The layer through which the Kotlin view reaches a screen.
//!
//! The functions are the `external` methods of the Kotlin class
//! `software.corporation.inuit.InuitView`, and JNI finds each by the name of
//! that class and of its method. They call the same code as the C interface of
//! `include/inuit_android.h` and add what a Kotlin program needs: the surface
//! of its view is turned into the window that Vulkan presents to, each event is
//! passed back as a string of Java, a screen is kept while its view has no
//! surface, and the screen reader is told what the last frame drew.

use core::cell::Cell;

use jni::{
    objects::{JByteArray, JFloatArray, JIntArray, JObject, JString},
    sys::{jboolean, jfloat, jint, jlong},
    jni_sig, jni_str, Env, EnvUnowned,
};

use crate::{capi, interface::{BAD_DATA, DRAWN, Font, Fonts, UNCHANGED}, screen::{Kept, Screen}};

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
    /// The environment of the call that is running, for the event callback.
    /// An event is reported only inside a call of this layer, so the pointer is
    /// valid whenever it is read.
    static ENV: Cell<*mut Env<'static>> = const { Cell::new(core::ptr::null_mut()) };
}

/// Runs `work` with the environment of the call, and records that environment
/// for the event callback while it runs. An error is thrown to the program as a
/// `RuntimeException`, and the default value is returned in its place. What is
/// returned may refer to Java for as long as the call lasts.
fn run<'call, R: Default>(unowned: EnvUnowned<'call>, work: impl FnOnce(&mut Env<'call>) -> jni::errors::Result<R>) -> R {
    let mut unowned = unowned;
    unowned
        .with_env(|env| {
            // A program may call into this layer again from an event, as an
            // input method does. The environment of the outer call is put back
            // when the inner one returns, for the events that follow it.
            let outer = ENV.replace(std::ptr::from_mut(env).cast::<Env<'static>>());
            let result = work(env);
            ENV.set(outer);
            result
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// The screen a handle names, or none.
fn screen(handle: jlong) -> Option<&'static mut Screen> {
    // SAFETY: a handle is a screen Inuit made, and it is used only while it exists.
    unsafe { (handle as usize as *mut Screen).as_mut() }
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
        // The view is kept for as long as the screen is shown, so that each
        // event can be passed back to it.
        let target = env.new_global_ref(&view)?;
        let event = move |line: &str| {
            let pointer = ENV.get();
            if pointer.is_null() {
                return;
            }
            // SAFETY: the environment is that of the call that is running.
            let env = unsafe { &mut *pointer };
            let Ok(text) = env.new_string(line) else { return };
            // An exception of the program is its own to see.
            if env.call_method(&target, jni_str!("onEvent"), jni_sig!("(Ljava/lang/String;)V"), &[(&text).into()]).is_err() {
                env.exception_clear();
            }
        };
        // SAFETY: the surface is a `Surface` that is alive for the call, and the
        // reference the call makes is released below.
        let made = unsafe {
            let window = ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast());
            let made = capi::attach(window, scale, &source, Some(&fonts), event);
            ANativeWindow_release(window);
            made
        };
        match made {
            Ok(screen) => Ok(Box::into_raw(Box::new(screen)) as jlong),
            // The view shows nothing until the program shows a screen again.
            Err(reason) => {
                crate::log(&format!("inuit: the screen could not be shown: {reason}"));
                Ok(0)
            }
        }
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativePark(unowned: EnvUnowned, _view: JObject, handle: jlong) -> jlong {
    run(unowned, |_| {
        let pointer = handle as usize as *mut Screen;
        // SAFETY: a handle is a screen Inuit made, and it is used only while it exists.
        let Some(screen) = (unsafe { pointer.as_mut() }) else { return Ok(0) };
        // A frame that is drawing the screen on this thread still uses it. It is ended instead of kept.
        if capi::drawing() {
            capi::end_of(pointer);
            return Ok(0);
        }
        // SAFETY: the handle was made from a box of the screen, and it is taken once.
        let parked = unsafe { Box::from_raw(screen) };
        Ok(Box::into_raw(Box::new(parked.park())) as jlong)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeReattach(unowned: EnvUnowned, _view: JObject, surface: JObject, handle: jlong) -> jlong {
    run(unowned, |env| {
        let Some(kept) = kept(handle) else { return Ok(0) };
        let kept = *kept;
        // SAFETY: the surface is a `Surface` that is alive for the call, and the
        // reference the call makes is released before the function returns.
        let made = unsafe {
            let window = ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast());
            let made = kept.attach(window);
            ANativeWindow_release(window);
            made
        };
        Ok(match made {
            Ok(screen) => Box::into_raw(Box::new(screen)) as jlong,
            // The view shows nothing until the program shows a screen again.
            Err(reason) => {
                crate::log(&format!("inuit: the screen could not be shown on the new surface: {reason}"));
                0
            }
        })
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
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSetFrame(unowned: EnvUnowned, _view: JObject, handle: jlong, _width: jint, _height: jint) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.set_frame();
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSetData(unowned: EnvUnowned, _view: JObject, handle: jlong, data: JByteArray) -> jint {
    run(unowned, |env| {
        let Some(screen) = screen(handle) else { return Ok(BAD_DATA) };
        let data = env.convert_byte_array(&data)?;
        Ok(match screen.set_data(&data) {
            Ok(false) => UNCHANGED,
            Ok(true) => DRAWN,
            Err(_) => BAD_DATA,
        })
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeFrame(unowned: EnvUnowned, _view: JObject, handle: jlong) -> jint {
    run(unowned, |_| Ok(capi::frame_of(handle as usize as *mut Screen) as jint))
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativePending(unowned: EnvUnowned, _view: JObject, handle: jlong) -> jboolean {
    run(unowned, |_| Ok(screen(handle).is_none_or(|screen| screen.pending()) as jboolean))
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeTap(unowned: EnvUnowned, _view: JObject, handle: jlong, x: jfloat, y: jfloat) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.tap(x, y);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeScroll(unowned: EnvUnowned, _view: JObject, handle: jlong, x: jfloat, y: jfloat, dx: jfloat, dy: jfloat) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.scroll(x, y, dx, dy);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeLeave(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.leave();
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeText(unowned: EnvUnowned, _view: JObject, handle: jlong, text: JByteArray) {
    run(unowned, |env| {
        if let Some(screen) = screen(handle) {
            screen.text(&env.convert_byte_array(&text)?);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeComposing(unowned: EnvUnowned, _view: JObject, handle: jlong, text: JByteArray, cursor: jint) {
    run(unowned, |env| {
        if let Some(screen) = screen(handle) {
            screen.composing(&env.convert_byte_array(&text)?, cursor);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeUnmark(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.unmark();
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeKey(unowned: EnvUnowned, _view: JObject, handle: jlong, key: jint) {
    run(unowned, |_| {
        if let Some(screen) = screen(handle) {
            screen.key(key);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeSelection(unowned: EnvUnowned, _view: JObject, handle: jlong, selection: JIntArray, composing: JIntArray) -> jboolean {
    run(unowned, |env| {
        let Some((caret, marked)) = screen(handle).and_then(|screen| screen.selection()) else { return Ok(false) };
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
        let Some(rect_of) = screen(handle).and_then(|screen| screen.caret()) else { return Ok(false) };
        rect.set_region(env, 0, &rect_of)?;
        Ok(true)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeControls<'call>(unowned: EnvUnowned<'call>, _view: JObject<'call>, handle: jlong) -> JString<'call> {
    run(unowned, |env| {
        // With no screen there is nothing to tell the screen reader about.
        let controls = screen(handle).map_or_else(|| "[]".to_owned(), |screen| screen.controls());
        env.new_string(controls)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeActivate(unowned: EnvUnowned, _view: JObject, handle: jlong, path: JString) -> jboolean {
    run(unowned, |env| {
        let Some(screen) = screen(handle) else { return Ok(false) };
        Ok(screen.activate(&path.try_to_string(env)?) as jboolean)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_software_corporation_inuit_InuitView_nativeDetach(unowned: EnvUnowned, _view: JObject, handle: jlong) {
    run(unowned, |_| {
        if handle != 0 {
            // The screen may be drawing a frame on this thread, because a program can end it from an event. It is released when that frame has returned.
            capi::end_of(handle as usize as *mut Screen);
        }
        Ok(())
    });
}
