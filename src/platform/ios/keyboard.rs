//! The on-screen keyboard: shown while a widget with a `text_input` has
//! focus. It types into a text view of iOS's own that nobody sees, which
//! gives us correction, suggestions, swiping, dictation and every language's
//! way to compose text. What to make of its changes is in `soft_input`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject, Sel};
use objc2::{declare_class, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_foundation::{
    ns_string, CGPoint, CGRect, CGSize, MainThreadMarker, NSArray, NSNotification, NSNotificationCenter, NSObject,
    NSRange, NSString, NSValue,
};
use objc2_ui_kit::{
    UIBarButtonItem, UIBarButtonItemStyle, UIBarButtonSystemItem, UIImage, UIKeyboardFrameEndUserInfoKey,
    UIKeyboardType, UIKeyboardWillChangeFrameNotification, UIKeyboardWillHideNotification, UIReturnKeyType,
    UIScrollViewDelegate, UITextAutocapitalizationType, UITextAutocorrectionType, UITextInlinePredictionType,
    UITextInputTraits, UITextSmartDashesType, UITextSmartInsertDeleteType, UITextSmartQuotesType,
    UITextSpellCheckingType, UITextView, UITextViewDelegate, UIToolbar,
};
use winit::event_loop::EventLoopProxy;
use winit::window::Window as OsWindow;

use crate::platform::soft_input::{Edit, Follow, Typing};
use crate::platform::view::Host;
use crate::ui::widget::{Key, TextKind};
use crate::ui::window::Window;

/// Something the keyboard did.
enum Event {
    Changed {
        number: i32,
        text: String,
        start: usize,
        end: usize,
    },
    Key(Key),
    /// Its button that hides it.
    Done,
}

/// What the text view holds now.
#[derive(Clone, Copy)]
struct Now {
    /// Of the copy it was given.
    number: i32,
    /// One line only: Return is not a character.
    line: bool,
    /// We are changing it ourselves.
    ours: bool,
}

// UIKit does all of this on the main thread, as we do.
thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    /// Wakes the event loop.
    static WAKE: RefCell<Option<EventLoopProxy<()>>> = const { RefCell::new(None) };
    static NOW: Cell<Now> = const { Cell::new(Now { number: 0, line: true, ours: false }) };
    /// Where on the screen the keyboard is, in points.
    static FRAME: Cell<Option<CGRect>> = const { Cell::new(None) };
}

fn send(event: Option<Event>) {
    EVENTS.with_borrow_mut(|e| e.extend(event));
    WAKE.with_borrow(|wake| {
        if let Some(wake) = wake {
            let _ = wake.send_event(());
        }
    });
}

/// Where on the screen the keyboard is, in points.
pub(crate) fn frame() -> Option<CGRect> {
    FRAME.get()
}

declare_class!(
    /// Hears from the text view, the buttons above the keyboard, and about
    /// where the keyboard goes.
    struct Listener;

    // SAFETY: NSObject may be subclassed, and there is no `Drop`.
    unsafe impl ClassType for Listener {
        type Super = NSObject;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "LimitlessUITextListener";
    }

    impl DeclaredClass for Listener {}

    unsafe impl NSObjectProtocol for Listener {}
    unsafe impl UIScrollViewDelegate for Listener {}

    unsafe impl UITextViewDelegate for Listener {
        #[method(textViewDidChange:)]
        fn text_changed(&self, view: &UITextView) {
            report(view);
        }

        #[method(textViewDidChangeSelection:)]
        fn selection_changed(&self, view: &UITextView) {
            report(view);
        }

        #[method(textView:shouldChangeTextInRange:replacementText:)]
        fn should_change(&self, _view: &UITextView, _range: NSRange, text: &NSString) -> bool {
            let key = match text.to_string().as_str() {
                "\n" if NOW.get().line => {
                    // First, as Enter may move on to the next field.
                    send(Some(Event::Done));
                    Some(Key::Enter)
                }
                "\t" => Some(Key::Tab),
                _ => None,
            };
            let ours = key.is_some();
            if let Some(key) = key {
                send(Some(Event::Key(key)));
            }
            !ours
        }
    }

    unsafe impl Listener {
        #[method(keyboardMoves:)]
        fn keyboard_moves(&self, notification: &NSNotification) {
            // SAFETY: the value iOS documents for this key is a rectangle,
            // which `get_rect` checks.
            let frame = unsafe {
                notification
                    .userInfo()
                    .and_then(|info| info.objectForKey(UIKeyboardFrameEndUserInfoKey))
                    .and_then(|value| Retained::cast::<NSValue>(value).get_rect())
            };
            FRAME.set(frame);
            send(None);
        }

        #[method(keyboardHides:)]
        fn keyboard_hides(&self, _notification: &NSNotification) {
            FRAME.set(None);
            send(None);
        }

        #[method(cutText)]
        fn cut(&self) {
            send(Some(Event::Key(Key::Cut)));
        }

        #[method(copyText)]
        fn copy(&self) {
            send(Some(Event::Key(Key::Copy)));
        }

        #[method(pasteText)]
        fn paste(&self) {
            send(Some(Event::Key(Key::Paste)));
        }

        #[method(done)]
        fn done(&self) {
            send(Some(Event::Done));
        }
    }
);

