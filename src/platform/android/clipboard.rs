//! The system clipboard, for text.

use jni::objects::{JObject, JString, JValue};
use jni::{jni_sig, jni_str, Env};

use super::with_activity;

fn manager<'a>(env: &mut Env<'a>, activity: &JObject) -> jni::errors::Result<JObject<'a>> {
    let name = env.new_string("clipboard")?; // Context.CLIPBOARD_SERVICE
    env.call_method(
        activity,
        jni_str!("getSystemService"),
        jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
        &[JValue::Object(&name)],
    )?
    .l()
}

/// The text on it. `None` if there is nothing, or the app isn't in front:
/// then Android doesn't tell.
pub(crate) fn get() -> Option<String> {
    with_activity(|env, activity| {
        let manager = manager(env, activity)?;
        let clip = env
            .call_method(&manager, jni_str!("getPrimaryClip"), jni_sig!("()Landroid/content/ClipData;"), &[])?
            .l()?;
        if clip.is_null() {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                jni_str!("getItemAt"),
                jni_sig!("(I)Landroid/content/ClipData$Item;"),
                &[JValue::Int(0)],
            )?
            .l()?;
        // Formatted text, links and the like as plain text.
        let text = env
            .call_method(
                &item,
                jni_str!("coerceToText"),
                jni_sig!("(Landroid/content/Context;)Ljava/lang/CharSequence;"),
                &[JValue::Object(activity)],
            )?
            .l()?;
        let text = env.call_method(&text, jni_str!("toString"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        let text = env.cast_local::<JString>(text)?;
        text.try_to_string(env).map(Some)
    })
    .flatten()
}

pub(crate) fn set(text: &str) {
    let done = with_activity(|env, activity| {
        let manager = manager(env, activity)?;
        let label = env.new_string("")?;
        let text = env.new_string(text)?;
        let clip = env
            .call_static_method(
                jni_str!("android/content/ClipData"),
                jni_str!("newPlainText"),
                jni_sig!("(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"),
                &[JValue::Object(&label), JValue::Object(&text)],
            )?
            .l()?;
        env.call_method(
            &manager,
            jni_str!("setPrimaryClip"),
            jni_sig!("(Landroid/content/ClipData;)V"),
            &[JValue::Object(&clip)],
        )?;
        Ok(())
    });
    if done.is_none() {
        // Android takes about a megabyte at most.
        eprintln!("limitless-ui: can't copy {} bytes to the clipboard", text.len());
    }
}
