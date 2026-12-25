//! The on-screen keyboard: shown while a widget with a `text_input` has
//! focus. `TextInput.java` is what it types into; what to make of that is in
//! `soft_input`.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;

use jni::objects::{JByteArray, JClass, JObject, JValue};
use jni::refs::Global;
use jni::sys::jint;
use jni::{jni_sig, jni_str, Env, EnvUnowned, NativeMethod};
use winit::event_loop::EventLoopProxy;

use super::with_activity;
use crate::platform::soft_input::Session;
use crate::ui::widget::{Key, TextKind, Widget};
use crate::ui::window::Window;

/// `TextInput.java`, compiled by tools/android-java.sh.
static DEX: &[u8] = include_bytes!("text_input.dex");

/// Something the keyboard did, on Android's UI thread.
enum Event {
    Changed { number: i32, text: Vec<u8>, start: usize, end: usize },
    Key(i32),
}

static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
/// Wakes the event loop.
static WAKE: Mutex<Option<EventLoopProxy<()>>> = Mutex::new(None);

fn send(event: Option<Event>) {
    // A panic must not cross into Java, so a poisoned lock is no reason for one.
    EVENTS.lock().unwrap_or_else(|e| e.into_inner()).extend(event);
    if let Some(wake) = &*WAKE.lock().unwrap_or_else(|e| e.into_inner()) {
        let _ = wake.send_event(());
    }
}

extern "system" fn changed<'a>(
    mut env: EnvUnowned<'a>,
    _class: JClass<'a>,
    number: jint,
    text: JByteArray<'a>,
    start: jint,
    end: jint,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let text = env.convert_byte_array(&text)?;
        send(Some(Event::Changed { number, text, start: start.max(0) as usize, end: end.max(0) as usize }));
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

extern "system" fn key<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>, key: jint) {
    send(Some(Event::Key(key)));
}

extern "system" fn moved<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>) {
    send(None);
}

/// The class in `DEX`, with its native methods connected.
fn load(env: &mut Env, activity: &JObject) -> jni::errors::Result<Global<JClass<'static>>> {
    // Safety: `DEX` is static, and the class loader only reads it.
    let dex = unsafe { env.new_direct_byte_buffer(DEX.as_ptr().cast_mut(), DEX.len())? };
    let parent =
        env.call_method(activity, jni_str!("getClassLoader"), jni_sig!("()Ljava/lang/ClassLoader;"), &[])?.l()?;
    let loader = env.new_object(
        jni_str!("dalvik/system/InMemoryDexClassLoader"),
        jni_sig!("(Ljava/nio/ByteBuffer;Ljava/lang/ClassLoader;)V"),
        &[JValue::Object(&dex), JValue::Object(&parent)],
    )?;
    let name = env.new_string("com.limitlesssoft.limitlessui.TextInput")?;
    let class = env
        .call_method(
            &loader,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    // Safety: the functions above have these signatures.
    unsafe {
        let methods = [
            NativeMethod::from_raw_parts(jni_str!("changed"), jni_str!("(I[BII)V"), changed as *mut c_void),
            NativeMethod::from_raw_parts(jni_str!("key"), jni_str!("(I)V"), key as *mut c_void),
            NativeMethod::from_raw_parts(jni_str!("moved"), jni_str!("()V"), moved as *mut c_void),
        ];
        env.register_native_methods(&class, &methods)?;
    }
    env.new_global_ref(class)
}

/// `EditorInfo.inputType` and `imeOptions` for `kind`.
fn editor_info(kind: TextKind) -> (i32, i32) {
    const TEXT: i32 = 1;
    const NUMBER: i32 = 2 | 0x1000 | 0x2000; // signed, decimal
    const PASSWORD: i32 = 0x80;
    const CAP_SENTENCES: i32 = 0x4000;
    const AUTO_CORRECT: i32 = 0x8000;
    const MULTI_LINE: i32 = 0x2_0000;
    const NO_SUGGESTIONS: i32 = 0x8_0000;
    // Never cover the app with the keyboard's own text field (landscape).
    const IN_PLACE: i32 = 0x1000_0000 | 0x0200_0000;
    const DONE: i32 = 6;
    const ENTER: i32 = 0x4000_0000;
    const DONT_LEARN: i32 = 0x0100_0000;
    match kind {
        TextKind::Line => (TEXT | AUTO_CORRECT, IN_PLACE | DONE),
        TextKind::Lines => (TEXT | MULTI_LINE | CAP_SENTENCES | AUTO_CORRECT, IN_PLACE | ENTER),
        TextKind::Code => (TEXT | MULTI_LINE | NO_SUGGESTIONS, IN_PLACE | ENTER),
        TextKind::Number => (NUMBER, IN_PLACE | DONE),
        TextKind::Password => (TEXT | PASSWORD, IN_PLACE | DONE | DONT_LEARN),
    }
}