/// Tell what became of the text in `view`.
fn report(view: &UITextView) {
    let now = NOW.get();
    if now.ours {
        return;
    }
    // SAFETY: plain calls with a valid object.
    let (text, selection) = unsafe { (view.text(), view.selectedRange()) };
    let (start, end) = (selection.location, selection.location.saturating_add(selection.length));
    send(Some(Event::Changed { number: now.number, text: text.to_string(), start, end }));
}

struct Input {
    view: Retained<UITextView>,
    /// The view doesn't keep it.
    _listener: Retained<Listener>,
}

impl Input {
    /// A text view in `os`'s window, where it can't be seen or touched.
    fn new(os: &OsWindow) -> Option<Input> {
        let mtm = MainThreadMarker::new()?;
        let parent = super::view(os)?;
        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(320.0, 40.0));
        // SAFETY: plain calls with valid objects, on the main thread, and
        // selectors `Listener` has.
        unsafe {
            let listener: Retained<Listener> = msg_send_id![mtm.alloc::<Listener>(), init];
            let view: Retained<UITextView> = msg_send_id![mtm.alloc::<UITextView>(), initWithFrame: frame];
            view.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
            view.setAlpha(0.0);
            view.setInputAccessoryView(Some(&buttons(&listener, mtm)));
            parent.addSubview(&view);

            let center = NSNotificationCenter::defaultCenter();
            for (what, then) in [
                (UIKeyboardWillChangeFrameNotification, sel!(keyboardMoves:)),
                (UIKeyboardWillHideNotification, sel!(keyboardHides:)),
            ] {
                center.addObserver_selector_name_object(&listener, then, Some(what), None);
            }
            Some(Input { view, _listener: listener })
        }
    }

    fn edit(&self, edit: &Edit, scale: f64) {
        let view = &self.view;
        let line = matches!(edit.kind, TextKind::Line | TextKind::Number | TextKind::Password);
        NOW.set(Now { number: edit.number, line, ours: true });
        // SAFETY: plain calls with valid objects, on the main thread; the
        // selection is within the text.
        unsafe {
            set_kind(view, edit.kind);
            // Roughly where the field is, for what iOS shows next to it.
            let (at, size) = (edit.area.origin(), (edit.area.w.max(1.0), edit.area.h.max(1.0)));
            view.setFrame(CGRect::new(
                CGPoint::new(f64::from(at.x) * scale, f64::from(at.y) * scale),
                CGSize::new(f64::from(size.0) * scale, f64::from(size.1) * scale),
            ));
            // Only what differs: anything else interrupts composing.
            if view.text().to_string() != edit.text {
                view.setText(Some(&NSString::from_str(&edit.text)));
            }
            let selection = NSRange::new(edit.start, edit.end - edit.start);
            if view.selectedRange() != selection {
                view.setSelectedRange(selection);
            }
            if view.isFirstResponder() {
                view.reloadInputViews(); // the kind may have changed
            } else if edit.open {
                view.becomeFirstResponder();
            }
        }
        NOW.set(Now { ours: false, ..NOW.get() });
    }
}

