//! A SurfaceView keeps its last buffer even after Vulkan disconnects. Cover
//! it without connecting another producer to the window the next show needs.

use jni::{Env, errors::Result, jni_sig, jni_str, objects::JObject, refs::Weak};
use std::cell::RefCell;

type Reference = Weak<JObject<'static>>;

thread_local! {
    // The view owns its overlay. Don't keep a failed activity alive.
    static COVERS: RefCell<Vec<(Reference, Reference)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn clear(env: &mut Env, view: &JObject) -> Result<()> {
    let cover = COVERS.with_borrow_mut(|covers| {
        covers.retain(|(owner, _)| !owner.is_garbage_collected(env).unwrap_or(false));
        let at = covers
            .iter()
            .position(|(owner, _)| owner.is_same_object(env, view).unwrap_or(false))?;
        Some(covers.swap_remove(at).1)
    });
    if let Some(cover) = cover
        && let Some(drawable) = cover.upgrade_local(env)?
    {
        let overlay = env
            .call_method(view, jni_str!("getOverlay"), jni_sig!("()Landroid/view/ViewOverlay;"), &[])?
            .l()?;
        env.call_method(
            &overlay,
            jni_str!("remove"),
            jni_sig!("(Landroid/graphics/drawable/Drawable;)V"),
            &[(&drawable).into()],
        )?;
    }
    Ok(())
}

pub(super) fn show(env: &mut Env, view: &JObject) -> Result<()> {
    clear(env, view)?;
    let width = env.call_method(view, jni_str!("getWidth"), jni_sig!("()I"), &[])?.i()?.max(1);
    let height = env.call_method(view, jni_str!("getHeight"), jni_sig!("()I"), &[])?.i()?.max(1);
    let config = env
        .get_static_field(
            jni_str!("android/graphics/Bitmap$Config"),
            jni_str!("ARGB_8888"),
            jni_sig!("Landroid/graphics/Bitmap$Config;"),
        )?
        .l()?;
    let bitmap = env
        .call_static_method(
            jni_str!("android/graphics/Bitmap"),
            jni_str!("createBitmap"),
            jni_sig!("(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;"),
            &[width.into(), height.into(), (&config).into()],
        )?
        .l()?;
    let canvas = env.new_object(
        jni_str!("android/graphics/Canvas"),
        jni_sig!("(Landroid/graphics/Bitmap;)V"),
        &[(&bitmap).into()],
    )?;
    env.call_method(&canvas, jni_str!("drawColor"), jni_sig!("(I)V"), &[(-1i32).into()])?;
    let paint = env.new_object(jni_str!("android/graphics/Paint"), jni_sig!("(I)V"), &[1i32.into()])?;
    let size = (width as f32 / 18.0).min(height as f32 / 6.0).min(64.0);
    env.call_method(&paint, jni_str!("setTextSize"), jni_sig!("(F)V"), &[size.into()])?;
    let message = env.new_string("Could not show this screen.")?;
    env.call_method(
        &canvas,
        jni_str!("drawText"),
        jni_sig!("(Ljava/lang/String;FFLandroid/graphics/Paint;)V"),
        &[(&message).into(), size.into(), (height as f32 / 2.0).into(), (&paint).into()],
    )?;
    let drawable = env.new_object(
        jni_str!("android/graphics/drawable/BitmapDrawable"),
        jni_sig!("(Landroid/graphics/Bitmap;)V"),
        &[(&bitmap).into()],
    )?;
    env.call_method(
        &drawable,
        jni_str!("setBounds"),
        jni_sig!("(IIII)V"),
        &[0i32.into(), 0i32.into(), width.into(), height.into()],
    )?;
    let overlay = env
        .call_method(view, jni_str!("getOverlay"), jni_sig!("()Landroid/view/ViewOverlay;"), &[])?
        .l()?;
    env.call_method(
        &overlay,
        jni_str!("add"),
        jni_sig!("(Landroid/graphics/drawable/Drawable;)V"),
        &[(&drawable).into()],
    )?;
    let entry = (env.new_weak_ref(view)?, env.new_weak_ref(&drawable)?);
    COVERS.with_borrow_mut(|covers| covers.push(entry));
    Ok(())
}