#[derive(Default)]
pub(crate) struct Keyboard {
    class: Option<Global<JClass<'static>>>,
    /// Loading the class failed; said so once.
    broken: bool,
    session: Session,
    /// The widget being typed into, and what kind of text it takes.
    field: Option<(Box<dyn Widget>, TextKind)>,
}

impl Keyboard {
    pub(crate) fn wake_with(proxy: EventLoopProxy<()>) {
        *WAKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(proxy);
    }

    /// Show or hide the keyboard as focus in `window` asks for, and tell it
    /// what changed in the field. `tapped`: the field was just tapped, so
    /// show it even if the user closed it before. Returns whether the field
    /// or its text changed.
    pub(crate) fn sync(&mut self, window: &Window, tapped: bool) -> bool {
        let field = window.typing_in().and_then(|w| w.text_input().map(|input| (w, input)));
        let Some((widget, input)) = field else {
            if self.field.take().is_none() {
                return false;
            }
            self.session.clear();
            self.hide(false);
            return true;
        };
        let same = self
            .field
            .as_ref()
            .is_some_and(|(w, kind)| std::ptr::eq(w.base(), widget.base()) && *kind == input.kind);
        if same && !tapped && self.session.in_step(&input) {
            return false;
        }
        if !same {
            self.session.clear();
        }
        let (number, copy) = self.session.hand_out(&input);
        let (start, end) = copy.selection_utf16();
        let text = copy.text.clone();
        self.field = Some((widget, input.kind));
        self.edit(number, &text, start, end, input.kind, !same || tapped);
        true
    }

    /// The next thing the keyboard did, as a key for the field. `sync` after
    /// sending it: the field may have made something else of it, and the
    /// next one counts on what it has now.
    pub(crate) fn next_key(&mut self) -> Option<Key> {
        loop {
            let event = EVENTS.lock().unwrap_or_else(|e| e.into_inner()).pop_front()?;
            let key = match event {
                Event::Changed { number, text, start, end } => {
                    self.session.report(number, String::from_utf8_lossy(&text).into_owned(), start, end)
                }
                // The KEY_ constants in TextInput.java.
                Event::Key(0) => {
                    self.hide(true);
                    Some(Key::Enter)
                }
                Event::Key(1) => Some(Key::Up),
                Event::Key(2) => Some(Key::Down),
                Event::Key(3) => Some(Key::Tab),
                Event::Key(4) => Some(Key::SelectAll),
                Event::Key(5) => Some(Key::Cut),
                Event::Key(6) => Some(Key::Copy),
                Event::Key(7) => Some(Key::Paste),
                Event::Key(8) => Some(Key::Undo),
                Event::Key(9) => Some(Key::Redo),
                Event::Key(_) => None,
            };
            // With no field left, it came too late.
            if key.is_some() && self.field.is_some() {
                return key;
            }
        }
    }

    /// Run `f` with the activity and the Java class.
    fn with_class(&mut self, f: impl FnOnce(&mut Env, &JObject, &JClass) -> jni::errors::Result<()>) {
        if self.broken {
            return;
        }
        if self.class.is_none() {
            self.class = with_activity(load);
            if self.class.is_none() {
                self.broken = true;
                eprintln!("limitless-ui: can't set up the on-screen keyboard");
                return;
            }
        }
        if let Some(class) = &self.class {
            with_activity(|env, activity| f(env, activity, class));
        }
    }

    fn edit(&mut self, number: i32, text: &str, start: usize, end: usize, kind: TextKind, open: bool) {
        let (input_type, options) = editor_info(kind);
        self.with_class(|env, activity, class| {
            let text = env.byte_array_from_slice(text.as_bytes())?;
            env.call_static_method(
                class,
                jni_str!("edit"),
                jni_sig!("(Landroid/app/Activity;I[BIIIIZ)V"),
                &[
                    JValue::Object(activity),
                    JValue::Int(number),
                    JValue::Object(&text),
                    JValue::Int(start as i32),
                    JValue::Int(end as i32),
                    JValue::Int(input_type),
                    JValue::Int(options),
                    JValue::Bool(open),
                ],
            )?;
            Ok(())
        });
    }

    /// Hide it; without `active` no text field has focus any more.
    fn hide(&mut self, active: bool) {
        self.with_class(|env, activity, class| {
            env.call_static_method(
                class,
                jni_str!("hide"),
                jni_sig!("(Landroid/app/Activity;Z)V"),
                &[JValue::Object(activity), JValue::Bool(active)],
            )?;
            Ok(())
        });
    }
}