/// Buttons above the keyboard: an iPhone's has none for the clipboard, and
/// none to hide it.
fn buttons(listener: &Listener, mtm: MainThreadMarker) -> Retained<UIToolbar> {
    let size = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(320.0, 44.0));
    // SAFETY: plain calls with valid objects, on the main thread, and
    // selectors `Listener` has. It lives as long as the keyboard does.
    unsafe {
        let icon = |name: &NSString, action: Sel| {
            UIBarButtonItem::initWithImage_style_target_action(
                mtm.alloc(),
                UIImage::systemImageNamed(name).as_deref(),
                UIBarButtonItemStyle::Plain,
                Some(listener),
                Some(action),
            )
        };
        let system = |item: UIBarButtonSystemItem, action: Option<Sel>| {
            UIBarButtonItem::initWithBarButtonSystemItem_target_action(mtm.alloc(), item, Some(listener), action)
        };
        let items = [
            icon(ns_string!("scissors"), sel!(cutText)),
            icon(ns_string!("doc.on.doc"), sel!(copyText)),
            icon(ns_string!("doc.on.clipboard"), sel!(pasteText)),
            system(UIBarButtonSystemItem::FlexibleSpace, None),
            system(UIBarButtonSystemItem::Done, Some(sel!(done))),
        ];
        let bar: Retained<UIToolbar> = msg_send_id![mtm.alloc::<UIToolbar>(), initWithFrame: size];
        bar.setItems(Some(&NSArray::from_vec(items.into())));
        bar
    }
}

/// Have the keyboard fit for `kind`.
///
/// # Safety
/// On the main thread.
unsafe fn set_kind(view: &UITextView, kind: TextKind) {
    let prose = matches!(kind, TextKind::Line | TextKind::Lines);
    view.setKeyboardType(match kind {
        // The plain number pads have no minus.
        TextKind::Number => UIKeyboardType::NumbersAndPunctuation,
        _ => UIKeyboardType::Default,
    });
    view.setSecureTextEntry(kind == TextKind::Password);
    view.setAutocorrectionType(if prose { UITextAutocorrectionType::Default } else { UITextAutocorrectionType::No });
    view.setSpellCheckingType(if prose { UITextSpellCheckingType::Default } else { UITextSpellCheckingType::No });
    view.setSmartQuotesType(if prose { UITextSmartQuotesType::Default } else { UITextSmartQuotesType::No });
    view.setSmartDashesType(if prose { UITextSmartDashesType::Default } else { UITextSmartDashesType::No });
    // It adds spaces around what is pasted.
    view.setSmartInsertDeleteType(UITextSmartInsertDeleteType::No);
    view.setAutocapitalizationType(match kind {
        TextKind::Lines => UITextAutocapitalizationType::Sentences,
        _ => UITextAutocapitalizationType::None,
    });
    view.setReturnKeyType(match kind {
        TextKind::Lines | TextKind::Code => UIReturnKeyType::UIReturnKeyDefault,
        _ => UIReturnKeyType::UIReturnKeyDone,
    });
    // It would show the rest of the word in a view nobody sees. Since iOS 17.
    if view.respondsToSelector(sel!(setInlinePredictionType:)) {
        view.setInlinePredictionType(UITextInlinePredictionType::No);
    }
}

#[derive(Default)]
pub(crate) struct Keyboard {
    input: Option<Input>,
    typing: Typing,
}

impl Keyboard {
    pub(crate) fn wake_with(proxy: EventLoopProxy<()>) {
        WAKE.set(Some(proxy));
    }

    /// Show or hide the keyboard as focus in `window` (shown in `os`) asks
    /// for, and tell it what changed in the field. `tapped`: the field was
    /// just tapped, so show it even if the user closed it before. Returns
    /// whether the field or its text changed.
    pub(crate) fn sync(&mut self, os: &OsWindow, window: &Window, tapped: bool) -> bool {
        match self.typing.follow(window, tapped) {
            Follow::Nothing => return false,
            Follow::Close => self.hide(),
            Follow::Edit(edit) => {
                if self.input.is_none() {
                    self.input = Input::new(os);
                }
                if let Some(input) = &self.input {
                    // From our logical pixels to iOS's points.
                    input.edit(&edit, f64::from(Host::scale(os)) / os.scale_factor());
                }
            }
        }
        true
    }

    /// The next thing the keyboard did, as a key for the field. `sync` after
    /// sending it: the field may have made something else of it, and the
    /// next one counts on what it has now.
    pub(crate) fn next_key(&mut self) -> Option<Key> {
        loop {
            let key = match EVENTS.with_borrow_mut(VecDeque::pop_front)? {
                Event::Changed { number, text, start, end } => self.typing.report(number, text, start, end),
                Event::Key(key) => Some(key),
                Event::Done => {
                    self.hide();
                    None
                }
            };
            // With no field left, it came too late.
            if key.is_some() && self.typing.active() {
                return key;
            }
        }
    }

    fn hide(&self) {
        if let Some(input) = &self.input {
            // SAFETY: a plain call with a valid object, on the main thread.
            unsafe { input.view.resignFirstResponder() };
        }
    }
}
